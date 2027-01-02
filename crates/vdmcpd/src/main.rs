// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//!
//! `vdmcp` — VirtualDesktopMCP daemon and CLI.
//!
//! Alpha 1: `doctor`, `desktop list`, `desktop smoke`.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use vdmcp_core::{Desktop, MouseButton, current_desktop_windows, platform_supported, station_desktops};

#[derive(Parser, Debug)]
#[command(name = "vdmcp", version, about = "VirtualDesktopMCP: a private desktop for agents")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Check whether this machine can create private desktops.
    Doctor,
    /// Work with private desktops.
    Desktop {
        #[command(subcommand)]
        command: DesktopCommand,
    },
}

#[derive(Subcommand, Debug)]
enum DesktopCommand {
    /// List desktop objects in the current window station.
    List,
    /// UIA self test: scan the target's controls, match by text, probe
    /// stability, invoke/toggle semantically, set an Edit value and verify.
    UiaSmoke {
        /// Path to the probe window executable (vdmcp-target.exe).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (report, log).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Leave the probe process running (for manual inspection).
        #[arg(long)]
        keep: bool,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    /// End-to-end harness self test: spawn `vdmcp-harness`, start a task,
    /// run a declarative plan (launch, find, act, expect, input), check
    /// status and close.
    HarnessSmoke {
        /// Path to the vdmcp-harness executable.
        #[arg(long)]
        harness: PathBuf,
        /// Path to the probe window executable (vdmcp-target.exe).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (report, screenshot, target log).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    /// End-to-end MCP self test: spawn `vdmcp-mcp`, drive it over stdio
    /// (initialize → tools/list → vd_open → vd_launch → vd_screenshot →
    /// vd_scan / vd_find / vd_act / vd_input → vd_close → vd_close_desktop)
    /// and write a JSON report.
    McpSmoke {
        /// Path to the vdmcp-mcp executable.
        #[arg(long)]
        server: PathBuf,
        /// Path to the probe window executable (vdmcp-target.exe).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (report, screenshot, log).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    /// Streamable HTTP + cross-session attach self test: spawns
    /// `vdmcp-mcp --http` and `vdmcp-harness --http` (bearer token), drives
    /// them from independent MCP sessions over real sockets, attaches a second
    /// session to a desktop opened by the first and to a harness task desktop,
    /// and checks that detaching leaves the owner's desktop alive. Writes
    /// `http-report.json` to `--out`.
    HttpSmoke {
        /// Path to the vdmcp-mcp executable.
        #[arg(long)]
        server: PathBuf,
        /// Path to the vdmcp-harness executable.
        #[arg(long)]
        harness: PathBuf,
        /// Path to the probe window executable (vdmcp-target.exe).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (report, screenshots, service logs).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    /// macOS shared-desktop self test: open a desktop registry entry, launch
    /// the AppKit probe, discover its window via CGWindowList, and run the
    /// capture / Accessibility / CGEvent checks when the TCC permissions are
    /// granted (otherwise they are reported as skipped). Writes
    /// `macos-smoke-report.json` to `--out`.
    MacosSmoke {
        /// Path to the probe executable (vdmcp-target).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (report, target log, capture png).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    /// End-to-end self test: create a desktop, launch the target window on it,
    /// capture it, post input to it and verify nothing leaked to the user's desktop.
    Smoke {
        /// Path to the probe window executable (vdmcp-target.exe).
        #[arg(long)]
        target: PathBuf,
        /// Directory for smoke artifacts (png, log, report).
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Leave the probe process running (for manual inspection).
        #[arg(long)]
        keep: bool,
        /// Seconds to wait for the target window.
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
}

fn main() {
    #[cfg(windows)]
    {
        // Keep window/desktop rectangles in physical pixels.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
    }
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Doctor => doctor(),
        Command::Desktop { command } => match command {
            DesktopCommand::List => desktop_list(),
            DesktopCommand::HarnessSmoke { harness, target, out, timeout } => {
                desktop_harness_smoke(&harness, &target, &out, timeout)
            }
            DesktopCommand::McpSmoke { server, target, out, timeout } => {
                desktop_mcp_smoke(&server, &target, &out, timeout)
            }
            DesktopCommand::HttpSmoke { server, harness, target, out, timeout } => {
                desktop_http_smoke(&server, &harness, &target, &out, timeout)
            }
            DesktopCommand::Smoke { target, out, keep, timeout } => {
                desktop_smoke(&target, &out, keep, timeout)
            }
            DesktopCommand::UiaSmoke { target, out, keep, timeout } => {
                desktop_uia_smoke(&target, &out, keep, timeout)
            }
            DesktopCommand::MacosSmoke { target, out, timeout } => {
                desktop_macos_smoke(&target, &out, timeout)
            }
        },
    };
    if let Err(err) = result {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn doctor() -> Result<()> {
    println!("platform_supported: {}", platform_supported());
    if !platform_supported() {
        println!("verdict: unsupported (desktop backend supports Windows and macOS)");
        return Ok(());
    }
    let backend = if cfg!(windows) {
        "windows private desktop (WinSta0 / CreateDesktopW)"
    } else {
        "macos shared desktop (CGWindowList + CGEventPostToPid + screencapture, AXUIElement UI trees)"
    };
    println!("backend: {backend}");
    let perms = vdmcp_core::permissions();
    println!("permissions: accessibility={} screen_recording={}", perms.accessibility, perms.screen_recording);
    let desktops = station_desktops().context("enumerate desktops")?;
    println!("station_desktops: {}", desktops.join(", "));
    let name = Desktop::unique_name("vdmcp-doctor");
    let probe = Desktop::create(&name).context("desktop create probe")?;
    let verified = probe.verify()?;
    println!("probe_desktop: {name} (verified: {verified})");
    drop(probe);
    if verified != name {
        bail!("desktop name readback mismatch: {verified} != {name}");
    }
    if cfg!(target_os = "macos") && !(perms.accessibility && perms.screen_recording) {
        println!(
            "verdict: partial (desktop registry ok; TCC permissions missing: grant Accessibility + Screen Recording in System Settings → Privacy & Security for the app running vdmcp, then restart it)"
        );
        return Ok(());
    }
    println!("verdict: ok");
    Ok(())
}

fn desktop_list() -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    for d in station_desktops()? {
        println!("{d}");
    }
    Ok(())
}

fn desktop_smoke(target: &PathBuf, out: &PathBuf, keep: bool, timeout_secs: u64) -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    let target = std::fs::canonicalize(target)
        .with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let log = out.join("smoke-target.log");
    let _ = std::fs::remove_file(&log);

    let name = Desktop::unique_name("vdmcp-smoke");
    let desktop = Desktop::create(&name).with_context(|| format!("CreateDesktopW({name})"))?;
    let verified = desktop.verify()?;
    println!("desktop: {} -> {}", desktop.qualified_name(), verified);

    let pid = desktop
        .launch(&target, &["--log".into(), log.to_string_lossy().into_owned()], Some(&out))
        .context("launch probe on private desktop")?;
    let win = desktop
        .wait_for_window(pid, Duration::from_secs(timeout_secs))?
        .with_context(|| format!("probe pid {pid} did not show a window within {timeout_secs}s"))?;
    println!("pid: {pid}");
    println!("window: {}", win.label());

    let windows = desktop.windows()?;
    let listed = windows.iter().any(|w| w.hwnd == win.hwnd);

    // Capture
    let frame = desktop.capture(win.hwnd).context("capture window")?;
    let colours = frame.distinct_colours();
    let png = frame.to_png()?;
    let png_path = out.join("smoke-capture.png");
    std::fs::write(&png_path, &png)?;
    println!(
        "capture: {}x{} distinct_colours={} png={} bytes -> {}",
        frame.width,
        frame.height,
        colours,
        png.len(),
        png_path.display()
    );

    // Leak check: nothing with this pid on the user's desktop.
    let leak = current_desktop_windows()?.into_iter().any(|w| w.pid == pid);

    // Input: click at client (60, 40), then type text.
    desktop.click_client(win.hwnd, 60, 40, MouseButton::Left).context("click")?;
    std::thread::sleep(Duration::from_millis(300));
    desktop.type_text(win.hwnd, "vdmcp ok").context("type")?;
    std::thread::sleep(Duration::from_millis(700));

    let log_text = std::fs::read_to_string(&log).unwrap_or_default();
    let click_ok = log_text.contains("click 60 40 left");
    let text_ok = log_text.contains("vdmcp ok");
    let title_now = desktop.windows_of(pid)?.into_iter().next().map(|w| w.title).unwrap_or_default();
    let title_ok = title_now.contains("vdmcp ok");
    println!("target_log:\n{}", log_text.trim_end());

    if !keep {
        let _ = Desktop::kill(pid);
    }

    let checks = json!({
        "desktop_verified": verified == name,
        "process_launched": pid != 0,
        "window_found": win.rect.width() > 40 && win.rect.height() > 40,
        "window_listed_on_desktop": listed,
        "capture_non_blank": colours > 1,
        "no_leak_to_user_desktop": !leak,
        "click_posted": click_ok,
        "text_posted": text_ok,
        "window_title_updated": title_ok,
    });
    let passed = checks.as_object().map(|o| o.values().all(|v| v.as_bool() == Some(true))).unwrap_or(false);
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "desktop": name,
        "pid": pid,
        "window": win,
        "capture": { "width": frame.width, "height": frame.height, "distinct_colours": colours, "png_bytes": png.len() },
        "log": log_text,
        "title": title_now,
        "kept_running": keep,
        "checks": checks,
        "passed": passed,
    });
    let report_path = out.join("smoke-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("smoke checks failed");
    }
    println!("smoke: PASS");
    Ok(())
}

fn desktop_uia_smoke(target: &PathBuf, out: &PathBuf, keep: bool, timeout_secs: u64) -> Result<()> {
    if !platform_supported() || !vdmcp_uia::platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    let target = std::fs::canonicalize(target)
        .with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let log = out.join("uia-target.log");
    let _ = std::fs::remove_file(&log);

    let name = Desktop::unique_name("vdmcp-uia");
    let desktop = Desktop::create(&name).with_context(|| format!("CreateDesktopW({name})"))?;
    let verified = desktop.verify()?;
    println!("desktop: {} -> {}", desktop.qualified_name(), verified);

    let pid = desktop
        .launch(&target, &["--log".into(), log.to_string_lossy().into_owned()], Some(&out))
        .context("launch probe on private desktop")?;
    let win = desktop
        .wait_for_window(pid, Duration::from_secs(timeout_secs))?
        .with_context(|| format!("probe pid {pid} did not show a window within {timeout_secs}s"))?;
    println!("pid: {pid}");
    println!("window: {}", win.label());

    let uia = vdmcp_uia::Uia::new().context("init IUIAutomation")?;
    let controls = uia.scan(win.hwnd, 1200).context("scan window")?;
    for c in &controls {
        println!(
            "  {:8} name={:?} autoid={:?} rect=({:.0},{:.0} {:.0}x{:.0}) inv={} tog={} sel={} legacy={} enabled={} value={:?}",
            c.control_type, c.name, c.automation_id, c.x, c.y, c.w, c.h,
            c.invokable, c.toggleable, c.selection_item, c.legacy_default, c.enabled, c.value
        );
    }

    let has_button = controls.iter().any(|c| c.name == "Increment" && c.control_type == "Button" && c.invokable);
    let has_checkbox = controls.iter().any(|c| c.name == "Enable me" && c.control_type == "CheckBox" && c.toggleable);
    let has_static = controls.iter().any(|c| c.name == "Count: 0" && c.control_type == "Text");
    let has_edit = controls.iter().any(|c| c.control_type == "Edit" && c.automation_id == "101");
    let scanned = controls.len();

    // 1. Match → probe → invoke "Increment".
    let m = vdmcp_uia::match_control("点击 Increment 按钮", &controls);
    let match_ok = m.found.as_ref().map(|c| c.name == "Increment").unwrap_or(false);
    println!("match('点击 Increment 按钮'): {:?} score={}", m.found.as_ref().map(|c| c.name.clone()), m.score);
    let (probe_stable, probe_moved) = match &m.found {
        Some(c) => {
            let p = uia.probe(win.hwnd, c, 120)?;
            println!("probe: stable={} moved={:?} reason={}", p.stable, p.moved_px, p.reason);
            (p.stable, p.moved_px)
        }
        None => (false, None),
    };
    let sig_before = uia.signature(win.hwnd)?;
    let invoke_method = match &m.found {
        Some(c) => {
            let a = uia.invoke(win.hwnd, c)?;
            println!("invoke(0): ok={} method={}", a.ok, a.method);
            a.method
        }
        None => String::new(),
    };
    std::thread::sleep(Duration::from_millis(450));
    let after = uia.scan(win.hwnd, 1200)?;
    let sig_after = uia.signature(win.hwnd)?;
    let count_updated = after.iter().any(|c| c.name == "Count: 1");
    let log1 = std::fs::read_to_string(&log).unwrap_or_default();
    let button_logged = log1.contains("button 1");
    let sig_changed = sig_before != sig_after;

    // 2. Toggle the check box.
    let cb = after.iter().find(|c| c.name == "Enable me").cloned();
    let checkbox_method = match &cb {
        Some(c) => uia.invoke(win.hwnd, c)?.method,
        None => String::new(),
    };
    std::thread::sleep(Duration::from_millis(400));
    let log2 = std::fs::read_to_string(&log).unwrap_or_default();
    let checkbox_toggled = log2.contains("checkbox 1");
    println!("checkbox: method={} toggled={}", checkbox_method, checkbox_toggled);

    // 3. Edit addressed by automation id → set value via ValuePattern → verify.
    let edit = after
        .iter()
        .find(|c| c.control_type == "Edit" && c.automation_id == "101")
        .cloned();
    let m_edit = vdmcp_uia::match_control("101", &after);
    let edit_by_autoid = m_edit.found.as_ref().map(|c| c.automation_id == "101").unwrap_or(false);
    let mut edit_method = String::new();
    let mut value_ok = false;
    let mut value_in_scan = false;
    let mut edit_logged = false;
    if let Some(e) = &edit {
        let a = uia.set_value(win.hwnd, e, "set by vdmcp-uia")?;
        edit_method = a.method;
        std::thread::sleep(Duration::from_millis(300));
        let v = uia.get_value(win.hwnd, e)?;
        value_ok = v == "set by vdmcp-uia";
        let after2 = uia.scan(win.hwnd, 1200)?;
        value_in_scan = after2
            .iter()
            .any(|c| c.control_type == "Edit" && c.automation_id == "101" && c.value == "set by vdmcp-uia");
        edit_logged = std::fs::read_to_string(&log).unwrap_or_default().contains("edit set by vdmcp-uia");
        println!("edit: method={} value={:?} value_ok={} in_scan={} logged={}", edit_method, v, value_ok, value_in_scan, edit_logged);
    }

    if !keep {
        let _ = Desktop::kill(pid);
    }

    let checks = json!({
        "desktop_verified": verified == name,
        "uia_controls_scanned": scanned >= 4,
        "button_found": has_button,
        "checkbox_found": has_checkbox,
        "static_text_found": has_static,
        "edit_found_by_automation_id": has_edit,
        "match_by_text_decisive": match_ok,
        "probe_stable": probe_stable,
        "invoke_method_native": invoke_method == "invoke" || invoke_method == "legacy_default",
        "button_clicked": button_logged,
        "counter_text_updated": count_updated,
        "window_signature_changed": sig_changed,
        "checkbox_toggled": checkbox_toggled,
        "edit_matched_by_automation_id": edit_by_autoid,
        "edit_value_set": edit_method == "value.set_value",
        "edit_value_roundtrip": value_ok,
        "edit_value_in_rescan": value_in_scan,
        "edit_change_logged": edit_logged,
    });
    let passed = checks.as_object().map(|o| o.values().all(|v| v.as_bool() == Some(true))).unwrap_or(false);
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "desktop": name,
        "pid": pid,
        "window": win,
        "controls": controls,
        "match": { "score": m.score, "top": m.top, "candidates": m.candidates },
        "probe": { "stable": probe_stable, "moved_px": probe_moved },
        "invoke_method": invoke_method,
        "checkbox_method": checkbox_method,
        "edit_method": edit_method,
        "signature_before": sig_before,
        "signature_after": sig_after,
        "log": std::fs::read_to_string(&log).unwrap_or_default(),
        "kept_running": keep,
        "checks": checks,
        "passed": passed,
    });
    let report_path = out.join("uia-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("uia smoke checks failed");
    }
    println!("uia smoke: PASS");
    Ok(())
}


// ---------------------------------------------------------------------------
// MCP end-to-end smoke: a minimal stdio JSON-RPC client driving vdmcp-mcp
// ---------------------------------------------------------------------------

struct McpClient {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    next_id: i64,
}

impl McpClient {
    fn spawn(server: &std::path::Path) -> Result<Self> {
        use std::process::{Command as Proc, Stdio};
        let mut child = Proc::new(server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| format!("spawn MCP server {}", server.display()))?;
        let stdin = child.stdin.take().context("child stdin")?;
        let stdout = std::io::BufReader::new(child.stdout.take().context("child stdout")?);
        Ok(Self { child, stdin, stdout, next_id: 0 })
    }

    fn request(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        use std::io::{BufRead, Write};
        self.next_id += 1;
        let id = self.next_id;
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        writeln!(self.stdin, "{line}").context("write to MCP server")?;
        self.stdin.flush()?;
        loop {
            let mut buf = String::new();
            let n = self.stdout.read_line(&mut buf).context("read from MCP server")?;
            if n == 0 {
                bail!("MCP server closed stdout while waiting for {method} (id {id})");
            }
            let trimmed = buf.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: serde_json::Value = serde_json::from_str(trimmed)
                .with_context(|| format!("non-JSON line from MCP server: {trimmed}"))?;
            if v.get("id").and_then(|x| x.as_i64()) == Some(id) {
                return Ok(v);
            }
        }
    }

    fn notify(&mut self, method: &str) -> Result<()> {
        use std::io::Write;
        writeln!(self.stdin, "{}", json!({ "jsonrpc": "2.0", "method": method })).context("write notification")?;
        self.stdin.flush()?;
        Ok(())
    }

    /// `tools/call` → (is_error, raw result object, parsed text JSON or the raw string).
    fn call(&mut self, name: &str, args: serde_json::Value) -> Result<(bool, serde_json::Value, serde_json::Value)> {
        let v = self.request("tools/call", json!({ "name": name, "arguments": args }))?;
        if let Some(err) = v.get("error") {
            bail!("protocol error calling {name}: {err}");
        }
        let result = v.get("result").cloned().unwrap_or(serde_json::Value::Null);
        let is_error = result.get("isError").and_then(|b| b.as_bool()).unwrap_or(false);
        let text = result
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|a| a.iter().find(|b| b.get("type").and_then(|t| t.as_str()) == Some("text")))
            .and_then(|b| b.get("text").and_then(|t| t.as_str()))
            .unwrap_or("");
        let parsed: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        Ok((is_error, result, parsed))
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let n = (val(chunk[0])? << 18)
            | (val(chunk[1])? << 12)
            | (if chunk.len() > 2 && chunk[2] != b'=' { val(chunk[2])? << 6 } else { 0 })
            | (if chunk.len() > 3 && chunk[3] != b'=' { val(chunk[3])? } else { 0 });
        out.push((n >> 16) as u8);
        if chunk.len() > 2 && chunk[2] != b'=' {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 && chunk[3] != b'=' {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn desktop_mcp_smoke(server: &PathBuf, target: &PathBuf, out: &PathBuf, timeout_secs: u64) -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    let server = std::fs::canonicalize(server).with_context(|| format!("canonicalize server {}", server.display()))?;
    let target = std::fs::canonicalize(target).with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let log = out.join("mcp-target.log");
    let _ = std::fs::remove_file(&log);

    let mut c = McpClient::spawn(&server)?;
    let mut steps: Vec<serde_json::Value> = Vec::new();

    // 1. initialize + notifications/initialized + ping
    let v = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "vdmcp-smoke", "version": env!("CARGO_PKG_VERSION") }
        }),
    )?;
    let init_ok = v.pointer("/result/serverInfo/name").and_then(|x| x.as_str()) == Some("vdmcp-mcp")
        && v.pointer("/result/capabilities/tools").is_some();
    c.notify("notifications/initialized")?;
    steps.push(json!({ "step": "initialize", "ok": init_ok, "response": v }));
    let ping = c.request("ping", json!({}))?;
    let ping_ok = ping.get("error").is_none() && ping.pointer("/result").is_some();

    // 2. tools/list
    let v = c.request("tools/list", json!({}))?;
    let names: Vec<String> = v
        .pointer("/result/tools")
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(String::from)).collect())
        .unwrap_or_default();
    let tools_ok = [
        "vd_status", "vd_open", "vd_list", "vd_windows", "vd_launch", "vd_screenshot", "vd_scan", "vd_find",
        "vd_act", "vd_input", "vd_close", "vd_close_desktop",
    ]
    .iter()
    .all(|n| names.iter().any(|x| x == n));
    steps.push(json!({ "step": "tools/list", "ok": tools_ok, "tools": names }));

    // 3. vd_status
    let (e, _, st) = c.call("vd_status", json!({}))?;
    let status_ok = !e && st["platform_supported"] == true && st["uia_supported"] == true && st["server"] == "vdmcp-mcp";
    steps.push(json!({ "step": "vd_status", "ok": status_ok, "result": st }));

    // 4. vd_open
    let (e, _, st) = c.call("vd_open", json!({}))?;
    let desk = st["desktop"].as_str().unwrap_or("").to_string();
    let open_ok = !e && st["ok"] == true && !desk.is_empty() && st["verified"] == st["desktop"];
    steps.push(json!({ "step": "vd_open", "ok": open_ok, "result": st }));

    // 5. vd_list
    let (e, _, st) = c.call("vd_list", json!({}))?;
    let list_ok = !e && st["desktops"].as_array().map(|a| a.iter().any(|d| d["name"] == desk.as_str())).unwrap_or(false);

    // 6. vd_launch (probe window on the private desktop, logging to out/mcp-target.log)
    let (e, _, st) = c.call(
        "vd_launch",
        json!({ "desktop": desk, "path": target, "args": ["--log", log], "wait": true, "timeout_ms": timeout_secs * 1000 }),
    )?;
    let pid = st["pid"].as_i64().unwrap_or(0);
    let hwnd = st.pointer("/window/hwnd").and_then(|x| x.as_i64()).unwrap_or(0);
    let launch_ok = !e && pid > 0 && hwnd != 0;
    steps.push(json!({ "step": "vd_launch", "ok": launch_ok, "result": st }));

    // 7. vd_windows
    let (e, _, st) = c.call("vd_windows", json!({ "desktop": desk }))?;
    let windows_ok = !e && st["windows"].as_array().map(|a| a.iter().any(|w| w["hwnd"] == hwnd)).unwrap_or(false);

    // 8. vd_screenshot → PNG image block
    let (e, raw, st) = c.call("vd_screenshot", json!({ "window": hwnd }))?;
    let img_b64 = raw
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|a| a.iter().find(|b| b["type"] == "image"))
        .and_then(|b| b["data"].as_str())
        .unwrap_or("")
        .to_string();
    let png_block_ok = img_b64.starts_with("iVBORw0KGgo")
        && raw["content"]
            .as_array()
            .map(|a| a.iter().any(|b| b["mimeType"] == "image/png"))
            .unwrap_or(false);
    let mut png_saved = 0usize;
    if let Some(bytes) = b64_decode(&img_b64) {
        png_saved = bytes.len();
        std::fs::write(out.join("mcp-screenshot.png"), &bytes)?;
    }
    let shot_ok = !e
        && png_block_ok
        && png_saved > 500
        && st["distinct_colours"].as_u64().unwrap_or(0) >= 2
        && st["width"].as_u64().unwrap_or(0) > 0;
    steps.push(json!({ "step": "vd_screenshot", "ok": shot_ok, "meta": st, "png_bytes": png_saved }));

    // 9. vd_scan
    let (e, _, st) = c.call("vd_scan", json!({ "window": hwnd }))?;
    let controls = st["controls"].as_array().cloned().unwrap_or_default();
    let scan_ok = !e
        && ["Increment", "Enable me", "Count: 0"].iter().all(|n| controls.iter().any(|c| c["name"] == *n))
        && controls.iter().any(|c| c["control_type"] == "Edit" && c["automation_id"] == "101");
    steps.push(json!({ "step": "vd_scan", "ok": scan_ok, "count": controls.len(), "controls": controls }));

    // 10. vd_find
    let (e, _, st) = c.call("vd_find", json!({ "window": hwnd, "query": "点击 Increment 按钮" }))?;
    let find_ok = !e && st["found"]["name"] == "Increment" && st["score"] == 100;
    steps.push(json!({
        "step": "vd_find", "ok": find_ok,
        "result": { "found": st["found"]["name"], "score": st["score"], "candidates": st["candidates"] }
    }));

    // 11. vd_act: invoke Increment (InvokePattern), verify via signature + rescan
    let (e, _, st) = c.call("vd_act", json!({ "window": hwnd, "query": "点击 Increment 按钮" }))?;
    let act_invoke_ok = !e
        && st["method"] == "invoke"
        && st["changed"] == true
        && st["probe"]["stable"] == true
        && st["after_control"]["name"] == "Increment";
    steps.push(json!({
        "step": "vd_act invoke Increment", "ok": act_invoke_ok,
        "method": st["method"], "changed": st["changed"], "probe": st["probe"]
    }));
    let (e, _, st) = c.call("vd_scan", json!({ "window": hwnd }))?;
    let counter_ok = !e && st["controls"].as_array().map(|a| a.iter().any(|c| c["name"] == "Count: 1")).unwrap_or(false);

    // 12. vd_act: invoke "Enable me" (check box → toggled on)
    let (e, _, st) = c.call("vd_act", json!({ "window": hwnd, "query": "勾选 Enable me" }))?;
    let checkbox_ok = !e && st["changed"] == true && st["after_control"]["toggle_state"] == "on";
    steps.push(json!({
        "step": "vd_act invoke Enable me", "ok": checkbox_ok,
        "method": st["method"], "changed": st["changed"], "toggle_state_after": st["after_control"]["toggle_state"]
    }));

    // 13. vd_act: set_value on the Edit addressed by automation id "101"
    let (e, _, st) = c.call("vd_act", json!({ "window": hwnd, "query": "101", "action": "set_value", "text": "from mcp" }))?;
    let edit_ok = !e
        && st["method"] == "value.set_value"
        && st["changed"] == true
        && st["after_control"]["value"] == "from mcp"
        && st["after_control"]["control_type"] == "Edit";
    steps.push(json!({
        "step": "vd_act set_value 101", "ok": edit_ok,
        "method": st["method"], "changed": st["changed"], "value_after": st["after_control"]["value"]
    }));

    // 14. vd_input: posted click + WM_CHAR text + WM_KEYDOWN enter
    let (e, _, st) = c.call("vd_input", json!({ "window": hwnd, "kind": "click", "x": 60, "y": 40, "button": "left" }))?;
    let (e2, _, st2) = c.call("vd_input", json!({ "window": hwnd, "kind": "text", "text": "hi" }))?;
    let (e3, _, st3) = c.call("vd_input", json!({ "window": hwnd, "kind": "key", "key": "enter" }))?;
    std::thread::sleep(Duration::from_millis(500));
    let log_text = std::fs::read_to_string(&log).unwrap_or_default();
    // The Win32 probe logs WM_KEYDOWN("enter") as `key 13` (VK_RETURN); the
    // AppKit probe logs NSEvent.keyCode, where return is 36.
    let key_log = if cfg!(target_os = "macos") { "key 36" } else { "key 13" };
    let input_ok = !e
        && !e2
        && !e3
        && log_text.contains("click 60 40 left")
        && log_text.contains("text hi")
        && log_text.contains(key_log);
    steps.push(json!({
        "step": "vd_input", "ok": input_ok, "key_log": key_log, "results": [st, st2, st3],
        "log": log_text.lines().collect::<Vec<_>>()
    }));

    // 15. Negative: a window handle outside managed desktops must be rejected.
    let (e, _, st) = c.call("vd_screenshot", json!({ "window": 1 }))?;
    let negative_ok = e && st.as_str().map(|s| s.contains("not on a managed virtual desktop")).unwrap_or(false);
    steps.push(json!({ "step": "negative vd_screenshot(window=1)", "ok": negative_ok, "result": st }));

    // 16. vd_close + vd_close_desktop + vd_list
    let (e, _, st) = c.call("vd_close", json!({ "pid": pid }))?;
    let close_ok = !e && st["ok"] == true;
    std::thread::sleep(Duration::from_millis(300));
    let (e2, _, st2) = c.call("vd_close_desktop", json!({ "desktop": desk }))?;
    let close_desk_ok = !e2 && st2["ok"] == true;
    let (e3, _, st3) = c.call("vd_list", json!({}))?;
    let empty_ok = !e3 && st3["desktops"].as_array().map(|a| a.is_empty()).unwrap_or(false);
    steps.push(json!({
        "step": "close", "ok": close_ok && close_desk_ok && empty_ok,
        "vd_close": st, "vd_close_desktop": st2, "vd_list_after": st3
    }));

    let checks = json!({
        "initialize_ok": init_ok,
        "ping_ok": ping_ok,
        "tools_list_ok": tools_ok,
        "vd_status_ok": status_ok,
        "vd_open_ok": open_ok,
        "vd_list_ok": list_ok,
        "vd_launch_ok": launch_ok,
        "vd_windows_ok": windows_ok,
        "vd_screenshot_ok": shot_ok,
        "vd_scan_ok": scan_ok,
        "vd_find_ok": find_ok,
        "vd_act_invoke_ok": act_invoke_ok,
        "counter_text_updated": counter_ok,
        "vd_act_checkbox_ok": checkbox_ok,
        "vd_act_set_value_ok": edit_ok,
        "vd_input_ok": input_ok,
        "negative_window_rejected": negative_ok,
        "close_ok": close_ok && close_desk_ok && empty_ok,
    });
    let passed = checks.as_object().map(|o| o.values().all(|v| v.as_bool() == Some(true))).unwrap_or(false);
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "server": server,
        "target": target,
        "desktop": desk,
        "pid": pid,
        "hwnd": hwnd,
        "checks": checks,
        "steps": steps,
        "passed": passed,
    });
    let report_path = out.join("mcp-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("mcp smoke checks failed");
    }
    println!("mcp smoke: PASS");
    Ok(())
}


// ---------------------------------------------------------------------------
// Harness end-to-end smoke: an external MCP client drives vdmcp-harness,
// which drives vdmcp-mcp, which drives the probe window on a private desktop.
// ---------------------------------------------------------------------------

fn desktop_harness_smoke(harness: &PathBuf, target: &PathBuf, out: &PathBuf, timeout_secs: u64) -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    let harness = std::fs::canonicalize(harness)
        .with_context(|| format!("canonicalize harness {}", harness.display()))?;
    let target = std::fs::canonicalize(target)
        .with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let log = out.join("harness-target.log");
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(out.join("harness-screenshot.png"));
    let _ = std::fs::remove_file(out.join("harness-report.json"));

    let mut c = McpClient::spawn(&harness)?;
    let mut steps: Vec<serde_json::Value> = Vec::new();

    // 1. initialize + notifications/initialized + ping
    let v = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "vdmcp-smoke", "version": env!("CARGO_PKG_VERSION") }
        }),
    )?;
    let init_ok = v.pointer("/result/serverInfo/name").and_then(|x| x.as_str()) == Some("vdmcp-harness")
        && v.pointer("/result/capabilities/tools").is_some();
    c.notify("notifications/initialized")?;
    steps.push(json!({ "step": "initialize", "ok": init_ok, "response": v }));
    let ping = c.request("ping", json!({}))?;
    let ping_ok = ping.get("error").is_none() && ping.pointer("/result").is_some();

    // 2. tools/list
    let v = c.request("tools/list", json!({}))?;
    let names: Vec<String> = v
        .pointer("/result/tools")
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(String::from)).collect())
        .unwrap_or_default();
    let tools_ok = [
        "vd_task_start",
        "vd_task_run",
        "vd_task_step",
        "vd_task_status",
        "vd_task_screenshot",
        "vd_task_close",
    ]
    .iter()
    .all(|n| names.iter().any(|x| x == n));
    steps.push(json!({ "step": "tools/list", "ok": tools_ok, "tools": names }));

    // 3. vd_task_start (spawns vdmcp-mcp, opens a private desktop)
    let desk_name = format!("vdmcp-harness-{}", std::process::id());
    let (e, _, st) = c.call(
        "vd_task_start",
        json!({
            "goal": "increment the counter, enable the check box, fill the edit and post raw input",
            "desktop": desk_name,
            "out_dir": out
        }),
    )?;
    let task_id = st["task_id"].as_str().unwrap_or("").to_string();
    let desk = st["desktop"].as_str().unwrap_or("").to_string();
    let start_ok = !e
        && !task_id.is_empty()
        && st["ok"] == true
        && desk == desk_name
        && st["verified"] == true
        && st.pointer("/server/name").and_then(|x| x.as_str()) == Some("vdmcp-mcp");
    steps.push(json!({ "step": "vd_task_start", "ok": start_ok, "result": st }));

    // 4. vd_task_step: launch the probe on the task's desktop
    let (e, _, st) = c.call(
        "vd_task_step",
        json!({
            "task_id": task_id,
            "step": { "op": "launch", "path": target, "args": ["--log", log], "timeout_ms": timeout_secs * 1000 }
        }),
    )?;
    let pid = st.pointer("/result/pid").and_then(|x| x.as_i64()).unwrap_or(0);
    let hwnd = st.pointer("/result/window/hwnd").and_then(|x| x.as_i64()).unwrap_or(0);
    let launch_ok = !e && st["ok"] == true && pid > 0 && hwnd != 0 && st["pid"] == pid && st["window"] == hwnd;
    steps.push(json!({ "step": "vd_task_step launch", "ok": launch_ok, "result": st }));

    // 5. vd_task_step: windows
    let (e, _, st) = c.call("vd_task_step", json!({ "task_id": task_id, "step": { "op": "windows" } }))?;
    let windows_ok = !e
        && st["ok"] == true
        && st
            .pointer("/result/windows")
            .and_then(|w| w.as_array())
            .map(|a| a.iter().any(|w| w["hwnd"] == hwnd))
            .unwrap_or(false);
    steps.push(json!({ "step": "vd_task_step windows", "ok": windows_ok }));
    let on_user_desktop = current_desktop_windows()?.into_iter().any(|w| w.pid == pid as u32);
    // Windows: a private desktop must keep the probe off the user's desktop.
    // macOS: shared-desktop semantics — the probe window is expected to be on
    // the current (user) desktop, because macOS has no private desktop object.
    let (isolation_key, isolation_ok) = if cfg!(target_os = "macos") {
        ("shared_desktop_visible", on_user_desktop)
    } else {
        ("no_leak_to_user_desktop", !on_user_desktop)
    };

    // 6. vd_task_screenshot → PNG image block + saved file in out_dir
    let (e, raw, st) = c.call("vd_task_screenshot", json!({ "task_id": task_id }))?;
    let img_b64 = raw
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|a| a.iter().find(|b| b["type"] == "image"))
        .and_then(|b| b["data"].as_str())
        .unwrap_or("")
        .to_string();
    let png_block_ok = img_b64.starts_with("iVBORw0KGgo")
        && raw["content"]
            .as_array()
            .map(|a| a.iter().any(|b| b["mimeType"] == "image/png"))
            .unwrap_or(false);
    let mut png_saved = 0usize;
    if let Some(bytes) = b64_decode(&img_b64) {
        if bytes.len() > 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            png_saved = bytes.len();
            std::fs::write(out.join("harness-screenshot.png"), &bytes)?;
        }
    }
    let saved_path = st["saved"].as_str().unwrap_or("").to_string();
    let saved_ok = !saved_path.is_empty()
        && std::path::Path::new(&saved_path).metadata().map(|m| m.len() as usize).unwrap_or(0) == png_saved
        && png_saved > 500;
    let shot_ok = !e
        && png_saved > 500
        && png_block_ok
        && saved_ok
        && st["distinct_colours"].as_u64().unwrap_or(0) >= 2
        && st["width"].as_u64().unwrap_or(0) > 0;
    steps.push(json!({ "step": "vd_task_screenshot", "ok": shot_ok, "meta": st, "png_bytes": png_saved, "saved": saved_path }));

    // 7. vd_task_run: one declarative plan, each step executed through vdmcp-mcp
    let log_s = log.to_string_lossy().to_string();
    let plan = json!([
        { "op": "find", "query": "点击 Increment 按钮" },
        { "op": "act", "query": "点击 Increment 按钮", "action": "invoke" },
        { "op": "expect", "kind": "last", "path": "changed", "equals": true },
        { "op": "expect", "kind": "text", "text": "Count: 1" },
        { "op": "act", "query": "勾选 Enable me", "action": "invoke" },
        { "op": "expect", "kind": "toggle", "name": "Enable me", "state": "on" },
        { "op": "act", "query": "101", "action": "set_value", "text": "from harness" },
        { "op": "expect", "kind": "value", "automation_id": "101", "equals": "from harness" },
        { "op": "input", "kind": "click", "x": 60, "y": 40, "button": "left" },
        { "op": "input", "kind": "text", "text": "hi" },
        { "op": "input", "kind": "key", "key": "enter" },
        { "op": "sleep", "ms": 400 },
        { "op": "expect", "kind": "log", "file": log_s, "contains": "click 60 40 left" },
        { "op": "expect", "kind": "log", "file": log_s, "contains": "text hi" },
        { "op": "expect", "kind": "log", "file": log_s, "contains": "button 1" },
        { "op": "expect", "kind": "log", "file": log_s, "contains": "checkbox 1" },
        { "op": "expect", "kind": "log", "file": log_s, "contains": "edit from harness" }
    ]);
    let plan_len = plan.as_array().map(|a| a.len()).unwrap_or(0) as u64;
    let (e, _, run) = c.call("vd_task_run", json!({ "task_id": task_id, "plan": plan }))?;
    let failed: Vec<serde_json::Value> = run["steps"]
        .as_array()
        .map(|a| a.iter().filter(|s| s["ok"] != true).cloned().collect())
        .unwrap_or_default();
    let plan_ok = !e && run["ok"] == true && run["executed"] == plan_len && run["total"] == plan_len && failed.is_empty();
    steps.push(json!({
        "step": "vd_task_run", "ok": plan_ok,
        "executed": run["executed"], "total": run["total"], "failed": failed, "run": run
    }));

    // 8. vd_task_status reflects the whole history of the task
    let (e, _, st) = c.call("vd_task_status", json!({ "task_id": task_id }))?;
    let expected_steps = 2 + plan_len;
    let status_ok = !e
        && st["ok"] == true
        && st["step_count"] == expected_steps
        && st["ok_count"] == expected_steps
        && st["failed_count"] == 0
        && st["pid"] == pid
        && st["window"] == hwnd
        && st["state"] == "open";
    steps.push(json!({ "step": "vd_task_status", "ok": status_ok, "result": st }));

    // 9. Negative: an unknown step op fails as a tool error with a JSON payload
    let (e, _, st) = c.call("vd_task_step", json!({ "task_id": task_id, "step": { "op": "nope" } }))?;
    let negative_ok = e
        && st["ok"] == false
        && st["error"].as_str().map(|s| s.contains("unknown step op")).unwrap_or(false);
    steps.push(json!({ "step": "negative unknown step op", "ok": negative_ok, "result": st }));

    // 10. vd_task_close kills the launched process, closes the desktop, forgets the task
    let (e, _, st) = c.call("vd_task_close", json!({ "task_id": task_id }))?;
    let close_ok = !e
        && st["ok"] == true
        && st["killed"].as_array().map(|a| a.iter().any(|p| p == &json!(pid))).unwrap_or(false);
    steps.push(json!({ "step": "vd_task_close", "ok": close_ok, "result": st }));
    let (e2, _, _) = c.call("vd_task_status", json!({ "task_id": task_id }))?;
    let forgotten_ok = e2;
    std::thread::sleep(Duration::from_millis(300));
    let target_gone = Desktop::kill(pid as u32).is_err();
    steps.push(json!({ "step": "after close", "ok": forgotten_ok && target_gone, "task_forgotten": forgotten_ok, "target_gone": target_gone }));

    let mut checks = json!({
        "initialize_ok": init_ok,
        "ping_ok": ping_ok,
        "tools_list_ok": tools_ok,
        "task_start_ok": start_ok,
        "launch_step_ok": launch_ok,
        "windows_step_ok": windows_ok,
        "screenshot_ok": shot_ok,
        "plan_ok": plan_ok,
        "status_ok": status_ok,
        "negative_step_rejected": negative_ok,
        "close_ok": close_ok && forgotten_ok && target_gone,
    });
    if let Some(map) = checks.as_object_mut() {
        map.insert(isolation_key.to_string(), json!(isolation_ok));
    }
    let passed = checks.as_object().map(|o| o.values().all(|v| v.as_bool() == Some(true))).unwrap_or(false);
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "harness": harness,
        "target": target,
        "desktop": desk,
        "task_id": task_id,
        "pid": pid,
        "hwnd": hwnd,
        "plan_len": plan_len,
        "checks": checks,
        "steps": steps,
        "passed": passed,
    });
    let report_path = out.join("harness-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("harness smoke checks failed");
    }
    println!("harness smoke: PASS");
    Ok(())
}

// ---------------------------------------------------------------------------
// macOS shared-desktop smoke
// ---------------------------------------------------------------------------

fn desktop_macos_smoke(target: &PathBuf, out: &PathBuf, timeout_secs: u64) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("macos-smoke is only available on macOS");
    }
    if !platform_supported() {
        bail!("unsupported on this platform");
    }
    let target = std::fs::canonicalize(target)
        .with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let log = out.join("macos-target.log");
    let _ = std::fs::remove_file(&log);
    let perms = vdmcp_core::permissions();
    println!("permissions: accessibility={} screen_recording={}", perms.accessibility, perms.screen_recording);

    let name = Desktop::unique_name("vdmcp-mac");
    let desktop = Desktop::create(&name).with_context(|| format!("desktop create ({name})"))?;
    let verified = desktop.verify()?;
    println!("desktop: {} -> {}", desktop.qualified_name(), verified);

    let pid = desktop
        .launch(&target, &["--log".into(), log.to_string_lossy().into_owned()], Some(&out))
        .context("launch probe on the shared desktop")?;
    println!("pid: {pid}");
    let win = desktop
        .wait_for_window(pid, Duration::from_secs(timeout_secs))?
        .with_context(|| format!("probe pid {pid} did not show a window within {timeout_secs}s"))?;
    println!("window: {}", win.label());

    let windows = desktop.windows()?;
    let listed = windows.iter().any(|w| w.hwnd == win.hwnd);
    let attached = Desktop::open(&name).map(|d| d.verify().map(|v| v == name).unwrap_or(false)).unwrap_or(false);

    let mut checks = serde_json::Map::new();
    checks.insert("desktop_verified".into(), json!(verified == name));
    checks.insert("process_launched".into(), json!(pid != 0));
    checks.insert("window_found".into(), json!(win.rect.width() > 40 && win.rect.height() > 40));
    checks.insert("window_listed_on_desktop".into(), json!(listed));
    checks.insert("open_attached_verify".into(), json!(attached));

    let mut tcc = serde_json::Map::new();

    // Capture (needs Screen Recording).
    if perms.screen_recording {
        match desktop.capture(win.hwnd) {
            Ok(frame) => {
                let colours = frame.distinct_colours();
                let png = frame.to_png()?;
                let png_path = out.join("macos-smoke-capture.png");
                std::fs::write(&png_path, &png)?;
                println!(
                    "capture: {}x{} distinct_colours={} -> {}",
                    frame.width,
                    frame.height,
                    colours,
                    png_path.display()
                );
                tcc.insert(
                    "capture".into(),
                    json!({"ran": true, "ok": colours > 1, "width": frame.width, "height": frame.height, "distinct_colours": colours}),
                );
            }
            Err(e) => {
                println!("capture failed: {e}");
                tcc.insert("capture".into(), json!({"ran": true, "ok": false, "error": e.to_string()}));
            }
        }
    } else {
        tcc.insert("capture".into(), json!({"ran": false, "skipped": "Screen Recording permission not granted"}));
    }

    // AX tree scan + AXPress + AXValue (needs Accessibility).
    if perms.accessibility {
        match vdmcp_uia::Uia::new() {
            Ok(uia) => match uia.scan(win.hwnd, 400) {
                Ok(controls) => {
                    let names: Vec<String> = controls
                        .iter()
                        .map(|c| format!("{}:{:?}", c.control_type, c.name))
                        .collect();
                    println!("ax scan: {} controls: {}", controls.len(), names.join(", "));
                    let has_button = controls.iter().any(|c| c.name == "Increment" && c.control_type == "Button");
                    let has_check = controls.iter().any(|c| c.name == "Enable me" && c.control_type == "CheckBox");
                    let has_text = controls.iter().any(|c| c.name == "Count: 0" && c.control_type == "Text");
                    let has_edit = controls
                        .iter()
                        .any(|c| c.control_type == "Edit" && c.automation_id == "101");
                    let m = vdmcp_uia::match_control("点击 Increment 按钮", &controls);
                    let mut invoked: Option<bool> = None;
                    if let Some(c) = &m.found {
                        match uia.invoke(win.hwnd, c) {
                            Ok(a) => {
                                println!("invoke: method={} ok={}", a.method, a.ok);
                                invoked = Some(a.ok);
                            }
                            Err(e) => println!("invoke failed: {e}"),
                        }
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    let log_text = std::fs::read_to_string(&log).unwrap_or_default();
                    let button_clicked = log_text.contains("button 1");
                    let mut set_ok = false;
                    let mut edit_value = String::new();
                    if let Some(ed) = controls
                        .iter()
                        .find(|c| c.control_type == "Edit" && c.automation_id == "101")
                    {
                        if let Ok(a) = uia.set_value(win.hwnd, ed, "vdmcp ok") {
                            set_ok = a.ok;
                        }
                        if let Ok(v) = uia.get_value(win.hwnd, ed) {
                            edit_value = v.clone();
                            set_ok = set_ok && v == "vdmcp ok";
                        }
                    }
                    let ax_ok = has_button
                        && has_check
                        && has_text
                        && has_edit
                        && m.found.is_some()
                        && invoked == Some(true)
                        && button_clicked
                        && set_ok;
                    println!(
                        "ax checks: button={has_button} checkbox={has_check} text={has_text} edit={has_edit} match={:?} invoked={invoked:?} button_clicked={button_clicked} set_value={set_ok} value={edit_value:?}",
                        m.found.as_ref().map(|c| c.name.clone())
                    );
                    tcc.insert(
                        "ax".into(),
                        json!({
                            "ran": true, "ok": ax_ok, "controls": controls.len(),
                            "button": has_button, "checkbox": has_check, "text": has_text, "edit": has_edit,
                            "match": m.found.as_ref().map(|c| c.name.clone()), "invoked": invoked,
                            "button_clicked": button_clicked, "set_value": set_ok, "edit_value": edit_value,
                        }),
                    );
                }
                Err(e) => {
                    println!("ax scan failed: {e}");
                    tcc.insert("ax".into(), json!({"ran": true, "ok": false, "error": e.to_string()}));
                }
            },
            Err(e) => {
                println!("ax init failed: {e}");
                tcc.insert("ax".into(), json!({"ran": true, "ok": false, "error": e.to_string()}));
            }
        }
    } else {
        tcc.insert("ax".into(), json!({"ran": false, "skipped": "Accessibility permission not granted"}));
    }

    // CGEventPostToPid click + Unicode keyboard text (needs Accessibility).
    if perms.accessibility {
        let mut input_error: Option<String> = None;
        if let Err(e) = desktop.move_client(win.hwnd, 60, 40) {
            input_error = Some(e.to_string());
        }
        if input_error.is_none() {
            if let Err(e) = desktop.click_client(win.hwnd, 60, 40, MouseButton::Left) {
                input_error = Some(e.to_string());
            }
        }
        std::thread::sleep(Duration::from_millis(250));
        if input_error.is_none() {
            if let Err(e) = desktop.type_text(win.hwnd, "vdmcp ok") {
                input_error = Some(e.to_string());
            }
        }
        std::thread::sleep(Duration::from_millis(700));
        let log_text = std::fs::read_to_string(&log).unwrap_or_default();
        let click_logged = log_text.contains("click 60 40 left");
        let text_logged = log_text.contains("text vdmcp ok");
        let title_now = desktop
            .windows_of(pid)
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|w| w.title)
            .unwrap_or_default();
        let title_ok = title_now.contains("vdmcp ok");
        let title_check = if perms.screen_recording {
            "checked"
        } else {
            "skipped (window names need Screen Recording)"
        };
        let input_ok = input_error.is_none() && click_logged && text_logged && (title_ok || !perms.screen_recording);
        println!(
            "input: click_logged={click_logged} text_logged={text_logged} title={title_now:?} ({title_check}) error={input_error:?}"
        );
        tcc.insert(
            "input".into(),
            json!({
                "ran": true, "ok": input_ok, "click_logged": click_logged, "text_logged": text_logged,
                "title_updated": title_ok, "title_check": title_check, "error": input_error,
            }),
        );
    } else {
        tcc.insert("input".into(), json!({"ran": false, "skipped": "Accessibility permission not granted"}));
    }

    let _ = Desktop::kill(pid);
    std::thread::sleep(Duration::from_millis(300));
    drop(desktop);
    let cleaned = Desktop::open(&name).is_err();
    checks.insert("registry_cleanup".into(), json!(cleaned));

    let required_ok = checks.values().all(|v| v.as_bool() == Some(true));
    // TCC-gated checks that actually ran must also pass; skipped ones carry no
    // `ok` field and do not fail the smoke.
    let tcc_ok = tcc.values().all(|v| v.get("ok").and_then(|x| x.as_bool()).unwrap_or(true));
    let passed = required_ok && tcc_ok;
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "backend": "macos-shared-desktop",
        "desktop": name,
        "pid": pid,
        "window": win,
        "permissions": { "accessibility": perms.accessibility, "screen_recording": perms.screen_recording },
        "checks": checks,
        "tcc_checks": tcc,
        "log": std::fs::read_to_string(&log).unwrap_or_default(),
        "required_ok": required_ok,
        "tcc_ok": tcc_ok,
        "passed": passed,
    });
    let report_path = out.join("macos-smoke-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("macos smoke checks failed (required_ok={required_ok}, tcc_ok={tcc_ok})");
    }
    println!("macos smoke: PASS (required checks + every TCC check that ran)");
    Ok(())
}


// ---------------------------------------------------------------------------
// Alpha 26: Streamable HTTP + cross-session attach self test
//
// Spawns `vdmcp-mcp --http` and `vdmcp-harness --http` on ephemeral loopback
// ports, drives them from several independent MCP sessions over real HTTP
// sockets (bearer token), attaches a second session to a desktop opened by the
// first and to a harness task desktop, and checks that detaching leaves the
// owner's desktop alive. A tiny blocking HTTP/1.1 client is enough: the
// transport answers every response with `Connection: close`.
// ---------------------------------------------------------------------------

struct HttpResp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResp {
    fn header(&self, name: &str) -> Option<&str> {
        let want = name.to_ascii_lowercase();
        self.headers.iter().find(|(k, _)| *k == want).map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.body).with_context(|| {
            format!("HTTP {} body is not JSON: {}", self.status, String::from_utf8_lossy(&self.body))
        })
    }
}

fn http_request(addr: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<HttpResp> {
    use std::io::{Read, Write};
    let sock: std::net::SocketAddr = addr.parse().with_context(|| format!("bad loopback address {addr:?}"))?;
    let mut stream =
        std::net::TcpStream::connect_timeout(&sock, Duration::from_secs(5)).with_context(|| format!("connect {addr}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let payload = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        payload.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).with_context(|| format!("write {method} {path} request"))?;
    if !payload.is_empty() {
        stream.write_all(payload)?;
    }
    stream.flush()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).with_context(|| format!("read {method} {path} response"))?;
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .with_context(|| format!("HTTP response to {method} {path} has no header terminator"))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .with_context(|| format!("bad HTTP status line {status_line:?} for {method} {path}"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())))
        .collect();
    Ok(HttpResp { status, headers, body: raw[split + 4..].to_vec() })
}

/// One MCP client session over Streamable HTTP (`POST /mcp` with a bearer token
/// and `Mcp-Session-Id`).
struct HttpMcp {
    addr: String,
    token: String,
    session: Option<String>,
    next_id: i64,
}

impl HttpMcp {
    fn new(addr: &str, token: &str) -> Self {
        Self { addr: addr.to_string(), token: token.to_string(), session: None, next_id: 0 }
    }

    /// POST one JSON-RPC message. `session` overrides the session header (used
    /// to probe the 400 / 404 paths and the 403 Origin guard).
    fn post(&self, body: &serde_json::Value, session: Option<&str>, extra: &[(&str, &str)]) -> Result<HttpResp> {
        let auth = format!("Bearer {}", self.token);
        let mut headers: Vec<(&str, &str)> = vec![("Content-Type", "application/json"), ("Authorization", &auth)];
        if let Some(sid) = session {
            headers.push(("Mcp-Session-Id", sid));
            headers.push(("MCP-Protocol-Version", "2025-06-18"));
        }
        headers.extend_from_slice(extra);
        let payload = body.to_string();
        http_request(&self.addr, "POST", "/mcp", &headers, Some(payload.as_bytes()))
    }

    /// `initialize` + `notifications/initialized`; stores the returned session
    /// id. Returns `(ok, initialize response)` where `ok` also requires the
    /// notification to be accepted with 202 and an empty body.
    fn initialize(&mut self, expect_server: &str) -> Result<(bool, serde_json::Value)> {
        self.next_id += 1;
        let body = json!({
            "jsonrpc": "2.0",
            "id": self.next_id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "vdmcp-http-smoke", "version": env!("CARGO_PKG_VERSION") }
            }
        });
        let resp = self.post(&body, None, &[])?;
        if resp.status != 200 {
            bail!("initialize over HTTP returned status {}: {}", resp.status, String::from_utf8_lossy(&resp.body));
        }
        let sid = resp
            .header("mcp-session-id")
            .context("initialize response has no Mcp-Session-Id header")?
            .to_string();
        let v = resp.json()?;
        self.session = Some(sid);
        let n = self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), self.session.as_deref(), &[])?;
        let ok = v.pointer("/result/serverInfo/name").and_then(|x| x.as_str()) == Some(expect_server)
            && v.pointer("/result/capabilities/tools").is_some()
            && n.status == 202
            && n.body.is_empty();
        Ok((ok, v))
    }

    fn request(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        self.next_id += 1;
        let id = self.next_id;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let resp = self.post(&body, self.session.as_deref(), &[])?;
        if resp.status != 200 {
            bail!("{method} over HTTP returned status {}: {}", resp.status, String::from_utf8_lossy(&resp.body));
        }
        let v = resp.json()?;
        if v.get("id").and_then(|x| x.as_i64()) != Some(id) {
            bail!("{method}: response id {} does not match request id {id}", v["id"]);
        }
        Ok(v)
    }

    /// `tools/call` → (is_error, raw result object, parsed text JSON or the raw string).
    fn call(&mut self, name: &str, args: serde_json::Value) -> Result<(bool, serde_json::Value, serde_json::Value)> {
        let v = self.request("tools/call", json!({ "name": name, "arguments": args }))?;
        if let Some(err) = v.get("error") {
            bail!("protocol error calling {name}: {err}");
        }
        let result = v.get("result").cloned().unwrap_or(serde_json::Value::Null);
        let is_error = result.get("isError").and_then(|b| b.as_bool()).unwrap_or(false);
        let text = result
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|a| a.iter().find(|b| b.get("type").and_then(|t| t.as_str()) == Some("text")))
            .and_then(|b| b.get("text").and_then(|t| t.as_str()))
            .unwrap_or("");
        let parsed: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        Ok((is_error, result, parsed))
    }

    /// `DELETE /mcp` → HTTP status (204 closes the session).
    fn delete(&self) -> Result<u16> {
        let sid = self.session.clone().unwrap_or_default();
        let auth = format!("Bearer {}", self.token);
        let resp = http_request(&self.addr, "DELETE", "/mcp", &[("Authorization", &auth), ("Mcp-Session-Id", &sid)], None)?;
        Ok(resp.status)
    }
}

fn free_loopback_port() -> Result<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").context("bind an ephemeral loopback port")?;
    Ok(l.local_addr()?.port())
}

fn wait_for_port(addr: &str, timeout: Duration) -> bool {
    let Ok(sock) = addr.parse::<std::net::SocketAddr>() else { return false };
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(&sock, Duration::from_millis(200)).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// A spawned HTTP service; killed and reaped on drop so a failed smoke never
/// leaves `vdmcp-mcp` / `vdmcp-harness` behind.
struct ServiceChild(std::process::Child);

impl Drop for ServiceChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_http_service(bin: &std::path::Path, args: &[&str], envs: &[(&str, &str)], log_path: &std::path::Path) -> Result<ServiceChild> {
    use std::process::{Command as Proc, Stdio};
    let log = std::fs::File::create(log_path).with_context(|| format!("create {}", log_path.display()))?;
    let err = log.try_clone()?;
    let child = Proc::new(bin)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
        .with_context(|| format!("spawn {}", bin.display()))?;
    Ok(ServiceChild(child))
}

/// Decode the PNG image block of a `vd_screenshot` / `vd_task_screenshot` result.
fn image_block_png(raw: &serde_json::Value) -> (bool, Vec<u8>) {
    let img_b64 = raw
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|a| a.iter().find(|b| b["type"] == "image"))
        .and_then(|b| b["data"].as_str())
        .unwrap_or("");
    let block_ok = img_b64.starts_with("iVBORw0KGgo")
        && raw["content"]
            .as_array()
            .map(|a| a.iter().any(|b| b["mimeType"] == "image/png"))
            .unwrap_or(false);
    (block_ok, b64_decode(img_b64).unwrap_or_default())
}

/// Wait until `pid` can no longer be signalled: the process was killed and
/// reaped (macOS reaper thread) / is gone (Windows).
fn process_gone(pid: i64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if Desktop::kill(pid as u32).is_err() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn desktop_http_smoke(server: &PathBuf, harness: &PathBuf, target: &PathBuf, out: &PathBuf, timeout_secs: u64) -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (desktop backend supports Windows and macOS)");
    }
    let server = std::fs::canonicalize(server).with_context(|| format!("canonicalize server {}", server.display()))?;
    let harness = std::fs::canonicalize(harness).with_context(|| format!("canonicalize harness {}", harness.display()))?;
    let target = std::fs::canonicalize(target).with_context(|| format!("canonicalize target {}", target.display()))?;
    std::fs::create_dir_all(out).with_context(|| format!("create out dir {}", out.display()))?;
    let out = std::fs::canonicalize(out)?;
    let probe_log = out.join("http-attach-target.log");
    let task_log = out.join("http-harness-target.log");
    let _ = std::fs::remove_file(&probe_log);
    let _ = std::fs::remove_file(&task_log);
    let _ = std::fs::remove_file(out.join("http-mcp-screenshot.png"));
    let _ = std::fs::remove_file(out.join("http-report.json"));

    let token = format!("vdmcp-http-smoke-{}", std::process::id());
    let good_auth = format!("Bearer {token}");
    let mcp_port = free_loopback_port()?;
    let mcp_addr = format!("127.0.0.1:{mcp_port}");
    let harness_port = free_loopback_port()?;
    let harness_addr = format!("127.0.0.1:{harness_port}");
    let mcp_log = out.join("http-mcp.log");
    let harness_log = out.join("http-harness.log");

    let _mcp_child = spawn_http_service(&server, &["--http", &mcp_addr], &[("VDMCP_HTTP_TOKEN", token.as_str())], &mcp_log)?;
    let inner_server = server.to_string_lossy().to_string();
    let _harness_child = spawn_http_service(
        &harness,
        &["--http", &harness_addr, "--server", &inner_server],
        &[("VDMCP_HARNESS_HTTP_TOKEN", token.as_str())],
        &harness_log,
    )?;

    let mcp_ready = wait_for_port(&mcp_addr, Duration::from_secs(15));
    if !mcp_ready {
        let text = std::fs::read_to_string(&mcp_log).unwrap_or_default();
        bail!("vdmcp-mcp --http did not start listening on {mcp_addr}\nlog:\n{text}");
    }
    let harness_ready = wait_for_port(&harness_addr, Duration::from_secs(15));
    if !harness_ready {
        let text = std::fs::read_to_string(&harness_log).unwrap_or_default();
        bail!("vdmcp-harness --http did not start listening on {harness_addr}\nlog:\n{text}");
    }

    let mut steps: Vec<serde_json::Value> = Vec::new();
    let init_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "vdmcp-http-smoke", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let init_bytes = init_body.to_string();

    // ---- Phase A1: HTTP guards on vdmcp-mcp --------------------------------
    let no_auth = http_request(&mcp_addr, "POST", "/mcp", &[("Content-Type", "application/json")], Some(init_bytes.as_bytes()))?;
    let mcp_auth_required = no_auth.status == 401
        && no_auth.header("www-authenticate").map(|v| v.contains("Bearer realm=\"vdmcp-mcp\"")).unwrap_or(false);
    let wrong_auth = http_request(
        &mcp_addr,
        "POST",
        "/mcp",
        &[("Content-Type", "application/json"), ("Authorization", "Bearer not-the-token")],
        Some(init_bytes.as_bytes()),
    )?;
    let mcp_wrong_token_rejected = wrong_auth.status == 401;
    let evil_origin = http_request(
        &mcp_addr,
        "POST",
        "/mcp",
        &[("Content-Type", "application/json"), ("Authorization", &good_auth), ("Origin", "http://evil.example")],
        Some(init_bytes.as_bytes()),
    )?;
    let mcp_foreign_origin_rejected = evil_origin.status == 403;
    steps.push(json!({
        "step": "mcp http guards",
        "no_auth_status": no_auth.status,
        "wrong_token_status": wrong_auth.status,
        "foreign_origin_status": evil_origin.status,
        "auth_required": mcp_auth_required,
        "wrong_token_rejected": mcp_wrong_token_rejected,
        "foreign_origin_rejected": mcp_foreign_origin_rejected,
    }));

    // ---- Phase A2: session A opens a desktop over HTTP ---------------------
    let mut a = HttpMcp::new(&mcp_addr, &token);
    let (mcp_init_ok, init_v) = a.initialize("vdmcp-mcp")?;
    let sid_a = a.session.clone().unwrap_or_default();
    let mcp_session_id_shape = sid_a.len() == 32 && sid_a.chars().all(|c| c.is_ascii_hexdigit());
    steps.push(json!({ "step": "mcp session A initialize", "ok": mcp_init_ok, "session": sid_a, "response": init_v }));

    let v = a.request("tools/list", json!({}))?;
    let mcp_names: Vec<String> = v
        .pointer("/result/tools")
        .and_then(|t| t.as_array())
        .map(|arr| arr.iter().filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(String::from)).collect())
        .unwrap_or_default();
    let mcp_tools_ok = [
        "vd_status", "vd_open", "vd_list", "vd_windows", "vd_launch", "vd_screenshot", "vd_scan", "vd_find", "vd_act",
        "vd_input", "vd_close", "vd_close_desktop", "vd_attach",
    ]
    .iter()
    .all(|n| mcp_names.iter().any(|x| x == n));
    steps.push(json!({ "step": "mcp session A tools/list", "ok": mcp_tools_ok, "tools": mcp_names }));

    let probe_body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let no_session = a.post(&probe_body, None, &[])?;
    let unknown_session = a.post(&probe_body, Some("00000000000000000000000000000000"), &[])?;
    let mcp_missing_session_400 = no_session.status == 400;
    let mcp_unknown_session_404 = unknown_session.status == 404;

    let (e, _, st) = a.call("vd_open", json!({}))?;
    let desk = st["desktop"].as_str().unwrap_or("").to_string();
    let open_ok = !e
        && st["ok"] == true
        && vdmcp_core::is_vdmcp_desktop_name(&desk)
        && st["verified"] == st["desktop"]
        && st["attached"] == false;
    steps.push(json!({ "step": "vd_open (session A)", "ok": open_ok, "result": st }));

    let (e, _, st) = a.call(
        "vd_launch",
        json!({ "desktop": desk, "path": target, "args": ["--log", probe_log], "wait": true, "timeout_ms": timeout_secs * 1000 }),
    )?;
    let pid = st["pid"].as_i64().unwrap_or(0);
    let hwnd = st.pointer("/window/hwnd").and_then(|x| x.as_i64()).unwrap_or(0);
    let launch_ok = !e && st["ok"] == true && pid > 0 && hwnd != 0;
    steps.push(json!({ "step": "vd_launch (session A)", "ok": launch_ok, "pid": pid, "hwnd": hwnd }));

    let (e, _, st) = a.call("vd_windows", json!({ "desktop": desk }))?;
    let windows_ok = !e && st["windows"].as_array().map(|arr| arr.iter().any(|w| w["hwnd"] == hwnd)).unwrap_or(false);
    steps.push(json!({ "step": "vd_windows (session A)", "ok": windows_ok, "result": st }));

    let (e, raw, meta) = a.call("vd_screenshot", json!({ "window": hwnd }))?;
    let (png_block_ok, png_bytes) = image_block_png(&raw);
    let mut png_saved = 0usize;
    if !png_bytes.is_empty() {
        png_saved = png_bytes.len();
        std::fs::write(out.join("http-mcp-screenshot.png"), &png_bytes)?;
    }
    let shot_ok = !e
        && png_block_ok
        && png_saved > 500
        && meta["distinct_colours"].as_u64().unwrap_or(0) >= 2
        && meta["width"].as_u64().unwrap_or(0) > 0;
    steps.push(json!({ "step": "vd_screenshot (session A)", "ok": shot_ok, "meta": meta, "png_bytes": png_saved }));

    // ---- Phase A3: session B attaches to session A's desktop ----------------
    let mut b = HttpMcp::new(&mcp_addr, &token);
    let (b_init_ok, _) = b.initialize("vdmcp-mcp")?;
    let sid_b = b.session.clone().unwrap_or_default();
    let attach_session_ok = b_init_ok && !sid_b.is_empty() && sid_b != sid_a;

    let (e, _, st) = b.call("vd_attach", json!({ "desktop": desk }))?;
    let attach_ok = !e
        && st["ok"] == true
        && st["attached"] == true
        && st["desktop"] == desk.as_str()
        && st["verified"] == desk.as_str()
        && st["qualified_name"] == desk.as_str()
        && st["windows"].as_u64().unwrap_or(0) >= 1;
    steps.push(json!({ "step": "vd_attach (session B)", "ok": attach_ok, "result": st }));

    let (e, _, st) = b.call("vd_list", json!({}))?;
    let attach_listed_ok = !e
        && st["desktops"]
            .as_array()
            .map(|arr| arr.len() == 1 && arr[0]["name"] == desk.as_str() && arr[0]["attached"] == true)
            .unwrap_or(false);
    steps.push(json!({ "step": "vd_list (session B)", "ok": attach_listed_ok, "result": st }));

    let (e, _, st) = b.call("vd_windows", json!({ "desktop": desk }))?;
    let attach_windows_ok = !e && st["windows"].as_array().map(|arr| arr.iter().any(|w| w["hwnd"] == hwnd)).unwrap_or(false);
    steps.push(json!({ "step": "vd_windows (session B, attached)", "ok": attach_windows_ok, "result": st }));

    let (e, _, st) = b.call("vd_find", json!({ "window": hwnd, "query": "点击 Increment 按钮" }))?;
    let attach_find_ok = !e && st["found"]["name"] == "Increment" && st["score"] == 100;
    steps.push(json!({ "step": "vd_find (session B, attached)", "ok": attach_find_ok, "found": st["found"]["name"], "score": st["score"] }));

    let (e, _, st) = b.call("vd_act", json!({ "window": hwnd, "query": "点击 Increment 按钮" }))?;
    let attach_invoke_ok = !e
        && st["method"] == "invoke"
        && st["changed"] == true
        && st["probe"]["stable"] == true
        && st["after_control"]["name"] == "Increment";
    steps.push(json!({
        "step": "vd_act invoke (session B, attached)", "ok": attach_invoke_ok,
        "method": st["method"], "changed": st["changed"], "probe": st["probe"]
    }));

    let (e, _, st) = a.call("vd_scan", json!({ "window": hwnd }))?;
    let owner_sees_attached_action = !e
        && st["controls"].as_array().map(|arr| arr.iter().any(|c| c["name"] == "Count: 1")).unwrap_or(false);
    steps.push(json!({ "step": "vd_scan (session A, after B invoked)", "ok": owner_sees_attached_action }));

    let (e_bad, _, st_bad) = b.call("vd_attach", json!({ "desktop": "Default" }))?;
    let attach_bad_name_rejected = e_bad && st_bad.as_str().map(|s| s.contains("cannot be attached")).unwrap_or(false);
    let (e_missing, _, st_missing) = b.call("vd_attach", json!({ "desktop": "vdmcp-999999-9" }))?;
    let attach_missing_rejected =
        e_missing && st_missing.as_str().map(|s| s.contains("cannot open desktop")).unwrap_or(false);
    let (e_dup, _, st_dup) = b.call("vd_attach", json!({ "desktop": desk }))?;
    let attach_duplicate_rejected = e_dup && st_dup.as_str().map(|s| s.contains("already managed")).unwrap_or(false);
    steps.push(json!({
        "step": "vd_attach negatives (session B)",
        "bad_name": st_bad, "missing": st_missing, "duplicate": st_dup
    }));

    // Detach from B: only drops B's handle, kills nothing.
    let (e, _, st) = b.call("vd_close_desktop", json!({ "desktop": desk }))?;
    let detach_ok = !e
        && st["ok"] == true
        && st["attached"] == true
        && st["detached"] == true
        && st["killed"].as_array().map(|k| k.is_empty()).unwrap_or(false);
    let (e2, _, st2) = b.call("vd_list", json!({}))?;
    let b_list_empty = !e2 && st2["desktops"].as_array().map(|arr| arr.is_empty()).unwrap_or(false);
    let attach_detach_only = detach_ok && b_list_empty;
    steps.push(json!({ "step": "vd_close_desktop (session B, detach)", "ok": attach_detach_only, "result": st }));

    // Owner keeps the desktop and the probe.
    let (e, _, st) = a.call("vd_list", json!({}))?;
    let a_still_owns = !e
        && st["desktops"]
            .as_array()
            .map(|arr| arr.len() == 1 && arr[0]["name"] == desk.as_str() && arr[0]["attached"] == false)
            .unwrap_or(false);
    let (e, _, st) = a.call("vd_windows", json!({ "desktop": desk }))?;
    let a_windows_after_detach = !e && st["windows"].as_array().map(|arr| arr.iter().any(|w| w["hwnd"] == hwnd)).unwrap_or(false);
    let (e, _, st) = a.call("vd_scan", json!({ "window": hwnd }))?;
    let a_scan_after_detach = !e
        && st["controls"].as_array().map(|arr| arr.iter().any(|c| c["name"] == "Count: 1")).unwrap_or(false);
    let owner_desktop_survives_detach = a_still_owns && a_windows_after_detach && a_scan_after_detach;
    steps.push(json!({
        "step": "owner after detach", "ok": owner_desktop_survives_detach,
        "still_owns": a_still_owns, "windows": a_windows_after_detach, "scan_count_1": a_scan_after_detach
    }));

    let (e, _, st) = a.call("vd_act", json!({ "window": hwnd, "query": "点击 Increment 按钮" }))?;
    let a_act_ok = !e && st["changed"] == true;
    let (e2, _, st2) = a.call("vd_scan", json!({ "window": hwnd }))?;
    let owner_controls_after_detach =
        a_act_ok && !e2 && st2["controls"].as_array().map(|arr| arr.iter().any(|c| c["name"] == "Count: 2")).unwrap_or(false);
    steps.push(json!({ "step": "owner drives after detach", "ok": owner_controls_after_detach, "act_changed": a_act_ok }));

    // B ends its session; reusing the id is 404.
    let b_del = b.delete()?;
    let b_reuse = b.post(&probe_body, Some(&sid_b), &[])?;
    let session_delete_204_404 = b_del == 204 && b_reuse.status == 404;
    steps.push(json!({ "step": "DELETE session B", "delete_status": b_del, "reuse_status": b_reuse.status }));

    // A cleans up: kill the probe, close the desktop, end the session.
    let (e1, _, st1) = a.call("vd_close", json!({ "pid": pid }))?;
    let (e2, _, st2) = a.call("vd_close_desktop", json!({ "desktop": desk }))?;
    let (e3, _, st3) = a.call("vd_list", json!({}))?;
    let a_del = a.delete()?;
    let target_gone = process_gone(pid);
    let attach_cleanup_ok = !e1
        && st1["ok"] == true
        && !e2
        && st2["ok"] == true
        && st2["attached"] == false
        && !e3
        && st3["desktops"].as_array().map(|arr| arr.is_empty()).unwrap_or(false)
        && a_del == 204
        && target_gone;
    steps.push(json!({
        "step": "cleanup (session A)", "ok": attach_cleanup_ok,
        "vd_close": st1, "vd_close_desktop": st2, "delete_status": a_del, "target_gone": target_gone
    }));

    // ---- Phase B: harness over HTTP + attaching to a task desktop ----------
    let h_no_auth = http_request(&harness_addr, "POST", "/mcp", &[("Content-Type", "application/json")], Some(init_bytes.as_bytes()))?;
    let harness_auth_required = h_no_auth.status == 401
        && h_no_auth.header("www-authenticate").map(|v| v.contains("Bearer realm=\"vdmcp-harness\"")).unwrap_or(false);
    steps.push(json!({ "step": "harness http guard", "no_auth_status": h_no_auth.status, "ok": harness_auth_required }));

    let mut h = HttpMcp::new(&harness_addr, &token);
    let (harness_init_ok, h_init_v) = h.initialize("vdmcp-harness")?;
    let sid_h = h.session.clone().unwrap_or_default();
    steps.push(json!({ "step": "harness initialize", "ok": harness_init_ok, "session": sid_h, "response": h_init_v }));

    let h_no_session = h.post(&probe_body, None, &[])?;
    let h_unknown = h.post(&probe_body, Some("00000000000000000000000000000000"), &[])?;
    let harness_missing_session_400 = h_no_session.status == 400 && h_unknown.status == 404;

    let v = h.request("tools/list", json!({}))?;
    let h_names: Vec<String> = v
        .pointer("/result/tools")
        .and_then(|t| t.as_array())
        .map(|arr| arr.iter().filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(String::from)).collect())
        .unwrap_or_default();
    let harness_tools_ok = ["vd_task_start", "vd_task_run", "vd_task_step", "vd_task_status", "vd_task_screenshot", "vd_task_close"]
        .iter()
        .all(|n| h_names.iter().any(|x| x == n));
    steps.push(json!({ "step": "harness tools/list", "ok": harness_tools_ok, "tools": h_names }));

    let (e, _, st) = h.call(
        "vd_task_start",
        json!({ "goal": "an attached MCP session increments the counter of a harness task desktop", "out_dir": out }),
    )?;
    let task_id = st["task_id"].as_str().unwrap_or("").to_string();
    let h_desk = st["desktop"].as_str().unwrap_or("").to_string();
    let task_start_ok = !e
        && st["ok"] == true
        && !task_id.is_empty()
        && vdmcp_core::is_vdmcp_desktop_name(&h_desk)
        && h_desk != desk
        && st["verified"] == true
        && st.pointer("/server/name").and_then(|x| x.as_str()) == Some("vdmcp-mcp");
    steps.push(json!({ "step": "vd_task_start (harness)", "ok": task_start_ok, "result": st }));

    // Session C on the vdmcp-mcp process attaches to the task desktop before
    // the task has launched anything.
    let mut c = HttpMcp::new(&mcp_addr, &token);
    let (c_init_ok, _) = c.initialize("vdmcp-mcp")?;
    let sid_c = c.session.clone().unwrap_or_default();
    let (e, _, st) = c.call("vd_attach", json!({ "desktop": h_desk }))?;
    let attach_fresh_task_desktop = c_init_ok
        && sid_c != sid_a
        && !e
        && st["ok"] == true
        && st["attached"] == true
        && st["desktop"] == h_desk.as_str()
        && st["verified"] == h_desk.as_str()
        && st["windows"] == 0;
    steps.push(json!({ "step": "vd_attach to fresh task desktop (session C)", "ok": attach_fresh_task_desktop, "result": st }));

    let plan1 = json!([
        { "op": "launch", "path": target, "args": ["--log", task_log], "timeout_ms": timeout_secs * 1000 },
        { "op": "windows" },
        { "op": "find", "query": "点击 Increment 按钮" },
        { "op": "act", "query": "点击 Increment 按钮", "action": "invoke" },
        { "op": "expect", "kind": "text", "text": "Count: 1" },
        { "op": "screenshot" }
    ]);
    let (e, _, run1) = h.call("vd_task_run", json!({ "task_id": task_id, "plan": plan1 }))?;
    let failed1: Vec<serde_json::Value> = run1["steps"]
        .as_array()
        .map(|a| a.iter().filter(|s| s["ok"] != true).cloned().collect())
        .unwrap_or_default();
    let task_plan_ok = !e && run1["ok"] == true && run1["executed"] == 6 && run1["total"] == 6 && failed1.is_empty();
    steps.push(json!({
        "step": "vd_task_run plan 1 (harness)", "ok": task_plan_ok,
        "executed": run1["executed"], "total": run1["total"], "failed": failed1
    }));

    let (e, _, st) = h.call("vd_task_status", json!({ "task_id": task_id }))?;
    let task_pid = st["pid"].as_i64().unwrap_or(0);
    let task_hwnd = st["window"].as_i64().unwrap_or(0);
    let task_open_ok = !e
        && st["ok"] == true
        && st["state"] == "open"
        && st["desktop"] == h_desk.as_str()
        && task_pid > 0
        && task_hwnd != 0
        && st["failed_count"] == 0;
    steps.push(json!({ "step": "vd_task_status (harness)", "ok": task_open_ok, "pid": task_pid, "window": task_hwnd }));

    let (e, _, st) = c.call("vd_windows", json!({ "desktop": h_desk }))?;
    let attached_sees_task_window = !e
        && st["windows"]
            .as_array()
            .map(|arr| arr.iter().any(|w| w["hwnd"] == task_hwnd && w["pid"] == task_pid))
            .unwrap_or(false);
    steps.push(json!({ "step": "vd_windows on task desktop (session C)", "ok": attached_sees_task_window, "result": st }));

    let (e, _, st) = c.call("vd_scan", json!({ "window": task_hwnd }))?;
    let attached_scans_task = !e
        && st["controls"].as_array().map(|arr| arr.iter().any(|c| c["name"] == "Count: 1")).unwrap_or(false)
        && st["controls"].as_array().map(|arr| arr.iter().any(|c| c["name"] == "Increment")).unwrap_or(false);
    steps.push(json!({ "step": "vd_scan on task window (session C)", "ok": attached_scans_task }));

    let (e, _, st) = c.call("vd_act", json!({ "window": task_hwnd, "query": "点击 Increment 按钮" }))?;
    let attached_invoke_on_task = !e && st["changed"] == true && st["after_control"]["name"] == "Increment";
    steps.push(json!({
        "step": "vd_act invoke on task window (session C)", "ok": attached_invoke_on_task,
        "method": st["method"], "changed": st["changed"]
    }));

    let plan2 = json!([
        { "op": "expect", "kind": "text", "text": "Count: 2" },
        { "op": "screenshot" }
    ]);
    let (e, _, run2) = h.call("vd_task_run", json!({ "task_id": task_id, "plan": plan2 }))?;
    let failed2: Vec<serde_json::Value> = run2["steps"]
        .as_array()
        .map(|a| a.iter().filter(|s| s["ok"] != true).cloned().collect())
        .unwrap_or_default();
    let task_sees_attached_action = !e && run2["ok"] == true && run2["executed"] == 2 && run2["total"] == 2 && failed2.is_empty();
    steps.push(json!({
        "step": "vd_task_run plan 2 (harness, expects Count: 2)", "ok": task_sees_attached_action,
        "executed": run2["executed"], "total": run2["total"], "failed": failed2
    }));

    // C detaches; the harness task stays open with the same process/window.
    let (e, _, st) = c.call("vd_close_desktop", json!({ "desktop": h_desk }))?;
    let c_detach_ok = !e
        && st["ok"] == true
        && st["attached"] == true
        && st["detached"] == true
        && st["killed"].as_array().map(|k| k.is_empty()).unwrap_or(false);
    let (e2, _, st2) = c.call("vd_list", json!({}))?;
    let c_list_empty = !e2 && st2["desktops"].as_array().map(|arr| arr.is_empty()).unwrap_or(false);
    let (e3, _, st3) = h.call("vd_task_status", json!({ "task_id": task_id }))?;
    let task_still_open = !e3
        && st3["ok"] == true
        && st3["state"] == "open"
        && st3["pid"] == task_pid
        && st3["window"] == task_hwnd
        && st3["failed_count"] == 0;
    let task_survives_attach_detach = c_detach_ok && c_list_empty && task_still_open;
    steps.push(json!({
        "step": "detach from task desktop (session C)", "ok": task_survives_attach_detach,
        "close_detached": c_detach_ok, "list_empty": c_list_empty, "task_still_open": task_still_open
    }));

    let c_del = c.delete()?;
    let c_reuse = c.post(&probe_body, Some(&sid_c), &[])?;
    let attach_task_session_ended = c_del == 204 && c_reuse.status == 404;

    // H closes the task and ends its session.
    let (e, _, st) = h.call("vd_task_close", json!({ "task_id": task_id }))?;
    let close_killed = !e
        && st["ok"] == true
        && st["killed"].as_array().map(|a| a.iter().any(|p| p == &json!(task_pid))).unwrap_or(false);
    let (e2, _, _) = h.call("vd_task_status", json!({ "task_id": task_id }))?;
    let forgotten = e2;
    let task_target_gone = process_gone(task_pid);
    let harness_closes_task = close_killed && forgotten && task_target_gone;
    steps.push(json!({
        "step": "vd_task_close (harness)", "ok": harness_closes_task,
        "killed": st["killed"], "forgotten": forgotten, "target_gone": task_target_gone
    }));

    let h_del = h.delete()?;
    let h_reuse = h.post(&probe_body, Some(&sid_h), &[])?;
    let harness_session_ended = h_del == 204 && h_reuse.status == 404;
    steps.push(json!({ "step": "DELETE harness session", "delete_status": h_del, "reuse_status": h_reuse.status }));

    let checks: Vec<(&str, bool)> = vec![
        ("mcp_http_ready", mcp_ready),
        ("mcp_auth_required", mcp_auth_required),
        ("mcp_wrong_token_rejected", mcp_wrong_token_rejected),
        ("mcp_foreign_origin_rejected", mcp_foreign_origin_rejected),
        ("mcp_http_initialize", mcp_init_ok && mcp_session_id_shape),
        ("mcp_http_tools_list", mcp_tools_ok),
        ("mcp_missing_session_400", mcp_missing_session_400),
        ("mcp_unknown_session_404", mcp_unknown_session_404),
        ("mcp_http_vd_open", open_ok),
        ("mcp_http_vd_launch", launch_ok),
        ("mcp_http_vd_windows", windows_ok),
        ("mcp_http_vd_screenshot", shot_ok),
        ("attach_session_initialize", attach_session_ok),
        ("attach_ok", attach_ok),
        ("attach_listed_attached", attach_listed_ok),
        ("attach_windows", attach_windows_ok),
        ("attach_find", attach_find_ok),
        ("attach_invoke", attach_invoke_ok),
        ("owner_sees_attached_action", owner_sees_attached_action),
        ("attach_bad_name_rejected", attach_bad_name_rejected),
        ("attach_missing_desktop_rejected", attach_missing_rejected),
        ("attach_duplicate_rejected", attach_duplicate_rejected),
        ("attach_detach_only", attach_detach_only),
        ("owner_desktop_survives_detach", owner_desktop_survives_detach),
        ("owner_controls_after_detach", owner_controls_after_detach),
        ("attach_session_delete_204_404", session_delete_204_404),
        ("attach_cleanup", attach_cleanup_ok),
        ("harness_http_ready", harness_ready),
        ("harness_auth_required", harness_auth_required),
        ("harness_missing_session_400", harness_missing_session_400),
        ("harness_http_initialize", harness_init_ok),
        ("harness_http_tools_list", harness_tools_ok),
        ("harness_task_start", task_start_ok),
        ("harness_task_plan", task_plan_ok),
        ("harness_task_open", task_open_ok),
        ("attach_fresh_task_desktop", attach_fresh_task_desktop),
        ("attached_sees_task_window", attached_sees_task_window),
        ("attached_scans_task", attached_scans_task),
        ("attached_invoke_on_task", attached_invoke_on_task),
        ("task_sees_attached_action", task_sees_attached_action),
        ("task_survives_attach_detach", task_survives_attach_detach),
        ("attach_task_session_ended", attach_task_session_ended),
        ("harness_closes_task", harness_closes_task),
        ("harness_session_ended", harness_session_ended),
    ];
    let mut map = serde_json::Map::new();
    for (k, ok) in &checks {
        map.insert((*k).to_string(), json!(ok));
    }
    let passed = checks.iter().all(|(_, ok)| *ok);
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "transport": "streamable-http",
        "server": server,
        "harness": harness,
        "target": target,
        "mcp_addr": mcp_addr,
        "harness_addr": harness_addr,
        "desktop": desk,
        "pid": pid,
        "hwnd": hwnd,
        "task_id": task_id,
        "task_desktop": h_desk,
        "task_pid": task_pid,
        "task_hwnd": task_hwnd,
        "sessions": { "a": sid_a, "b": sid_b, "c": sid_c, "h": sid_h },
        "checks": map,
        "steps": steps,
        "passed": passed,
    });
    let report_path = out.join("http-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("report: {}", report_path.display());
    println!("{}", serde_json::to_string_pretty(&report["checks"])?);
    if !passed {
        bail!("http smoke checks failed");
    }
    println!("http smoke: PASS");
    Ok(())
}
