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

import { parsePreludeLine, parseRunSpec, pngInfo, verifyRun, summarize } from "../scripts/verify-packaged-e2e.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.join(here, "..", "scripts", "verify-packaged-e2e.mjs");
const VERSION = "26.0.0-alpha.28";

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

function writeRun(dir, label, { state, steps, note, copy, pngWidth = 1120, pngHeight = 688, extraLog = "" }) {
  const base = path.join(dir, label);
  const prelude = { ok: true, steps };
  if (note !== undefined) prelude.note = note;
  if (copy !== undefined) prelude.copy = copy;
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
