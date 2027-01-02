// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// VirtualDesktopMCP monitor — Electron main process.
//
// The shell follows the PrimaFrame Quantum on Electron conventions:
//   main (windows, protocol, privileges) → preload (frozen bridge) → renderer.
// The main process is the only place that spawns `vdmcp-mcp`; the renderer
// talks to it through one validated IPC channel (`vdmcp:call`).
//
// Security defaults: contextIsolation, sandbox, no nodeIntegration, no
// webviews, no popups, navigation locked to the app URL, all permission
// requests denied.

"use strict";

const { app, BrowserWindow, ipcMain, nativeTheme, session } = require("electron");
const fs = require("node:fs");
const path = require("node:path");
const util = require("node:util");
const { McpStdioClient, resolveServerPath, resolveHarnessPath } = require("./mcp-client.cjs");
const { HarnessHttpClient } = require("./harness-http.cjs");
const taskHistory = require("./task-history.cjs");
const diagnostics = require("./diagnostics.cjs");
const { isTrustedSender: isTrustedSenderEvent, isTrustedFrameUrl } = require("./policy.cjs");

const DEV_URL = process.env.VDMCP_MONITOR_DEV_URL || "";
const REPO_ROOT = path.resolve(__dirname, "..", "..");
const INDEX_HTML = path.join(__dirname, "..", "dist", "index.html");
const RUNTIME_ICON = path.join(__dirname, "icon.png");
const SMOKE_OUT = process.env.VDMCP_MONITOR_SMOKE_OUT || "";

// Alpha 29: in-memory ring of the last main-process console lines, shipped in
// the diagnostics bundle. Console output itself is untouched (smoke prelude
// lines still go to stdout).
const logRing = diagnostics.createLogRing();
// Always seed the ring so an exported main.log is never empty (the smoke
// prelude's own stdout lines are only logged after the prelude returns).
logRing.push("info", `vdmcp-monitor ${app.getVersion()} boot pid=${process.pid} platform=${process.platform} electron=${process.versions.electron ?? "-"}`);
for (const level of ["log", "info", "warn", "error"]) {
  const orig = console[level].bind(console);
  console[level] = (...args) => {
    try {
      logRing.push(level, util.format(...args));
    } catch {
      /* never break logging */
    }
    orig(...args);
  };
}

// electron-builder ships `vdmcp-mcp` and `vdmcp-harness` as extraResources in
// `<resources>/bin`; in a packaged app that directory is their home. During
// development (and `electron .`) the binaries are resolved from the repo's
// target/ tree instead, with `$VDMCP_MCP_SERVER` / `$VDMCP_HARNESS_SERVER`
// always taking precedence.
const RESOURCES_DIR = app.isPackaged ? process.resourcesPath : null;
const BINARY_LOOKUP = { repoRoot: REPO_ROOT, resourcesDir: RESOURCES_DIR };

if (process.env.VDMCP_MONITOR_DISABLE_GPU === "1") {
  app.disableHardwareAcceleration();
}

// Alpha 21: Chromium sandbox is mandatory for every renderer; the preload only
// uses contextBridge / ipcRenderer, which work inside the sandbox.
app.enableSandbox();

/** Whitelist: renderer-side op name → `vdmcp-mcp` tool + allowed argument keys. */
const OPS = {
  status: { tool: "vd_status", keys: [] },
  list: { tool: "vd_list", keys: [] },
  open: { tool: "vd_open", keys: ["name"] },
  attach: { tool: "vd_attach", keys: ["desktop"] },
  windows: { tool: "vd_windows", keys: ["desktop"] },
  launch: { tool: "vd_launch", keys: ["desktop", "path", "args", "cwd", "wait", "timeout_ms"] },
  screenshot: { tool: "vd_screenshot", keys: ["window", "desktop"] },
  scan: { tool: "vd_scan", keys: ["window", "desktop", "max_controls"] },
  find: { tool: "vd_find", keys: ["window", "query", "desktop", "max_controls"] },
  act: { tool: "vd_act", keys: ["window", "query", "action", "text", "desktop", "settle_ms", "verify_ms", "max_controls"] },
  input: { tool: "vd_input", keys: ["window", "kind", "x", "y", "button", "text", "key", "desktop"] },
  close: { tool: "vd_close", keys: ["pid", "desktop"] },
  closeDesktop: { tool: "vd_close_desktop", keys: ["desktop", "kill_processes"] },
};

/**
 * Task console whitelist: renderer-side op → `vdmcp-harness` tool + allowed keys.
 * `run` gets a longer timeout because a plan executes many desktop steps in one call.
 */
const TASK_OPS = {
  start: { tool: "vd_task_start", keys: ["goal", "desktop", "out_dir"], timeoutMs: 60000 },
  run: { tool: "vd_task_run", keys: ["task_id", "plan", "continue_on_error", "wait"], timeoutMs: 240000 },
  // Alpha 12: `wait:false` background runs are awaited through `vd_task_wait`.
  wait: { tool: "vd_task_wait", keys: ["task_id", "timeout_ms"], timeoutMs: 120000 },
  step: { tool: "vd_task_step", keys: ["task_id", "step"], timeoutMs: 90000 },
  status: { tool: "vd_task_status", keys: ["task_id"], timeoutMs: 30000 },
  // Alpha 14: rename a task's goal/label (allowed while its plan runs).
  rename: { tool: "vd_task_rename", keys: ["task_id", "goal"], timeoutMs: 15000 },
  // Alpha 15: change the concurrency cap at runtime (1–16).
  setmax: { tool: "vd_task_set_max_running", keys: ["max_running"], timeoutMs: 15000 },
  screenshot: { tool: "vd_task_screenshot", keys: ["task_id"], timeoutMs: 60000 },
  close: { tool: "vd_task_close", keys: ["task_id"], timeoutMs: 60000 },
};

let mainWindow = null;
let client = null;
let harness = null;

function getClient() {
  if (client) return client;
  const serverPath = resolveServerPath(BINARY_LOOKUP);
  if (!serverPath) {
    throw new Error(
      "找不到 vdmcp-mcp 可执行文件：请先 cargo build --workspace，或设置环境变量 VDMCP_MCP_SERVER。",
    );
  }
  client = new McpStdioClient(serverPath, [], { clientVersion: app.getVersion() });
  return client;
}

/** Alpha 20: forward one sanitised harness event to the renderer. */
function sendHarnessEvent(payload) {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  mainWindow.webContents.send("vdmcp:harness:event", payload);
}

function getHarness() {
  if (harness) return harness;
  const harnessPath = resolveHarnessPath(BINARY_LOOKUP);
  if (!harnessPath) {
    throw new Error(
      "找不到 vdmcp-harness 可执行文件：请先 cargo build --workspace，或设置环境变量 VDMCP_HARNESS_SERVER。",
    );
  }
  // Pin the inner server to the same vdmcp-mcp binary the shell resolved.
  const serverPath = resolveServerPath(BINARY_LOOKUP);
  const args = serverPath ? ["--server", serverPath] : [];
  // Alpha 20: run the harness over Streamable HTTP on an ephemeral loopback
  // port (random bearer token in env) so the monitor can keep the session's
  // SSE stream open and receive task/cap notifications instead of polling.
  harness = new HarnessHttpClient(harnessPath, args, {
    expectedServer: "vdmcp-harness",
    label: "vdmcp-harness",
    clientVersion: app.getVersion(),
    onNotification(method, params) {
      if (method === "notifications/vdmcp/task") {
        const evt = {
          kind: "task",
          event: typeof params.event === "string" ? params.event : "",
          task_id: typeof params.task_id === "string" ? params.task_id : "",
        };
        if (params.task && typeof params.task === "object") evt.task = params.task;
        if (params.step && typeof params.step === "object") evt.step = params.step;
        sendHarnessEvent(evt);
      } else if (method === "notifications/vdmcp/cap") {
        sendHarnessEvent({
          kind: "cap",
          max_running: Number(params.max_running) || 0,
          running_count: Number(params.running_count) || 0,
        });
      }
    },
    onState(state) {
      sendHarnessEvent({ kind: "link", state });
    },
  });
  return harness;
}

function stopClients() {
  if (harness) {
    harness.stop();
    harness = null;
  }
  if (client) {
    client.stop();
    client = null;
  }
}

/**
 * Alpha 16: where the persisted task history lives.
 *  - `VDMCP_MONITOR_HISTORY_FILE` always wins (used by the two-phase E2E so
 *    both processes share one store).
 *  - In smoke mode each run gets its own store next to the screenshot, so
 *    layout smoke runs never touch the user's real history.
 *  - Otherwise `<userData>/task-history.json`.
 */
function historyFile() {
  const override = process.env.VDMCP_MONITOR_HISTORY_FILE || "";
  if (override) return path.resolve(override);
  if (SMOKE_OUT) return SMOKE_OUT.replace(/\.png$/i, "") + ".history.json";
  return path.join(app.getPath("userData"), "task-history.json");
}

/**
 * Alpha 18: where 导出 JSON / 导出 CSV writes its snapshot.
 *  - `VDMCP_MONITOR_EXPORT_DIR` always wins (E2E checks the directory).
 *  - In smoke mode exports sit next to the screenshot (`<out>/exports`).
 *  - Otherwise `<userData>/exports`.
 */
function historyExportDir() {
  const override = process.env.VDMCP_MONITOR_EXPORT_DIR || "";
  if (override) return path.resolve(override);
  if (SMOKE_OUT) return path.join(path.dirname(SMOKE_OUT), "exports");
  return path.join(app.getPath("userData"), "exports");
}

function appUrl() {
  return DEV_URL || "file://" + INDEX_HTML.replace(/\\/g, "/");
}

function isTrustedSender(event) {
  // Alpha 21: exact top-level frame URL check (replaces prefix/suffix matching).
  return isTrustedSenderEvent(event, { devUrl: DEV_URL, appUrl: appUrl() });
}

function isAllowedNavigation(url) {
  return isTrustedFrameUrl(url, { devUrl: DEV_URL, appUrl: appUrl() });
}

function pickArgs(keys, raw) {
  const out = {};
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return out;
  for (const key of keys) {
    if (raw[key] !== undefined && raw[key] !== null) out[key] = raw[key];
  }
  return out;
}

ipcMain.handle("vdmcp:call", async (event, op, args) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用" };
  const spec = typeof op === "string" && Object.prototype.hasOwnProperty.call(OPS, op) ? OPS[op] : null;
  if (!spec) return { ok: false, error: `未知操作：${String(op)}` };
  try {
    const reply = await getClient().callTool(spec.tool, pickArgs(spec.keys, args));
    return { ok: true, data: reply.data, image: reply.image };
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
});

ipcMain.handle("vdmcp:task", async (event, op, args) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用" };
  const spec = typeof op === "string" && Object.prototype.hasOwnProperty.call(TASK_OPS, op) ? TASK_OPS[op] : null;
  if (!spec) return { ok: false, error: `未知任务操作：${String(op)}` };
  try {
    const reply = await getHarness().callTool(spec.tool, pickArgs(spec.keys, args), spec.timeoutMs);
    return { ok: true, data: reply.data, image: reply.image };
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err) };
  }
});

// Alpha 20: the renderer may mount after the harness link is already up
// (first task-tab click triggers the status call). Let it read the current
// transport state once instead of waiting for a link event that already fired.
ipcMain.handle("vdmcp:harness:state", (event) => {
  if (!isTrustedSender(event)) return "unknown";
  return harness ? harness.sseState : "unknown";
});

ipcMain.handle("vdmcp:env", (event) => {
  if (!isTrustedSender(event)) return null;
  return {
    appVersion: app.getVersion(),
    electron: process.versions.electron,
    chrome: process.versions.chrome,
    node: process.versions.node,
    platform: process.platform,
    serverPath: resolveServerPath(BINARY_LOOKUP),
    harnessPath: resolveHarnessPath(BINARY_LOOKUP),
    packaged: app.isPackaged,
    resourcesDir: RESOURCES_DIR,
  };
});

// Alpha 16: persisted task history (completed / failed / cancelled runs).
ipcMain.handle("vdmcp:history:list", (event) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用", entries: [] };
  return { ok: true, entries: taskHistory.loadHistory(historyFile()) };
});

ipcMain.handle("vdmcp:history:record", (event, entry) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用", entries: [] };
  return taskHistory.recordHistory(historyFile(), entry);
});

ipcMain.handle("vdmcp:history:clear", (event) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用", entries: [] };
  return taskHistory.clearHistory(historyFile());
});

// Alpha 18: export the whole store as JSON or CSV (fixed export directory,
// format whitelist; the renderer never supplies a path/filename).
ipcMain.handle("vdmcp:history:export", (event, format) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用" };
  return taskHistory.exportHistory(historyFile(), format, { exportDir: historyExportDir() });
});

/** Alpha 29: main-process environment block of the diagnostics bundle. */
function diagnosticsEnv() {
  return {
    appVersion: app.getVersion(),
    electron: process.versions.electron ?? null,
    chrome: process.versions.chrome ?? null,
    node: process.versions.node ?? null,
    v8: process.versions.v8 ?? null,
    platform: process.platform,
    arch: process.arch,
    packaged: app.isPackaged,
    serverPath: resolveServerPath(BINARY_LOOKUP),
    harnessPath: resolveHarnessPath(BINARY_LOOKUP),
    resourcesDir: RESOURCES_DIR,
    userData: app.getPath("userData"),
    exportDir: historyExportDir(),
    historyFile: historyFile(),
    smoke: !!SMOKE_OUT,
    pid: process.pid,
    logLines: logRing.stats().count,
    logDropped: logRing.stats().dropped,
  };
}

// Alpha 29: diagnostics bundle (fixed export directory + fixed file names;
// the renderer only supplies a sanitized, size-bounded UI snapshot).
ipcMain.handle("vdmcp:diagnostics:export", (event, snapshot) => {
  if (!isTrustedSender(event)) return { ok: false, error: "拒绝来自不受信任页面的调用" };
  logRing.push("info", "diagnostics export requested");
  const result = diagnostics.exportDiagnostics({
    env: diagnosticsEnv(),
    snapshot: snapshot ?? {},
    historyEntries: taskHistory.loadHistory(historyFile()),
    logs: logRing.lines(),
    outDir: historyExportDir(),
  });
  if (result.ok) logRing.push("info", `diagnostics bundle written: ${result.filename} (${result.bytes} bytes)`);
  else logRing.push("warn", `diagnostics bundle failed: ${result.error}`);
  return result;
});

function createWindow() {
  // Optional size override (used by layout smoke runs): VDMCP_MONITOR_WINDOW_SIZE=1280x800
  const sizeMatch = /^(\d{3,5})x(\d{3,5})$/i.exec(process.env.VDMCP_MONITOR_WINDOW_SIZE || "");
  const win = new BrowserWindow({
    width: sizeMatch ? Number(sizeMatch[1]) : 1440,
    height: sizeMatch ? Number(sizeMatch[2]) : 900,
    minWidth: 1120,
    minHeight: 720,
    show: false,
    autoHideMenuBar: true,
    backgroundColor: nativeTheme.shouldUseDarkColors ? "#101216" : "#f5f3ef",
    title: "VirtualDesktopMCP · 监视台",
    icon: fs.existsSync(RUNTIME_ICON) ? RUNTIME_ICON : undefined,
    webPreferences: {
      preload: path.join(__dirname, "preload.cjs"),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      nodeIntegrationInSubFrames: false,
      allowRunningInsecureContent: false,
      webSecurity: true,
      webviewTag: false,
      spellcheck: false,
      // Alpha 14: the live stage (1.2 s) and the task console poll (300 ms)
      // must keep their cadence even while the window is covered by another
      // app; Chromium otherwise throttles timers of occluded windows to 1 s.
      backgroundThrottling: false,
    },
  });

  win.once("ready-to-show", () => win.show());

  // Navigation lock: only the app's own URL may load; redirects to anything
  // else are blocked too. Popups and webviews are always denied (Alpha 21:
  // no automatic shell.openExternal from renderer-controlled URLs).
  win.webContents.on("will-attach-webview", (event) => {
    event.preventDefault();
  });
  const guardNavigation = (event, url) => {
    if (!isAllowedNavigation(url)) event.preventDefault();
  };
  win.webContents.on("will-navigate", guardNavigation);
  win.webContents.on("will-redirect", guardNavigation);
  win.webContents.setWindowOpenHandler(() => ({ action: "deny" }));

  if (DEV_URL) {
    win.loadURL(DEV_URL);
  } else {
    win.loadFile(INDEX_HTML);
  }

  if (SMOKE_OUT) {
    const preludePath = process.env.VDMCP_MONITOR_SMOKE_PRELUDE || "";
    // The prelude runs after every did-finish-load; it may return
    // `{ reload: { delay } }` to have the renderer reloaded once more (used by
    // state-recovery scenarios, capped at 3 reloads).
    let preludeReloads = 0;
    let nextDelay = null;
    let smokeRunning = false;
    // Smoke hygiene: close tasks owned by the harness first (they close their
    // desktops through the inner server), then any desktops this run created,
    // so no target process outlives the monitor — on success AND on failure.
    const smokeCleanup = async () => {
      try {
        if (harness) {
          const ts = await harness.callTool("vd_task_status", {});
          for (const t of ts.data?.tasks ?? []) {
            await harness.callTool("vd_task_close", { task_id: t.task_id });
          }
        }
      } catch (cleanupErr) {
        console.error("smoke harness cleanup:", cleanupErr && cleanupErr.message ? cleanupErr.message : cleanupErr);
      }
      try {
        if (client) {
          const st = await client.callTool("vd_status", {});
          for (const d of st.data?.desktops ?? []) {
            await client.callTool("vd_close_desktop", { desktop: d.name, kill_processes: true });
          }
        }
      } catch (cleanupErr) {
        console.error("smoke cleanup:", cleanupErr && cleanupErr.message ? cleanupErr.message : cleanupErr);
      }
      stopClients();
    };
    const runSmoke = async () => {
      if (smokeRunning) return;
      smokeRunning = true;
      const delay = nextDelay ?? Number(process.env.VDMCP_MONITOR_SMOKE_DELAY || "1500");
      nextDelay = null;
      try {
        await new Promise((resolve) => setTimeout(resolve, delay));
        let preludeResult;
        if (preludePath) {
          // Optional renderer-side script (async IIFE) that drives the real UI
          // through DOM clicks before the screenshot is taken.
          const optsRaw = process.env.VDMCP_MONITOR_SMOKE_OPTS || "{}";
          const code = `window.__VDMCP_SMOKE_PRELUDE_OPTS__ = ${optsRaw};\n` + fs.readFileSync(preludePath, "utf8");
          preludeResult = await win.webContents.executeJavaScript(code, true);
          if (preludeResult !== undefined) {
            console.log("smoke prelude:", typeof preludeResult === "string" ? preludeResult : JSON.stringify(preludeResult));
          }
        }
        if (preludeResult && typeof preludeResult === "object" && preludeResult.reload) {
          if (preludeReloads >= 3) throw new Error("smoke prelude: 重载次数超过上限");
          preludeReloads += 1;
          nextDelay = Number(preludeResult.reload.delay) || 1200;
          smokeRunning = false;
          console.log(`smoke prelude: reload #${preludeReloads}`);
          win.webContents.reload();
          return;
        }
        const info = await win.webContents.executeJavaScript(
          "window.__VDMCP_SMOKE__ ? JSON.stringify(window.__VDMCP_SMOKE__()) : null",
        );
        // capturePage() occasionally throws `UnknownVizError` on a real desktop when
// the window was just occluded / GPU-composited; retry briefly instead of
// failing the whole smoke run after the prelude already succeeded.
        let image;
        for (let attempt = 0; ; attempt++) {
          try {
            image = await win.webContents.capturePage();
            break;
          } catch (captureErr) {
            if (attempt >= 5) throw captureErr;
            await new Promise((resolve) => setTimeout(resolve, 350));
          }
        }
        fs.writeFileSync(SMOKE_OUT, image.toPNG());
        if (info && process.env.VDMCP_MONITOR_SMOKE_INFO) {
          fs.writeFileSync(process.env.VDMCP_MONITOR_SMOKE_INFO, info, "utf8");
        }
        await smokeCleanup();
        app.exit(0);
      } catch (err) {
        console.error("monitor smoke failed:", err);
        await smokeCleanup();
        app.exit(1);
      }
    };
    win.webContents.on("did-finish-load", () => {
      void runSmoke();
    });
  }

  mainWindow = win;
  win.on("closed", () => {
    if (mainWindow === win) mainWindow = null;
  });
  return win;
}

const gotLock = app.requestSingleInstanceLock();
if (!gotLock) {
  app.quit();
} else {
  app.on("second-instance", () => {
    if (mainWindow) {
      if (mainWindow.isMinimized()) mainWindow.restore();
      mainWindow.focus();
    }
  });

  app.whenReady().then(() => {
    const ses = session.defaultSession;
    ses.setPermissionRequestHandler((_wc, _permission, callback) => callback(false));
    ses.setPermissionCheckHandler(() => false);
    if (typeof ses.setDevicePermissionHandler === "function") ses.setDevicePermissionHandler(() => false);
    createWindow();
    app.on("activate", () => {
      if (BrowserWindow.getAllWindows().length === 0) createWindow();
    });
  });

  app.on("window-all-closed", () => {
    if (process.platform !== "darwin") app.quit();
  });

  app.on("before-quit", () => {
    stopClients();
  });
}