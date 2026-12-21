// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! `vdmcp-mcp` binary: MCP server over stdio (newline-delimited JSON-RPC 2.0).
//!
//! Protocol messages go to stdout; nothing else is ever written there.
//! Diagnostics (if any) must go to stderr.

use std::io::{self, BufRead, Write};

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