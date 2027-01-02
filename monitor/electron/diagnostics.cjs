// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 29: monitor diagnostics bundle.
//
// Pure Node (no Electron imports) so `node --test` and
// `scripts/verify-packaged-e2e.mjs` can load it directly. A bundle is one
// stored (uncompressed) ZIP with five fixed entries:
//
//   manifest.json      schema, tool, app version, platform, file sizes
//   env.json           main-process environment (paths, versions, flags)
//   snapshot.json      renderer UI snapshot (sanitized, size-bounded)
//   task-history.json  persisted task history entries
//   main.log           last main-process console lines (ring buffer)
//
// The renderer never supplies a path or a filename: the export always lands
// in the directory picked by the main process (`<userData>/exports`, smoke
// mode `<out>/exports`, or `VDMCP_MONITOR_EXPORT_DIR`).

"use strict";

const fs = require("node:fs");
const path = require("node:path");

const BUNDLE_SCHEMA = 1;
const BUNDLE_TOOL = "vdmcp-monitor";
const BUNDLE_ENTRY_NAMES = ["manifest.json", "env.json", "snapshot.json", "task-history.json", "main.log"];

const MAX_SNAPSHOT_BYTES = 256 * 1024;
const MAX_ARRAY_ITEMS = 100;
const MAX_STRING_CHARS = 2000;
const MAX_DEPTH = 6;

const MAX_LOG_LINES = 2000;
const MAX_LOG_BYTES = 512 * 1024;
const MAX_LOG_LINE_CHARS = 2000;

const SECRET_KEY = /(token|secret|password|passwd|authorization|cookie|api[_-]?key|credential)/i;
const REDACTED = "[redacted]";

// ── ring buffer of main-process console lines ─────────────────────────────

function createLogRing(opts = {}) {
  const maxLines = Math.max(1, Number(opts.maxLines) || MAX_LOG_LINES);
  const maxBytes = Math.max(256, Number(opts.maxBytes) || MAX_LOG_BYTES);
  const maxLineChars = Math.max(80, Number(opts.maxLineChars) || MAX_LOG_LINE_CHARS);
  const entries = [];
  let bytes = 0;
  let dropped = 0;
  const stripAnsi = (s) => String(s).replace(/\x1b\[[0-9;]*[A-Za-z]/g, "");
  const sizeOf = (e) => Buffer.byteLength(e.text, "utf8") + 40;
  return {
    push(level, text, at = Date.now()) {
      let line = stripAnsi(text);
      if (line.length > maxLineChars) line = line.slice(0, maxLineChars) + "…";
      const entry = { level: String(level || "log"), text: line, at: Number.isFinite(at) ? at : Date.now() };
      entries.push(entry);
      bytes += sizeOf(entry);
      while (entries.length > maxLines || (bytes > maxBytes && entries.length > 1)) {
        const gone = entries.shift();
        bytes -= sizeOf(gone);
        dropped += 1;
      }
    },
    /** One formatted line per entry: `<ISO time> [<level>] <text>`. */
    lines() {
      return entries.map((e) => `${new Date(e.at).toISOString()} [${e.level}] ${e.text}`);
    },
    stats() {
      return { count: entries.length, bytes, dropped };
    },
    clear() {
      entries.length = 0;
      bytes = 0;
      dropped = 0;
    },
  };
}

// ── snapshot sanitizer ───────────────────────────────────────────────────

function sanitizeValue(value, depth, seen) {
  if (value === null || value === undefined) return null;
  const t = typeof value;
  if (t === "boolean") return value;
  if (t === "number") return Number.isFinite(value) ? value : null;
  if (t === "string") {
    return value.length > MAX_STRING_CHARS ? value.slice(0, MAX_STRING_CHARS) + "…" : value;
  }
  if (t !== "object") return undefined;
  if (seen.has(value)) return "[circular]";
  if (depth >= MAX_DEPTH) return "[depth limit]";
  seen.add(value);
  try {
    if (Array.isArray(value)) {
      const out = value.slice(0, MAX_ARRAY_ITEMS).map((v) => sanitizeValue(v, depth + 1, seen));
      if (value.length > MAX_ARRAY_ITEMS) out.push(`…(${value.length - MAX_ARRAY_ITEMS} more)`);
      return out;
    }
    const out = {};
    for (const key of Object.keys(value).slice(0, MAX_ARRAY_ITEMS)) {
      if (SECRET_KEY.test(key)) {
        out[key] = REDACTED;
        continue;
      }
      const v = sanitizeValue(value[key], depth + 1, seen);
      if (v !== undefined) out[key] = v;
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

/**
 * Sanitize an arbitrary renderer-provided JSON value: secret-looking keys are
 * replaced by `[redacted]`, strings/arrays/depth are capped and the serialized
 * result must stay under MAX_SNAPSHOT_BYTES.
 * Returns `{ok: true, value}` or `{ok: false, error}`.
 */
function sanitizeSnapshot(input, opts = {}) {
  const maxBytes = Number(opts.maxBytes) || MAX_SNAPSHOT_BYTES;
  if (input === null || typeof input !== "object" || Array.isArray(input)) {
    return { ok: false, error: "快照必须是 JSON 对象" };
  }
  let value;
  let text;
  try {
    value = sanitizeValue(input, 0, new Set());
    text = JSON.stringify(value, null, 2) + "\n";
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
  if (Buffer.byteLength(text, "utf8") > maxBytes) {
    return { ok: false, error: `快照超过 ${maxBytes} 字节上限` };
  }
  return { ok: true, value, bytes: Buffer.byteLength(text, "utf8") };
}

// ── stored ZIP writer / reader (no compression, no external deps) ────────

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function dosDateTime(now) {
  const d = new Date(now);
  const year = Math.max(1980, d.getFullYear());
  const time = ((d.getHours() & 31) << 11) | ((d.getMinutes() & 63) << 5) | (Math.floor(d.getSeconds() / 2) & 31);
  const date = (((year - 1980) & 127) << 9) | (((d.getMonth() + 1) & 15) << 5) | (d.getDate() & 31);
  return { time, date };
}

/**
 * Build a stored ZIP archive from `[{name, data}]` (data: string | Buffer).
 * UTF-8 file names (general-purpose flag bit 11), fixed DOS timestamp.
 */
function zipStore(files, now = Date.now()) {
  if (!Array.isArray(files) || files.length === 0) throw new Error("zipStore: no files");
  if (files.length > 0xffff) throw new Error("zipStore: too many files");
  const { time, date } = dosDateTime(now);
  const chunks = [];
  const central = [];
  let offset = 0;
  for (const f of files) {
    const nameBuf = Buffer.from(String(f.name), "utf8");
    const data = Buffer.isBuffer(f.data) ? f.data : Buffer.from(String(f.data), "utf8");
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(0, 8);
    local.writeUInt16LE(time, 10);
    local.writeUInt16LE(date, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    local.writeUInt16LE(0, 28);
    chunks.push(local, nameBuf, data);
    const cd = Buffer.alloc(46);
    cd.writeUInt32LE(0x02014b50, 0);
    cd.writeUInt16LE(20, 4);
    cd.writeUInt16LE(20, 6);
    cd.writeUInt16LE(0x0800, 8);
    cd.writeUInt16LE(0, 10);
    cd.writeUInt16LE(time, 12);
    cd.writeUInt16LE(date, 14);
    cd.writeUInt32LE(crc, 16);
    cd.writeUInt32LE(data.length, 20);
    cd.writeUInt32LE(data.length, 24);
    cd.writeUInt16LE(nameBuf.length, 28);
    cd.writeUInt16LE(0, 30);
    cd.writeUInt16LE(0, 32);
    cd.writeUInt16LE(0, 34);
    cd.writeUInt16LE(0, 36);
    cd.writeUInt32LE(0, 38);
    cd.writeUInt32LE(offset, 42);
    central.push(cd, nameBuf);
    if (offset + 30 + nameBuf.length + data.length > 0xffffffff) throw new Error("zipStore: archive too large");
    offset += 30 + nameBuf.length + data.length;
  }
  const centralBuf = Buffer.concat(central);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...chunks, centralBuf, eocd]);
}

/**
 * Parse a stored ZIP written by `zipStore`. Returns
 * `{entries: [{name, bytes, crc, data}]}` or null when the buffer is not a
 * valid archive (bad signature, non-stored method, CRC mismatch, truncated).
 */
function parseStoreZip(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 22) return null;
  let eocd = -1;
  const minPos = Math.max(0, buf.length - 22 - 0xffff);
  for (let i = buf.length - 22; i >= minPos; i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) return null;
  const count = buf.readUInt16LE(eocd + 10);
  const cdSize = buf.readUInt32LE(eocd + 12);
  const cdOffset = buf.readUInt32LE(eocd + 16);
  if (count === 0 || cdOffset + cdSize > eocd) return null;
  const entries = [];
  let pos = cdOffset;
  for (let n = 0; n < count; n++) {
    if (pos + 46 > eocd || buf.readUInt32LE(pos) !== 0x02014b50) return null;
    const method = buf.readUInt16LE(pos + 10);
    const crc = buf.readUInt32LE(pos + 16);
    const compSize = buf.readUInt32LE(pos + 20);
    const nameLen = buf.readUInt16LE(pos + 28);
    const extraLen = buf.readUInt16LE(pos + 30);
    const commentLen = buf.readUInt16LE(pos + 32);
    const localOffset = buf.readUInt32LE(pos + 42);
    if (method !== 0) return null;
    if (pos + 46 + nameLen > eocd) return null;
    const name = buf.slice(pos + 46, pos + 46 + nameLen).toString("utf8");
    if (localOffset + 30 > cdOffset || buf.readUInt32LE(localOffset) !== 0x04034b50) return null;
    const localNameLen = buf.readUInt16LE(localOffset + 26);
    const localExtraLen = buf.readUInt16LE(localOffset + 28);
    const dataStart = localOffset + 30 + localNameLen + localExtraLen;
    const dataEnd = dataStart + compSize;
    if (dataEnd > cdOffset) return null;
    const data = buf.slice(dataStart, dataEnd);
    if (crc32(data) !== crc) return null;
    entries.push({ name, bytes: data.length, crc, data });
    pos += 46 + nameLen + extraLen + commentLen;
  }
  return { entries };
}

// ── bundle build / write ─────────────────────────────────────────────────

/** Local filename stamp `YYYYMMDD-HHmmss-SSS` (same shape as history exports). */
function bundleStamp(now = Date.now()) {
  const d = new Date(now);
  const p = (n, w = 2) => String(n).padStart(w, "0");
  return (
    `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}` +
    `-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${p(d.getMilliseconds(), 3)}`
  );
}

/**
 * Build the bundle in memory.
 * Options: `{env, snapshot, historyEntries, logs, now}`.
 * Returns `{ok: true, filename, buffer, entries, bytes}` or `{ok: false, error}`.
 */
function buildBundle(options = {}) {
  const now = Number.isFinite(options.now) ? options.now : Date.now();
  const cleanEnv = sanitizeSnapshot(options.env ?? {});
  if (!cleanEnv.ok) return { ok: false, error: `env 无效：${cleanEnv.error}` };
  const cleanSnap = sanitizeSnapshot(options.snapshot ?? {});
  if (!cleanSnap.ok) return { ok: false, error: `snapshot 无效：${cleanSnap.error}` };
  const historyEntries = Array.isArray(options.historyEntries) ? options.historyEntries : [];
  const logs = Array.isArray(options.logs) ? options.logs.filter((l) => typeof l === "string") : [];
  const iso = new Date(now).toISOString();
  const payload = [
    { name: "env.json", data: JSON.stringify(cleanEnv.value, null, 2) + "\n" },
    { name: "snapshot.json", data: JSON.stringify(cleanSnap.value, null, 2) + "\n" },
    {
      name: "task-history.json",
      data:
        JSON.stringify({ schema: 1, exported_at: iso, count: historyEntries.length, entries: historyEntries }, null, 2) + "\n",
    },
    { name: "main.log", data: logs.length ? logs.join("\n") + "\n" : "" },
  ];
  const manifest = {
    schema: BUNDLE_SCHEMA,
    tool: BUNDLE_TOOL,
    version: typeof cleanEnv.value.appVersion === "string" ? cleanEnv.value.appVersion : null,
    generated_at: iso,
    platform: typeof cleanEnv.value.platform === "string" ? cleanEnv.value.platform : null,
    files: payload.map((f) => ({ name: f.name, bytes: Buffer.byteLength(f.data, "utf8") })),
  };
  const manifestFile = { name: "manifest.json", data: JSON.stringify(manifest, null, 2) + "\n" };
  const files = [manifestFile, ...payload];
  let buffer;
  try {
    buffer = zipStore(files, now);
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
  return {
    ok: true,
    filename: `vdmcp-diagnostics-${bundleStamp(now)}.zip`,
    buffer,
    bytes: buffer.length,
    entries: files.map((f) => ({ name: f.name, bytes: Buffer.byteLength(f.data, "utf8") })),
  };
}

/**
 * Build + write the bundle into `outDir` (fixed filename; collisions get a
 * `-2`, `-3`, … suffix; written temp-then-rename).
 */
function exportDiagnostics(options = {}) {
  const outDir = typeof options.outDir === "string" ? options.outDir : "";
  if (!outDir) return { ok: false, error: "未配置导出目录" };
  const built = buildBundle(options);
  if (!built.ok) return built;
  try {
    fs.mkdirSync(outDir, { recursive: true });
    let filename = built.filename;
    let target = path.join(outDir, filename);
    for (let n = 2; fs.existsSync(target); n++) {
      filename = built.filename.replace(/\.zip$/, `-${n}.zip`);
      target = path.join(outDir, filename);
    }
    const tmp = target + ".tmp";
    fs.writeFileSync(tmp, built.buffer);
    fs.renameSync(tmp, target);
    return { ok: true, path: target, filename, bytes: built.bytes, entries: built.entries };
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
}

module.exports = {
  BUNDLE_SCHEMA,
  BUNDLE_TOOL,
  BUNDLE_ENTRY_NAMES,
  MAX_SNAPSHOT_BYTES,
  MAX_LOG_LINES,
  MAX_LOG_BYTES,
  REDACTED,
  createLogRing,
  sanitizeSnapshot,
  crc32,
  zipStore,
  parseStoreZip,
  bundleStamp,
  buildBundle,
  exportDiagnostics,
};
