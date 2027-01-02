// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//!
//! macOS implementation: **shared-desktop** semantics.
//!
//! macOS has no `CreateDesktopW` equivalent: a regular process cannot create a
//! hidden desktop object, so a VDMCP "desktop" here is a named session entry in
//! a per-user registry (`$TMPDIR/vdmcp-desktops/<name>.desk`) that records the
//! processes launched on it. Those processes run on the **current user
//! desktop** (their windows are visible); VDMCP only drives them:
//!
//! - enumeration: `CGWindowListCopyWindowInfo` filtered to the desktop's pids
//! - capture: `screencapture -l <window id>` (needs Screen Recording)
//! - input: `CGEventPostToPid` (never moves the hardware pointer; needs
//!   Accessibility for the posting process)
//! - UI trees live in `vdmcp-uia` (`AXUIElement`, also needs Accessibility)
//!
//! This is not an isolation boundary: the apps share the user's desktop, files
//! and network. TCC permissions cannot be granted programmatically; the user
//! grants them once in System Settings → Privacy & Security.

use crate::{CoreError, Frame, MouseButton, Permissions, Rect, Result, WindowInfo, is_visible_window};
use std::ffi::{CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFIndex = isize;
type CFTypeID = usize;
type Boolean = u8;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT64_TYPE: c_int = 4;
const K_CF_NUMBER_DOUBLE_TYPE: c_int = 6;

const K_CG_WINDOW_LIST_OPTION_ALL: u32 = 0;
const K_CG_NULL_WINDOW_ID: u32 = 0;

const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;

const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;

// CGEventPostToPid skips the window server, so AppKit drops pointer events that
// carry no window address. The undocumented fields 51/58 plus the HID source
// state relabel (45) are what make background clicks land; see
// `stamp_window_event`.
const K_CG_EVENT_SOURCE_STATE_PRIVATE: i32 = -1;
const K_CG_EVENT_SOURCE_STATE_HID: i64 = 1;
const K_CG_EVENT_TARGET_PID_FIELD: u32 = 40;
const K_CG_EVENT_SOURCE_STATE_FIELD: u32 = 45;
const K_CG_EVENT_TARGET_WINDOW_FIELD: u32 = 51;
const K_CG_EVENT_WINDOW_ROUTING_FIELD: u32 = 58;
const K_CG_MOUSE_WINDOW_UNDER_POINTER_FIELD: u32 = 91;
const K_CG_MOUSE_WINDOW_HANDLER_FIELD: u32 = 92;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: c_double,
    y: c_double,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: c_double,
    height: c_double,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    fn CFStringGetTypeID() -> CFTypeID;
    fn CFNumberGetTypeID() -> CFTypeID;
    fn CFBooleanGetTypeID() -> CFTypeID;
    fn CFStringCreateWithCString(alloc: CFTypeRef, c_str: *const c_char, encoding: u32) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
    fn CFStringGetCString(the_string: CFStringRef, buffer: *mut c_char, buffer_size: CFIndex, encoding: u32) -> Boolean;
    fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: CFTypeRef, the_type: c_int, value_ptr: *mut c_void) -> Boolean;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> Boolean;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
    fn CGEventCreateMouseEvent(
        source: CFTypeRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CFTypeRef;
    fn CGEventCreateKeyboardEvent(source: CFTypeRef, virtual_key: u16, key_down: bool) -> CFTypeRef;
    fn CGEventKeyboardSetUnicodeString(event: CFTypeRef, string_length: usize, unicode_string: *const u16);
    fn CGEventPostToPid(pid: i32, event: CFTypeRef);
    fn CGEventSourceCreate(state_id: i32) -> CFTypeRef;
    fn CGEventSetIntegerValueField(event: CFTypeRef, field: u32, value: i64);
    fn CGEventSetFlags(event: CFTypeRef, flags: u64);
    fn CGPreflightScreenCaptureAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> Boolean;
}

#[link(name = "System")]
unsafe extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
}

const SIGKILL: c_int = 9;

/// An owned CoreFoundation string used as an attribute/dictionary key.
struct CfKey(CFStringRef);

impl CfKey {
    fn new(s: &str) -> Option<Self> {
        let c = CString::new(s).ok()?;
        let r = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) };
        if r.is_null() { None } else { Some(Self(r)) }
    }
}

impl Drop for CfKey {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

unsafe fn cf_string_to_rust(s: CFStringRef) -> Option<String> {
    if s.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(s) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(s);
        let max = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8);
        if max < 0 {
            return None;
        }
        let mut buf = vec![0u8; (max as usize) + 1];
        let ok = CFStringGetCString(s, buf.as_mut_ptr() as *mut c_char, buf.len() as CFIndex, K_CF_STRING_ENCODING_UTF8);
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

unsafe fn cf_get_string(dict: CFDictionaryRef, key: &str) -> Option<String> {
    let k = CfKey::new(key)?;
    unsafe {
        let v = CFDictionaryGetValue(dict, k.0);
        if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
            return None;
        }
        cf_string_to_rust(v)
    }
}

unsafe fn cf_get_i64(dict: CFDictionaryRef, key: &str) -> Option<i64> {
    let k = CfKey::new(key)?;
    unsafe {
        let v = CFDictionaryGetValue(dict, k.0);
        if v.is_null() {
            return None;
        }
        let t = CFGetTypeID(v);
        if t == CFNumberGetTypeID() {
            let mut n: i64 = 0;
            if CFNumberGetValue(v, K_CF_NUMBER_SINT64_TYPE, &mut n as *mut i64 as *mut c_void) != 0 {
                return Some(n);
            }
        } else if t == CFBooleanGetTypeID() {
            return Some(i64::from(CFBooleanGetValue(v) != 0));
        }
        None
    }
}

unsafe fn cf_get_f64(dict: CFDictionaryRef, key: &str) -> Option<f64> {
    let k = CfKey::new(key)?;
    unsafe {
        let v = CFDictionaryGetValue(dict, k.0);
        if v.is_null() {
            return None;
        }
        if CFGetTypeID(v) != CFNumberGetTypeID() {
            return None;
        }
        let mut n: f64 = 0.0;
        if CFNumberGetValue(v, K_CF_NUMBER_DOUBLE_TYPE, &mut n as *mut f64 as *mut c_void) != 0 {
            return Some(n);
        }
        None
    }
}

unsafe fn cf_get_bool(dict: CFDictionaryRef, key: &str) -> Option<bool> {
    let k = CfKey::new(key)?;
    unsafe {
        let v = CFDictionaryGetValue(dict, k.0);
        if v.is_null() {
            return None;
        }
        if CFGetTypeID(v) == CFBooleanGetTypeID() {
            return Some(CFBooleanGetValue(v) != 0);
        }
        None
    }
}

/// Normal (layer 0) windows known to WindowServer, one entry per window.
fn list_windows() -> Vec<WindowInfo> {
    let mut out = Vec::new();
    unsafe {
        let arr = CGWindowListCopyWindowInfo(K_CG_WINDOW_LIST_OPTION_ALL, K_CG_NULL_WINDOW_ID);
        if arr.is_null() {
            return out;
        }
        let count = CFArrayGetCount(arr);
        let bounds_key = CfKey::new("kCGWindowBounds");
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(arr, i) as CFDictionaryRef;
            if dict.is_null() {
                continue;
            }
            // Only normal application windows: skip menu bar, Dock, overlays...
            let layer = cf_get_i64(dict, "kCGWindowLayer").unwrap_or(0);
            if layer != 0 {
                continue;
            }
            let number = cf_get_i64(dict, "kCGWindowNumber").unwrap_or(0);
            if number <= 0 {
                continue;
            }
            let pid = cf_get_i64(dict, "kCGWindowOwnerPID").unwrap_or(0);
            if pid <= 0 {
                continue;
            }
            let Some(bkey) = &bounds_key else { continue };
            let bounds = CFDictionaryGetValue(dict, bkey.0) as CFDictionaryRef;
            if bounds.is_null() {
                continue;
            }
            let mut r = CGRect::default();
            if !CGRectMakeWithDictionaryRepresentation(bounds, &mut r) {
                continue;
            }
            let onscreen = cf_get_bool(dict, "kCGWindowIsOnscreen").unwrap_or(false);
            let alpha = cf_get_f64(dict, "kCGWindowAlpha").unwrap_or(1.0);
            let title = cf_get_string(dict, "kCGWindowName").unwrap_or_default();
            out.push(WindowInfo {
                hwnd: number,
                pid: pid as u32,
                title,
                rect: Rect {
                    left: r.origin.x.round() as i32,
                    top: r.origin.y.round() as i32,
                    right: (r.origin.x + r.size.width).round() as i32,
                    bottom: (r.origin.y + r.size.height).round() as i32,
                },
                visible: onscreen && alpha > 0.0,
            });
        }
        CFRelease(arr);
    }
    out
}

// ---------------------------------------------------------------------------
// Desktop registry
// ---------------------------------------------------------------------------

fn registry_dir() -> PathBuf {
    std::env::temp_dir().join("vdmcp-desktops")
}

fn registry_path(name: &str) -> PathBuf {
    registry_dir().join(format!("{name}.desk"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Registry {
    owner: u32,
    pids: Vec<u32>,
}

fn write_registry(path: &Path, reg: &Registry) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut body = format!("owner {}\n", reg.owner);
    for pid in &reg.pids {
        body.push_str(&format!("pid {pid}\n"));
    }
    let tmp = path.with_extension(format!("desk.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn read_registry(path: &Path) -> Option<Registry> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut owner: Option<u32> = None;
    let mut pids = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("owner"), Some(v)) => owner = v.parse().ok(),
            (Some("pid"), Some(v)) => {
                if let Ok(p) = v.parse::<u32>() {
                    if !pids.contains(&p) {
                        pids.push(p);
                    }
                }
            }
            _ => {}
        }
    }
    Some(Registry { owner: owner?, pids })
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    let r = unsafe { kill(pid as c_int, 0) };
    // EPERM (1) means the process exists but is owned by another user.
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(1)
}

/// A macOS "desktop": a named registry of the processes launched on it.
///
/// The processes themselves run on the user's shared desktop. The handle is
/// `Send + Sync`; the process list is shared through the registry file so an
/// attached handle (`open`) sees processes launched by the owner.
pub struct Desktop {
    name: String,
    path: PathBuf,
    owner: bool,
    owner_pid: u32,
    pids: Mutex<Vec<u32>>,
}

impl Desktop {
    /// Create a desktop registry entry. Fails when a live desktop with the same
    /// name already exists; a stale entry (dead owner) is replaced.
    pub fn create(name: &str) -> Result<Self> {
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return Err(CoreError::InvalidInput(format!("invalid desktop name: {name:?}")));
        }
        let path = registry_path(name);
        if let Some(reg) = read_registry(&path) {
            if pid_alive(reg.owner) {
                return Err(CoreError::Platform(format!("desktop {name:?} already exists (owner pid {})", reg.owner)));
            }
        }
        let me = std::process::id();
        let d = Self {
            name: name.to_string(),
            path,
            owner: true,
            owner_pid: me,
            pids: Mutex::new(Vec::new()),
        };
        d.persist()?;
        Ok(d)
    }

    /// Open an existing desktop registry entry created by another (live)
    /// process. Used by `vd_attach` and by the task harness for named desktops.
    pub fn open(name: &str) -> Result<Self> {
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return Err(CoreError::InvalidInput(format!("invalid desktop name: {name:?}")));
        }
        let path = registry_path(name);
        let reg = read_registry(&path).ok_or_else(|| {
            CoreError::Platform(format!("no such desktop: {name} (no vdmcp desktop registry entry; is it still open?)"))
        })?;
        if !pid_alive(reg.owner) {
            return Err(CoreError::Platform(format!("desktop {name:?} is stale: owner pid {} is no longer running", reg.owner)));
        }
        Ok(Self {
            name: name.to_string(),
            path,
            owner: false,
            owner_pid: reg.owner,
            pids: Mutex::new(reg.pids),
        })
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

    /// On macOS there is no window station: the qualified name is the plain
    /// desktop name.
    pub fn qualified_name(&self) -> String {
        self.name.clone()
    }

    fn persist(&self) -> Result<()> {
        let pids = self.pids.lock().map(|g| g.clone()).unwrap_or_default();
        write_registry(&self.path, &Registry { owner: self.owner_pid, pids })
    }

    /// Re-read the registry written by the owner so an attached handle sees the
    /// current process list.
    fn pids(&self) -> Vec<u32> {
        if let Some(reg) = read_registry(&self.path) {
            if let Ok(mut g) = self.pids.lock() {
                *g = reg.pids.clone();
            }
            return reg.pids;
        }
        self.pids.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Read the registry entry back: proves the entry exists and names the
    /// desktop this handle points at.
    pub fn verify(&self) -> Result<String> {
        let reg = read_registry(&self.path)
            .ok_or_else(|| CoreError::Platform(format!("desktop registry entry {} is missing", self.path.display())))?;
        if self.owner && reg.owner != self.owner_pid {
            return Err(CoreError::Platform(format!(
                "desktop {} owner mismatch: registry says {}, expected {}",
                self.name, reg.owner, self.owner_pid
            )));
        }
        Ok(self.name.clone())
    }

    /// Launch a program on the shared desktop and return its process id.
    ///
    /// The child inherits the user's desktop (there is no `lpDesktop` on macOS);
    /// the pid is recorded in the desktop registry so `windows()` filters to it.
    pub fn launch(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        if !exe.is_absolute() {
            return Err(CoreError::InvalidInput(format!("executable path must be absolute: {}", exe.display())));
        }
        self.verify()?;
        let mut cmd = std::process::Command::new(exe);
        cmd.args(args);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn()?;
        let pid = child.id();
        // Reap the child when it exits. Without this the killed probe stays a
        // zombie of this process and `kill(pid, 0)` keeps reporting it alive.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        {
            let mut g = self.pids.lock().map_err(|_| CoreError::Platform("desktop pid list poisoned".into()))?;
            if !g.contains(&pid) {
                g.push(pid);
            }
        }
        self.persist()?;
        Ok(pid)
    }

    /// Top-level (layer 0) windows owned by the processes launched on this
    /// desktop.
    pub fn windows(&self) -> Result<Vec<WindowInfo>> {
        let pids = self.pids();
        Ok(list_windows().into_iter().filter(|w| pids.contains(&w.pid)).collect())
    }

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
            if let Some(w) = self.windows_of(pid)?.into_iter().find(|w| w.rect.width() > 40 && w.rect.height() > 40) {
                return Ok(Some(w));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn window_by_id(&self, hwnd: i64) -> Result<WindowInfo> {
        list_windows()
            .into_iter()
            .find(|w| w.hwnd == hwnd)
            .ok_or_else(|| CoreError::Platform(format!("window 0x{hwnd:x} not found in CGWindowList")))
    }

    /// Capture a window as RGBA8.
    ///
    /// Uses `/usr/sbin/screencapture -l <window id> -x -o` and decodes the PNG.
    /// Requires the **Screen Recording** TCC permission for the calling app.
    pub fn capture(&self, hwnd: i64) -> Result<Frame> {
        if !unsafe { CGPreflightScreenCaptureAccess() } {
            return Err(CoreError::Platform(
                "Screen Recording permission not granted: enable it for the app running vdmcp in System Settings → Privacy & Security → Screen Recording (then restart it)".into(),
            ));
        }
        let win = self.window_by_id(hwnd)?;
        if win.rect.width() <= 0 || win.rect.height() <= 0 {
            return Err(CoreError::InvalidInput("window has no area to capture".into()));
        }
        let path = std::env::temp_dir().join(format!(
            "vdmcp-capture-{}-{}-{}.png",
            std::process::id(),
            hwnd,
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
        ));
        let output = std::process::Command::new("/usr/sbin/screencapture")
            .arg("-x")
            .arg("-o")
            .arg("-t")
            .arg("png")
            .arg("-l")
            .arg(hwnd.to_string())
            .arg(&path)
            .output()
            .map_err(|e| CoreError::Platform(format!("run screencapture: {e}")))?;
        let bytes = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        if !output.status.success() || bytes.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::Platform(format!(
                "screencapture failed for window 0x{hwnd:x}: status={} stderr={} (Screen Recording permission required for on-screen windows)",
                output.status,
                stderr.trim()
            )));
        }
        decode_png(&bytes)
    }

    fn post_mouse(&self, hwnd: i64, x: i32, y: i32, events: &[(u32, u32)]) -> Result<()> {
        let win = self.window_by_id(hwnd)?;
        let point = CGPoint { x: f64::from(win.rect.left) + f64::from(x), y: f64::from(win.rect.top) + f64::from(y) };
        unsafe {
            let source = CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_PRIVATE);
            for &(kind, button) in events {
                let ev = CGEventCreateMouseEvent(source, kind, point, button);
                if ev.is_null() {
                    if !source.is_null() {
                        CFRelease(source);
                    }
                    return Err(CoreError::Platform(format!("CGEventCreateMouseEvent({kind}) returned null")));
                }
                stamp_window_event(ev, win.pid, win.hwnd);
                CGEventPostToPid(win.pid as i32, ev);
                CFRelease(ev);
            }
            if !source.is_null() {
                CFRelease(source);
            }
        }
        Ok(())
    }

    /// Post a mouse move to the window's process at client coordinates
    /// (frame-relative, top-left origin).
    pub fn move_client(&self, hwnd: i64, x: i32, y: i32) -> Result<()> {
        self.post_mouse(hwnd, x, y, &[(K_CG_EVENT_MOUSE_MOVED, K_CG_MOUSE_BUTTON_LEFT)])
    }

    /// Post a mouse click to the window's process at client coordinates
    /// (frame-relative, top-left origin). Never warps the hardware pointer.
    pub fn click_client(&self, hwnd: i64, x: i32, y: i32, button: MouseButton) -> Result<()> {
        let (down, up, btn) = match button {
            MouseButton::Left => (K_CG_EVENT_LEFT_MOUSE_DOWN, K_CG_EVENT_LEFT_MOUSE_UP, K_CG_MOUSE_BUTTON_LEFT),
            MouseButton::Right => (K_CG_EVENT_RIGHT_MOUSE_DOWN, K_CG_EVENT_RIGHT_MOUSE_UP, K_CG_MOUSE_BUTTON_RIGHT),
        };
        self.post_mouse(
            hwnd,
            x,
            y,
            &[(K_CG_EVENT_MOUSE_MOVED, btn), (down, btn), (up, btn)],
        )
    }

    fn post_key_unicode(&self, hwnd: i64, units: &[u16]) -> Result<()> {
        let win = self.window_by_id(hwnd)?;
        unsafe {
            let source = CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_PRIVATE);
            for down in [true, false] {
                let ev = CGEventCreateKeyboardEvent(source, 0, down);
                if ev.is_null() {
                    if !source.is_null() {
                        CFRelease(source);
                    }
                    return Err(CoreError::Platform("CGEventCreateKeyboardEvent returned null".into()));
                }
                CGEventKeyboardSetUnicodeString(ev, units.len(), units.as_ptr());
                CGEventSetFlags(ev, 0);
                CGEventSetIntegerValueField(ev, K_CG_EVENT_TARGET_PID_FIELD, i64::from(win.pid));
                CGEventPostToPid(win.pid as i32, ev);
                CFRelease(ev);
            }
            if !source.is_null() {
                CFRelease(source);
            }
        }
        Ok(())
    }

    /// Type text with per-process Unicode keyboard events.
    pub fn type_text(&self, hwnd: i64, text: &str) -> Result<usize> {
        if text.is_empty() {
            return Ok(0);
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        self.post_key_unicode(hwnd, &units)?;
        Ok(text.chars().count())
    }

    /// Post a key-down event for a named key (e.g. `enter`, `tab`, `a`).
    pub fn press_key(&self, hwnd: i64, key: &str) -> Result<()> {
        self.post_named_key(hwnd, key, true)
    }

    /// Post a key-up event for a named key.
    pub fn release_key(&self, hwnd: i64, key: &str) -> Result<()> {
        self.post_named_key(hwnd, key, false)
    }

    fn post_named_key(&self, hwnd: i64, key: &str, down: bool) -> Result<()> {
        let code = keycode(key).ok_or_else(|| CoreError::InvalidInput(format!("unknown key name: {key:?}")))?;
        let win = self.window_by_id(hwnd)?;
        unsafe {
            let source = CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_PRIVATE);
            let ev = CGEventCreateKeyboardEvent(source, code, down);
            if ev.is_null() {
                if !source.is_null() {
                    CFRelease(source);
                }
                return Err(CoreError::Platform("CGEventCreateKeyboardEvent returned null".into()));
            }
            CGEventSetFlags(ev, 0);
            CGEventSetIntegerValueField(ev, K_CG_EVENT_TARGET_PID_FIELD, i64::from(win.pid));
            CGEventPostToPid(win.pid as i32, ev);
            CFRelease(ev);
            if !source.is_null() {
                CFRelease(source);
            }
        }
        Ok(())
    }

    /// Terminate a process launched on this desktop (`SIGKILL`).
    pub fn kill(pid: u32) -> Result<()> {
        if pid == 0 || pid > i32::MAX as u32 {
            return Err(CoreError::InvalidInput(format!("invalid pid {pid}")));
        }
        let r = unsafe { kill(pid as c_int, SIGKILL) };
        if r == 0 {
            Ok(())
        } else {
            Err(CoreError::Platform(format!("kill({pid}, SIGKILL): {}", std::io::Error::last_os_error())))
        }
    }
}

/// Address a pointer event to one window of one process.
///
/// `CGEventPostToPid` bypasses the window server, so AppKit has no window to
/// deliver the event to unless the event names it. Measured against a
/// background AppKit app on macOS 26:
///
/// * fields 51 (target window number) and 58 (window-addressed routing) must
///   both be set; either alone or neither delivers nothing;
/// * fields 40 (target pid), 91/92 (window under pointer / window able to
///   handle the event) round out the documented-adjacent address;
/// * field 45 must be relabelled to the HID system state: a private event
///   source stamps its own state id that the receiver cannot resolve, and the
///   event is dropped;
/// * the event location stays global top-left screen coordinates.
unsafe fn stamp_window_event(event: CFTypeRef, pid: u32, window_id: i64) {
    unsafe {
        CGEventSetIntegerValueField(event, K_CG_EVENT_TARGET_PID_FIELD, i64::from(pid));
        CGEventSetIntegerValueField(event, K_CG_EVENT_SOURCE_STATE_FIELD, K_CG_EVENT_SOURCE_STATE_HID);
        CGEventSetIntegerValueField(event, K_CG_EVENT_TARGET_WINDOW_FIELD, window_id);
        CGEventSetIntegerValueField(event, K_CG_EVENT_WINDOW_ROUTING_FIELD, 1);
        CGEventSetIntegerValueField(event, K_CG_MOUSE_WINDOW_UNDER_POINTER_FIELD, window_id);
        CGEventSetIntegerValueField(event, K_CG_MOUSE_WINDOW_HANDLER_FIELD, window_id);
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if self.owner {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// macOS virtual key codes (ANSI layout) for named keys and single characters.
fn keycode(name: &str) -> Option<u16> {
    let lower = name.trim().to_ascii_lowercase();
    let code: u16 = match lower.as_str() {
        "enter" | "return" => 36,
        "tab" => 48,
        "space" => 49,
        "backspace" | "back" => 51,
        "escape" | "esc" => 53,
        "delete" | "del" => 117,
        "home" => 115,
        "end" => 119,
        "pageup" | "pgup" => 116,
        "pagedown" | "pgdn" => 121,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "a" => 0,
        "s" => 1,
        "d" => 2,
        "f" => 3,
        "h" => 4,
        "g" => 5,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "b" => 11,
        "q" => 12,
        "w" => 13,
        "e" => 14,
        "r" => 15,
        "y" => 16,
        "t" => 17,
        "1" => 18,
        "2" => 19,
        "3" => 20,
        "4" => 21,
        "6" => 22,
        "5" => 23,
        "9" => 25,
        "7" => 26,
        "-" => 27,
        "8" => 28,
        "0" => 29,
        "o" => 31,
        "u" => 32,
        "i" => 34,
        "p" => 35,
        "l" => 37,
        "j" => 38,
        "k" => 40,
        "," => 43,
        "/" => 44,
        "n" => 45,
        "m" => 46,
        "." => 47,
        _ => return None,
    };
    Some(code)
}

/// Decode a PNG (RGB/RGBA/greyscale, 8-bit after `png` normalisation) to RGBA8.
fn decode_png(bytes: &[u8]) -> Result<Frame> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| CoreError::Platform(format!("decode capture png header: {e}")))?;
    let size = reader.output_buffer_size().ok_or_else(|| CoreError::Platform("capture png too large".into()))?;
    let mut buf = vec![0u8; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| CoreError::Platform(format!("decode capture png: {e}")))?;
    let (w, h) = (info.width, info.height);
    let pixels = &buf[..info.buffer_size()];
    let n = (w as usize) * (h as usize);
    let mut rgba = Vec::with_capacity(n * 4);
    match info.color_type {
        png::ColorType::Rgba => {
            if pixels.len() < n * 4 {
                return Err(CoreError::Platform("capture png: short RGBA buffer".into()));
            }
            rgba.extend_from_slice(&pixels[..n * 4]);
        }
        png::ColorType::Rgb => {
            if pixels.len() < n * 3 {
                return Err(CoreError::Platform("capture png: short RGB buffer".into()));
            }
            for px in pixels[..n * 3].chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            if pixels.len() < n {
                return Err(CoreError::Platform("capture png: short greyscale buffer".into()));
            }
            for &g in &pixels[..n] {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if pixels.len() < n * 2 {
                return Err(CoreError::Platform("capture png: short greyscale+alpha buffer".into()));
            }
            for px in pixels[..n * 2].chunks_exact(2) {
                rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
        }
        other => {
            return Err(CoreError::Platform(format!("capture png: unsupported colour type {other:?}")));
        }
    }
    // Screenshots are opaque: force alpha to 255 so `to_png`/colour checks are
    // consistent with the Windows capture path.
    for px in rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }
    Ok(Frame { width: w, height: h, rgba })
}

/// Desktops known to the current user: live registry entries.
pub fn station_desktops() -> Result<Vec<String>> {
    let dir = registry_dir();
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desk") {
                continue;
            }
            let Some(reg) = read_registry(&path) else { continue };
            if !pid_alive(reg.owner) {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                names.push(stem.to_string());
            }
        }
    }
    names.sort();
    Ok(names)
}

/// Top-level windows on the calling process's (the user's) shared desktop.
pub fn current_desktop_windows() -> Result<Vec<WindowInfo>> {
    Ok(list_windows())
}

/// TCC permission state relevant to the macOS backend.
pub fn permissions() -> Permissions {
    let accessibility = unsafe { AXIsProcessTrusted() != 0 };
    let screen_recording = unsafe { CGPreflightScreenCaptureAccess() };
    Permissions { accessibility, screen_recording }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_keycodes_for_named_keys_and_letters() {
        assert_eq!(keycode("Enter"), Some(36));
        assert_eq!(keycode("esc"), Some(53));
        assert_eq!(keycode("tab"), Some(48));
        assert_eq!(keycode("a"), Some(0));
        assert_eq!(keycode("A"), Some(0));
        assert_eq!(keycode("s"), Some(1));
        assert_eq!(keycode("0"), Some(29));
        assert_eq!(keycode("left"), Some(123));
        assert_eq!(keycode("f13"), None);
        assert_eq!(keycode(""), None);
    }

    #[test]
    fn registry_write_read_roundtrip_and_cleanup() {
        let name = Desktop::unique_name("vdmcp-test-reg");
        let d = Desktop::create(&name).expect("create desktop entry");
        assert_eq!(d.verify().unwrap(), name);
        let path = registry_path(&name);
        assert!(path.exists(), "registry file written");
        let reg = read_registry(&path).expect("read registry");
        assert_eq!(reg.owner, std::process::id());
        // A second create with the same name fails while the owner is alive.
        assert!(Desktop::create(&name).is_err());
        // Attach (open) sees the same entry.
        let attached = Desktop::open(&name).expect("open desktop entry");
        assert_eq!(attached.verify().unwrap(), name);
        assert!(station_desktops().unwrap().contains(&name));
        drop(attached);
        assert!(path.exists(), "dropping an attached handle must not delete the entry");
        drop(d);
        assert!(!path.exists(), "dropping the owner removes the registry entry");
        assert!(Desktop::open(&name).is_err(), "closed desktop cannot be opened");
    }

    #[test]
    fn stale_registry_entry_is_replaced() {
        let name = Desktop::unique_name("vdmcp-test-stale");
        let path = registry_path(&name);
        write_registry(&path, &Registry { owner: u32::MAX - 7, pids: vec![424242] }).unwrap();
        let d = Desktop::create(&name).expect("stale entry is replaced");
        let reg = read_registry(&path).unwrap();
        assert_eq!(reg.owner, std::process::id());
        assert!(reg.pids.is_empty(), "stale pids must not leak into the new desktop");
        drop(d);
    }

    #[test]
    fn png_decode_rgb_and_rgba() {
        // 2x1 RGBA: red, blue
        let frame = Frame { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 255] };
        let png = frame.to_png().unwrap();
        let decoded = decode_png(&png).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);
        assert_eq!(decoded.distinct_colours(), 2);
    }
}
