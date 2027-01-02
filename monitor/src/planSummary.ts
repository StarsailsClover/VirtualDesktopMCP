// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 31: pure helpers behind the history plan inspector / per-step resume.
//
// A finished run's saved plan (Alpha 30) is shown step by step in the history
// panel; each step can resume the remaining suffix on the original task. These
// helpers carry no DOM / React imports so `node --test` can import this file
// directly (Node 22 type stripping).

export type PlanStep = Record<string, unknown>;

export interface ResumeSlice {
  /** Remaining steps (`plan.slice(fromIndex)`), ready for `vd_task_run`. */
  steps: PlanStep[];
  /** 1-based number of the first resumed step (for labels / logs). */
  from: number;
  /** Total steps of the full saved plan. */
  total: number;
}

export interface ResumeTaskLike {
  task_id: string;
  desktop?: string;
  state?: string;
  running?: boolean;
}

/** Key arguments shown after the op in the step list, in this order. */
const STEP_FIELDS: Record<string, string[]> = {
  open: ["path"],
  launch: ["path", "args"],
  windows: [],
  scan: [],
  find: ["query"],
  act: ["query", "action", "value"],
  input: ["action", "query", "text", "key"],
  screenshot: ["path"],
  sleep: ["ms"],
  expect: ["kind", "text", "name", "equals", "contains", "state", "automation_id", "path"],
  close: ["query"],
  close_desktop: [],
};

function fieldText(value: unknown): string {
  if (typeof value === "string") return value.trim();
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) {
    for (const item of value) {
      if (typeof item === "string" && item.trim()) return item.trim();
      if (typeof item === "number") return String(item);
    }
    return "";
  }
  return "";
}

/**
 * Compact one-line label for a saved plan step: `op` followed by its key
 * arguments (`launch /usr/bin/say` → `act Increment invoke` →
 * `expect text Count: 1`). Unknown ops fall back to their scalar arguments.
 * Anything that is not an object with an `op` yields "".
 */
export function describeStep(step: unknown): string {
  if (!step || typeof step !== "object" || Array.isArray(step)) return "";
  const s = step as PlanStep;
  const op = typeof s.op === "string" ? s.op.trim() : "";
  if (!op) return "";
  const fields = STEP_FIELDS[op];
  const parts: string[] = [];
  if (fields) {
    for (const f of fields) {
      const text = fieldText(s[f]);
      if (text) parts.push(text);
    }
  } else {
    for (const [k, v] of Object.entries(s)) {
      if (k === "op") continue;
      const text = fieldText(v);
      if (text) parts.push(`${k}=${text}`);
    }
  }
  return parts.length ? `${op} ${parts.join(" ")}` : op;
}

/**
 * Validate a stored plan and slice the suffix starting at `fromIndex`
 * (0-based). Returns null for a non-plan, an empty plan, an out-of-range or
 * non-integer index, or a step that is not an object with a non-empty `op`.
 */
export function resumeSlice(plan: unknown, fromIndex: unknown): ResumeSlice | null {
  if (!Array.isArray(plan) || plan.length === 0) return null;
  if (typeof fromIndex !== "number" || !Number.isInteger(fromIndex)) return null;
  if (fromIndex < 0 || fromIndex >= plan.length) return null;
  for (const step of plan) {
    if (!step || typeof step !== "object" || Array.isArray(step)) return null;
    const op = (step as PlanStep).op;
    if (typeof op !== "string" || !op.trim()) return null;
  }
  const steps = plan.slice(fromIndex) as PlanStep[];
  return { steps, from: fromIndex + 1, total: plan.length };
}

/**
 * The original task of a history entry, iff it is still alive in the current
 * harness session: same `task_id` AND same `desktop` (two sessions reuse
 * `task-N`), state `open`, and not currently running.
 */
export function liveTaskForEntry<T extends ResumeTaskLike>(
  task_id: string,
  desktop: string | undefined | null,
  tasks: readonly T[],
): T | null {
  if (!task_id || !desktop) return null;
  const t = tasks.find((x) => x.task_id === task_id && x.desktop === desktop);
  if (!t) return null;
  if (t.running) return null;
  if (t.state !== "open") return null;
  return t;
}
