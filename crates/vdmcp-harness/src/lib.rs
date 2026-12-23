// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! `vdmcp-harness` — the built-in task harness for VirtualDesktopMCP.
//!
//! The harness is an MCP server of its own (`vd_task_*` tools) and an MCP
//! *client* of `vdmcp-mcp`: it spawns the control server as a child, performs
//! the MCP handshake, and every task step is executed by calling `vdmcp-mcp`
//! tools over stdio JSON-RPC. A task owns one private virtual desktop, tracks
//! the current window / pid it launched, and keeps a history of executed steps.
//!
//! Step language (`{"op": ...}` objects, executed by `vd_task_run` or
//! `vd_task_step`):
//!
//! | op | inner call | notes |
//! |----|-----------|-------|
//! | `open` | `vd_open` | optional `name`; switches the task to the new desktop |
//! | `launch` | `vd_launch` | `path`, `args`, `cwd`, `wait`, `timeout_ms`; records pid + window |
//! | `windows` | `vd_windows` | |
//! | `scan` | `vd_scan` | |
//! | `find` | `vd_find` | |
//! | `act` | `vd_act` | `invoke` / `set_value` |
//! | `input` | `vd_input` | `click`, `move`, `text`, `key`, `release_key` |
//! | `screenshot` | `vd_screenshot` | saves PNG into the task's `out_dir` when set |
//! | `sleep` | — | local wait (`ms`) |
//! | `expect` | `vd_scan` or local | assertions: `text`, `toggle`, `value`, `log`, `last`, `file_exists` |
//! | `close` | `vd_close` | kills the task's pid (or `pid`) |
//! | `close_desktop` | `vd_close_desktop` | marks the task closed |

mod client;

use client::McpClient;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SERVER_NAME: &str = "vdmcp-harness";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

pub const TASK_TOOLS: &[&str] = &[
    "vd_task_start",
    "vd_task_run",
    "vd_task_step",
    "vd_task_status",
    "vd_task_screenshot",
    "vd_task_close",
];

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn text_content(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn json_text(value: &Value) -> Value {
    text_content(serde_json::to_string(value).unwrap_or_else(|_| "null".into()))
}

fn arg_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing or invalid string argument `{key}`"))
}

fn arg_str_opt(args: &Value, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("argument `{key}` must be a string")),
    }
}

fn arg_bool_opt(args: &Value, key: &str, default: bool) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("argument `{key}` must be a boolean")),
    }
}

fn arg_u64(args: &Value, key: &str) -> Result<u64, String> {
    match args.get(key) {
        Some(Value::Number(n)) => n.as_u64().ok_or_else(|| format!("argument `{key}` must be a non-negative integer")),
        _ => Err(format!("missing non-negative integer argument `{key}`")),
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

/// Default location of `vdmcp-mcp`: `$VDMCP_MCP_SERVER`, else a sibling of the
/// harness executable (same target directory after `cargo build`).
pub fn default_server_path() -> PathBuf {
    if let Some(p) = std::env::var_os("VDMCP_MCP_SERVER") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let name = if cfg!(windows) { "vdmcp-mcp.exe" } else { "vdmcp-mcp" };
    match std::env::current_exe() {
        Ok(exe) => exe.parent().map(|d| d.join(name)).unwrap_or_else(|| PathBuf::from(name)),
        Err(_) => PathBuf::from(name),
    }
}

/// Resolve a dotted path (`after_control.toggle_state`, `steps.0.ok`) inside a JSON value.
pub fn resolve_path(root: &Value, path: &str) -> Option<Value> {
    let mut cur = root;
    for seg in path.split('.') {
        if seg.is_empty() {
            continue;
        }
        cur = match cur {
            Value::Object(m) => m.get(seg)?,
            Value::Array(a) => {
                let i: usize = seg.parse().ok()?;
                a.get(i)?
            }
            _ => return None,
        };
    }
    Some(cur.clone())
}

/// Shrink large inner results before they go back to the caller over MCP:
/// control lists and candidate lists are replaced with counts (top 3 candidates kept).
pub fn trim_result(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                match (k.as_str(), val) {
                    ("controls", Value::Array(a)) => {
                        out.insert("controls_count".into(), json!(a.len()));
                    }
                    ("candidates", Value::Array(a)) => {
                        out.insert("candidates_count".into(), json!(a.len()));
                        out.insert("candidates".into(), json!(&a[..a.len().min(3)]));
                    }
                    _ => {
                        out.insert(k.clone(), trim_result(val));
                    }
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(trim_result).collect()),
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------
// Tool schemas (the `vd_task_*` surface)
// ---------------------------------------------------------------------------

pub fn tool_defs() -> Value {
    let task_id = json!({ "type": "string", "description": "Task id returned by vd_task_start." });
    json!([
        {
            "name": "vd_task_start",
            "description": "Start a task: spawn vdmcp-mcp (if not running), open a private virtual desktop and return a task id. Follow with vd_task_run (declarative plan) or vd_task_step (one step at a time).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal": { "type": "string", "description": "Free-form goal, recorded with the task." },
                    "desktop": { "type": "string", "description": "Optional desktop name: must match vdmcp-<name> where <name> is 1–48 ASCII letters, digits, '-', '_' or '.' (e.g. vdmcp-editor); such a desktop can also be attached from another session with vd_attach. Default: vdmcp-<pid>-<n>." },
                    "out_dir": { "type": "string", "description": "Optional directory where screenshots are saved as PNG." }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_run",
            "description": "Run a list of plan steps inside the task's private desktop. Each step is an object with an `op`: open | launch | windows | scan | find | act | input | screenshot | sleep | expect | close | close_desktop. Steps call vdmcp-mcp tools over MCP as a client. `expect` asserts: kind text (control name/value contains `text`), toggle (control `name` has toggle_state `state`, default on), value (control `automation_id` has `value` == `equals`), log (file contains `contains`), last (dotted `path` into the previous step's result, compared with `equals` or `contains`), file_exists. Stops at the first failed step unless continue_on_error=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": task_id,
                    "plan": { "type": "array", "items": { "type": "object" }, "description": "Steps to execute in order." },
                    "continue_on_error": { "type": "boolean", "default": false }
                },
                "required": ["task_id", "plan"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_step",
            "description": "Execute a single step inside the task (same step language as vd_task_run) and return its observation: ok, result, error, updated pid / window / step_count.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": task_id,
                    "step": { "type": "object", "description": "One step object, e.g. {\"op\":\"act\",\"query\":\"点击 Increment 按钮\"}." }
                },
                "required": ["task_id", "step"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_status",
            "description": "Report one task (goal, desktop, state, pid, window, step_count, ok_count, failed_count, recent history) or, without task_id, list all tasks.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": task_id },
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_screenshot",
            "description": "Capture the task's current window (vd_screenshot via vdmcp-mcp). Returns an image/png content block plus a text metadata block; saves the PNG into the task's out_dir when set.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": task_id },
                "required": ["task_id"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_close",
            "description": "Close the task: kill the processes launched on its desktop (vd_close_desktop) and forget the task.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": task_id },
                "required": ["task_id"],
                "additionalProperties": false
            }
        }
    ])
}

// ---------------------------------------------------------------------------
// Task state and step records
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct StepRecord {
    pub index: usize,
    pub op: String,
    pub ok: bool,
    pub error: Option<String>,
    pub result: Value,
    pub ms: u64,
}

pub struct Task {
    pub id: String,
    pub goal: String,
    pub desktop: String,
    pub pid: Option<u32>,
    pub window: Option<i64>,
    pub out_dir: Option<PathBuf>,
    pub state: String,
    pub shots: u32,
    pub history: Vec<StepRecord>,
    /// Result of the most recent step (`expect` kind `last` reads this).
    pub last: Value,
    pub step_ok: usize,
    pub step_failed: usize,
}

impl Task {
    fn record(&mut self, op: String, outcome: &StepOutcome, ms: u64) {
        let index = self.history.len();
        if outcome.ok {
            self.step_ok += 1;
        } else {
            self.step_failed += 1;
        }
        self.last = outcome.result.clone();
        self.history.push(StepRecord {
            index,
            op,
            ok: outcome.ok,
            error: outcome.error.clone(),
            result: outcome.result.clone(),
            ms,
        });
    }
}

#[derive(Debug, Clone)]
struct StepOutcome {
    ok: bool,
    error: Option<String>,
    result: Value,
}

impl StepOutcome {
    fn ok(result: Value) -> Self {
        Self { ok: true, error: None, result }
    }
    fn fail(error: impl Into<String>, result: Value) -> Self {
        Self { ok: false, error: Some(error.into()), result }
    }
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

pub struct ToolOutput {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolOutput {
    fn ok(value: Value) -> Self {
        Self { content: vec![json_text(&value)], is_error: false }
    }
    fn err(message: impl Into<String>) -> Self {
        Self { content: vec![text_content(message.into())], is_error: true }
    }
    fn json(value: &Value, is_error: bool) -> Self {
        Self { content: vec![json_text(value)], is_error }
    }
}

pub struct Harness {
    client: Option<McpClient>,
    /// Explicit path to `vdmcp-mcp`; `None` → `default_server_path()` at first use.
    server_path: Option<PathBuf>,
    tasks: Vec<Task>,
    next_task: u64,
    server_info: Value,
}

impl Default for Harness {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Harness {
    pub fn new(server_path: Option<PathBuf>) -> Self {
        Self {
            client: None,
            server_path,
            tasks: Vec::new(),
            next_task: 0,
            server_info: Value::Null,
        }
    }

    /// Spawn `vdmcp-mcp` and perform the MCP handshake, once per harness process.
    fn ensure_client(&mut self) -> Result<(), String> {
        if self.client.is_some() {
            return Ok(());
        }
        let path = self.server_path.clone().unwrap_or_else(default_server_path);
        let mut client = McpClient::spawn(&path)?;
        let info = client.initialize(SERVER_NAME, VERSION)?;
        if info.get("name").and_then(|v| v.as_str()) != Some("vdmcp-mcp") {
            return Err(format!("unexpected inner MCP server: {info}"));
        }
        self.server_info = info;
        self.client = Some(client);
        Ok(())
    }

    fn call_inner(&mut self, name: &str, args: Value) -> Result<(bool, Value), String> {
        let client = self.client.as_mut().ok_or("internal: MCP client not started")?;
        let reply = client.call_tool(name, args)?;
        Ok((reply.is_error, reply.parsed))
    }

    fn task_index(&self, task_id: &str) -> Result<usize, String> {
        self.tasks
            .iter()
            .position(|t| t.id == task_id)
            .ok_or_else(|| format!("unknown task {task_id:?} (start one with vd_task_start)"))
    }

    pub fn call_tool(&mut self, name: &str, args: &Value) -> Result<ToolOutput, String> {
        let args = if args.is_object() {
            args.clone()
        } else if args.is_null() {
            json!({})
        } else {
            return Err("arguments must be an object".into());
        };
        match name {
            "vd_task_start" => self.tool_task_start(&args),
            "vd_task_run" => self.tool_task_run(&args),
            "vd_task_step" => self.tool_task_step(&args),
            "vd_task_status" => self.tool_task_status(&args),
            "vd_task_screenshot" => self.tool_task_screenshot(&args),
            "vd_task_close" => self.tool_task_close(&args),
            other => Err(format!("unknown tool {other:?}")),
        }
    }

    fn tool_task_start(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let goal = arg_str_opt(args, "goal")?.unwrap_or_default();
        let desktop = arg_str_opt(args, "desktop")?;
        let out_dir = match arg_str_opt(args, "out_dir")? {
            Some(d) => {
                let p = PathBuf::from(d);
                std::fs::create_dir_all(&p).map_err(|e| format!("cannot create out_dir {}: {e}", p.display()))?;
                Some(p)
            }
            None => None,
        };
        self.ensure_client()?;
        let mut open_args = json!({});
        if let Some(d) = &desktop {
            open_args["name"] = json!(d);
        }
        let (is_error, parsed) = self.call_inner("vd_open", open_args)?;
        if is_error {
            let msg = parsed.as_str().map(String::from).unwrap_or_else(|| parsed.to_string());
            return Ok(ToolOutput::err(format!("vd_open failed: {msg}")));
        }
        let desk = parsed.get("desktop").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if desk.is_empty() {
            return Ok(ToolOutput::err(format!("vd_open returned no desktop name: {parsed}")));
        }
        let verified = parsed.get("verified").and_then(|v| v.as_str()) == Some(desk.as_str());
        self.next_task += 1;
        let id = format!("task-{}", self.next_task);
        self.tasks.push(Task {
            id: id.clone(),
            goal: goal.clone(),
            desktop: desk.clone(),
            pid: None,
            window: None,
            out_dir,
            state: "open".into(),
            shots: 0,
            history: Vec::new(),
            last: Value::Null,
            step_ok: 0,
            step_failed: 0,
        });
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "task_id": id,
            "desktop": desk,
            "verified": verified,
            "goal": goal,
            "state": "open",
            "server": self.server_info,
            "tools": TASK_TOOLS,
        })))
    }

    fn tool_task_step(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let step = args
            .get("step")
            .filter(|v| v.is_object())
            .cloned()
            .ok_or("argument `step` must be an object")?;
        let idx = self.task_index(&task_id)?;
        if self.client.is_none() {
            return Err("MCP client not started".into());
        }
        let op = step.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let started = Instant::now();
        let outcome = {
            let client = self.client.as_mut().ok_or("internal: MCP client not started")?;
            let task = &mut self.tasks[idx];
            match exec_step(client, task, &step) {
                Ok(o) => o,
                Err(e) => StepOutcome::fail(e, Value::Null),
            }
        };
        let ms = started.elapsed().as_millis() as u64;
        let task = &mut self.tasks[idx];
        task.record(op.clone(), &outcome, ms);
        let payload = json!({
            "ok": outcome.ok,
            "task_id": task.id,
            "index": task.history.len().saturating_sub(1),
            "op": op,
            "error": outcome.error,
            "result": trim_result(&outcome.result),
            "desktop": task.desktop,
            "pid": task.pid,
            "window": task.window,
            "state": task.state,
            "ms": ms,
            "step_count": task.history.len(),
        });
        Ok(ToolOutput::json(&payload, !outcome.ok))
    }

    fn tool_task_run(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let plan = args
            .get("plan")
            .and_then(|v| v.as_array())
            .cloned()
            .ok_or("argument `plan` must be an array of step objects")?;
        let continue_on_error = arg_bool_opt(args, "continue_on_error", false)?;
        if plan.is_empty() {
            return Err("argument `plan` is empty".into());
        }
        let idx = self.task_index(&task_id)?;
        if self.client.is_none() {
            return Err("MCP client not started".into());
        }
        let mut results: Vec<Value> = Vec::new();
        let mut all_ok = true;
        for (i, step) in plan.iter().enumerate() {
            let op = step.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let started = Instant::now();
            let outcome = if step.is_object() {
                let client = self.client.as_mut().ok_or("internal: MCP client not started")?;
                let task = &mut self.tasks[idx];
                match exec_step(client, task, step) {
                    Ok(o) => o,
                    Err(e) => StepOutcome::fail(e, Value::Null),
                }
            } else {
                StepOutcome::fail("step is not an object", Value::Null)
            };
            let ms = started.elapsed().as_millis() as u64;
            self.tasks[idx].record(op.clone(), &outcome, ms);
            results.push(json!({
                "index": i,
                "op": op,
                "ok": outcome.ok,
                "error": outcome.error,
                "result": trim_result(&outcome.result),
                "ms": ms,
            }));
            if !outcome.ok {
                all_ok = false;
                if !continue_on_error {
                    break;
                }
            }
        }
        let task = &self.tasks[idx];
        let payload = json!({
            "ok": all_ok,
            "task_id": task.id,
            "executed": results.len(),
            "total": plan.len(),
            "steps": results,
            "desktop": task.desktop,
            "pid": task.pid,
            "window": task.window,
            "state": task.state,
        });
        Ok(ToolOutput::json(&payload, !all_ok))
    }

    fn tool_task_status(&mut self, args: &Value) -> Result<ToolOutput, String> {
        match arg_str_opt(args, "task_id")? {
            Some(id) => {
                let idx = self.task_index(&id)?;
                let t = &self.tasks[idx];
                let history: Vec<Value> = t
                    .history
                    .iter()
                    .rev()
                    .take(30)
                    .rev()
                    .map(|r| json!({ "index": r.index, "op": r.op, "ok": r.ok, "error": r.error, "ms": r.ms }))
                    .collect();
                let last_error = t
                    .history
                    .iter()
                    .rev()
                    .find(|r| !r.ok)
                    .and_then(|r| r.error.clone());
                Ok(ToolOutput::ok(json!({
                    "ok": true,
                    "task_id": t.id,
                    "goal": t.goal,
                    "desktop": t.desktop,
                    "state": t.state,
                    "pid": t.pid,
                    "window": t.window,
                    "shot_count": t.shots,
                    "step_count": t.history.len(),
                    "ok_count": t.step_ok,
                    "failed_count": t.step_failed,
                    "last_error": last_error,
                    "history": history,
                })))
            }
            None => {
                let tasks: Vec<Value> = self
                    .tasks
                    .iter()
                    .map(|t| {
                        json!({
                            "task_id": t.id,
                            "goal": t.goal,
                            "desktop": t.desktop,
                            "state": t.state,
                            "pid": t.pid,
                            "window": t.window,
                            "step_count": t.history.len(),
                            "failed_count": t.step_failed,
                        })
                    })
                    .collect();
                Ok(ToolOutput::ok(json!({ "ok": true, "tasks": tasks })))
            }
        }
    }

    fn tool_task_screenshot(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let idx = self.task_index(&task_id)?;
        let (window, out_dir, shot_no, id) = {
            let t = &self.tasks[idx];
            let window = t.window.ok_or("no window for this task yet: run a `launch` step first")?;
            (window, t.out_dir.clone(), t.shots + 1, t.id.clone())
        };
        let reply = {
            let client = self.client.as_mut().ok_or("MCP client not started")?;
            client.call_tool("vd_screenshot", json!({ "window": window }))?
        };
        if reply.is_error {
            return Ok(ToolOutput::err(reply.error_text()));
        }
        let image = reply
            .content
            .iter()
            .find(|b| b.get("type").and_then(|t| t.as_str()) == Some("image"))
            .cloned();
        let Some(image) = image else {
            return Ok(ToolOutput::err("vd_screenshot returned no image content block"));
        };
        let b64 = image.get("data").and_then(|d| d.as_str()).unwrap_or("");
        let mut meta = reply.parsed.clone();
        if let Some(bytes) = b64_decode(b64) {
            if let Some(m) = meta.as_object_mut() {
                m.insert("png_bytes".into(), json!(bytes.len()));
            }
            if let Some(dir) = &out_dir {
                let path = dir.join(format!("{id}-{shot_no}.png"));
                std::fs::write(&path, &bytes)
                    .map_err(|e| format!("cannot write screenshot {}: {e}", path.display()))?;
                if let Some(m) = meta.as_object_mut() {
                    m.insert("saved".into(), json!(path.to_string_lossy()));
                }
            }
            self.tasks[idx].shots = shot_no;
        }
        Ok(ToolOutput {
            content: vec![image, json_text(&meta)],
            is_error: false,
        })
    }

    fn tool_task_close(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let idx = self.task_index(&task_id)?;
        let desktop = self.tasks[idx].desktop.clone();
        let (is_error, parsed) = self.call_inner(
            "vd_close_desktop",
            json!({ "desktop": desktop, "kill_processes": true }),
        )?;
        if is_error {
            let msg = parsed.as_str().map(String::from).unwrap_or_else(|| parsed.to_string());
            return Ok(ToolOutput::err(format!("vd_close_desktop failed: {msg}")));
        }
        let task = self.tasks.remove(idx);
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "task_id": task.id,
            "desktop": desktop,
            "killed": parsed.get("killed").cloned().unwrap_or(Value::Null),
            "steps": task.history.len(),
            "ok_count": task.step_ok,
            "failed_count": task.step_failed,
        })))
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // Best effort: close desktops still open, then the client drops → child killed.
        if let Some(client) = self.client.as_mut() {
            let open: Vec<String> = self
                .tasks
                .iter()
                .filter(|t| t.state == "open")
                .map(|t| t.desktop.clone())
                .collect();
            for desktop in open {
                let _ = client.call_tool("vd_close_desktop", json!({ "desktop": desktop, "kill_processes": true }));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step executor
// ---------------------------------------------------------------------------

fn window_of(task: &Task, step: &Value) -> Result<i64, String> {
    match step.get("window") {
        Some(v) if !v.is_null() => v.as_i64().ok_or_else(|| "argument `window` must be an integer".to_string()),
        _ => task
            .window
            .ok_or_else(|| "no window for this task yet: run a `launch` step first or pass `window`".to_string()),
    }
}

fn copy_opt(step: &Value, args: &mut serde_json::Map<String, Value>, keys: &[&str]) {
    for k in keys {
        if let Some(v) = step.get(*k) {
            if !v.is_null() {
                args.insert((*k).to_string(), v.clone());
            }
        }
    }
}

fn from_reply(reply: client::ToolReply) -> StepOutcome {
    if reply.is_error {
        StepOutcome::fail(reply.error_text(), reply.parsed)
    } else {
        StepOutcome::ok(reply.parsed)
    }
}

fn exec_step(client: &mut McpClient, task: &mut Task, step: &Value) -> Result<StepOutcome, String> {
    let op = step
        .get("op")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "step is missing string `op`".to_string())?;
    let out = match op {
        "open" => {
            let mut args = json!({});
            copy_opt(step, args.as_object_mut().unwrap(), &["name"]);
            let reply = client.call_tool("vd_open", args)?;
            if !reply.is_error {
                if let Some(d) = reply.parsed.get("desktop").and_then(|v| v.as_str()) {
                    task.desktop = d.to_string();
                    task.state = "open".into();
                    task.pid = None;
                    task.window = None;
                }
            }
            from_reply(reply)
        }
        "launch" => {
            let mut args = serde_json::Map::new();
            args.insert("desktop".into(), json!(task.desktop));
            args.insert("path".into(), json!(arg_str(step, "path")?));
            copy_opt(step, &mut args, &["args", "cwd", "wait", "timeout_ms"]);
            let reply = client.call_tool("vd_launch", Value::Object(args))?;
            if !reply.is_error && reply.parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                if let Some(pid) = reply.parsed.get("pid").and_then(|v| v.as_u64()) {
                    task.pid = Some(pid as u32);
                }
                if let Some(h) = reply.parsed.pointer("/window/hwnd").and_then(|v| v.as_i64()) {
                    if h != 0 {
                        task.window = Some(h);
                    }
                }
            }
            from_reply(reply)
        }
        "windows" => {
            let reply = client.call_tool("vd_windows", json!({ "desktop": task.desktop }))?;
            from_reply(reply)
        }
        "scan" => {
            let mut args = serde_json::Map::new();
            args.insert("window".into(), json!(window_of(task, step)?));
            copy_opt(step, &mut args, &["max_controls"]);
            let reply = client.call_tool("vd_scan", Value::Object(args))?;
            from_reply(reply)
        }
        "find" => {
            let mut args = serde_json::Map::new();
            args.insert("window".into(), json!(window_of(task, step)?));
            args.insert("query".into(), json!(arg_str(step, "query")?));
            copy_opt(step, &mut args, &["max_controls"]);
            let reply = client.call_tool("vd_find", Value::Object(args))?;
            from_reply(reply)
        }
        "act" => {
            let mut args = serde_json::Map::new();
            args.insert("window".into(), json!(window_of(task, step)?));
            args.insert("query".into(), json!(arg_str(step, "query")?));
            copy_opt(step, &mut args, &["action", "text", "settle_ms", "verify_ms", "max_controls"]);
            let reply = client.call_tool("vd_act", Value::Object(args))?;
            from_reply(reply)
        }
        "input" => {
            let mut args = serde_json::Map::new();
            args.insert("window".into(), json!(window_of(task, step)?));
            args.insert("kind".into(), json!(arg_str(step, "kind")?));
            copy_opt(step, &mut args, &["x", "y", "button", "text", "key"]);
            let reply = client.call_tool("vd_input", Value::Object(args))?;
            from_reply(reply)
        }
        "screenshot" => {
            let window = window_of(task, step)?;
            let reply = client.call_tool("vd_screenshot", json!({ "window": window }))?;
            if reply.is_error {
                StepOutcome::fail(reply.error_text(), reply.parsed)
            } else {
                let b64 = reply
                    .content
                    .iter()
                    .find(|b| b.get("type").and_then(|t| t.as_str()) == Some("image"))
                    .and_then(|b| b.get("data").and_then(|d| d.as_str()))
                    .unwrap_or("");
                let mut meta = reply.parsed.clone();
                if let Some(bytes) = b64_decode(b64) {
                    if let Some(m) = meta.as_object_mut() {
                        m.insert("png_bytes".into(), json!(bytes.len()));
                    }
                    if let Some(dir) = &task.out_dir {
                        task.shots += 1;
                        let path = dir.join(format!("{}-{}.png", task.id, task.shots));
                        match std::fs::write(&path, &bytes) {
                            Ok(()) => {
                                if let Some(m) = meta.as_object_mut() {
                                    m.insert("saved".into(), json!(path.to_string_lossy()));
                                }
                            }
                            Err(e) => {
                                return Ok(StepOutcome::fail(
                                    format!("cannot write screenshot {}: {e}", path.display()),
                                    meta,
                                ));
                            }
                        }
                    }
                }
                StepOutcome::ok(meta)
            }
        }
        "sleep" => {
            let ms = arg_u64(step, "ms")?;
            std::thread::sleep(Duration::from_millis(ms));
            StepOutcome::ok(json!({ "slept_ms": ms }))
        }
        "expect" => expect_step(client, task, step)?,
        "close" => {
            let pid = match step.get("pid").and_then(|v| v.as_u64()) {
                Some(p) => p as u32,
                None => task
                    .pid
                    .ok_or_else(|| "no pid for this task yet: run a `launch` step first or pass `pid`".to_string())?,
            };
            let reply = client.call_tool("vd_close", json!({ "pid": pid, "desktop": task.desktop }))?;
            if !reply.is_error && task.pid == Some(pid) {
                task.pid = None;
                task.window = None;
            }
            from_reply(reply)
        }
        "close_desktop" => {
            let kill = arg_bool_opt(step, "kill_processes", true)?;
            let reply = client.call_tool(
                "vd_close_desktop",
                json!({ "desktop": task.desktop, "kill_processes": kill }),
            )?;
            if !reply.is_error {
                task.state = "closed".into();
                task.pid = None;
                task.window = None;
            }
            from_reply(reply)
        }
        other => StepOutcome::fail(format!("unknown step op {other:?}"), Value::Null),
    };
    Ok(out)
}

/// `vd_scan` the task window, returning the parsed scan result or the server error text.
fn scan_window(client: &mut McpClient, task: &Task, step: &Value) -> Result<Value, String> {
    let mut args = serde_json::Map::new();
    args.insert("window".into(), json!(window_of(task, step)?));
    copy_opt(step, &mut args, &["max_controls"]);
    let reply = client.call_tool("vd_scan", Value::Object(args))?;
    if reply.is_error {
        Err(reply.error_text())
    } else {
        Ok(reply.parsed)
    }
}

fn compare(step: &Value, observed: &Value) -> Result<bool, String> {
    if let Some(equals) = step.get("equals") {
        return Ok(observed == equals);
    }
    if let Some(contains) = step.get("contains").and_then(|v| v.as_str()) {
        let text = match observed {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        return Ok(text.contains(contains));
    }
    Err("expect needs `equals` or `contains`".into())
}

fn expect_step(client: &mut McpClient, task: &Task, step: &Value) -> Result<StepOutcome, String> {
    let kind = arg_str(step, "kind")?;
    match kind.as_str() {
        "text" => {
            let text = arg_str(step, "text")?;
            let scan = match scan_window(client, task, step) {
                Ok(s) => s,
                Err(e) => return Ok(StepOutcome::fail(format!("vd_scan failed: {e}"), Value::Null)),
            };
            let controls = scan.get("controls").and_then(|c| c.as_array()).cloned().unwrap_or_default();
            let hits: Vec<Value> = controls
                .iter()
                .filter(|c| {
                    let in_name = c.get("name").and_then(|v| v.as_str()).map(|n| n.contains(&text)).unwrap_or(false);
                    let in_value = c.get("value").and_then(|v| v.as_str()).map(|v| v.contains(&text)).unwrap_or(false);
                    in_name || in_value
                })
                .map(|c| {
                    json!({
                        "name": c.get("name"),
                        "control_type": c.get("control_type"),
                        "automation_id": c.get("automation_id"),
                    })
                })
                .collect();
            let result = json!({ "kind": "text", "text": text, "hits": hits });
            if hits.is_empty() {
                Ok(StepOutcome::fail(format!("no control shows text {text:?}"), result))
            } else {
                Ok(StepOutcome::ok(result))
            }
        }
        "toggle" => {
            let name = arg_str(step, "name")?;
            let state = arg_str_opt(step, "state")?.unwrap_or_else(|| "on".into());
            let scan = match scan_window(client, task, step) {
                Ok(s) => s,
                Err(e) => return Ok(StepOutcome::fail(format!("vd_scan failed: {e}"), Value::Null)),
            };
            let controls = scan.get("controls").and_then(|c| c.as_array()).cloned().unwrap_or_default();
            let control = controls
                .iter()
                .find(|c| c.get("name").and_then(|v| v.as_str()).map(|n| n.trim() == name.trim()).unwrap_or(false));
            let observed = control.and_then(|c| c.get("toggle_state").and_then(|v| v.as_str())).map(String::from);
            let result = json!({ "kind": "toggle", "name": name, "state": state, "observed": observed, "found": control.is_some() });
            match observed {
                Some(ref o) if *o == state => Ok(StepOutcome::ok(result)),
                Some(o) => Ok(StepOutcome::fail(format!("control {name:?} toggle_state is {o:?}, expected {state:?}"), result)),
                None => Ok(StepOutcome::fail(format!("control {name:?} not found or has no toggle state"), result)),
            }
        }
        "value" => {
            let autoid = arg_str(step, "automation_id")?;
            let equals = step.get("equals").cloned().unwrap_or(Value::Null);
            let scan = match scan_window(client, task, step) {
                Ok(s) => s,
                Err(e) => return Ok(StepOutcome::fail(format!("vd_scan failed: {e}"), Value::Null)),
            };
            let controls = scan.get("controls").and_then(|c| c.as_array()).cloned().unwrap_or_default();
            let control = controls
                .iter()
                .find(|c| c.get("automation_id").and_then(|v| v.as_str()) == Some(autoid.as_str()));
            let observed = control.and_then(|c| c.get("value")).cloned().unwrap_or(Value::Null);
            let result = json!({ "kind": "value", "automation_id": autoid, "expected": equals, "observed": observed, "found": control.is_some() });
            if control.is_some() && observed == equals {
                Ok(StepOutcome::ok(result))
            } else if control.is_none() {
                Ok(StepOutcome::fail(format!("no control with automation_id {autoid:?}"), result))
            } else {
                Ok(StepOutcome::fail(format!("control {autoid:?} value is {observed}, expected {equals}"), result))
            }
        }
        "log" => {
            let file = arg_str(step, "file")?;
            let contains = arg_str(step, "contains")?;
            let text = match std::fs::read_to_string(&file) {
                Ok(t) => t,
                Err(e) => {
                    let result = json!({ "kind": "log", "file": file, "contains": contains, "error": e.to_string() });
                    return Ok(StepOutcome::fail(format!("cannot read log {file:?}: {e}"), result));
                }
            };
            let found = text.contains(&contains);
            let result = json!({ "kind": "log", "file": file, "contains": contains, "found": found });
            if found {
                Ok(StepOutcome::ok(result))
            } else {
                Ok(StepOutcome::fail(format!("log {file:?} does not contain {contains:?}"), result))
            }
        }
        "last" => {
            let path = arg_str(step, "path")?;
            let resolved = resolve_path(&task.last, &path);
            let result = json!({ "kind": "last", "path": path, "observed": resolved });
            let Some(observed) = resolved else {
                return Ok(StepOutcome::fail(format!("previous step result has no path {path:?}"), result));
            };
            match compare(step, &observed) {
                Ok(true) => Ok(StepOutcome::ok(result)),
                Ok(false) => {
                    let expected = step.get("equals").cloned().or_else(|| step.get("contains").cloned()).unwrap_or(Value::Null);
                    Ok(StepOutcome::fail(format!("previous result {path} is {observed}, expected {expected}"), result))
                }
                Err(e) => Ok(StepOutcome::fail(e, result)),
            }
        }
        "file_exists" => {
            let file = arg_str(step, "file")?;
            let exists = Path::new(&file).exists();
            let result = json!({ "kind": "file_exists", "file": file, "exists": exists });
            if exists {
                Ok(StepOutcome::ok(result))
            } else {
                Ok(StepOutcome::fail(format!("file {file:?} does not exist"), result))
            }
        }
        other => Ok(StepOutcome::fail(format!("unknown expect kind {other:?}"), Value::Null)),
    }
}

// ---------------------------------------------------------------------------
// MCP / JSON-RPC 2.0 protocol layer
// ---------------------------------------------------------------------------

pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

fn error_response(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

pub struct Server {
    pub harness: Harness,
}

impl Server {
    pub fn new(harness: Harness) -> Self {
        Self { harness }
    }

    /// Handle one newline-delimited JSON-RPC message. Returns the response
    /// line, or `None` for notifications and non-request messages.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => return Some(error_response(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        if method.is_empty() {
            return None;
        }
        // Notifications carry no id and must not be answered.
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        if msg.get("id").is_none() {
            return None;
        }
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let response = match self.dispatch(method, &params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(e) => return Some(error_response(id, e.code, &e.message)),
        };
        Some(response.to_string())
    }

    fn dispatch(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => {
                let client_version = params
                    .get("protocolVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or(DEFAULT_PROTOCOL_VERSION);
                Ok(json!({
                    "protocolVersion": client_version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": VERSION },
                    "instructions": "VirtualDesktopMCP task harness. Call vd_task_start to open a private desktop for a task, then drive it with vd_task_run (a list of steps: launch, find, act, input, expect, ...) or vd_task_step one step at a time. Every step is executed by calling vdmcp-mcp over MCP. Finish with vd_task_close."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_defs() })),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RpcError::new(-32602, "tools/call requires params.name"))?;
                if !TASK_TOOLS.contains(&name) {
                    return Err(RpcError::new(-32602, format!("unknown tool {name:?}")));
                }
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                match self.harness.call_tool(name, &args) {
                    Ok(out) => Ok(json!({ "content": out.content, "isError": out.is_error })),
                    Err(msg) => Ok(json!({ "content": [text_content(msg)], "isError": true })),
                }
            }
            other => Err(RpcError::new(-32601, format!("method not found: {other}"))),
        }
    }
}

/// The harness as a line handler for the shared Streamable HTTP transport.
impl vdmcp_http::LineHandler for Server {
    fn rpc_line(&mut self, line: &str) -> Option<String> {
        self.handle_line(line)
    }
}

/// Default Streamable HTTP listen address (`--http` with no address).
pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:7332";

/// Bind and serve the harness over Streamable HTTP forever; prints one
/// startup line to stderr. Every HTTP session gets a fresh [`Harness`] (its
/// own task table and its own lazily spawned `vdmcp-mcp` child), and its
/// `Drop` closes any desktop the session left open when the session is
/// deleted or the process exits.
pub fn serve_http(addr: &str, token: Option<String>, server_path: Option<PathBuf>) -> std::io::Result<()> {
    vdmcp_http::serve(SERVER_NAME, VERSION, addr, token, move || {
        Server::new(Harness::new(server_path.clone()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(server: &mut Server, id: i64, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        let resp = server.handle_line(&line).expect("response");
        let v: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], id);
        v
    }

    fn call_text(v: &Value) -> String {
        v["result"]["content"][0]["text"].as_str().unwrap_or("").to_string()
    }

    #[test]
    fn tools_list_and_initialize() {
        let mut s = Server::new(Harness::new(None));
        let v = call(&mut s, 1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}));
        assert_eq!(v["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(v["result"]["serverInfo"]["name"], "vdmcp-harness");
        assert_eq!(v["result"]["capabilities"]["tools"]["listChanged"], false);

        let v = call(&mut s, 2, "tools/list", json!({}));
        let tools = v["result"]["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), TASK_TOOLS.len());
        for name in TASK_TOOLS {
            assert!(names.contains(name), "missing tool {name}");
        }
        for t in tools {
            assert!(t["description"].as_str().map(|d| !d.is_empty()).unwrap_or(false));
            assert_eq!(t["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn notifications_get_no_response_and_protocol_errors_work() {
        let mut s = Server::new(Harness::new(None));
        assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert!(s.handle_line("").is_none());
        let v = call(&mut s, 3, "resources/list", json!({}));
        assert_eq!(v["error"]["code"], -32601);
        let v = call(&mut s, 4, "tools/call", json!({"name": "vd_status", "arguments": {}}));
        assert_eq!(v["error"]["code"], -32602);
        let v = call(&mut s, 5, "tools/call", json!({"arguments": {}}));
        assert_eq!(v["error"]["code"], -32602);
        let resp = s.handle_line("{not json").expect("parse error response");
        assert!(resp.contains("-32700"));
    }

    #[test]
    fn task_errors_are_tool_errors() {
        let mut s = Server::new(Harness::new(None));
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_task_status", "arguments": {"task_id": "nope"}}));
        assert_eq!(v["result"]["isError"], true);
        assert!(call_text(&v).contains("unknown task"));

        let v = call(&mut s, 2, "tools/call", json!({"name": "vd_task_step", "arguments": {"task_id": "nope", "step": {"op": "sleep", "ms": 1}}}));
        assert_eq!(v["result"]["isError"], true);
        assert!(call_text(&v).contains("unknown task"));

        let v = call(&mut s, 3, "tools/call", json!({"name": "vd_task_run", "arguments": {"task_id": "nope", "plan": []}}));
        assert_eq!(v["result"]["isError"], true);

        let v = call(&mut s, 4, "tools/call", json!({"name": "vd_task_status", "arguments": {}}));
        assert_eq!(v["result"]["isError"], false);
        let st: Value = serde_json::from_str(&call_text(&v)).unwrap();
        assert_eq!(st["tasks"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn path_resolution_walks_objects_and_arrays() {
        let v = json!({ "after_control": { "toggle_state": "on", "name": "Enable me" }, "steps": [{ "ok": true }, { "ok": false }], "changed": true });
        assert_eq!(resolve_path(&v, "after_control.toggle_state"), Some(json!("on")));
        assert_eq!(resolve_path(&v, "steps.1.ok"), Some(json!(false)));
        assert_eq!(resolve_path(&v, "changed"), Some(json!(true)));
        assert_eq!(resolve_path(&v, "steps.9.ok"), None);
        assert_eq!(resolve_path(&v, "after_control.missing"), None);
        assert_eq!(resolve_path(&v, "changed.deeper"), None);
    }

    #[test]
    fn trim_result_replaces_heavy_arrays() {
        let v = json!({
            "ok": true, "count": 2,
            "controls": [ { "name": "A" }, { "name": "B" } ],
            "candidates": [ 1, 2, 3, 4, 5 ],
            "nested": { "controls": [ 1 ] }
        });
        let t = trim_result(&v);
        assert!(t.get("controls").is_none());
        assert_eq!(t["controls_count"], 2);
        assert_eq!(t["candidates_count"], 5);
        assert_eq!(t["candidates"].as_array().unwrap().len(), 3);
        assert_eq!(t["nested"]["controls_count"], 1);
        assert_eq!(t["count"], 2);
    }

    #[test]
    fn base64_decode_roundtrip() {
        assert_eq!(b64_decode("Zm9vYmFy").as_deref(), Some(&b"foobar"[..]));
        assert_eq!(b64_decode("Zg==").as_deref(), Some(&b"f"[..]));
        assert_eq!(b64_decode("!!"), None);
    }

    #[test]
    fn missing_inner_server_is_a_tool_error_not_a_crash() {
        let mut s = Server::new(Harness::new(Some(PathBuf::from("/nonexistent/vdmcp-mcp-xyz"))));
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_task_start", "arguments": {"goal": "x"}}));
        assert_eq!(v["result"]["isError"], true);
        assert!(call_text(&v).contains("cannot spawn MCP server"), "{}", call_text(&v));
        // A second attempt must also fail cleanly (no poisoned client state).
        let v = call(&mut s, 2, "tools/call", json!({"name": "vd_task_start", "arguments": {}}));
        assert_eq!(v["result"]["isError"], true);
    }

    fn http_request(addr: std::net::SocketAddr, method: &str, headers: &[(&str, &str)], body: &str) -> (u16, std::collections::HashMap<String, String>, Value) {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let mut raw = format!("{method} /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("\r\n");
        raw.push_str(body);
        stream.write_all(raw.as_bytes()).expect("write");
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).expect("read");
        let text = String::from_utf8_lossy(&buf).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").expect("separator");
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let mut parsed = std::collections::HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                parsed.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        let json = if body.is_empty() { Value::Null } else { serde_json::from_str(body).expect("JSON body") };
        (status, parsed, json)
    }

    #[test]
    fn http_transport_serves_task_tools_and_ends_sessions() {
        let server = vdmcp_http::HttpServer::bind("127.0.0.1:0", None, SERVER_NAME, || {
            Server::new(Harness::new(None))
        })
        .expect("bind");
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());

        // initialize → 200 with our serverInfo and a session id
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"harness-http-test","version":"1.0"}}}"#;
        let (status, headers, v) = http_request(addr, "POST", &[], init);
        assert_eq!(status, 200);
        assert_eq!(v["result"]["serverInfo"]["name"], "vdmcp-harness");
        assert_eq!(v["result"]["serverInfo"]["version"], VERSION);
        assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
        let sid = headers.get("mcp-session-id").cloned().expect("Mcp-Session-Id");
        let auth = [("Mcp-Session-Id", sid.as_str())];

        // notifications/initialized → 202 empty
        let (status, _, v) = http_request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(status, 202);
        assert_eq!(v, Value::Null);

        // tools/list → exactly the 6 vd_task_* tools
        let (status, _, v) = http_request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
        assert_eq!(status, 200);
        let names: Vec<&str> = v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), TASK_TOOLS.len());
        for name in TASK_TOOLS {
            assert!(names.contains(name), "missing tool {name}");
        }

        // vd_task_status with no task_id answers immediately and does not need the inner server
        let (status, _, v) = http_request(
            addr,
            "POST",
            &auth,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"vd_task_status","arguments":{}}}"#,
        );
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["id"], 3);
        assert_eq!(v["result"]["isError"], false, "{v}");
        let payload: Value = serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["ok"], true);
        assert_eq!(payload["tasks"].as_array().unwrap().len(), 0);

        // missing session header on a non-initialize request → 400
        let (status, _, _) = http_request(addr, "POST", &[], r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#);
        assert_eq!(status, 400);

        // DELETE → 204, and the session is gone afterwards
        let (status, _, _) = http_request(addr, "DELETE", &auth, "");
        assert_eq!(status, 204);
        let (status, _, _) = http_request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#);
        assert_eq!(status, 404);
    }
}