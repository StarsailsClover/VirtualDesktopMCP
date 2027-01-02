// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 29: unit tests for electron/diagnostics.cjs (ring log, snapshot
// sanitizer, stored ZIP writer/reader, bundle build + export).

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const diagnostics = require("../electron/diagnostics.cjs");

const {
  BUNDLE_ENTRY_NAMES,
  REDACTED,
  createLogRing,
  sanitizeSnapshot,
  crc32,
  zipStore,
  parseStoreZip,
  bundleStamp,
  buildBundle,
  exportDiagnostics,
} = diagnostics;

function tmpDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "vdmcp-diag-test-"));
}

test("crc32 matches the standard test vector", () => {
  assert.equal(crc32(Buffer.from("123456789", "utf8")), 0xcbf43926);
  assert.equal(crc32(Buffer.alloc(0)), 0);
});

test("zipStore / parseStoreZip round-trip entries (UTF-8 names, binary, empty)", () => {
  const now = Date.UTC(2027, 0, 2, 12, 0, 0);
  const files = [
    { name: "manifest.json", data: '{"schema":1}\n' },
    { name: "notes/说明.txt", data: Buffer.from("你好，世界", "utf8") },
    { name: "empty.bin", data: Buffer.alloc(0) },
  ];
  const zip = zipStore(files, now);
  const parsed = parseStoreZip(zip);
  assert.ok(parsed, "archive must parse");
  assert.deepEqual(
    parsed.entries.map((e) => e.name),
    files.map((f) => f.name),
  );
  for (let i = 0; i < files.length; i++) {
    const want = Buffer.isBuffer(files[i].data) ? files[i].data : Buffer.from(files[i].data, "utf8");
    assert.deepEqual(parsed.entries[i].data, want);
    assert.equal(parsed.entries[i].bytes, want.length);
    assert.equal(parsed.entries[i].crc, crc32(want));
  }
});

test("parseStoreZip rejects garbage, truncated archives, bad CRC and non-stored methods", () => {
  assert.equal(parseStoreZip(Buffer.from("not a zip at all")), null);
  assert.equal(parseStoreZip(Buffer.alloc(4)), null);
  assert.equal(parseStoreZip(null), null);
  const zip = zipStore([{ name: "a.txt", data: "hello world" }], 1700000000000);
  assert.equal(parseStoreZip(zip.subarray(0, zip.length - 5)), null, "truncated EOCD");
  const corrupt = Buffer.from(zip);
  corrupt[30 + "a.txt".length] ^= 0xff; // first data byte
  assert.equal(parseStoreZip(corrupt), null, "CRC mismatch");
  const deflated = Buffer.from(zip);
  const cdAt = deflated.readUInt32LE(deflated.length - 6);
  deflated.writeUInt16LE(8, cdAt + 10); // central directory method = deflate
  assert.equal(parseStoreZip(deflated), null, "only stored (method 0) is accepted");
});

test("createLogRing caps lines, bytes and line length and strips ANSI", () => {
  const ring = createLogRing({ maxLines: 3, maxBytes: 100000, maxLineChars: 80 });
  for (let i = 0; i < 5; i++) ring.push("info", `line ${i}`);
  assert.deepEqual(
    ring.lines().map((l) => l.replace(/^\S+ /, "")),
    ["[info] line 2", "[info] line 3", "[info] line 4"],
  );
  assert.equal(ring.stats().count, 3);
  assert.equal(ring.stats().dropped, 2);

  ring.clear();
  ring.push("error", "\x1b[31mred\x1b[0m text");
  assert.match(ring.lines()[0], /\[error\] red text$/);
  assert.ok(!ring.lines()[0].includes("\x1b"));

  ring.push("log", "x".repeat(500));
  assert.ok(ring.lines()[1].endsWith("…"));
  assert.ok(ring.lines()[1].length < 200, "long lines are truncated");

  const tiny = createLogRing({ maxLines: 100, maxBytes: 400 });
  for (let i = 0; i < 20; i++) tiny.push("log", `payload-${i}-` + "y".repeat(60));
  assert.ok(tiny.stats().bytes <= 400, "byte cap respected");
  assert.ok(tiny.stats().dropped > 0);
});

test("sanitizeSnapshot redacts secret-looking keys and caps shape/depth", () => {
  const circular = { name: "loop" };
  circular.self = circular;
  const out = sanitizeSnapshot({
    desktop: "vdmcp-1-0",
    token: "abc",
    nested: {
      password: "p",
      Authorization: "Bearer x",
      api_key: "k",
      cookie: "c",
      secretValue: "s",
      ok: true,
    },
    list: Array.from({ length: 120 }, (_, i) => i),
    long: "z".repeat(3000),
    deep: { a: { b: { c: { d: { e: { f: { g: 1 } } } } } } },
    circular,
    fn: () => 1,
  });
  assert.equal(out.ok, true);
  const v = out.value;
  assert.equal(v.desktop, "vdmcp-1-0");
  assert.equal(v.token, REDACTED);
  assert.equal(v.nested.password, REDACTED);
  assert.equal(v.nested.Authorization, REDACTED);
  assert.equal(v.nested.api_key, REDACTED);
  assert.equal(v.nested.cookie, REDACTED);
  assert.equal(v.nested.secretValue, REDACTED);
  assert.equal(v.nested.ok, true);
  assert.equal(v.list.length, 101);
  assert.match(v.list[100], /20 more/);
  assert.ok(v.long.length <= 2001 && v.long.endsWith("…"));
  assert.equal(v.circular.self, "[circular]");
  assert.equal(v.deep.a.b.c.d.e, "[depth limit]");
  assert.equal("fn" in v, false, "functions are dropped");
  assert.ok(!JSON.stringify(v).includes("Bearer x"));
  assert.ok(!JSON.stringify(v).includes('"password": "p"'));
});

test("sanitizeSnapshot rejects non-objects and oversized payloads", () => {
  assert.equal(sanitizeSnapshot(null).ok, false);
  assert.equal(sanitizeSnapshot("str").ok, false);
  assert.equal(sanitizeSnapshot([1, 2]).ok, false);
  assert.equal(sanitizeSnapshot(undefined).ok, false);
  const big = { blob: Array.from({ length: 100 }, () => "q".repeat(2000)) };
  const r = sanitizeSnapshot(big, { maxBytes: 1024 });
  assert.equal(r.ok, false);
  assert.match(r.error, /上限/);
  assert.equal(sanitizeSnapshot({ ok: 1 }, { maxBytes: 1024 }).ok, true);
});

test("buildBundle produces the five fixed entries with a consistent manifest", () => {
  const now = new Date(2027, 0, 2, 12, 34, 56, 789).getTime();
  const built = buildBundle({
    env: { appVersion: "26.0.0-alpha.29", platform: "darwin", token: "should-redact" },
    snapshot: { app: { version: "26.0.0-alpha.29" }, selected_desktop: "vdmcp-12-0", password: "x" },
    historyEntries: [{ task_id: "task-1", ok: true }],
    logs: ["2027-01-02T00:00:00.000Z [log] boot", "2027-01-02T00:00:01.000Z [info] ready"],
    now,
  });
  assert.equal(built.ok, true);
  assert.equal(built.filename, `vdmcp-diagnostics-${bundleStamp(now)}.zip`);
  assert.match(built.filename, /^vdmcp-diagnostics-20270102-123456-789\.zip$/);
  assert.deepEqual(
    built.entries.map((e) => e.name),
    BUNDLE_ENTRY_NAMES,
  );
  assert.equal(built.bytes, built.buffer.length);

  const parsed = parseStoreZip(built.buffer);
  assert.ok(parsed);
  const byName = Object.fromEntries(parsed.entries.map((e) => [e.name, e.data]));
  assert.deepEqual(Object.keys(byName).sort(), [...BUNDLE_ENTRY_NAMES].sort());

  const manifest = JSON.parse(byName["manifest.json"].toString("utf8"));
  assert.equal(manifest.schema, 1);
  assert.equal(manifest.tool, "vdmcp-monitor");
  assert.equal(manifest.version, "26.0.0-alpha.29");
  assert.equal(manifest.platform, "darwin");
  assert.equal(manifest.generated_at, new Date(now).toISOString());
  assert.deepEqual(
    manifest.files.map((f) => f.name),
    ["env.json", "snapshot.json", "task-history.json", "main.log"],
  );
  for (const f of manifest.files) assert.equal(f.bytes, byName[f.name].length, f.name);

  const env = JSON.parse(byName["env.json"].toString("utf8"));
  assert.equal(env.token, REDACTED);
  const snap = JSON.parse(byName["snapshot.json"].toString("utf8"));
  assert.equal(snap.selected_desktop, "vdmcp-12-0");
  assert.equal(snap.password, REDACTED);
  const hist = JSON.parse(byName["task-history.json"].toString("utf8"));
  assert.equal(hist.count, 1);
  assert.equal(hist.entries[0].task_id, "task-1");
  assert.match(byName["main.log"].toString("utf8"), /\[info\] ready\n$/);
});

test("buildBundle rejects invalid env/snapshot and tolerates empty inputs", () => {
  const empty = buildBundle({});
  assert.equal(empty.ok, true);
  const parsed = parseStoreZip(empty.buffer);
  const log = parsed.entries.find((e) => e.name === "main.log");
  assert.equal(log.data.length, 0);
  const hist = JSON.parse(parsed.entries.find((e) => e.name === "task-history.json").data.toString("utf8"));
  assert.equal(hist.count, 0);
  assert.deepEqual(hist.entries, []);

  assert.equal(buildBundle({ snapshot: "oops" }).ok, false);
  const huge = { a: Array.from({ length: 100 }, () => "q".repeat(2000)), b: Array.from({ length: 100 }, () => "q".repeat(2000)) };
  assert.equal(buildBundle({ snapshot: huge }).ok, false);
  assert.equal(buildBundle({ env: [] }).ok, false);
});

test("exportDiagnostics writes into outDir with collision suffixes and never leaks secrets", () => {
  const dir = tmpDir();
  const outDir = path.join(dir, "exports");
  const now = new Date(2027, 0, 2, 12, 0, 0, 1).getTime();
  const opts = {
    env: { appVersion: "26.0.0-alpha.29", platform: "linux" },
    snapshot: { selected_desktop: "vdmcp-7-0", token: "top-secret-value" },
    historyEntries: [],
    logs: ["line"],
    outDir,
    now,
  };
  const first = exportDiagnostics(opts);
  assert.equal(first.ok, true, first.error);
  assert.equal(first.filename, `vdmcp-diagnostics-${bundleStamp(now)}.zip`);
  assert.equal(first.path, path.join(outDir, first.filename));
  assert.equal(fs.statSync(first.path).size, first.bytes);
  const parsed = parseStoreZip(fs.readFileSync(first.path));
  assert.ok(parsed);
  const snap = parsed.entries.find((e) => e.name === "snapshot.json").data.toString("utf8");
  assert.ok(!snap.includes("top-secret-value"));
  assert.match(snap, /\[redacted\]/);
  assert.equal(fs.readdirSync(outDir).filter((f) => f.endsWith(".tmp")).length, 0, "temp file renamed away");

  const second = exportDiagnostics(opts);
  assert.equal(second.ok, true);
  assert.equal(second.filename, first.filename.replace(/\.zip$/, "-2.zip"));
  assert.equal(fs.existsSync(first.path), true, "first bundle kept");
  assert.equal(fs.existsSync(second.path), true);

  const noDir = exportDiagnostics({ ...opts, outDir: "" });
  assert.equal(noDir.ok, false);
  const huge = { a: Array.from({ length: 100 }, () => "q".repeat(2000)), b: Array.from({ length: 100 }, () => "q".repeat(2000)) };
  const tooBig = exportDiagnostics({ ...opts, snapshot: huge });
  assert.equal(tooBig.ok, false);
  assert.equal(fs.readdirSync(outDir).length, 2, "failed exports leave no files");
});
