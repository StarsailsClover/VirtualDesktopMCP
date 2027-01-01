#!/usr/bin/env node
// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Headless layout smoke for the Electron monitor:
//   npm run build && npm run smoke
// Launches the real main/preload/renderer under Electron (xvfb on a display-less
// Linux box), lets the UI connect to whatever `vdmcp-mcp` can be resolved,
// writes a screenshot + a compact state snapshot, then exits.
//
// Options: --out <png>        screenshot path (default docs/evidence/alpha5/monitor-smoke.png)
//          --delay <ms>       wait before the prelude / capture (default 2600)
//          --gpu              keep hardware acceleration (default: disabled for headless)
//          --prelude <file>   renderer-side script (async IIFE) driving the real UI before capture
//          --target <exe>     executable passed to the prelude as opts.target
//          --mode <name>      mode passed to the prelude as opts.mode (e.g. light / dark)

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const here = path.dirname(fileURLToPath(import.meta.url));
const monitorDir = path.resolve(here, "..");
const repoRoot = path.resolve(monitorDir, "..");
const electronPath = require("electron");

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

const out = path.resolve(
  arg("--out", process.env.VDMCP_MONITOR_SMOKE_OUT || path.join(repoRoot, "docs", "evidence", "alpha5", "monitor-smoke.png")),
);
const infoPath = out.replace(/\.png$/i, "") + ".json";
const delay = arg("--delay", "2600");
const useGpu = process.argv.includes("--gpu");
const prelude = arg("--prelude", "");
const target = arg("--target", "");
const mode = arg("--mode", "light");
if (prelude && !fs.existsSync(path.resolve(prelude))) {
  console.error(`prelude 脚本不存在：${prelude}`);
  process.exit(2);
}

if (!fs.existsSync(path.join(monitorDir, "dist", "index.html"))) {
  console.error("dist/index.html 不存在，请先在 monitor/ 下执行 npm run build");
  process.exit(2);
}
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.rmSync(out, { force: true });
fs.rmSync(infoPath, { force: true });

const env = {
  ...process.env,
  VDMCP_MONITOR_SMOKE_OUT: out,
  VDMCP_MONITOR_SMOKE_INFO: infoPath,
  VDMCP_MONITOR_SMOKE_DELAY: String(delay),
  VDMCP_MONITOR_DISABLE_GPU: useGpu ? "0" : "1",
};
if (prelude) {
  env.VDMCP_MONITOR_SMOKE_PRELUDE = path.resolve(prelude);
  env.VDMCP_MONITOR_SMOKE_OPTS = JSON.stringify({ target, mode });
}
delete env.VDMCP_MONITOR_DEV_URL;

let command = electronPath;
// Alpha 21: app.enableSandbox() is mandatory in main.cjs. On Windows, combining
// it with an explicit --no-sandbox flag crashes Chromium (0xC0000005) before the
// window is created, so only Linux headless/CI runs disable the OS sandbox.
let args = [monitorDir, "--disable-dev-shm-usage"];
if (process.platform === "linux") args.push("--no-sandbox");
if (process.platform === "linux" && !env.DISPLAY) {
  command = "xvfb-run";
  args = ["-a", "-s", "-screen 0 1440x900x24", electronPath, ...args];
}

const res = spawnSync(command, args, { cwd: monitorDir, env, encoding: "utf8", timeout: 180000 });

if (res.stdout && res.stdout.trim()) process.stdout.write(res.stdout);
// Electron logs noisy GPU/DBus warnings on headless Linux; only show stderr on failure.
if (res.error || res.status !== 0 || !fs.existsSync(out)) {
  if (res.stderr) process.stderr.write(res.stderr);
  console.error(`smoke 失败：status=${res.status} signal=${res.signal} error=${res.error?.message ?? "无"}`);
  process.exit(1);
}

const info = fs.existsSync(infoPath) ? JSON.parse(fs.readFileSync(infoPath, "utf8")) : null;
const png = fs.readFileSync(out);
const width = png.readUInt32BE(16);
const height = png.readUInt32BE(20);
console.log(JSON.stringify({ ok: true, screenshot: out, bytes: png.length, width, height, state: info }, null, 2));