# Alpha 30 — rerun tasks from persisted history (macOS runner) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53309693433](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53309693433)
on `v26.0` (commit `452888882d5df44b23acfc4fd672a5d8e5762fe3`), all three jobs green:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165093823635 | success | 14:20:25 → 14:21:21 | 56 s |
| windows | 165093823394 | success | 14:20:25 → 14:22:11 | 1 m 46 s |
| macos | 165093823640 | success | 14:25:27 → 14:27:46 | 2 m 19 s |

Runner: `macos-26-arm64`, macOS 26.7.3 (25G342), Electron 45.8.2
(Chrome 156.0.8078.159, Node 24.24.0). `cargo build --workspace --release`
finished in 35.21 s; `cargo test --workspace` 56 passed; monitor `npm test`
**74/74** on all three platforms (69 previous, including 9 `diagnostics.test.mjs`
+ 3 diag verifier tests, plus 3 `task-history` plan tests + 2 rerun tests in
`verify-packaged-e2e.test.mjs`);
unsigned `dist:mac -- --dir`; packaged env smoke `ok: true`,
`appVersion: 26.0.0-alpha.30`, `packaged: true`. Earlier steps in the same
job: `doctor` ok, `macos smoke: PASS`, `mcp smoke: PASS`, `harness smoke: PASS`,
`http smoke: PASS`.

The feature commit `b4b8b3f` (run `53308574656`) also went green on the first
attempt (linux 14:10:48 → 14:11:56Z, windows 14:10:47 → 14:12:12Z, macos
14:15:48 → 14:18:57Z, 138/138). The follow-up commit `4528888` only fixes the
history header wrapping seen in that run's `rerun-light.png`; its evidence is
what is archived here.

## What Alpha 30 adds

A finished run's **plan** (the submitted step array) is now stored with its
history entry, and every history row gets a **重跑** button
(`data-action="task-history-rerun"`). Clicking it creates a new task with the
same goal and immediately runs the saved plan on the fresh desktop, reselecting
the new task, restoring the composer's goal + plan JSON and logging
`已从历史记录重跑为任务 <id>（N 步，原任务 <old>）`. The button is disabled while
the monitor is busy, at the concurrency cap, or for entries without a valid
plan (legacy entries, or plans that fail sanitising).

- `monitor/electron/task-history.cjs`: `sanitizePlan` (non-empty array of up to
  256 plain-object steps, JSON-serialisable, compact JSON ≤ 16384 bytes, each
  step's `op` a non-empty string ≤ 64 chars, stored as a JSON round-trip clone;
  otherwise `null`). `sanitizeEntry` keeps `plan`; dedupe keeps the previous
  plan or backfills it when a re-record carries one; JSON export includes
  `plan`; CSV gains a trailing `plan_steps` column.
- `monitor/src/components/TaskPanel.tsx`: `runPlansRef` snapshots the parsed
  steps right before `vd_task_run` (also on `handleRerun`, and the entry
  recorded from `handleClose` for a cancelled run), so the history effect can
  attach the plan; `handleRerun` calls `vd_task_start {goal}` then
  `vd_task_run {task_id, plan, wait:false}`; `TaskSnapshot` gains
  `last_rerun`, and each history row gains `has_plan` / `plan_steps`.
- `monitor/src/styles/app.css`: history row is now a 3-column grid
  (`minmax(0, 1fr) auto auto`) with a `.task-history-rerun` button; the header
  toggle and action group stay on one line each and the actions wrap as a
  right-aligned unit when the column is narrow.
- `monitor/scripts/prelude-rerun-e2e.js` + `verify-packaged-e2e.mjs` kind
  `rerun` (25 checks; 8 fixed step checks + 9 rerun checks).
- `.github/workflows/ci.yml`: macOS job runs `run_smoke rerun-light
  prelude-rerun-e2e.js light` into `docs/evidence/alpha30-macos` and verifies
  it with `--run "rerun-light:rerun:light:$OUT_DIR/rerun-light"`.

**`packaged e2e: PASS 138/138 checks`** (`verify.log`, `report.json`).

| Run | Checks | PNG |
| --- | ---: | --- |
| `main-light` | 32/32 (unchanged) | 1120×688, 100233 B |
| `main-dark` | 33/33 (unchanged) | 1120×688, 113737 B |
| `task-light` | 23/23 (unchanged) | 1120×688, 77140 B |
| `diag-light` | 25/25 (unchanged) | 1120×688, 59147 B |
| `rerun-light` | 25/25 (new) | 1120×688, 112973 B |

### `rerun-light` — run once, then rerun from history through the real DOM

- Steps (9): `tab:task`, `click:task-start`, `task-started`, `click:task-run`,
  `task-run:6/6:ok`, `history-recorded`, `click:history-rerun`,
  `rerun:6/6:ok`, `history-recorded-2`; `theme: light`,
  `version: 26.0.0-alpha.30`.
- Goal: `E2E：历史重跑：启动探针并确认 Count: 1`. Plan (6 steps):
  `launch` the release `vdmcp-target`, `windows`, `scan`, `find Increment`,
  `act Increment invoke`, `expect text Count: 1`.
- First run: `task-1` on desktop **`vdmcp-4089-0`**, 6/6 ok (974 ms).
- Clicking the history row's **重跑** creates `task-2` on a new desktop
  **`vdmcp-4122-0`**, which runs the saved plan 6/6 ok (1075 ms).
- Prelude back-read of the composer after the rerun: `goalRestored: true`
  (`goalValue` equals the goal above), `planRestored: true` (deep JSON
  equality with the original 6-step array), `planSteps: 6`.
- Final snapshot `task`: `task_id: task-2`, `state: open`,
  `step_count: 6`, `ok_count: 6`, `failed_count: 0`,
  `last_run: {executed: 6, total: 6, ok: true}`,
  `history_count: 2`, `last_rerun: {from_id:
  "b99e44ea-0825-482c-90cf-fb384a100ede", from_task_id: "task-1",
  task_id: "task-2", goal: "E2E：历史重跑：启动探针并确认 Count: 1",
  steps: 6}`, `sse_state: connected`, `sse_events: 18`,
  `reconcile_count: 1`.
- History rows in the snapshot (newest first), both `has_plan: true`,
  `plan_steps: 6`, `state: 完成 6/6`, day `今天`:

  | `task_id` | desktop | entry id | `recorded_at` |
  | --- | --- | --- | ---: |
  | `task-2` | `vdmcp-4122-0` | `c603e8b6-9e5d-45f3-9023-2e30690e2445` | 1798900055771 |
  | `task-1` | `vdmcp-4089-0` | `b99e44ea-0825-482c-90cf-fb384a100ede` | 1798900053896 |

- `rerun-light.history.json` (`version: 1`, 2 entries, same ids): each entry
  carries the full 6-step `plan` verbatim, including the probe path
  `/Users/runner/work/VirtualDesktopMCP/VirtualDesktopMCP/target/release/vdmcp-target`
  and the exact step objects, plus `goal`, `desktop`, `ok: true`,
  `executed: 6`, `total: 6`, `ms`, `failed_step: null`, `recorded_at`.
- The screenshot is scrolled to the history panel in the task dock:
  header `历史记录 2` with `导出 JSON / 导出 CSV / 清空` right-aligned on the next
  line; two rows (`E2E：历史重跑：… 完成 6/6 [重跑]`, meta
  `task-2 · vdmcp-4122-0 · 01-02 14:27` and `task-1 · vdmcp-4089-0 · 01-02 14:27`);
  `task-2` selected with its goal and restored plan JSON in the composer; the
  right pane shows `上次运行 6/6 步 · 全部通过`.

### Regression runs (unchanged expectations)

- `main-light`: desktop `vdmcp-3237-0`, `windows: 1`, live shot 480×352,
  `shot_seq: 3`, 5 controls — 32/32.
- `main-dark`: `theme: dark`, tab switched to activity, desktop `vdmcp-3398-0`,
  `shot_seq: 5`, 5 controls — 33/33.
- `task-light`: `task-1` on `vdmcp-3693-0`, 6/6 ok (1074 ms), history entry
  `今天`, `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`;
  23/23. Its `task-light.history.json` entry now also carries the 6-step
  `plan`, proving the plan is persisted for ordinary runs too.
- `diag-light`: export from the activity tab wrote
  `exports/vdmcp-diagnostics-20270102-142727-814.zip`, **3653 B**,
  `zipfile.testzip()` → `None`, five stored entries — 25/25.

  | Entry | Bytes | CRC32 |
  | --- | ---: | --- |
  | `manifest.json` | 411 | `0xe4f261d2` |
  | `env.json` | 1060 | `0xe3b36353` |
  | `snapshot.json` | 1399 | `0x25d42caf` |
  | `task-history.json` | 94 | `0xca70487f` |
  | `main.log` | 169 | `0xccd738f9` |

  `manifest.json`: `schema: 1`, `version: "26.0.0-alpha.30"`,
  `generated_at: "2027-01-02T14:27:27.814Z"`, `platform: "darwin"`.
  `snapshot.json`: `app {version, theme: "light", live: true, tab: "activity"}`,
  top-level `selected_desktop: "vdmcp-3888-0"`, `windows: []`, `tasks: []`.
  `env.json`: `logLines 2`, `logDropped 0`, `exportDir`
  `docs/evidence/alpha30-macos/exports`. `task-history.json`: `count 0`.
  `main.log`: boot line (`pid=3883`, `electron=45.8.2`) and
  `diagnostics export requested`.

## Observations

- The history store lives at `<smoke out>.history.json`, so each packaged run
  starts from an empty store: `rerun-light.history.json` ends with exactly two
  entries (`task-1` then `task-2` on different desktop sessions, hence no
  dedupe), while `diag-light` exports an empty history.
- `runPlansRef` is only populated when the renderer submits a run itself, so a
  task run through raw harness HTTP still records history but without a plan —
  those entries keep the 重跑 button disabled, as do legacy entries and plans
  rejected by `sanitizePlan`.
- The header fix in `4528888` was CSS-only (nowrap children + wrapping action
  group); the 74/74 unit tests and all 138 packaged checks still pass, and the
  archived `rerun-light.png` shows unbroken labels.
- `task-light` and `rerun-light` leave harness desktop sessions open (state
  `open`), as in earlier alphas; the runner is ephemeral.

## Files and SHA-256

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `diag-light.json` | 900 | `9b990aab27ad77ce82d273a870b085feed88047510fe511c181d11e52ebeb3cd` |
| `diag-light.log` | 1188 | `fdf35857a3b8e0c886be5085006752c3850368fec147e4a914142c8e819a09a6` |
| `diag-light.png` | 59147 | `d020efa389197bf571fb19d7ad183370da2442e20e72d11e6dbec2064b3d46a8` |
| `exports/vdmcp-diagnostics-20270102-142727-814.zip` | 3653 | `3a354e0c57891aba5b0012abb3337ffb292b21e8db4d9897487c5baaf235032d` |
| `macos-ci.log` | 77926 | `63693a9f5134f307c8ec0f1a9b69e46825a4c4e02a40de2c94d6a61783e73e2c` |
| `main-dark.json` | 787 | `c34d628cb77972e80103097da61191b4bff5271adc920f6aea2e1f403fcf22d9` |
| `main-dark.log` | 1464 | `207729066a0edd73d173f759ee75a241e4d5e8afddfb3e891a02418ae83d1d13` |
| `main-dark.png` | 113737 | `ac5838e9bcc7647f44748384b15f374603227220b2fde775684cd6b4e46cee63` |
| `main-light.json` | 788 | `a79f69d0201cd66124c473d4acbcf5033470170a6cf33c4b0cf60726e532b813` |
| `main-light.log` | 1437 | `08a67ec99510fc881ad9acad1d1314baac66943b57d515838bc89295bce7157c` |
| `main-light.png` | 100233 | `5be4b1602d0c8573ca5955ea6d76ab9708cee6eb5c836d03e54589c4991e371c` |
| `packaged-env.json` | 760 | `a16c988259f9f6b5d9d389df4a0d55ed0e0f3d13b6468f1153bc0738f5f2d1d9` |
| `packaged-env.log` | 603 | `09077bdfb2de927e11436f0b4b1bf77accd1b67bb1b929c519fd260a485cad29` |
| `packaged-env.png` | 36084 | `bcc05a9779277d7cc94d8641de6c0ee8f42eb963f82ea941eb6339bce38a0c91` |
| `report.json` | 14156 | `345cf7da1bdcea14a886fb5e7de71257f80366f44c39bab45a237aa28260a9ca` |
| `rerun-light.history.json` | 1847 | `66e1a3a1aef580b82d696592cdb2ab8a0cefdf12b085b294687a4d3c76694507` |
| `rerun-light.json` | 2513 | `bc59ec102d67c470a5e0bdb923f83140fd62735ade35c9eba428d0195ddfeaec` |
| `rerun-light.log` | 3116 | `eb763468faa9c2935a53978b1c76c001c628d6889c788ebd558624ccbfd60490` |
| `rerun-light.png` | 112973 | `f6eb8ff65a6859b0af0eefa43eb435b29c48115bdaa1fa32269eb80518265b78` |
| `task-light.history.json` | 948 | `85446694c1541e23ea5f0577ee463414b6cb0309a6a484d9afe31a66ae97bb7c` |
| `task-light.json` | 1610 | `65132a87b62dc37507f13e385e2ab14ca7be3e1c2e22edd217c01ec95833813e` |
| `task-light.log` | 2042 | `2025700a2667ee56349c7cacb359fd41fa75c6bf5c7b96009fffe3a35dbf2d7e` |
| `task-light.png` | 77140 | `54de85411b002ce2fff690e9b752b912232dc4ee48e7b906dc76d73300a7382c` |
| `verify.log` | 259 | `69c5454f064280f5fc74b6020f1279c2fb710c64fa3385418dbd47471d80a457` |
