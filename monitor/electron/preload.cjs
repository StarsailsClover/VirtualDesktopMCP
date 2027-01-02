// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Preload: the only bridge between the sandboxed renderer and the main
// process. Frozen, narrow: `call`/`task` entries, read-only env info and the
// task-history store (list / record / clear / export).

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
  /**
   * Alpha 20: main-process push channel for harness SSE events
   * (`task` / `cap` / `link`). Returns an unsubscribe function.
   */
  harness: Object.freeze({
    subscribe(listener) {
      if (typeof listener !== "function") return () => {};
      const handler = (_event, payload) => listener(payload);
      ipcRenderer.on("vdmcp:harness:event", handler);
      return () => {
        ipcRenderer.removeListener("vdmcp:harness:event", handler);
      };
    },
    /** Current transport state at subscribe time (link events are not replayed). */
    state() {
      return ipcRenderer.invoke("vdmcp:harness:state");
    },
  }),
  /** Alpha 29: diagnostics bundle → `<exports>/vdmcp-diagnostics-<stamp>.zip`. */
  diagnostics: Object.freeze({
    export(snapshot) {
      return ipcRenderer.invoke("vdmcp:diagnostics:export", snapshot ?? {});
    },
  }),
  /** Alpha 16: persisted task history (main-process JSON store). */
  history: Object.freeze({
    list() {
      return ipcRenderer.invoke("vdmcp:history:list");
    },
    record(entry) {
      return ipcRenderer.invoke("vdmcp:history:record", entry ?? {});
    },
    clear() {
      return ipcRenderer.invoke("vdmcp:history:clear");
    },
    /** Alpha 18: export the whole store to `<exports>/task-history-<stamp>.<json|csv>`. */
    export(format) {
      return ipcRenderer.invoke("vdmcp:history:export", String(format));
    },
  }),
});

contextBridge.exposeInMainWorld("vdmcp", bridge);