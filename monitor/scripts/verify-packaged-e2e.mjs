#!/usr/bin/env node
// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 27: verifies packaged-monitor E2E runs produced by
// `vdmcp desktop`-independent smoke hooks: the packaged Electron monitor writes
//   <base>.log   stdout, containing one `smoke prelude: {...}` line
//   <base>.json  the final `window.__VDMCP_SMOKE__()` state snapshot
//   <base>.png   the captured monitor window
// Each run is checked against the facts the renderer prelude reported and the
// final state snapshot. `main` runs drive a desktop through the real DOM
// (new desktop → launch probe → capture → scan → find → invoke); `task` runs
// drive the task console (vd_task_start → 6-step plan → task screenshot).
//
//   node scripts/verify-packaged-e2e.mjs --version <appVersion> \
//        --run <label>:<main|task|diag|rerun|resume>:<light|dark>:<base path without extension>... \
//        [--out <summary.json>] [--min-width 1000] [--min-height 600] [--macos-copy]
//
// Alpha 28: --macos-copy additionally asserts the macOS platform copy captured
// by the preludes (no Windows-only "私有桌面" / UIA / .exe / C:\ wording; AX
// engine labels; shared-desktop-session note; POSIX path examples).
//
// Alpha 29: `diag` runs drive the diagnostics bundle export from the sidebar
// footer; the verifier opens the exported zip (electron/diagnostics.cjs parse),
// checks the five fixed entries, manifest/env/snapshot/log contents, that the
// zip landed in `<base dir>/exports`, and that secret-looking keys were redacted.
//
// Alpha 30: `rerun` runs drive the persisted-history rerun (run a 6-step plan →
// wait for the saved history row with its plan → click 重跑 → a fresh task runs
// the same plan → a second history entry is saved); checks the task ids differ,
// last_run 6/6 ok, restored composer goal/plan, last_rerun, history count/plans.
//
// Alpha 31: `resume` runs expand a saved 7-step plan in the history panel and
// click 从此步 on step 6; the ORIGINAL task (same task id + desktop) runs only
// the 2-step suffix; checks the single live task, suffix last_run 2/2 ok,
// expanded step rows/labels, enabled buttons, last_resume, second history
// entry with the full plan and the restored composer goal/plan.
//
// Exits non-zero if any check fails.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import diagnostics from "../electron/diagnostics.cjs";

export const PRELUDE_MARKER = "smoke prelude: ";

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

const TASK_STEPS = [
  "click:task-start",
  "task-started",
  "click:task-run",
  "task-run:6/6:ok",
  "click:task-shot",
  "task-shot",
];

const DIAG_STEPS = ["click:new-desktop", "tab:activity", "click:export-diagnostics", "diagnostics-exported"];

// Alpha 30: persisted-history rerun.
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

// Alpha 31: per-step resume from a saved history plan.
const RESUME_GOAL = "E2E：历史续跑：从第 6 步继续探针计划";
const RESUME_PLAN_STEPS = 7;
const RESUME_FROM_INDEX = 5; // 0-based → 第 6 步
const RESUME_SUFFIX = 2;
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

const SECRET_KEY = /(token|secret|password|passwd|authorization|cookie|api[_-]?key|credential)/i;

/** True when a parsed JSON document still carries an unredacted secret-looking key. */
function hasUnredactedSecret(value, depth = 0) {
  if (value === null || typeof value !== "object" || depth > 12) return false;
  if (Array.isArray(value)) return value.some((v) => hasUnredactedSecret(v, depth + 1));
  for (const [key, v] of Object.entries(value)) {
    if (SECRET_KEY.test(key) && v !== diagnostics.REDACTED) return true;
    if (hasUnredactedSecret(v, depth + 1)) return true;
  }
  return false;
}

/** Last `smoke prelude: {...}` JSON object in a stdout log, or null. */
export function parsePreludeLine(logText) {
  if (typeof logText !== "string") return null;
  let found = null;
  for (const rawLine of logText.split(/\r?\n/)) {
    const at = rawLine.indexOf(PRELUDE_MARKER);
    if (at < 0) continue;
    const payload = rawLine.slice(at + PRELUDE_MARKER.length).trim();
    if (!payload.startsWith("{")) continue;
    try {
      const parsed = JSON.parse(payload);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) found = parsed;
    } catch {
      /* not the line we want */
    }
  }
  return found;
}

/** PNG signature + IHDR dimensions, or null if not a PNG. */
export function pngInfo(buf) {
  if (!buf || buf.length < 24) return null;
  const sig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  for (let i = 0; i < sig.length; i++) if (buf[i] !== sig[i]) return null;
  return { signature: true, bytes: buf.length, width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
}

function readText(file) {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return "";
  }
}

function readState(file) {
  const text = readText(file);
  if (!text) return null;
  try {
    const parsed = JSON.parse(text);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function readPng(file) {
  try {
    return pngInfo(fs.readFileSync(file));
  } catch {
    return null;
  }
}

/**
 * Verify one run.
 * @param {{label: string, kind: "main"|"task", mode: "light"|"dark", base: string}} run
 * @param {string} version expected appVersion
 * @param {{minWidth?: number, minHeight?: number, macosCopy?: boolean}} [opts]
 */
export function verifyRun(run, version, opts = {}) {
  const minWidth = opts.minWidth ?? 1000;
  const minHeight = opts.minHeight ?? 600;
  const { label, kind, mode, base } = run;
  const checks = {};
  const add = (name, ok) => {
    checks[name] = !!ok;
  };
  let diagDetail = null;

  const logText = readText(base + ".log");
  const prelude = parsePreludeLine(logText);
  const steps = Array.isArray(prelude?.steps) ? prelude.steps : [];
  const state = readState(base + ".json");
  const png = readPng(base + ".png");

  add("log_has_prelude_line", prelude !== null);
  add("prelude_ok", prelude !== null && prelude.ok === true);
  add("state_json", state !== null);
  add("state_bridge", state !== null && state.bridge === true);
  add("state_version", state !== null && state.version === version);
  add("png_signature", png !== null && png.signature === true);
  add("png_dimensions", png !== null && png.width >= minWidth && png.height >= minHeight);
  add("theme_matches_mode", state !== null && state.theme === mode);

  if (kind === "main") {
    add("selected_desktop", typeof state?.selected_desktop === "string" && state.selected_desktop.startsWith("vdmcp-"));
    add("windows", Number(state?.windows) >= 1);
    add("shot_captured", Number(state?.shot?.width) > 0 && Number(state?.shot?.height) > 0);
    add("controls", Number(state?.controls) >= 1);
    for (const step of MAIN_STEPS) add(`step:${step}`, steps.includes(step));
    if (mode === "dark") add("dark_activity_tab", steps.includes("tab:activity"));
    add("result_note", typeof prelude?.note === "string" && prelude.note.includes("已变化"));
    if (opts.macosCopy) {
      const copy = prelude?.copy ?? {};
      const fields = ["launchPlaceholder", "launchButton", "engine", "scanTitle", "sideNote", "sideNoteTitle"];
      const all = fields.map((k) => copy[k]).filter((v) => typeof v === "string").join("\n");
      add("copy_fields", fields.every((k) => typeof copy[k] === "string" && copy[k].length > 0));
      add("copy_no_windows_wording", all.length > 0 && !/私有桌面|UIA|exe 路径|C:\\|\.exe/i.test(all));
      add("copy_launch_placeholder_macos", /^程序路径，如 \/usr\/bin\//.test(copy.launchPlaceholder ?? ""));
      add("copy_launch_button_macos", (copy.launchButton ?? "").includes("在当前桌面会话启动"));
      add("copy_engine_ax", (copy.engine ?? "").includes("AX 就绪"));
      add("copy_scan_title_ax", (copy.scanTitle ?? "").includes("AX"));
      add("copy_side_note_shared", (copy.sideNote ?? "").includes("共享桌面会话") && (copy.sideNoteTitle ?? "").includes("共享桌面会话"));
    }
  } else if (kind === "task") {
    const task = state?.task ?? {};
    add("task_id", typeof task.task_id === "string" && task.task_id.length > 0);
    add("task_desktop", typeof task.desktop === "string" && task.desktop.startsWith("vdmcp-"));
    add("task_state_open", task.state === "open");
    add(
      "task_last_run",
      task.last_run && task.last_run.executed === 6 && task.last_run.total === 6 && task.last_run.ok === true,
    );
    add("task_shot_captured", Number(task.shot?.width) > 0 && Number(task.shot?.height) > 0);
    add("task_sse_connected", task.sse_state === "connected");
    add("task_sse_events", Number(task.sse_events) >= 1);
    for (const step of TASK_STEPS) add(`step:${step}`, steps.includes(step));
    if (opts.macosCopy) {
      const copy = prelude?.copy ?? {};
      const plan = copy.planPlaceholder ?? "";
      add("copy_plan_placeholder_macos", plan.includes("/usr/bin/say") && !/app\.exe|C:\\|\.exe/i.test(plan));
      add("copy_task_start_title_session", (copy.startTitle ?? "").includes("桌面会话") && !(copy.startTitle ?? "").includes("私有桌面"));
    }
  } else if (kind === "rerun") {
    const task = state?.task ?? {};
    const rows = Array.isArray(task.history) ? task.history : [];
    const firstTask = typeof prelude?.firstTask === "string" ? prelude.firstTask : "";
    const rerunTask = typeof prelude?.rerunTask === "string" ? prelude.rerunTask : "";
    const lastRerun = task.last_rerun ?? null;
    const preludeLastRerun = prelude?.lastRerun ?? null;
    for (const step of RERUN_STEPS) add(`step:${step}`, steps.includes(step));
    add("rerun_first_task", /^task-\d+$/.test(firstTask));
    add("rerun_task_changed", /^task-\d+$/.test(rerunTask) && rerunTask !== firstTask && task.task_id === rerunTask);
    add(
      "rerun_last_run_ok",
      !!task.last_run && task.last_run.executed === 6 && task.last_run.total === 6 && task.last_run.ok === true,
    );
    add("rerun_desktop", typeof task.desktop === "string" && task.desktop.startsWith("vdmcp-"));
    add("rerun_goal_restored", prelude?.goalRestored === true && prelude?.goalValue === RERUN_GOAL);
    add("rerun_plan_restored", prelude?.planRestored === true && prelude?.planSteps === 6);
    add(
      "rerun_last_rerun",
      lastRerun !== null &&
        typeof lastRerun.from_id === "string" &&
        lastRerun.from_id.length > 0 &&
        lastRerun.from_task_id === firstTask &&
        lastRerun.task_id === rerunTask &&
        lastRerun.goal === RERUN_GOAL &&
        lastRerun.steps === 6 &&
        preludeLastRerun !== null &&
        preludeLastRerun.from_task_id === firstTask &&
        preludeLastRerun.task_id === rerunTask &&
        preludeLastRerun.steps === 6,
    );
    add("rerun_history_count", Number(task.history_count) >= 2 && rows.length >= 2);
    add("rerun_history_has_plan", rows.filter((r) => r && r.has_plan === true && r.plan_steps === 6).length >= 2);
  } else if (kind === "resume") {
    const task = state?.task ?? {};
    const rows = Array.isArray(task.history) ? task.history : [];
    const firstTask = typeof prelude?.firstTask === "string" ? prelude.firstTask : "";
    const firstDesktop = typeof prelude?.firstDesktop === "string" ? prelude.firstDesktop : "";
    const resumedTask = typeof prelude?.resumedTask === "string" ? prelude.resumedTask : "";
    const resumedDesktop = typeof prelude?.resumedDesktop === "string" ? prelude.resumedDesktop : "";
    const lastResume = task.last_resume ?? null;
    const preludeLastResume = prelude?.lastResume ?? null;
    const stepOps = Array.isArray(prelude?.stepOps) ? prelude.stepOps : [];
    const stepTexts = Array.isArray(prelude?.stepTexts) ? prelude.stepTexts : [];
    for (const step of RESUME_STEPS) add(`step:${step}`, steps.includes(step));
    add("resume_task_same", /^task-\d+$/.test(firstTask) && resumedTask === firstTask && task.task_id === firstTask);
    add(
      "resume_desktop",
      typeof task.desktop === "string" &&
        task.desktop.startsWith("vdmcp-") &&
        resumedDesktop === firstDesktop &&
        task.desktop === firstDesktop,
    );
    add(
      "resume_last_run_ok",
      !!task.last_run &&
        task.last_run.executed === RESUME_SUFFIX &&
        task.last_run.total === RESUME_SUFFIX &&
        task.last_run.ok === true,
    );
    add("resume_goal_restored", prelude?.goalRestored === true && prelude?.goalValue === RESUME_GOAL);
    add("resume_plan_restored", prelude?.planRestored === true && prelude?.planSteps === RESUME_PLAN_STEPS);
    add(
      "resume_steps_expanded",
      stepOps.length === RESUME_PLAN_STEPS &&
        stepOps[0] === "launch" &&
        stepOps[1] === "windows" &&
        stepOps[2] === "scan" &&
        stepOps[3] === "find" &&
        stepOps[4] === "act" &&
        stepOps[5] === "expect" &&
        stepOps[6] === "scan" &&
        stepTexts.length === RESUME_PLAN_STEPS &&
        stepTexts.every((t) => typeof t === "string" && t.trim().length > 0) &&
        String(stepTexts[5]).includes("Count: 1"),
    );
    add("resume_buttons_enabled", prelude?.resumeButtons === RESUME_PLAN_STEPS && prelude?.resumeEnabled === RESUME_PLAN_STEPS);
    add(
      "resume_last_resume",
      lastResume !== null &&
        typeof lastResume.from_id === "string" &&
        lastResume.from_id.length > 0 &&
        lastResume.task_id === firstTask &&
        lastResume.goal === RESUME_GOAL &&
        lastResume.from_step === RESUME_FROM_INDEX + 1 &&
        lastResume.steps === RESUME_SUFFIX &&
        lastResume.total === RESUME_PLAN_STEPS &&
        preludeLastResume !== null &&
        preludeLastResume.from_step === lastResume.from_step &&
        preludeLastResume.task_id === lastResume.task_id &&
        preludeLastResume.steps === lastResume.steps,
    );
    add("resume_single_task", prelude?.tasksLen === 1 && Array.isArray(task.tasks) && task.tasks.length === 1);
    add("resume_history_count", Number(task.history_count) >= 2 && rows.length >= 2);
    add(
      "resume_history_has_plan",
      rows.filter((r) => r && r.has_plan === true && r.plan_steps === RESUME_PLAN_STEPS).length >= 2,
    );
    add(
      "resume_second_entry",
      rows.some(
        (r) =>
          r &&
          r.task_id === firstTask &&
          r.executed === RESUME_SUFFIX &&
          r.total === RESUME_SUFFIX &&
          r.has_plan === true &&
          r.plan_steps === RESUME_PLAN_STEPS,
      ),
    );
  } else if (kind === "diag") {
    for (const step of DIAG_STEPS) add(`step:${step}`, steps.includes(step));
    add("prelude_log_seen", prelude !== null && prelude.logSeen === true);
    const zipPath = typeof prelude?.path === "string" ? prelude.path : "";
    const exportsDir = path.resolve(path.dirname(base), "exports");
    const inExportsDir = zipPath !== "" && path.resolve(zipPath).startsWith(exportsDir + path.sep);
    add("prelude_path", /^vdmcp-diagnostics-\d{8}-\d{6}-\d{3}(-\d+)?\.zip$/.test(path.basename(zipPath)));
    add("diag_export_dir", inExportsDir);
    let zipBuf = null;
    try {
      if (zipPath && fs.existsSync(zipPath)) zipBuf = fs.readFileSync(zipPath);
    } catch {
      zipBuf = null;
    }
    add("diag_zip_exists", zipBuf !== null && zipBuf.length > 0);
    const parsed = zipBuf ? diagnostics.parseStoreZip(zipBuf) : null;
    add("diag_zip_valid", parsed !== null);
    const byName = {};
    for (const e of parsed?.entries ?? []) byName[e.name] = e.data;
    add(
      "diag_entries",
      diagnostics.BUNDLE_ENTRY_NAMES.every((n) => Buffer.isBuffer(byName[n])),
    );
    const readJson = (name) => {
      try {
        return byName[name] ? JSON.parse(byName[name].toString("utf8")) : null;
      } catch {
        return null;
      }
    };
    const manifest = readJson("manifest.json");
    const envJson = readJson("env.json");
    const snapJson = readJson("snapshot.json");
    const histJson = readJson("task-history.json");
    add(
      "diag_manifest",
      manifest !== null &&
        manifest.schema === diagnostics.BUNDLE_SCHEMA &&
        manifest.tool === diagnostics.BUNDLE_TOOL &&
        manifest.version === version &&
        Array.isArray(manifest.files) &&
        manifest.files.length === 4 &&
        manifest.files.every((f) => f && byName[f.name] && byName[f.name].length === f.bytes),
    );
    add(
      "diag_env",
      envJson !== null && envJson.appVersion === version && envJson.packaged === true && typeof envJson.platform === "string",
    );
    if (opts.macosCopy) add("diag_env_platform_macos", envJson !== null && envJson.platform === "darwin");
    add(
      "diag_snapshot",
      snapJson !== null &&
        snapJson.app &&
        snapJson.app.version === version &&
        typeof snapJson.selected_desktop === "string" &&
        snapJson.selected_desktop.startsWith("vdmcp-") &&
        snapJson.selected_desktop === state?.selected_desktop,
    );
    add(
      "diag_history",
      histJson !== null && histJson.schema === 1 && Array.isArray(histJson.entries) && histJson.count === histJson.entries.length,
    );
    add("diag_main_log", Buffer.isBuffer(byName["main.log"]) && byName["main.log"].length > 0);
    add("diag_no_secrets", parsed !== null && !hasUnredactedSecret(envJson) && !hasUnredactedSecret(snapJson));
    diagDetail = parsed
      ? {
          path: path.basename(zipPath),
          bytes: zipBuf.length,
          entries: parsed.entries.map((e) => ({ name: e.name, bytes: e.bytes })),
        }
      : null;
  } else {
    add("known_kind", false);
  }

  const names = Object.keys(checks);
  const failed = names.filter((n) => !checks[n]);
  return {
    label,
    kind,
    mode,
    base,
    passed: failed.length === 0,
    total: names.length,
    failed,
    checks,
    steps,
    note: typeof prelude?.note === "string" ? prelude.note : null,
    copy: prelude?.copy && typeof prelude.copy === "object" ? prelude.copy : null,
    diag: kind === "diag" ? diagDetail : null,
    state: state
      ? {
          theme: state.theme,
          version: state.version,
          selected_desktop: state.selected_desktop ?? null,
          windows: state.windows ?? 0,
          shot: state.shot ?? null,
          shot_seq: state.shot_seq ?? 0,
          controls: state.controls ?? null,
          task: state.task
            ? {
                task_id: state.task.task_id ?? null,
                desktop: state.task.desktop ?? null,
                state: state.task.state ?? null,
                last_run: state.task.last_run ?? null,
                shot: state.task.shot ?? null,
                sse_state: state.task.sse_state ?? "unknown",
                sse_events: state.task.sse_events ?? 0,
                reconcile_count: state.task.reconcile_count ?? 0,
                history_count: state.task.history_count ?? 0,
                last_rerun: state.task.last_rerun ?? null,
                last_resume: state.task.last_resume ?? null,
                tasks_len: Array.isArray(state.task.tasks) ? state.task.tasks.length : 0,
              }
            : null,
        }
      : null,
    png: png ? { width: png.width, height: png.height, bytes: png.bytes } : null,
  };
}

/** Parse `label:kind:mode:base` (base may contain `:` only on Windows paths; split from the left, max 4). */
export function parseRunSpec(spec) {
  const parts = String(spec).split(":");
  if (parts.length < 4) return null;
  const [label, kind, mode, ...rest] = parts;
  const base = rest.join(":");
  if (!["main", "task", "diag", "rerun", "resume"].includes(kind) || !["light", "dark"].includes(mode) || !base) return null;
  return { label, kind, mode, base };
}

export function summarize(results, version) {
  const runs = results.map((r) => ({
    label: r.label,
    kind: r.kind,
    mode: r.mode,
    passed: r.passed,
    checks_total: r.total,
    checks_failed: r.failed,
  }));
  const total = results.reduce((n, r) => n + r.total, 0);
  const failed = results.reduce((n, r) => n + r.failed.length, 0);
  return {
    version,
    passed: results.length > 0 && results.every((r) => r.passed),
    runs: results.length,
    checks_total: total,
    checks_failed: failed,
    summary: runs,
  };
}

function parseArgs(argv) {
  const out = { version: "", runs: [], out: null, minWidth: 1000, minHeight: 600, macosCopy: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--version") out.version = argv[++i] ?? "";
    else if (a === "--run") out.runs.push(argv[++i] ?? "");
    else if (a === "--out") out.out = argv[++i] ?? null;
    else if (a === "--min-width") out.minWidth = Number(argv[++i]) || 1000;
    else if (a === "--min-height") out.minHeight = Number(argv[++i]) || 600;
    else if (a === "--macos-copy") out.macosCopy = true;
    else if (a === "--help" || a === "-h") {
      console.log(
        "usage: verify-packaged-e2e.mjs --version <ver> --run <label>:<main|task|diag|rerun|resume>:<light|dark>:<base> [...] [--out <json>] [--min-width N] [--min-height N] [--macos-copy]",
      );
      process.exit(0);
    } else {
      console.error(`unknown argument: ${a}`);
      process.exit(2);
    }
  }
  return out;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.version) {
    console.error("--version is required");
    process.exit(2);
  }
  if (args.runs.length === 0) {
    console.error("at least one --run is required");
    process.exit(2);
  }
  const runs = [];
  for (const spec of args.runs) {
    const parsed = parseRunSpec(spec);
    if (!parsed) {
      console.error(`bad --run spec: ${spec}`);
      process.exit(2);
    }
    runs.push(parsed);
  }
  const results = runs.map((r) =>
    verifyRun(r, args.version, { minWidth: args.minWidth, minHeight: args.minHeight, macosCopy: args.macosCopy }),
  );
  for (const r of results) {
    const mark = r.passed ? "PASS" : "FAIL";
    console.log(`packaged e2e ${r.label}: ${mark} (${r.total - r.failed.length}/${r.total} checks)`);
    if (!r.passed) console.log(`  failed: ${r.failed.join(", ")}`);
  }
  const summary = summarize(results, args.version);
  console.log(`packaged e2e: ${summary.passed ? "PASS" : "FAIL"} ${summary.checks_total - summary.checks_failed}/${summary.checks_total} checks`);
  if (args.out) {
    fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
    fs.writeFileSync(args.out, JSON.stringify({ ...summary, details: results }, null, 2) + "\n", "utf8");
  }
  process.exit(summary.passed ? 0 : 1);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
