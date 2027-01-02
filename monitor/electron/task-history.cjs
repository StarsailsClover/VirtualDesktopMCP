// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 16: persisted task history for the monitor.
//
// The harness keeps tasks in memory only, so closing the monitor (and with it
// the spawn of `vdmcp-harness`) forgets every finished plan. This store keeps
// the last MAX_ENTRIES finished runs (completed / failed / cancelled) on disk
// as one small JSON file in the user's app-data directory, written atomically
// (temp file + rename). It lives in the main process only; the renderer talks
// to it through three frozen IPC handlers (`vdmcp:history:list|record|clear`).
//
// Entries are sanitised field by field before they are stored or returned and
// de-duplicated by their finished-run signature (desktop + task + run summary),
// so repeated polls / refreshes / reloads never create duplicates. Two harness
// sessions reuse the same `task-N` ids and differ by the desktop name (which
// embeds the harness pid), hence the desktop part of the key.

"use strict";

const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");

const MAX_ENTRIES = 50;
const MAX_STORE_BYTES = 2 * 1024 * 1024;
const MAX_GOAL = 200;
const MAX_ID = 80;
const MAX_OP = 64;
const MAX_ERROR = 300;
// Alpha 30: the run's plan is kept with the entry so a history row can be
// re-run. Bounded so 50 entries stay well under MAX_STORE_BYTES.
const MAX_PLAN_STEPS = 256;
const MAX_PLAN_BYTES = 16384;

function clampInt(value, min, max, fallback) {
  const n = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(n)) return fallback;
  const i = Math.trunc(n);
  return Math.min(max, Math.max(min, i));
}

function cleanText(value, max) {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

function sanitizeFailedStep(raw) {
  if (!raw || typeof raw !== "object") return null;
  const op = cleanText(raw.op, MAX_OP);
  if (!op) return null;
  // Alpha 17: the failing step's error message. Older Alpha 16 records did
  // not carry one, so a missing / non-string value becomes null.
  const error = cleanText(raw.error, MAX_ERROR);
  return { index: clampInt(raw.index, 0, 100000, 0), op, error: error || null };
}

/**
 * Alpha 30: whitelist + normalise the plan saved with a finished run.
 * Returns a fresh JSON-cloned array of step objects (each with a non-empty
 * `op` string) or null when the value is missing / malformed / over budget.
 * Step arguments are kept verbatim (text / path whitespace is meaningful).
 */
function sanitizePlan(raw) {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_PLAN_STEPS) return null;
  for (const step of raw) {
    if (!step || typeof step !== "object" || Array.isArray(step)) return null;
  }
  let text;
  try {
    text = JSON.stringify(raw);
  } catch {
    return null;
  }
  if (typeof text !== "string" || text.length > MAX_PLAN_BYTES) return null;
  let cloned;
  try {
    cloned = JSON.parse(text);
  } catch {
    return null;
  }
  if (!Array.isArray(cloned) || cloned.length !== raw.length) return null;
  for (const step of cloned) {
    if (!step || typeof step !== "object" || Array.isArray(step)) return null;
    if (typeof step.op !== "string" || !step.op.trim() || step.op.length > MAX_OP) return null;
  }
  return cloned;
}

/** Refresh a stored failed step with a newer error message when one arrives. */
function mergeFailedStep(prev, next) {
  if (!prev) return next;
  if (!next) return prev;
  if (prev.index !== next.index || prev.op !== next.op) return prev;
  return { index: prev.index, op: prev.op, error: next.error || prev.error || null };
}

/** Whitelist + normalise one entry coming from the renderer or from disk. */
function sanitizeEntry(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const task_id = cleanText(raw.task_id, MAX_ID);
  if (!task_id) return null;
  const ok = raw.ok === true;
  const cancelled = !ok && raw.cancelled === true;
  const id = typeof raw.id === "string" && /^[A-Za-z0-9_-]{4,64}$/.test(raw.id) ? raw.id : "";
  const recorded_at = clampInt(raw.recorded_at, 0, 8640000000000000, Date.now());
  return {
    id,
    task_id,
    goal: cleanText(raw.goal, MAX_GOAL),
    desktop: cleanText(raw.desktop, 120),
    ok,
    cancelled,
    executed: clampInt(raw.executed, 0, 100000, 0),
    total: clampInt(raw.total, 0, 100000, 0),
    ms: clampInt(raw.ms, 0, 1000000000, 0),
    failed_step: ok || cancelled ? null : sanitizeFailedStep(raw.failed_step),
    // Alpha 30: plan of the run (null for legacy records / invalid payloads).
    plan: sanitizePlan(raw.plan),
    recorded_at,
  };
}

/** Signature of one finished run (id / time excluded on purpose). */
function entryKey(e) {
  const fs = e.failed_step ? `${e.failed_step.index}:${e.failed_step.op}` : "";
  return [e.desktop || "", e.task_id, e.ms || 0, e.executed || 0, e.total || 0, e.ok ? 1 : 0, e.cancelled ? 1 : 0, fs].join("|");
}

/** Read the store; a missing, unreadable or corrupt file yields an empty list. */
function loadHistory(file) {
  let raw;
  try {
    // Alpha 21: bounded store read; an oversized/corrupt file falls back to empty.
    if (fs.statSync(file).size > MAX_STORE_BYTES) return [];
    raw = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch {
    return [];
  }
  const list = Array.isArray(raw) ? raw : raw && Array.isArray(raw.entries) ? raw.entries : [];
  const seen = new Set();
  const out = [];
  for (const item of list) {
    const e = sanitizeEntry(item);
    if (!e) continue;
    if (!e.id) e.id = crypto.randomUUID();
    if (seen.has(e.id)) continue;
    seen.add(e.id);
    out.push(e);
    if (out.length >= MAX_ENTRIES) break;
  }
  return out;
}

/** Atomic write: temp file in the same directory, then rename over the store. */
function saveHistory(file, entries) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify({ version: 1, entries }, null, 2) + "\n", "utf8");
  fs.renameSync(tmp, file);
}

/**
 * Record one finished run. Returns `{ok, added, entry, entries}`; the list is
 * newest first and capped at MAX_ENTRIES. Seeing the same finished run again
 * returns `added: false` and only refreshes its label (keeps id + timestamp).
 */
function recordHistory(file, raw) {
  const entry = sanitizeEntry(raw);
  if (!entry) {
    return { ok: false, error: "历史记录格式无效", entries: loadHistory(file) };
  }
  const entries = loadHistory(file);
  const key = entryKey(entry);
  const i = entries.findIndex((e) => entryKey(e) === key);
  let added = false;
  let saved;
  if (i >= 0) {
    const prev = entries[i];
    saved = {
      ...prev,
      goal: entry.goal || prev.goal,
      desktop: entry.desktop || prev.desktop,
      // goal may have been renamed in the live task after the run was first
      // observed; keep the first timestamp but always take the newer label.
      // Alpha 17: backfill the failure reason for records saved without one.
      failed_step: prev.ok || prev.cancelled ? null : mergeFailedStep(prev.failed_step, entry.failed_step),
      // Alpha 30: keep an existing plan when the newer record has none, and
      // backfill / refresh it when the newer record carries a valid one.
      plan: entry.plan ?? prev.plan ?? null,
    };
    entries[i] = saved;
  } else {
    saved = { ...entry, id: entry.id || crypto.randomUUID() };
    entries.unshift(saved);
    added = true;
  }
  const trimmed = entries.slice(0, MAX_ENTRIES);
  try {
    saveHistory(file, trimmed);
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err), entries };
  }
  return { ok: true, added, entry: saved, entries: trimmed };
}

/** Remove the store file; a missing file is already "cleared". */
function clearHistory(file) {
  try {
    fs.rmSync(file, { force: true });
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err), entries: loadHistory(file) };
  }
  return { ok: true, entries: [] };
}

// ── Alpha 18: history export (JSON / CSV) ─────────────────────────────
//
// The export is a snapshot of the whole store (newest first, already
// sanitised — never the renderer's filtered view). Files are written next to
// the store's `exports/` directory (or `VDMCP_MONITOR_EXPORT_DIR` /
// `<userData>/exports`, picked by main.cjs); nothing is deleted by 清空.

const EXPORT_FORMATS = ["json", "csv"];
const CSV_COLUMNS = [
  "recorded_at",
  "recorded_at_ms",
  "day",
  "state",
  "task_id",
  "goal",
  "desktop",
  "executed",
  "total",
  "ms",
  "failed_index",
  "failed_op",
  "failed_error",
  // Alpha 30: number of stored plan steps (0 when the record has no plan).
  "plan_steps",
];

function pad2(n, width = 2) {
  return String(n).padStart(width, "0");
}

/** Local calendar day `YYYY-MM-DD` for a timestamp. */
function localDay(ms) {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

/** Local timestamp used in export filenames: `YYYYMMDD-HHmmss-SSS`. */
function exportStamp(ms) {
  const d = new Date(ms);
  return (
    `${d.getFullYear()}${pad2(d.getMonth() + 1)}${pad2(d.getDate())}-` +
    `${pad2(d.getHours())}${pad2(d.getMinutes())}${pad2(d.getSeconds())}-${pad2(d.getMilliseconds(), 3)}`
  );
}

/** Machine-readable run state: completed / cancelled / failed. */
function exportState(e) {
  return e.ok ? "completed" : e.cancelled ? "cancelled" : "failed";
}

/** RFC 4180 cell: quote only when the value holds a comma, quote or newline. */
function csvCell(value) {
  const s = value === null || value === undefined ? "" : String(value);
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** CSV text: UTF-8 BOM + header + one CRLF-terminated row per entry. */
function toCsv(entries) {
  const lines = [CSV_COLUMNS.join(",")];
  for (const e of entries) {
    const f = e.failed_step || null;
    lines.push(
      [
        e.recorded_at ? new Date(e.recorded_at).toISOString() : "",
        e.recorded_at ?? "",
        localDay(e.recorded_at),
        exportState(e),
        e.task_id || "",
        e.goal || "",
        e.desktop || "",
        e.executed ?? 0,
        e.total ?? 0,
        e.ms ?? 0,
        f ? f.index : "",
        f ? f.op : "",
        f ? f.error || "" : "",
        Array.isArray(e.plan) ? e.plan.length : 0,
      ]
        .map(csvCell)
        .join(","),
    );
  }
  return "\uFEFF" + lines.join("\r\n") + "\r\n";
}

/**
 * Build an export payload without touching the disk.
 * Returns `{format, filename, mime, count, content}` or `null` for a bad format.
 */
function buildExport(entries, format, now = Date.now()) {
  const fmt = typeof format === "string" ? format.trim().toLowerCase() : "";
  if (!EXPORT_FORMATS.includes(fmt)) return null;
  const list = Array.isArray(entries) ? entries : [];
  const base = `task-history-${exportStamp(now)}`;
  if (fmt === "json") {
    const body = {
      version: 1,
      exported_at: new Date(now).toISOString(),
      count: list.length,
      entries: list,
    };
    return {
      format: fmt,
      filename: `${base}.json`,
      mime: "application/json",
      count: list.length,
      content: JSON.stringify(body, null, 2) + "\n",
    };
  }
  return {
    format: fmt,
    filename: `${base}.csv`,
    mime: "text/csv",
    count: list.length,
    content: toCsv(list),
  };
}

/**
 * Write the whole store to `exportDir / task-history-YYYYMMDD-HHmmss-SSS.<ext>`.
 * Only `json` and `csv` are accepted (the renderer cannot pick paths).
 * A filename collision gets a `-2`, `-3`, … suffix.
 */
function exportHistory(file, format, options = {}) {
  const fmt = typeof format === "string" ? format.trim().toLowerCase() : "";
  if (!EXPORT_FORMATS.includes(fmt)) {
    return { ok: false, error: `不支持的导出格式：${String(format)}（仅支持 json / csv）` };
  }
  const exportDir = options && typeof options.exportDir === "string" ? options.exportDir : "";
  if (!exportDir) return { ok: false, error: "未配置导出目录" };
  const now = options && Number.isFinite(options.now) ? options.now : Date.now();
  const entries = loadHistory(file);
  const built = buildExport(entries, fmt, now);
  try {
    fs.mkdirSync(exportDir, { recursive: true });
    let filename = built.filename;
    let target = path.join(exportDir, filename);
    for (let n = 2; fs.existsSync(target); n++) {
      filename = built.filename.replace(/(\.[a-z]+)$/, `-${n}$1`);
      target = path.join(exportDir, filename);
    }
    fs.writeFileSync(target, built.content, "utf8");
    return { ok: true, format: fmt, path: target, filename, count: built.count };
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
}

module.exports = {
  MAX_ENTRIES,
  MAX_STORE_BYTES,
  MAX_PLAN_STEPS,
  MAX_PLAN_BYTES,
  EXPORT_FORMATS,
  CSV_COLUMNS,
  sanitizePlan,
  sanitizeEntry,
  entryKey,
  mergeFailedStep,
  loadHistory,
  saveHistory,
  recordHistory,
  clearHistory,
  localDay,
  exportState,
  toCsv,
  buildExport,
  exportHistory,
};