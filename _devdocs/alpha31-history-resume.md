# Alpha 31 — resume a history run from any step (saved plan inspector)

Version `26.0.0-alpha.31`. Branch `v26.0`, 2027-01-02. Runner: GitHub
`macos-26-arm64` (macOS 26.7.3 25G342).

## 1. Goal and scope

Alpha 30 saved each run's plan with its history entry and added a 重跑 button
that always starts a **fresh** task and replays the plan from step 1. Its
documented limits: "重跑从第 1 步按原计划重新开始，不支持从某一步续跑或运行前
编辑步骤"; `ARCHITECTURE` → "Next layers" lists "per-step resume of a history
run". Alpha 31 closes the per-step half:

1. A history row with a saved plan gets a **计划 N 步** toggle
   (`data-action="task-history-steps"`). Expanding it lists the saved steps
   (`#1 launch …`, `#6 expect text Count: 1`) with a per-step **从此步** button.
2. **从此步** resumes the remaining suffix on the **original task** (same
   task id, same desktop session, so the window/counter state produced by the
   earlier steps is kept): it sends `vd_task_run {task_id, plan: plan.slice(i),
   wait:false}` to the existing task instead of creating a new one.
3. Resume is only offered while that task is still alive in the current
   harness session (`state === "open"`, not running, same `task_id` + same
   `desktop`). Otherwise the buttons are disabled with a tooltip pointing at
   重跑 (fresh task, full plan). Legacy entries without a plan show no toggle.

| File | Change |
| --- | --- |
| `monitor/src/planSummary.ts` (new) | Pure helpers (no DOM / React, importable by `node --test`): `describeStep(step)` — compact `op` + key-argument label with a per-op field order and a generic fallback; `resumeSlice(plan, fromIndex)` — validates the stored plan and returns `{steps: plan.slice(fromIndex), from: fromIndex + 1, total: plan.length}` or `null`; `liveTaskForEntry(task_id, desktop, tasks)` — the original task iff present with the same desktop, `state === "open"` and not running. |
| `monitor/src/components/TaskPanel.tsx` | New state `openPlanId` (one expanded plan at a time), `lastResume: TaskResumeInfo \| null`, `resumeOffsetsRef: Map<task_id, fromIndex>`. History row: 「计划 N 步」 toggle (`aria-expanded`, `data-history-steps=<entry id>`, ChevronRight/Down) and, when open, an ordered step list (`<ol class="task-history-plan">`) with `li.task-history-step[data-step-index][data-step-op]`, the step label and a `从此步` button (`data-action="task-history-resume"`, `data-step-index`, `data-history-resume=<entry id>`, disabled when no live task / running / busy / at cap). `handleResume(entry, fromIndex)`: guards (`resumeSlice` valid, live task), restores goal + full plan JSON into the composer, selects the existing task, sets `runPlansRef` to the **full** plan (so the resumed run's history entry still reruns the whole plan), records the offset in `resumeOffsetsRef`, calls `vd_task_run` with the suffix, marks `prevRunning`, sets `last_resume = {from_id, task_id, goal, from_step, steps, total}`, logs `已从历史记录第 N 步继续任务 <id>（执行第 N–M 步，共 K 步）` and refreshes. `settleFinished` adds the offset back to `cursor` (then drops it) so 下一步 does not re-run the suffix; `handleRun` / `handleRerun` / `handleClose` clear the offset. `handleStart` / `handleRun` / `handleRerun` clear `last_resume`. Snapshot adds `last_resume`. |
| `monitor/src/styles/app.css` | History row grid gains rows: `.task-history-plan-toggle` (row 3, span all, compact hairline text button), `.task-history-error` moves to row 4, `.task-history-plan` (row 5, dashed top hairline), `.task-history-step` (18px index · mono label ellipsis · button), `.task-history-resume` (20px hairline button, hover / disabled / focus-visible). |
| `monitor/tests/resume-plan.test.mjs` (new) | Unit tests for `describeStep` (op field orders, fallback, malformed), `resumeSlice` (valid slices, bounds, invalid steps), `liveTaskForEntry` (match, wrong desktop / id, running, closed, undefined state). |
| `monitor/scripts/prelude-resume-e2e.js` (new) | Real-DOM prelude: theme → task tab → goal `E2E：历史续跑：从第 6 步继续探针计划` + 7-step plan (`launch`, `windows`, `scan`, `find Increment`, `act invoke`, `expect Count: 1`, `scan`) → 开始任务 → 运行计划 → 7/7 ok → wait history row with plan → click 计划 N 步 → 7 step rows + 7 enabled 从此步 buttons → click step 6 (`data-step-index=5`) → wait same task 2/2 ok → wait second history entry → read back composer goal/plan, `last_resume`, tasks length, step labels → scroll to history panel → return the facts. |
| `monitor/scripts/verify-packaged-e2e.mjs` | New run kind `resume` (30 checks, see §2); `parseRunSpec` accepts `main\|task\|diag\|rerun\|resume`; report echoes `state.task.last_resume`. |
| `monitor/tests/verify-packaged-e2e.test.mjs` | `VERSION` → alpha.31; +2 resume tests (valid fixture passes 30/30 incl. `--macos-copy`; failures: changed task / desktop, wrong last_run, un-restored composer, fewer step rows, disabled buttons, wrong last_resume, extra task, missing second entry). |
| `.github/workflows/ci.yml` (macos job) | output dir → `docs/evidence/alpha31-macos/`; adds `run_smoke resume-light prelude-resume-e2e.js light`; verify adds `--run "resume-light:resume:light:$OUT_DIR/resume-light"`. |
| version | `26.0.0-alpha.31` everywhere. |

### Why the original task

`vd_task_run` is accepted on an existing idle task: the task keeps its desktop,
the launched probe window and the control tree between plans. Resuming from
step *i* only makes sense on that state (from a fresh desktop, `scan` / `find` /
`act` would fail). So 从此步 **never** creates a task; it requires the entry's
`task_id` + `desktop` to still be in the live list of the current harness
session (`state === "open"`, not running). That also means the feature is
session-scoped: after a monitor restart or harness session change the buttons
are disabled, and 重跑 (fresh task + full plan) is the fallback.

### History entry of a resumed run

The settled suffix run is a normal finished run on the same task/desktop; its
signature (executed 2 / total 2 / ms …) differs from the full run, so
`recordHistory` stores it as a **second** entry (new id) next to the original.
Because `runPlansRef` holds the full plan for the task, both entries keep the
full 7-step plan (`plan_steps: 7`), so 重跑 of the resumed entry still replays
the complete plan on a fresh task. `executed/total` of the resumed entry
describe only the suffix that ran (2/2).

### Cursor / single-step

`cursor` is the index into the composer's plan for 下一步. A resumed run
executes `plan.slice(fromIndex)`, so when it settles the cursor is set to
`fromIndex + executed` (clamped by the step list) instead of `executed`;
the offset is consumed once and cleared on any other run / close.

## 2. Check matrix (`resume` run, 30 checks)

| Group | Checks |
| --- | --- |
| common (8) | `log_has_prelude_line`, `prelude_ok`, `state_json`, `state_bridge`, `state_version`, `png_signature`, `png_dimensions`, `theme_matches_mode` |
| steps (10) | `step:click:task-start`, `step:task-started`, `step:click:task-run`, `step:task-run:7/7:ok`, `step:history-recorded`, `step:click:history-steps`, `step:steps-expanded`, `step:click:history-resume`, `step:resume:2/2:ok`, `step:history-recorded-2` |
| resume (12) | `resume_task_same` (same `task-N` before/after; final selected task is it), `resume_desktop` (same `vdmcp-…` desktop), `resume_last_run_ok` (last_run 2/2 ok), `resume_goal_restored` (composer goal === `E2E：历史续跑：从第 6 步继续探针计划`), `resume_plan_restored` (composer plan deep-equals the 7-step plan), `resume_steps_expanded` (7 step rows, ops `launch/windows/scan/find/act/expect/scan`, step 6 label contains `Count: 1`), `resume_buttons_enabled` (7 从此步 buttons, all enabled), `resume_last_resume` (`last_resume = {from_id, task_id: first, goal, from_step: 6, steps: 2, total: 7}` and the prelude echo agrees), `resume_single_task` (no extra task created — 1 live task), `resume_history_count` (`history_count ≥ 2`), `resume_history_has_plan` (≥ 2 rows with `has_plan` + `plan_steps === 7`), `resume_second_entry` (a row with `executed 2/2`, same task id, full 7-step plan) |

## 3. Risks / notes

- History entry identity: dedupe key includes `ms`, `executed`, `total`, `ok`,
  so a resumed suffix run (2/2) on the same task/desktop becomes a new entry;
  the original 7/7 entry is untouched.
- The live-task check must match both `task_id` and `desktop` (two harness
  sessions reuse `task-1`); `liveTaskForEntry` requires `state === "open"`.
- `runPlansRef` stores the **full** plan, never the suffix, or 重跑 of the
  resumed entry would start at `scan` on a fresh desktop.
- A resumed run can still fail at a later step (e.g. `expect` no longer holds
  after the counter changed); that is a normal failed run and recorded as such.
  The E2E plan therefore keeps the suffix side-effect free: the only click is
  step 5 (`Count → 1`), step 6 asserts `Count: 1`, step 7 is a `scan`; the
  first CI run (`dafffe8`, `53312679476`) had an extra `act invoke` as step 7,
  so the full run left `Count: 2` and the resumed `expect Count: 1` failed
  (timeout at `续跑完成（原任务 2/2）`); step 7 is now `scan`.
- `openPlanId` is kept across history refreshes so the expanded panel stays
  open while the second entry is inserted above the original row.
- Adds one packaged-app launch on the macOS runner (~10 s).

## 4. Local verification

Run on the VM (Linux, node v22.24.0, rustc/cargo stable) after all edits:

| Check | Result |
| --- | --- |
| `cd monitor && npx tsc --noEmit -p .` | clean (`TSC-OK`) — after adding `last_resume: null` to `EMPTY_SNAPSHOT` |
| `cd monitor && node --test tests/resume-plan.test.mjs` | 5/5 pass (`describeStep` ×2, `resumeSlice` ×2, `liveTaskForEntry` ×1) |
| `cd monitor && node --test tests/verify-packaged-e2e.test.mjs` | 18/18 pass (16 existing + 2 resume: valid fixture 30/30 incl. `--macos-copy`; failure variants) |
| `cd monitor && npm test` | **81/81** pass (74 + 5 resume-plan + 2 verifier) |
| `cd monitor && npm run build` | ok (2239 modules, `dist/assets/index-BI2DCQ-7.js` 306.33 kB, CSS 37.62 kB) |
| `node --check` on `scripts/prelude-resume-e2e.js`, `scripts/verify-packaged-e2e.mjs`, `electron/*.cjs` | clean |
| `cargo check --workspace` | ok (`vdmcpd v26.0.0-alpha.31`, 3.43 s) |
| YAML parse of `.github/workflows/ci.yml` | ok (jobs: linux, macos, windows) |

Notes from the test pass: the report echo gained `state.task.tasks_len`
(`state.task.tasks.length`, 0 when absent) because the trimmed report does not
carry the task list; `resume_single_task` reads the raw `state.task.tasks`
(fixture must include it) while the printed report shows `tasks_len`. The
`resume` run totals 30 checks (8 common + 10 steps + 12 resume).

## 5. CI run

| Run | Commit | Result |
| --- | --- | --- |
| `53312679476` | `dafffe8` feat | linux 1 m 03 s (14:46:31→14:47:34Z) green, windows 1 m 58 s (14:46:18→14:48:16Z) green, monitor 81/81; **macos red** — `resume-light` timed out at `续跑完成（原任务 2/2）` |
| `53313315734` | `67fbb60` test fix | linux 1 m 03 s (14:51:52→14:52:55Z) green, windows 1 m 38 s (14:51:52→14:53:30Z) green; macos first attempt (job `165105168715`) queued 15 m 02 s with no runner → cancelled → `rerun-failed-jobs` → job `165110751668` green 15:07:17→15:10:47Z (3 m 30 s) |

First failure: step 7 of the E2E plan was a second `act Increment invoke`, so
the full run ended with `Count: 2`; the resumed suffix started with
`expect text Count: 1` and failed. `67fbb60` turns step 7 into `scan`
(tests / docs only; product code unchanged since `dafffe8`).

macOS runner: `macos-26-arm64`, macOS 26.7.3 (25G342), image `20261215.0569.1`,
Electron 45.8.2 (Chrome 156.0.8078.159, Node 24.24.0); `cargo build --workspace
--release` 56.00 s; workspace tests 56; monitor **81/81** on all three
platforms; packaged env `ok: true` (`26.0.0-alpha.31`); doctor / macos / mcp /
harness / http smoke PASS.

**`packaged e2e: PASS 168/168`** — `main-light` 32/32, `main-dark` 33/33,
`task-light` 23/23, `diag-light` 25/25, `rerun-light` 25/25, `resume-light`
**30/30**:

- `task-1` on `vdmcp-4836-0`: first run 7/7 ok (1782 ms).
- Plan toggle → 7 rows, 7 enabled 从此步 buttons; labels
  `launch …/target/release/vdmcp-target`, `windows`, `scan`, `find Increment`,
  `act Increment invoke`, `expect text Count: 1`, `scan`.
- 从此步 on step 6 (`data-step-index="5"`) → same `task-1` / `vdmcp-4836-0`
  runs `[expect text Count: 1, scan]` 2/2 ok in 24 ms; one live task.
- `history_count: 2`: original 7/7 (id `e24697e0-…`, 1782 ms) and resumed 2/2
  (id `e9c1000d-…`, 24 ms), both `has_plan: true`, `plan_steps: 7`, full
  7-step plan verbatim in `resume-light.history.json`; `last_resume =
  {from_id: e24697e0-…, task_id: task-1, goal, from_step: 6, steps: 2,
  total: 7}`.
- `cursor: 7`, `step_count: 9`, `tasks_len: 1`, `goalRestored` /
  `planRestored` true, `sse_state: connected`, `sse_events: 14`,
  `reconcile_count: 1`; PNG 115271 B 1120×688.

Evidence: `docs/evidence/alpha31-macos/` (28 files + README with SHA-256).
