#!/usr/bin/env node
// SPDX-License-Identifier: AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 18 E2E: verifies the harness `GET /mcp` SSE stream against a real
// `vdmcp-harness --http 127.0.0.1:0` process.
//
//   node scripts/verify-harness-sse.mjs --harness <path/to/vdmcp-harness[.exe]>
//        [--tasks] [--out <summary.json>]
//
// Always checks: initialize → GET SSE (`: connected`) → `vd_task_set_max_running`
// pushes `notifications/vdmcp/cap` on the stream → a second concurrent GET is
// 409 → DELETE closes the stream (EOF) with 204.
//
// With `--tasks` (needs the Windows desktop host + sibling vdmcp-mcp) it also
// drives a real task: vd_task_start → started, vd_task_run {wait:false}
// (sleep + sleep) → running → progress ×2 → finished, vd_task_rename → renamed,
// vd_task_close → closed, and a final cap push proves the stream is still open.

import { spawn } from "node:child_process";
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname } from "node:path";

function parseArgs(argv) {
  const out = { harness: null, tasks: false, out: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--harness") out.harness = argv[++i];
    else if (a === "--tasks") out.tasks = true;
    else if (a === "--out") out.out = argv[++i];
    else if (a === "--help" || a === "-h") {
      console.log("usage: verify-harness-sse.mjs --harness <path> [--tasks] [--out <json>]");
      process.exit(0);
    } else {
      console.error(`unknown argument: ${a}`);
      process.exit(2);
    }
  }
  if (!out.harness) {
    console.error("--harness <path> is required");
    process.exit(2);
  }
  return out;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitFor(predicate, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() >= deadline) throw new Error(`timeout waiting for ${label}`);
    await sleep(25);
  }
}

function assert(cond, msg) {
  if (!cond) throw new Error(`assertion failed: ${msg}`);
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const child = spawn(args.harness, ["--http", "127.0.0.1:0", "--no-private-desktop"], {
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });

  let stderr = "";
  let baseUrl = null;
  const started = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`harness did not print its HTTP address. stderr:\n${stderr}`)), 15000);
    const onData = (chunk) => {
      stderr += chunk.toString("utf8");
      const m = stderr.match(/Streamable HTTP listening on (http:\/\/127\.0\.0\.1:\d+)\/mcp/);
      if (m) {
        clearTimeout(timer);
        baseUrl = `${m[1]}/mcp`;
        resolve();
      }
    };
    child.stderr.on("data", onData);
    child.stdout.on("data", (c) => { stderr += c.toString("utf8"); });
    child.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`harness exited early with code ${code}. stderr:\n${stderr}`));
    });
    child.once("error", (e) => {
      clearTimeout(timer);
      reject(e);
    });
  });

  const frames = []; // every SSE event parsed: { method, params, raw }
  let rawSse = "";
  let sseDone = false;
  const controller = new AbortController();

  async function rpc(sid, id, method, params) {
    const res = await fetch(baseUrl, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json, text/event-stream",
        ...(sid ? { "Mcp-Session-Id": sid } : {}),
      },
      body: JSON.stringify({ jsonrpc: "2.0", id, method, params }),
    });
    const text = await res.text();
    if (!res.ok) throw new Error(`POST ${method} → HTTP ${res.status}: ${text}`);
    return { status: res.status, headers: res.headers, json: text ? JSON.parse(text) : null };
  }

  async function callTool(sid, id, name, toolArgs) {
    const r = await rpc(sid, id, "tools/call", { name, arguments: toolArgs });
    assert(r.status === 200, `${name} HTTP 200 (got ${r.status})`);
    assert(r.json.result && r.json.result.isError === false, `${name} isError=false: ${JSON.stringify(r.json)}`);
    return JSON.parse(r.json.result.content[0].text);
  }

  function waitEvent(pred, timeoutMs, label) {
    return waitFor(() => frames.find(pred), timeoutMs, label);
  }

  let checks = {};
  let version = null;
  let sessionId = null;
  let taskId = null;
  let error = null;
  try {
    await started;
    const init = await rpc(null, 1, "initialize", {
      protocolVersion: "2025-06-18",
      capabilities: {},
      clientInfo: { name: "vdmcp-alpha18-sse-e2e", version: "1.0" },
    });
    assert(init.status === 200, "initialize HTTP 200");
    sessionId = init.headers.get("mcp-session-id");
    assert(/^[0-9a-f]{32}$/.test(sessionId || ""), "Mcp-Session-Id is 32 hex chars");
    version = init.json.result.serverInfo.version;
    await rpc(sessionId, 2, "notifications/initialized", undefined);

    // Open the SSE stream (GET /mcp) and pump it in the background.
    const sseRes = await fetch(baseUrl, {
      method: "GET",
      headers: { Accept: "text/event-stream", "Mcp-Session-Id": sessionId },
      signal: controller.signal,
    });
    assert(sseRes.status === 200, `GET /mcp SSE HTTP 200 (got ${sseRes.status})`);
    assert((sseRes.headers.get("content-type") || "").startsWith("text/event-stream"), "SSE content-type");
    (async () => {
      const reader = sseRes.body.getReader();
      const decoder = new TextDecoder();
      let pending = "";
      try {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          const chunk = decoder.decode(value, { stream: true });
          rawSse += chunk;
          pending += chunk;
          let idx;
          while ((idx = pending.indexOf("\n\n")) >= 0) {
            const block = pending.slice(0, idx);
            pending = pending.slice(idx + 2);
            let event = "message";
            const data = [];
            for (const line of block.split("\n")) {
              if (line.startsWith(":")) continue;
              if (line.startsWith("event:")) event = line.slice(6).trim();
              else if (line.startsWith("data:")) data.push(line.slice(5).replace(/^ /, ""));
            }
            if (data.length) {
              const parsed = JSON.parse(data.join("\n"));
              frames.push({ event, raw: block, ...parsed });
            }
          }
        }
      } catch (e) {
        if (e.name !== "AbortError") error = error || `SSE reader: ${e.message}`;
      } finally {
        sseDone = true;
      }
    })();
    await waitFor(() => rawSse.includes(": connected"), 5000, "`: connected` comment");
    checks.connected = true;

    // A concurrent second GET on the same session is 409 Conflict.
    const second = await fetch(baseUrl, {
      method: "GET",
      headers: { Accept: "text/event-stream", "Mcp-Session-Id": sessionId },
    });
    assert(second.status === 409, `second GET is 409 (got ${second.status})`);
    checks.secondGet409 = true;

    // set_max_running pushes notifications/vdmcp/cap on the open stream.
    const cap = await callTool(sessionId, 3, "vd_task_set_max_running", { max_running: 1 });
    assert(cap.ok === true && cap.max_running === 1, "set_max_running ok");
    const capEvt = await waitEvent(
      (f) => f.method === "notifications/vdmcp/cap" && f.params && f.params.max_running === 1,
      5000,
      "notifications/vdmcp/cap (max_running=1)",
    );
    assert(capEvt.params.running_count === 0, "cap running_count=0");
    checks.cap = capEvt.params;

    if (args.tasks) {
      const startedTask = await callTool(sessionId, 4, "vd_task_start", { goal: "Alpha18 SSE 验证" });
      assert(startedTask.ok === true && startedTask.task_id, "vd_task_start ok");
      taskId = startedTask.task_id;
      const evStarted = await waitEvent(
        (f) => f.method === "notifications/vdmcp/task" && f.params.event === "started" && f.params.task_id === taskId,
        15000,
        "task started",
      );
      assert(evStarted.params.task && evStarted.params.task.goal === "Alpha18 SSE 验证", "started task row goal");
      checks.started = evStarted.params.task.state;

      const run = await callTool(sessionId, 5, "vd_task_run", {
        task_id: taskId,
        wait: false,
        plan: [{ op: "sleep", ms: 350 }, { op: "sleep", ms: 250 }],
      });
      assert(run.ok === true && run.accepted === true && run.running === true, "vd_task_run accepted");
      const evRunning = await waitEvent(
        (f) => f.method === "notifications/vdmcp/task" && f.params.event === "running" && f.params.task_id === taskId,
        5000,
        "task running",
      );
      assert(evRunning.params.task.running === true && evRunning.params.task.total === 2, "running row");

      await waitFor(
        () => frames.filter((f) => f.method === "notifications/vdmcp/task" && f.params.event === "progress" && f.params.task_id === taskId).length >= 2,
        15000,
        "two progress events",
      );
      const progress = frames.filter((f) => f.method === "notifications/vdmcp/task" && f.params.event === "progress" && f.params.task_id === taskId);
      assert(progress[0].params.step.index === 0 && progress[0].params.step.op === "sleep" && progress[0].params.step.ok === true, "progress step 0");
      assert(progress[1].params.step.index === 1 && progress[1].params.step.ok === true, "progress step 1");
      assert(typeof progress[0].params.step.ms === "number", "progress step ms");
      checks.progress = progress.map((f) => f.params.step);

      const evFinished = await waitEvent(
        (f) => f.method === "notifications/vdmcp/task" && f.params.event === "finished" && f.params.task_id === taskId,
        15000,
        "task finished",
      );
      const fin = evFinished.params.task;
      assert(fin.running === false && fin.last_run && fin.last_run.ok === true && fin.last_run.executed === 2 && fin.last_run.total === 2, "finished row last_run");
      checks.finished = { executed: fin.last_run.executed, total: fin.last_run.total, ok: fin.last_run.ok };

      const renamed = await callTool(sessionId, 6, "vd_task_rename", { task_id: taskId, goal: "Alpha18 SSE 重命名" });
      assert(renamed.ok === true, "vd_task_rename ok");
      const evRenamed = await waitEvent(
        (f) => f.method === "notifications/vdmcp/task" && f.params.event === "renamed" && f.params.task_id === taskId,
        5000,
        "task renamed",
      );
      assert(evRenamed.params.task.goal === "Alpha18 SSE 重命名", "renamed row goal");
      checks.renamed = evRenamed.params.task.goal;

      const closed = await callTool(sessionId, 7, "vd_task_close", { task_id: taskId });
      assert(closed.ok === true, "vd_task_close ok");
      const evClosed = await waitEvent(
        (f) => f.method === "notifications/vdmcp/task" && f.params.event === "closed" && f.params.task_id === taskId,
        10000,
        "task closed",
      );
      assert(evClosed.params.task === undefined, "closed event carries no task row");
      checks.closed = taskId;
      taskId = null;

      // The stream still works after the task lifecycle.
      const cap2 = await callTool(sessionId, 8, "vd_task_set_max_running", { max_running: 2 });
      assert(cap2.ok === true, "second set_max_running ok");
      await waitEvent(
        (f) => f.method === "notifications/vdmcp/cap" && f.params && f.params.max_running === 2,
        5000,
        "notifications/vdmcp/cap (max_running=2)",
      );
      checks.capAfterTasks = 2;
    }

    // DELETE closes the stream (EOF) and ends the session.
    const del = await fetch(baseUrl, { method: "DELETE", headers: { "Mcp-Session-Id": sessionId } });
    assert(del.status === 204, `DELETE → 204 (got ${del.status})`);
    await waitFor(() => sseDone, 5000, "SSE EOF after DELETE");
    checks.sseEofAfterDelete = true;
    sessionId = null;
  } catch (e) {
    error = e.message;
  } finally {
    controller.abort();
    if (sessionId) {
      try { await fetch(baseUrl, { method: "DELETE", headers: { "Mcp-Session-Id": sessionId } }); } catch {}
    }
    child.kill();
    await sleep(150);
    if (child.exitCode === null) child.kill("SIGKILL");
  }

  const taskEvents = frames
    .filter((f) => f.method === "notifications/vdmcp/task")
    .map((f) => ({ event: f.params.event, task_id: f.params.task_id, step: f.params.step ? f.params.step.index : undefined }));
  const summary = {
    ok: !error,
    error,
    version,
    tasksMode: args.tasks,
    checks,
    taskEvents,
    eventCount: frames.length,
    rawSsePrefix: rawSse.slice(0, 400),
  };
  if (args.out) {
    mkdirSync(dirname(args.out), { recursive: true });
    writeFileSync(args.out, JSON.stringify(summary, null, 2) + "\n", "utf8");
  }
  console.log(JSON.stringify(summary, null, 2));
  process.exit(summary.ok ? 0 : 1);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});