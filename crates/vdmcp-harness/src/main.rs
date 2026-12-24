// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! `vdmcp-harness` binary: MCP server exposing the `vd_task_*` tools over
//! stdio (newline-delimited JSON-RPC 2.0, the default) or Streamable HTTP
//! (`--http [ADDR]`, endpoint `POST /mcp`).
//!
//! Protocol messages over stdio go to stdout; nothing else is ever written
//! there. Diagnostics (if any) go to stderr. In HTTP mode stdout is unused and
//! the startup line is printed to stderr.
//!
//! Usage: `vdmcp-harness [--server <path-to-vdmcp-mcp>] [--http [ADDR]] [--token <TOKEN>]`
//! Without `--server`, `$VDMCP_MCP_SERVER` is used, else the sibling
//! `vdmcp-mcp` binary (same directory as this executable).
//!
//! Alpha 14: on Windows the harness re-launches itself on a fresh private
//! desktop `WinSta0\vdmcp-harness-<supervisor pid>` (with inherited stdio
//! handles, so the control plane stays connected) and the original process
//! supervises it; children spawned by the harness inherit that desktop.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

fn usage() -> String {
    format!(
        "vdmcp-harness {} — VirtualDesktopMCP built-in task harness\n\n\
         Usage:\n\
         \x20 vdmcp-harness                         speak MCP over stdio (default)\n\
         \x20 vdmcp-harness --http [ADDR]           serve Streamable HTTP on ADDR/mcp\n\
         \x20 vdmcp-harness --http 127.0.0.1:7332   explicit address\n\
         \x20 vdmcp-harness --http --token <TOKEN>  require Authorization: Bearer <TOKEN>\n\
         \x20 vdmcp-harness --server <path-to-vdmcp-mcp>  inner control server (both transports)\n\
         \x20 vdmcp-harness --max-running <N>      cap on plans running at once (1–16, default 4)\n\
         \x20 vdmcp-harness --no-private-desktop   (Windows) stay on the current desktop\n\
         \x20 vdmcp-harness --version | --help\n\n\
         Environment:\n\
         \x20 VDMCP_HARNESS_HTTP_ADDR   default address for --http (default {})\n\
         \x20 VDMCP_HARNESS_HTTP_TOKEN  bearer token when --token is not given\n\
         \x20 VDMCP_HTTP_TOKEN          fallback bearer token\n\
         \x20 VDMCP_MCP_SERVER          default inner vdmcp-mcp path\n\
         \x20 VDMCP_HARNESS_MAX_RUNNING concurrency cap when --max-running is not given\n\
         \x20 VDMCP_HARNESS_NO_DESKTOP  1/true: skip the Windows private-desktop host\n\n\
         On Windows the harness hosts itself on a private desktop\n\
         (WinSta0\\vdmcp-harness-<pid>, lpDesktop) and keeps the control plane\n\
         through inherited stdio handles; its children inherit that desktop.\n\n\
         Exposes the vd_task_* tools. Each task lazily spawns its own vdmcp-mcp\n\
         child (default: sibling vdmcp-mcp binary next to this executable) and\n\
         drives it as an MCP client, so tasks run in parallel on separate\n\
         pipes; vd_task_run {{wait:false}} runs a plan in the background and\n\
         vd_task_wait collects it. In HTTP mode each session gets its own task\n\
         table; GET /mcp with Accept: text/event-stream opens the session's SSE\n\
         stream, where the harness pushes notifications/vdmcp/task (started,\n\
         running, progress, finished, renamed, closed) and notifications/vdmcp/cap;\n\
         DELETE /mcp ends the session (running plans are cancelled,\n\
         desktops it left open are closed, children exit). Loopback only unless\n\
         a token is set (a non-loopback address without --token is refused).\n",
        vdmcp_harness::VERSION,
        vdmcp_harness::DEFAULT_HTTP_ADDR
    )
}

fn parse_max_running(raw: &str) -> Result<usize, String> {
    let n: usize = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid max-running value {raw:?} (expected 1..={})", vdmcp_harness::MAX_RUNNING_LIMIT))?;
    if n == 0 || n > vdmcp_harness::MAX_RUNNING_LIMIT {
        return Err(format!("max-running must be between 1 and {}", vdmcp_harness::MAX_RUNNING_LIMIT));
    }
    Ok(n)
}

fn main() {
    #[cfg(windows)]
    {
        // Same DPI policy as vdmcp-mcp / vdmcpd: physical pixels everywhere.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
    }
    let default_http_addr = || {
        std::env::var("VDMCP_HARNESS_HTTP_ADDR")
            .ok()
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| vdmcp_harness::DEFAULT_HTTP_ADDR.to_string())
    };
    let mut server_path: Option<PathBuf> = None;
    let mut http_addr: Option<String> = None;
    let mut token_arg: Option<String> = None;
    let mut max_running_arg: Option<usize> = None;
    let mut no_private_desktop = false;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--server" => match args.next() {
                Some(p) => server_path = Some(PathBuf::from(p)),
                None => {
                    eprintln!("vdmcp-harness: --server needs a path");
                    std::process::exit(2);
                }
            },
            "--stdio" => http_addr = None,
            "--http" => {
                // Optional value: `--http 127.0.0.1:7332` or bare `--http`.
                let value = match args.peek() {
                    Some(v) if !v.starts_with('-') => args.next(),
                    _ => None,
                };
                http_addr = Some(value.unwrap_or_else(default_http_addr));
            }
            other if other.starts_with("--http=") => {
                http_addr = Some(other.trim_start_matches("--http=").to_string());
            }
            "--token" => match args.next() {
                Some(t) => token_arg = Some(t),
                None => {
                    eprintln!("vdmcp-harness: --token needs a value");
                    std::process::exit(2);
                }
            },
            other if other.starts_with("--token=") => {
                token_arg = Some(other.trim_start_matches("--token=").to_string());
            }
            "--max-running" => match args.next().as_deref().map(parse_max_running) {
                Some(Ok(n)) => max_running_arg = Some(n),
                Some(Err(e)) => {
                    eprintln!("vdmcp-harness: {e}");
                    std::process::exit(2);
                }
                None => {
                    eprintln!("vdmcp-harness: --max-running needs a value between 1 and {}", vdmcp_harness::MAX_RUNNING_LIMIT);
                    std::process::exit(2);
                }
            },
            other if other.starts_with("--max-running=") => {
                match parse_max_running(other.trim_start_matches("--max-running=")) {
                    Ok(n) => max_running_arg = Some(n),
                    Err(e) => {
                        eprintln!("vdmcp-harness: {e}");
                        std::process::exit(2);
                    }
                }
            }
            "--no-private-desktop" => no_private_desktop = true,
            "--version" | "-V" => {
                println!("vdmcp-harness {}", vdmcp_harness::VERSION);
                return;
            }
            "--help" | "-h" => {
                print!("{}", usage());
                return;
            }
            other => {
                eprintln!("vdmcp-harness: unknown argument {other:?} (try --help)");
                std::process::exit(2);
            }
        }
    }

    // Resolve the concurrency cap: --max-running > $VDMCP_HARNESS_MAX_RUNNING > default.
    let max_running = match max_running_arg {
        Some(n) => n,
        None => match std::env::var("VDMCP_HARNESS_MAX_RUNNING").ok().filter(|v| !v.trim().is_empty()) {
            Some(raw) => match parse_max_running(&raw) {
                Ok(n) => n,
                Err(e) => {
                    eprintln!("vdmcp-harness: VDMCP_HARNESS_MAX_RUNNING: {e}");
                    std::process::exit(2);
                }
            },
            None => vdmcp_harness::DEFAULT_MAX_RUNNING,
        },
    };

    let hosted = vdmcp_harness::host::hosted_env().is_some();
    let skip_desktop = no_private_desktop || vdmcp_harness::host::no_desktop_env();

    #[cfg(windows)]
    if !hosted && !skip_desktop {
        // Alpha 14: host ourselves on a private desktop via lpDesktop. The
        // hosted child keeps our stdio handles (the control-plane connection)
        // and this supervisor only waits for it and forwards its exit code.
        match vdmcp_harness::host::rehost_and_wait() {
            Ok(code) => std::process::exit(code),
            Err(e) => eprintln!(
                "vdmcp-harness: private desktop host unavailable ({e}); serving on the current desktop"
            ),
        }
    }
    let _ = (hosted, skip_desktop);

    if let Some(desk) = vdmcp_harness::host::hosted_desktop() {
        eprintln!("vdmcp-harness {} — running on private desktop WinSta0\\{desk}", vdmcp_harness::VERSION);
    }

    if let Some(addr) = http_addr {
        let token = token_arg
            .or_else(|| std::env::var("VDMCP_HARNESS_HTTP_TOKEN").ok().filter(|t| !t.is_empty()))
            .or_else(|| std::env::var("VDMCP_HTTP_TOKEN").ok().filter(|t| !t.is_empty()));
        if vdmcp_http::is_loopback(&addr) == Some(false) && token.is_none() {
            eprintln!(
                "vdmcp-harness: refusing to listen on non-loopback address {addr:?} without a token; \
                 pass --token <TOKEN> (or set VDMCP_HARNESS_HTTP_TOKEN) or bind 127.0.0.1"
            );
            std::process::exit(2);
        }
        if let Err(e) = vdmcp_harness::serve_http(&addr, token, server_path, max_running) {
            eprintln!("vdmcp-harness: cannot serve HTTP on {addr}: {e}");
            std::process::exit(1);
        }
        return;
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut server = vdmcp_harness::Server::new(vdmcp_harness::Harness::with_max_running(server_path, max_running));
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(resp) = server.handle_line(&line) {
            if writeln!(out, "{resp}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}