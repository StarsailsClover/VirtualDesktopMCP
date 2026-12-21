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
            DesktopCommand::Smoke { target, out, keep, timeout } => {
                desktop_smoke(&target, &out, keep, timeout)
            }
            DesktopCommand::UiaSmoke { target, out, keep, timeout } => {
                desktop_uia_smoke(&target, &out, keep, timeout)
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
        println!("verdict: unsupported (Windows-only backend)");
        return Ok(());
    }
    let desktops = station_desktops().context("enumerate desktops")?;
    println!("station_desktops: {}", desktops.join(", "));
    let name = Desktop::unique_name("vdmcp-doctor");
    let probe = Desktop::create(&name).context("CreateDesktop probe")?;
    let verified = probe.verify()?;
    println!("probe_desktop: {name} (verified: {verified})");
    drop(probe);
    if verified != name {
        bail!("desktop name readback mismatch: {verified} != {name}");
    }
    println!("verdict: ok");
    Ok(())
}

fn desktop_list() -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (Windows-only backend)");
    }
    for d in station_desktops()? {
        println!("{d}");
    }
    Ok(())
}

fn desktop_smoke(target: &PathBuf, out: &PathBuf, keep: bool, timeout_secs: u64) -> Result<()> {
    if !platform_supported() {
        bail!("unsupported on this platform (Windows-only backend)");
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
        bail!("unsupported on this platform (Windows-only backend)");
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
