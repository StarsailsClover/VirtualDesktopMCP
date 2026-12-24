// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! `vdmcp-mcp` binary: MCP server over stdio (newline-delimited JSON-RPC 2.0,
//! the default) or Streamable HTTP (`--http [ADDR]`, endpoint `POST /mcp`).
//!
//! Protocol messages over stdio go to stdout; nothing else is ever written
//! there. Diagnostics (if any) go to stderr. In HTTP mode stdout is unused and
//! the startup line is printed to stderr.

use std::io::{self, BufRead, Write};

fn usage() -> String {
    format!(
        "vdmcp-mcp {} — VirtualDesktopMCP MCP server\n\n\
         Usage:\n\
         \x20 vdmcp-mcp                         speak MCP over stdio (default)\n\
         \x20 vdmcp-mcp --http [ADDR]           serve Streamable HTTP on ADDR/mcp\n\
         \x20 vdmcp-mcp --http 127.0.0.1:7331   explicit address\n\
         \x20 vdmcp-mcp --http --token <TOKEN>  require Authorization: Bearer <TOKEN>\n\
         \x20 vdmcp-mcp --version | --help\n\n\
         Environment:\n\
         \x20 VDMCP_HTTP_ADDR   default address for --http (default {})\n\
         \x20 VDMCP_HTTP_TOKEN  bearer token when --token is not given\n\n\
         HTTP endpoint: POST /mcp (JSON-RPC 2.0; initialize returns Mcp-Session-Id),\n\
         GET /mcp with Accept: text/event-stream opens an SSE stream (heartbeats\n\
         only; this server sends no notifications), DELETE /mcp ends a session\n\
         and closes its stream. Loopback only unless a token is set (a\n\
         non-loopback address without --token is refused).\n",
        vdmcp_mcp::VERSION,
        vdmcp_mcp::http::DEFAULT_HTTP_ADDR
    )
}

/// `Some(true)` for a resolvable loopback address, `Some(false)` for a
/// resolvable non-loopback address, `None` when the address does not resolve.
fn is_loopback(addr: &str) -> Option<bool> {
    use std::net::ToSocketAddrs;
    let mut addrs = addr.to_socket_addrs().ok()?;
    let first = addrs.next()?;
    Some(std::iter::once(first).chain(addrs).all(|a| a.ip().is_loopback()))
}

fn main() {
    #[cfg(windows)]
    {
        // Input messages posted from a DPI-unaware process to a DPI-aware window
        // get their client coordinates scaled by the system (seen on Windows 11
        // at 125%: (60,40) arrived as (75,50)). Be per-monitor DPI aware so
        // client coordinates and UIA rectangles are physical pixels everywhere.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
    }

    let default_http_addr = || {
        std::env::var("VDMCP_HTTP_ADDR")
            .ok()
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| vdmcp_mcp::http::DEFAULT_HTTP_ADDR.to_string())
    };
    let mut http_addr: Option<String> = None;
    let mut token_arg: Option<String> = None;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{}", usage());
                return;
            }
            "--version" | "-V" => {
                println!("vdmcp-mcp {}", vdmcp_mcp::VERSION);
                return;
            }
            "--stdio" => http_addr = None,
            "--http" => {
                // Optional value: `--http 127.0.0.1:7331` or bare `--http`.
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
                    eprintln!("vdmcp-mcp: --token needs a value");
                    std::process::exit(2);
                }
            },
            other if other.starts_with("--token=") => {
                token_arg = Some(other.trim_start_matches("--token=").to_string());
            }
            other => {
                eprintln!("vdmcp-mcp: unknown argument {other:?} (try --help)");
                std::process::exit(2);
            }
        }
    }

    if let Some(addr) = http_addr {
        let token = token_arg.or_else(|| std::env::var("VDMCP_HTTP_TOKEN").ok().filter(|t| !t.is_empty()));
        if is_loopback(&addr) == Some(false) && token.is_none() {
            eprintln!(
                "vdmcp-mcp: refusing to listen on non-loopback address {addr:?} without a token; \
                 pass --token <TOKEN> (or set VDMCP_HTTP_TOKEN) or bind 127.0.0.1"
            );
            std::process::exit(2);
        }
        if let Err(e) = vdmcp_mcp::http::serve(&addr, token) {
            eprintln!("vdmcp-mcp: cannot serve HTTP on {addr}: {e}");
            std::process::exit(1);
        }
        return;
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut server = vdmcp_mcp::Server::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(resp) = server.handle_line(&line) {
            if writeln!(out, "{resp}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}