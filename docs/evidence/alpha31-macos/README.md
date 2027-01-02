# Alpha 31 — resume a history run from any saved plan step (macOS runner) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53313315734](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53313315734)
on `v26.0` (commit `67fbb608566c2a40fde30ea8ba38a1f51287f0b5`), all three jobs green
after the macOS job was re-run once:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165110753980 | success | 14:51:52 → 14:52:55 | 1 m 03 s |
| windows | 165110804528 | success | 14:51:52 → 14:53:30 | 1 m 38 s |
| macos (first attempt) | 165105168715 | cancelled | queued 14:51:49 → 15:06:51, no runner | 15 m 02 s |
| macos (re-run) | 165110751668 | success | 15:07:17 → 15:10:47 | 3 m 30 s |

The first attempt queued on `macos-latest` without a runner for 15 minutes and
was cancelled by GitHub; `rerun-failed-jobs` picked a runner immediately. The
linux / windows jobs were already green on that run and were not re-executed.

Runner: `macos-26-arm64`, macOS 26.7.3 (25G342), image `20261215.0569.1`,
Electron 45.8.2 (Chrome 156.0.8078.159, Node 24.24.0).
`cargo build --workspace --release` finished in 56.00 s; `cargo test --workspace`
56 passed; monitor `npm test` **81/81** on all three platforms (74 previous + 5
`resume-plan.test.mjs` + 2 resume verifier tests); unsigned `dist:mac -- --dir`;
packaged env smoke `ok: true`, `appVersion: 26.0.0-alpha.31`, `packaged: true`.
Earlier steps in the same job: `doctor` ok, `macos smoke: PASS`,
`mcp smoke: PASS`, `harness smoke: PASS`, `http smoke: PASS`.

The first evidence run, `53312679476` on the feature commit `dafffe8`, was
green on linux (14:46:31 → 14:47:34Z) and windows (14:46:18 → 14:48:16Z),
and its macOS job failed one check: `resume-light` timed out at
`续跑完成（原任务 2/2）`. Cause: step 7 of the E2E plan clicked Increment a
second time, so after the full 7/7 run Count was 2 and the resumed suffix
(`expect Count: 1`, `act Increment invoke`) failed at its first step. Commit
`67fbb60` made step 7 a side-effect-free `scan`; the resumed suffix
(`expect Count: 1`, `scan`) passes on the state left by step 5. The evidence
archived here is from that commit.

## What Alpha 31 adds

Any history row that kept its plan now gets a **计划 N 步** toggle
(`data-action="task-history-steps"`). Expanding it lists the saved steps with
their 1-based index, a compact label (`launch …`, `find Increment`,
`expect text Count: 1`) and a per-step **从此步** button
(`data-action="task-history-resume"`, `data-step-index`). Clicking 从此步 on
step *i* resumes the remaining suffix on the **original task** — same task id
and same desktop session, so the window / counter state produced by the earlier
steps is kept: `vd_task_run {task_id, plan: plan.slice(i), wait:false}` is sent
to the existing idle task instead of creating a new one. The buttons are
disabled unless that task is alive in the current harness session
(`state === "open"`, not running, same `task_id` + `desktop`); the tooltip then
points at 重跑 (fresh task, full plan). Resume restores the goal and the full
plan JSON into the composer, keeps `runPlansRef` on the full plan so the
resumed entry can still be 重跑-ed in full, logs
`已从历史记录第 N 步继续任务 <id>（执行第 N–M 步，共 K 步）`, records
`last_resume {from_id, task_id, goal, from_step, steps, total}` in the smoke
snapshot, and offsets the composer cursor by `fromStep - 1` once the suffix
settles.

- `monitor/src/planSummary.ts` (new): `describeStep` (per-op labels with a
  generic fallback), `resumeSlice` (validated suffix slice, 1-based `from` /
  `total`), `liveTaskForEntry` (match `task_id` + `desktop`, `open`, idle).
- `monitor/src/components/TaskPanel.tsx`: `openPlanId` (one expanded plan at a
  time), `lastResume`, `resumeOffsetsRef`; history row renders the toggle and,
  when open, `<ol class="task-history-plan">` with `li.task-history-step`
  (`data-step-index`, `data-step-op`, label, 从此步 button, `resumeWhy` title
  when disabled); `handleResume`; `settleFinished` applies the cursor offset;
  other runs / close clear the offset and `last_resume`; snapshot adds
  `last_resume`.
- `monitor/src/styles/app.css`: `.task-history-plan-toggle`,
  `.task-history-plan` (dashed top hairline), `.task-history-step` (index ·
  mono label ellipsis · button), `.task-history-resume`; `.task-history-error`
  moved to row 4 so the toggle can sit on row 3.
- `monitor/scripts/prelude-resume-e2e.js` + `verify-packaged-e2e.mjs` kind
  `resume` (30 checks: 8 common + 10 step markers + 12 resume checks); report
  echoes `state.task.last_resume` and `state.task.tasks_len`.
- `.github/workflows/ci.yml`: macOS job writes to `docs/evidence/alpha31-macos`,
  runs `run_smoke resume-light prelude-resume-e2e.js light` and verifies it
  with `--run "resume-light:resume:light:$OUT_DIR/resume-light"`.

**`packaged e2e: PASS 168/168 checks`** (`verify.log`, `report.json`).

| Run | Checks | PNG |
| --- | ---: | --- |
| `main-light` | 32/32 (unchanged) | 1120×688, 100206 B |
| `main-dark` | 33/33 (unchanged) | 1120×688, 113646 B |
| `task-light` | 23/23 (unchanged) | 1120×688, 77946 B |
| `diag-light` | 25/25 (unchanged) | 1120×688, 59073 B |
| `rerun-light` | 25/25 (unchanged) | 1120×688, 115743 B |
| `resume-light` | 30/30 (new) | 1120×688, 115271 B |

### `resume-light` — run 7 steps, expand the plan, resume from step 6 on the same task

- Steps (11): `tab:task`, `click:task-start`, `task-started`, `click:task-run`,
  `task-run:7/7:ok`, `history-recorded`, `click:history-steps`,
  `steps-expanded`, `click:history-resume`, `resume:2/2:ok`,
  `history-recorded-2`; `theme: light`, `version: 26.0.0-alpha.31`.
- Goal: `E2E：历史续跑：从第 6 步继续探针计划`. Plan (7 steps):
  `launch` the release `vdmcp-target`, `windows`, `scan`, `find Increment`,
  `act Increment invoke` (Count → 1), `expect text Count: 1`, `scan`.
- First run: `task-1` on desktop **`vdmcp-4836-0`**, 7/7 ok (1782 ms).
- Expanding the saved plan: 7 step rows, 7 从此步 buttons, all 7 enabled;
  labels `launch /Users/runner/work/VirtualDesktopMCP/VirtualDesktopMCP/target/release/vdmcp-target`,
  `windows`, `scan`, `find Increment`, `act Increment invoke`,
  `expect text Count: 1`, `scan`.
- Clicking 从此步 on step 6 (`data-step-index="5"`) runs only
  `[expect text Count: 1, scan]` on the **same** `task-1` / `vdmcp-4836-0`:
  2/2 ok in 24 ms. Still exactly one live task.
- Prelude back-read of the composer after the resume: `goalRestored: true`
  (`goalValue` equals the goal above), `planRestored: true` (deep JSON
  equality with the original 7-step array), `planSteps: 7`.
- Final snapshot `task`: `task_id: task-1`, `desktop: vdmcp-4836-0`,
  `state: open`, `step_count: 9`, `cursor: 7` (5 + 2, composer coordinates),
  `last_run: {executed: 2, total: 2, ok: true}`, `history_count: 2`,
  `last_resume: {from_id: "e24697e0-1ac9-4a68-97e6-3ea15799baaa",
  task_id: "task-1", goal: "E2E：历史续跑：从第 6 步继续探针计划",
  from_step: 6, steps: 2, total: 7}`, `sse_state: connected`,
  `sse_events: 14`, `reconcile_count: 1`, `tasks_len: 1`.
- History rows in the snapshot (newest first), both `has_plan: true`,
  `plan_steps: 7`, day `今天`:

  | `task_id` | desktop | state | entry id | `recorded_at` |
  | --- | --- | --- | --- | ---: |
  | `task-1` | `vdmcp-4836-0` | 完成 2/2 (resumed suffix) | `e9c1000d-3d4d-4841-9cee-acab6713eac4` | 1798902632741 |
  | `task-1` | `vdmcp-4836-0` | 完成 7/7 (original full run) | `e24697e0-1ac9-4a68-97e6-3ea15799baaa` | 1798902631685 |

- `resume-light.history.json` (`version: 1`, 2 entries): both entries carry the
  full 7-step `plan` verbatim (the resumed entry too, not only the 2-step
  suffix), with `executed/total` 2/2 vs 7/7, `ms` 24 vs 1782, `ok: true`,
  `failed_step: null`, `goal`, `desktop`, `recorded_at`; the original entry's
  id is `last_resume.from_id`.
- The screenshot is scrolled to the history panel: `历史记录 2`; two rows
  (`E2E：历史续跑：… 完成 2/2 [重跑]` and `… 完成 7/7 [重跑]`); the 7/7 row is
  expanded showing `计划 7 步` and steps 1–7 each with a `从此步` button; the
  right pane shows `task-1 · open · 运行中 0/4`, `上次运行 2/2 步 · 全部通过`
  and the task's step records (`step_count: 9`; rows #1–#7 visible above the
  fold).

### Regression runs (unchanged expectations)

- `main-light`: desktop `vdmcp-3885-0`, `windows: 1`, live shot 480×352,
  `shot_seq: 3`, 5 controls — 32/32.
- `main-dark`: `theme: dark`, desktop `vdmcp-4087-0`, `shot_seq: 4`,
  5 controls — 33/33.
- `task-light`: `task-1` on `vdmcp-4279-0`, 6/6 ok (1304 ms), one history
  entry with `has_plan: true`, `plan_steps: 6`, `sse_state: connected`,
  `sse_events: 9`, `reconcile_count: 1` — 23/23.
- `rerun-light`: `task-1` on `vdmcp-4592-0` 6/6 (1214 ms) → 重跑 →
  `task-2` on `vdmcp-4607-0` 6/6 (1430 ms), `history_count: 2`, both
  `plan_steps: 6`, `sse_events: 18` — 25/25.
- `diag-light`: export from the activity tab wrote
  `exports/vdmcp-diagnostics-20270102-151013-424.zip`, **3653 B**,
  `python3 zipfile.testzip()` → `None`, five stored entries — 25/25.

  | Entry | Bytes | CRC32 |
  | --- | ---: | --- |
  | `manifest.json` | 411 | `0x0469c289` |
  | `env.json` | 1060 | `0xc0e82506` |
  | `snapshot.json` | 1399 | `0x21d5f1cc` |
  | `task-history.json` | 94 | `0xd1fb2edd` |
  | `main.log` | 169 | `0xd6949065` |

  `manifest.json`: `schema: 1`, `version: "26.0.0-alpha.31"`,
  `generated_at: "2027-01-02T15:10:13.424Z"`, `platform: "darwin"`.
  `snapshot.json`: `selected_desktop: "vdmcp-4295-0"`, `tab: "activity"`.
  `env.json`: `logLines 2`, `logDropped 0`, `exportDir`
  `docs/evidence/alpha31-macos/exports`. `task-history.json`: `count 0`.

## Observations

- The history store lives at `<smoke out>.history.json`, so each packaged run
  starts from an empty store; `resume-light.history.json` ends with exactly two
  entries for the same task/desktop because the resumed suffix run (2/2,
  24 ms) has a different signature from the full run (7/7, 1782 ms).
- The resumed entry's `executed/total` describe only the suffix; its `plan`
  (and 重跑) is still the full 7-step plan.
- The task's `step_count` / step records accumulate across runs on the same
  task (7 + 2 = 9) while `cursor` lands on 7 in composer coordinates.
- The first CI run's failure was a test-design error (a state-changing step 7),
  not a product bug; no product code changed between `dafffe8` and `67fbb60`.
- The runner is ephemeral; `task-light`, `rerun-light` and `resume-light` leave
  their harness desktop sessions open (state `open`), as in earlier alphas.

## Files and SHA-256

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `diag-light.json` | 919 | `ac3b09ab32043630ffc6bbc3564ed3bc2feda4d8f760e68e19654a08fbd77b90` |
| `diag-light.log` | 1207 | `b901cdcec5e3563d51c9ff11d361fe3e6947fd9eac550c8c500e00cd11b8351b` |
| `diag-light.png` | 59073 | `18ef892e4b74d65c70f50395dcaf49b891b0898a747d7ab799f57c93cabaa1b5` |
| `exports/vdmcp-diagnostics-20270102-151013-424.zip` | 3653 | `197c119b68702355ffdaa05eb3d7ac121796ac88a9023c48dd82980089056cb7` |
| `macos-ci.log` | 82720 | `79913f22bdea0584395ac3b720a17eeebb166c154f4ebc0cce813957312e77a8` |
| `main-dark.json` | 806 | `4ca0f9023f409ae82075bfbe8b908c444f93efb9d7ea631dc05c784c561471f0` |
| `main-dark.log` | 1483 | `16e046645af204649033ac6c68028712e8326adc0df787eb750d7538aa6a537b` |
| `main-dark.png` | 113646 | `7dffb426b8decf2a0d7998318f8c4d6d302c859576f7b5273f91a3059773c9c6` |
| `main-light.json` | 807 | `a727c83635cdd9ea96d270ed2cc3e0d63cdcc600d2e8b03b6a964b6e2e41b740` |
| `main-light.log` | 1456 | `a3e7f445479a8e8025663a12b2c7b52dfde20a27249acbe8f31f1c10066a19be` |
| `main-light.png` | 100206 | `ed10f23f216b89adacff45ce3d13b6deff5985827482f63e0a4da89cd583f585` |
| `packaged-env.json` | 779 | `f64d29d30a31df5e41aedf0fce2e9118f036ab99fab0d6bb8a930c3d14905d27` |
| `packaged-env.log` | 603 | `28df65c48bd6aec11c8eefb7f6c947836d613e79515474e9d69074bc3c2baa7c` |
| `packaged-env.png` | 35998 | `539234154d5c61e6b8e2cdb480157e471d1be06d309fcc62a1d2205f271e2f55` |
| `report.json` | 17400 | `7e1d3d3a8892acd043f43e19a8d2f920cb430c34a25f68ea0346b67017577ef8` |
| `rerun-light.history.json` | 1848 | `e54a00ac161e3704d207ef28a508769cd92c67406d83a25967fd7c34275d93cd` |
| `rerun-light.json` | 2533 | `f4f94a931c8c8559a3c75a69682e7e3007cbc4de9dcd99c0e3ddc77c11bcb9c1` |
| `rerun-light.log` | 3136 | `521ed257d9d07e293a6918ac9c71c7d30bfca45cb1e3e40564ae63345e069e19` |
| `rerun-light.png` | 115743 | `a4ed902c3f7504eda612e3d13a212489bde3ec90deeafd76a052f3d7edafcddd` |
| `resume-light.history.json` | 1934 | `8c7772ec9664aeb7a1b9ad83a151a7832c99e7ed302cb888a76b9db625472fff` |
| `resume-light.json` | 2085 | `2bc9914b7b080920cd293f4ef31189161e22e146349cfd01dc56a8d1253cb8e0` |
| `resume-light.log` | 3135 | `8512e13f314aea510604572151854c8faf5a3b9d4812bf0842863284bb265c1b` |
| `resume-light.png` | 115271 | `4769c75fac84483bc6cd4cb150b1588668154f636cf0f0f4cd4dde5a720f953d` |
| `task-light.history.json` | 948 | `c144eae93b73e045daa9fab4c050e111fae4c99cd3a2b47fedfad5fe5fc76af0` |
| `task-light.json` | 1629 | `14da4813e98688e6304fd231a21d1102b301029aad87b21c1c351b52bbc4c9e1` |
| `task-light.log` | 2061 | `8f3022ec409dc4c74b276f4f1d59b296089c49c9b13e4445c863031720e735d3` |
| `task-light.png` | 77946 | `78f268e791293a21bbc9a0cd223e9cc05d4c3f0481ab13dafecee947e1656995` |
| `verify.log` | 306 | `6eeaa3332363e0582cb58c2241e7e88a7f52657fa688f9bc5df742e2ffd9cf00` |
