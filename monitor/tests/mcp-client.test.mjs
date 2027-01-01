// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const here = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.join(here, "fixtures", "fake-mcp.cjs");
const { McpStdioClient, resolveServerPath, resolveHarnessPath, normalizeToolResult, DEFAULT_PROTOCOL, MAX_STDIO_LINE_BYTES } = require("../electron/mcp-client.cjs");

// ── normalizeToolResult ──────────────────────────────────────────────

test("normalizeToolResult parses a JSON text block", () => {
  const out = normalizeToolResult({ content: [{ type: "text", text: '{"ok":true,"count":3}' }] });
  assert.deepEqual(out.data, { ok: true, count: 3 });
  assert.equal(out.image, null);
});

test("normalizeToolResult keeps plain text as a string", () => {
  const out = normalizeToolResult({ content: [{ type: "text", text: "hello" }] });
  assert.equal(out.data, "hello");
});

test("normalizeToolResult turns an image block into a data URL (default mime png)", () => {
  const out = normalizeToolResult({
    content: [
      { type: "text", text: '{"ok":true}' },
      { type: "image", data: "QUJD", mimeType: "image/png" },
    ],
  });
  assert.equal(out.image, "data:image/png;base64,QUJD");
  assert.deepEqual(out.data, { ok: true });

  const noMime = normalizeToolResult({ content: [{ type: "image", data: "QQ==" }] });
  assert.equal(noMime.image, "data:image/png;base64,QQ==");
  assert.equal(noMime.data, null);
});

test("normalizeToolResult throws a toolError carrying the server message", () => {
  assert.throws(
    () => normalizeToolResult({ isError: true, content: [{ type: "text", text: "窗口句柄不在受管桌面中" }] }),
    (err) => err.toolError === true && err.message === "窗口句柄不在受管桌面中",
  );
});

test("normalizeToolResult rejects empty results", () => {
  assert.throws(() => normalizeToolResult(null), /empty tool result/);
  const empty = normalizeToolResult({ content: [] });
  assert.equal(empty.data, null);
  assert.equal(empty.image, null);
});

// ── resolveServerPath ────────────────────────────────────────────────

function tempRoot(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vdmcp-monitor-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function touch(file) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, "");
}

test("resolveServerPath prefers $VDMCP_MCP_SERVER over repo builds", (t) => {
  const root = tempRoot(t);
  const envExe = path.join(root, "custom", "vdmcp-mcp");
  const releaseExe = path.join(root, "repo", "target", "release", "vdmcp-mcp");
  touch(envExe);
  touch(releaseExe);
  const found = resolveServerPath({ env: { VDMCP_MCP_SERVER: envExe }, platform: "linux", repoRoot: path.join(root, "repo") });
  assert.equal(found, envExe);
});

test("resolveServerPath falls back release → debug → null and uses .exe on win32", (t) => {
  const root = tempRoot(t);
  const repo = path.join(root, "repo");
  const releaseWin = path.join(repo, "target", "release", "vdmcp-mcp.exe");
  const debugWin = path.join(repo, "target", "debug", "vdmcp-mcp.exe");

  assert.equal(resolveServerPath({ env: {}, platform: "win32", repoRoot: repo }), null);

  touch(debugWin);
  assert.equal(resolveServerPath({ env: {}, platform: "win32", repoRoot: repo }), debugWin);

  touch(releaseWin);
  assert.equal(resolveServerPath({ env: {}, platform: "win32", repoRoot: repo }), releaseWin);

  // Pointing at a missing candidate is ignored.
  assert.equal(resolveServerPath({ env: { VDMCP_MCP_SERVER: path.join(root, "nope.exe") }, platform: "win32", repoRoot: repo }), releaseWin);
});

test("resolveServerPath prefers packaged resources/bin over repo builds but not the env override", (t) => {
  const root = tempRoot(t);
  const resources = path.join(root, "resources");
  const repo = path.join(root, "repo");
  const packaged = path.join(resources, "bin", "vdmcp-mcp.exe");
  const repoRelease = path.join(repo, "target", "release", "vdmcp-mcp.exe");
  const envExe = path.join(root, "custom", "vdmcp-mcp.exe");

  assert.equal(resolveServerPath({ env: {}, platform: "win32", repoRoot: repo, resourcesDir: resources }), null);

  touch(repoRelease);
  assert.equal(
    resolveServerPath({ env: {}, platform: "win32", repoRoot: repo, resourcesDir: resources }),
    repoRelease,
  );

  touch(packaged);
  assert.equal(
    resolveServerPath({ env: {}, platform: "win32", repoRoot: repo, resourcesDir: resources }),
    packaged,
  );

  touch(envExe);
  assert.equal(
    resolveServerPath({ env: { VDMCP_MCP_SERVER: envExe }, platform: "win32", repoRoot: repo, resourcesDir: resources }),
    envExe,
  );
});

test("resolveHarnessPath finds the harness in packaged resources", (t) => {
  const root = tempRoot(t);
  const resources = path.join(root, "resources");
  const packaged = path.join(resources, "bin", "vdmcp-harness");
  touch(packaged);
  assert.equal(resolveHarnessPath({ env: {}, platform: "linux", resourcesDir: resources }), packaged);
});

test("resolveHarnessPath mirrors the server lookup with its own env override", (t) => {
  const root = tempRoot(t);
  const repo = path.join(root, "repo");
  const envExe = path.join(root, "custom", "vdmcp-harness.exe");
  touch(path.join(repo, "target", "debug", "vdmcp-harness.exe"));
  assert.equal(
    resolveHarnessPath({ env: {}, platform: "win32", repoRoot: repo }),
    path.join(repo, "target", "debug", "vdmcp-harness.exe"),
  );
  touch(envExe);
  assert.equal(resolveHarnessPath({ env: { VDMCP_HARNESS_SERVER: envExe }, platform: "win32", repoRoot: repo }), envExe);
  // The mcp override must not leak into the harness lookup.
  assert.equal(resolveHarnessPath({ env: { VDMCP_MCP_SERVER: envExe }, platform: "win32", repoRoot: repo }), path.join(repo, "target", "debug", "vdmcp-harness.exe"));
});

test("client accepts a second server identity (vdmcp-harness) and rejects a mismatched one", async (t) => {
  const harness = new McpStdioClient(process.execPath, [FIXTURE], {
    timeoutMs: 2000,
    expectedServer: "vdmcp-harness",
    env: { FAKE_MCP_NAME: "vdmcp-harness" },
  });
  t.after(() => harness.stop());
  const init = await harness.ensure();
  assert.equal(init.name, "vdmcp-harness");
  const echo = await harness.callTool("vd_echo", { from: "harness" });
  assert.equal(echo.data.ok, true);

  // A default client (expecting vdmcp-mcp) must refuse the harness identity and kill the child.
  const wrong = new McpStdioClient(process.execPath, [FIXTURE], {
    timeoutMs: 2000,
    env: { FAKE_MCP_NAME: "vdmcp-harness" },
  });
  await assert.rejects(wrong.ensure(), /意外的内部 MCP 服务器/);
  assert.equal(wrong.running, false);

  const badHarness = new McpStdioClient(process.execPath, [FIXTURE], {
    timeoutMs: 2000,
    expectedServer: "vdmcp-harness",
    label: "vdmcp-harness",
  });
  t.after(() => badHarness.stop());
  await assert.rejects(badHarness.callTool("vd_echo"), /意外的内部 MCP 服务器/);
});

// ── McpStdioClient (against the fixture server) ──────────────────────

function makeClient(extra = {}) {
  return new McpStdioClient(process.execPath, [FIXTURE], { timeoutMs: 2000, ...extra });
}

test("client handshakes once, then routes tools/call results (data + image)", async (t) => {
  const client = makeClient();
  t.after(() => client.stop());

  const first = await client.callTool("vd_echo", { a: 1 });
  assert.deepEqual(first.data, { ok: true, echo: { a: 1 }, calls: 1 });
  assert.equal(client.running, true);
  assert.equal(client.serverInfo.name, "vdmcp-mcp");
  assert.equal(DEFAULT_PROTOCOL, "2025-06-18");

  const second = await client.callTool("vd_echo", { b: 2 });
  assert.equal(second.data.calls, 2, "same server process is reused, so the counter keeps incrementing");
  assert.deepEqual(second.data.echo, { b: 2 });

  const shot = await client.callTool("vd_shot");
  assert.deepEqual(shot.data, { ok: true, width: 4, height: 2 });
  assert.equal(shot.image, "data:image/png;base64," + Buffer.from("PNGDATA").toString("base64"));

  const plain = await client.callTool("vd_text");
  assert.equal(plain.data, "plain text answer");
});

test("client surfaces isError tool results and JSON-RPC errors as rejected promises", async (t) => {
  const client = makeClient();
  t.after(() => client.stop());

  await assert.rejects(client.callTool("vd_err"), (err) => err.toolError === true && /受管桌面/.test(err.message));
  await assert.rejects(client.callTool("vd_rpc_err"), /tools\/call 失败（-32602）：Invalid params/);

  // The client stays usable after an error result.
  const ok = await client.callTool("vd_echo", {});
  assert.equal(ok.data.ok, true);
});

test("client times out a hung request and keeps serving later calls", async (t) => {
  const client = makeClient({ timeoutMs: 600 });
  t.after(() => client.stop());
  await client.ensure();
  await assert.rejects(client.callTool("vd_hang"), /超时（600 ms）/);

  const r = await client.callTool("vd_echo", {});
  assert.equal(r.data.ok, true);
});

test("client rejects pending calls when the server dies and restarts on the next call", async (t) => {
  const client = makeClient();
  t.after(() => client.stop());
  await client.ensure();

  await assert.rejects(client.callTool("vd_die"), /vdmcp-mcp 已退出（code=3/);
  assert.equal(client.running, false);
  assert.equal(client.serverInfo, null);

  const again = await client.callTool("vd_echo", { recovered: true });
  assert.equal(again.data.calls, 1, "restarted server = fresh counter");
  assert.deepEqual(again.data.echo, { recovered: true });
});

test("client fails cleanly when the command does not exist", async () => {
  const client = new McpStdioClient("/nonexistent/vdmcp-mcp-binary", [], { timeoutMs: 800 });
  await assert.rejects(client.callTool("vd_echo"), /无法启动 vdmcp-mcp|vdmcp-mcp 已退出/);
  assert.equal(client.running, false);
});

test("client.stop() kills the server and rejects in-flight calls", async (t) => {
  const client = makeClient();
  t.after(() => client.stop());
  await client.ensure();
  const pending = client.callTool("vd_hang");
  client.stop();
  await assert.rejects(pending, /已停止|未运行/);
  assert.equal(client.running, false);
});
test("stdio client aborts and rejects pending work when a child emits an oversized line", async (t) => {
  assert.ok(MAX_STDIO_LINE_BYTES >= 8 * 1024 * 1024, "screenshots must still fit in one line");
  const client = makeClient({ timeoutMs: 5000 });
  t.after(() => client.stop());
  await assert.rejects(client.callTool("vd_flood_line"), /超过上限.*已终止子进程/);
  assert.equal(client.running, false);
  assert.equal(client.serverInfo, null);
  // The aborted child is gone; the next call starts a fresh one.
  const ok = await client.callTool("vd_echo", { after: "abort" });
  assert.equal(ok.data.ok, true);
  assert.equal(ok.data.echo.after, "abort");
});
