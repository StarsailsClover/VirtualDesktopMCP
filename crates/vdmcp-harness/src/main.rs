// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! `vdmcp-harness` binary: MCP server over stdio exposing the `vd_task_*` tools.
//!
//! Protocol messages go to stdout; nothing else is ever written there.
//! Diagnostics (if any) must go to stderr.
//!
//! Usage: `vdmcp-harness [--server <path-to-vdmcp-mcp>]`
//! Without `--server`, `$VDMCP_MCP_SERVER` is used, else the sibling
//! `vdmcp-mcp` binary (same directory as this executable).

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

fn usage() -> String {
    format!(
        "vdmcp-harness {} — VirtualDesktopMCP built-in task harness\n\n\
         Usage: vdmcp-harness [--server <path-to-vdmcp-mcp>]\n\n\
         Speaks MCP over stdio (newline-delimited JSON-RPC 2.0) and exposes the\n\
         vd_task_* tools. It spawns vdmcp-mcp as a child (default: sibling\n\
         vdmcp-mcp binary next to this executable, or $VDMCP_MCP_SERVER) and\n\
         executes every task step through that server as an MCP client.\n",
        vdmcp_harness::VERSION
    )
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
    let mut server_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--server" => match args.next() {
                Some(p) => server_path = Some(PathBuf::from(p)),
                None => {
                    eprintln!("vdmcp-harness: --server needs a path");
                    std::process::exit(2);
                }
            },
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
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut server = vdmcp_harness::Server::new(vdmcp_harness::Harness::new(server_path));
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(resp) = server.handle_line(&line) {
            if writeln!(out, "{resp}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}