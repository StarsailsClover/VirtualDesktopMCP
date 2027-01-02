// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 27: unit tests for scripts/verify-packaged-e2e.mjs using synthetic
// packaged-monitor runs (log with `smoke prelude: {...}`, final state JSON, PNG).

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

import { createRequire } from "node:module";
import { parsePreludeLine, parseRunSpec, pngInfo, verifyRun, summarize } from "../scripts/verify-packaged-e2e.mjs";

const require = createRequire(import.meta.url);
const diagnostics = require("../electron/diagnostics.cjs");

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.join(here, "..", "scripts", "verify-packaged-e2e.mjs");
const VERSION = "26.0.0-alpha.31";

function pngBuffer(width, height) {
  const b = Buffer.alloc(33);
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(b, 0);
  b.writeUInt32BE(13, 8);
  b.write("IHDR", 12, "ascii");
  b.writeUInt32BE(width, 16);
  b.writeUInt32BE(height, 20);
  return b;
}

const MAIN_STEPS = [
  "click:new-desktop",
  "click:open-actions",
  "click:launch",
  "window-captured",
  "drawer-closed",
  "click:scan",
  "controls-scanned",
  "click:control-row",
  "click:find",
  "found",
  "click:invoke",
  "invoked",
];

const TASK_STEPS = ["click:task-start", "task-started", "click:task-run", "task-run:6/6:ok", "click:task-shot", "task-shot"];

function mainState(mode, over = {}) {
  return {
    title: "VirtualDesktopMCP · 监视台",
    theme: mode,
    bridge: true,
    selected_desktop: "vdmcp-3324-0",
    windows: 1,
    shot: { width: 480, height: 352 },
    shot_seq: 3,
    controls: 4,
    task: { task_id: null, sse_state: "unknown", sse_events: 0 },
    actions_open: true,
    live: true,
    version: VERSION,
    ...over,
  };
}

function taskState(mode, over = {}) {
  const task = {
    task_id: "task-1",
    desktop: "vdmcp-3340-0",
    state: "open",
    step_count: 6,
    last_run: { executed: 6, total: 6, ok: true },
    shot: { width: 480, height: 352 },
    sse_state: "connected",
    sse_events: 9,
    reconcile_count: 1,
    ...over.task,
  };
  return {
    theme: mode,
    bridge: true,
    selected_desktop: null,
    windows: 0,
    shot: null,
    controls: null,
    live: true,
    version: VERSION,
    task,
    ...over,
  };
}

function writeRun(dir, label, { state, steps, note, copy, extra, pngWidth = 1120, pngHeight = 688, extraLog = "" }) {
  const base = path.join(dir, label);
  const prelude = { ok: true, steps };
  if (note !== undefined) prelude.note = note;
  if (copy !== undefined) prelude.copy = copy;
  if (extra !== undefined) Object.assign(prelude, extra);
  fs.writeFileSync(base + ".log", `app started\nsmoke prelude: ${JSON.stringify(prelude)}\n${extraLog}`, "utf8");
  fs.writeFileSync(base + ".json", JSON.stringify(state), "utf8");
  fs.writeFileSync(base + ".png", pngBuffer(pngWidth, pngHeight));
  return base;
}

function tmpDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "vdmcp-verify-e2e-"));
}

test("parsePreludeLine returns the last parseable prelude JSON and ignores noise", () => {
  const log = [
    "booting",
    "smoke prelude: {not json",
    'smoke prelude: {"ok":false,"steps":[]}',
    "smoke prelude: reload #1",
    `smoke prelude: {"ok":true,"steps":["a"],"note":"invoke · 界面已变化"}`,
    "done",
  ].join("\n");
  const parsed = parsePreludeLine(log);
  assert.equal(parsed.ok, true);
  assert.deepEqual(parsed.steps, ["a"]);
  assert.equal(parsePreludeLine("no marker here"), null);
  assert.equal(parsePreludeLine(undefined), null);
});

test("pngInfo reads signature and dimensions; rejects non-PNG", () => {
  const info = pngInfo(pngBuffer(1120, 688));
  assert.deepEqual(info, { signature: true, bytes: 33, width: 1120, height: 688 });
  assert.equal(pngInfo(Buffer.from("GIF89a--------------------")), null);
  assert.equal(pngInfo(Buffer.alloc(4)), null);
});

test("parseRunSpec splits label/kind/mode/base and keeps colons in the base", () => {
  assert.deepEqual(parseRunSpec("task-light:task:light:docs/evidence/a27/task-light"), {
    label: "task-light",
    kind: "task",
    mode: "light",
    base: "docs/evidence/a27/task-light",
  });
  assert.equal(parseRunSpec("main-light:main:light:C:\\tmp\\a27\\main-light").base, "C:\\tmp\\a27\\main-light");
  assert.deepEqual(parseRunSpec("diag-light:diag:light:docs/evidence/a29/diag-light"), {
    label: "diag-light",
    kind: "diag",
    mode: "light",
    base: "docs/evidence/a29/diag-light",
  });
  assert.equal(parseRunSpec("bad:main:light"), null);
  assert.equal(parseRunSpec("x:other:light:base"), null);
});

test("main light run: valid fixture passes every check", () => {
  const dir = tmpDir();
  const base = writeRun(dir, "main-light", {
    state: mainState("light"),
    steps: MAIN_STEPS,
    note: "invoke · 界面已变化",
  });
  const r = verifyRun({ label: "main-light", kind: "main", mode: "light", base }, VERSION);
  assert.equal(r.passed, true, `failed: ${r.failed.join(", ")}`);
  assert.equal(r.checks.selected_desktop, true);
  assert.equal(r.checks.result_note, true);
  assert.equal(r.checks.dark_activity_tab, undefined);
  assert.equal(r.png.width, 1120);
});

test("main dark run needs the activity tab step and dark theme", () => {
  const dir = tmpDir();
  const okBase = writeRun(dir, "main-dark-ok", {
    state: mainState("dark"),
    steps: [...MAIN_STEPS, "tab:activity"],
    note: "invoke · 界面已变化",
  });
  const ok = verifyRun({ label: "main-dark", kind: "main", mode: "dark", base: okBase }, VERSION);
  assert.equal(ok.passed, true, `failed: ${ok.failed.join(", ")}`);
  assert.equal(ok.checks.dark_activity_tab, true);

  const badBase = writeRun(dir, "main-dark-bad", {
    state: mainState("dark"),
    steps: MAIN_STEPS,
    note: "invoke · 界面已变化",
  });
  const bad = verifyRun({ label: "main-dark", kind: "main", mode: "dark", base: badBase }, VERSION);
  assert.equal(bad.passed, false);
  assert.deepEqual(bad.failed, ["dark_activity_tab"]);

  const lightBase = writeRun(dir, "main-dark-lightstate", {
    state: mainState("light"),
    steps: [...MAIN_STEPS, "tab:activity"],
    note: "invoke · 界面已变化",
  });
  const wrongTheme = verifyRun({ label: "main-dark", kind: "main", mode: "dark", base: lightBase }, VERSION);
  assert.deepEqual(wrongTheme.failed, ["theme_matches_mode"]);
});

test("main run: version mismatch, unchanged invoke, missing step and small PNG are reported", () => {
  const dir = tmpDir();
  const base = writeRun(dir, "main-bad", {
    state: mainState("light", { version: "26.0.0-alpha.26", controls: 0 }),
    steps: MAIN_STEPS.filter((s) => s !== "click:invoke"),
    note: "invoke · 签名未变",
    pngWidth: 800,
    pngHeight: 600,
  });
  const r = verifyRun({ label: "main-bad", kind: "main", mode: "light", base }, VERSION);
  assert.equal(r.passed, false);
  for (const name of ["state_version", "controls", "step:click:invoke", "result_note", "png_dimensions"]) {
    assert.equal(r.checks[name], false, name);
  }
});

test("main run: missing files and a broken prelude line fail without throwing", () => {
  const dir = tmpDir();
  const base = path.join(dir, "missing");
  fs.writeFileSync(base + ".log", "smoke prelude: {broken\n", "utf8");
  const r = verifyRun({ label: "missing", kind: "main", mode: "light", base }, VERSION);
  assert.equal(r.passed, false);
  for (const name of ["log_has_prelude_line", "prelude_ok", "state_json", "state_bridge", "state_version", "png_signature", "png_dimensions"]) {
    assert.equal(r.checks[name], false, name);
  }
  assert.equal(r.png, null);
  assert.equal(r.state, null);
});

test("task run: valid fixture passes and requires connected SSE with events", () => {
  const dir = tmpDir();
  const okBase = writeRun(dir, "task-ok", { state: taskState("light"), steps: TASK_STEPS });
  const ok = verifyRun({ label: "task-light", kind: "task", mode: "light", base: okBase }, VERSION);
  assert.equal(ok.passed, true, `failed: ${ok.failed.join(", ")}`);
  assert.equal(ok.checks.task_sse_connected, true);
  assert.equal(ok.state.task.sse_events, 9);

  const pollingBase = writeRun(dir, "task-polling", {
    state: taskState("light", { task: { sse_state: "polling", sse_events: 0, last_run: { executed: 6, total: 5, ok: false } } }),
    steps: TASK_STEPS.filter((s) => s !== "task-run:6/6:ok"),
  });
  const bad = verifyRun({ label: "task-light", kind: "task", mode: "light", base: pollingBase }, VERSION);
  assert.equal(bad.passed, false);
  for (const name of ["task_last_run", "task_sse_connected", "task_sse_events", "step:task-run:6/6:ok"]) {
    assert.equal(bad.checks[name], false, name);
  }
});

test("summarize aggregates run results; CLI exits 0 on pass and 1 on failure", () => {
  const dir = tmpDir();
  const mainBase = writeRun(dir, "main-light", { state: mainState("light"), steps: MAIN_STEPS, note: "invoke · 界面已变化" });
  const taskBase = writeRun(dir, "task-light", { state: taskState("light"), steps: TASK_STEPS });
  const results = [
    verifyRun({ label: "main-light", kind: "main", mode: "light", base: mainBase }, VERSION),
    verifyRun({ label: "task-light", kind: "task", mode: "light", base: taskBase }, VERSION),
  ];
  const sum = summarize(results, VERSION);
  assert.equal(sum.passed, true);
  assert.equal(sum.runs, 2);
  assert.equal(sum.checks_failed, 0);
  assert.equal(sum.checks_total, results[0].total + results[1].total);

  const out = path.join(dir, "report.json");
  const okCli = spawnSync(
    process.execPath,
    [script, "--version", VERSION, "--run", `main-light:main:light:${mainBase}`, "--run", `task-light:task:light:${taskBase}`, "--out", out],
    { encoding: "utf8" },
  );
  assert.equal(okCli.status, 0, okCli.stderr + okCli.stdout);
  const report = JSON.parse(fs.readFileSync(out, "utf8"));
  assert.equal(report.passed, true);
  assert.equal(report.runs, 2);
  assert.equal(report.details.length, 2);
  assert.equal(report.details[0].checks.png_dimensions, true);

  const badCli = spawnSync(
    process.execPath,
    [script, "--version", "26.0.0-alpha.99", "--run", `main-light:main:light:${mainBase}`],
    { encoding: "utf8" },
  );
  assert.equal(badCli.status, 1);
  assert.match(badCli.stdout, /state_version/);
});

const MACOS_MAIN_COPY = {
  launchPlaceholder: "程序路径，如 /usr/bin/say",
  launchButton: "在当前桌面会话启动",
  engine: "AX 就绪 darwin · Electron 39.0.0",
  scanTitle: "扫描控件（AX）",
  sideNote: "共享桌面会话，非安全沙箱",
  sideNoteTitle:
    "macOS 使用当前用户的共享桌面会话：窗口会出现在你可见的桌面上，不做输入与可见性隔离，也不是安全沙箱。",
};

const WINDOWS_MAIN_COPY = {
  launchPlaceholder: "exe 路径，如 C:\\Windows\\System32\\notepad.exe",
  launchButton: "在当前私有桌面启动",
  engine: "UIA 就绪 win32 · Electron 39.0.0",
  scanTitle: "扫描控件（UIA）",
  sideNote: "隔离输入与可见性，非安全沙箱",
  sideNoteTitle: "私有桌面只隔离窗口的输入与可见性，不是安全沙箱；不会占用你主桌面的鼠标和键盘。",
};

test("macos-copy: macOS copy passes and Windows wording is rejected", () => {
  const dir = tmpDir();
  const macBase = writeRun(dir, "main-mac", {
    state: mainState("light"),
    steps: MAIN_STEPS,
    note: "invoke · 界面已变化",
    copy: MACOS_MAIN_COPY,
  });
  const off = verifyRun({ label: "main-mac", kind: "main", mode: "light", base: macBase }, VERSION);
  assert.equal(off.passed, true, `without --macos-copy failed: ${off.failed.join(", ")}`);
  assert.equal(off.checks.copy_fields, undefined);
  const mac = verifyRun({ label: "main-mac", kind: "main", mode: "light", base: macBase }, VERSION, { macosCopy: true });
  assert.equal(mac.passed, true, `macos-copy failed: ${mac.failed.join(", ")}`);
  for (const name of [
    "copy_fields",
    "copy_no_windows_wording",
    "copy_launch_placeholder_macos",
    "copy_launch_button_macos",
    "copy_engine_ax",
    "copy_scan_title_ax",
    "copy_side_note_shared",
  ]) {
    assert.equal(mac.checks[name], true, name);
  }
  assert.deepEqual(mac.copy, MACOS_MAIN_COPY);

  const winBase = writeRun(dir, "main-win-copy", {
    state: mainState("light"),
    steps: MAIN_STEPS,
    note: "invoke · 界面已变化",
    copy: WINDOWS_MAIN_COPY,
  });
  const win = verifyRun({ label: "main-win-copy", kind: "main", mode: "light", base: winBase }, VERSION, { macosCopy: true });
  assert.equal(win.passed, false);
  for (const name of [
    "copy_no_windows_wording",
    "copy_launch_placeholder_macos",
    "copy_launch_button_macos",
    "copy_engine_ax",
    "copy_scan_title_ax",
    "copy_side_note_shared",
  ]) {
    assert.equal(win.checks[name], false, name);
  }

  const noCopyBase = writeRun(dir, "main-no-copy", {
    state: mainState("light"),
    steps: MAIN_STEPS,
    note: "invoke · 界面已变化",
  });
  const noCopy = verifyRun({ label: "main-no-copy", kind: "main", mode: "light", base: noCopyBase }, VERSION, { macosCopy: true });
  assert.equal(noCopy.passed, false);
  assert.equal(noCopy.checks.copy_fields, false);
  assert.equal(noCopy.copy, null);
});

test("macos-copy: task run checks the plan placeholder and task-start title", () => {
  const dir = tmpDir();
  const macBase = writeRun(dir, "task-mac", {
    state: taskState("light"),
    steps: TASK_STEPS,
    copy: {
      planPlaceholder: '例如：[{"op":"launch","path":"/usr/bin/say"},{"op":"scan"}]',
      startTitle: "让内嵌 Harness 新建一个桌面会话并开始新任务（可同时存在多个任务）",
    },
  });
  const mac = verifyRun({ label: "task-mac", kind: "task", mode: "light", base: macBase }, VERSION, { macosCopy: true });
  assert.equal(mac.passed, true, `macos-copy failed: ${mac.failed.join(", ")}`);
  assert.equal(mac.checks.copy_plan_placeholder_macos, true);
  assert.equal(mac.checks.copy_task_start_title_session, true);

  const winBase = writeRun(dir, "task-win-copy", {
    state: taskState("light"),
    steps: TASK_STEPS,
    copy: {
      planPlaceholder: '例如：[{"op":"launch","path":"C:\\\\path\\\\to\\\\app.exe"},{"op":"scan"}]',
      startTitle: "让内嵌 Harness 新建一个私有桌面并开始新任务（可同时存在多个任务）",
    },
  });
  const win = verifyRun({ label: "task-win-copy", kind: "task", mode: "light", base: winBase }, VERSION, { macosCopy: true });
  assert.equal(win.passed, false);
  assert.equal(win.checks.copy_plan_placeholder_macos, false);
  assert.equal(win.checks.copy_task_start_title_session, false);
  assert.deepEqual(win.failed.sort(), ["copy_plan_placeholder_macos", "copy_task_start_title_session"]);

  const cli = spawnSync(
    process.execPath,
    [script, "--version", VERSION, "--macos-copy", "--run", `task-mac:task:light:${macBase}`],
    { encoding: "utf8" },
  );
  assert.equal(cli.status, 0, cli.stderr + cli.stdout);
  assert.match(cli.stdout, /packaged e2e: PASS/);
});


const DIAG_STEPS = ["click:new-desktop", "tab:activity", "click:export-diagnostics", "diagnostics-exported"];

function diagState(mode = "light", over = {}) {
  return { theme: mode, bridge: true, version: VERSION, selected_desktop: "vdmcp-55-0", windows: 0, shot: null, controls: null, live: true, ...over };
}

/** Write a diag run whose exported bundle sits in `<dir>/exports` (smoke layout). */
function writeDiagRun(dir, label, opts = {}) {
  const built = diagnostics.buildBundle({
    env: { appVersion: VERSION, platform: opts.platform ?? "darwin", packaged: true, node: "24.24.0" },
    snapshot: { app: { version: VERSION }, selected_desktop: opts.desktop ?? "vdmcp-55-0" },
    historyEntries: [{ task_id: "task-1", ok: true, day: "今天" }],
    logs: ["2027-01-02T00:00:00.000Z [log] boot"],
    now: Date.now(),
  });
  assert.equal(built.ok, true, built.error);
  const exportsDir = path.join(dir, "exports");
  fs.mkdirSync(exportsDir, { recursive: true });
  const zipPath = opts.zipPath ?? path.join(exportsDir, built.filename);
  if (opts.zipContent !== null) fs.writeFileSync(zipPath, opts.zipContent ?? built.buffer);
  return writeRun(dir, label, {
    state: diagState("light", { selected_desktop: opts.stateDesktop ?? opts.desktop ?? "vdmcp-55-0" }),
    steps: opts.steps ?? DIAG_STEPS,
    extra: { path: zipPath, logSeen: opts.logSeen ?? true },
  });
}

test("diag run: valid bundle passes every check and reports its entries", () => {
  const dir = tmpDir();
  const base = writeDiagRun(dir, "diag-light");
  const r = verifyRun({ label: "diag-light", kind: "diag", mode: "light", base }, VERSION, { macosCopy: true });
  assert.equal(r.passed, true, `failed: ${r.failed.join(", ")}`);
  assert.equal(r.checks.prelude_path, true);
  assert.equal(r.checks.diag_export_dir, true);
  assert.equal(r.checks.diag_zip_exists, true);
  assert.equal(r.checks.diag_zip_valid, true);
  assert.equal(r.checks.diag_entries, true);
  assert.equal(r.checks.diag_manifest, true);
  assert.equal(r.checks.diag_env, true);
  assert.equal(r.checks.diag_env_platform_macos, true);
  assert.equal(r.checks.diag_snapshot, true);
  assert.equal(r.checks.diag_history, true);
  assert.equal(r.checks.diag_main_log, true);
  assert.equal(r.checks.diag_no_secrets, true);
  assert.equal(r.checks.prelude_log_seen, true);
  assert.equal(r.checks.selected_desktop, undefined);
  assert.equal(r.diag.entries.length, 5);
  assert.ok(r.diag.bytes > 100);
  assert.match(r.diag.path, /^vdmcp-diagnostics-\d{8}-\d{6}-\d{3}\.zip$/);

  const off = verifyRun({ label: "diag-light", kind: "diag", mode: "light", base }, VERSION);
  assert.equal(off.passed, true);
  assert.equal(off.checks.diag_env_platform_macos, undefined);
});

test("diag run: missing, corrupt, misplaced zips and wrong snapshot fail the right checks", () => {
  const dir = tmpDir();
  const missingBase = writeDiagRun(dir, "diag-missing", { zipContent: null });
  const missing = verifyRun({ label: "diag-missing", kind: "diag", mode: "light", base: missingBase }, VERSION);
  assert.equal(missing.passed, false);
  for (const name of ["diag_zip_exists", "diag_zip_valid", "diag_entries", "diag_manifest", "diag_no_secrets"]) {
    assert.equal(missing.checks[name], false, name);
  }
  assert.equal(missing.checks.prelude_path, true);
  assert.equal(missing.diag, null);

  const corruptBase = writeDiagRun(dir, "diag-corrupt", { zipContent: Buffer.from("this is not a zip archive") });
  const corrupt = verifyRun({ label: "diag-corrupt", kind: "diag", mode: "light", base: corruptBase }, VERSION);
  assert.equal(corrupt.passed, false);
  assert.equal(corrupt.checks.diag_zip_exists, true);
  assert.equal(corrupt.checks.diag_zip_valid, false);
  assert.equal(corrupt.checks.diag_entries, false);

  const outside = path.join(dir, "elsewhere.zip");
  const misplacedBase = writeDiagRun(dir, "diag-misplaced", { zipPath: outside });
  const misplaced = verifyRun({ label: "diag-misplaced", kind: "diag", mode: "light", base: misplacedBase }, VERSION);
  assert.equal(misplaced.passed, false);
  assert.equal(misplaced.checks.diag_export_dir, false);
  assert.equal(misplaced.checks.diag_zip_exists, true);

  const mismatchBase = writeDiagRun(dir, "diag-mismatch", { stateDesktop: "vdmcp-999-0" });
  const mismatch = verifyRun({ label: "diag-mismatch", kind: "diag", mode: "light", base: mismatchBase }, VERSION);
  assert.deepEqual(mismatch.failed, ["diag_snapshot"]);

  const badLogBase = writeRun(dir, "diag-nolog", {
    state: diagState(),
    steps: DIAG_STEPS.filter((s) => s !== "click:export-diagnostics"),
    extra: { path: outside, logSeen: false },
  });
  const badLog = verifyRun({ label: "diag-nolog", kind: "diag", mode: "light", base: badLogBase }, VERSION);
  assert.equal(badLog.checks["step:click:export-diagnostics"], false);
  assert.equal(badLog.checks.prelude_log_seen, false);
});

test("diag run: an unredacted secret in the bundle fails diag_no_secrets", () => {
  const dir = tmpDir();
  const now = Date.now();
  const iso = new Date(now).toISOString();
  const snap = '{"app":{"version":"' + VERSION + '"},"selected_desktop":"vdmcp-55-0","token":"raw-leak"}\n';
  const env = JSON.stringify({ appVersion: VERSION, platform: "darwin", packaged: true }, null, 2) + "\n";
  const manifest = JSON.stringify({ schema: 1, tool: "vdmcp-monitor", version: VERSION, generated_at: iso, platform: "darwin", files: [] }) + "\n";
  const hist = JSON.stringify({ schema: 1, exported_at: iso, count: 0, entries: [] }) + "\n";
  const zip = diagnostics.zipStore(
    [
      { name: "manifest.json", data: manifest },
      { name: "env.json", data: env },
      { name: "snapshot.json", data: snap },
      { name: "task-history.json", data: hist },
      { name: "main.log", data: "x\n" },
    ],
    now,
  );
  const base = writeDiagRun(dir, "diag-leak", { zipContent: zip });
  const r = verifyRun({ label: "diag-leak", kind: "diag", mode: "light", base }, VERSION);
  assert.equal(r.passed, false);
  assert.equal(r.checks.diag_no_secrets, false);
  // manifest.files is empty here, so diag_manifest fails too; everything else passes.
  assert.deepEqual(r.failed.sort(), ["diag_manifest", "diag_no_secrets"]);
});

const RERUN_GOAL = "E2E：历史重跑：启动探针并确认 Count: 1";
const RERUN_STEPS = [
  "click:task-start",
  "task-started",
  "click:task-run",
  "task-run:6/6:ok",
  "history-recorded",
  "click:history-rerun",
  "rerun:6/6:ok",
  "history-recorded-2",
];

function rerunRow(id, task_id, desktop, recorded_at, over = {}) {
  return {
    id,
    task_id,
    goal: RERUN_GOAL,
    desktop,
    ok: true,
    cancelled: false,
    executed: 6,
    total: 6,
    state: "完成 6/6",
    failed_step: null,
    error: null,
    day: "今天",
    recorded_at,
    has_plan: true,
    plan_steps: 6,
    ...over,
  };
}

function rerunTask(over = {}) {
  return {
    task_id: "task-2",
    desktop: "vdmcp-3340-1",
    state: "open",
    last_run: { executed: 6, total: 6, ok: true },
    shot: null,
    sse_state: "connected",
    sse_events: 9,
    reconcile_count: 1,
    history_count: 2,
    history: [
      rerunRow("hist-2", "task-2", "vdmcp-3340-1", 2000),
      rerunRow("hist-1", "task-1", "vdmcp-3340-0", 1000),
    ],
    last_rerun: { from_id: "hist-1", from_task_id: "task-1", task_id: "task-2", goal: RERUN_GOAL, steps: 6 },
    ...over,
  };
}

function rerunPreludeExtra(over = {}) {
  return {
    firstTask: "task-1",
    rerunTask: "task-2",
    goal: RERUN_GOAL,
    goalValue: RERUN_GOAL,
    goalRestored: true,
    planRestored: true,
    planSteps: 6,
    lastRerun: { from_id: "hist-1", from_task_id: "task-1", task_id: "task-2", goal: RERUN_GOAL, steps: 6 },
    ...over,
  };
}

function writeRerun(dir, label, { task, extra, steps } = {}) {
  return writeRun(dir, label, {
    state: taskState("light", { task: task ?? rerunTask() }),
    steps: steps ?? RERUN_STEPS,
    extra: extra ?? rerunPreludeExtra(),
  });
}

test("rerun run: valid history rerun passes all 25 checks and parses as a run kind", () => {
  assert.deepEqual(parseRunSpec("rerun-light:rerun:light:docs/evidence/a30/rerun-light"), {
    label: "rerun-light",
    kind: "rerun",
    mode: "light",
    base: "docs/evidence/a30/rerun-light",
  });
  const dir = tmpDir();
  const base = writeRerun(dir, "rerun-ok");
  const r = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base }, VERSION);
  assert.equal(r.passed, true, `failed: ${r.failed.join(", ")}`);
  assert.equal(r.total, 25);
  for (const name of [
    "rerun_first_task",
    "rerun_task_changed",
    "rerun_last_run_ok",
    "rerun_desktop",
    "rerun_goal_restored",
    "rerun_plan_restored",
    "rerun_last_rerun",
    "rerun_history_count",
    "rerun_history_has_plan",
  ]) {
    assert.equal(r.checks[name], true, name);
  }
  assert.equal(r.state.task.history_count, 2);
  assert.equal(r.state.task.last_rerun.task_id, "task-2");

  // --macos-copy does not change the rerun checks.
  const withCopy = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base }, VERSION, { macosCopy: true });
  assert.equal(withCopy.passed, true);
  assert.equal(withCopy.total, 25);
});

test("rerun run: same task id, un-restored goal/plan, failed run, missing steps and planless history fail", () => {
  const dir = tmpDir();

  // The rerun did not start a fresh task.
  const sameBase = writeRerun(dir, "rerun-same", {
    task: rerunTask({
      task_id: "task-1",
      last_rerun: { from_id: "hist-1", from_task_id: "task-1", task_id: "task-1", goal: RERUN_GOAL, steps: 6 },
    }),
    extra: rerunPreludeExtra({ rerunTask: "task-1" }),
  });
  const same = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base: sameBase }, VERSION);
  assert.equal(same.passed, false);
  assert.equal(same.checks.rerun_task_changed, false);
  assert.equal(same.checks.rerun_last_rerun, false);

  // Composer still shows the old goal / a different plan; last run failed early.
  const unrestoredBase = writeRerun(dir, "rerun-unrestored", {
    task: rerunTask({ last_run: { executed: 2, total: 6, ok: false } }),
    extra: rerunPreludeExtra({ goalRestored: false, goalValue: "别的目标", planRestored: false, planSteps: 5 }),
  });
  const unrestored = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base: unrestoredBase }, VERSION);
  assert.deepEqual(unrestored.failed.sort(), ["rerun_goal_restored", "rerun_last_run_ok", "rerun_plan_restored"]);

  // The prelude never clicked 重跑 / never saw the second history entry.
  const noStepsBase = writeRerun(dir, "rerun-nosteps", {
    steps: RERUN_STEPS.filter((s) => s !== "click:history-rerun" && s !== "history-recorded-2"),
  });
  const noSteps = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base: noStepsBase }, VERSION);
  assert.deepEqual(noSteps.failed.sort(), ["step:click:history-rerun", "step:history-recorded-2"]);

  // History rows exist but carry no plan (legacy store) — only one row has a plan.
  const planlessBase = writeRerun(dir, "rerun-planless", {
    task: rerunTask({
      history_count: 2,
      history: [
        rerunRow("hist-2", "task-2", "vdmcp-3340-1", 2000, { has_plan: false, plan_steps: 0 }),
        rerunRow("hist-1", "task-1", "vdmcp-3340-0", 1000),
      ],
    }),
  });
  const planless = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base: planlessBase }, VERSION);
  assert.deepEqual(planless.failed, ["rerun_history_has_plan"]);

  // Only one history entry landed (rerun run was not recorded).
  const oneBase = writeRerun(dir, "rerun-one", {
    task: rerunTask({ history_count: 1, history: [rerunRow("hist-1", "task-1", "vdmcp-3340-0", 1000)] }),
  });
  const one = verifyRun({ label: "rerun-light", kind: "rerun", mode: "light", base: oneBase }, VERSION);
  assert.equal(one.passed, false);
  assert.equal(one.checks.rerun_history_count, false);
  assert.equal(one.checks.rerun_history_has_plan, false);
});

const RESUME_GOAL = "E2E：历史续跑：从第 6 步继续探针计划";
const RESUME_STEPS = [
  "click:task-start",
  "task-started",
  "click:task-run",
  "task-run:7/7:ok",
  "history-recorded",
  "click:history-steps",
  "steps-expanded",
  "click:history-resume",
  "resume:2/2:ok",
  "history-recorded-2",
];
const RESUME_OPS = ["launch", "windows", "scan", "find", "act", "expect", "act"];
const RESUME_TEXTS = [
  "launch /Users/runner/work/VirtualDesktopMCP/target/release/vdmcp-target",
  "windows",
  "scan",
  "find Increment",
  "act Increment invoke",
  "expect text Count: 1",
  "act Increment invoke",
];

function resumeRow(id, task_id, desktop, recorded_at, over = {}) {
  return {
    id,
    task_id,
    goal: RESUME_GOAL,
    desktop,
    ok: true,
    cancelled: false,
    executed: 7,
    total: 7,
    state: "完成 7/7",
    failed_step: null,
    error: null,
    day: "今天",
    recorded_at,
    has_plan: true,
    plan_steps: 7,
    ...over,
  };
}

function resumeTask(over = {}) {
  const resumeInfo = {
    from_id: "hist-1",
    task_id: "task-1",
    goal: RESUME_GOAL,
    from_step: 6,
    steps: 2,
    total: 7,
  };
  return {
    task_id: "task-1",
    desktop: "vdmcp-3340-0",
    state: "open",
    last_run: { executed: 2, total: 2, ok: true },
    shot: null,
    sse_state: "connected",
    sse_events: 18,
    reconcile_count: 1,
    history_count: 2,
    history: [
      resumeRow("hist-2", "task-1", "vdmcp-3340-0", 2000, { executed: 2, total: 2, state: "完成 2/2" }),
      resumeRow("hist-1", "task-1", "vdmcp-3340-0", 1000),
    ],
    last_rerun: null,
    last_resume: resumeInfo,
    tasks: [{ task_id: "task-1", goal: RESUME_GOAL, desktop: "vdmcp-3340-0", state: "open", running: false }],
    ...over,
  };
}

function resumePreludeExtra(over = {}) {
  return {
    firstTask: "task-1",
    firstDesktop: "vdmcp-3340-0",
    resumedTask: "task-1",
    resumedDesktop: "vdmcp-3340-0",
    goal: RESUME_GOAL,
    goalValue: RESUME_GOAL,
    goalRestored: true,
    planRestored: true,
    planSteps: 7,
    resumeIndex: 5,
    resumeCount: 2,
    stepOps: RESUME_OPS,
    stepTexts: RESUME_TEXTS,
    resumeButtons: 7,
    resumeEnabled: 7,
    lastResume: { from_id: "hist-1", task_id: "task-1", goal: RESUME_GOAL, from_step: 6, steps: 2, total: 7 },
    tasksLen: 1,
    ...over,
  };
}

function writeResume(dir, label, { task, extra, steps } = {}) {
  return writeRun(dir, label, {
    state: taskState("light", { task: task ?? resumeTask() }),
    steps: steps ?? RESUME_STEPS,
    extra: extra ?? resumePreludeExtra(),
  });
}

test("resume run: valid per-step resume passes all 30 checks and parses as a run kind", () => {
  assert.deepEqual(parseRunSpec("resume-light:resume:light:docs/evidence/a31/resume-light"), {
    label: "resume-light",
    kind: "resume",
    mode: "light",
    base: "docs/evidence/a31/resume-light",
  });
  const dir = tmpDir();
  const base = writeResume(dir, "resume-ok");
  const r = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base }, VERSION);
  assert.equal(r.passed, true, `failed: ${r.failed.join(", ")}`);
  assert.equal(r.total, 30);
  for (const name of [
    "resume_task_same",
    "resume_desktop",
    "resume_last_run_ok",
    "resume_goal_restored",
    "resume_plan_restored",
    "resume_steps_expanded",
    "resume_buttons_enabled",
    "resume_last_resume",
    "resume_single_task",
    "resume_history_count",
    "resume_history_has_plan",
    "resume_second_entry",
  ]) {
    assert.equal(r.checks[name], true, name);
  }
  assert.equal(r.state.task.history_count, 2);
  assert.equal(r.state.task.last_resume.from_step, 6);
  assert.equal(r.state.task.last_resume.steps, 2);
  assert.equal(r.state.task.tasks_len, 1);

  // --macos-copy does not change the resume checks.
  const withCopy = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base }, VERSION, { macosCopy: true });
  assert.equal(withCopy.passed, true);
  assert.equal(withCopy.total, 30);
});

test("resume run: new task, wrong desktop, failed suffix, unrestored plan, missing steps, disabled buttons and stale history fail", () => {
  const dir = tmpDir();

  // A new task was started instead of resuming on the original one.
  const newTaskBase = writeResume(dir, "resume-newtask", {
    task: resumeTask({
      task_id: "task-2",
      desktop: "vdmcp-3340-1",
      last_resume: { from_id: "hist-1", task_id: "task-2", goal: RESUME_GOAL, from_step: 6, steps: 2, total: 7 },
      history: [
        resumeRow("hist-2", "task-2", "vdmcp-3340-1", 2000, { executed: 2, total: 2, state: "完成 2/2" }),
        resumeRow("hist-1", "task-1", "vdmcp-3340-0", 1000),
      ],
      tasks: [
        { task_id: "task-1", goal: RESUME_GOAL, desktop: "vdmcp-3340-0", state: "open", running: false },
        { task_id: "task-2", goal: RESUME_GOAL, desktop: "vdmcp-3340-1", state: "open", running: false },
      ],
    }),
    extra: resumePreludeExtra({
      resumedTask: "task-2",
      resumedDesktop: "vdmcp-3340-1",
      tasksLen: 2,
      lastResume: { from_id: "hist-1", task_id: "task-2", goal: RESUME_GOAL, from_step: 6, steps: 2, total: 7 },
    }),
  });
  const newTask = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: newTaskBase }, VERSION);
  assert.equal(newTask.passed, false);
  assert.deepEqual(newTask.failed.sort(), [
    "resume_desktop",
    "resume_last_resume",
    "resume_second_entry",
    "resume_single_task",
    "resume_task_same",
  ]);

  // The suffix only ran 1 of its 2 steps (failed expect) and composer was not restored.
  const failedBase = writeResume(dir, "resume-failed", {
    task: resumeTask({ last_run: { executed: 1, total: 2, ok: false } }),
    extra: resumePreludeExtra({ goalRestored: false, goalValue: "别的目标", planRestored: false, planSteps: 6 }),
  });
  const failed = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: failedBase }, VERSION);
  assert.deepEqual(failed.failed.sort(), ["resume_goal_restored", "resume_last_run_ok", "resume_plan_restored"]);

  // Step rows never rendered / buttons were disabled / wrong labels.
  const noRowsBase = writeResume(dir, "resume-norows", {
    steps: RESUME_STEPS.filter((s) => s !== "steps-expanded"),
    extra: resumePreludeExtra({ stepOps: [], stepTexts: [], resumeButtons: 0, resumeEnabled: 0 }),
  });
  const noRows = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: noRowsBase }, VERSION);
  assert.deepEqual(noRows.failed.sort(), ["resume_buttons_enabled", "resume_steps_expanded", "step:steps-expanded"]);

  const badLabelBase = writeResume(dir, "resume-label", {
    extra: resumePreludeExtra({
      stepTexts: ["launch x", "windows", "scan", "find Increment", "act Increment invoke", "expect text Count: 2", "act Increment invoke"],
      resumeEnabled: 6,
    }),
  });
  const badLabel = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: badLabelBase }, VERSION);
  assert.deepEqual(badLabel.failed.sort(), ["resume_buttons_enabled", "resume_steps_expanded"]);

  // Wrong last_resume (wrong step/suffix/total) — both prelude and snapshot disagree.
  const badInfoBase = writeResume(dir, "resume-badinfo", {
    task: resumeTask({ last_resume: { from_id: "hist-1", task_id: "task-1", goal: RESUME_GOAL, from_step: 1, steps: 7, total: 7 } }),
    extra: resumePreludeExtra({
      lastResume: { from_id: "hist-1", task_id: "task-1", goal: RESUME_GOAL, from_step: 1, steps: 7, total: 7 },
    }),
  });
  const badInfo = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: badInfoBase }, VERSION);
  assert.deepEqual(badInfo.failed, ["resume_last_resume"]);

  // Second history entry never landed / carries the suffix plan only.
  const oneBase = writeResume(dir, "resume-one", {
    task: resumeTask({ history_count: 1, history: [resumeRow("hist-1", "task-1", "vdmcp-3340-0", 1000)] }),
  });
  const one = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: oneBase }, VERSION);
  assert.deepEqual(one.failed.sort(), ["resume_history_count", "resume_history_has_plan", "resume_second_entry"]);

  const suffixPlanBase = writeResume(dir, "resume-suffixplan", {
    task: resumeTask({
      history_count: 2,
      history: [
        resumeRow("hist-2", "task-1", "vdmcp-3340-0", 2000, { executed: 2, total: 2, state: "完成 2/2", plan_steps: 2 }),
        resumeRow("hist-1", "task-1", "vdmcp-3340-0", 1000),
      ],
    }),
  });
  const suffixPlan = verifyRun({ label: "resume-light", kind: "resume", mode: "light", base: suffixPlanBase }, VERSION);
  assert.deepEqual(suffixPlan.failed.sort(), ["resume_history_has_plan", "resume_second_entry"]);
});
