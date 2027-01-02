// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Shared types for the monitor renderer (mirrors vdmcp-core / vdmcp-uia JSON).

export interface EnvInfo {
  appVersion: string;
  electron: string;
  chrome: string;
  node: string;
  platform: string;
  serverPath: string | null;
  harnessPath: string | null;
}

export interface DesktopInfo {
  name: string;
  qualified_name?: string;
  windows?: number;
  pids?: number[];
  /** True when the desktop was opened with vd_attach (owned by another session, e.g. harness). */
  attached?: boolean;
}

export interface StatusInfo {
  server: string;
  version: string;
  platform: string;
  platform_supported: boolean;
  uia_supported: boolean;
  desktops: DesktopInfo[];
  window_count: number;
}

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface WindowInfo {
  hwnd: number;
  pid: number;
  title: string;
  rect: Rect;
  visible: boolean;
}

export interface LaunchResult {
  ok: boolean;
  desktop: string;
  pid: number;
  window: WindowInfo | null;
  waited_ms?: number;
}

export interface Control {
  name: string;
  control_type: string;
  automation_id: string;
  class_name?: string;
  native_hwnd?: number;
  x: number;
  y: number;
  w: number;
  h: number;
  enabled: boolean;
  invokable: boolean;
  toggleable: boolean;
  selection_item?: boolean;
  legacy_default?: boolean;
  value?: string;
  toggle_state?: string;
}

export interface ScoredControl {
  name: string;
  control_type: string;
  score: number;
}

export interface FindResult {
  ok: boolean;
  desktop: string;
  window: number;
  query: string;
  found: Control | null;
  score: number;
  candidates: string[];
  top: ScoredControl[];
  total: number;
}

export interface ActResult {
  ok: boolean;
  desktop: string;
  window: number;
  action: string;
  control: Control;
  method: string;
  probe: { stable: boolean; moved_px?: number | null; reason: string };
  signature_before: number;
  signature_after: number;
  changed: boolean;
  after_control: Control | null;
  match_score_after: number;
  match_found_after: boolean;
}

export interface ScanResult {
  ok: boolean;
  desktop: string;
  window: number;
  count: number;
  controls: Control[];
}

export interface ShotMeta {
  ok: boolean;
  desktop: string;
  window: number;
  width: number;
  height: number;
  bytes: number;
  distinct_colours?: number;
  colours?: number;
}

export interface ApiReply<T = unknown> {
  ok: boolean;
  data?: T;
  image?: string | null;
  error?: string;
}

export type ActivityKind = "ok" | "err" | "info" | "time";

export interface ActivityItem {
  id: number;
  kind: ActivityKind;
  text: string;
  at: number;
}

// ── Task console (vdmcp-harness `vd_task_*`) ─────────────────────────

export interface TaskHistoryItem {
  index: number;
  op: string;
  ok: boolean;
  error: string | null;
  ms: number;
}

export interface TaskFailedStep {
  /** Zero-based index of the failed step inside its plan. */
  index: number;
  op: string;
  /** Alpha 17: why the step failed (`no control shows text ...`, `unknown step op ...`). */
  error?: string | null;
}

export interface TaskLastRun {
  ok: boolean;
  cancelled?: boolean;
  executed: number;
  total: number;
  ms?: number;
  failed_step?: TaskFailedStep | null;
}

export interface TaskInfo {
  task_id: string;
  goal?: string;
  desktop?: string;
  state?: string;
  /** True while an Alpha 12 background plan (`vd_task_run {wait:false}`) is executing. */
  running?: boolean;
  /** Step op in flight in the background worker, or null between steps. */
  current_op?: string | null;
  /** Finished / planned steps of the running plan (0 when idle). */
  executed?: number;
  total?: number;
  pid?: number | null;
  window?: number | null;
  step_count?: number;
  ok_count?: number;
  failed_count?: number;
  shot_count?: number;
  last_error?: string | null;
  /** Alpha 14: summary of the most recent run (list rows include it too). */
  last_run?: TaskLastRun | null;
  history?: TaskHistoryItem[];
}

/** Alpha 16: one finished run persisted by the monitor main process. */
export interface TaskHistoryEntry {
  id: string;
  task_id: string;
  goal?: string;
  desktop?: string;
  ok: boolean;
  cancelled: boolean;
  executed: number;
  total: number;
  ms?: number;
  failed_step?: TaskFailedStep | null;
  /** Alpha 30: the plan submitted for this run (null for legacy / invalid). */
  plan?: Record<string, unknown>[] | null;
  /** When the monitor first observed the finished run (ms since epoch). */
  recorded_at: number;
}

export interface TaskHistoryEntryInput {
  task_id: string;
  goal?: string;
  desktop?: string;
  ok: boolean;
  cancelled?: boolean;
  executed: number;
  total: number;
  ms?: number;
  failed_step?: TaskFailedStep | null;
  /** Alpha 30: plan of the finished run, kept so the row can be re-run. */
  plan?: Record<string, unknown>[] | null;
}

export interface TaskHistoryReply {
  ok: boolean;
  error?: string;
  added?: boolean;
  entry?: TaskHistoryEntry;
  entries: TaskHistoryEntry[];
}

/** Alpha 18: result of exporting the whole history store to a file. */
export interface TaskHistoryExportReply {
  ok: boolean;
  error?: string;
  format?: "json" | "csv";
  path?: string;
  filename?: string;
  count?: number;
}

/** Alpha 29: result of exporting a diagnostics bundle (one stored ZIP). */
export interface DiagnosticsExportReply {
  ok: boolean;
  error?: string;
  path?: string;
  filename?: string;
  bytes?: number;
  entries?: Array<{ name: string; bytes: number }>;
}

export interface TaskStatusResult {
  ok: boolean;
  tasks?: TaskInfo[];
  task_id?: string;
  goal?: string;
  desktop?: string;
  state?: string;
  running?: boolean;
  current_op?: string | null;
  executed?: number;
  total?: number;
  last_run?: TaskLastRun | null;
  /** Alpha 14: concurrency cap and the number of plans running right now. */
  max_running?: number;
  running_count?: number;
  pid?: number | null;
  window?: number | null;
  step_count?: number;
  ok_count?: number;
  failed_count?: number;
  shot_count?: number;
  last_error?: string | null;
  history?: TaskHistoryItem[];
}

export interface TaskStepResult {
  index: number;
  op: string;
  ok: boolean;
  error: string | null;
  ms?: number;
  result?: unknown;
}

export interface TaskRunResult {
  ok: boolean;
  task_id: string;
  /** Present when the call was accepted for background execution (`wait:false`). */
  accepted?: boolean;
  running?: boolean;
  executed: number;
  total: number;
  steps?: TaskStepResult[];
  desktop?: string;
  pid?: number | null;
  window?: number | null;
  state?: string;
}

export type TaskTab = "controls" | "activity" | "task";

/** Alpha 20: monitor main-process → renderer harness push events (SSE). */
export type HarnessLinkState = "connecting" | "connected" | "reconnecting" | "down";

export interface HarnessTaskEvent {
  kind: "task";
  event: string;
  task_id: string;
  task?: TaskInfo;
  step?: { index?: number; op?: string; ok?: boolean; error?: string | null; ms?: number };
}

export interface HarnessCapEvent {
  kind: "cap";
  max_running: number;
  running_count: number;
}

export interface HarnessLinkEvent {
  kind: "link";
  state: HarnessLinkState;
}

export type HarnessEvent = HarnessTaskEvent | HarnessCapEvent | HarnessLinkEvent;

export interface VdmcpBridge {
  call<T = unknown>(op: string, args?: Record<string, unknown>): Promise<ApiReply<T>>;
  task<T = unknown>(op: string, args?: Record<string, unknown>): Promise<ApiReply<T>>;
  env(): Promise<EnvInfo | null>;
  harness?: {
    subscribe(listener: (event: HarnessEvent) => void): () => void;
    state(): Promise<HarnessLinkState | "unknown">;
  };
  diagnostics?: {
    export(snapshot: Record<string, unknown>): Promise<DiagnosticsExportReply>;
  };
  history?: {
    list(): Promise<TaskHistoryReply>;
    record(entry: TaskHistoryEntryInput): Promise<TaskHistoryReply>;
    clear(): Promise<TaskHistoryReply>;
    export(format: "json" | "csv" | string): Promise<TaskHistoryExportReply>;
  };
}

declare global {
  interface Window {
    vdmcp?: VdmcpBridge;
    __VDMCP_SMOKE__?: () => Record<string, unknown>;
  }
}