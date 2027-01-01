// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Test double: a newline-delimited JSON-RPC 2.0 MCP server named vdmcp-mcp.

"use strict";

const readline = require("node:readline");

const log = (...parts) => process.stderr.write(parts.join(" ") + "\n");
const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");

const toolCallCounts = {};

const rl = readline.createInterface({ input: process.stdin });
rl.on("line", (line) => {
  let msg;
  try {
    msg = JSON.parse(line);
  } catch {
    return;
  }
  if (msg.method === "initialize") {
    // Noise before the reply: a non-JSON banner and a server notification.
    process.stdout.write("vdmcp-mcp starting...\n");
    send({ jsonrpc: "2.0", method: "notifications/message", params: { level: "info", data: "hello" } });
    send({
      jsonrpc: "2.0",
      id: msg.id,
      result: {
        protocolVersion: msg.params?.protocolVersion ?? "2025-06-18",
        capabilities: { tools: {} },
        serverInfo: { name: process.env.FAKE_MCP_NAME || "vdmcp-mcp", version: "26.0.0-test" },
      },
    });
    return;
  }
  if (msg.method === "notifications/initialized") {
    log("client initialized");
    return;
  }
  if (msg.method === "tools/call") {
    const name = msg.params?.name ?? "";
    const args = msg.params?.arguments ?? {};
    toolCallCounts[name] = (toolCallCounts[name] ?? 0) + 1;
    switch (name) {
      case "vd_echo":
        send({ jsonrpc: "2.0", id: msg.id, result: { content: [{ type: "text", text: JSON.stringify({ ok: true, echo: args, calls: toolCallCounts.vd_echo }) }] } });
        return;
      case "vd_shot":
        send({
          jsonrpc: "2.0",
          id: msg.id,
          result: {
            content: [
              { type: "image", data: Buffer.from("PNGDATA").toString("base64"), mimeType: "image/png" },
              { type: "text", text: JSON.stringify({ ok: true, width: 4, height: 2 }) },
            ],
          },
        });
        return;
      case "vd_text":
        send({ jsonrpc: "2.0", id: msg.id, result: { content: [{ type: "text", text: "plain text answer" }] } });
        return;
      case "vd_err":
        send({ jsonrpc: "2.0", id: msg.id, result: { isError: true, content: [{ type: "text", text: "窗口句柄不在受管桌面中" }] } });
        return;
      case "vd_rpc_err":
        send({ jsonrpc: "2.0", id: msg.id, error: { code: -32602, message: "Invalid params" } });
        return;
      case "vd_hang":
        return; // never reply
      case "vd_flood_line":
        process.stdout.write("x".repeat(17 * 1024 * 1024));
        return; // never terminated with a newline
      case "vd_die":
        log("fatal: simulated crash");
        process.exit(3);
        return;
      default:
        send({ jsonrpc: "2.0", id: msg.id, result: { isError: true, content: [{ type: "text", text: `unknown tool ${name}` }] } });
    }
    return;
  }
  if (msg.id !== undefined) {
    send({ jsonrpc: "2.0", id: msg.id, error: { code: -32601, message: "Method not found" } });
  }
});