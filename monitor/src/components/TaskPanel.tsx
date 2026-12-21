// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Task console: drives vdmcp-harness (`vd_task_*`) through window.vdmcp.task.
// Each plan step is executed by the harness inside its own private desktop,
// with every inner call going through vdmcp-mcp — the renderer only sees the
// task-level summary.

import { useEffect, useRef, useState } from "react";
import {
  Camera,
  Check,
  CircleAlert,
  Info,
  ListChecks,
  LoaderCircle,
  Play,
  RefreshCw,
  SkipForward,
  X,
} from "lucide-react";
import { callTask, errText, hwndHex } from "../api";
import type { ActivityKind, ShotMeta, TaskInfo, TaskRunResult, TaskStatusResult, TaskStepResult } from "../types";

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
}

let taskSnapshot: TaskSnapshot = {
  task_id: null,
  desktop: null,
  state: null,
  step_count: 0,
  ok_count: 0,
  failed_count: 0,
  cursor: 0,
  last_run: null,
  shot: null,
};

export function getTaskSnapshot(): TaskSnapshot {
  return { ...taskSnapshot };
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

const PLAN_PLACEHOLDER = `计划（JSON 步骤数组），例如：
[
  {"op":"launch","path":"C:\\\\path\\\\to\\\\vdmcp-target.exe"},
  {"op":"scan"},
  {"op":"act","query":"Increment"},
  {"op":"expect","kind":"text","text":"Count: 1"}
]`;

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

export function TaskPanel({
  onLog,
  onTasksChanged = defaultOnTasksChanged,
  onTaskClosed = defaultOnTaskClosed,
}: Props) {
  const [goal, setGoal] = useState("");
  const [planText, setPlanText] = useState("");
  const [task, setTask] = useState<TaskInfo | null>(null);
  const [lastRun, setLastRun] = useState<TaskRunResult | null>(null);
  const [lastStep, setLastStep] = useState<TaskStepResult | null>(null);
  const [shot, setShot] = useState<TaskShot | null>(null);
  const [cursor, setCursor] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const shotSeq = useRef(0);

  // Hydrate from the harness on mount: switching dock tabs unmounts this
  // panel while the task keeps running inside vdmcp-harness.
  useEffect(() => {
    void refresh(undefined, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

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
    };
  }, [task, cursor, lastRun, shot]);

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

  function adopt(t: TaskInfo) {
    setTask((prev) => ({
      ...prev,
      ...t,
      step_count: t.step_count ?? prev?.step_count ?? 0,
      ok_count: t.ok_count ?? prev?.ok_count ?? 0,
      failed_count: t.failed_count ?? prev?.failed_count ?? 0,
      history: t.history ?? prev?.history,
    }));
  }

  async function refresh(taskId?: string, quiet = false) {
    const id = taskId ?? task?.task_id;
    const r = await callTask<TaskStatusResult>("status", id ? { task_id: id } : {});
    if (!r.ok || !r.data) {
      if (!quiet) {
        setError(`刷新任务状态失败：${errText(r)}`);
        onLog("err", `任务状态读取失败：${errText(r)}`);
      }
      return null;
    }
    const data = r.data;
    if (data.task_id) {
      adopt(data as TaskInfo);
    } else if (Array.isArray(data.tasks)) {
      const first = data.tasks[0];
      if (first) {
        adopt(first);
        return refresh(first.task_id, quiet);
      }
    }
    return data;
  }

  async function handleStart() {
    if (busy) return;
    setBusy("start");
    setError(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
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
    setTask(t);
    onLog("ok", `任务 ${t.task_id} 已开始（私有桌面 ${t.desktop}）`);
    await refresh(t.task_id, true);
    onTasksChanged();
  }

  async function handleRun() {
    if (!task || busy) return;
    const parsed = parsePlan();
    if ("error" in parsed) {
      setError(parsed.error);
      onLog("err", parsed.error);
      return;
    }
    setBusy("run");
    setError(null);
    const r = await callTask<TaskRunResult>("run", { task_id: task.task_id, plan: parsed.steps });
    setBusy(null);
    if (r.ok && r.data) {
      setLastRun(r.data);
      setCursor(r.data.total);
      onLog("ok", `任务计划完成 ${r.data.executed}/${r.data.total} 步`);
      await refresh(task.task_id, true);
      return;
    }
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
    await refresh(task.task_id, true);
  }

  async function handleStep() {
    if (!task || busy) return;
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
    const r = await callTask<TaskStepResult>("step", { task_id: task.task_id, step });
    setBusy(null);
    const advance = () => setCursor((c) => c + 1);
    if (r.ok && r.data) {
      setLastStep(r.data);
      advance();
      const op = r.data.op || String(step.op ?? "?");
      onLog(r.data.ok ? "ok" : "err", `单步 #${cursor + 1} ${op} · ${r.data.ok ? "成功" : r.data.error || "失败"}（${r.data.ms ?? 0} ms）`);
      await refresh(task.task_id, true);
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
    await refresh(task.task_id, true);
  }

  async function handleScreenshot() {
    if (!task || busy) return;
    setBusy("shot");
    setError(null);
    const r = await callTask<ShotMeta & { saved?: string }>("screenshot", { task_id: task.task_id });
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
    await refresh(task.task_id, true);
  }

  async function handleClose() {
    if (!task || busy) return;
    setBusy("close");
    setError(null);
    const id = task.task_id;
    const desk = task.desktop ?? null;
    const r = await callTask<{ task_id: string; desktop: string; steps?: number }>("close", { task_id: id });
    setBusy(null);
    if (!r.ok) {
      const msg = errText(r);
      setError(`关闭任务失败：${msg}`);
      onLog("err", `关闭任务失败：${msg}`);
      return;
    }
    onLog("ok", `任务 ${id} 已关闭，桌面里的进程已清理`);
    setTask(null);
    setLastRun(null);
    setLastStep(null);
    setShot(null);
    setCursor(0);
    onTaskClosed(desk);
  }

  const lastFailed = lastRun?.steps?.find((s) => !s.ok);
  const history = task?.history ?? [];

  return (
    <div className="task-pane">
      <div className="task-row">
        <input
          id="vdmcp-task-goal"
          className="input"
          type="text"
          placeholder="任务目标（可选），例如：点击 Increment 并确认 Count 变为 1"
          value={goal}
          onChange={(e) => setGoal(e.target.value)}
          disabled={!!task}
          autoComplete="off"
        />
        <button
          type="button"
          className="btn btn-primary btn-sm"
          data-action="task-start"
          onClick={() => void handleStart()}
          disabled={!!busy || !!task}
          title="让内嵌 Harness 新建一个私有桌面并开始任务"
        >
          {busy === "start" ? <LoaderCircle size={13} className="spin" /> : <Play size={13} />}
          开始任务
        </button>
      </div>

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

      <div className="task-actions">
        <button
          type="button"
          className="btn btn-sm"
          data-action="task-run"
          onClick={() => void handleRun()}
          disabled={!task || !!busy}
        >
          {busy === "run" ? <LoaderCircle size={13} className="spin" /> : <Play size={13} />}
          运行计划
        </button>
        <button
          type="button"
          className="btn btn-sm"
          data-action="task-step"
          onClick={() => void handleStep()}
          disabled={!task || !!busy}
          title="执行计划里的下一步"
        >
          {busy === "step" ? <LoaderCircle size={13} className="spin" /> : <SkipForward size={13} />}
          下一步
        </button>
        <button
          type="button"
          className="btn btn-sm btn-ghost"
          data-action="task-status"
          onClick={() => void refresh()}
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
          disabled={!task || !!busy}
        >
          {busy === "shot" ? <LoaderCircle size={13} className="spin" /> : <Camera size={13} />}
          任务截屏
        </button>
        <button
          type="button"
          className="btn btn-sm btn-ghost btn-quiet-danger"
          data-action="task-close"
          onClick={() => void handleClose()}
          disabled={!task || !!busy}
        >
          {busy === "close" ? <LoaderCircle size={13} className="spin" /> : <X size={13} />}
          关闭任务
        </button>
      </div>

      {error && (
        <div className="task-error" role="alert">
          <CircleAlert size={13} />
          <span>{error}</span>
        </div>
      )}

      {task ? (
        <div className="task-status">
          <span className="task-chip">
            <ListChecks size={12} />
            <span className="mono">{task.task_id}</span>
          </span>
          <span className="task-chip">状态 {task.state ?? "open"}</span>
          <span className="task-chip">
            桌面 <span className="mono">{task.desktop ?? "—"}</span>
          </span>
          <span className="task-chip">
            步骤 <span className="num">{task.step_count ?? 0}</span> · 成功 <span className="num">{task.ok_count ?? 0}</span> · 失败{" "}
            <span className="num">{task.failed_count ?? 0}</span>
          </span>
          {task.window ? (
            <span className="task-chip">
              窗口 <span className="mono">{hwndHex(task.window)}</span>
            </span>
          ) : null}
          {task.pid ? (
            <span className="task-chip">
              pid <span className="num">{task.pid}</span>
            </span>
          ) : null}
        </div>
      ) : (
        <div className="dock-empty task-empty">
          <Info size={14} />
          任务台由内嵌 Harness 执行计划：开始任务会新建一个独立私有桌面，计划里的每一步都经 vdmcp-mcp 落地。
        </div>
      )}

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
          <img key={shot.seq} src={shot.url} alt="任务截屏" draggable={false} />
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
    </div>
  );
}