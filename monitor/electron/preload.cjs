// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Preload: the only bridge between the sandboxed renderer and the main
// process. Frozen, narrow: one `call(op, args)` entry plus read-only env info.

"use strict";

const { contextBridge, ipcRenderer } = require("electron");

const bridge = Object.freeze({
  /** @param {string} op @param {Record<string, unknown>} [args] */
  call(op, args) {
    return ipcRenderer.invoke("vdmcp:call", String(op), args ?? {});
  },
  /** Task console: whitelisted `vd_task_*` ops executed by vdmcp-harness. */
  task(op, args) {
    return ipcRenderer.invoke("vdmcp:task", String(op), args ?? {});
  },
  env() {
    return ipcRenderer.invoke("vdmcp:env");
  },
});

contextBridge.exposeInMainWorld("vdmcp", bridge);