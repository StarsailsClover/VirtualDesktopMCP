// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 20 test fixture: a minimal Streamable HTTP harness used by
// monitor/tests/harness-http.test.mjs. It mimics the real server's startup
// line, bearer token check, Mcp-Session-Id session, POST JSON-RPC responses
// and one GET /mcp SSE stream per session. `fake_notify`, `fake_drop_sse`,
// `fake_hang` and `fake_die` let the tests exercise notifications, reconnect,
// timeouts and child restarts without a Rust build.

"use strict";

const http = require("node:http");

const argv = process.argv.slice(2);
let addr = "127.0.0.1:0";
for (let i = 0; i < argv.length; i += 1) {
  if (argv[i] === "--http" && argv[i + 1] && !argv[i + 1].startsWith("-")) addr = argv[i + 1];
  else if (argv[i].startsWith("--http=")) addr = argv[i].slice("--http=".length);
}

const token = process.env.VDMCP_HARNESS_HTTP_TOKEN || "";
const serverName = process.env.FAKE_HARNESS_NAME || "vdmcp-harness";
const sessions = new Map();
let nextSession = 0;

function sendJson(res, status, body, headers = {}) {
  const payload = body === undefined ? "" : Buffer.from(JSON.stringify(body), "utf8");
  res.writeHead(status, {
    ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    "Content-Length": String(payload.length),
    ...headers,
  });
  res.end(payload);
}

function sendSseNotification(session, method, params) {
  if (!session.sse) return false;
  session.sse.write(`event: message\ndata: ${JSON.stringify({ jsonrpc: "2.0", method, params })}\n\n`);
  return true;
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", reject);
  });
}

function toolResult(id, data, isError = false) {
  return {
    jsonrpc: "2.0",
    id,
    result: {
      content: [{ type: "text", text: JSON.stringify(data) }],
      ...(isError ? { isError: true } : {}),
    },
  };
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url || "/", "http://127.0.0.1");
  if (url.pathname !== "/mcp") {
    sendJson(res, 404, { error: "not found" });
    return;
  }
  if (token && req.headers.authorization !== `Bearer ${token}`) {
    sendJson(res, 401, { error: "missing or invalid bearer token" });
    return;
  }
  const sid = req.headers["mcp-session-id"];
  const session = typeof sid === "string" ? sessions.get(sid) : null;

  if (req.method === "GET") {
    const accept = String(req.headers.accept || "").toLowerCase();
    if (!accept.split(",").some((p) => p.split(";")[0].trim() === "text/event-stream")) {
      sendJson(res, 406, { error: "Accept: text/event-stream required" });
      return;
    }
    if (!sid) {
      sendJson(res, 400, { error: "Mcp-Session-Id required" });
      return;
    }
    if (!session) {
      sendJson(res, 404, { error: "session not found" });
      return;
    }
    if (session.sse) {
      sendJson(res, 409, { error: "SSE stream already open" });
      return;
    }
    res.writeHead(200, {
      "Content-Type": "text/event-stream; charset=utf-8",
      "Cache-Control": "no-cache",
      Connection: "close",
    });
    res.write(": connected\n\n");
    session.sse = res;
    const clear = () => {
      if (session.sse === res) session.sse = null;
    };
    res.on("close", clear);
    res.on("error", clear);
    return;
  }

  if (req.method === "DELETE") {
    if (!sid) {
      sendJson(res, 400, { error: "Mcp-Session-Id required" });
      return;
    }
    const found = sessions.get(sid);
    if (!found) {
      sendJson(res, 404, { error: "session not found" });
      return;
    }
    sessions.delete(sid);
    if (found.sse) {
      try {
        found.sse.end();
      } catch {
        /* ignore */
      }
    }
    res.writeHead(204, { "Content-Length": "0" });
    res.end();
    return;
  }

  if (req.method !== "POST") {
    sendJson(res, 405, { error: "method not allowed" });
    return;
  }

  let msg;
  try {
    msg = JSON.parse(await readBody(req));
  } catch {
    sendJson(res, 400, { jsonrpc: "2.0", id: null, error: { code: -32700, message: "parse error" } });
    return;
  }
  const method = msg && typeof msg.method === "string" ? msg.method : "";
  if (method === "initialize") {
    nextSession += 1;
    const id = `fake-session-${process.pid.toString(36)}-${nextSession}`;
    const fresh = { id, sse: null, calls: 0, hanging: [] };
    sessions.set(id, fresh);
    sendJson(
      res,
      200,
      {
        jsonrpc: "2.0",
        id: msg.id,
        result: {
          protocolVersion: "2025-06-18",
          serverInfo: { name: serverName, version: "0.0.0-fake" },
          capabilities: { tools: {} },
        },
      },
      { "Mcp-Session-Id": id },
    );
    return;
  }
  if (!sid) {
    sendJson(res, 400, { error: "Mcp-Session-Id required" });
    return;
  }
  if (!session) {
    sendJson(res, 404, { error: "session not found" });
    return;
  }
  if (method === "notifications/initialized") {
    res.writeHead(202, { "Content-Length": "0" });
    res.end();
    return;
  }
  if (method === "tools/call") {
    const name = msg.params && msg.params.name;
    const args = (msg.params && msg.params.arguments) || {};
    if (name === "fake_echo") {
      session.calls += 1;
      sendJson(res, 200, toolResult(msg.id, { ok: true, calls: session.calls, echo: args, session: session.id }));
      return;
    }
    if (name === "fake_notify") {
      const delivered = sendSseNotification(
        session,
        String(args.method || "notifications/vdmcp/task"),
        args.params || { event: "ping" },
      );
      sendJson(res, 200, toolResult(msg.id, { ok: true, delivered }));
      return;
    }
    if (name === "fake_drop_sse") {
      const sse = session.sse;
      session.sse = null;
      if (sse) sse.end();
      sendJson(res, 200, toolResult(msg.id, { ok: true, dropped: !!sse }));
      return;
    }
    if (name === "fake_hang") {
      session.hanging.push(res);
      return;
    }
    if (name === "fake_huge_response") {
      res.on("error", () => {});
      res.writeHead(200, { "Content-Type": "application/json" });
      res.write(`{"jsonrpc":"2.0","id":${msg.id},"result":{"content":[{"type":"text","text":"`);
      const megabyte = Buffer.alloc(1024 * 1024, 0x61);
      for (let i = 0; i < 17; i += 1) {
        if (res.destroyed) break;
        res.write(megabyte);
      }
      if (!res.destroyed) res.end('"}]}}');
      return;
    }
    if (name === "fake_die") {
      process.exit(3);
    }
    if (name === "fake_error") {
      sendJson(res, 200, { jsonrpc: "2.0", id: msg.id, error: { code: -32602, message: "Invalid params" } });
      return;
    }
    sendJson(res, 200, toolResult(msg.id, `no such fake tool: ${name}`, true));
    return;
  }
  sendJson(res, 200, { jsonrpc: "2.0", id: msg.id, error: { code: -32601, message: `unknown method ${method}` } });
});

server.listen(Number(addr.slice(addr.lastIndexOf(":") + 1)) || 0, addr.slice(0, addr.lastIndexOf(":")) || "127.0.0.1", () => {
  const actual = server.address();
  const host = actual.address === "::" ? "[::1]" : actual.address;
  process.stderr.write(
    `fake-harness 0.0.0-fake — Streamable HTTP listening on http://${host}:${actual.port}/mcp (POST JSON-RPC 2.0, GET SSE)\n`,
  );
});
