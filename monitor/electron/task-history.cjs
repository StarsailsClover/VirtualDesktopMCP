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
const MAX_GOAL = 200;
const MAX_ID = 80;
const MAX_OP = 64;
const MAX_ERROR = 300;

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

module.exports = {
  MAX_ENTRIES,
  sanitizeEntry,
  entryKey,
  mergeFailedStep,
  loadHistory,
  saveHistory,
  recordHistory,
  clearHistory,
};