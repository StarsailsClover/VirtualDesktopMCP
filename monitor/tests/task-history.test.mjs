// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 16/17/18: unit tests for the main-process task-history store and its
// JSON / CSV export helpers.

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

// ── Alpha 18: export (JSON / CSV) ─────────────────────────────────────

/** Minimal RFC 4180 parser for the CSV round-trip checks. */
function parseCsv(text) {
  const rows = [];
  let row = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i += 1;
        } else {
          quoted = false;
        }
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      quoted = true;
    } else if (ch === ",") {
      row.push(cell);
      cell = "";
    } else if (ch === "\r" && text[i + 1] === "\n") {
      row.push(cell);
      rows.push(row);
      row = [];
      cell = "";
      i += 1;
    } else {
      cell += ch;
    }
  }
  if (cell.length || row.length) {
    row.push(cell);
    rows.push(row);
  }
  return rows;
}

test("JSON export snapshots the whole store with metadata into a .json file", () => {
  const file = tmpFile();
  store.recordHistory(file, okRun);
  store.recordHistory(file, failRun);
  const dir = path.join(path.dirname(file), "exports");
  const now = Date.UTC(2026, 11, 24, 9, 8, 7, 6);
  const r = store.exportHistory(file, "json", { exportDir: dir, now });
  assert.equal(r.ok, true);
  assert.equal(r.format, "json");
  assert.equal(r.count, 2);
  assert.match(r.filename, /^task-history-\d{8}-\d{6}-\d{3}\.json$/);
  assert.equal(r.path, path.join(dir, r.filename));
  const parsed = JSON.parse(fs.readFileSync(r.path, "utf8"));
  assert.equal(parsed.version, 1);
  assert.equal(parsed.exported_at, new Date(now).toISOString());
  assert.equal(parsed.count, 2);
  assert.deepEqual(parsed.entries.map((e) => e.task_id), ["task-2", "task-1"]);
  assert.equal(parsed.entries[0].failed_step.error, 'no control shows text "X"');
  assert.equal(parsed.entries[1].failed_step, null);
});

test("CSV export has a UTF-8 BOM, CRLF rows, header and RFC 4180 escaping", () => {
  const file = tmpFile();
  store.recordHistory(file, okRun);
  const tricky = {
    ...failRun,
    goal: '点"开始", 然后\n等待',
    failed_step: { index: 1, op: "expect", error: 'no control, "X"\nnext' },
  };
  store.recordHistory(file, tricky);
  const dir = path.join(path.dirname(file), "out");
  const now = new Date(2026, 11, 24, 17, 3, 4, 5).getTime();
  const r = store.exportHistory(file, "csv", { exportDir: dir, now });
  assert.equal(r.ok, true);
  assert.equal(r.format, "csv");
  assert.equal(r.count, 2);
  assert.match(r.filename, /^task-history-\d{8}-\d{6}-\d{3}\.csv$/);
  const raw = fs.readFileSync(r.path, "utf8");
  assert.equal(raw.charCodeAt(0), 0xfeff, "CSV must start with a UTF-8 BOM for spreadsheet apps");
  assert.ok(raw.endsWith("\r\n"));
  assert.ok(raw.includes('"点""开始"", 然后\n等待"'));
  assert.ok(raw.includes('"no control, ""X""\nnext"'));
  const rows = parseCsv(raw.slice(1));
  assert.equal(rows.length, 3);
  assert.deepEqual(rows[0], store.CSV_COLUMNS);
  const [b, a] = rows.slice(1);
  // The day column belongs to the entry's recorded_at, not the export timestamp:
  // assert against the row's own timestamp so the test never depends on "today".
  assert.equal(b[2], store.localDay(Number(b[1])));
  assert.deepEqual(b.slice(3), [
    "failed",
    "task-2",
    '点"开始", 然后\n等待',
    "vdmcp-100-0",
    "2",
    "2",
    "900",
    "1",
    "expect",
    'no control, "X"\nnext',
    "0",
  ]);
  assert.equal(b[0], new Date(Number(b[1])).toISOString());
  assert.deepEqual(a.slice(3), [
    "completed",
    "task-1",
    "点 Increment",
    "vdmcp-100-0",
    "2",
    "2",
    "1234",
    "",
    "",
    "",
    "0",
  ]);
  assert.equal(a[2], store.localDay(Number(a[1])));
});

test("export rejects unknown formats, keeps name collisions unique, allows an empty store and leaves files after clear", () => {
  const file = tmpFile();
  const dir = path.join(path.dirname(file), "exp");
  const now = 1700000000000;
  const empty = store.exportHistory(file, "json", { exportDir: dir, now });
  assert.equal(empty.ok, true);
  assert.equal(empty.count, 0);
  assert.deepEqual(JSON.parse(fs.readFileSync(empty.path, "utf8")).entries, []);

  store.recordHistory(file, okRun);
  const a = store.exportHistory(file, "json", { exportDir: dir, now });
  const b = store.exportHistory(file, "JSON", { exportDir: dir, now });
  assert.equal(a.ok, true);
  assert.equal(b.ok, true);
  assert.notEqual(a.filename, b.filename);
  // `empty` already took the base name for stamp `now`, so a/b get -2 / -3.
  assert.ok(a.filename.endsWith("-2.json"));
  assert.ok(b.filename.endsWith("-3.json"));

  for (const bad of ["xml", "../json", "", null, 42, {}]) {
    const r = store.exportHistory(file, bad, { exportDir: dir });
    assert.equal(r.ok, false);
    assert.match(r.error, /不支持的导出格式|未配置导出目录/);
  }
  assert.equal(store.exportHistory(file, "json", { exportDir: "" }).ok, false);

  store.clearHistory(file);
  assert.equal(fs.existsSync(file), false);
  assert.equal(fs.existsSync(a.path), true, "清空 must not delete exported snapshots");
  assert.equal(fs.existsSync(b.path), true);
});

test("legacy records without a failure reason export null / empty cells", () => {
  const legacy = store.sanitizeEntry({ ...failRun, failed_step: { index: 1, op: "expect" } });
  assert.equal(legacy.failed_step.error, null);
  const now = 1700000001000;
  const j = JSON.parse(store.buildExport([legacy], "json", now).content);
  assert.deepEqual(j.entries[0].failed_step, { index: 1, op: "expect", error: null });
  const csv = store.buildExport([legacy], "csv", now);
  assert.equal(csv.count, 1);
  const lines = csv.content.slice(1).trimEnd().split("\r\n");
  assert.equal(lines.length, 2);
  assert.ok(lines[1].endsWith(",1,expect,,0"), "missing error / missing plan must be empty / 0 CSV cells");
  assert.equal(store.buildExport([], "xml", now), null);
});

test("oversized history store is ignored instead of parsed into memory", () => {
  const file = tmpFile();
  const prefix = '{"version":1,"entries":[]}';
  const padding = " ".repeat(store.MAX_STORE_BYTES + 1 - prefix.length);
  fs.writeFileSync(file, `${prefix}${padding}`, "utf8");
  assert.ok(fs.statSync(file).size > store.MAX_STORE_BYTES);
  assert.deepEqual(store.loadHistory(file), []);
  // A record call rewrites the oversized file atomically back to a small store.
  store.recordHistory(file, okRun);
  assert.equal(store.loadHistory(file).length, 1);
});

test("Alpha 30: a run's plan is sanitized, persisted verbatim and bounded", () => {
  const file = tmpFile();
  const plan = [
    { op: "launch", path: "/usr/bin/say" },
    { op: "windows" },
    { op: "expect", kind: "text", text: "  Count: 1  " },
  ];
  const r = store.recordHistory(file, { ...okRun, plan });
  assert.equal(r.ok, true);
  assert.deepEqual(r.entry.plan, plan, "valid plans are stored; step argument whitespace is kept");
  assert.notEqual(r.entry.plan, plan, "the stored plan must be a fresh clone");
  assert.deepEqual(store.loadHistory(file)[0].plan, plan, "the plan survives a disk round-trip");

  // Legacy record without a plan loads with plan: null.
  fs.writeFileSync(
    file,
    JSON.stringify({ version: 1, entries: [{ ...r.entry, id: "legacy-1", plan: undefined }] }),
    "utf8",
  );
  assert.equal(store.loadHistory(file)[0].plan, null);

  const circular = { op: "x" };
  circular.self = circular;
  const bad = [
    "not array",
    [],
    [null],
    ["launch"],
    [{ path: "/x" }],
    [{ op: "   " }],
    [{ op: "x".repeat(65) }],
    [{ op: "launch" }, 5],
    Array.from({ length: store.MAX_PLAN_STEPS + 1 }, () => ({ op: "windows" })),
    [{ op: "expect", text: "x".repeat(store.MAX_PLAN_BYTES) }],
    [circular],
  ];
  for (const [i, p] of bad.entries()) assert.equal(store.sanitizePlan(p), null, `bad plan #${i}`);
  const max = Array.from({ length: store.MAX_PLAN_STEPS }, () => ({ op: "windows" }));
  assert.equal(store.sanitizePlan(max).length, store.MAX_PLAN_STEPS);

  // An over-budget plan never blocks recording the run — the entry lands with plan: null.
  const r2 = store.recordHistory(file, { ...okRun, task_id: "task-9", plan: bad.at(-2) });
  assert.equal(r2.ok, true);
  assert.equal(r2.entry.plan, null);
});

test("Alpha 30: dedupe backfills and refreshes the plan without changing id or timestamp", () => {
  const file = tmpFile();
  const noPlan = store.recordHistory(file, okRun);
  assert.equal(noPlan.entry.plan, null);
  const plan = [{ op: "launch", path: "/usr/bin/say" }];
  const withPlan = store.recordHistory(file, { ...okRun, plan });
  assert.equal(withPlan.added, false);
  assert.equal(withPlan.entry.id, noPlan.entry.id);
  assert.equal(withPlan.entry.recorded_at, noPlan.entry.recorded_at);
  assert.deepEqual(withPlan.entry.plan, plan);

  // A later record without a plan (e.g. a rename refresh) keeps the stored plan.
  const still = store.recordHistory(file, { ...okRun, goal: "重命名" });
  assert.deepEqual(still.entry.plan, plan);
  assert.equal(still.entry.goal, "重命名");

  const next = [{ op: "windows" }];
  assert.deepEqual(store.recordHistory(file, { ...okRun, plan: next }).entry.plan, next);
  assert.equal(store.loadHistory(file).length, 1);
});

test("Alpha 30: JSON export carries plans and CSV adds a plan_steps column", () => {
  const file = tmpFile();
  const plan = [
    { op: "launch", path: "/usr/bin/say" },
    { op: "windows" },
  ];
  store.recordHistory(file, { ...okRun, plan });
  store.recordHistory(file, { ...failRun }); // no plan
  const entries = store.loadHistory(file);
  const j = JSON.parse(store.buildExport(entries, "json", 1700000000000).content);
  assert.deepEqual(j.entries[1].plan, plan);
  assert.equal(j.entries[0].plan, null);
  const csv = store.buildExport(entries, "csv", 1700000000000);
  const rows = parseCsv(csv.content.slice(1));
  assert.equal(rows[0].at(-1), "plan_steps");
  assert.equal(rows[1].at(-1), "0");
  assert.equal(rows[2].at(-1), "2");
  assert.ok(!csv.content.includes("/usr/bin/say"), "CSV stays a summary; the plan body lives in JSON");
});
