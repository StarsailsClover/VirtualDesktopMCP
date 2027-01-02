// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Task console (Alpha 14): drives vdmcp-harness (`vd_task_*`) through
// window.vdmcp.task. Several tasks can exist at once — each one owns its own
// private desktop and its own inner `vdmcp-mcp` child. A plan is submitted with
// `vd_task_run {wait:false}` and runs in the background; while any task is
// running this panel polls `vd_task_status` for progress (`executed/total` +
// `current_op`) and settles the run from `last_run` + `history`. Closing a task
// cancels its running plan first (`vd_task_close` → `cancelled_run`).
// Alpha 14 additions: goal filter + 「只看运行中」, inline rename
// (`vd_task_rename`), a failed step shown right on the list row
// (`last_run.failed_step`), and the harness concurrency cap
// (`max_running` / `running_count`).
// Alpha 16: persisted task history — every finished run (completed / failed /
// cancelled) is handed to the main-process store (`window.vdmcp.history`,
// `<userData>/task-history.json`) and listed in a collapsible 历史记录 section
// Alpha 17: history rows also carry the failing step's error message and are
// grouped by local calendar day (今天 / 昨天 / YYYY-MM-DD).
// Alpha 18: 导出 JSON / 导出 CSV write the whole persisted store to files in
// the main-process export directory and show the exported filename inline.
// below the live list, so closed tasks and failed steps stay readable after the
// monitor restarts. History rows obey the same text / state filters.

import { useEffect, useRef, useState } from "react";
import {
  Camera,
  Check,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  ListChecks,
  LoaderCircle,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  SkipForward,
  X,
} from "lucide-react";
import { callTask, errText, hwndHex } from "../api";
import type {
  ActivityKind,
  HarnessEvent,
  HarnessLinkState,
  ShotMeta,
  TaskFailedStep,
  TaskHistoryEntry,
  TaskHistoryEntryInput,
  TaskInfo,
  TaskLastRun,
  TaskRunResult,
  TaskStatusResult,
  TaskStepResult,
} from "../types";

/** Alpha 13: how often the task console polls `vd_task_status {}` while a plan runs (SSE fallback). */
import { hostPlatform, platformCopy } from "../copy";
import { describeStep, liveTaskForEntry, resumeSlice } from "../planSummary";

const COPY = platformCopy(hostPlatform());
const POLL_INTERVAL_MS = 300;
/** Alpha 20: safety reconciliation cadence while the harness SSE stream is connected. */
const RECONCILE_INTERVAL_MS = 5000;
/** Alpha 20: idle cadence when SSE is down and no plan is running. */
const POLL_FALLBACK_IDLE_MS = 1500;

/** Alpha 15: state filter of the task list (combined with the text filter and 「只看运行中」). */
export type TaskStateFilter = "all" | "running" | "completed" | "failed" | "idle";

/** Which state bucket a task belongs to, derived from `running` + `last_run`. */
export function taskStateBucket(t: TaskInfo): Exclude<TaskStateFilter, "all"> {
  if (t.running) return "running";
  const lr = t.last_run;
  if (!lr) return "idle";
  return lr.ok ? "completed" : "failed";
}

export interface TaskSnapshotItem {
  task_id: string;
  goal?: string;
  desktop?: string;
  state?: string;
  running: boolean;
  current_op: string | null;
  executed: number;
  total: number;
  step_count: number;
  failed_count: number;
  pid?: number | null;
  window?: number | null;
  last_run?: TaskLastRun | null;
}

export interface TaskSnapshot {
  task_id: string | null;
  desktop: string | null;
  state: string | null;
  step_count: number;
  ok_count: number;
  failed_count: number;
  cursor: number;
  last_run: { executed: number; total: number; ok: boolean } | null;
  shot: { width: number; height: number } | null;
  running: boolean;
  current_op: string | null;
  executed: number;
  total: number;
  running_count: number;
  max_running: number | null;
  filter: string;
  filter_state: TaskStateFilter;
  only_running: boolean;
  max_draft: string;
  renaming: string | null;
  tasks: TaskSnapshotItem[];
  /** Alpha 16: persisted history (filtered rows + total count + fold state). */
  history_count: number;
  history_open: boolean;
  history: TaskSnapshotHistoryItem[];
  /** Alpha 18: last successful JSON / CSV export, or null. */
  history_export: TaskHistoryExportInfo | null;
  /** Alpha 20: harness SSE link state and event/reconciliation counters for smoke assertions. */
  sse_state: HarnessLinkState | "unknown";
  sse_events: number;
  reconcile_count: number;
  /** Alpha 30: the last history rerun (source entry → freshly started task). */
  last_rerun: TaskRerunInfo | null;
  /** Alpha 31: the last per-step resume (suffix of a saved plan on its original task). */
  last_resume: TaskResumeInfo | null;
}

export interface TaskRerunInfo {
  from_id: string;
  from_task_id: string;
  task_id: string;
  goal: string;
  steps: number;
}

export interface TaskResumeInfo {
  from_id: string;
  task_id: string;
  goal: string;
  /** 1-based number of the first resumed step. */
  from_step: number;
  /** Steps executed by this resume (the suffix length). */
  steps: number;
  /** Steps of the full saved plan. */
  total: number;
}

export interface TaskHistoryExportInfo {
  format: "json" | "csv";
  filename: string;
  path: string;
  count: number;
}

export interface TaskSnapshotHistoryItem {
  id: string;
  task_id: string;
  goal?: string;
  desktop?: string;
  ok: boolean;
  cancelled: boolean;
  executed: number;
  total: number;
  state: string;
  failed_step: TaskFailedStep | null;
  /** Alpha 17: failing step's error message, null for ok / cancelled runs. */
  error?: string | null;
  /** Alpha 17: day-group label (今天 / 昨天 / YYYY-MM-DD). */
  day?: string;
  recorded_at: number;
  /** Alpha 30: whether this row kept its plan (and how many steps). */
  has_plan: boolean;
  plan_steps: number;
}

const EMPTY_SNAPSHOT: TaskSnapshot = {
  task_id: null,
  desktop: null,
  state: null,
  step_count: 0,
  ok_count: 0,
  failed_count: 0,
  cursor: 0,
  last_run: null,
  shot: null,
  running: false,
  current_op: null,
  executed: 0,
  total: 0,
  running_count: 0,
  max_running: null,
  filter: "",
  filter_state: "all",
  only_running: false,
  max_draft: "",
  renaming: null,
  tasks: [],
  history_count: 0,
  history_open: true,
  history: [],
  history_export: null,
  sse_state: "unknown",
  sse_events: 0,
  reconcile_count: 0,
  last_rerun: null,
  last_resume: null,
};

let taskSnapshot: TaskSnapshot = EMPTY_SNAPSHOT;

export function getTaskSnapshot(): TaskSnapshot {
  return {
    ...taskSnapshot,
    tasks: taskSnapshot.tasks.map((t) => ({ ...t })),
    last_rerun: taskSnapshot.last_rerun ? { ...taskSnapshot.last_rerun } : null,
  };
}

interface Props {
  onLog: (kind: ActivityKind, text: string) => void;
  /** Called after a task is created so the rail can list its desktop. */
  onTasksChanged?: () => void;
  /** Called after a task is closed with the desktop it used (for detaching). */
  onTaskClosed?: (desktop?: string | null) => void;
}

function defaultOnTasksChanged() {}
function defaultOnTaskClosed(_desktop?: string | null) {}

interface TaskShot {
  url: string;
  width: number;
  height: number;
  seq: number;
  saved?: string;
}

const PLAN_PLACEHOLDER = COPY.planPlaceholder;

/** Tool errors from vd_task_run / vd_task_step carry the JSON payload as text. */
function parseToolPayload(message: string): Record<string, unknown> | null {
  const text = message.trim();
  if (!text.startsWith("{")) return null;
  try {
    const parsed = JSON.parse(text);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? (parsed as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

/** What a task row shows on its right: live progress, last run result, or raw state. */
function taskRowState(t: TaskInfo): { text: string; tone: "running" | "failed" | "ok" | "muted" } {
  if (t.running) {
    return {
      text: `运行中 ${t.executed ?? 0}/${t.total ?? 0}${t.current_op ? ` · ${t.current_op}` : ""}`,
      tone: "running",
    };
  }
  const lr = t.last_run;
  if (lr) {
    if (lr.ok) return { text: `完成 ${lr.executed}/${lr.total}`, tone: "ok" };
    if (lr.cancelled) return { text: `已取消 ${lr.executed}/${lr.total}`, tone: "muted" };
    const fs = lr.failed_step;
    if (fs) return { text: `失败 · 第 ${fs.index + 1} 步 ${fs.op}`, tone: "failed" };
    return { text: `失败 ${lr.executed}/${lr.total}`, tone: "failed" };
  }
  return { text: t.state ?? "open", tone: "muted" };
}

/** Alpha 16: what a persisted history row shows on its right. */
function pastRowState(e: TaskHistoryEntry): { text: string; tone: "ok" | "failed" | "muted" } {
  if (e.ok) return { text: `完成 ${e.executed}/${e.total}`, tone: "ok" };
  if (e.cancelled) return { text: `已取消 ${e.executed}/${e.total}`, tone: "muted" };
  const fs = e.failed_step;
  if (fs) return { text: `失败 · 第 ${fs.index + 1} 步 ${fs.op}`, tone: "failed" };
  return { text: `失败 ${e.executed}/${e.total}`, tone: "failed" };
}

/** Signature of one finished run — must match `entryKey()` in task-history.cjs. */
function pastEntryKey(e: TaskHistoryEntry): string {
  const fs = e.failed_step ? `${e.failed_step.index}:${e.failed_step.op}` : "";
  return [e.desktop ?? "", e.task_id, e.ms ?? 0, e.executed, e.total, e.ok ? 1 : 0, e.cancelled ? 1 : 0, fs].join("|");
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function dayKeyOf(d: Date): string {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

/** `MM-DD HH:mm` in local time for a history row timestamp. */
function fmtStamp(ts: number): string {
  const d = new Date(ts);
  return `${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** Alpha 17: local calendar-day label relative to `now`. */
function dayLabel(ts: number, now = new Date()): string {
  const d = new Date(ts);
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const that = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diff = Math.round((today - that) / 86400000);
  if (diff === 0) return "今天";
  if (diff === 1) return "昨天";
  return dayKeyOf(d);
}

/** Alpha 17: group newest-first history entries by local calendar day, preserving order. */
function groupPastByDay(entries: TaskHistoryEntry[], now = new Date()): { key: string; label: string; items: TaskHistoryEntry[] }[] {
  const groups: { key: string; label: string; items: TaskHistoryEntry[] }[] = [];
  for (const e of entries) {
    const key = dayKeyOf(new Date(e.recorded_at));
    const last = groups[groups.length - 1];
    if (last && last.key === key) last.items.push(e);
    else groups.push({ key, label: dayLabel(e.recorded_at, now), items: [e] });
  }
  return groups;
}

/** Single-task status → the same run summary that a sync `vd_task_run` returned. */
function runResultFromTask(t: TaskInfo): TaskRunResult | null {
  const lr = (t as TaskStatusResult).last_run;
  if (!lr) return null;
  const hist = t.history ?? [];
  const tail = lr.executed > 0 ? hist.slice(-lr.executed) : [];
  const steps: TaskStepResult[] = tail.map((h) => ({
    index: h.index,
    op: h.op,
    ok: h.ok,
    error: h.error,
    ms: h.ms,
  }));
  return {
    ok: lr.ok,
    task_id: t.task_id,
    executed: lr.executed,
    total: lr.total,
    steps,
    desktop: t.desktop,
    pid: t.pid,
    window: t.window,
    state: t.state,
  };
}

export function TaskPanel({
  onLog,
  onTasksChanged = defaultOnTasksChanged,
  onTaskClosed = defaultOnTaskClosed,
}: Props) {
  const [goal, setGoal] = useState("");
  const [planText, setPlanText] = useState("");
  const [tasks, setTasks] = useState<TaskInfo[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [lastRun, setLastRun] = useState<TaskRunResult | null>(null);
  const [lastStep, setLastStep] = useState<TaskStepResult | null>(null);
  const [shot, setShot] = useState<TaskShot | null>(null);
  const [cursor, setCursor] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Alpha 14: list filter, inline rename and the harness concurrency cap.
  const [filter, setFilter] = useState("");
  const [onlyRunning, setOnlyRunning] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [maxRunning, setMaxRunning] = useState<number | null>(null);
  // Alpha 15: state filter + editable concurrency cap (vd_task_set_max_running).
  const [stateFilter, setStateFilter] = useState<TaskStateFilter>("all");
  const [maxDraft, setMaxDraft] = useState("");
  // Alpha 16: persisted history (completed / failed / cancelled runs).
  const [past, setPast] = useState<TaskHistoryEntry[]>([]);
  const [pastOpen, setPastOpen] = useState(true);
  // Alpha 18: export buttons (disabled while a file is being written) + last result.
  const [exporting, setExporting] = useState<"json" | "csv" | null>(null);
  const [lastExport, setLastExport] = useState<TaskHistoryExportInfo | null>(null);
  // Alpha 30: plan submitted per task id (filled at submit, read when the run
  // is recorded) + the last history rerun for the smoke snapshot.
  const runPlansRef = useRef<Map<string, Record<string, unknown>[]>>(new Map());
  const [lastRerun, setLastRerun] = useState<TaskRerunInfo | null>(null);
  // Alpha 31: expanded saved-plan inspector (one history row at a time), the
  // last per-step resume, and the step offset of a resumed run per task id.
  const [openPlanId, setOpenPlanId] = useState<string | null>(null);
  const [lastResume, setLastResume] = useState<TaskResumeInfo | null>(null);
  const resumeOffsetsRef = useRef<Map<string, number>>(new Map());
  const recordedKeys = useRef<Set<string>>(new Set());
  const shotSeq = useRef(0);
  // Latest selection for async callbacks (poll / finish / detail fetch).
  const selectedRef = useRef<string | null>(null);
  // Tasks we have seen running in the background: id → true until a poll sees them idle.
  const prevRunning = useRef<Map<string, boolean>>(new Map());
  // Alpha 20: harness SSE link state + push counters (also surfaced in the smoke snapshot).
  const [sseState, setSseState] = useState<HarnessLinkState | "unknown">("unknown");
  const [sseEventCount, setSseEventCount] = useState(0);
  const [reconcileCount, setReconcileCount] = useState(0);
  const sseStateRef = useRef<HarnessLinkState | "unknown">("unknown");
  const harnessEventHandlerRef = useRef<(evt: HarnessEvent) => void>(() => {});
  const closingIdsRef = useRef<Set<string>>(new Set());
  // Dedupes concurrent settle calls (SSE "finished" vs fallback poll) per run.
  const settledRunsRef = useRef<Map<string, string>>(new Map());

  const task = tasks.find((t) => t.task_id === selectedId) ?? null;
  const anyRunning = tasks.some((t) => !!t.running);
  const runningCount = tasks.filter((t) => t.running).length;
  const atCap = maxRunning != null && runningCount >= maxRunning;
  const needle = filter.trim().toLowerCase();
  const visibleTasks = tasks.filter((t) => {
    if (onlyRunning && !t.running) return false;
    if (stateFilter !== "all" && taskStateBucket(t) !== stateFilter) return false;
    if (!needle) return true;
    return `${t.goal ?? ""} ${t.task_id} ${t.desktop ?? ""}`.toLowerCase().includes(needle);
  });
  const visiblePast = past.filter((e) => {
    if (onlyRunning) return false;
    if (stateFilter === "running" || stateFilter === "idle") return false;
    if (stateFilter === "completed" && !e.ok) return false;
    if (stateFilter === "failed" && e.ok) return false;
    if (!needle) return true;
    return `${e.goal ?? ""} ${e.task_id} ${e.desktop ?? ""} ${e.failed_step?.error ?? ""}`.toLowerCase().includes(needle);
  });
  const pastGroups = groupPastByDay(visiblePast);
  const taskRef = useRef<TaskInfo | null>(task);
  taskRef.current = task;

  // Alpha 20: subscribe to main-process harness SSE events before the first
  // hydrate so no `running` / `progress` / `finished` push is missed.
  useEffect(() => {
    const bus = window.vdmcp?.harness;
    if (!bus) return;
    let alive = true;
    const off = bus.subscribe((evt) => {
      harnessEventHandlerRef.current(evt);
    });
    // Link events are not replayed: if the harness connected before this
    // panel subscribed (first task-tab click starts the status call), seed the
    // current state once so the console does not stay on "unknown".
    if (typeof bus.state === "function") {
      void Promise.resolve(bus.state())
        .then((state) => {
          if (!alive || sseStateRef.current !== "unknown") return;
          if (state === "connected" || state === "connecting" || state === "reconnecting") {
            harnessEventHandlerRef.current({ kind: "link", state });
          }
        })
        .catch(() => {});
    }
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  // Hydrate from the harness on mount: switching dock tabs unmounts this
  // panel while tasks keep running inside vdmcp-harness.
  useEffect(() => {
    void refresh(undefined, true, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Alpha 16: load the persisted history once on mount.
  useEffect(() => {
    let alive = true;
    const store = window.vdmcp?.history;
    if (!store) return;
    void (async () => {
      try {
        const r = await store.list();
        if (alive && r?.ok && Array.isArray(r.entries)) setPast(r.entries);
      } catch {
        /* history is best-effort; a missing store must never block the console */
      }
    })();
    return () => {
      alive = false;
    };
  }, []);

  // Alpha 16: persist every finished run the live list reports (completed /
  // failed). Repeated polls see the same run again — the main store dedupes,
  // and `recordedKeys` keeps it to one RPC per run.
  useEffect(() => {
    const store = window.vdmcp?.history;
    if (!store) return;
    for (const t of tasks) {
      if (t.running) continue;
      const lr = t.last_run;
      if (!lr || lr.cancelled) continue;
      const input: TaskHistoryEntryInput = {
        task_id: t.task_id,
        goal: t.goal ?? "",
        desktop: t.desktop ?? "",
        ok: !!lr.ok,
        cancelled: false,
        executed: lr.executed ?? 0,
        total: lr.total ?? 0,
        ms: lr.ms ?? 0,
        failed_step: lr.ok ? null : (lr.failed_step ?? null),
        // Alpha 30: keep the submitted plan so the row can be re-run.
        plan: runPlansRef.current.get(t.task_id) ?? null,
      };
      const key = pastEntryKey({ ...input, cancelled: false, id: "", recorded_at: 0 });
      if (recordedKeys.current.has(key)) continue;
      recordedKeys.current.add(key);
      void (async () => {
        try {
          const r = await store.record(input);
          if (r?.ok && Array.isArray(r.entries)) setPast(r.entries);
          else recordedKeys.current.delete(key);
        } catch {
          recordedKeys.current.delete(key);
        }
      })();
    }
  }, [tasks]);

  // Keep the cap input in sync with what the harness reports, unless the
  // user is currently typing into it.
  useEffect(() => {
    if (typeof document !== "undefined" && document.activeElement?.id === "vdmcp-max-running") return;
    if (maxRunning != null) setMaxDraft(String(maxRunning));
  }, [maxRunning]);

  useEffect(() => {
    taskSnapshot = {
      task_id: task?.task_id ?? null,
      desktop: task?.desktop ?? null,
      state: task?.state ?? null,
      step_count: task?.step_count ?? 0,
      ok_count: task?.ok_count ?? 0,
      failed_count: task?.failed_count ?? 0,
      cursor,
      last_run: lastRun ? { executed: lastRun.executed, total: lastRun.total, ok: lastRun.ok } : null,
      shot: shot ? { width: shot.width, height: shot.height } : null,
      running: !!task?.running,
      current_op: task?.current_op ?? null,
      executed: task?.executed ?? 0,
      total: task?.total ?? 0,
      running_count: tasks.filter((t) => t.running).length,
      max_running: maxRunning,
      filter,
      filter_state: stateFilter,
      only_running: onlyRunning,
      max_draft: maxDraft,
      renaming: renamingId,
      history_count: past.length,
      history_open: pastOpen,
      history: visiblePast.map((e) => ({
        id: e.id,
        task_id: e.task_id,
        goal: e.goal,
        desktop: e.desktop,
        ok: e.ok,
        cancelled: e.cancelled,
        executed: e.executed,
        total: e.total,
        state: pastRowState(e).text,
        failed_step: e.failed_step ?? null,
        error: e.failed_step?.error ?? null,
        day: dayLabel(e.recorded_at),
        recorded_at: e.recorded_at,
        has_plan: Array.isArray(e.plan) && e.plan.length > 0,
        plan_steps: Array.isArray(e.plan) ? e.plan.length : 0,
      })),
      history_export: lastExport ? { ...lastExport } : null,
      sse_state: sseState,
      sse_events: sseEventCount,
      reconcile_count: reconcileCount,
      last_rerun: lastRerun ? { ...lastRerun } : null,
      last_resume: lastResume ? { ...lastResume } : null,
      tasks: tasks.map((t) => ({
        task_id: t.task_id,
        goal: t.goal,
        desktop: t.desktop,
        state: t.state,
        running: !!t.running,
        current_op: t.current_op ?? null,
        executed: t.executed ?? 0,
        total: t.total ?? 0,
        step_count: t.step_count ?? 0,
        failed_count: t.failed_count ?? 0,
        pid: t.pid,
        window: t.window,
        last_run: t.last_run ?? null,
      })),
    };
  }, [task, tasks, cursor, lastRun, shot, maxRunning, filter, stateFilter, onlyRunning, maxDraft, renamingId, past, pastOpen, lastExport, sseState, sseEventCount, reconcileCount, lastRerun, lastResume]);

  function parsePlan(): { steps: Record<string, unknown>[] } | { error: string } {
    let parsed: unknown;
    try {
      parsed = JSON.parse(planText);
    } catch (err) {
      return { error: `计划不是合法 JSON：${err instanceof Error ? err.message : String(err)}` };
    }
    if (!Array.isArray(parsed) || parsed.length === 0) return { error: "计划必须是非空的 JSON 步骤数组" };
    if (!parsed.every((s) => s && typeof s === "object" && !Array.isArray(s))) {
      return { error: "计划里的每一步都必须是 JSON 对象" };
    }
    return { steps: parsed as Record<string, unknown>[] };
  }

  /** Merge a single-task status payload into the local task list. */
  function adoptDetail(d: TaskInfo) {
    setTasks((prev) => {
      const i = prev.findIndex((t) => t.task_id === d.task_id);
      if (i < 0) return [...prev, d];
      const next = prev.slice();
      next[i] = { ...prev[i], ...d };
      return next;
    });
  }

  /** Rebuild the per-task view (verdict, cursor, screenshot) from a full status payload. */
  function hydrateFrom(d: TaskInfo) {
    const res = runResultFromTask(d);
    setLastRun(res);
    setCursor(res?.executed ?? 0);
    setLastStep(null);
    setShot(null);
    setError(null);
  }

  function selectTask(t: TaskInfo) {
    if (t.task_id === selectedRef.current || busy) return;
    selectedRef.current = t.task_id;
    setSelectedId(t.task_id);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    setError(null);
    void (async () => {
      const d = await callTask<TaskStatusResult>("status", { task_id: t.task_id });
      if (d.ok && d.data?.task_id && selectedRef.current === t.task_id) {
        const detail = d.data as TaskInfo;
        adoptDetail(detail);
        hydrateFrom(detail);
      }
    })();
  }

  /**
   * Read all tasks, then the selected task's detail (history, last_run).
   * `taskId` selects a specific task; otherwise the current selection is kept
   * (or the first task is adopted — the state-recovery path after a reload).
   */
  async function refresh(taskId?: string, quiet = false, hydrate = false): Promise<TaskInfo | null> {
    const r = await callTask<TaskStatusResult>("status", {});
    if (!r.ok || !r.data || !Array.isArray(r.data.tasks)) {
      if (!quiet) {
        setError(`刷新任务状态失败：${errText(r)}`);
        onLog("err", `任务状态读取失败：${errText(r)}`);
      }
      return null;
    }
    if (typeof r.data.max_running === "number") setMaxRunning(r.data.max_running);
    const list = r.data.tasks;
    let id = taskId ?? selectedRef.current;
    if (!id || !list.some((t) => t.task_id === id)) id = list[0]?.task_id ?? null;
    selectedRef.current = id;
    setSelectedId(id);
    setTasks(list);
    for (const t of list) {
      if (t.running) prevRunning.current.set(t.task_id, true);
    }
    if (!id) return null;
    let detail: TaskInfo | null = list.find((t) => t.task_id === id) ?? null;
    const d = await callTask<TaskStatusResult>("status", { task_id: id });
    if (d.ok && d.data?.task_id && selectedRef.current === id) {
      detail = d.data as TaskInfo;
      adoptDetail(detail);
      if (hydrate) hydrateFrom(detail);
    }
    return detail;
  }

  async function handleStart() {
    if (busy) return;
    setBusy("start");
    setError(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    setLastRerun(null);
    setLastResume(null);
    const args: Record<string, unknown> = {};
    const g = goal.trim();
    if (g) args.goal = g;
    const r = await callTask<{ task_id: string; desktop: string; state?: string; verified?: boolean }>("start", args);
    setBusy(null);
    if (!r.ok || !r.data) {
      const msg = errText(r);
      setError(`开始任务失败：${msg}`);
      onLog("err", `开始任务失败：${msg}`);
      return;
    }
    const t: TaskInfo = { task_id: r.data.task_id, desktop: r.data.desktop, state: r.data.state ?? "open", goal: g };
    selectedRef.current = t.task_id;
    setSelectedId(t.task_id);
    setTasks((prev) => [...prev, t]);
    onLog("ok", `任务 ${t.task_id} 已开始（${COPY.desktopNoun} ${t.desktop}）`);
    await refresh(t.task_id, true, false);
    onTasksChanged();
  }

  /** Merge a live status row into the local task list, keeping fetched detail fields. */
  function mergeTaskRow(row: TaskInfo) {
    setTasks((prev) => {
      const i = prev.findIndex((t) => t.task_id === row.task_id);
      if (i < 0) return [...prev, row];
      const old = prev[i];
      if (!old) return [...prev, row];
      const merged: TaskInfo = { ...old, ...row };
      if (old.history && !row.history) merged.history = old.history;
      const next = prev.slice();
      next[i] = merged;
      return next;
    });
  }

  /**
   * Alpha 20: one full status reconciliation. While SSE is connected this runs
   * as a low-frequency safety net (and immediately after a reconnect); when
   * SSE is down it falls back to the Alpha 13 300 ms cadence.
   */
  async function reconcileOnce() {
    const r = await callTask<TaskStatusResult>("status", {});
    if (!r.ok || !r.data || !Array.isArray(r.data.tasks)) return;
    setReconcileCount((n) => n + 1);
    if (typeof r.data.max_running === "number") setMaxRunning(r.data.max_running);
    const list = r.data.tasks;
    for (const t of list) {
      if (t.running) prevRunning.current.set(t.task_id, true);
    }
    setTasks((prev) => {
      const byId = new Map(prev.map((p) => [p.task_id, p] as const));
      return list.map((t) => {
        const old = byId.get(t.task_id);
        if (!old) return t;
        const merged: TaskInfo = { ...old, ...t };
        if (old.history && !t.history) merged.history = old.history;
        return merged;
      });
    });
    const finished: TaskInfo[] = [];
    for (const t of list) {
      if (t.running) continue;
      if (prevRunning.current.get(t.task_id)) {
        prevRunning.current.delete(t.task_id);
        finished.push(t);
      }
    }
    for (const id of [...prevRunning.current.keys()]) {
      if (!list.some((t) => t.task_id === id)) prevRunning.current.delete(id);
    }
    for (const f of finished) await settleFinished(f);
  }

  /** Settle a task whose background plan just ended (SSE `finished` or fallback poll). */
  async function settleFinished(f: TaskInfo) {
    const hint = (f as TaskStatusResult).last_run;
    const hintSig = hint
      ? `${hint.ms ?? ""}|${hint.ok}|${hint.cancelled ? 1 : 0}|${hint.executed}/${hint.total}|${hint.failed_step?.error ?? ""}`
      : "";
    if (hintSig && settledRunsRef.current.get(f.task_id) === hintSig) return;
    if (hintSig) settledRunsRef.current.set(f.task_id, hintSig);
    let detail: TaskInfo = f;
    const d = await callTask<TaskStatusResult>("status", { task_id: f.task_id });
    if (d.ok && d.data?.task_id) {
      detail = d.data as TaskInfo;
      adoptDetail(detail);
    }
    const lr = (detail as TaskStatusResult).last_run;
    if (!lr) {
      if (hintSig) settledRunsRef.current.delete(f.task_id);
      return;
    }
    const res = runResultFromTask(detail);
    const resumeBase = resumeOffsetsRef.current.get(f.task_id) ?? 0;
    resumeOffsetsRef.current.delete(f.task_id);
    if (res && selectedRef.current === f.task_id) {
      setLastRun(res);
      // Alpha 31: a resumed run executed only the suffix — keep the cursor in
      // composer-plan coordinates (fromIndex + executed).
      setCursor(resumeBase + res.executed);
      if (lr.ok) {
        setError(null);
      } else if (!lr.cancelled) {
        const failed = res.steps?.find((s) => !s.ok);
        const why = failed?.error ? `：${failed.error}` : "";
        setError(`计划在第 ${(failed?.index ?? Math.max(0, lr.executed - 1)) + 1} 步（${failed?.op ?? "?"}）失败${why}`);
      }
    }
    if (lr.ok) {
      onLog("ok", `任务 ${f.task_id} 计划完成 ${lr.executed}/${lr.total} 步（${lr.ms} ms）`);
    } else if (lr.cancelled) {
      onLog("info", `任务 ${f.task_id} 的计划已取消`);
    } else {
      const failed = res?.steps?.find((s) => !s.ok);
      onLog(
        "err",
        `任务 ${f.task_id} 计划执行 ${lr.executed}/${lr.total} 步后停止：${failed?.op ?? "?"} 失败`,
      );
    }
    onTasksChanged();
  }

  // Alpha 20: apply one server push to the task list / cap. Authoritative
  // snapshots still come from `vd_task_status` during reconciliation.
  function handleHarnessEvent(evt: HarnessEvent) {
    if (evt.kind === "link") {
      const prev = sseStateRef.current;
      sseStateRef.current = evt.state;
      setSseState(evt.state);
      if (evt.state === "connected" && prev !== "connected") {
        // Reconnected (or first attach): drop any missed window immediately.
        void reconcileOnce();
      }
      return;
    }
    setSseEventCount((n) => n + 1);
    if (evt.kind === "cap") {
      if (Number.isFinite(evt.max_running) && evt.max_running > 0) setMaxRunning(evt.max_running);
      return;
    }
    const id = evt.task_id;
    if (!id) return;
    if (evt.event === "closed") {
      if (closingIdsRef.current.has(id)) return;
      const wasSelected = selectedRef.current === id;
      prevRunning.current.delete(id);
      settledRunsRef.current.delete(id);
      setTasks((prev) => prev.filter((t) => t.task_id !== id));
      if (wasSelected) {
        selectedRef.current = null;
        setSelectedId(null);
        setLastRun(null);
        setLastStep(null);
        setShot(null);
        setCursor(0);
        setError(null);
        void refresh(undefined, true, false);
      }
      onTasksChanged();
      return;
    }
    const row = evt.task;
    if (!row || row.task_id !== id) return;
    if (evt.event === "finished") {
      if (row.running) prevRunning.current.set(id, true);
      else prevRunning.current.delete(id);
      mergeTaskRow(row);
      void settleFinished(row);
      return;
    }
    if (row.running) prevRunning.current.set(id, true);
    mergeTaskRow(row);
    if (evt.event === "started" && !selectedRef.current) {
      selectedRef.current = id;
      setSelectedId(id);
    }
  }
  harnessEventHandlerRef.current = handleHarnessEvent;

  // Alpha 20: push-first task updates, with fallback polling. Connected: a
  // 5 s reconciliation runs only while a plan is running. Disconnected: the
  // Alpha 13 300 ms poll returns while running (1.5 s when idle) until the
  // transport reconnects and does one immediate full reconciliation.
  useEffect(() => {
    const connected = sseState === "connected";
    const needFallback = !connected && sseState !== "unknown";
    if (!anyRunning && !needFallback) return;
    let cancelled = false;
    let inflight = false;
    const interval = connected
      ? RECONCILE_INTERVAL_MS
      : anyRunning
        ? POLL_INTERVAL_MS
        : POLL_FALLBACK_IDLE_MS;
    const tick = async () => {
      if (inflight) return;
      inflight = true;
      try {
        if (!cancelled) await reconcileOnce();
      } finally {
        inflight = false;
      }
    };
    const timer = window.setInterval(() => void tick(), interval);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [anyRunning, sseState]);

  async function handleRun() {
    const cur = taskRef.current;
    if (!cur || busy || cur.running) return;
    if (atCap) {
      const msg = `已达并发上限（${runningCount}/${maxRunning} 个任务正在运行），请先等待完成或取消一个任务`;
      setError(msg);
      onLog("err", msg);
      return;
    }
    const parsed = parsePlan();
    if ("error" in parsed) {
      setError(parsed.error);
      onLog("err", parsed.error);
      return;
    }
    setBusy("run");
    setError(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    setLastResume(null);
    const id = cur.task_id;
    settledRunsRef.current.delete(id);
    resumeOffsetsRef.current.delete(id);
    // Alpha 30: remember the plan before submitting so the history record for
    // this run (written as soon as `last_run` settles) can persist it.
    runPlansRef.current.set(id, parsed.steps);
    const r = await callTask<TaskRunResult>("run", { task_id: id, plan: parsed.steps, wait: false });
    setBusy(null);
    if (r.ok && r.data) {
      const data = r.data;
      const total = data.total ?? parsed.steps.length;
      prevRunning.current.set(id, true);
      setTasks((prev) =>
        prev.map((t) =>
          t.task_id === id
            ? {
                ...t,
                running: true,
                state: "running",
                executed: Math.max(t.executed ?? 0, data.executed ?? 0),
                total,
                current_op: t.running ? (t.current_op ?? null) : null,
              }
            : t,
        ),
      );
      onLog("ok", `任务 ${id} 已提交后台运行（${total} 步），进度见任务台`);
      return;
    }
    runPlansRef.current.delete(id);
    const msg = errText(r);
    const payload = parseToolPayload(msg) as TaskRunResult | null;
    if (payload && Array.isArray(payload.steps)) {
      setLastRun(payload);
      setCursor(payload.executed);
      const failed = payload.steps.find((s) => !s.ok);
      const why = failed?.error ? `：${failed.error}` : "";
      setError(`计划在第 ${(failed?.index ?? 0) + 1} 步（${failed?.op ?? "?"}）失败${why}`);
      onLog("err", `任务计划执行 ${payload.executed}/${payload.total} 步后停止：${failed?.op ?? "?"} 失败`);
    } else {
      setError(`运行计划失败：${msg}`);
      onLog("err", `运行计划失败：${msg}`);
    }
    await refresh(id, true, false);
  }

  // Alpha 30: re-run a finished run from the persisted history — restore its
  // goal + plan into the composer, start a fresh task and submit the plan.
  // The original history entry and its desktop are untouched.
  async function handleRerun(entry: TaskHistoryEntry) {
    if (busy) return;
    if (atCap) {
      const msg = `已达并发上限（${runningCount}/${maxRunning} 个任务正在运行），请先等待完成或取消一个任务`;
      setError(msg);
      onLog("err", msg);
      return;
    }
    const steps = Array.isArray(entry.plan) && entry.plan.length > 0 ? entry.plan : null;
    if (!steps) {
      const msg = "这条历史记录没有保存计划，无法重跑";
      setError(msg);
      onLog("err", msg);
      return;
    }
    setBusy("rerun");
    setError(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    setLastResume(null);
    const g = (entry.goal ?? "").trim();
    setGoal(g);
    setPlanText(JSON.stringify(steps, null, 2));
    const args: Record<string, unknown> = {};
    if (g) args.goal = g;
    const started = await callTask<{ task_id: string; desktop: string; state?: string; verified?: boolean }>("start", args);
    if (!started.ok || !started.data) {
      setBusy(null);
      const msg = errText(started);
      setError(`重跑失败：无法开始任务：${msg}`);
      onLog("err", `重跑失败：无法开始任务：${msg}`);
      return;
    }
    const t: TaskInfo = { task_id: started.data.task_id, desktop: started.data.desktop, state: started.data.state ?? "open", goal: g };
    selectedRef.current = t.task_id;
    setSelectedId(t.task_id);
    setTasks((prev) => [...prev, t]);
    settledRunsRef.current.delete(t.task_id);
    runPlansRef.current.set(t.task_id, steps);
    const run = await callTask<TaskRunResult>("run", { task_id: t.task_id, plan: steps, wait: false });
    setBusy(null);
    if (run.ok && run.data) {
      const data = run.data;
      const total = data.total ?? steps.length;
      prevRunning.current.set(t.task_id, true);
      setTasks((prev) =>
        prev.map((x) =>
          x.task_id === t.task_id
            ? {
                ...x,
                running: true,
                state: "running",
                executed: Math.max(x.executed ?? 0, data.executed ?? 0),
                total,
                current_op: null,
              }
            : x,
        ),
      );
      setLastRerun({ from_id: entry.id, from_task_id: entry.task_id, task_id: t.task_id, goal: g, steps: steps.length });
      onLog("ok", `已从历史记录重跑为任务 ${t.task_id}（${total} 步，原任务 ${entry.task_id}）`);
      await refresh(t.task_id, true, false);
      onTasksChanged();
      return;
    }
    runPlansRef.current.delete(t.task_id);
    const msg = errText(run);
    setError(`重跑失败：${msg}`);
    onLog("err", `重跑失败：${msg}`);
    await refresh(t.task_id, true, false);
    onTasksChanged();
  }

  // Alpha 31: resume a saved plan from one step on its ORIGINAL task — the
  // desktop (window / control state) left by the earlier steps is kept. Only
  // offered while that task is alive in this harness session.
  async function handleResume(entry: TaskHistoryEntry, fromIndex: number) {
    if (busy) return;
    if (atCap) {
      const msg = `已达并发上限（${runningCount}/${maxRunning} 个任务正在运行），请先等待完成或取消一个任务`;
      setError(msg);
      onLog("err", msg);
      return;
    }
    const slice = resumeSlice(entry.plan, fromIndex);
    if (!slice) {
      const msg = "这条历史记录没有可继续的计划步骤";
      setError(msg);
      onLog("err", msg);
      return;
    }
    const live = liveTaskForEntry(entry.task_id, entry.desktop, tasks);
    if (!live) {
      const msg = "原任务已不在当前会话中或正在运行，无法从该步继续（可用「重跑」在新任务上执行整份计划）";
      setError(msg);
      onLog("err", msg);
      return;
    }
    const id = live.task_id;
    const steps = entry.plan as Record<string, unknown>[];
    setBusy("resume");
    setError(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(fromIndex);
    const g = (entry.goal ?? "").trim();
    setGoal(g);
    setPlanText(JSON.stringify(steps, null, 2));
    selectedRef.current = id;
    setSelectedId(id);
    settledRunsRef.current.delete(id);
    // History keeps the FULL plan so a later 重跑 replays the complete plan.
    runPlansRef.current.set(id, steps);
    resumeOffsetsRef.current.set(id, fromIndex);
    const run = await callTask<TaskRunResult>("run", { task_id: id, plan: slice.steps, wait: false });
    setBusy(null);
    if (run.ok && run.data) {
      const data = run.data;
      const total = data.total ?? slice.steps.length;
      prevRunning.current.set(id, true);
      setTasks((prev) =>
        prev.map((x) =>
          x.task_id === id
            ? {
                ...x,
                running: true,
                state: "running",
                executed: Math.max(x.executed ?? 0, data.executed ?? 0),
                total,
                current_op: null,
              }
            : x,
        ),
      );
      setLastResume({
        from_id: entry.id,
        task_id: id,
        goal: g,
        from_step: fromIndex + 1,
        steps: slice.steps.length,
        total: slice.total,
      });
      onLog(
        "ok",
        `已从历史记录第 ${fromIndex + 1} 步继续任务 ${id}（执行第 ${fromIndex + 1}–${slice.total} 步，共 ${slice.steps.length} 步）`,
      );
      await refresh(id, true, false);
      onTasksChanged();
      return;
    }
    resumeOffsetsRef.current.delete(id);
    const msg = errText(run);
    setError(`续跑失败：${msg}`);
    onLog("err", `续跑失败：${msg}`);
    await refresh(id, true, false);
    onTasksChanged();
  }

  async function handleStep() {
    const cur = taskRef.current;
    if (!cur || busy || cur.running) return;
    const parsed = parsePlan();
    if ("error" in parsed) {
      setError(parsed.error);
      onLog("err", parsed.error);
      return;
    }
    if (cursor >= parsed.steps.length) {
      setError("计划已经执行完毕，没有下一步");
      return;
    }
    const step = parsed.steps[cursor];
    setBusy("step");
    setError(null);
    const r = await callTask<TaskStepResult>("step", { task_id: cur.task_id, step });
    setBusy(null);
    const advance = () => setCursor((c) => c + 1);
    if (r.ok && r.data) {
      setLastStep(r.data);
      advance();
      const op = r.data.op || String(step.op ?? "?");
      onLog(
        r.data.ok ? "ok" : "err",
        `单步 #${cursor + 1} ${op} · ${r.data.ok ? "成功" : r.data.error || "失败"}（${r.data.ms ?? 0} ms）`,
      );
      await refresh(cur.task_id, true, false);
      return;
    }
    const msg = errText(r);
    const payload = parseToolPayload(msg) as TaskStepResult | null;
    if (payload && typeof payload.op === "string") {
      setLastStep(payload);
      advance();
      setError(`第 ${cursor + 1} 步（${payload.op}）失败：${payload.error ?? "未知错误"}`);
      onLog("err", `单步 #${cursor + 1} ${payload.op} 失败：${payload.error ?? "未知错误"}`);
    } else {
      setError(`执行单步失败：${msg}`);
      onLog("err", `执行单步失败：${msg}`);
    }
    await refresh(cur.task_id, true, false);
  }

  async function handleScreenshot() {
    const cur = taskRef.current;
    if (!cur || busy || cur.running) return;
    setBusy("shot");
    setError(null);
    const r = await callTask<ShotMeta & { saved?: string }>("screenshot", { task_id: cur.task_id });
    setBusy(null);
    if (!r.ok || !r.image || !r.data) {
      const msg = errText(r);
      setError(`任务截屏失败：${msg}`);
      onLog("err", `任务截屏失败：${msg}`);
      return;
    }
    const width = Number(r.data.width) || 0;
    const height = Number(r.data.height) || 0;
    setShot({ url: r.image, width, height, seq: ++shotSeq.current, saved: r.data.saved });
    onLog("ok", `任务截屏 ${width}×${height}`);
    await refresh(cur.task_id, true, false);
  }

  async function handleClose() {
    const cur = taskRef.current;
    if (!cur || busy) return;
    setBusy("close");
    setError(null);
    const id = cur.task_id;
    const desk = cur.desktop ?? null;
    // SSE `closed` for this id is handled locally below (avoids double selection churn).
    closingIdsRef.current.add(id);
    const r = await callTask<{ task_id: string; desktop: string; steps?: number; cancelled_run?: boolean }>("close", {
      task_id: id,
    }).finally(() => closingIdsRef.current.delete(id));
    setBusy(null);
    if (!r.ok) {
      const msg = errText(r);
      setError(`关闭任务失败：${msg}`);
      onLog("err", `关闭任务失败：${msg}`);
      return;
    }
    const cancelledRun = !!r.data?.cancelled_run;
    onLog("ok", cancelledRun ? `任务 ${id} 已取消运行并关闭，桌面里的进程已清理` : `任务 ${id} 已关闭，桌面里的进程已清理`);
    // Alpha 16: closing a running task cancels its plan — keep that run in the
    // persisted history too (the task leaves the live list right away).
    if (cur.running) {
      const store = window.vdmcp?.history;
      if (store) {
        const input: TaskHistoryEntryInput = {
          task_id: id,
          goal: cur.goal ?? "",
          desktop: desk ?? "",
          ok: false,
          cancelled: true,
          executed: cur.executed ?? 0,
          total: cur.total ?? 0,
          ms: 0,
          failed_step: null,
          plan: runPlansRef.current.get(id) ?? null,
        };
        recordedKeys.current.add(pastEntryKey({ ...input, cancelled: true, id: "", recorded_at: 0 }));
        try {
          const saved = await store.record(input);
          if (saved?.ok && Array.isArray(saved.entries)) setPast(saved.entries);
        } catch {
          /* best-effort */
        }
      }
    }
    prevRunning.current.delete(id);
    settledRunsRef.current.delete(id);
    runPlansRef.current.delete(id);
    resumeOffsetsRef.current.delete(id);
    const rest = tasks.filter((t) => t.task_id !== id);
    setTasks(rest);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    const next = rest[0] ?? null;
    selectedRef.current = next?.task_id ?? null;
    setSelectedId(next?.task_id ?? null);
    onTaskClosed(desk);
    if (next) {
      const d = await callTask<TaskStatusResult>("status", { task_id: next.task_id });
      if (d.ok && d.data?.task_id && selectedRef.current === next.task_id) {
        const detail = d.data as TaskInfo;
        adoptDetail(detail);
        hydrateFrom(detail);
      }
    }
  }

  function startRename(t: TaskInfo) {
    setRenamingId(t.task_id);
    setRenameDraft(t.goal ?? "");
    setError(null);
  }

  async function commitRename(t: TaskInfo) {
    const next = renameDraft.trim();
    if (!next) {
      setError("任务名不能为空");
      onLog("err", "重命名失败：任务名不能为空");
      return;
    }
    if (next === (t.goal ?? "").trim()) {
      setRenamingId(null);
      return;
    }
    setBusy("rename");
    const r = await callTask<{ ok: boolean; task_id: string; goal: string }>("rename", { task_id: t.task_id, goal: next });
    setBusy(null);
    if (!r.ok || !r.data?.ok) {
      const msg = errText(r);
      setError(`重命名失败：${msg}`);
      onLog("err", `重命名任务 ${t.task_id} 失败：${msg}`);
      return;
    }
    const saved = r.data.goal ?? next;
    setTasks((prev) => prev.map((x) => (x.task_id === t.task_id ? { ...x, goal: saved } : x)));
    setRenamingId(null);
    onLog("ok", `任务 ${t.task_id} 已重命名为「${saved}」`);
  }

  // Alpha 16: wipe the persisted history (the file itself is removed).
  async function clearPast() {
    const store = window.vdmcp?.history;
    if (!store) return;
    try {
      const r = await store.clear();
      if (r?.ok) {
        setPast([]);
        setLastExport(null);
        onLog("info", "已清空任务历史记录");
      } else {
        const msg = r?.error ?? "未知错误";
        setError(`清空历史记录失败：${msg}`);
        onLog("err", `清空历史记录失败：${msg}`);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(`清空历史记录失败：${msg}`);
      onLog("err", `清空历史记录失败：${msg}`);
    }
  }

  // Alpha 18: export the whole persisted history (not just the filtered rows)
  // as JSON or CSV through the main-process store; show where it went inline.
  async function exportPast(format: "json" | "csv") {
    const store = window.vdmcp?.history;
    if (!store || exporting) return;
    setExporting(format);
    setError(null);
    try {
      const r = await store.export(format);
      if (r?.ok && r.path && r.filename) {
        const info: TaskHistoryExportInfo = {
          format: r.format === "csv" ? "csv" : "json",
          filename: r.filename,
          path: r.path,
          count: typeof r.count === "number" ? r.count : 0,
        };
        setLastExport(info);
        onLog("ok", `已导出历史 ${info.format.toUpperCase()}：${info.filename}（${info.count} 条）→ ${info.path}`);
      } else {
        const msg = r?.error ?? "未知错误";
        setError(`导出历史失败：${msg}`);
        onLog("err", `导出历史失败：${msg}`);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(`导出历史失败：${msg}`);
      onLog("err", `导出历史失败：${msg}`);
    } finally {
      setExporting(null);
    }
  }

  // Alpha 15: change the harness concurrency cap at runtime (1–16, no restart).
  async function applyMaxRunning() {
    const raw = maxDraft.trim();
    const n = Number(raw);
    if (!/^\d+$/.test(raw) || !Number.isInteger(n) || n < 1 || n > 16) {
      const msg = "并发上限必须是 1–16 的整数";
      setError(msg);
      onLog("err", `设置并发上限失败：${msg}`);
      return;
    }
    setBusy("setmax");
    setError(null);
    const r = await callTask<{ ok: boolean; previous?: number; max_running: number; running_count?: number }>("setmax", {
      max_running: n,
    });
    setBusy(null);
    if (!r.ok || !r.data?.ok) {
      const msg = errText(r);
      setError(`设置并发上限失败：${msg}`);
      onLog("err", `设置并发上限失败：${msg}`);
      return;
    }
    const saved = typeof r.data.max_running === "number" ? r.data.max_running : n;
    setMaxRunning(saved);
    setMaxDraft(String(saved));
    onLog(
      "ok",
      `并发上限已设为 ${saved}${typeof r.data.running_count === "number" ? `（当前运行中 ${r.data.running_count}）` : ""}`,
    );
    onTasksChanged();
  }

  const lastFailed = lastRun?.steps?.find((s) => !s.ok);
  const history = task?.history ?? [];
  const running = !!task?.running;
  const executed = task?.executed ?? 0;
  const total = task?.total ?? 0;
  const pct = total > 0 ? Math.min(100, Math.round((executed / total) * 100)) : 0;
  const locked = !!busy || running;

  return (
    <div className="task-pane">
      {(tasks.length > 0 || past.length > 0) && (
        <div className="task-toolbar" role="search" aria-label="筛选任务">
          <input
            id="vdmcp-task-filter"
            className="input task-filter-input"
            type="search"
            placeholder="筛选任务（目标 / ID / 桌面）"
            aria-label="过滤任务"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            autoComplete="off"
          />
          <select
            id="vdmcp-task-filter-state"
            className="input task-filter-select"
            aria-label="按状态过滤任务"
            data-action="task-filter-state"
            value={stateFilter}
            onChange={(e) => setStateFilter(e.target.value as TaskStateFilter)}
          >
            <option value="all">全部状态</option>
            <option value="running">运行中</option>
            <option value="completed">已完成</option>
            <option value="failed">失败</option>
            <option value="idle">未运行</option>
          </select>
          <button
            type="button"
            className={`task-filter-toggle${onlyRunning ? " is-on" : ""}`}
            data-action="task-filter-running"
            aria-pressed={onlyRunning}
            title="只显示正在后台运行的任务"
            onClick={() => setOnlyRunning((v) => !v)}
          >
            只看运行中
          </button>
          <span className="task-cap-group" title="同时运行的计划上限（1–16），立即生效，无需重启 Harness">
            <label className="task-cap-label" htmlFor="vdmcp-max-running">
              并发上限
            </label>
            <input
              id="vdmcp-max-running"
              className="input task-cap-input num"
              type="number"
              min={1}
              max={16}
              step={1}
              inputMode="numeric"
              aria-label="并发上限（1–16）"
              value={maxDraft}
              disabled={!!busy}
              onChange={(e) => setMaxDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void applyMaxRunning();
                }
              }}
            />
            <button
              type="button"
              className="task-cap-apply"
              data-action="task-apply-max"
              disabled={!!busy}
              onClick={() => void applyMaxRunning()}
            >
              应用
            </button>
          </span>
        </div>
      )}

      <div className={`task-grid${tasks.length > 0 || past.length > 0 ? "" : " is-bare"}`}>
        {(tasks.length > 0 || past.length > 0) && (
          <div className="task-side">
            {tasks.length > 0 && (
              <section className="task-list-section" aria-label="活动任务">
                <div className="task-section-head">
                  <span className="task-section-title">活动任务</span>
                  <span className="task-section-count num">{tasks.length}</span>
                </div>
                <div className="task-list" role="group" aria-label="任务列表">
                  {visibleTasks.length === 0 && <div className="task-filter-empty">没有匹配的任务</div>}
                  {visibleTasks.map((t) => {
                    const active = t.task_id === selectedId;
                    const info = taskRowState(t);
                    if (renamingId === t.task_id) {
                      return (
                        <div key={t.task_id} className="task-item-wrap is-active">
                          <div className="task-item is-active task-item-edit">
                            <input
                              className="task-rename-input"
                              data-action="task-rename-input"
                              value={renameDraft}
                              onChange={(e) => setRenameDraft(e.target.value)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter") {
                                  e.preventDefault();
                                  void commitRename(t);
                                } else if (e.key === "Escape") {
                                  e.preventDefault();
                                  setRenamingId(null);
                                }
                              }}
                              aria-label={`重命名任务 ${t.task_id}`}
                              autoFocus
                              spellCheck={false}
                              autoComplete="off"
                            />
                            <button
                              type="button"
                              className="task-rename-btn"
                              data-action="task-rename-save"
                              title="保存任务名（Enter）"
                              aria-label="保存任务名"
                              onClick={() => void commitRename(t)}
                              disabled={!!busy}
                            >
                              <Check size={13} />
                            </button>
                            <button
                              type="button"
                              className="task-rename-btn"
                              data-action="task-rename-cancel"
                              title="取消（Esc）"
                              aria-label="取消重命名"
                              onClick={() => setRenamingId(null)}
                            >
                              <X size={13} />
                            </button>
                          </div>
                        </div>
                      );
                    }
                    return (
                      <div key={t.task_id} className={`task-item-wrap${active ? " is-active" : ""}`}>
                        <button
                          type="button"
                          className={`task-item${active ? " is-active" : ""}`}
                          data-action="task-select"
                          data-task-id={t.task_id}
                          aria-pressed={active}
                          title={t.goal ? `${t.goal} · ${t.task_id}` : t.task_id}
                          onClick={() => selectTask(t)}
                        >
                          <span className="task-item-goal">{t.goal?.trim() || "未命名任务"}</span>
                          <span className="task-item-meta num">
                            {t.task_id}
                            {t.desktop ? ` · ${t.desktop}` : ""} · {t.step_count ?? 0} 步
                          </span>
                          <span
                            className={`task-item-state${info.tone === "running" ? " is-running" : ""}${
                              info.tone === "failed" ? " is-failed" : ""
                            }`}
                          >
                            {info.text}
                          </span>
                        </button>
                        <button
                          type="button"
                          className="task-rename-btn task-rename-trigger"
                          data-action="task-rename"
                          data-task-id={t.task_id}
                          title="重命名任务"
                          aria-label={`重命名任务 ${t.task_id}`}
                          onClick={() => startRename(t)}
                        >
                          <Pencil size={13} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              </section>
            )}

            {past.length > 0 && (
              <section className="task-history-panel" aria-label="历史任务记录">
                <div className="task-history-head">
                  <button
                    type="button"
                    className="task-history-toggle"
                    data-action="task-history-toggle"
                    aria-expanded={pastOpen}
                    title="展开 / 收起已保存的历史任务记录"
                    onClick={() => setPastOpen((v) => !v)}
                  >
                    {pastOpen ? <ChevronDown size={13} aria-hidden="true" /> : <ChevronRight size={13} aria-hidden="true" />}
                    历史记录
                    <span className="task-history-count num">{past.length}</span>
                  </button>
                  <div className="task-history-actions">
                    <button
                      type="button"
                      className="task-history-export"
                      data-action="task-history-export-json"
                      title="把全部历史记录导出为 JSON 文件（不受当前筛选影响）"
                      disabled={!!exporting}
                      onClick={() => void exportPast("json")}
                    >
                      导出 JSON
                    </button>
                    <button
                      type="button"
                      className="task-history-export"
                      data-action="task-history-export-csv"
                      title="把全部历史记录导出为 CSV 表格（UTF-8，含失败原因）"
                      disabled={!!exporting}
                      onClick={() => void exportPast("csv")}
                    >
                      导出 CSV
                    </button>
                    <button
                      type="button"
                      className="task-history-clear"
                      data-action="task-history-clear"
                      title="清空本机保存的已完成 / 失败任务记录"
                      onClick={() => void clearPast()}
                    >
                      清空
                    </button>
                  </div>
                </div>
                {lastExport && (
                  <div className="task-history-export-note" data-history-export-note title={lastExport.path}>
                    已导出 <span className="num">{lastExport.filename}</span>（{lastExport.count} 条）
                  </div>
                )}
                {pastOpen && (
                  <div className="task-history-list" role="list" aria-label="已保存的历史任务">
                    {visiblePast.length === 0 && <div className="task-history-empty">没有匹配的历史记录</div>}
                    {pastGroups.map((group) => (
                      <div key={group.key} className="task-history-group" role="presentation">
                        <div className="task-history-day" role="presentation" data-history-day={group.key}>
                          {group.label}
                        </div>
                        {group.items.map((e) => {
                          const info = pastRowState(e);
                          const reason = e.failed_step?.error?.trim() || "";
                          const steps = Array.isArray(e.plan) ? e.plan : [];
                          const hasPlan = steps.length > 0;
                          const planOpen = hasPlan && openPlanId === e.id;
                          const live = liveTaskForEntry(e.task_id, e.desktop, tasks);
                          const resumeWhy = !hasPlan
                            ? ""
                            : !live
                              ? "原任务不在当前会话中、已关闭或正在运行，无法从该步继续；可用「重跑」在新任务上执行整份计划"
                              : busy
                                ? "正在执行其他操作，请稍候"
                                : atCap
                                  ? "已达并发上限，请先等待完成或取消一个任务"
                                  : "";
                          return (
                            <div
                              key={e.id}
                              className="task-history-row"
                              role="listitem"
                              data-history-id={e.id}
                              data-history-task={e.task_id}
                            >
                              <span className="task-history-goal">{e.goal?.trim() || "未命名任务"}</span>
                              <span className="task-history-meta num">
                                {e.task_id}
                                {e.desktop ? ` · ${e.desktop}` : ""} · {fmtStamp(e.recorded_at)}
                              </span>
                              <span
                                className={`task-history-state${info.tone === "failed" ? " is-failed" : ""}${
                                  info.tone === "muted" ? " is-muted" : ""
                                }`}
                              >
                                {info.text}
                              </span>
                              <button
                                type="button"
                                className="task-history-rerun"
                                data-action="task-history-rerun"
                                data-history-rerun={e.id}
                                aria-label={`重跑 ${e.goal?.trim() || e.task_id}`}
                                title={
                                  hasPlan
                                    ? `用这条记录的同一份目标与计划新建任务并立即运行（${steps.length} 步）`
                                    : "这条历史记录没有保存计划（旧版本或计划无效），无法重跑"
                                }
                                disabled={!hasPlan || !!busy || atCap}
                                onClick={() => void handleRerun(e)}
                              >
                                <RotateCcw size={12} aria-hidden="true" />
                                重跑
                              </button>
                              {hasPlan && (
                                <button
                                  type="button"
                                  className="task-history-plan-toggle"
                                  data-action="task-history-steps"
                                  data-history-steps={e.id}
                                  aria-expanded={planOpen}
                                  aria-controls={`history-plan-${e.id}`}
                                  title={planOpen ? "收起保存的计划步骤" : "展开保存的计划步骤，可从任意一步继续"}
                                  onClick={() => setOpenPlanId((cur) => (cur === e.id ? null : e.id))}
                                >
                                  {planOpen ? (
                                    <ChevronDown size={11} aria-hidden="true" />
                                  ) : (
                                    <ChevronRight size={11} aria-hidden="true" />
                                  )}
                                  计划 <span className="num">{steps.length}</span> 步
                                </button>
                              )}
                              {planOpen && (
                                <ol
                                  className="task-history-plan"
                                  id={`history-plan-${e.id}`}
                                  data-history-plan={e.id}
                                  aria-label="保存的计划步骤"
                                >
                                  {steps.map((st, i) => {
                                    const label = describeStep(st) || String(st.op ?? "");
                                    return (
                                      <li
                                        key={i}
                                        className="task-history-step"
                                        data-step-index={i}
                                        data-step-op={typeof st.op === "string" ? st.op : ""}
                                      >
                                        <span className="task-history-step-index num">{i + 1}</span>
                                        <span className="task-history-step-text" title={label}>
                                          {label}
                                        </span>
                                        <button
                                          type="button"
                                          className="task-history-resume"
                                          data-action="task-history-resume"
                                          data-history-resume={e.id}
                                          data-step-index={i}
                                          aria-label={`从第 ${i + 1} 步继续`}
                                          title={
                                            resumeWhy ||
                                            `在原任务 ${e.task_id} 上从第 ${i + 1} 步继续执行剩余 ${steps.length - i} 步（保留前 ${i} 步的桌面状态）`
                                          }
                                          disabled={!!resumeWhy}
                                          onClick={() => void handleResume(e, i)}
                                        >
                                          <Play size={10} aria-hidden="true" />
                                          从此步
                                        </button>
                                      </li>
                                    );
                                  })}
                                </ol>
                              )}
                              {info.tone === "failed" && reason && (
                                <span className="task-history-error" title={reason} data-history-error>
                                  {reason}
                                </span>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}
          </div>
        )}

        <div className="task-main">
          <section className="task-composer" aria-label="新建任务">
            <div className="task-section-head">
              <span className="task-section-title">新建任务</span>
            </div>
            <div className="task-field">
              <label className="task-field-label" htmlFor="vdmcp-task-goal">
                任务目标
              </label>
              <div className="task-row">
                <input
                  id="vdmcp-task-goal"
                  className="input"
                  type="text"
                  placeholder="可选，例如：点击 Increment 并确认 Count 变为 1"
                  value={goal}
                  onChange={(e) => setGoal(e.target.value)}
                  autoComplete="off"
                />
                <button
                  type="button"
                  className="btn btn-primary"
                  data-action="task-start"
                  onClick={() => void handleStart()}
                  disabled={!!busy}
                  title={`让内嵌 Harness 新建一个${COPY.desktopNoun}并开始新任务（可同时存在多个任务）`}
                >
                  {busy === "start" ? <LoaderCircle size={13} className="spin" /> : <Play size={13} />}
                  开始任务
                </button>
              </div>
            </div>
            <div className="task-field">
              <label className="task-field-label" htmlFor="vdmcp-task-plan">
                计划<span className="task-field-hint">JSON 步骤数组</span>
              </label>
              <textarea
                id="vdmcp-task-plan"
                className="input mono task-plan"
                rows={4}
                spellCheck={false}
                placeholder={PLAN_PLACEHOLDER}
                value={planText}
                onChange={(e) => setPlanText(e.target.value)}
                aria-label="任务计划（JSON 步骤数组）"
              />
            </div>
          </section>

          {error && (
            <div className="task-error" role="alert">
              <CircleAlert size={13} />
              <span>{error}</span>
            </div>
          )}

          {task && (
            <section className="task-detail" aria-label="当前任务">
              <div className="task-section-head">
                <span className="task-section-title">当前任务</span>
              </div>
              <div className="task-status">
                <div className="task-status-main">
                  <ListChecks size={13} aria-hidden="true" />
                  <span className="mono">{task.task_id}</span>
                  <span>· {task.state ?? "open"}</span>
                  {tasks.length > 1 && <span className="task-status-count">· 共 {tasks.length} 个任务</span>}
                  {maxRunning != null && (
                    <span className={`task-status-count${atCap ? " is-cap" : ""}`}>
                      · 运行中 {runningCount}/{maxRunning}
                      {atCap ? " · 已达并发上限" : ""}
                    </span>
                  )}
                </div>
                <div className="task-status-meta">
                  桌面 <span className="mono">{task.desktop ?? "—"}</span> · 步骤 <span className="num">{task.step_count ?? 0}</span> · 成功{" "}
                  <span className="num">{task.ok_count ?? 0}</span> · 失败 <span className="num">{task.failed_count ?? 0}</span>
                  {task.pid ? (
                    <>
                      {" "}
                      · pid <span className="num">{task.pid}</span>
                    </>
                  ) : null}
                  {task.window ? (
                    <>
                      {" "}
                      · 窗口 <span className="mono">{hwndHex(task.window)}</span>
                    </>
                  ) : null}
                </div>
                {running && (
                  <div className="task-progress">
                    <div
                      className="task-progress-track"
                      role="progressbar"
                      aria-label="后台计划进度"
                      aria-valuemin={0}
                      aria-valuemax={total}
                      aria-valuenow={executed}
                    >
                      <div className="task-progress-fill" style={{ width: `${pct}%` }} />
                    </div>
                    <span className="task-progress-text num">
                      {executed}/{total}
                      {task.current_op ? ` · ${task.current_op}` : ""}
                    </span>
                  </div>
                )}
              </div>

              <div className="task-actions">
                <button
                  type="button"
                  className="btn btn-sm"
                  data-action="task-run"
                  onClick={() => void handleRun()}
                  disabled={!task || locked || atCap}
                  title={
                    running
                      ? "计划正在后台运行，等待完成或取消关闭"
                      : atCap
                        ? `已达并发上限（${maxRunning} 个任务同时运行），等待完成或取消一个后再运行`
                        : "在后台运行计划（wait:false），任务台自动刷新进度"
                  }
                >
                  {busy === "run" ? <LoaderCircle size={13} className="spin" /> : <Play size={13} />}
                  运行计划
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  data-action="task-step"
                  onClick={() => void handleStep()}
                  disabled={!task || locked}
                  title="执行计划里的下一步"
                >
                  {busy === "step" ? <LoaderCircle size={13} className="spin" /> : <SkipForward size={13} />}
                  下一步
                </button>
                <button
                  type="button"
                  className="btn btn-sm btn-ghost"
                  data-action="task-status"
                  onClick={() => void refresh(undefined, false, true)}
                  disabled={!!busy}
                >
                  <RefreshCw size={13} />
                  刷新状态
                </button>
                <button
                  type="button"
                  className="btn btn-sm btn-ghost"
                  data-action="task-shot"
                  onClick={() => void handleScreenshot()}
                  disabled={!task || locked}
                >
                  {busy === "shot" ? <LoaderCircle size={13} className="spin" /> : <Camera size={13} />}
                  任务截屏
                </button>
                <button
                  type="button"
                  className="btn btn-sm btn-ghost btn-quiet-danger push-right"
                  data-action="task-close"
                  onClick={() => void handleClose()}
                  disabled={!task || !!busy}
                  title={running ? "取消运行中的计划并关闭任务" : "关闭当前任务"}
                >
                  {busy === "close" ? <LoaderCircle size={13} className="spin" /> : <X size={13} />}
                  {running ? "取消并关闭" : "关闭任务"}
                </button>
              </div>

              {lastRun && (
                <div className={`task-runline${lastRun.ok ? " is-ok" : " is-err"}`}>
                  {lastRun.ok ? <Check size={13} /> : <CircleAlert size={13} />}
                  {lastRun.ok
                    ? `上次运行 ${lastRun.executed}/${lastRun.total} 步 · 全部通过`
                    : `上次运行止于 #${(lastFailed?.index ?? Math.max(0, lastRun.executed - 1)) + 1}/${lastRun.total} 步 · ${
                        lastFailed?.op ?? "?"
                      }${lastFailed?.error ? `：${lastFailed.error}` : ""}`}
                </div>
              )}
              {lastStep && !lastRun && (
                <div className={`task-runline${lastStep.ok ? " is-ok" : " is-err"}`}>
                  {lastStep.ok ? <Check size={13} /> : <CircleAlert size={13} />}
                  上一步 #{typeof lastStep.index === "number" ? lastStep.index + 1 : cursor} {lastStep.op} · {lastStep.ok ? "成功" : lastStep.error || "失败"}
                  {typeof lastStep.ms === "number" ? `（${lastStep.ms} ms）` : ""}
                </div>
              )}

              {shot && (
                <div className="task-shot">
                  <img key={shot.seq} src={shot.url} alt="任务截屏" width={shot.width} height={shot.height} draggable={false} />
                  <span className="task-shot-meta num">
                    任务截屏 · {shot.width}×{shot.height}
                    {shot.saved ? ` · 已存 ${shot.saved}` : ""}
                  </span>
                </div>
              )}

              {history.length > 0 && (
                <div className="task-history" aria-label="任务步骤历史">
                  {history.map((h) => (
                    <div key={h.index} className={`task-hist-row${h.ok ? "" : " is-err"}`}>
                      <span className="mono">#{h.index + 1}</span>
                      <span className="task-hist-op">{h.op || "—"}</span>
                      <span className="task-hist-ms num">{h.ms} ms</span>
                      <span className="task-hist-ok">{h.ok ? "成功" : h.error || "失败"}</span>
                    </div>
                  ))}
                </div>
              )}
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
