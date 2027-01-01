// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 20: stdio replacement for the monitor's built-in task harness.
//
// The monitor spawns `vdmcp-harness --http 127.0.0.1:0` with a random bearer
// token passed through `VDMCP_HARNESS_HTTP_TOKEN`, parses the bound port from
// the startup line, opens one Streamable HTTP MCP session, and keeps a
// server-sent-events stream (`GET /mcp`, `Accept: text/event-stream`) open for
// `notifications/vdmcp/task` and `notifications/vdmcp/cap`.
//
// Calls stay on `POST /mcp` with `Mcp-Session-Id`, so existing `callTool()`
// callers work unchanged. The SSE stream is best-effort (the server does not
// replay events): when it drops, this client reconnects with exponential
// backoff on the same session and reports `connected / reconnecting / down`
// through `onState`; the renderer keeps polling as a fallback.

"use strict";

const { spawn } = require("node:child_process");
const crypto = require("node:crypto");
const http = require("node:http");
const { normalizeToolResult, DEFAULT_PROTOCOL } = require("./mcp-client.cjs");

const READY_RE = /Streamable HTTP listening on (https?:\/\/\S+)/;
const SSE_FIRST_RETRY_MS = 100;
const SSE_MAX_RETRY_MS = 2000;
/** Alpha 21: resource bounds keep a misbehaving child/server from exhausting main-process memory. */
const MAX_STARTUP_LINE_BYTES = 64 * 1024;
const MAX_HTTP_RESPONSE_BYTES = 16 * 1024 * 1024;
const MAX_SSE_BUFFER_BYTES = 4 * 1024 * 1024;

function isLoopbackUrl(url) {
  if (url.protocol !== "http:") return false;
  const host = url.hostname;
  return host === "127.0.0.1" || host === "localhost" || host === "::1" || host === "[::1]";
}

class HarnessHttpClient {
  /**
   * @param {string} command
   * @param {string[]} args  base arguments (e.g. `["--server", "/path/to/vdmcp-mcp"]`)
   * @param {{
   *   clientName?: string, clientVersion?: string, timeoutMs?: number,
   *   startupTimeoutMs?: number, expectedServer?: string, label?: string,
   *   onNotification?: (method: string, params: Record<string, unknown>) => void,
   *   onState?: (state: "connecting" | "connected" | "reconnecting" | "down") => void
   * }} [options]
   */
  constructor(command, args = [], options = {}) {
    this.command = command;
    this.baseArgs = Array.isArray(args) ? args.slice() : [];
    this.clientName = options.clientName || "vdmcp-monitor";
    this.clientVersion = options.clientVersion || "26.0.0-alpha.22";
    this.timeoutMs = options.timeoutMs || 60000;
    this.startupTimeoutMs = options.startupTimeoutMs || 20000;
    this.expectedServer = options.expectedServer || "vdmcp-harness";
    this.label = options.label || "vdmcp-harness";
    this.extraEnv = options.env || null;
    this.token = options.token || crypto.randomBytes(24).toString("hex");
    this.onNotification = options.onNotification || (() => {});
    this.onState = options.onState || (() => {});

    this.child = null;
    this.baseUrl = null;
    this.sessionId = null;
    this.serverInfo = null;
    this.stderrTail = "";
    this.stdoutTail = "";
    this.exitReason = null;
    this.closed = false;
    this.nextId = 0;
    /** @type {Map<number, {req: import("node:http").ClientRequest, reject: (e: Error) => void, timer: NodeJS.Timeout, method: string}>} */
    this.pending = new Map();
    this.startPromise = null;

    this.sseWanted = false;
    this.sseState = "down";
    this.sseReq = null;
    this.sseRes = null;
    this.sseRetryTimer = null;
    this.sseBackoffMs = SSE_FIRST_RETRY_MS;
  }

  get running() {
    return !!this.child && this.child.exitCode === null && !this.child.killed;
  }

  _setState(state) {
    if (this.sseState === state) return;
    this.sseState = state;
    try {
      this.onState(state);
    } catch {
      /* a listener error must never break the transport */
    }
  }

  _emitNotification(method, params) {
    try {
      this.onNotification(method, params && typeof params === "object" ? params : {});
    } catch {
      /* best-effort, like the server-side hub */
    }
  }

  /** Spawn the harness if needed, handshake once, and wait for the first SSE attach. */
  async ensure() {
    if (this.running && this.serverInfo && this.sessionId && this.baseUrl) return this.serverInfo;
    if (!this.startPromise) {
      const run = this.running && this.baseUrl ? this.ensureHandshake() : this._start();
      this.startPromise = run.finally(() => {
        this.startPromise = null;
      });
    }
    return this.startPromise;
  }

  async _start() {
    this.closed = false;
    this.exitReason = null;
    this.baseUrl = null;
    this.sessionId = null;
    this.serverInfo = null;
    this.stderrTail = "";
    this.stdoutTail = "";
    this._clearSseRetry();
    this._destroySse();

    const env = {
      ...process.env,
      ...(this.extraEnv || {}),
      VDMCP_HARNESS_HTTP_TOKEN: this.token,
    };
    const args = [...this.baseArgs, "--http", "127.0.0.1:0"];
    const child = spawn(this.command, args, {
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
      env,
    });
    this.child = child;

    let readyResolve;
    let readyReject;
    let settled = false;
    const ready = new Promise((resolve, reject) => {
      readyResolve = () => {
        if (settled) return;
        settled = true;
        resolve();
      };
      readyReject = (err) => {
        if (settled) return;
        settled = true;
        reject(err);
      };
    });
    const startupTimer = setTimeout(() => {
      readyReject(
        new Error(
          `启动 ${this.label} 超时（${this.startupTimeoutMs} ms，未看到 HTTP 就绪行）${this.stderrTail.trim() ? "：" + this.stderrTail.trim() : ""}`,
        ),
      );
    }, this.startupTimeoutMs);
    if (typeof startupTimer.unref === "function") startupTimer.unref();
    ready.finally(() => clearTimeout(startupTimer)).catch(() => {});

    const feedLine = (line) => {
      if (this.baseUrl) return;
      const m = READY_RE.exec(line);
      if (!m) return;
      try {
        const url = new URL(m[1]);
        if (!isLoopbackUrl(url)) throw new Error(`非回环 HTTP 地址：${m[1]}`);
        this.baseUrl = m[1].replace(/\/+$/, "");
        readyResolve();
      } catch (err) {
        readyReject(new Error(`${this.label} 返回了无效的监听地址：${err.message}`));
      }
    };
    const attachLines = (stream, which) => {
      stream.setEncoding("utf8");
      let buf = "";
      stream.on("data", (chunk) => {
        if (which === "stderr") this.stderrTail = (this.stderrTail + chunk).slice(-4000);
        else this.stdoutTail = (this.stdoutTail + chunk).slice(-1000);
        buf += chunk;
        // Alpha 21: startup diagnostics are line-oriented; never buffer a
        // newline-less stream forever.
        if (buf.length > MAX_STARTUP_LINE_BYTES) buf = buf.slice(-4096);
        let at;
        while ((at = buf.indexOf("\n")) !== -1) {
          const line = buf.slice(0, at).replace(/\r$/, "");
          buf = buf.slice(at + 1);
          feedLine(line);
        }
      });
      stream.on("error", () => {});
    };
    attachLines(child.stdout, "stdout");
    attachLines(child.stderr, "stderr");

    child.on("error", (err) => {
      if (this.child !== child) return;
      this.child = null;
      const failure = new Error(`无法启动 ${this.label}：${err.message}`);
      this.exitReason = failure;
      readyReject(failure);
      this._failAll(failure);
      if (!this.closed) this._setState("down");
    });
    child.on("exit", (code, signal) => {
      if (this.child !== child) return;
      const tail = this.stderrTail.trim();
      const failure =
        this.exitReason ||
        new Error(
          `${this.label} 已退出（code=${code ?? "null"} signal=${signal ?? "null"}）${tail ? "：" + tail : ""}`,
        );
      this.child = null;
      this.baseUrl = null;
      this.sessionId = null;
      this.serverInfo = null;
      this.sseWanted = false;
      this._clearSseRetry();
      this._destroySse();
      this._failAll(failure);
      readyReject(failure);
      if (!this.closed) this._setState("down");
    });

    try {
      await ready;
      await this.ensureHandshake();
      return this.serverInfo;
    } catch (err) {
      // Handshake / startup failed: never leave a half-initialised harness behind.
      this.sseWanted = false;
      this._clearSseRetry();
      this._destroySse();
      this._failAll(err);
      if (this.child === child) {
        this.closed = true;
        this.child = null;
        this.baseUrl = null;
        this.sessionId = null;
        this.serverInfo = null;
        try {
          child.kill();
        } catch {
          /* already gone */
        }
      }
      throw err;
    }
  }

  async ensureHandshake() {
    if (!this.running || !this.baseUrl) throw new Error(`${this.label} 未运行`);
    this._setState("connecting");
    const init = await this._rpc("initialize", {
      protocolVersion: DEFAULT_PROTOCOL,
      capabilities: {},
      clientInfo: { name: this.clientName, version: this.clientVersion },
    });
    if (!init || init.serverInfo?.name !== this.expectedServer) {
      throw new Error(`意外的内部 MCP 服务器：${JSON.stringify(init?.serverInfo ?? init)}`);
    }
    if (!this.sessionId) throw new Error(`${this.label} 未返回 Mcp-Session-Id`);
    this.serverInfo = init.serverInfo;
    await this._rpc("notifications/initialized", undefined, this.timeoutMs, { notification: true });
    this.sseWanted = true;
    const connected = await this._openSseOnce();
    if (!connected && this.sseWanted) {
      this._scheduleSseRetry();
    }
  }

  _buildHeaders(extra = {}) {
    const headers = {
      Authorization: `Bearer ${this.token}`,
      ...extra,
    };
    if (this.sessionId) headers["Mcp-Session-Id"] = this.sessionId;
    return headers;
  }

  _rpc(method, params, timeoutMs = this.timeoutMs, opts = {}) {
    return new Promise((resolve, reject) => {
      if (!this.baseUrl) {
        reject(new Error(`${this.label} 未运行`));
        return;
      }
      const isNotification = !!opts.notification;
      this.nextId += 1;
      const id = this.nextId;
      const message = isNotification
        ? { jsonrpc: "2.0", method, ...(params !== undefined ? { params } : {}) }
        : { jsonrpc: "2.0", id, method, params: params ?? {} };
      const body = Buffer.from(JSON.stringify(message), "utf8");
      const url = new URL(this.baseUrl);
      const headers = this._buildHeaders({
        "Content-Type": "application/json",
        Accept: "application/json",
        "Content-Length": String(body.length),
      });
      let req;
      try {
        req = http.request(
          {
            hostname: url.hostname,
            port: url.port || 80,
            path: (url.pathname || "/") + (url.search || ""),
            method: "POST",
            headers,
            agent: false,
          },
          (res) => {
            const chunks = [];
            let received = 0;
            let oversized = false;
            res.on("data", (c) => {
              if (oversized) return;
              received += c.length;
              if (received > MAX_HTTP_RESPONSE_BYTES) {
                oversized = true;
                const entry = this.pending.get(id);
                if (entry) {
                  clearTimeout(entry.timer);
                  this.pending.delete(id);
                }
                try {
                  res.destroy();
                } catch {
                  /* already closed */
                }
                try {
                  req.destroy();
                } catch {
                  /* already closed */
                }
                reject(new Error(`${method} 响应超过上限（${MAX_HTTP_RESPONSE_BYTES} bytes）`));
                return;
              }
              chunks.push(c);
            });
            res.on("error", (err) => {
              const entry = this.pending.get(id);
              if (!entry) return;
              clearTimeout(entry.timer);
              this.pending.delete(id);
              reject(err);
            });
            res.on("end", () => {
              if (oversized) return;
              const entry = this.pending.get(id);
              if (!entry) return;
              clearTimeout(entry.timer);
              this.pending.delete(id);
              const status = res.statusCode || 0;
              const text = Buffer.concat(chunks).toString("utf8");
              if (method === "initialize" && status === 200) {
                const sid = res.headers["mcp-session-id"];
                if (typeof sid === "string" && sid) this.sessionId = sid;
              }
              if (status === 202) {
                resolve(null);
                return;
              }
              if (status === 200) {
                let msg;
                try {
                  msg = text ? JSON.parse(text) : null;
                } catch {
                  reject(new Error(`${this.label} 返回了无法解析的响应（${method}）`));
                  return;
                }
                if (msg && msg.error) {
                  const code = msg.error.code ?? "error";
                  reject(new Error(`${method} 失败（${code}）：${msg.error.message ?? JSON.stringify(msg.error)}`));
                  return;
                }
                resolve(msg ? (msg.result ?? null) : null);
                return;
              }
              reject(new Error(`${this.label} HTTP ${status}（${method}）：${text.trim() || "(empty)"}`));
            });
          },
        );
      } catch (err) {
        reject(err);
        return;
      }
      const timer = setTimeout(() => {
        const entry = this.pending.get(id);
        if (!entry) return;
        this.pending.delete(id);
        try {
          entry.req.destroy();
        } catch {
          /* already closed */
        }
        reject(new Error(`${method} 超时（${timeoutMs} ms）`));
      }, timeoutMs);
      if (typeof timer.unref === "function") timer.unref();
      this.pending.set(id, { req, reject, timer, method });
      req.on("error", (err) => {
        const entry = this.pending.get(id);
        if (!entry) return;
        clearTimeout(entry.timer);
        this.pending.delete(id);
        const why = this.exitReason && !this.running ? this.exitReason.message : err.message;
        reject(new Error(`${method} 请求失败：${why}`));
      });
      req.end(body);
    });
  }

  async callTool(name, args = {}, timeoutMs = this.timeoutMs) {
    await this.ensure();
    const result = await this._rpc("tools/call", { name, arguments: args ?? {} }, timeoutMs);
    return normalizeToolResult(result);
  }

  // ── SSE stream (GET /mcp) ──────────────────────────────────────────

  _clearSseRetry() {
    if (this.sseRetryTimer) {
      clearTimeout(this.sseRetryTimer);
      this.sseRetryTimer = null;
    }
  }

  _destroySse() {
    const res = this.sseRes;
    const req = this.sseReq;
    this.sseRes = null;
    this.sseReq = null;
    if (res) {
      try {
        res.destroy();
      } catch {
        /* already gone */
      }
    }
    if (req) {
      try {
        req.destroy();
      } catch {
        /* already gone */
      }
    }
  }

  _scheduleSseRetry() {
    if (this.sseRetryTimer || !this.sseWanted || this.closed || !this.running || !this.sessionId) return;
    const delay = this.sseBackoffMs;
    this.sseBackoffMs = Math.min(this.sseBackoffMs * 2, SSE_MAX_RETRY_MS);
    this.sseRetryTimer = setTimeout(() => {
      this.sseRetryTimer = null;
      if (!this.sseWanted || this.closed || !this.running || !this.sessionId) return;
      void this._openSseOnce().then((ok) => {
        if (!ok && this.sseWanted) this._scheduleSseRetry();
      });
    }, delay);
    if (typeof this.sseRetryTimer.unref === "function") this.sseRetryTimer.unref();
  }

  /**
   * One `GET /mcp` attempt. Resolves true once the 200 SSE response is open
   * (the server has attached this session's hub before flushing headers).
   */
  _openSseOnce() {
    return new Promise((resolve) => {
      if (!this.sessionId || !this.baseUrl || !this.running || this.closed) {
        resolve(false);
        return;
      }
      if (this.sseRes) {
        resolve(true);
        return;
      }
      const url = new URL(this.baseUrl);
      let resolved = false;
      const finish = (ok) => {
        if (resolved) return;
        resolved = true;
        resolve(ok);
      };
      let req;
      try {
        req = http.request(
          {
            hostname: url.hostname,
            port: url.port || 80,
            path: (url.pathname || "/") + (url.search || ""),
            method: "GET",
            headers: this._buildHeaders({
              Accept: "text/event-stream",
              "Cache-Control": "no-cache",
            }),
            agent: false,
          },
          (res) => {
            const status = res.statusCode || 0;
            if (status !== 200) {
              if (this.sseReq === req) this.sseReq = null;
              const chunks = [];
              res.on("data", (c) => {
                if (chunks.length < 4) chunks.push(c);
              });
              res.on("end", () => {
                const text = Buffer.concat(chunks).toString("utf8").trim();
                this._handleSseHttpFailure(status, text);
                finish(false);
              });
              res.on("error", () => finish(false));
              return;
            }
            if (this.sseRes) {
              try {
                res.destroy();
              } catch {
                /* ignore */
              }
              finish(false);
              return;
            }
            this.sseReq = req;
            this.sseRes = res;
            this.sseBackoffMs = SSE_FIRST_RETRY_MS;
            this._setState("connected");
            res.setEncoding("utf8");
            let buf = "";
            res.on("data", (chunk) => {
              buf = this._consumeSse(buf, chunk);
            });
            let ended = false;
            const onEnded = () => {
              if (ended) return;
              ended = true;
              if (this.sseRes === res) {
                this.sseRes = null;
                this.sseReq = null;
              }
              if (this.sseWanted && !this.closed && this.running && this.sessionId) {
                this._setState("reconnecting");
                this._scheduleSseRetry();
              }
            };
            res.on("end", onEnded);
            res.on("close", onEnded);
            res.on("error", onEnded);
            finish(true);
          },
        );
      } catch (err) {
        this._handleSseTransportError(err);
        resolve(false);
        return;
      }
      this.sseReq = req;
      req.on("error", (err) => {
        if (this.sseReq === req) this.sseReq = null;
        if (!resolved) {
          this._handleSseTransportError(err);
          finish(false);
        }
      });
      req.end();
    });
  }

  _handleSseTransportError(_err) {
    if (!this.sseWanted || this.closed) return;
    if (this.running && this.sessionId) this._setState("reconnecting");
  }

  _handleSseHttpFailure(status, text) {
    if (!this.sseWanted || this.closed) return;
    if (status === 404 || status === 400) {
      // Session was terminated server-side: the next RPC re-initialises a
      // fresh session (old tasks are gone with it), so stop reconnecting to
      // a dead id and let polling refresh the console.
      this.sseWanted = false;
      this._clearSseRetry();
      this.sessionId = null;
      this.serverInfo = null;
      this._setState("down");
      return;
    }
    // 409 = the previous stream has not detached server-side yet; any other
    // status is retried with the same session id.
    void text;
    this._setState("reconnecting");
  }

  _consumeSse(buf, chunk) {
    buf += chunk;
    const blocks = buf.split(/\r?\n\r?\n/);
    buf = blocks.pop() ?? "";
    for (const block of blocks) {
      let event = "message";
      const data = [];
      for (const rawLine of block.split(/\r?\n/)) {
        if (!rawLine || rawLine.startsWith(":")) continue;
        const colon = rawLine.indexOf(":");
        const field = colon === -1 ? rawLine : rawLine.slice(0, colon);
        let value = colon === -1 ? "" : rawLine.slice(colon + 1);
        if (value.startsWith(" ")) value = value.slice(1);
        if (field === "data") data.push(value);
        else if (field === "event") event = value;
      }
      if (event !== "message" || data.length === 0) continue;
      let msg;
      try {
        msg = JSON.parse(data.join("\n"));
      } catch {
        continue;
      }
      if (!msg || typeof msg !== "object") continue;
      if (typeof msg.method === "string" && msg.id === undefined) {
        this._emitNotification(msg.method, msg.params ?? {});
      }
    }
    // Guard against a server that never terminates an event line.
    if (buf.length > MAX_SSE_BUFFER_BYTES) buf = "";
    return buf;
  }

  _failAll(err) {
    for (const [id, entry] of this.pending) {
      clearTimeout(entry.timer);
      this.pending.delete(id);
      try {
        entry.req.destroy();
      } catch {
        /* already closed */
      }
      entry.reject(err);
    }
  }

  stop() {
    this.closed = true;
    this.sseWanted = false;
    this._clearSseRetry();
    this._destroySse();
    const failure = new Error(`${this.label} 已停止`);
    this._failAll(failure);
    const child = this.child;
    this.child = null;
    this.baseUrl = null;
    this.sessionId = null;
    this.serverInfo = null;
    if (child && child.exitCode === null) {
      try {
        child.kill();
      } catch {
        /* already gone */
      }
    }
    this._setState("down");
  }
}

module.exports = { HarnessHttpClient, isLoopbackUrl, READY_RE, MAX_HTTP_RESPONSE_BYTES, MAX_SSE_BUFFER_BYTES };
