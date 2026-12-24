// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 16/17: unit tests for the main-process task-history store.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const store = require("../electron/task-history.cjs");

function tmpFile() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vdmcp-history-"));
  return path.join(dir, "task-history.json");
}

const okRun = {
  task_id: "task-1",
  goal: "点 Increment",
  desktop: "vdmcp-100-0",
  ok: true,
  cancelled: false,
  executed: 2,
  total: 2,
  ms: 1234,
  failed_step: { index: 0, op: "expect" }, // dropped: ok runs never carry a failed step
};

const failRun = {
  task_id: "task-2",
  goal: "失败计划",
  desktop: "vdmcp-100-0",
  ok: false,
  cancelled: false,
  executed: 2,
  total: 2,
  ms: 900,
  failed_step: { index: 1, op: "expect", error: 'no control shows text "X"' },
};

test("missing store reads as an empty list and clear is idempotent", () => {
  const file = tmpFile();
  assert.deepEqual(store.loadHistory(file), []);
  assert.deepEqual(store.clearHistory(file), { ok: true, entries: [] });
  assert.deepEqual(store.clearHistory(file), { ok: true, entries: [] });
});

test("records finished runs newest first with generated ids and sanitised fields", () => {
  const file = tmpFile();
  const a = store.recordHistory(file, okRun);
  assert.equal(a.ok, true);
  assert.equal(a.added, true);
  assert.match(a.entry.id, /^[A-Za-z0-9_-]{4,64}$/);
  assert.equal(a.entry.failed_step, null);
  const b = store.recordHistory(file, failRun);
  assert.equal(b.added, true);
  assert.deepEqual(b.entry.failed_step, { index: 1, op: "expect", error: 'no control shows text "X"' });
  assert.deepEqual(b.entries.map((e) => e.task_id), ["task-2", "task-1"]);
  const onDisk = JSON.parse(fs.readFileSync(file, "utf8"));
  assert.equal(onDisk.version, 1);
  assert.deepEqual(onDisk.entries.map((e) => e.task_id), ["task-2", "task-1"]);
});

test("same finished run is deduplicated; label updates keep id and timestamp", () => {
  const file = tmpFile();
  const first = store.recordHistory(file, okRun);
  const again = store.recordHistory(file, okRun);
  assert.equal(again.added, false);
  assert.equal(again.entries.length, 1);
  assert.equal(again.entry.id, first.entry.id);
  assert.equal(again.entry.recorded_at, first.entry.recorded_at);
  const renamed = store.recordHistory(file, { ...okRun, goal: "新名字" });
  assert.equal(renamed.added, false);
  assert.equal(renamed.entries.length, 1);
  assert.equal(renamed.entry.id, first.entry.id);
  assert.equal(renamed.entry.goal, "新名字");
});

test("a new run of the same task (or a new harness session) is a separate entry", () => {
  const file = tmpFile();
  store.recordHistory(file, okRun);
  // same task id, later run with a different duration
  store.recordHistory(file, { ...okRun, ms: 4321 });
  // same task id / summary after a harness restart: different private desktop
  store.recordHistory(file, { ...okRun, desktop: "vdmcp-200-0" });
  assert.equal(store.loadHistory(file).length, 3);
});

test("cancelled runs keep no failed step; invalid payloads are rejected", () => {
  const file = tmpFile();
  const c = store.recordHistory(file, { ...failRun, cancelled: true });
  assert.equal(c.ok, true);
  assert.equal(c.entry.cancelled, true);
  assert.equal(c.entry.failed_step, null);
  for (const bad of [null, undefined, 42, "task-1", [], { goal: "no id" }, { task_id: "   " }]) {
    const r = store.recordHistory(file, bad);
    assert.equal(r.ok, false);
    assert.equal(r.entries.length, 1);
  }
});

test("history is capped at MAX_ENTRIES and survives a corrupt file", () => {
  const file = tmpFile();
  for (let i = 0; i < store.MAX_ENTRIES + 5; i++) {
    store.recordHistory(file, { ...okRun, task_id: `task-${i}`, ms: 100 + i });
  }
  const list = store.loadHistory(file);
  assert.equal(list.length, store.MAX_ENTRIES);
  assert.equal(list[0].task_id, `task-${store.MAX_ENTRIES + 4}`);
  assert.equal(list.at(-1).task_id, "task-5");
  fs.writeFileSync(file, "{not json", "utf8");
  assert.deepEqual(store.loadHistory(file), []);
  assert.equal(store.recordHistory(file, okRun).ok, true);
  assert.equal(store.loadHistory(file).length, 1);
});

test("failure reason is capped, optional for legacy records and backfilled on dedupe", () => {
  const file = tmpFile();
  const long = "x".repeat(400);
  const first = store.recordHistory(file, { ...failRun, failed_step: { index: 1, op: "expect", error: `  ${long}  ` } });
  assert.equal(first.entry.failed_step.error.length, 300);
  assert.equal(first.entry.failed_step.error, "x".repeat(300));

  // legacy Alpha 16 record: no error field on disk
  fs.writeFileSync(
    file,
    JSON.stringify({ version: 1, entries: [{ ...first.entry, id: "legacy-1", failed_step: { index: 1, op: "expect" } }] }),
    "utf8",
  );
  const legacy = store.loadHistory(file);
  assert.equal(legacy.length, 1);
  assert.deepEqual(legacy[0].failed_step, { index: 1, op: "expect", error: null });

  // re-recording the same run fills the missing reason but keeps id + time
  const back = store.recordHistory(file, failRun);
  assert.equal(back.added, false);
  assert.equal(back.entry.id, "legacy-1");
  assert.equal(back.entry.recorded_at, first.entry.recorded_at);
  assert.equal(back.entry.failed_step.error, 'no control shows text "X"');

  // non-string reasons never leak into the store
  const odd = store.recordHistory(file, { ...failRun, task_id: "task-9", failed_step: { index: 0, op: "launch", error: { nope: 1 } } });
  assert.equal(odd.entry.failed_step.error, null);
});
