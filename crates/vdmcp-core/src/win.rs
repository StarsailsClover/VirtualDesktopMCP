// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Windows implementation: private desktop objects, `PrintWindow` capture and
//! `PostMessage` input.

use crate::{
    CoreError, Frame, MouseButton, Rect, Result, WindowInfo, is_system_helper_window_class, is_visible_window, pack_xy, parse_vk,
};
use std::ffi::c_void;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, TRUE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDIBits, GetWindowDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, CloseWindowStation, CreateDesktopW, DESKTOP_CONTROL_FLAGS, EnumDesktopWindows,
    EnumDesktopsW, GetUserObjectInformationW, HDESK, OpenDesktopW, OpenWindowStationW, UOI_NAME,
};
use windows::Win32::System::Threading::{
    CreateProcessW, OpenProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_TERMINATE,
    STARTF_USESHOWWINDOW, STARTUPINFOW, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, SW_SHOW, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDENUMPROC,
};

const DESKTOP_ALL_ACCESS: u32 = 0x000F_01FF;
const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn platform_err(what: &str) -> CoreError {
    CoreError::Platform(format!("{what}: {}", std::io::Error::last_os_error()))
}

/// A private desktop in the current window station (`WinSta0`).
///
/// The handle is stored as an integer so `Desktop` is `Send + Sync`.
pub struct Desktop {
    name: String,
    handle: isize,
}

impl Desktop {
    /// Create a private desktop with the given name.
    pub fn create(name: &str) -> Result<Self> {
        if name.is_empty() || name.contains('\\') {
            return Err(CoreError::InvalidInput(format!("invalid desktop name: {name:?}")));
        }
        let name_w = wide(name);
        let handle = unsafe {
            CreateDesktopW(
                windows::core::PCWSTR(name_w.as_ptr()),
                windows::core::PCWSTR::null(),
                None,
                DESKTOP_CONTROL_FLAGS(0),
                DESKTOP_ALL_ACCESS,
                None,
            )
        }
        .map_err(|e| CoreError::Platform(format!("CreateDesktopW({name}): {e}")))?;
        Ok(Self { name: name.to_string(), handle: handle.0 as isize })
    }

    /// Open an existing desktop in the caller's window station by name.
    ///
    /// Used to attach to a desktop created by another process (for example a
    /// task desktop owned by `vdmcp-harness`'s inner server). Fails when no
    /// desktop with that name exists in the current window station, or when
    /// the caller lacks access to it.
    pub fn open(name: &str) -> Result<Self> {
        if name.is_empty() || name.contains('\\') {
            return Err(CoreError::InvalidInput(format!("invalid desktop name: {name:?}")));
        }
        let name_w = wide(name);
        let handle = unsafe {
            OpenDesktopW(
                windows::core::PCWSTR(name_w.as_ptr()),
                DESKTOP_CONTROL_FLAGS(0),
                false,
                DESKTOP_ALL_ACCESS,
            )
        }
        .map_err(|e| CoreError::Platform(format!("OpenDesktopW({name}): {e}")))?;
        Ok(Self { name: name.to_string(), handle: handle.0 as isize })
    }

    /// A process-unique desktop name built from a monotonic counter.
    pub fn unique_name(prefix: &str) -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("{prefix}-{}-{n}", std::process::id())
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The fully qualified `lpDesktop` value: `WinSta0\<name>`.
    pub fn qualified_name(&self) -> String {
        format!("WinSta0\\{}", self.name)
    }

    fn raw(&self) -> HDESK {
        HDESK(self.handle as *mut c_void)
    }

    /// Read the desktop's name back from its handle to prove it is a desktop.
    pub fn verify(&self) -> Result<String> {
        let mut buf = [0u16; 256];
        let mut needed = 0u32;
        unsafe {
            GetUserObjectInformationW(
                HANDLE(self.handle as *mut c_void),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * 2) as u32,
                Some(&mut needed),
            )
        }
        .map_err(|e| CoreError::Platform(format!("GetUserObjectInformationW: {e}")))?;
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Ok(String::from_utf16_lossy(&buf[..n]))
    }

    /// Launch a program on this desktop and return its process id.
    ///
    /// `exe` must be an absolute path; a bare name fails with ERROR_FILE_NOT_FOUND
    /// on a non-default desktop.
    pub fn launch(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        if !exe.is_absolute() {
            return Err(CoreError::InvalidInput(format!(
                "executable path must be absolute: {}",
                exe.display()
            )));
        }
        let exe_s = exe.to_string_lossy().into_owned();
        let mut app_w = wide(&exe_s);
        let mut cmd = format!("\"{exe_s}\"");
        for a in args {
            cmd.push(' ');
            if a.contains(' ') || a.is_empty() {
                cmd.push('"');
                cmd.push_str(&a.replace('"', "\\\""));
                cmd.push('"');
            } else {
                cmd.push_str(a);
            }
        }
        let mut cmd_w = wide(&cmd);
        let cwd_s = cwd.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| {
            exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| ".".into())
        });
        let cwd_w = wide(&cwd_s);
        let mut desktop_w = wide(&self.qualified_name());

        let mut si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: windows::core::PWSTR(desktop_w.as_mut_ptr()),
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_SHOW.0 as u16,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(
                windows::core::PCWSTR(app_w.as_mut_ptr()),
                Some(windows::core::PWSTR(cmd_w.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                windows::core::PCWSTR(cwd_w.as_ptr()),
                &si,
                &mut pi,
            )
        }
        .map_err(|e| CoreError::Platform(format!("CreateProcessW({exe_s}): {e}")))?;
        let pid = pi.dwProcessId;
        unsafe {
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        // Keep the buffers alive past the call.
        let _ = (&mut si, app_w.len(), cmd_w.len());
        Ok(pid)
    }

    /// Every top-level window on this desktop.
    ///
    /// Quirk measured on Windows 11 (10.0.28020): `EnumDesktopWindows` on a
    /// freshly created desktop that has **no windows yet** returns FALSE with
    /// ERROR_INVALID_HANDLE (6) instead of succeeding with zero iterations.
    /// Once any window exists it works normally. So an empty result is treated
    /// as "no windows" rather than an error.
    pub fn windows(&self) -> Result<Vec<WindowInfo>> {
        let mut list: Vec<WindowInfo> = Vec::new();
        let res = unsafe {
            EnumDesktopWindows(
                Some(self.raw()),
                Some(enum_proc),
                LPARAM(&mut list as *mut Vec<WindowInfo> as isize),
            )
        };
        match res {
            Ok(()) => Ok(list),
            Err(_) if list.is_empty() => Ok(list),
            Err(e) => Err(CoreError::Platform(format!("EnumDesktopWindows: {e}"))),
        }
    }

    /// Visible, non-empty top-level windows on this desktop (what callers
    /// and the monitor stage want to see). See [`is_visible_window`].
    pub fn visible_windows(&self) -> Result<Vec<WindowInfo>> {
        Ok(self.windows()?.into_iter().filter(is_visible_window).collect())
    }

    /// Windows belonging to one process, largest first.
    pub fn windows_of(&self, pid: u32) -> Result<Vec<WindowInfo>> {
        let mut list: Vec<WindowInfo> = self.windows()?.into_iter().filter(|w| w.pid == pid).collect();
        list.sort_by_key(|w| std::cmp::Reverse(w.rect.area()));
        Ok(list)
    }

    /// Wait until `pid` owns a window with a non-trivial size.
    pub fn wait_for_window(&self, pid: u32, timeout: Duration) -> Result<Option<WindowInfo>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(w) = self
                .windows_of(pid)?
                .into_iter()
                .find(|w| w.rect.width() > 40 && w.rect.height() > 40)
            {
                return Ok(Some(w));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Capture a window's pixels while it sits on this (inactive) desktop.
    ///
    /// `PrintWindow(PW_RENDERFULLCONTENT)` asks the window to render itself, so
    /// it works even when the desktop is not composited.
    pub fn capture(&self, hwnd: i64) -> Result<Frame> {
        capture_window(hwnd)
    }

    /// Post a mouse-move message in client coordinates.
    pub fn move_client(&self, hwnd: i64, x: i32, y: i32) -> Result<()> {
        post(hwnd, WM_MOUSEMOVE, 0, pack_xy(x, y))
    }

    /// Post a click in client coordinates.
    pub fn click_client(&self, hwnd: i64, x: i32, y: i32, button: MouseButton) -> Result<()> {
        let pos = pack_xy(x, y);
        let (down, up, flag): (u32, u32, usize) = match button {
            MouseButton::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0x0001),
            MouseButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0x0002),
        };
        post(hwnd, WM_MOUSEMOVE, 0, pos)?;
        post(hwnd, down, flag, pos)?;
        post(hwnd, up, 0, pos)
    }

    /// Type text by posting one `WM_CHAR` per character (never `WM_KEYDOWN`).
    /// A newline is sent as `\r`.
    pub fn type_text(&self, hwnd: i64, text: &str) -> Result<usize> {
        let mut sent = 0usize;
        for c in text.chars() {
            let ch = if c == '\n' { '\r' } else { c };
            post(hwnd, WM_CHAR, ch as usize, 1)?;
            sent += 1;
        }
        Ok(sent)
    }

    /// Post a single `WM_KEYDOWN` for a named key (e.g. `enter`, `tab`, `a`).
    pub fn press_key(&self, hwnd: i64, key: &str) -> Result<()> {
        let vk = parse_vk(key)
            .ok_or_else(|| CoreError::InvalidInput(format!("unknown key name: {key:?}")))?;
        post(hwnd, WM_KEYDOWN, vk as usize, 1)
    }

    /// Post a `WM_KEYUP` for a named key.
    pub fn release_key(&self, hwnd: i64, key: &str) -> Result<()> {
        let vk = parse_vk(key)
            .ok_or_else(|| CoreError::InvalidInput(format!("unknown key name: {key:?}")))?;
        post(hwnd, WM_KEYUP, vk as usize, 1)
    }

    /// Terminate a process started on this desktop.
    pub fn kill(pid: u32) -> Result<()> {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, false, pid)
                .map_err(|e| CoreError::Platform(format!("OpenProcess({pid}): {e}")))?;
            let res = TerminateProcess(h, 1).map_err(|e| CoreError::Platform(format!("TerminateProcess({pid}): {e}")));
            let _ = CloseHandle(h);
            res
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseDesktop(self.raw());
        }
    }
}

fn post(hwnd: i64, msg: u32, wparam: usize, lparam: isize) -> Result<()> {
    unsafe {
        PostMessageW(Some(HWND(hwnd as *mut c_void)), msg, WPARAM(wparam), LPARAM(lparam))
    }
    .map_err(|e| CoreError::Platform(format!("PostMessageW(0x{hwnd:x}, 0x{msg:x}): {e}")))
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = unsafe { &mut *(lparam.0 as *mut Vec<WindowInfo>) };
    if let Some(info) = unsafe { window_info(hwnd) } {
        list.push(info);
    }
    TRUE
}

unsafe fn window_class(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

unsafe fn window_info(hwnd: HWND) -> Option<WindowInfo> {
    unsafe {
        // Per-thread IME / input-indicator helper windows (e.g. `IME`,
        // `MSCTFIME UI`, `UAC_InputIndicatorOverlayWnd`) are visible, 50×50
        // and owned by the app's own process; they are never app windows.
        if is_system_helper_window_class(&window_class(hwnd)) {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let len = GetWindowTextLengthW(hwnd);
        let mut buf = vec![0u16; (len.max(0) as usize) + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        Some(WindowInfo {
            hwnd: hwnd.0 as isize as i64,
            pid,
            title,
            rect: Rect { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom },
            visible: IsWindowVisible(hwnd).as_bool(),
        })
    }
}

/// Capture any window by handle, whatever desktop it lives on.
fn capture_window(hwnd: i64) -> Result<Frame> {
    let hwnd = HWND(hwnd as *mut c_void);
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).map_err(|e| CoreError::Platform(format!("GetWindowRect: {e}")))?;
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return Err(CoreError::InvalidInput("window has no area to capture".into()));
        }
        let screen = GetWindowDC(Some(hwnd));
        if screen.is_invalid() {
            return Err(platform_err("GetWindowDC"));
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.is_invalid() {
            ReleaseDC(Some(hwnd), screen);
            return Err(platform_err("CreateCompatibleDC"));
        }
        let bmp = CreateCompatibleBitmap(screen, w, h);
        if bmp.is_invalid() {
            let err = platform_err("CreateCompatibleBitmap");
            let _ = DeleteDC(mem);
            ReleaseDC(Some(hwnd), screen);
            return Err(err);
        }
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let ok = PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));
        if !ok.as_bool() {
            let err = platform_err("PrintWindow");
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            ReleaseDC(Some(hwnd), screen);
            return Err(err);
        }
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        let lines = GetDIBits(mem, bmp, 0, h as u32, Some(bgra.as_mut_ptr() as *mut c_void), &mut bmi, DIB_RGB_COLORS);
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(Some(hwnd), screen);
        if lines == 0 {
            return Err(platform_err("GetDIBits"));
        }
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        Ok(Frame { width: w as u32, height: h as u32, rgba: bgra })
    }
}

/// Desktops in the current window station (diagnostics).
pub fn station_desktops() -> Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    unsafe extern "system" fn cb(lpszdesktop: windows::core::PCWSTR, lparam: LPARAM) -> BOOL {
        unsafe {
            let names = &mut *(lparam.0 as *mut Vec<String>);
            if !lpszdesktop.is_null() {
                let len = (0..).take_while(|i| *lpszdesktop.0.add(*i) != 0).count();
                names.push(String::from_utf16_lossy(std::slice::from_raw_parts(lpszdesktop.0, len)));
            }
        }
        TRUE
    }
    unsafe {
        let station_name = wide("WinSta0");
        let station = OpenWindowStationW(windows::core::PCWSTR(station_name.as_ptr()), false, 0x0003)
            .map_err(|e| CoreError::Platform(format!("OpenWindowStationW: {e}")))?;
        let res = EnumDesktopsW(Some(station), Some(cb), LPARAM(&mut names as *mut Vec<String> as isize));
        let _ = CloseWindowStation(station);
        res.map_err(|e| CoreError::Platform(format!("EnumDesktopsW: {e}")))?;
    }
    Ok(names)
}

/// Top-level windows on the calling thread's (the user's) desktop.
pub fn current_desktop_windows() -> Result<Vec<WindowInfo>> {
    let mut list: Vec<WindowInfo> = Vec::new();
    unsafe { EnumWindows(Some(enum_proc), LPARAM(&mut list as *mut Vec<WindowInfo> as isize)) }
        .map_err(|e| CoreError::Platform(format!("EnumWindows: {e}")))?;
    Ok(list)
}

/// Mute unused-import warnings for constants referenced only via raw values.
#[allow(dead_code)]
fn _keep(_: WNDENUMPROC) {}
