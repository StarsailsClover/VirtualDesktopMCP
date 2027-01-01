// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! `vdmcp-harness` — the built-in task harness for VirtualDesktopMCP.
//!
//! The harness is an MCP server of its own (`vd_task_*` tools) and an MCP
//! *client* of `vdmcp-mcp`: **every task spawns and owns its own `vdmcp-mcp`
//! child** (handshake + `vd_open` at `vd_task_start`), and every task step is
//! executed by calling that child's tools over stdio JSON-RPC. Because no
//! control-plane pipe is shared between tasks, several tasks in one harness
//! session can run concurrently: `vd_task_run {wait:false}` hands the plan to a
//! background worker thread and returns at once, `vd_task_wait` blocks until
//! it finishes (or times out), and `vd_task_status` reads a non-blocking
//! snapshot that the worker refreshes after every step. A task owns one
//! private virtual desktop, tracks the current window / pid it launched, and
//! keeps a history of executed steps.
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
//! | `sleep` | — | local wait (`ms`); cancellable in 25 ms slices |
//! | `expect` | `vd_scan` or local | assertions: `text`, `toggle`, `value`, `log`, `last`, `file_exists` |
//! | `close` | `vd_close` | kills the task's pid (or `pid`) |
//! | `close_desktop` | `vd_close_desktop` | marks the task closed |

mod client;
pub mod host;

use client::McpClient;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const SERVER_NAME: &str = "vdmcp-harness";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

pub const TASK_TOOLS: &[&str] = &[
    "vd_task_start",
    "vd_task_run",
    "vd_task_wait",
    "vd_task_step",
    "vd_task_status",
    "vd_task_rename",
    "vd_task_set_max_running",
    "vd_task_screenshot",
    "vd_task_close",
];

/// Default cap on plans running at the same time in one harness session.
pub const DEFAULT_MAX_RUNNING: usize = 4;
/// Upper bound accepted for `max_running` (env `VDMCP_HARNESS_MAX_RUNNING` / `--max-running`).
pub const MAX_RUNNING_LIMIT: usize = 16;

/// `vd_task_wait` default / maximum wait (ms).
pub const DEFAULT_WAIT_TIMEOUT_MS: u64 = 30_000;
pub const MAX_WAIT_TIMEOUT_MS: u64 = 86_400_000;
/// Alpha 21: maximum live tasks (each owns a private desktop + vdmcp-mcp child) per harness session.
pub const MAX_TASKS: usize = 32;
/// Alpha 21: maximum steps accepted in one `vd_task_run` plan.
pub const MAX_PLAN_STEPS: usize = 256;
/// Alpha 21: maximum characters of a task goal (`vd_task_start` / `vd_task_rename`).
pub const MAX_GOAL_CHARS: usize = 200;
/// Alpha 21: maximum step records kept per task; `step_count` stays cumulative.
pub const MAX_STEP_HISTORY: usize = 100;
/// Granularity at which a `sleep` step checks the task's cancel flag.
const SLEEP_SLICE_MS: u64 = 25;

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

/// Alpha 21: refuse another task once the session is at its task cap.
fn check_task_limit(open_tasks: usize) -> Result<(), String> {
    if open_tasks >= MAX_TASKS {
        Err(format!(
            "task limit reached: {open_tasks} tasks already open (max {MAX_TASKS}); close one with vd_task_close first"
        ))
    } else {
        Ok(())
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
            "description": "Start a task: spawn its own vdmcp-mcp child process, open a private virtual desktop and return a task id. Follow with vd_task_run (declarative plan) or vd_task_step (one step at a time). Every task owns an independent control-plane child, so several tasks can run plans concurrently (vd_task_run {wait:false} + vd_task_wait).",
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
            "description": "Run a list of plan steps inside the task's private desktop. Each step is an object with an `op`: open | launch | windows | scan | find | act | input | screenshot | sleep | expect | close | close_desktop. Steps call vdmcp-mcp tools over MCP as a client. `expect` asserts: kind text (control name/value contains `text`), toggle (control `name` has toggle_state `state`, default on), value (control `automation_id` has `value` == `equals`), log (file contains `contains`), last (dotted `path` into the previous step's result, compared with `equals` or `contains`), file_exists. Stops at the first failed step unless continue_on_error=true. With wait=false (default true) the plan runs on a background worker thread: the call returns at once with {accepted:true, running:true, state:\"running\"}, the task reports state \"running\" in vd_task_status, and vd_task_wait returns the run summary; while a plan runs the task rejects vd_task_step / vd_task_run / vd_task_screenshot. Other tasks are unaffected. At most max_running plans may run at once in a session (default 4, 1–16; change it at runtime with vd_task_set_max_running); beyond that this returns a tool error.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": task_id,
                    "plan": { "type": "array", "items": { "type": "object" }, "description": "Steps to execute in order." },
                    "continue_on_error": { "type": "boolean", "default": false },
                    "wait": { "type": "boolean", "default": true, "description": "false: return immediately and run the plan in the background (follow with vd_task_wait). true (default): block and return the per-step results." }
                },
                "required": ["task_id", "plan"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_wait",
            "description": "Wait for the task's background plan (started with vd_task_run {wait:false}) to finish, up to timeout_ms (default 30000, max 86400000). When the plan finished, returns {ok, timed_out:false, ran:true, cancelled, executed, total, steps, desktop, pid, window, state, ms} (isError when the plan failed or was cancelled). When timeout_ms elapses first, returns {ok:false, timed_out:true, running:true, current_op, executed, total} without error so you can wait again. When no plan is running it answers immediately with the last run summary (ran:true), or ran:false if the task never ran a plan.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": task_id,
                    "timeout_ms": { "type": "integer", "description": "Maximum milliseconds to wait (default 30000; 0 checks once)." }
                },
                "required": ["task_id"],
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
            "description": "Report one task (goal, desktop, state, running, current_op, executed/total, pid, window, step_count, ok_count, failed_count, last_run with failed_step, recent history) or, without task_id, list all tasks (each with last_run) plus max_running / running_count. Never blocks behind a running plan: it reads a snapshot the worker refreshes after every step.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": task_id },
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_rename",
            "description": "Rename a task: set its goal/label to a new non-empty string (max 200 characters after trimming). Works while a plan is running; returns {ok, task_id, goal}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": task_id,
                    "goal": { "type": "string", "description": "New task goal / label (1–200 characters)." }
                },
                "required": ["task_id", "goal"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_set_max_running",
            "description": "Change the concurrency cap of this harness session at runtime: at most 1–16 plans may run at once (initial value from --max-running / VDMCP_HARNESS_MAX_RUNNING, else 4). Allowed while plans run; lowering the cap below the current running count only blocks new runs until enough finish. Returns {ok, previous, max_running, running_count}; vd_task_status reports the new value.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "max_running": { "type": "integer", "description": "New cap, 1–16." }
                },
                "required": ["max_running"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_screenshot",
            "description": "Capture the task's current window (vd_screenshot via the task's vdmcp-mcp child). Returns an image/png content block plus a text metadata block; saves the PNG into the task's out_dir when set. Rejected while a background plan is running.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": task_id },
                "required": ["task_id"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_task_close",
            "description": "Close the task: if a background plan is running it is cancelled (the in-flight step finishes first, sleeps stop within ~25 ms), then the processes on its desktop are killed (vd_close_desktop), its vdmcp-mcp child is terminated and the task is forgotten.",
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
    /// Alpha 21: last failing step's error, kept even after old history records age out.
    pub last_error: Option<String>,
}

impl Task {
    fn record(&mut self, op: String, outcome: &StepOutcome, ms: u64) {
        // Cumulative step index: history is capped to the most recent records.
        let index = self.step_ok + self.step_failed;
        if outcome.ok {
            self.step_ok += 1;
        } else {
            self.step_failed += 1;
            self.last_error = outcome.error.clone();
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
        if self.history.len() > MAX_STEP_HISTORY {
            let overflow = self.history.len() - MAX_STEP_HISTORY;
            self.history.drain(0..overflow);
        }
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

/// Summary of one plan execution (`vd_task_run` synchronous or background).
/// Stored as the task's `last_run` so `vd_task_wait` can answer after the
/// fact and `vd_task_status` can report it.
#[derive(Debug, Clone)]
struct FailedStep {
    /// Zero-based index of the step inside the plan.
    index: usize,
    op: String,
    /// Why the step failed, trimmed and capped so `last_run` stays compact.
    error: String,
}

/// Cap a failure message for the compact `last_run.failed_step` summary.
const MAX_FAILED_ERROR_CHARS: usize = 300;

fn summarize_failed_error(error: Option<&str>) -> String {
    error
        .map(|e| e.trim().chars().take(MAX_FAILED_ERROR_CHARS).collect::<String>())
        .unwrap_or_default()
}

impl FailedStep {
    fn to_json(&self) -> Value {
        json!({ "index": self.index, "op": self.op, "error": self.error })
    }
}

#[derive(Debug, Clone, Default)]
struct RunSummary {
    ok: bool,
    cancelled: bool,
    executed: usize,
    total: usize,
    steps: Vec<Value>,
    ms: u64,
    /// First step that failed in this run (None when everything passed, when
    /// the run was cancelled before any failure, or for legacy runs).
    failed_step: Option<FailedStep>,
}

impl RunSummary {
    /// Compact summary used by `vd_task_status` (single task and list rows).
    fn summary_json(&self) -> Value {
        json!({
            "ok": self.ok,
            "cancelled": self.cancelled,
            "executed": self.executed,
            "total": self.total,
            "ms": self.ms,
            "failed_step": self.failed_step.as_ref().map(FailedStep::to_json),
        })
    }
}

/// Read-only snapshot of a task, refreshed by whichever thread currently owns
/// the task context (the synchronous tool call or the background worker).
/// Status / wait readers only lock this short-lived view, so they never block
/// behind an in-flight step or a `sleep`.
#[derive(Debug, Clone)]
struct TaskView {
    desktop: String,
    state: String,
    pid: Option<u32>,
    window: Option<i64>,
    shots: u32,
    step_count: usize,
    ok_count: usize,
    failed_count: usize,
    last_error: Option<String>,
    history: Vec<StepRecord>,
    /// `true` while a background plan is executing.
    running: bool,
    /// Step op currently executing in the background worker (cleared between steps).
    current_op: Option<String>,
    /// Progress of the background plan: finished steps / planned steps (both 0 when idle).
    executed: usize,
    total: usize,
    last_run: Option<RunSummary>,
}

impl TaskView {
    fn from_task(task: &Task) -> Self {
        Self {
            desktop: task.desktop.clone(),
            state: task.state.clone(),
            pid: task.pid,
            window: task.window,
            shots: task.shots,
            step_count: task.step_ok + task.step_failed,
            ok_count: task.step_ok,
            failed_count: task.step_failed,
            last_error: task.last_error.clone(),
            history: task.history.clone(),
            running: false,
            current_op: None,
            executed: 0,
            total: 0,
            last_run: None,
        }
    }
}

/// The live half of a task: its own `vdmcp-mcp` child process plus the mutable
/// task state. Owned by exactly one thread at a time — the harness while the
/// task is idle, a background worker while a plan is running.
struct TaskCtx {
    client: McpClient,
    task: Task,
}

struct Slot {
    ctx: Option<TaskCtx>,
    running: bool,
}

/// One task in a harness session, shared (`Arc`) between the harness and the
/// background worker thread (if a plan is running).
struct TaskCell {
    id: String,
    goal: Mutex<String>,
    slot: Mutex<Slot>,
    done: Condvar,
    cancel: AtomicBool,
    view: Mutex<TaskView>,
    /// Alpha 18: SSE outlet for server-initiated task notifications.
    hub: vdmcp_http::EventHub,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl TaskCell {
    fn new(ctx: TaskCtx, goal: String, hub: vdmcp_http::EventHub) -> Self {
        let id = ctx.task.id.clone();
        let view = TaskView::from_task(&ctx.task);
        Self {
            id,
            goal: Mutex::new(goal),
            slot: Mutex::new(Slot { ctx: Some(ctx), running: false }),
            done: Condvar::new(),
            cancel: AtomicBool::new(false),
            view: Mutex::new(view),
            hub,
        }
    }

    /// Refresh the reader snapshot from `task`. While `running`, the state is
    /// reported as `"running"` and `(executed, total)` is the plan progress.
    fn publish(&self, task: &Task, running: bool, current_op: Option<&str>, executed: usize, total: usize) {
        let mut view = lock(&self.view);
        view.desktop = task.desktop.clone();
        view.state = if running { "running".to_string() } else { task.state.clone() };
        view.pid = task.pid;
        view.window = task.window;
        view.shots = task.shots;
        view.step_count = task.step_ok + task.step_failed;
        view.ok_count = task.step_ok;
        view.failed_count = task.step_failed;
        view.last_error = task.last_error.clone();
        view.history = task.history.clone();
        view.running = running;
        view.current_op = if running { current_op.map(String::from) } else { None };
        view.executed = if running { executed } else { 0 };
        view.total = if running { total } else { 0 };
    }

    /// Take the live context for an exclusive operation. Fails while a
    /// background plan owns it.
    fn take_ctx(&self) -> Result<TaskCtx, String> {
        let mut slot = lock(&self.slot);
        if slot.running {
            return Err(format!(
                "task {} is running a plan in the background; wait for it with vd_task_wait or cancel it with vd_task_close",
                self.id
            ));
        }
        slot.ctx.take().ok_or_else(|| format!("task {} is busy", self.id))
    }

    /// Put the live context back and publish its final state.
    fn put_ctx(&self, ctx: TaskCtx) {
        self.publish(&ctx.task, false, None, 0, 0);
        lock(&self.slot).ctx = Some(ctx);
    }

    /// Wait until the background plan (if any) has finished. `timeout = None`
    /// waits indefinitely; `Some(t)` gives up after `t` (zero checks once).
    /// Returns `true` when the task is idle, `false` on timeout.
    fn wait_idle(&self, timeout: Option<Duration>) -> bool {
        let deadline = timeout.and_then(|t| Instant::now().checked_add(t));
        let mut slot = lock(&self.slot);
        while slot.running {
            match deadline {
                None => slot = self.done.wait(slot).unwrap_or_else(|p| p.into_inner()),
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return false;
                    }
                    let (guard, _) = self
                        .done
                        .wait_timeout(slot, deadline - now)
                        .unwrap_or_else(|p| p.into_inner());
                    slot = guard;
                }
            }
        }
        true
    }
}

/// JSON row shape of one task (same fields as `vd_task_status {}` entries).
fn task_row_from_view(id: &str, goal: &str, view: &TaskView) -> Value {
    json!({
        "task_id": id,
        "goal": goal,
        "desktop": view.desktop,
        "state": view.state,
        "running": view.running,
        "current_op": view.current_op,
        "executed": view.executed,
        "total": view.total,
        "pid": view.pid,
        "window": view.window,
        "step_count": view.step_count,
        "ok_count": view.ok_count,
        "failed_count": view.failed_count,
        "last_run": view.last_run.as_ref().map(RunSummary::summary_json),
    })
}

fn task_row(cell: &TaskCell) -> Value {
    let view = lock(&cell.view);
    let goal = lock(&cell.goal).clone();
    task_row_from_view(&cell.id, &goal, &view)
}

/// Alpha 18: push `notifications/vdmcp/task` on the session's SSE stream.
/// Best-effort: dropped when no stream is attached (or the client went away).
fn emit_task_event(cell: &TaskCell, event: &str, step: Option<Value>) {
    if !cell.hub.is_attached() {
        return;
    }
    let mut params = json!({
        "event": event,
        "task_id": cell.id,
        "task": task_row(cell),
    });
    if let Some(step) = step {
        params["step"] = step;
    }
    cell.hub.send_notification("notifications/vdmcp/task", &params);
}

fn emit_closed_event(hub: &vdmcp_http::EventHub, task_id: &str) {
    hub.send_notification(
        "notifications/vdmcp/task",
        &json!({ "event": "closed", "task_id": task_id }),
    );
}

pub struct Harness {
    /// Explicit path to `vdmcp-mcp`; `None` → `default_server_path()` at task start.
    server_path: Option<PathBuf>,
    tasks: Vec<Arc<TaskCell>>,
    next_task: u64,
    server_info: Value,
    /// Cap on plans running at the same time in this harness session (Alpha 14).
    max_running: usize,
    /// Alpha 18: broadcast outlet for `notifications/vdmcp/*` (SSE streams).
    hub: vdmcp_http::EventHub,
}

impl Default for Harness {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Harness {
    pub fn new(server_path: Option<PathBuf>) -> Self {
        Self::with_max_running(server_path, DEFAULT_MAX_RUNNING)
    }

    /// Harness with an explicit concurrency cap (clamped to at least 1).
    pub fn with_max_running(server_path: Option<PathBuf>, max_running: usize) -> Self {
        Self {
            server_path,
            tasks: Vec::new(),
            next_task: 0,
            server_info: Value::Null,
            max_running: max_running.max(1),
            hub: vdmcp_http::EventHub::new(),
        }
    }

    /// Alpha 18: replace the notification outlet (called by `Server::new` with
    /// the hub it exposes to the HTTP transport). Safe before any task exists.
    pub fn set_event_hub(&mut self, hub: vdmcp_http::EventHub) {
        self.hub = hub;
    }

    /// Configured concurrency cap (plans running at the same time).
    pub fn max_running(&self) -> usize {
        self.max_running
    }

    /// Number of background plans currently running in this session.
    fn running_plans(&self) -> usize {
        self.tasks.iter().filter(|cell| lock(&cell.slot).running).count()
    }

    /// Spawn a fresh `vdmcp-mcp` child for one task and perform the MCP
    /// handshake. On any failure the child is dropped (killed) again.
    fn spawn_inner(&self) -> Result<(McpClient, Value), String> {
        let path = self.server_path.clone().unwrap_or_else(default_server_path);
        let mut client = McpClient::spawn(&path)?;
        let info = client.initialize(SERVER_NAME, VERSION)?;
        if info.get("name").and_then(|v| v.as_str()) != Some("vdmcp-mcp") {
            return Err(format!("unexpected inner MCP server: {info}"));
        }
        Ok((client, info))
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
            "vd_task_wait" => self.tool_task_wait(&args),
            "vd_task_step" => self.tool_task_step(&args),
            "vd_task_status" => self.tool_task_status(&args),
            "vd_task_rename" => self.tool_task_rename(&args),
            "vd_task_set_max_running" => self.tool_task_set_max_running(&args),
            "vd_task_screenshot" => self.tool_task_screenshot(&args),
            "vd_task_close" => self.tool_task_close(&args),
            other => Err(format!("unknown tool {other:?}")),
        }
    }

    fn tool_task_start(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let goal = arg_str_opt(args, "goal")?.unwrap_or_default();
        if goal.chars().count() > MAX_GOAL_CHARS {
            return Err(format!("argument `goal` is too long (max {MAX_GOAL_CHARS} characters)"));
        }
        check_task_limit(self.tasks.len())?;
        let desktop = arg_str_opt(args, "desktop")?;
        let out_dir = match arg_str_opt(args, "out_dir")? {
            Some(d) => {
                let p = PathBuf::from(d);
                std::fs::create_dir_all(&p).map_err(|e| format!("cannot create out_dir {}: {e}", p.display()))?;
                Some(p)
            }
            None => None,
        };
        // Every task owns its own control-plane child: plans of different
        // tasks can then execute concurrently, and a stuck task cannot stall
        // the others. `vd_task_status {}` still spawns nothing.
        let (mut client, info) = self.spawn_inner()?;
        let mut open_args = json!({});
        if let Some(d) = &desktop {
            open_args["name"] = json!(d);
        }
        let reply = client.call_tool("vd_open", open_args)?;
        if reply.is_error {
            return Ok(ToolOutput::err(format!("vd_open failed: {}", reply.error_text())));
        }
        let parsed = reply.parsed;
        let desk = parsed.get("desktop").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if desk.is_empty() {
            return Ok(ToolOutput::err(format!("vd_open returned no desktop name: {parsed}")));
        }
        let verified = parsed.get("verified").and_then(|v| v.as_str()) == Some(desk.as_str());
        self.server_info = info;
        self.next_task += 1;
        let id = format!("task-{}", self.next_task);
        let task = Task {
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
            last_error: None,
        };
        let cell = Arc::new(TaskCell::new(TaskCtx { client, task }, goal.clone(), self.hub.clone()));
        self.tasks.push(cell.clone());
        emit_task_event(&cell, "started", None);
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
        let cell = self.tasks[idx].clone();
        let mut ctx = cell.take_ctx()?;
        let op = step.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let started = Instant::now();
        let outcome = match exec_step(&mut ctx.client, &mut ctx.task, &step, None) {
            Ok(o) => o,
            Err(e) => StepOutcome::fail(e, Value::Null),
        };
        let ms = started.elapsed().as_millis() as u64;
        let index = ctx.task.step_ok + ctx.task.step_failed;
        ctx.task.record(op.clone(), &outcome, ms);
        let payload = json!({
            "ok": outcome.ok,
            "task_id": ctx.task.id.clone(),
            "index": index,
            "op": op,
            "error": outcome.error,
            "result": trim_result(&outcome.result),
            "desktop": ctx.task.desktop.clone(),
            "pid": ctx.task.pid,
            "window": ctx.task.window,
            "state": ctx.task.state.clone(),
            "ms": ms,
            "step_count": ctx.task.step_ok + ctx.task.step_failed,
        });
        cell.put_ctx(ctx);
        emit_task_event(
            &cell,
            "progress",
            Some(json!({
                "index": index,
                "op": op,
                "ok": outcome.ok,
                "error": outcome.error,
                "ms": ms,
            })),
        );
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
        let wait = arg_bool_opt(args, "wait", true)?;
        if plan.is_empty() {
            return Err("argument `plan` is empty".into());
        }
        if plan.len() > MAX_PLAN_STEPS {
            return Err(format!("plan too large: {} steps (max {MAX_PLAN_STEPS})", plan.len()));
        }
        let idx = self.task_index(&task_id)?;
        let active = self.running_plans();
        if active >= self.max_running {
            return Err(format!(
                "concurrency limit reached: {active} plan(s) already running (max_running {}); wait with vd_task_wait or cancel one with vd_task_close before starting another",
                self.max_running
            ));
        }
        let cell = self.tasks[idx].clone();
        let mut ctx = cell.take_ctx()?;
        let total = plan.len();

        if !wait {
            // Hand the plan to a background worker. `slot.running` is raised
            // before returning so the next tool call sees the task as busy.
            cell.cancel.store(false, Ordering::SeqCst);
            let desktop = ctx.task.desktop.clone();
            {
                let mut view = lock(&cell.view);
                view.running = true;
                view.state = "running".into();
                view.executed = 0;
                view.total = total;
                view.current_op = plan
                    .first()
                    .and_then(|s| s.get("op"))
                    .and_then(|o| o.as_str())
                    .map(String::from);
            }
            lock(&cell.slot).running = true;
            emit_task_event(&cell, "running", None);
            let worker_cell = cell.clone();
            std::thread::spawn(move || run_plan_in_background(worker_cell, ctx, plan, continue_on_error));
            return Ok(ToolOutput::ok(json!({
                "ok": true,
                "task_id": task_id,
                "accepted": true,
                "running": true,
                "state": "running",
                "executed": 0,
                "total": total,
                "desktop": desktop,
                "wait_tool": "vd_task_wait",
            })));
        }

        // Synchronous mode (default): same request/response shape as before.
        let started = Instant::now();
        {
            // Alpha 18: mirror the running state into the view so `running` /
            // `progress` notifications carry live rows.
            let mut view = lock(&cell.view);
            view.running = true;
            view.state = "running".into();
            view.executed = 0;
            view.total = total;
            view.current_op = plan
                .first()
                .and_then(|s| s.get("op"))
                .and_then(|o| o.as_str())
                .map(String::from);
        }
        emit_task_event(&cell, "running", None);
        let mut results: Vec<Value> = Vec::new();
        let mut all_ok = true;
        let mut failed_step: Option<FailedStep> = None;
        for (i, step) in plan.iter().enumerate() {
            let op = step.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let step_started = Instant::now();
            let outcome = if step.is_object() {
                match exec_step(&mut ctx.client, &mut ctx.task, step, None) {
                    Ok(o) => o,
                    Err(e) => StepOutcome::fail(e, Value::Null),
                }
            } else {
                StepOutcome::fail("step is not an object", Value::Null)
            };
            let ms = step_started.elapsed().as_millis() as u64;
            ctx.task.record(op.clone(), &outcome, ms);
            results.push(json!({
                "index": i,
                "op": op,
                "ok": outcome.ok,
                "error": outcome.error,
                "result": trim_result(&outcome.result),
                "ms": ms,
            }));
            cell.publish(&ctx.task, true, None, i + 1, total);
            emit_task_event(
                &cell,
                "progress",
                Some(json!({
                    "index": i,
                    "op": op,
                    "ok": outcome.ok,
                    "error": outcome.error,
                    "ms": ms,
                })),
            );
            if !outcome.ok {
                all_ok = false;
                if failed_step.is_none() {
                    failed_step = Some(FailedStep { index: i, op: op.clone(), error: summarize_failed_error(outcome.error.as_deref()) });
                }
                if !continue_on_error {
                    break;
                }
            }
        }
        let summary = RunSummary {
            ok: all_ok,
            cancelled: false,
            executed: results.len(),
            total,
            steps: results.clone(),
            ms: started.elapsed().as_millis() as u64,
            failed_step,
        };
        lock(&cell.view).last_run = Some(summary);
        let payload = json!({
            "ok": all_ok,
            "task_id": ctx.task.id.clone(),
            "executed": results.len(),
            "total": total,
            "steps": results,
            "desktop": ctx.task.desktop.clone(),
            "pid": ctx.task.pid,
            "window": ctx.task.window,
            "state": ctx.task.state.clone(),
        });
        cell.put_ctx(ctx);
        emit_task_event(&cell, "finished", None);
        Ok(ToolOutput::json(&payload, !all_ok))
    }

    fn tool_task_wait(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let timeout_ms = match args.get("timeout_ms") {
            None | Some(Value::Null) => DEFAULT_WAIT_TIMEOUT_MS,
            Some(Value::Number(n)) => n
                .as_u64()
                .ok_or("argument `timeout_ms` must be a non-negative integer")?,
            Some(_) => return Err("argument `timeout_ms` must be a non-negative integer".into()),
        };
        let timeout_ms = timeout_ms.min(MAX_WAIT_TIMEOUT_MS);
        let idx = self.task_index(&task_id)?;
        let cell = self.tasks[idx].clone();
        if !cell.wait_idle(Some(Duration::from_millis(timeout_ms))) {
            let view = lock(&cell.view).clone();
            return Ok(ToolOutput::json(
                &json!({
                    "ok": false,
                    "task_id": cell.id,
                    "timed_out": true,
                    "running": true,
                    "state": "running",
                    "current_op": view.current_op,
                    "executed": view.executed,
                    "total": view.total,
                    "desktop": view.desktop,
                    "timeout_ms": timeout_ms,
                }),
                false,
            ));
        }
        let view = lock(&cell.view).clone();
        let live = {
            let slot = lock(&cell.slot);
            slot.ctx
                .as_ref()
                .map(|c| (c.task.desktop.clone(), c.task.state.clone(), c.task.pid, c.task.window))
        };
        let (desktop, state, pid, window) = live.unwrap_or((view.desktop.clone(), view.state.clone(), view.pid, view.window));
        match view.last_run.clone() {
            Some(run) => Ok(ToolOutput::json(
                &json!({
                    "ok": run.ok,
                    "task_id": cell.id,
                    "timed_out": false,
                    "running": false,
                    "ran": true,
                    "cancelled": run.cancelled,
                    "executed": run.executed,
                    "total": run.total,
                    "steps": run.steps,
                    "desktop": desktop,
                    "pid": pid,
                    "window": window,
                    "state": state,
                    "ms": run.ms,
                }),
                !run.ok,
            )),
            None => Ok(ToolOutput::ok(json!({
                "ok": true,
                "task_id": cell.id,
                "timed_out": false,
                "running": false,
                "ran": false,
                "desktop": desktop,
                "pid": pid,
                "window": window,
                "state": state,
            }))),
        }
    }

    fn tool_task_status(&mut self, args: &Value) -> Result<ToolOutput, String> {
        match arg_str_opt(args, "task_id")? {
            Some(id) => {
                let idx = self.task_index(&id)?;
                let cell = &self.tasks[idx];
                let view = lock(&cell.view).clone();
                let history: Vec<Value> = view
                    .history
                    .iter()
                    .rev()
                    .take(30)
                    .rev()
                    .map(|r| json!({ "index": r.index, "op": r.op, "ok": r.ok, "error": r.error, "ms": r.ms }))
                    .collect();
                let last_run = view.last_run.as_ref().map(RunSummary::summary_json);
                Ok(ToolOutput::ok(json!({
                    "ok": true,
                    "task_id": cell.id,
                    "goal": lock(&cell.goal).clone(),
                    "desktop": view.desktop,
                    "state": view.state,
                    "running": view.running,
                    "current_op": view.current_op,
                    "executed": view.executed,
                    "total": view.total,
                    "pid": view.pid,
                    "window": view.window,
                    "shot_count": view.shots,
                    "step_count": view.step_count,
                    "ok_count": view.ok_count,
                    "failed_count": view.failed_count,
                    "last_error": view.last_error,
                    "last_run": last_run,
                    "history": history,
                })))
            }
            None => {
                let tasks: Vec<Value> = self
                    .tasks
                    .iter()
                    .map(|cell| {
                        let view = lock(&cell.view);
                        json!({
                            "task_id": cell.id,
                            "goal": lock(&cell.goal).clone(),
                            "desktop": view.desktop,
                            "state": view.state,
                            "running": view.running,
                            "current_op": view.current_op,
                            "executed": view.executed,
                            "total": view.total,
                            "pid": view.pid,
                            "window": view.window,
                            "step_count": view.step_count,
                            "ok_count": view.ok_count,
                            "failed_count": view.failed_count,
                            "last_run": view.last_run.as_ref().map(RunSummary::summary_json),
                        })
                    })
                    .collect();
                Ok(ToolOutput::ok(json!({
                    "ok": true,
                    "tasks": tasks,
                    "max_running": self.max_running,
                    "running_count": self.running_plans(),
                })))
            }
        }
    }

    /// Rename a task (its goal / label). Allowed while a plan is running:
    /// only the label in `TaskCell` changes, the task context is untouched.
    fn tool_task_rename(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let raw = arg_str(args, "goal")?;
        let goal = raw.trim();
        if goal.is_empty() {
            return Ok(ToolOutput::err("argument `goal` must not be empty"));
        }
        if goal.chars().count() > MAX_GOAL_CHARS {
            return Ok(ToolOutput::err(format!(
                "argument `goal` is too long (max {MAX_GOAL_CHARS} characters)"
            )));
        }
        let idx = self.task_index(&task_id)?;
        let cell = self.tasks[idx].clone();
        *lock(&cell.goal) = goal.to_string();
        emit_task_event(&cell, "renamed", None);
        Ok(ToolOutput::ok(json!({ "ok": true, "task_id": task_id, "goal": goal })))
    }

    fn tool_task_set_max_running(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let raw = args
            .get("max_running")
            .ok_or("missing argument `max_running`")?;
        let n = match raw.as_i64() {
            Some(v) if (1..=MAX_RUNNING_LIMIT as i64).contains(&v) => v as usize,
            Some(_) => {
                return Ok(ToolOutput::err(format!(
                    "argument `max_running` must be between 1 and {MAX_RUNNING_LIMIT}"
                )));
            }
            None => return Ok(ToolOutput::err("argument `max_running` must be an integer")),
        };
        let previous = self.max_running;
        self.max_running = n;
        let running_count = self.running_plans();
        self.hub.send_notification(
            "notifications/vdmcp/cap",
            &json!({
                "max_running": self.max_running,
                "running_count": running_count,
            }),
        );
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "previous": previous,
            "max_running": self.max_running,
            "running_count": running_count,
        })))
    }

    fn tool_task_screenshot(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let idx = self.task_index(&task_id)?;
        let cell = self.tasks[idx].clone();
        let mut ctx = cell.take_ctx()?;
        let out = (|| -> Result<ToolOutput, String> {
            let window = ctx
                .task
                .window
                .ok_or("no window for this task yet: run a `launch` step first")?;
            let reply = ctx.client.call_tool("vd_screenshot", json!({ "window": window }))?;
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
                if let Some(dir) = ctx.task.out_dir.clone() {
                    let shot_no = ctx.task.shots + 1;
                    let path = dir.join(format!("{}-{}.png", ctx.task.id, shot_no));
                    std::fs::write(&path, &bytes)
                        .map_err(|e| format!("cannot write screenshot {}: {e}", path.display()))?;
                    if let Some(m) = meta.as_object_mut() {
                        m.insert("saved".into(), json!(path.to_string_lossy()));
                    }
                }
                ctx.task.shots += 1;
            }
            Ok(ToolOutput {
                content: vec![image, json_text(&meta)],
                is_error: false,
            })
        })();
        cell.put_ctx(ctx);
        out
    }

    fn tool_task_close(&mut self, args: &Value) -> Result<ToolOutput, String> {
        let task_id = arg_str(args, "task_id")?;
        let idx = self.task_index(&task_id)?;
        let cell = self.tasks[idx].clone();
        // Cancel a background plan (if any) and wait for the worker to finish
        // the in-flight step and hand the context back, then close the desktop.
        let cancelled_run = lock(&cell.slot).running;
        cell.cancel.store(true, Ordering::SeqCst);
        cell.wait_idle(None);
        let ctx = cell.take_ctx()?;
        let TaskCtx { mut client, task } = ctx;
        let desktop = task.desktop.clone();
        let reply = match client.call_tool(
            "vd_close_desktop",
            json!({ "desktop": desktop, "kill_processes": true }),
        ) {
            Ok(r) if !r.is_error => r,
            Ok(r) => {
                cell.cancel.store(false, Ordering::SeqCst);
                cell.put_ctx(TaskCtx { client, task });
                return Ok(ToolOutput::err(format!("vd_close_desktop failed: {}", r.error_text())));
            }
            Err(e) => {
                cell.cancel.store(false, Ordering::SeqCst);
                cell.put_ctx(TaskCtx { client, task });
                return Err(e);
            }
        };
        let payload = json!({
            "ok": true,
            "task_id": task.id,
            "desktop": desktop,
            "killed": reply.parsed.get("killed").cloned().unwrap_or(Value::Null),
            "steps": task.step_ok + task.step_failed,
            "ok_count": task.step_ok,
            "failed_count": task.step_failed,
            "cancelled_run": cancelled_run,
        });
        self.tasks.remove(idx);
        // Dropping the client kills and reaps this task's vdmcp-mcp child.
        drop(client);
        emit_closed_event(&cell.hub, &task_id);
        Ok(ToolOutput::ok(payload))
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // Best effort: cancel background plans and wait for the workers to
        // hand their contexts back, close desktops still open, then drop every
        // client (killing each task's vdmcp-mcp child).
        for cell in self.tasks.drain(..) {
            cell.cancel.store(true, Ordering::SeqCst);
            if !cell.wait_idle(None) {
                continue;
            }
            let ctx = lock(&cell.slot).ctx.take();
            if let Some(mut ctx) = ctx {
                if ctx.task.state == "open" {
                    let _ = ctx.client.call_tool(
                        "vd_close_desktop",
                        json!({ "desktop": ctx.task.desktop, "kill_processes": true }),
                    );
                }
            }
        }
    }
}

/// Background worker for `vd_task_run {wait:false}`: owns the task context
/// until the plan finishes (or is cancelled), refreshing the reader snapshot
/// after every step. Hands the context back and wakes `vd_task_wait` last.
fn run_plan_in_background(cell: Arc<TaskCell>, mut ctx: TaskCtx, plan: Vec<Value>, continue_on_error: bool) {
    let started = Instant::now();
    let total = plan.len();
    let mut steps: Vec<Value> = Vec::new();
    let mut all_ok = true;
    let mut cancelled = false;
    let mut failed_step: Option<FailedStep> = None;
    for (i, step) in plan.iter().enumerate() {
        if cell.cancel.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        let op = step.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
        {
            let mut view = lock(&cell.view);
            view.current_op = Some(op.clone());
            view.executed = steps.len();
            view.total = total;
        }
        let step_started = Instant::now();
        let outcome = if step.is_object() {
            match exec_step(&mut ctx.client, &mut ctx.task, step, Some(&cell.cancel)) {
                Ok(o) => o,
                Err(e) => StepOutcome::fail(e, Value::Null),
            }
        } else {
            StepOutcome::fail("step is not an object", Value::Null)
        };
        let ms = step_started.elapsed().as_millis() as u64;
        ctx.task.record(op.clone(), &outcome, ms);
        steps.push(json!({
            "index": i,
            "op": op,
            "ok": outcome.ok,
            "error": outcome.error,
            "result": trim_result(&outcome.result),
            "ms": ms,
        }));
        cell.publish(&ctx.task, true, None, steps.len(), total);
        emit_task_event(
            &cell,
            "progress",
            Some(json!({
                "index": i,
                "op": op,
                "ok": outcome.ok,
                "error": outcome.error,
                "ms": ms,
            })),
        );
        if !outcome.ok {
            all_ok = false;
            if failed_step.is_none() {
                failed_step = Some(FailedStep { index: i, op: op.clone(), error: summarize_failed_error(outcome.error.as_deref()) });
            }
            if !continue_on_error {
                break;
            }
        }
    }
    if cell.cancel.load(Ordering::SeqCst) {
        cancelled = true;
    }
    if cancelled {
        all_ok = false;
    }
    let summary = RunSummary {
        ok: all_ok && !cancelled,
        cancelled,
        executed: steps.len(),
        total,
        steps,
        ms: started.elapsed().as_millis() as u64,
        failed_step,
    };
    lock(&cell.view).last_run = Some(summary);
    cell.publish(&ctx.task, false, None, 0, 0);
    {
        let mut slot = lock(&cell.slot);
        slot.ctx = Some(ctx);
        slot.running = false;
    }
    // Emit before waking waiters so a concurrent vd_task_close (which emits
    // `closed` after wait_idle) cannot overtake the final `finished` event.
    emit_task_event(&cell, "finished", None);
    cell.done.notify_all();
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

/// Sleep `ms` milliseconds in [`SLEEP_SLICE_MS`] slices, waking early when
/// `cancel` is raised. Returns `(elapsed_ms, interrupted)`.
fn sleep_cancellable(ms: u64, cancel: Option<&AtomicBool>) -> (u64, bool) {
    let started = Instant::now();
    let target = Duration::from_millis(ms);
    loop {
        let elapsed = started.elapsed();
        if elapsed >= target {
            return (elapsed.as_millis() as u64, false);
        }
        if let Some(flag) = cancel {
            if flag.load(Ordering::SeqCst) {
                return (elapsed.as_millis() as u64, true);
            }
        }
        let slice = (target - elapsed).min(Duration::from_millis(SLEEP_SLICE_MS));
        std::thread::sleep(slice);
    }
}

/// `cancel` is `Some` for background workers: `sleep` then wakes within
/// [`SLEEP_SLICE_MS`] when the flag is raised (the step still returns `ok` and
/// reports `"cancelled": true`; the worker loop turns that into a cancelled
/// run). Synchronous steps pass `None`.
fn exec_step(
    client: &mut McpClient,
    task: &mut Task,
    step: &Value,
    cancel: Option<&AtomicBool>,
) -> Result<StepOutcome, String> {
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
            let (slept_ms, interrupted) = sleep_cancellable(ms, cancel);
            StepOutcome::ok(json!({ "slept_ms": slept_ms, "cancelled": interrupted }))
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
    hub: vdmcp_http::EventHub,
}

impl Server {
    pub fn new(mut harness: Harness) -> Self {
        let hub = vdmcp_http::EventHub::new();
        harness.set_event_hub(hub.clone());
        Self { harness, hub }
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
    fn event_hub(&self) -> Option<vdmcp_http::EventHub> {
        Some(self.hub.clone())
    }
}

/// Default Streamable HTTP listen address (`--http` with no address).
pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:7332";

/// Bind and serve the harness over Streamable HTTP forever; prints one
/// startup line to stderr. Every HTTP session gets a fresh [`Harness`] (its
/// own task table and its own lazily spawned `vdmcp-mcp` child), and its
/// `Drop` closes any desktop the session left open when the session is
/// deleted or the process exits.
pub fn serve_http(
    addr: &str,
    token: Option<String>,
    server_path: Option<PathBuf>,
    max_running: usize,
) -> std::io::Result<()> {
    vdmcp_http::serve(SERVER_NAME, VERSION, addr, token, move || {
        Server::new(Harness::with_max_running(server_path.clone(), max_running))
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
    fn task_limit_and_goal_length_are_bounded() {
        assert!(check_task_limit(0).is_ok());
        assert!(check_task_limit(MAX_TASKS - 1).is_ok());
        let err = check_task_limit(MAX_TASKS).expect_err("must reject at the cap");
        assert!(err.contains("task limit reached"), "{err}");
        assert!(err.contains(&MAX_TASKS.to_string()), "{err}");

        let mut s = Server::new(Harness::new(None));
        let too_long = "x".repeat(MAX_GOAL_CHARS + 1);
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_task_start", "arguments": {"goal": too_long}}));
        assert_eq!(v["result"]["isError"], true);
        assert!(call_text(&v).contains(&format!("max {MAX_GOAL_CHARS} characters")), "{}", call_text(&v));
    }

    #[test]
    fn plan_step_count_is_bounded() {
        let mut s = Server::new(Harness::new(None));
        let plan: Vec<Value> = (0..=MAX_PLAN_STEPS).map(|_| json!({"op": "sleep", "ms": 0})).collect();
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_task_run", "arguments": {"task_id": "task-1", "plan": plan}}));
        assert_eq!(v["result"]["isError"], true);
        let text = call_text(&v);
        assert!(text.contains("plan too large"), "{text}");
        assert!(text.contains(&MAX_PLAN_STEPS.to_string()), "{text}");
    }

    #[test]
    fn step_history_is_capped_but_counts_and_last_error_stay_cumulative() {
        let mut task = Task {
            id: "task-1".into(),
            goal: "g".into(),
            desktop: "vdmcp-1-0".into(),
            pid: None,
            window: None,
            out_dir: None,
            state: "open".into(),
            shots: 0,
            history: Vec::new(),
            last: Value::Null,
            step_ok: 0,
            step_failed: 0,
            last_error: None,
        };
        let total = MAX_STEP_HISTORY + 5;
        for i in 0..total {
            let outcome = if i == 0 {
                StepOutcome::fail("first step failed", Value::Null)
            } else {
                StepOutcome::ok(json!({ "i": i }))
            };
            task.record("sleep".into(), &outcome, 1);
        }
        assert_eq!(task.history.len(), MAX_STEP_HISTORY);
        assert_eq!(task.step_failed, 1);
        assert_eq!(task.step_ok, total - 1);
        assert_eq!(task.history.first().unwrap().index, total - MAX_STEP_HISTORY);
        assert_eq!(task.history.last().unwrap().index, total - 1);
        assert_eq!(task.last_error.as_deref(), Some("first step failed"));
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

    fn sse_read_until(stream: &mut std::net::TcpStream, text: &mut String, needle: &str) {
        use std::io::Read;
        let mut buf = [0u8; 1024];
        while !text.contains(needle) {
            let n = stream.read(&mut buf).expect("read SSE");
            assert!(n > 0, "SSE stream closed before {needle:?}: {text:?}");
            text.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    }

    #[test]
    fn http_sse_stream_receives_cap_notification() {
        use std::io::Write;
        let server = vdmcp_http::HttpServer::bind("127.0.0.1:0", None, SERVER_NAME, || Server::new(Harness::new(None)))
            .expect("bind");
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"harness-sse-test","version":"1.0"}}}"#;
        let (status, headers, _) = http_request(addr, "POST", &[], init);
        assert_eq!(status, 200);
        let sid = headers.get("mcp-session-id").cloned().expect("Mcp-Session-Id");

        // GET /mcp opens the server → client SSE stream on this session.
        let mut stream = std::net::TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let req = format!("GET /mcp HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\nMcp-Session-Id: {sid}\r\n\r\n");
        stream.write_all(req.as_bytes()).expect("write GET");
        let mut text = String::new();
        sse_read_until(&mut stream, &mut text, "\r\n\r\n");
        assert!(text.starts_with("HTTP/1.1 200"), "{text:?}");
        assert!(text.contains("Content-Type: text/event-stream"), "{text:?}");
        sse_read_until(&mut stream, &mut text, ": connected\n\n");

        // Changing the cap pushes a server-initiated notification on the stream.
        let (status, _, v) = http_request(
            addr,
            "POST",
            &[("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"vd_task_set_max_running","arguments":{"max_running":1}}}"#,
        );
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["result"]["isError"], false, "{v}");
        let expected = json!({
            "jsonrpc": "2.0",
            "method": "notifications/vdmcp/cap",
            "params": { "max_running": 1, "running_count": 0 },
        })
        .to_string();
        sse_read_until(&mut stream, &mut text, &format!("event: message\ndata: {expected}\n\n"));

        // Deleting the session closes the stream (EOF) and detaches the hub.
        let (status, _, _) = http_request(addr, "DELETE", &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(status, 204);
        use std::io::Read;
        let mut buf = [0u8; 64];
        let n = stream.read(&mut buf).expect("read EOF");
        assert_eq!(n, 0, "SSE stream should be at EOF after DELETE");
    }
}