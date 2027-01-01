// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const here = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.join(here, "fixtures", "fake-harness-http.cjs");
const HANG_FIXTURE = path.join(here, "fixtures", "fake-harness-hang.cjs");
const { HarnessHttpClient, isLoopbackUrl, READY_RE, MAX_HTTP_RESPONSE_BYTES, MAX_SSE_BUFFER_BYTES } = require("../electron/harness-http.cjs");

function waitFor(cond, timeoutMs = 3000, stepMs = 15) {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const poll = () => {
      let ok = false;
      try {
        ok = !!cond();
      } catch (err) {
        reject(err);
        return;
      }
      if (ok) resolve();
      else if (Date.now() >= deadline) reject(new Error(`waitFor timed out after ${timeoutMs} ms`));
      else setTimeout(poll, stepMs);
    };
    poll();
  });
}

function makeClient(extra = {}) {
  return new HarnessHttpClient(process.execPath, [FIXTURE], {
    timeoutMs: 2500,
    startupTimeoutMs: 5000,
    ...extra,
  });
}

test("isLoopbackUrl accepts only http loopback origins", () => {
  assert.equal(isLoopbackUrl(new URL("http://127.0.0.1:1234/mcp")), true);
  assert.equal(isLoopbackUrl(new URL("http://localhost:1234/mcp")), true);
  assert.equal(isLoopbackUrl(new URL("http://[::1]:1234/mcp")), true);
  assert.equal(isLoopbackUrl(new URL("http://10.0.0.2:1234/mcp")), false);
  assert.equal(isLoopbackUrl(new URL("https://127.0.0.1:1234/mcp")), false);
  assert.equal(READY_RE.test("x — Streamable HTTP listening on http://127.0.0.1:4321/mcp (POST)"), true);
});

test("handshake opens a session + SSE stream, calls tools, and delivers notifications", async (t) => {
  const states = [];
  const notes = [];
  const client = makeClient({
    onState: (s) => states.push(s),
    onNotification: (method, params) => notes.push({ method, params }),
  });
  t.after(() => client.stop());

  const info = await client.ensure();
  assert.equal(info.name, "vdmcp-harness");
  assert.equal(client.sseState, "connected");
  assert.ok(client.sessionId, "session id comes from Mcp-Session-Id");
  assert.match(client.baseUrl, /^http:\/\/127\.0\.0\.1:\d+\/mcp$/);
  assert.ok(states.includes("connecting"));
  assert.ok(states.includes("connected"));

  const first = await client.callTool("fake_echo", { a: 1 });
  assert.deepEqual(first.data.echo, { a: 1 });
  assert.equal(first.data.calls, 1);
  const second = await client.callTool("fake_echo", { b: 2 });
  assert.equal(second.data.calls, 2, "same HTTP session reused");
  assert.equal(second.data.session, client.sessionId);

  const notified = await client.callTool("fake_notify", {
    method: "notifications/vdmcp/task",
    params: { event: "progress", task_id: "task-1", task: { task_id: "task-1", executed: 1, total: 3 } },
  });
  assert.equal(notified.data.delivered, true);
  await waitFor(() => notes.length === 1);
  assert.equal(notes[0].method, "notifications/vdmcp/task");
  assert.equal(notes[0].params.event, "progress");
  assert.equal(notes[0].params.task.executed, 1);

  await client.callTool("fake_notify", {
    method: "notifications/vdmcp/cap",
    params: { max_running: 2, running_count: 1 },
  });
  await waitFor(() => notes.length === 2);
  assert.equal(notes[1].method, "notifications/vdmcp/cap");
  assert.equal(notes[1].params.max_running, 2);

  // JSON-RPC errors reject, matching the stdio client.
  await assert.rejects(client.callTool("fake_error"), /tools\/call 失败（-32602）：Invalid params/);
  await assert.rejects(client.callTool("fake_missing"), (err) => err.toolError === true);
});

test("SSE drop reconnects on the same session and resumes notifications", async (t) => {
  const states = [];
  const notes = [];
  const client = makeClient({
    onState: (s) => states.push(s),
    onNotification: (method, params) => notes.push({ method, params }),
  });
  t.after(() => client.stop());

  await client.ensure();
  const sid = client.sessionId;
  assert.equal(states.filter((s) => s === "connected").length, 1);
  await client.callTool("fake_echo", {});

  const dropped = await client.callTool("fake_drop_sse", {});
  assert.equal(dropped.data.dropped, true);
  await waitFor(() => states.includes("reconnecting"));
  await waitFor(() => states.filter((s) => s === "connected").length >= 2, 4000);
  assert.equal(client.sessionId, sid, "reconnect keeps the Mcp-Session-Id (tasks survive)");
  assert.equal(client.sseState, "connected");

  await waitFor(() => notes.length === 0);
  const n = await client.callTool("fake_notify", {
    method: "notifications/vdmcp/task",
    params: { event: "finished", task_id: "task-7" },
  });
  assert.equal(n.data.delivered, true);
  await waitFor(() => notes.length === 1);
  assert.equal(notes[0].params.event, "finished");
  const again = await client.callTool("fake_echo", {});
  assert.equal(again.data.calls, 2, "same session after reconnect");
});

test("mismatched server identity is rejected and the child is killed", async () => {
  const client = makeClient({ env: { FAKE_HARNESS_NAME: "not-vdmcp-harness" } });
  await assert.rejects(client.ensure(), /意外的内部 MCP 服务器/);
  assert.equal(client.running, false);
  assert.equal(client.serverInfo, null);
});

test("server death rejects in-flight calls and the next call restarts with a fresh session", async (t) => {
  const states = [];
  const notes = [];
  const client = makeClient({
    onState: (s) => states.push(s),
    onNotification: (method, params) => notes.push({ method, params }),
  });
  t.after(() => client.stop());
  await client.ensure();
  const firstSid = client.sessionId;
  const firstPid = client.child.pid;

  await assert.rejects(client.callTool("fake_die"), /请求失败|已退出/);
  await waitFor(() => !client.running);
  assert.equal(client.serverInfo, null);
  assert.equal(client.sessionId, null);
  await waitFor(() => states.includes("down"));

  const again = await client.callTool("fake_echo", { recovered: true });
  assert.deepEqual(again.data.echo, { recovered: true });
  assert.equal(again.data.calls, 1, "fresh child + fresh session");
  assert.notEqual(client.child.pid, firstPid);
  assert.notEqual(client.sessionId, firstSid);
  assert.equal(client.sseState, "connected");

  const notified = await client.callTool("fake_notify", {
    method: "notifications/vdmcp/task",
    params: { event: "started", task_id: "task-9" },
  });
  assert.equal(notified.data.delivered, true);
  await waitFor(() => notes.length === 1);
  assert.equal(notes[0].params.event, "started");
});

test("stop rejects in-flight calls, kills the harness and leaves it restartable", async (t) => {
  const client = makeClient({ timeoutMs: 8000 });
  t.after(() => client.stop());
  await client.ensure();
  const pending = client.callTool("fake_hang");
  await waitFor(() => client.pending.size === 1);
  client.stop();
  await assert.rejects(pending, /已停止/);
  assert.equal(client.running, false);
  assert.equal(client.sseState, "down");
  assert.equal(client.sessionId, null);

  const again = await client.callTool("fake_echo", { restarted: true });
  assert.equal(again.data.calls, 1);
  assert.equal(client.sseState, "connected");
});

test("startup timeout fails cleanly when a binary never prints the ready line", async () => {
  const client = new HarnessHttpClient(process.execPath, [HANG_FIXTURE], {
    startupTimeoutMs: 350,
    timeoutMs: 500,
  });
  const started = Date.now();
  await assert.rejects(client.ensure(), /超时/);
  assert.equal(client.running, false);
  assert.ok(Date.now() - started < 2500);
});

test("oversized POST response is rejected without killing the session", async (t) => {
  assert.ok(MAX_HTTP_RESPONSE_BYTES >= 16 * 1024 * 1024);
  const client = makeClient({ timeoutMs: 5000 });
  t.after(() => client.stop());
  await client.ensure();
  const sid = client.sessionId;
  await assert.rejects(client.callTool("fake_huge_response"), /响应超过上限.*bytes/);
  const ok = await client.callTool("fake_echo", { after: "huge" });
  assert.equal(ok.data.ok, true);
  assert.equal(ok.data.session, sid, "the oversized response must not reset the session");
  assert.equal(client.sseState, "connected");
});

test("SSE parser keeps normal frames and drops an oversized unterminated buffer", () => {
  const client = makeClient();
  const pending = client._consumeSse("", 'event: message\ndata: {"jsonrpc":"2.0","method":"x"}\n\n');
  assert.ok(pending.length <= 6, "a complete frame leaves no residue");
  assert.equal(client._consumeSse("", "x".repeat(MAX_SSE_BUFFER_BYTES + 1)), "");
  assert.equal(client._consumeSse("", "partial"), "partial");
});
