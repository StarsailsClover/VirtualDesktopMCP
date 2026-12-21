// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Probe window for the smoke tests: a small Win32 window that
//! - paints a solid colour + label (so PrintWindow has something to show),
//! - hosts native child controls for the UIA smoke (Button "Increment",
//!   CheckBox "Enable me", Static "Count: N", Edit with control id 101),
//! - logs clicks / characters / keys / button / checkbox / edit changes to a
//!   file given by `--log`,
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
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetDlgItem,
        GetMessageW, GetWindowTextLengthW, GetWindowTextW, PostQuitMessage, RegisterClassW,
        SendMessageW, SetWindowTextW, ShowWindow, TranslateMessage, BM_GETCHECK, HMENU, MSG, SW_SHOW,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW, WS_BORDER, WS_CHILD,
        WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
    };

    static LOG_PATH: OnceLock<String> = OnceLock::new();
    static TYPED: Mutex<String> = Mutex::new(String::new());
    static COUNTER: Mutex<i32> = Mutex::new(0);

    const ID_BUTTON: usize = 2;
    const ID_CHECKBOX: usize = 3;
    const ID_STATIC: i32 = 4;
    const ID_EDIT: i32 = 101;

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

    fn create_controls(hwnd: HWND) {
        let Ok(hinst) = (unsafe { GetModuleHandleW(None) }) else { return };
        let button_class = wide("BUTTON");
        let edit_class = wide("EDIT");
        let static_class = wide("STATIC");
        let inst = Some(hinst.into());
        unsafe {
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(button_class.as_ptr()),
                windows::core::w!("Increment"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                20,
                20,
                140,
                32,
                Some(hwnd),
                Some(HMENU(ID_BUTTON as *mut c_void)),
                inst,
                None,
            );
            // BS_AUTOCHECKBOX = 3
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(button_class.as_ptr()),
                windows::core::w!("Enable me"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(3),
                20,
                62,
                140,
                24,
                Some(hwnd),
                Some(HMENU(ID_CHECKBOX as *mut c_void)),
                inst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(static_class.as_ptr()),
                windows::core::w!("Count: 0"),
                WS_CHILD | WS_VISIBLE,
                180,
                24,
                140,
                24,
                Some(hwnd),
                Some(HMENU(ID_STATIC as *mut c_void)),
                inst,
                None,
            );
            // ES_AUTOHSCROLL = 0x0080
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(edit_class.as_ptr()),
                windows::core::PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | WINDOW_STYLE(0x0080),
                20,
                100,
                260,
                26,
                Some(hwnd),
                Some(HMENU(ID_EDIT as *mut c_void)),
                inst,
                None,
            );
        }
        log("controls_created");
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_CREATE => {
                    create_controls(hwnd);
                    LRESULT(0)
                }
                WM_COMMAND => {
                    let id = (wparam.0 & 0xFFFF) as i32;
                    let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                    match (id, code) {
                        (2, 0) => {
                            let mut n = COUNTER.lock().unwrap_or_else(|p| p.into_inner());
                            *n += 1;
                            log(&format!("button {}", *n));
                            if let Ok(st) = GetDlgItem(Some(hwnd), ID_STATIC) {
                                let t = wide(&format!("Count: {}", *n));
                                let _ = SetWindowTextW(st, PCWSTR(t.as_ptr()));
                            }
                        }
                        (3, 0) => {
                            if let Ok(cb) = GetDlgItem(Some(hwnd), 3) {
                                let r = SendMessageW(cb, BM_GETCHECK, None, None);
                                log(&format!("checkbox {}", r.0));
                            }
                        }
                        (101, 0x0300) => {
                            if let Ok(ed) = GetDlgItem(Some(hwnd), ID_EDIT) {
                                let len = GetWindowTextLengthW(ed);
                                let mut buf = vec![0u16; (len.max(0) as usize) + 1];
                                let n = GetWindowTextW(ed, &mut buf);
                                let s = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                                log(&format!("edit {s}"));
                            }
                        }
                        _ => {}
                    }
                    LRESULT(0)
                }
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
                    DrawTextW(hdc, &mut text, &mut draw_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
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
    fn _keep(_: HBRUSH) {}
}