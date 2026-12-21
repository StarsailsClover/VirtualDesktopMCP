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