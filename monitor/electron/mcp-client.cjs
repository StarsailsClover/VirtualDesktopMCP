// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Minimal stdio MCP client for Electron's main process (Node, CommonJS).
// Newline-delimited JSON-RPC 2.0: requests carry an integer id, responses are
// matched by id, notifications from the server are ignored.

"use strict";

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const DEFAULT_PROTOCOL = "2025-06-18";
/** Alpha 21: cap one stdio JSON-RPC line so a broken/hostile child cannot exhaust main-process memory. */
const MAX_STDIO_LINE_BYTES = 16 * 1024 * 1024;
const DEFAULT_TIMEOUT_MS = 60000;

function findBinary(env, platform, repoRoot, envKey, stem, resourcesDir) {
  const exe = platform === "win32" ? `${stem}.exe` : stem;
  const candidates = [];
  if (env[envKey]) candidates.push(env[envKey]);
  // Packaged app: electron-builder ships the binaries as extraResources under
  // `<resources>/bin`; keep `<resources>/<exe>` as a fallback layout.
  if (resourcesDir) {
    candidates.push(path.join(resourcesDir, "bin", exe));
    candidates.push(path.join(resourcesDir, exe));
  }
  if (repoRoot) {
    candidates.push(path.join(repoRoot, "target", "release", exe));
    candidates.push(path.join(repoRoot, "target", "debug", exe));
  }
  for (const candidate of candidates) {
    try {
      if (fs.existsSync(candidate)) return candidate;
    } catch {
      /* keep looking */
    }
  }
  return null;
}

/** Pick the `vdmcp-mcp` executable: $VDMCP_MCP_SERVER, then packaged resources, then repo target/ builds. */
function resolveServerPath(options = {}) {
  const env = options.env || process.env;
  const platform = options.platform || process.platform;
  return findBinary(env, platform, options.repoRoot, "VDMCP_MCP_SERVER", "vdmcp-mcp", options.resourcesDir);
}

/** Pick the `vdmcp-harness` executable: $VDMCP_HARNESS_SERVER, then packaged resources, then repo target/ builds. */
function resolveHarnessPath(options = {}) {
  const env = options.env || process.env;
  const platform = options.platform || process.platform;
  return findBinary(env, platform, options.repoRoot, "VDMCP_HARNESS_SERVER", "vdmcp-harness", options.resourcesDir);
}

/**
 * Normalise a `tools/call` result object:
 *   { content: [{type:"text", text}, {type:"image", data, mimeType}], isError }
 * → { data: <parsed JSON or raw text>, image: <data URL or null> }
 * Throws an Error carrying the server's message when isError is true.
 */
function normalizeToolResult(result) {
  if (!result || typeof result !== "object") {
    throw new Error("empty tool result");
  }
  const content = Array.isArray(result.content) ? result.content : [];
  const textBlock = content.find((b) => b && b.type === "text");
  const imageBlock = content.find((b) => b && b.type === "image" && typeof b.data === "string");
  const text = textBlock && typeof textBlock.text === "string" ? textBlock.text : "";
  let data = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = text;
    }
  }
  const image = imageBlock
    ? `data:${imageBlock.mimeType || "image/png"};base64,${imageBlock.data}`
    : null;
  if (result.isError) {
    const message = typeof data === "string" ? data : text || JSON.stringify(data ?? "tool failed");
    const err = new Error(message);
    err.toolError = true;
    throw err;
  }
  return { data, image };
}

class McpStdioClient {
  /**
   * @param {string} command
   * @param {string[]} args
   * @param {{ clientName?: string, clientVersion?: string, timeoutMs?: number, expectedServer?: string, label?: string }} [options]
   *   `expectedServer` is checked against `serverInfo.name` during the handshake; `label` is used in diagnostics.
   */
  constructor(command, args = [], options = {}) {
    this.command = command;
    this.args = args;
    this.clientName = options.clientName || "vdmcp-monitor";
    this.clientVersion = options.clientVersion || "26.0.0-alpha.24";
    this.timeoutMs = options.timeoutMs || DEFAULT_TIMEOUT_MS;
    this.expectedServer = options.expectedServer || "vdmcp-mcp";
    this.label = options.label || this.expectedServer;
    this.env = options.env || null;
    this.child = null;
    this.nextId = 0;
    this.pending = new Map();
    this.buffer = "";
    this.serverInfo = null;
    this.stderrTail = "";
    this.startPromise = null;
  }

  get running() {
    return !!this.child && this.child.exitCode === null && !this.child.killed;
  }

  /** Spawn the server (if needed) and perform the MCP handshake once. */
  async ensure() {
    if (this.running && this.serverInfo) return this.serverInfo;
    if (!this.startPromise) {
      this.startPromise = this._start().finally(() => {
        this.startPromise = null;
      });
    }
    return this.startPromise;
  }

  async _start() {
    const child = spawn(this.command, this.args, {
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true,
      env: this.env ? { ...process.env, ...this.env } : process.env,
    });
    this.child = child;
    this.buffer = "";
    this.stderrTail = "";

    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => this._onData(chunk));
    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk) => {
      this.stderrTail = (this.stderrTail + chunk).slice(-2000);
    });
    child.on("error", (err) => {
      if (this.child === child) {
        this.child = null;
        this.serverInfo = null;
      }
      this._failAll(new Error(`无法启动 ${this.label}：${err.message}`));
    });
    child.on("exit", (code, signal) => {
      // A stop() / protocol abort may already have detached this child; a
      // newer child must not lose its pending requests to the old exit.
      if (this.child !== child) return;
      const tail = this.stderrTail.trim();
      this._failAll(new Error(`${this.label} 已退出（code=${code ?? "null"} signal=${signal ?? "null"}）${tail ? "：" + tail : ""}`));
      this.child = null;
      this.serverInfo = null;
    });

    try {
      const init = await this.request("initialize", {
        protocolVersion: DEFAULT_PROTOCOL,
        capabilities: {},
        clientInfo: { name: this.clientName, version: this.clientVersion },
      });
      if (!init || init.serverInfo?.name !== this.expectedServer) {
        throw new Error(`意外的内部 MCP 服务器：${JSON.stringify(init?.serverInfo ?? init)}`);
      }
      this.serverInfo = init.serverInfo;
      this.notify("notifications/initialized");
      return this.serverInfo;
    } catch (err) {
      // Handshake failed: make sure no half-initialised child lingers so a later retry starts clean.
      if (this.child === child && child.exitCode === null) {
        try {
          child.kill();
        } catch {
          /* already gone */
        }
      }
      if (this.child === child) this.child = null;
      this.serverInfo = null;
      throw err;
    }
  }

  _onData(chunk) {
    this.buffer += chunk;
    let at;
    while ((at = this.buffer.indexOf("\n")) !== -1) {
      if (at > MAX_STDIO_LINE_BYTES) {
        this.buffer = "";
        this._abortOversizedOutput("输出单行");
        return;
      }
      const line = this.buffer.slice(0, at).trim();
      this.buffer = this.buffer.slice(at + 1);
      if (!line) continue;
      let msg;
      try {
        msg = JSON.parse(line);
      } catch {
        continue; // ignore non-JSON noise
      }
      if (msg && typeof msg.id === "number" && this.pending.has(msg.id)) {
        const entry = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        clearTimeout(entry.timer);
        if (msg.error) {
          entry.reject(new Error(`${entry.method} 失败（${msg.error.code}）：${msg.error.message}`));
        } else {
          entry.resolve(msg.result ?? null);
        }
      }
    }
    if (this.buffer.length > MAX_STDIO_LINE_BYTES) {
      this.buffer = "";
      this._abortOversizedOutput("输出未换行内容");
    }
  }

  _abortOversizedOutput(what) {
    const child = this.child;
    if (this.child === child) {
      this.child = null;
      this.serverInfo = null;
    }
    this._failAll(new Error(`${this.label} ${what}超过上限（${MAX_STDIO_LINE_BYTES} bytes），已终止子进程`));
    if (child && child.exitCode === null) {
      try {
        child.kill();
      } catch {
        /* already gone */
      }
    }
  }

  _failAll(err) {
    for (const [id, entry] of this.pending) {
      clearTimeout(entry.timer);
      this.pending.delete(id);
      entry.reject(err);
    }
  }

  _write(message) {
    if (!this.running || !this.child?.stdin) {
      throw new Error(`${this.label} 未运行`);
    }
    this.child.stdin.write(JSON.stringify(message) + "\n");
  }

  notify(method, params) {
    const message = { jsonrpc: "2.0", method };
    if (params !== undefined) message.params = params;
    this._write(message);
  }

  request(method, params, timeoutMs = this.timeoutMs) {
    return new Promise((resolve, reject) => {
      this.nextId += 1;
      const id = this.nextId;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) {
          reject(new Error(`调用 ${method} 超时（${timeoutMs} ms）`));
        }
      }, timeoutMs);
      if (typeof timer.unref === "function") timer.unref();
      this.pending.set(id, { resolve, reject, timer, method });
      try {
        this._write({ jsonrpc: "2.0", id, method, params: params ?? {} });
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(err);
      }
    });
  }

  async callTool(name, args = {}, timeoutMs = this.timeoutMs) {
    await this.ensure();
    const result = await this.request("tools/call", { name, arguments: args ?? {} }, timeoutMs);
    return normalizeToolResult(result);
  }

  stop() {
    const child = this.child;
    this.child = null;
    this.serverInfo = null;
    this._failAll(new Error(`${this.label} 已停止`));
    if (child && child.exitCode === null) {
      try {
        child.kill();
      } catch {
        /* already gone */
      }
    }
  }
}

module.exports = { McpStdioClient, resolveServerPath, resolveHarnessPath, normalizeToolResult, DEFAULT_PROTOCOL, MAX_STDIO_LINE_BYTES };