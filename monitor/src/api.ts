// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Thin typed wrappers around the preload bridge (`window.vdmcp`).

import type { ApiReply, DiagnosticsExportReply, EnvInfo } from "./types";

export const hasBridge = (): boolean => typeof window !== "undefined" && !!window.vdmcp;

export async function callOp<T = unknown>(
  op: string,
  args: Record<string, unknown> = {},
): Promise<ApiReply<T>> {
  if (!window.vdmcp) return { ok: false, error: "预加载桥不可用（window.vdmcp 缺失）" };
  try {
    return await window.vdmcp.call<T>(op, args);
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

/** Task console call: `vd_task_*` through `vdmcp-harness` (window.vdmcp.task). */
export async function callTask<T = unknown>(
  op: string,
  args: Record<string, unknown> = {},
): Promise<ApiReply<T>> {
  if (!window.vdmcp) return { ok: false, error: "预加载桥不可用（window.vdmcp 缺失）" };
  try {
    return await window.vdmcp.task<T>(op, args);
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

export async function getEnv(): Promise<EnvInfo | null> {
  if (!window.vdmcp) return null;
  try {
    return await window.vdmcp.env();
  } catch {
    return null;
  }
}

/** Alpha 29: export a diagnostics bundle via the preload diagnostics bridge. */
export async function exportDiagnostics(snapshot: Record<string, unknown>): Promise<DiagnosticsExportReply> {
  if (!window.vdmcp?.diagnostics) return { ok: false, error: "预加载桥不可用（window.vdmcp.diagnostics 缺失）" };
  try {
    return await window.vdmcp.diagnostics.export(snapshot);
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

export const errText = (reply: ApiReply): string => reply.error ?? "未知错误";

export const hwndHex = (n: number): string =>
  "0x" + (n >>> 0).toString(16).toUpperCase().padStart(8, "0");

export const fmtTime = (t: number): string =>
  new Date(t).toLocaleTimeString("zh-CN", { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" });

export const shortTitle = (title: string, max = 26): string => {
  const t = title.trim() || "（无标题）";
  return t.length > max ? t.slice(0, max - 1) + "…" : t;
};