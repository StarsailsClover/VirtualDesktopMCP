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
