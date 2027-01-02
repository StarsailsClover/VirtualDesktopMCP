// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Alpha 12 integration tests: concurrent tasks in one harness session,
//! `vd_task_run {wait:false}`, `vd_task_wait`, cancellation and per-task
//! `vdmcp-mcp` children.
//!
//! Unix only: the inner control server is a tiny python3 stand-in speaking
//! the real stdio JSON-RPC framing (`initialize`, `tools/call` for `vd_open`
//! and `vd_close_desktop`). It embeds its own PID in generated desktop names
//! (`vdmcp-fake-<pid>-<n>`) so tests can tell which child serves which task
//! and observe that the child exits when its task closes.
#![cfg(unix)]

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use vdmcp_harness::{Harness, Server};

const FAKE_INNER: &str = r#"#!/usr/bin/env python3
import json, os, sys

n = 0
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except Exception:
        continue
    mid = msg.get("id")
    if mid is None:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "vdmcp-mcp", "version": "0.0.0-fake"}}
        out = {"jsonrpc": "2.0", "id": mid, "result": result}
    elif method == "tools/call":
        p = msg.get("params") or {}
        name = p.get("name")
        args = p.get("arguments") or {}
        if name == "vd_open":
            n += 1
            desk = args.get("name") or "vdmcp-fake-%d-%d" % (os.getpid(), n)
            payload = {"ok": True, "desktop": desk, "verified": desk}
        elif name == "vd_close_desktop":
            payload = {"ok": True, "desktop": args.get("desktop"), "killed": []}
        else:
            payload = {"ok": True}
        out = {"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": json.dumps(payload)}], "isError": False}}
    else:
        out = {"jsonrpc": "2.0", "id": mid, "result": {}}
    sys.stdout.write(json.dumps(out) + "\n")
    sys.stdout.flush()
"#;

/// Serialises script creation with `vd_task_start` (the only place that
/// forks): on Linux a fork inherits an fd opened for writing, which would
/// make another test's fresh script fail to exec with ETXTBSY.
static FORK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn fake_server_path() -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let _guard = FORK_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("vdmcp-harness-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("fake-inner-{}.py", SEQ.fetch_add(1, Ordering::SeqCst)));
    std::fs::write(&path, FAKE_INNER).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[derive(Debug)]
struct Reply {
    is_error: bool,
    payload: Value,
}

impl Reply {
    fn text(&self) -> String {
        match &self.payload {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }
}

/// One MCP session against `vdmcp-harness` over its line protocol (the same
/// handler that serves stdio and every Streamable HTTP session).
struct Client {
    server: Server,
    next_id: i64,
}

impl Client {
    fn new() -> Self {
        Self {
            server: Server::new(Harness::new(Some(fake_server_path()))),
            next_id: 0,
        }
    }

    fn with_max(max_running: usize) -> Self {
        Self {
            server: Server::new(Harness::with_max_running(Some(fake_server_path()), max_running)),
            next_id: 0,
        }
    }

    fn call(&mut self, name: &str, args: Value) -> Reply {
        self.next_id += 1;
        let line = json!({
            "jsonrpc": "2.0",
            "id": self.next_id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args },
        })
        .to_string();
        let resp = self.server.handle_line(&line).expect("response line");
        let v: Value = serde_json::from_str(&resp).expect("json response");
        assert!(v.get("error").is_none(), "protocol error: {v}");
        let result = &v["result"];
        let is_error = result["isError"].as_bool().expect("isError");
        let text = result["content"][0]["text"].as_str().unwrap_or("");
        let payload: Value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        Reply { is_error, payload }
    }

    fn start(&mut self, goal: &str) -> String {
        let guard = FORK_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let r = self.call("vd_task_start", json!({ "goal": goal }));
        drop(guard);
        assert!(!r.is_error, "vd_task_start failed: {:?}", r.payload);
        r.payload["task_id"].as_str().expect("task_id").to_string()
    }
}

/// PID the fake inner server embedded in its generated desktop name
/// (`vdmcp-fake-<pid>-<n>`).
fn child_pid_of(desktop: &str) -> u32 {
    desktop
        .strip_prefix("vdmcp-fake-")
        .unwrap_or_else(|| panic!("unexpected fake desktop name {desktop:?}"))
        .split('-')
        .next()
        .unwrap()
        .parse()
        .expect("pid in desktop name")
}

#[cfg(target_os = "linux")]
fn pid_alive(pid: u32) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

#[cfg(target_os = "linux")]
fn wait_dead(pid: u32, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if !pid_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !pid_alive(pid)
}

#[test]
fn two_tasks_run_plans_concurrently_and_wait_reports_progress() {
    let mut c = Client::new();
    let ta = c.start("alpha");
    let tb = c.start("beta");
    let plan = json!([{"op": "sleep", "ms": 500}, {"op": "sleep", "ms": 500}]);

    let started = Instant::now();
    let ra = c.call("vd_task_run", json!({"task_id": ta, "plan": plan, "wait": false}));
    assert!(!ra.is_error, "{:?}", ra.payload);
    assert_eq!(ra.payload["accepted"], true);
    assert_eq!(ra.payload["running"], true);
    assert_eq!(ra.payload["state"], "running");
    assert_eq!(ra.payload["executed"], 0);
    assert_eq!(ra.payload["total"], 2);
    assert_eq!(ra.payload["wait_tool"], "vd_task_wait");

    let rb = c.call("vd_task_run", json!({"task_id": tb, "plan": plan, "wait": false}));
    assert_eq!(rb.payload["accepted"], true, "{:?}", rb.payload);

    // Both tasks report `running` in the non-blocking status snapshot while
    // the first one is still sleeping.
    let all = c.call("vd_task_status", json!({}));
    let tasks = all.payload["tasks"].as_array().expect("tasks");
    assert_eq!(tasks.len(), 2);
    assert!(
        tasks.iter().all(|t| t["state"] == "running" && t["running"] == true),
        "{all:?}"
    );
    assert!(tasks.iter().all(|t| t["current_op"] == "sleep"), "{all:?}");

    // The running task refuses a second run / a step / a screenshot.
    let busy_run = c.call("vd_task_run", json!({"task_id": ta, "plan": plan}));
    assert!(busy_run.is_error, "{:?}", busy_run.payload);
    assert!(busy_run.text().contains("running a plan"), "{}", busy_run.text());
    let busy_step = c.call("vd_task_step", json!({"task_id": ta, "step": {"op": "sleep", "ms": 1}}));
    assert!(busy_step.is_error);
    let busy_shot = c.call("vd_task_screenshot", json!({"task_id": ta}));
    assert!(busy_shot.is_error);
    // ... and stays listed/running afterwards (the refusals changed nothing).
    let sa = c.call("vd_task_status", json!({"task_id": ta}));
    assert_eq!(sa.payload["running"], true);
    assert_eq!(sa.payload["total"], 2);

    // A short wait times out with progress and is not a tool error.
    let t0 = Instant::now();
    let w0 = c.call("vd_task_wait", json!({"task_id": ta, "timeout_ms": 120}));
    assert!(!w0.is_error, "{:?}", w0.payload);
    assert_eq!(w0.payload["ok"], false);
    assert_eq!(w0.payload["timed_out"], true);
    assert_eq!(w0.payload["running"], true);
    assert_eq!(w0.payload["state"], "running");
    assert_eq!(w0.payload["current_op"], "sleep");
    assert_eq!(w0.payload["total"], 2);
    let waited = t0.elapsed();
    assert!(waited >= Duration::from_millis(100), "returned too early: {waited:?}");
    assert!(waited < Duration::from_millis(450), "timeout not honoured: {waited:?}");

    // `beta` finishes independently while we were waiting on `alpha`.
    let wb = c.call("vd_task_wait", json!({"task_id": tb, "timeout_ms": 10000}));
    assert!(!wb.is_error, "{:?}", wb.payload);
    assert_eq!(wb.payload["ok"], true);
    assert_eq!(wb.payload["ran"], true);
    assert_eq!(wb.payload["timed_out"], false);
    assert_eq!(wb.payload["running"], false);
    assert_eq!(wb.payload["cancelled"], false);
    assert_eq!(wb.payload["executed"], 2);
    assert_eq!(wb.payload["total"], 2);
    assert_eq!(wb.payload["state"], "open");
    assert_eq!(wb.payload["steps"].as_array().unwrap().len(), 2);
    assert!(wb.payload["steps"].as_array().unwrap().iter().all(|s| s["ok"] == true));
    assert!(wb.payload["steps"][0]["result"].get("controls").is_none()); // trimmed shape unchanged

    let wa = c.call("vd_task_wait", json!({"task_id": ta, "timeout_ms": 10000}));
    assert!(!wa.is_error, "{:?}", wa.payload);
    assert_eq!(wa.payload["ok"], true);
    assert_eq!(wa.payload["executed"], 2);
    assert_eq!(wa.payload["total"], 2);

    // Two 1 s plans serialised would need > 2 s; overlapped they finish near 1 s.
    let total = started.elapsed();
    assert!(
        total < Duration::from_millis(1900),
        "plans did not overlap: two 1 s plans took {total:?} including waits"
    );

    let st = c.call("vd_task_status", json!({"task_id": ta}));
    assert_eq!(st.payload["state"], "open");
    assert_eq!(st.payload["running"], false);
    assert_eq!(st.payload["current_op"], Value::Null);
    assert_eq!(st.payload["executed"], 0);
    assert_eq!(st.payload["total"], 0);
    assert_eq!(st.payload["step_count"], 2);
    assert_eq!(st.payload["ok_count"], 2);
    assert_eq!(st.payload["failed_count"], 0);
    assert_eq!(st.payload["last_run"]["ok"], true);
    assert_eq!(st.payload["last_run"]["executed"], 2);
    assert_eq!(st.payload["history"].as_array().unwrap().len(), 2);
}

#[test]
fn close_cancels_a_running_plan_promptly() {
    let mut c = Client::new();
    let id = c.start("cancel-me");
    let plan = json!([{"op": "sleep", "ms": 20000}, {"op": "sleep", "ms": 20000}]);
    let r = c.call("vd_task_run", json!({"task_id": id, "plan": plan, "wait": false}));
    assert_eq!(r.payload["running"], true);

    let w = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": 100}));
    assert_eq!(w.payload["timed_out"], true);
    assert_eq!(w.payload["current_op"], "sleep");

    let t0 = Instant::now();
    let closed = c.call("vd_task_close", json!({"task_id": id}));
    let took = t0.elapsed();
    assert!(!closed.is_error, "{:?}", closed.payload);
    assert_eq!(closed.payload["ok"], true);
    assert_eq!(closed.payload["cancelled_run"], true);
    let steps = closed.payload["steps"].as_u64().unwrap();
    assert!((1..=2).contains(&steps), "unexpected recorded steps: {steps}");
    assert!(took < Duration::from_millis(1500), "close did not cancel the sleep promptly: {took:?}");

    let all = c.call("vd_task_status", json!({}));
    assert_eq!(all.payload["tasks"].as_array().unwrap().len(), 0);
    let after = c.call("vd_task_wait", json!({"task_id": id}));
    assert!(after.is_error);
    assert!(after.text().contains("unknown task"), "{}", after.text());
}

#[test]
fn sync_run_failures_and_idle_wait_semantics() {
    let mut c = Client::new();
    let id = c.start("sync");

    // Never ran a plan yet: wait answers immediately with ran:false.
    let w = c.call("vd_task_wait", json!({"task_id": id}));
    assert!(!w.is_error, "{:?}", w.payload);
    assert_eq!(w.payload["ran"], false);
    assert_eq!(w.payload["running"], false);
    assert_eq!(w.payload["state"], "open");

    // Default (synchronous) run keeps the Alpha 4 response shape.
    let r = c.call("vd_task_run", json!({"task_id": id, "plan": [{"op": "sleep", "ms": 20}, {"op": "sleep", "ms": 10}]}));
    assert!(!r.is_error, "{:?}", r.payload);
    assert_eq!(r.payload["ok"], true);
    assert_eq!(r.payload["executed"], 2);
    assert_eq!(r.payload["total"], 2);
    assert_eq!(r.payload["steps"].as_array().unwrap().len(), 2);
    assert_eq!(r.payload["state"], "open");

    // The finished synchronous run is visible to an idle wait.
    let w = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": 5000}));
    assert!(!w.is_error, "{:?}", w.payload);
    assert_eq!(w.payload["ran"], true);
    assert_eq!(w.payload["ok"], true);
    assert_eq!(w.payload["timed_out"], false);
    assert_eq!(w.payload["executed"], 2);
    assert_eq!(w.payload["steps"].as_array().unwrap().len(), 2);

    // Background plan with continue_on_error: the failure is reported as a
    // tool error by vd_task_wait, and the following step still ran.
    let r2 = c.call(
        "vd_task_run",
        json!({"task_id": id, "wait": false, "continue_on_error": true, "plan": [{"op": "nope"}, {"op": "sleep", "ms": 10}]}),
    );
    assert_eq!(r2.payload["accepted"], true, "{:?}", r2.payload);
    let w2 = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": 5000}));
    assert!(w2.is_error, "{:?}", w2.payload);
    assert_eq!(w2.payload["ok"], false);
    assert_eq!(w2.payload["executed"], 2);
    assert_eq!(w2.payload["steps"][0]["ok"], false);
    assert_eq!(w2.payload["steps"][1]["ok"], true);
    assert_eq!(w2.payload["failed_count"], Value::Null, "summary has no failed_count");
    let st = c.call("vd_task_status", json!({"task_id": id}));
    assert_eq!(st.payload["failed_count"], 1);
    assert_eq!(st.payload["ok_count"], 3); // 2 from the sync run + 1 sleep from the background run
}

#[test]
fn argument_errors_for_wait_are_tool_errors() {
    let mut c = Client::new();
    let id = c.start("args");
    let missing = c.call("vd_task_wait", json!({}));
    assert!(missing.is_error);
    assert!(missing.text().contains("task_id"), "{}", missing.text());
    let negative = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": -1}));
    assert!(negative.is_error);
    assert!(negative.text().contains("timeout_ms"), "{}", negative.text());
    let bad_type = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": "soon"}));
    assert!(bad_type.is_error);
    let unknown = c.call("vd_task_wait", json!({"task_id": "task-404"}));
    assert!(unknown.is_error);
    assert!(unknown.text().contains("unknown task"), "{}", unknown.text());
    // zero is a valid "poll once" timeout
    let zero = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": 0}));
    assert!(!zero.is_error, "{:?}", zero.payload);
    assert_eq!(zero.payload["ran"], false);
}

#[test]
fn tasks_are_independent_and_closing_a_task_releases_it_and_its_child() {
    let mut c = Client::new();
    let ta = c.start("independent-a");
    let tb = c.start("independent-b");

    let da = c.call("vd_task_status", json!({"task_id": ta})).payload["desktop"]
        .as_str()
        .unwrap()
        .to_string();
    let db = c.call("vd_task_status", json!({"task_id": tb})).payload["desktop"]
        .as_str()
        .unwrap()
        .to_string();
    let pa = child_pid_of(&da);
    let pb = child_pid_of(&db);
    assert_ne!(pa, pb, "tasks must not share one control-plane child ({da} / {db})");

    // While `alpha` sleeps for a long time, `beta` runs a plan to completion.
    let ra = c.call("vd_task_run", json!({"task_id": ta, "plan": [{"op": "sleep", "ms": 400}], "wait": false}));
    assert_eq!(ra.payload["running"], true);
    let rb = c.call("vd_task_run", json!({"task_id": tb, "plan": [{"op": "sleep", "ms": 30}], "wait": false}));
    assert_eq!(rb.payload["running"], true);
    let wb = c.call("vd_task_wait", json!({"task_id": tb, "timeout_ms": 5000}));
    assert!(!wb.is_error, "{:?}", wb.payload);
    assert_eq!(wb.payload["ok"], true);
    // `alpha` is still running when `beta` finished.
    let sa = c.call("vd_task_status", json!({"task_id": ta}));
    assert_eq!(sa.payload["running"], true);

    let wa = c.call("vd_task_wait", json!({"task_id": ta, "timeout_ms": 5000}));
    assert!(!wa.is_error, "{:?}", wa.payload);

    // Closing one task drops only its state and its child.
    let closed = c.call("vd_task_close", json!({"task_id": tb}));
    assert_eq!(closed.payload["ok"], true, "{:?}", closed.payload);
    assert_eq!(closed.payload["cancelled_run"], false);
    assert!(c.call("vd_task_status", json!({"task_id": tb})).is_error);
    assert!(!c.call("vd_task_status", json!({"task_id": ta})).is_error);
    let still = c.call("vd_task_status", json!({}));
    assert_eq!(still.payload["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(still.payload["tasks"][0]["task_id"], ta.as_str());
}

#[cfg(target_os = "linux")]
#[test]
fn child_processes_live_per_task_and_exit_on_close_and_drop() {
    let mut c = Client::new();
    let ta = c.start("pids-a");
    let tb = c.start("pids-b");
    let da = c.call("vd_task_status", json!({"task_id": ta})).payload["desktop"]
        .as_str()
        .unwrap()
        .to_string();
    let db = c.call("vd_task_status", json!({"task_id": tb})).payload["desktop"]
        .as_str()
        .unwrap()
        .to_string();
    let pa = child_pid_of(&da);
    let pb = child_pid_of(&db);
    assert_ne!(pa, pb);
    assert!(pid_alive(pa) && pid_alive(pb), "inner children should be running: {pa}, {pb}");

    // Closing task A kills A's child while B's child keeps serving B.
    let closed = c.call("vd_task_close", json!({"task_id": ta}));
    assert_eq!(closed.payload["ok"], true, "{:?}", closed.payload);
    assert!(wait_dead(pa, Duration::from_secs(3)), "child {pa} still alive after vd_task_close");
    assert!(pid_alive(pb), "closing task A must not affect task B's child {pb}");
    assert_eq!(c.call("vd_task_status", json!({"task_id": tb})).payload["state"], "open");

    // Dropping the harness (stdio EOF / HTTP DELETE) closes B's desktop and
    // kills its child too.
    drop(c);
    assert!(wait_dead(pb, Duration::from_secs(3)), "child {pb} still alive after harness drop");
}

#[cfg(target_os = "linux")]
#[test]
fn dropping_the_harness_mid_plan_cancels_the_worker_and_kills_the_child() {
    let mut c = Client::new();
    let ta = c.start("drop-a");
    let desktop = c.call("vd_task_status", json!({"task_id": ta})).payload["desktop"]
        .as_str()
        .unwrap()
        .to_string();
    let pa = child_pid_of(&desktop);
    let r = c.call("vd_task_run", json!({"task_id": ta, "plan": [{"op": "sleep", "ms": 20000}], "wait": false}));
    assert_eq!(r.payload["running"], true);
    let started = Instant::now();
    drop(c);
    assert!(wait_dead(pa, Duration::from_secs(5)), "child {pa} still alive after harness drop");
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "drop waited too long for the background plan: {:?}",
        started.elapsed()
    );
}

// ---------------------------------------------------------------------------
// Alpha 14: concurrency cap, rename, list last_run / failed_step
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
#[test]
fn concurrency_cap_rejects_runs_beyond_max_running_and_recovers() {
    let mut c = Client::with_max(2);
    let t0 = c.start("cap-0");
    let t1 = c.start("cap-1");
    let t2 = c.start("cap-2");

    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["max_running"], 2, "{:?}", st.payload);
    assert_eq!(st.payload["running_count"], 0, "{:?}", st.payload);

    // t0 finishes first (1.2 s) while t1 keeps running (6 s), so the slot
    // counts below stay deterministic even on a loaded test machine.
    let run_short = json!([{"op": "sleep", "ms": 1200}]);
    let run_long = json!([{"op": "sleep", "ms": 6000}]);
    let r0 = c.call("vd_task_run", json!({"task_id": t0, "plan": run_short, "wait": false}));
    assert_eq!(r0.payload["accepted"], true, "{:?}", r0.payload);
    let r1 = c.call("vd_task_run", json!({"task_id": t1, "plan": run_long, "wait": false}));
    assert_eq!(r1.payload["accepted"], true, "{:?}", r1.payload);

    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["max_running"], 2);
    assert_eq!(st.payload["running_count"], 2, "{:?}", st.payload);

    // Third plan (background or sync) is rejected while two are running.
    let r2 = c.call("vd_task_run", json!({"task_id": t2, "plan": [{"op": "sleep", "ms": 10}], "wait": false}));
    assert!(r2.is_error, "{:?}", r2.payload);
    let text = r2.text();
    assert!(text.contains("concurrency limit reached"), "{text}");
    assert!(text.contains("max_running 2"), "{text}");
    assert!(text.contains("2 plan(s) already running"), "{text}");
    // The rejected task did not start: still idle with no last_run.
    let s2 = c.call("vd_task_status", json!({"task_id": t2}));
    assert_eq!(s2.payload["running"], false);
    assert_eq!(s2.payload["last_run"], Value::Null);
    let sync = c.call("vd_task_run", json!({"task_id": t2, "plan": [{"op": "sleep", "ms": 10}]}));
    assert!(sync.is_error, "{:?}", sync.payload);
    assert!(sync.text().contains("concurrency limit reached"), "{}", sync.text());

    // One finishes → a slot frees up.
    let w0 = c.call("vd_task_wait", json!({"task_id": t0, "timeout_ms": 5000}));
    assert!(!w0.is_error, "{:?}", w0.payload);
    assert_eq!(w0.payload["ok"], true);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["running_count"], 1, "{:?}", st.payload);
    let r2 = c.call("vd_task_run", json!({"task_id": t2, "plan": [{"op": "sleep", "ms": 10}], "wait": false}));
    assert!(!r2.is_error, "{:?}", r2.payload);
    assert_eq!(r2.payload["accepted"], true);
    let w2 = c.call("vd_task_wait", json!({"task_id": t2, "timeout_ms": 5000}));
    assert!(!w2.is_error, "{:?}", w2.payload);
    let w1 = c.call("vd_task_wait", json!({"task_id": t1, "timeout_ms": 5000}));
    assert!(!w1.is_error, "{:?}", w1.payload);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["running_count"], 0);
}

#[cfg(target_os = "linux")]
#[test]
fn rename_updates_the_label_even_while_a_plan_is_running() {
    let mut c = Client::new();
    let id = c.start("old name");
    let r = c.call("vd_task_run", json!({"task_id": id, "plan": [{"op": "sleep", "ms": 250}], "wait": false}));
    assert_eq!(r.payload["running"], true);

    let ren = c.call("vd_task_rename", json!({"task_id": id, "goal": "  新名字 — 阶段二  "}));
    assert!(!ren.is_error, "{:?}", ren.payload);
    assert_eq!(ren.payload["ok"], true);
    assert_eq!(ren.payload["task_id"], id.as_str());
    assert_eq!(ren.payload["goal"], "新名字 — 阶段二");

    let detail = c.call("vd_task_status", json!({"task_id": id}));
    assert_eq!(detail.payload["goal"], "新名字 — 阶段二");
    assert_eq!(detail.payload["running"], true);
    let list = c.call("vd_task_status", json!({}));
    assert_eq!(list.payload["tasks"][0]["goal"], "新名字 — 阶段二");

    // Validation.
    let empty = c.call("vd_task_rename", json!({"task_id": id, "goal": "   "}));
    assert!(empty.is_error);
    assert!(empty.text().contains("must not be empty"), "{}", empty.text());
    let long = "字".repeat(201);
    let too_long = c.call("vd_task_rename", json!({"task_id": id, "goal": long}));
    assert!(too_long.is_error);
    assert!(too_long.text().contains("too long"), "{}", too_long.text());
    let unknown = c.call("vd_task_rename", json!({"task_id": "task-404", "goal": "x"}));
    assert!(unknown.is_error);
    assert!(unknown.text().contains("unknown task"), "{}", unknown.text());
    // The rejected renames left the label alone.
    assert_eq!(c.call("vd_task_status", json!({"task_id": id})).payload["goal"], "新名字 — 阶段二");

    let w = c.call("vd_task_wait", json!({"task_id": id, "timeout_ms": 5000}));
    assert!(!w.is_error, "{:?}", w.payload);
    assert_eq!(w.payload["ok"], true);
}

#[cfg(target_os = "linux")]
#[test]
fn status_list_exposes_last_run_and_failed_step() {
    let mut c = Client::new();
    let a = c.start("fails in background");
    let b = c.start("fails synchronously");
    let bad_plan = json!([{"op": "sleep", "ms": 5}, {"op": "bogus"}]);

    // Background failure.
    let r = c.call("vd_task_run", json!({"task_id": a, "plan": bad_plan, "wait": false}));
    assert_eq!(r.payload["accepted"], true, "{:?}", r.payload);
    let w = c.call("vd_task_wait", json!({"task_id": a, "timeout_ms": 5000}));
    assert!(w.is_error, "{:?}", w.payload);
    assert_eq!(w.payload["ok"], false);
    assert_eq!(w.payload["cancelled"], false);
    assert_eq!(w.payload["executed"], 2);
    assert_eq!(w.payload["total"], 2);

    // List row carries last_run + failed_step without a detail call.
    let list = c.call("vd_task_status", json!({}));
    let rows = list.payload["tasks"].as_array().unwrap();
    let row_a = rows.iter().find(|t| t["task_id"] == a.as_str()).unwrap();
    assert_eq!(row_a["running"], false);
    assert_eq!(row_a["last_run"]["ok"], false, "{row_a}");
    assert_eq!(row_a["last_run"]["cancelled"], false);
    assert_eq!(row_a["last_run"]["executed"], 2);
    assert_eq!(row_a["last_run"]["total"], 2);
    assert_eq!(row_a["last_run"]["failed_step"]["index"], 1, "{row_a}");
    assert_eq!(row_a["last_run"]["failed_step"]["op"], "bogus");
    let row_b = rows.iter().find(|t| t["task_id"] == b.as_str()).unwrap();
    assert_eq!(row_b["last_run"], Value::Null, "{row_b}");

    // Single-task status carries the same failed_step in last_run.
    let detail = c.call("vd_task_status", json!({"task_id": a}));
    assert_eq!(detail.payload["last_run"]["failed_step"]["index"], 1);
    assert_eq!(detail.payload["last_run"]["failed_step"]["op"], "bogus");

    // Synchronous failure is recorded the same way.
    let sync = c.call("vd_task_run", json!({"task_id": b, "plan": bad_plan}));
    assert!(sync.is_error, "{:?}", sync.payload);
    let list = c.call("vd_task_status", json!({}));
    let rows = list.payload["tasks"].as_array().unwrap();
    let row_b = rows.iter().find(|t| t["task_id"] == b.as_str()).unwrap();
    assert_eq!(row_b["last_run"]["ok"], false, "{row_b}");
    assert_eq!(row_b["last_run"]["failed_step"]["index"], 1, "{row_b}");
    assert_eq!(row_b["last_run"]["failed_step"]["op"], "bogus", "{row_b}");
    let err = row_b["last_run"]["failed_step"]["error"].as_str().unwrap_or("");
    assert!(err.contains("unknown step op"), "failed_step.error missing: {row_b}");
    assert!(row_a["last_run"]["failed_step"]["error"].as_str().unwrap_or("").contains("unknown step op"), "{row_a}");

    // A later successful run clears failed_step / ok becomes true.
    let ok = c.call("vd_task_run", json!({"task_id": a, "plan": [{"op": "sleep", "ms": 5}]}));
    assert!(!ok.is_error, "{:?}", ok.payload);
    let list = c.call("vd_task_status", json!({}));
    let rows = list.payload["tasks"].as_array().unwrap();
    let row_a = rows.iter().find(|t| t["task_id"] == a.as_str()).unwrap();
    assert_eq!(row_a["last_run"]["ok"], true, "{row_a}");
    assert_eq!(row_a["last_run"]["failed_step"], Value::Null, "{row_a}");
    assert_eq!(row_a["last_run"]["executed"], 1);
    assert_eq!(row_a["last_run"]["total"], 1);
}

#[cfg(target_os = "linux")]
#[test]
fn set_max_running_changes_the_cap_at_runtime() {
    let mut c = Client::with_max(1);
    let a = c.start("cap-a");
    let b = c.start("cap-b");
    // Long enough that both plans are still running after several status / set_max_running
    // round trips even on a slow machine (1500 ms flaked under load).
    let long = json!([{"op": "sleep", "ms": 4000}]);

    // Invalid values are tool errors and leave the cap unchanged.
    for bad in [json!(0), json!(17), json!(-3), json!("2"), json!(2.5), json!(null)] {
        let r = c.call("vd_task_set_max_running", json!({ "max_running": bad }));
        assert!(r.is_error, "bad={bad} → {:?}", r.payload);
    }
    let missing = c.call("vd_task_set_max_running", json!({}));
    assert!(missing.is_error, "{:?}", missing.payload);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["max_running"], 1);

    // A runs; B is rejected at 1/1.
    let ra = c.call("vd_task_run", json!({"task_id": a, "plan": long, "wait": false}));
    assert_eq!(ra.payload["accepted"], true, "{:?}", ra.payload);
    let rb = c.call("vd_task_run", json!({"task_id": b, "plan": [{"op": "sleep", "ms": 5}], "wait": false}));
    assert!(rb.is_error && rb.text().contains("max_running 1"), "{}", rb.text());

    // Raise the cap while A is still running → B is accepted at 2/2.
    let up = c.call("vd_task_set_max_running", json!({ "max_running": 2 }));
    assert!(!up.is_error, "{:?}", up.payload);
    assert_eq!(up.payload["ok"], true);
    assert_eq!(up.payload["previous"], 1);
    assert_eq!(up.payload["max_running"], 2);
    assert_eq!(up.payload["running_count"], 1);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["max_running"], 2, "{:?}", st.payload);
    assert_eq!(st.payload["running_count"], 1, "{:?}", st.payload);
    let rb = c.call("vd_task_run", json!({"task_id": b, "plan": long, "wait": false}));
    assert_eq!(rb.payload["accepted"], true, "{:?}", rb.payload);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["running_count"], 2, "{:?}", st.payload);

    // Lower the cap while 2 are running: allowed, but a third run stays blocked.
    let d = c.start("cap-c");
    let down = c.call("vd_task_set_max_running", json!({ "max_running": 1 }));
    assert!(!down.is_error, "{:?}", down.payload);
    assert_eq!(down.payload["max_running"], 1);
    assert_eq!(down.payload["running_count"], 2);
    let rd = c.call("vd_task_run", json!({"task_id": d, "plan": [{"op": "sleep", "ms": 5}], "wait": false}));
    assert!(rd.is_error && rd.text().contains("max_running 1"), "{}", rd.text());

    // All running plans finish; afterwards the lowered cap is what applies.
    let wa = c.call("vd_task_wait", json!({"task_id": a, "timeout_ms": 15000}));
    assert!(!wa.is_error, "{:?}", wa.payload);
    let wb = c.call("vd_task_wait", json!({"task_id": b, "timeout_ms": 15000}));
    assert!(!wb.is_error, "{:?}", wb.payload);
    let st = c.call("vd_task_status", json!({}));
    assert_eq!(st.payload["running_count"], 0, "{:?}", st.payload);
    assert_eq!(st.payload["max_running"], 1, "{:?}", st.payload);
    // 16 is the upper bound and is accepted.
    let max = c.call("vd_task_set_max_running", json!({ "max_running": 16 }));
    assert!(!max.is_error, "{:?}", max.payload);
    assert_eq!(max.payload["max_running"], 16);
}
