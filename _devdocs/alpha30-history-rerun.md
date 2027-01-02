# Alpha 30 — rerun a task from persisted history (plan stored with each run)

Version `26.0.0-alpha.30`. Branch `v26.0`, 2027-01-02. Runner: GitHub
`macos-26-arm64` (macOS 26.7.3 25G342).

## 1. Goal and scope

Alpha 16–18 persist each finished task run as a summary (goal, desktop,
executed/total, failed step, timestamp) and export JSON/CSV. The run's **plan**
(steps actually submitted to `vd_task_run`) is not kept, so a history row can
only be read, not re-run. `ARCHITECTURE` → "Next layers" still lists
"per-step history rerun"; the remaining options are custom harness host
desktop naming (Windows `lpDesktop` only, not verifiable on the Linux VM) and
the EN/ZH UI switch (large i18n sweep across 3000+ lines of renderer copy that
every prelude asserts on). Alpha 30 picks the **history rerun**: persist the
plan with each finished run and add a 重跑 button to every history row — one
click starts a new task (new task id, new harness task desktop) with the same
goal and plan and submits the plan for background execution immediately.

| File | Change |
| --- | --- |
| `monitor/electron/task-history.cjs` | `MAX_PLAN_STEPS = 256`, `MAX_PLAN_BYTES = 16384`, new `sanitizePlan(raw)`: non-empty array of plain objects, each with a non-empty `op` string ≤ 64 chars, JSON round-trip, compact serialized length ≤ 16 KiB; invalid → `null`. `sanitizeEntry` always returns `plan` (array or `null`). `recordHistory` dedupe keeps the existing plan when the new record has none and backfills / replaces it when the new one carries a valid plan. CSV gains a trailing `plan_steps` column (0 when no plan); JSON export stays the full entry (plan included). |
| `monitor/src/types.ts` | `TaskHistoryEntry.plan?: Record<string, unknown>[] \| null`, `TaskHistoryEntryInput.plan?` |
| `monitor/src/components/TaskPanel.tsx` | `runPlansRef: Map<task_id, steps>` filled in `handleRun` (cleared on submit failure / task close); history-recording effect attaches the run's plan; new `handleRerun(entry)`: guards (`busy`, `atCap`, missing plan), restores `goal` + `planText`, `vd_task_start` (same goal) → `vd_task_run {wait:false}` with the stored plan, selects the new task, sets `lastRerun`, logs `已从历史记录重跑为任务 <id>（N 步，原任务 <old>）`; history row gets `重跑` button (`data-action="task-history-rerun"`, `data-history-rerun=<entry id>`, disabled without plan / while busy / at cap); snapshot: history rows gain `has_plan` + `plan_steps`, `TaskSnapshot.last_rerun = {from_id, from_task_id, task_id, goal, steps}` |
| `monitor/src/styles/app.css` | history row 3-column grid (`goal \| state \| 重跑`), compact `.task-history-rerun` button with hover / disabled / focus-visible |
| `monitor/tests/task-history.test.mjs` | +4 tests: plan sanitize/persist/limits/legacy; dedupe backfill; JSON export includes plan; CSV `plan_steps` column |
| `monitor/scripts/prelude-rerun-e2e.js` | new real-DOM prelude: theme → task tab → fill goal/plan → start → run 6/6 → wait persisted history row + enabled 重跑 → click → wait new task 6/6 → wait second history entry → confirm goal/plan restored in the composer → scroll to history → return `{ok, steps, firstTask, rerunTask, goalValue, goalRestored, planRestored, planSteps, lastRerun, state}` |
| `monitor/scripts/verify-packaged-e2e.mjs` | new run kind `rerun` (25 checks): common 8, 8 step markers, 9 rerun-specific checks; `parseRunSpec` accepts `main\|task\|diag\|rerun`; report echoes `state.task.last_rerun` |
| `monitor/tests/verify-packaged-e2e.test.mjs` | +2 rerun tests (valid fixture passes; mismatch / missing history / failed plan / wrong goal fails) |
| `.github/workflows/ci.yml` (macos job) | output dir → `docs/evidence/alpha30-macos/`; adds `run_smoke rerun-light prelude-rerun-e2e.js light`; verify adds `--run "rerun-light:rerun:light:$OUT_DIR/rerun-light"` |
| version | `26.0.0-alpha.30` everywhere |

### Why the plan is captured in the renderer

The harness has no "plan" field on a task (only a step history of
`{index, op, ok, error, ms}` and a rolling `last_run`); the steps live only in
the renderer's `planText` at submit time. `handleRun` therefore snapshots the
submitted steps into `runPlansRef` keyed by `task_id` before awaiting
`vd_task_run`; the recording effect reads that map when the run settles. Runs
that were submitted before a renderer reload (or by older monitor versions)
record `plan: null` and their history rows show a disabled 重跑 button with an
explanatory tooltip. Reruns go through the same path, so the new history entry
also carries its plan.

### Rerun semantics

- Always a **new** task via `vd_task_start` (same goal, when non-empty),
  followed by `vd_task_run {task_id, plan: storedPlan, wait:false}` — the
  original history entry and the old task desktop are untouched.
- Same guards as 运行计划: ignored while `busy`; rejected at the concurrency cap
  with the same message; missing plan is rejected with a clear error.
- The composer's goal and plan are overwritten with the entry's values so the
  UI shows what is being re-run; the plan is reserialized with 2-space indent.
- `start` failure → error + log, nothing else. `run` submission failure → the
  new empty task stays open (like a failed run from 运行计划), error + log.
- The new task then flows through the normal SSE / reconciliation / history
  recording pipeline (new `task_id` + new `vdmcp-<harness pid>-N` desktop ⇒ a
  separate history entry).

## 2. Check matrix (`rerun` run, 25 checks)

| Group | Checks |
| --- | --- |
| common (8) | `log_has_prelude_line`, `prelude_ok`, `state_json`, `state_bridge`, `state_version`, `png_signature`, `png_dimensions`, `theme_matches_mode` |
| steps (8) | `step:click:task-start`, `step:task-started`, `step:click:task-run`, `step:task-run:6/6:ok`, `step:history-recorded`, `step:click:history-rerun`, `step:rerun:6/6:ok`, `step:history-recorded-2` |
| rerun (9) | `rerun_first_task` (`task-N`), `rerun_task_changed` (second `task-M`, `M≠N`), `rerun_last_run_ok` (final task last_run 6/6 ok), `rerun_desktop` (`vdmcp-…`), `rerun_goal_restored` (composer input === `E2E：历史重跑：启动探针并确认 Count: 1` and `goalRestored`), `rerun_plan_restored` (composer plan deep-equals the 6-step plan, `planSteps === 6`), `rerun_last_rerun` (`state.task.last_rerun` = `{from_task_id: first, task_id: second, steps: 6, goal}`), `rerun_history_count` (`history_count ≥ 2`), `rerun_history_has_plan` (≥ 2 snapshot history rows with `has_plan` + `plan_steps === 6`) |

## 3. Risks / notes

- `loadHistory` reads the store with a 2 MiB cap; 50 entries × 16 KiB plan is
  ~800 KiB + JSON overhead, still under the cap; entries with an oversized or
  malformed plan simply load with `plan: null` (never rejected as a whole).
- The plan is stored verbatim (step arguments such as `text` / `path` are
  meaningful whitespace) after a JSON round-trip clone; `op` is length-bounded.
- `recordedKeys` in `TaskPanel` dedupes recording per run summary; the plan
  map must be populated before the `vd_task_run` IPC resolves, otherwise a
  fast-failing plan could be recorded without a plan. `handleRun` sets it
  before the call and removes it on failure.
- Smoke mode: `rerun-light.history.json` lives next to the PNG; fresh per run,
  so the checker can require exactly 2 rows with plans.
- Adds one more packaged-app launch on the macOS runner (~10 s).

## 4. Local verification

Linux VM (Node v22.24.0, Rust workspace):

- `npm test`: **74/74** (69 previous + 3 `task-history` plan tests + 2 rerun
  verifier tests; `task-history.test.mjs` 15/15 total).
- `npm run build` (`tsc` + `vite`): clean (JS 301.82 kB, CSS 36.09 kB).
- `cargo check --workspace`: clean at `26.0.0-alpha.30`.
- `node --check` on `task-history.cjs`, `prelude-rerun-e2e.js`,
  `verify-packaged-e2e.mjs`: clean; workflow YAML parsed with PyYAML.

## 5. CI run

- Feature commit `b4b8b3f` — run `53308574656`: all three jobs green first try
  (linux 14:10:48 → 14:11:56Z, windows 14:10:47 → 14:12:12Z, macos
  14:15:48 → 14:18:57Z), `packaged e2e: PASS 138/138` — rerun-light 25/25
  (`task-1` on `vdmcp-4291-0`, `task-2` on `vdmcp-4465-0`). Its archived
  screenshot showed the history header breaking `历史记录` / `导出 JSON`
  mid-word in the narrow dock column.
- Fix commit `4528888` (CSS only: header nowrap children + wrapping
  right-aligned action group) — run `53309693433`: linux 56 s, windows 1 m 46 s,
  macos 2 m 19 s (job `165093823640`, 14:25:27 → 14:27:46Z); `npm test` 74/74
  on all three platforms, workspace tests 56, `packaged e2e: PASS 138/138` —
  rerun-light 25/25 (`task-1` on `vdmcp-4089-0` 6/6 974 ms → `task-2` on
  `vdmcp-4122-0` 6/6 1075 ms; `goalRestored` / `planRestored` true;
  `history_count: 2`; `rerun-light.history.json` two entries with full 6-step
  plans); `rerun-light.png` 112973 B shows unbroken labels. Evidence:
  `docs/evidence/alpha30-macos/` (25 files).
