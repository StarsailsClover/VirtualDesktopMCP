// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! Minimal stdio MCP client used by the harness to drive `vdmcp-mcp`.
//!
//! Newline-delimited JSON-RPC 2.0: requests carry an integer id, responses are
//! matched by id, notifications from the server (no id / no method) are skipped.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// One `tools/call` reply from the inner MCP server.
#[derive(Debug, Clone)]
pub struct ToolReply {
    pub is_error: bool,
    pub content: Vec<Value>,
    /// First text content block parsed as JSON when possible, otherwise the raw text.
    pub parsed: Value,
}

impl ToolReply {
    pub fn error_text(&self) -> String {
        match &self.parsed {
            Value::String(s) => s.clone(),
            Value::Null => self
                .content
                .iter()
                .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.to_string(),
        }
    }
}

pub struct McpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl McpClient {
    pub fn spawn(server: &Path) -> Result<Self, String> {
        let mut child = Command::new(server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("cannot spawn MCP server {}: {e}", server.display()))?;
        let stdin = child.stdin.take().ok_or("child stdin unavailable")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("child stdout unavailable")?);
        Ok(Self { child, stdin, stdout, next_id: 0 })
    }

    /// MCP handshake: `initialize` + `notifications/initialized`. Returns `serverInfo`.
    pub fn initialize(&mut self, client_name: &str, version: &str) -> Result<Value, String> {
        let v = self.request(
            "initialize",
            json!({
                "protocolVersion": crate::DEFAULT_PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": client_name, "version": version }
            }),
        )?;
        if let Some(err) = v.get("error") {
            return Err(format!("initialize failed: {err}"));
        }
        let info = v
            .pointer("/result/serverInfo")
            .cloned()
            .ok_or("initialize response has no serverInfo")?;
        self.notify("notifications/initialized")?;
        Ok(info)
    }

    pub fn notify(&mut self, method: &str) -> Result<(), String> {
        writeln!(self.stdin, "{}", json!({ "jsonrpc": "2.0", "method": method }))
            .map_err(|e| format!("write to MCP server: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush MCP server stdin: {e}"))
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        writeln!(self.stdin, "{line}").map_err(|e| format!("write to MCP server: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush MCP server stdin: {e}"))?;
        loop {
            let mut buf = String::new();
            let n = self
                .stdout
                .read_line(&mut buf)
                .map_err(|e| format!("read from MCP server: {e}"))?;
            if n == 0 {
                return Err(format!("MCP server closed stdout while waiting for {method} (id {id})"));
            }
            let trimmed = buf.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("non-JSON line from MCP server: {trimmed} ({e})"))?;
            if v.get("id").and_then(|x| x.as_i64()) == Some(id) {
                return Ok(v);
            }
        }
    }

    pub fn call_tool(&mut self, name: &str, args: Value) -> Result<ToolReply, String> {
        let v = self.request("tools/call", json!({ "name": name, "arguments": args }))?;
        if let Some(err) = v.get("error") {
            return Err(format!("protocol error calling {name}: {err}"));
        }
        let result = v.get("result").cloned().unwrap_or(Value::Null);
        let is_error = result.get("isError").and_then(|b| b.as_bool()).unwrap_or(false);
        let content = result
            .get("content")
            .and_then(|c| c.as_array())
            .cloned()
            .unwrap_or_default();
        let text = content
            .iter()
            .find(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
            .and_then(|b| b.get("text").and_then(|t| t.as_str()))
            .unwrap_or("");
        let parsed: Value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        Ok(ToolReply { is_error, content, parsed })
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}