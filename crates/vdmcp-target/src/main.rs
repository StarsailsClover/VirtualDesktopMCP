// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Probe window for the smoke test: a small Win32 window that
//! - paints a solid colour + label (so PrintWindow has something to show),
//! - logs clicks / characters / keys to a file given by `--log`,
//! - mirrors typed text into its window title.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("vdmcp-target is a Windows-only probe");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, SetBkMode,
        SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HBRUSH, PAINTSTRUCT, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
        PostQuitMessage, RegisterClassW, SetWindowTextW, ShowWindow, TranslateMessage, MSG,
        SW_SHOW, WINDOW_EX_STYLE, WM_CHAR, WM_DESTROY, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    static LOG_PATH: OnceLock<String> = OnceLock::new();
    static TYPED: Mutex<String> = Mutex::new(String::new());

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn log(line: &str) {
        if let Some(path) = LOG_PATH.get() {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    pub fn run() {
        let mut log_path = std::env::temp_dir().join("vdmcp-target.log");
        let args: Vec<String> = std::env::args().collect();
        let mut i = 1;
        while i < args.len() {
            if args[i] == "--log" && i + 1 < args.len() {
                log_path = std::path::PathBuf::from(&args[i + 1]);
                i += 1;
            }
            i += 1;
        }
        let _ = LOG_PATH.set(log_path.to_string_lossy().into_owned());
        log("start");

        // Be per-monitor DPI aware so posted client coordinates are physical
        // pixels, matching what vdmcp (also PMv2-aware) sends.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
        unsafe {
            let hinst = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(_) => return,
            };
            let class_name = wide("VdmcpTargetWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let title = wide("VDMCP Target");
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                480,
                320,
                None,
                None,
                Some(hinst.into()),
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    log(&format!("create_window_failed {e}"));
                    return;
                }
            };
            let _ = ShowWindow(hwnd, SW_SHOW);
            log("window_created");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let brush = CreateSolidBrush(COLORREF(0x004F6A2D));
                    FillRect(hdc, &rc, brush);
                    let _ = DeleteObject(brush.into());
                    let typed = TYPED.lock().map(|t| t.clone()).unwrap_or_default();
                    let mut text = wide(&format!("VDMCP Target | {typed}"));
                    text.pop(); // drop NUL: DrawTextW takes a slice whose len is the char count
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                    let mut draw_rc = rc;
                    DrawTextW(
                        hdc,
                        &mut text,
                        &mut draw_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    let _ = EndPaint(hwnd, &ps);
                    LRESULT(0)
                }
                WM_LBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    log(&format!("click {x} {y} left"));
                    LRESULT(0)
                }
                WM_RBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    log(&format!("click {x} {y} right"));
                    LRESULT(0)
                }
                WM_CHAR => {
                    if let Some(ch) = char::from_u32(wparam.0 as u32) {
                        let mut typed = match TYPED.lock() {
                            Ok(t) => t,
                            Err(p) => p.into_inner(),
                        };
                        typed.push(ch);
                        log(&format!("text {typed}"));
                        let title = wide(&format!("VDMCP Target | {typed}"));
                        let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
                    }
                    LRESULT(0)
                }
                WM_KEYDOWN => {
                    log(&format!("key {}", wparam.0));
                    LRESULT(0)
                }
                WM_DESTROY => {
                    log("destroy");
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    #[allow(dead_code)]
    fn _keep(_: HBRUSH, _: *mut c_void) {}
}