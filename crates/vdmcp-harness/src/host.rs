// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Alpha 14 — Windows private-desktop self-hosting for `vdmcp-harness`.
//!
//! When `vdmcp-harness` starts serving on Windows (stdio or Streamable HTTP)
//! it re-launches itself on a fresh private desktop
//! `WinSta0\vdmcp-harness-<supervisor pid>` through `STARTUPINFOW.lpDesktop`,
//! with its stdin/stdout/stderr handles inherited so the control plane (the
//! stdio client, the monitor, or an HTTP client) keeps talking to the real
//! server without knowing the difference — the hosted child "reconnects"
//! through the inherited control handles. The original process stays as a
//! silent supervisor: it holds the desktop handle and a kill-on-close job
//! object, waits for the hosted child and forwards its exit code.
//!
//! Everything the harness spawns afterwards (its inner `vdmcp-mcp` children,
//! their console windows, anything a step launches without an explicit
//! desktop) inherits the private desktop, so nothing the harness or its
//! helpers create can appear on the user's desktop.
//!
//! `--no-private-desktop` or `VDMCP_HARNESS_NO_DESKTOP=1` skips this. On
//! non-Windows targets it is a no-op.

/// Name of the desktop the hosted child runs on, exposed in its environment.
pub const HOSTED_ENV: &str = "VDMCP_HARNESS_HOSTED";

/// Environment variable / CLI switch to skip private-desktop hosting.
pub const NO_DESKTOP_ENV: &str = "VDMCP_HARNESS_NO_DESKTOP";

/// `Some(desktop_name)` when this process was launched as the hosted child.
pub fn hosted_env() -> Option<String> {
    std::env::var(HOSTED_ENV).ok().filter(|v| !v.trim().is_empty())
}

/// `true` when hosting was explicitly disabled via the environment.
pub fn no_desktop_env() -> bool {
    matches!(
        std::env::var(NO_DESKTOP_ENV).ok().as_deref().map(str::trim).map(str::to_ascii_lowercase),
        Some(ref v) if matches!(v.as_str(), "1" | "true" | "yes" | "on")
    )
}

#[cfg(windows)]
mod imp {
    use super::HOSTED_ENV;
    use std::ffi::c_void;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows::Win32::System::StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME};
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, GetCurrentThreadId, GetExitCodeProcess, INFINITE,
        PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Quote one argument for the Windows command-line parser (CommandLineToArgvW rules).
    fn quote_arg(a: &str) -> String {
        if !a.is_empty() && !a.chars().any(|c| matches!(c, ' ' | '\t' | '"' | '\n')) {
            return a.to_string();
        }
        let mut out = String::from("\"");
        let mut backslashes = 0usize;
        for c in a.chars() {
            if c == '\\' {
                backslashes += 1;
            } else if c == '"' {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            } else {
                out.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
                out.push(c);
            }
        }
        out.push_str(&"\\".repeat(backslashes * 2));
        out.push('"');
        out
    }

    /// Name of the desktop this thread is attached to, when readable.
    fn thread_desktop_name() -> Option<String> {
        let mut buf = [0u16; 256];
        let mut needed = 0u32;
        unsafe {
            let desk = GetThreadDesktop(GetCurrentThreadId()).ok()?;
            GetUserObjectInformationW(
                HANDLE(desk.0),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * 2) as u32,
                Some(&mut needed),
            )
            .ok()?;
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    /// Alpha 14: create `WinSta0\vdmcp-harness-<pid>`, spawn this executable
    /// again on it with inherited stdio handles + `VDMCP_HARNESS_HOSTED`, and
    /// wait for the child. Returns the child's exit code. Blocks until then.
    pub fn rehost_and_wait() -> Result<i32, String> {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let exe_s = exe.to_string_lossy().into_owned();
        let desktop_name = format!("vdmcp-harness-{}", std::process::id());
        // Keep `desktop` alive for the whole supervisor lifetime: dropping it
        // calls CloseDesktop; while the child lives the desktop object stays.
        let desktop = vdmcp_core::Desktop::create(&desktop_name)
            .map_err(|e| format!("CreateDesktopW({desktop_name}): {e}"))?;

        let mut cmd = quote_arg(&exe_s);
        for a in std::env::args().skip(1) {
            cmd.push(' ');
            cmd.push_str(&quote_arg(&a));
        }

        // The control plane's handles (pipes from the monitor / an MCP client,
        // or the HTTP client's stderr) must be inheritable so the hosted child
        // keeps the same connection: that is its "callback" to the control plane.
        let mut std_handles = [HANDLE::default(); 3];
        for (slot, which) in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().enumerate() {
            if let Ok(h) = unsafe { GetStdHandle(which) } {
                if !h.is_invalid() {
                    let _ = unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) };
                    std_handles[slot] = h;
                }
            }
        }

        let mut exe_w = wide(&exe_s);
        let mut cmd_w = wide(&cmd);
        let mut desktop_w = wide(&desktop.qualified_name());
        // Child inherits our environment (lpEnvironment = NULL), including this.
        unsafe { std::env::set_var(HOSTED_ENV, &desktop_name) };

        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop_w.as_mut_ptr()),
            dwFlags: STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW,
            wShowWindow: SW_HIDE.0 as u16,
            hStdInput: std_handles[0],
            hStdOutput: std_handles[1],
            hStdError: std_handles[2],
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(
                PCWSTR(exe_w.as_ptr()),
                Some(PWSTR(cmd_w.as_mut_ptr())),
                None,
                None,
                true,
                CREATE_NO_WINDOW,
                None,
                None,
                &si,
                &mut pi,
            )
        }
        .map_err(|e| format!("CreateProcessW on {desktop_name}: {e}"))?;

        // Kill the hosted child (and everything it spawned) if this supervisor
        // dies, even by TerminateProcess: the job handle closes with us.
        let mut job = HANDLE::default();
        unsafe {
            if let Ok(j) = CreateJobObjectW(None, PCWSTR::null()) {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    j,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set.is_ok() && AssignProcessToJobObject(j, pi.hProcess).is_ok() {
                    job = j;
                } else {
                    let _ = CloseHandle(j);
                }
            }
        }

        unsafe {
            let _ = WaitForSingleObject(pi.hProcess, INFINITE);
        }
        let mut code: u32 = 1;
        unsafe {
            let _ = GetExitCodeProcess(pi.hProcess, &mut code);
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
            if !job.is_invalid() {
                let _ = CloseHandle(job);
            }
        }
        drop(desktop);
        Ok(code as i32)
    }

    /// Name of the thread's desktop if it is one of our hosted desktops
    /// (`vdmcp-harness-*`), else `None`.
    pub fn current_hosted_desktop() -> Option<String> {
        thread_desktop_name().filter(|n| n.starts_with("vdmcp-harness-"))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn rehost_and_wait() -> Result<i32, String> {
        Err("unsupported on this platform".into())
    }
    pub fn current_hosted_desktop() -> Option<String> {
        None
    }
}

pub use imp::{current_hosted_desktop, rehost_and_wait};

/// `Some(desktop_name)` when this process is running on a hosted private
/// desktop (`WinSta0\vdmcp-harness-<pid>`). Used for the stderr diagnostics line.
pub fn hosted_desktop() -> Option<String> {
    current_hosted_desktop()
}