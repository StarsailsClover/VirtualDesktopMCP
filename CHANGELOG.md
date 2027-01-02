# Changelog

<!-- GitHub@StarsailsClover -->

## v26.0 Alpha 31 — 2027-01-02

Resume a history run from any saved plan step. Version `26.0.0-alpha.31`. A history row that kept its plan gets a **计划 N 步** toggle; expanding it lists the saved steps, each with a **从此步** button that runs only the remaining suffix on the **original task** (same task id, same desktop session, so the window / control state from the earlier steps is kept).

- **New `monitor/src/planSummary.ts`** (pure helpers, no DOM / React): `describeStep(step)` — compact label (`launch <path>`, `find <query>`, `act <query> <action>`, `expect <kind> <text>`, `sleep <ms>`, …) with a per-op field order and a generic `k=v` fallback for unknown ops, `""` for malformed steps; `resumeSlice(plan, fromIndex)` — validates the whole plan (non-empty array of plain steps with a non-empty `op`) and returns `{steps: plan.slice(fromIndex), from: fromIndex + 1, total: plan.length}` or `null`; `liveTaskForEntry(task_id, desktop, tasks)` — the original task iff present with both matching `task_id` and `desktop`, `state === "open"` and not running.
- **`monitor/src/components/TaskPanel.tsx`**: new state `openPlanId` (one expanded plan at a time), `lastResume: TaskResumeInfo | null`, `resumeOffsetsRef: Map<task_id, fromIndex>`. History rows with a plan show `计划 N 步` (`data-action="task-history-steps"`, `data-history-steps=<entry id>`, `aria-expanded`, ChevronRight/Down); when open, `<ol class="task-history-plan" data-history-plan=<entry id>>` lists `li.task-history-step[data-step-index][data-step-op]` with the 1-based index, the `describeStep` label and a `从此步` button (`data-action="task-history-resume"`, `data-step-index`, `data-history-resume=<entry id>`, Play icon, disabled when no live task / running / busy / at the concurrency cap; the title explains why and points at 重跑). `handleResume(entry, fromIndex)`: validates `resumeSlice` and the live task, sets busy, clears `lastRun` / `lastStep` / `shot`, sets `cursor = fromIndex`, restores the goal + the **full** plan JSON into the composer, selects the original task, clears its settled-run signature, stores the **full** plan in `runPlansRef` (so the resumed entry still 重跑-s in full), records the offset in `resumeOffsetsRef`, calls `vd_task_run {task_id: id, plan: slice.steps, wait:false}`, marks `prevRunning`, sets `last_resume {from_id, task_id, goal, from_step, steps, total}`, logs `已从历史记录第 N 步继续任务 <id>（执行第 N–M 步，共 K 步）` and refreshes. `settleFinished` adds the stored offset back to `cursor` (then drops the offset) so 下一步 continues in composer coordinates; `handleRun` / `handleRerun` / `handleStart` / `handleClose` clear `last_resume`, and the run paths clear the offset. The smoke snapshot adds `last_resume`.
- **`monitor/src/styles/app.css`**: `.task-history-plan-toggle` (row 3, compact hairline text button), `.task-history-error` moves to row 4, `.task-history-plan` (row 5, dashed top hairline), `.task-history-step` (16 px index · mono label with ellipsis · button), `.task-history-resume` (20 px hairline button with hover / disabled / focus-visible).
- **E2E**: new `monitor/scripts/prelude-resume-e2e.js` (task tab → goal `E2E：历史续跑：从第 6 步继续探针计划` + 7-step plan `launch`, `windows`, `scan`, `find Increment`, `act Increment invoke`, `expect text Count: 1`, `scan` → start → run 7/7 → wait for the history row with its plan → click 计划 N 步 → 7 step rows and 7 enabled 从此步 buttons → click 从此步 on step 6 → wait for the same task to settle 2/2 → wait for a second history row → read back composer goal / plan JSON, `last_resume`, tasks count, labels → scroll to the history panel). `verify-packaged-e2e.mjs` gains run kind `resume` (**30 checks**: 8 common + 10 step markers `click:task-start`, `task-started`, `click:task-run`, `task-run:7/7:ok`, `history-recorded`, `click:history-steps`, `steps-expanded`, `click:history-resume`, `resume:2/2:ok`, `history-recorded-2` + `resume_task_same`, `resume_desktop`, `resume_last_run_ok`, `resume_goal_restored`, `resume_plan_restored`, `resume_steps_expanded`, `resume_buttons_enabled`, `resume_last_resume`, `resume_single_task`, `resume_history_count`, `resume_history_has_plan`, `resume_second_entry`); `parseRunSpec` accepts `resume`; report echoes `state.task.last_resume` and `state.task.tasks_len`.
- **Tests**: new `monitor/tests/resume-plan.test.mjs` (5: `describeStep` field order / fallback / malformed; `resumeSlice` suffix / bounds / invalid plans; `liveTaskForEntry` match / desktop / running / closed); `verify-packaged-e2e.test.mjs` +2 resume tests (valid 30/30 incl. `--macos-copy`; failures for new task, wrong desktop, failed suffix, un-restored composer, missing step rows, disabled buttons, wrong labels, wrong or stale `last_resume`, extra task, missing second entry, suffix-sized plan) and `VERSION` → alpha.31; monitor **81/81**.
- **CI macOS job**: output dir `docs/evidence/alpha31-macos/`, new `run_smoke resume-light prelude-resume-e2e.js light`, verify adds `--run "resume-light:resume:light:$OUT_DIR/resume-light"`.
- **CI result**: first run `53312679476` (feat commit `dafffe8`) linux 1 m 03 s / windows 1 m 58 s (green, monitor 81/81) and macOS failed only `resume-light` (timeout at `续跑完成（原任务 2/2）`) because step 7 of the E2E plan clicked Increment again, leaving `Count: 2` for the resumed `expect Count: 1`. Fix `67fbb60` turns step 7 into a read-only `scan` (tests only). Run `53313315734` (commit `67fbb60`): linux 1 m 03 s (14:51:52→14:52:55Z), windows 1 m 38 s (→14:53:30Z); the macOS job queued 15 m 02 s without a runner and was cancelled → `rerun-failed-jobs` → job `165110751668` green (15:07:17→15:10:47Z, 3 m 30 s, `macos-26-arm64`, macOS 26.7.3 25G342, image `20261215.0569.1`, Electron 45.8.2); release build 56.00 s, workspace tests 56, monitor 81/81 on all three platforms, packaged env `ok: true` (`26.0.0-alpha.31`), doctor / macos / mcp / harness / http smoke PASS; **`packaged e2e: PASS 168/168`** — `main-light` 32/32 (`vdmcp-3885-0`, shot 480×352, `shot_seq: 3`, 5 controls), `main-dark` 33/33 (`vdmcp-4087-0`, `shot_seq: 4`), `task-light` 23/23 (`task-1` on `vdmcp-4279-0`, 6/6 1304 ms, `sse_events: 9`), `diag-light` 25/25 (zip `vdmcp-diagnostics-20270102-151013-424.zip` 3653 B, five stored entries, `zipfile.testzip()` → `None`), `rerun-light` 25/25 (`task-1` on `vdmcp-4592-0` 6/6 1214 ms → `task-2` on `vdmcp-4607-0` 6/6 1430 ms, `sse_events: 18`), `resume-light` **30/30** (`task-1` on `vdmcp-4836-0`: 7/7 1782 ms → expand plan (7 rows, 7 enabled buttons) → 从此步 on step 6 → same `task-1` / `vdmcp-4836-0` runs `expect Count: 1` + `scan` 2/2 in 24 ms; `history_count: 2`, both rows `has_plan: true`, `plan_steps: 7`; `last_resume {from_step: 6, steps: 2, total: 7}`, `from_id` = original entry; `cursor: 7`, `step_count: 9`; `tasks_len: 1`; `goalRestored` / `planRestored` true; `sse_state: connected`, 14 events; PNG 115271 B 1120×688 showing the expanded 7-step plan with 从此步 buttons and `上次运行 2/2 步 · 全部通过`).
- **Local**: `npm test` 81/81, `npm run build` clean (2239 modules, JS 306.33 kB / gzip 95.08 kB, CSS 37.62 kB), `cargo check --workspace` clean at `26.0.0-alpha.31`, `node --check` clean, workflow YAML parsed with PyYAML.
- **Evidence**: `docs/evidence/alpha31-macos/` (28 files incl. README with SHA-256 table, `report.json`, `verify.log`, six run sets, `resume-light.history.json`, `rerun-light.history.json`, `task-light.history.json`, `exports/vdmcp-diagnostics-20270102-151013-424.zip`, `packaged-env.*`, cleaned `macos-ci.log`); design record `_devdocs/alpha31-history-resume.md`.
- **Known limits**: unchanged hardware / signing limits — no personal Mac hardware run, no DMG / Developer ID signing + notarization, Windows Authenticode blocked on a certificate; per-step resume is session-scoped (the original task must still be open and idle in the current harness session, otherwise the 从此步 buttons are disabled and 重跑 is the fallback); the plan list is a read-only inspector (no step editing before resume); a resumed suffix runs the saved steps as-is (no `continue_on_error` toggle).

## v26.0 Alpha 30 — 2027-01-02

Rerun tasks from persisted history. Version `26.0.0-alpha.30`. Each run's plan is now saved with its history entry, and every history row has a **重跑** button that creates a new task with the same goal and immediately runs the saved plan on a fresh desktop.

- **`monitor/electron/task-history.cjs`**: `sanitizePlan(raw)` — non-empty array of ≤ 256 steps, each a plain object that JSON-serialises, compact JSON ≤ 16384 bytes, stored as a JSON round-trip clone, each step's `op` a non-empty string ≤ 64 chars; anything else → `null` (the entry still loads). `sanitizeEntry` carries `plan`; re-recording an existing entry keeps the previous plan or backfills a missing one; JSON export includes `plan`; CSV gains a trailing `plan_steps` column; module exports `MAX_PLAN_STEPS`, `MAX_PLAN_BYTES`, `sanitizePlan`.
- **`monitor/src/components/TaskPanel.tsx`**: `runPlansRef: Map<task_id, steps>` snapshots the parsed steps right before `vd_task_run` in `handleRun` (removed on failure), is read by the history-recording effect and by the cancelled entry from `handleClose`; new `handleRerun(entry)` sets the composer goal + 2-space plan JSON, calls `vd_task_start {goal}` then `vd_task_run {task_id, plan, wait:false}`, selects the new task, records `last_rerun {from_id, from_task_id, task_id, goal, steps}`, logs `已从历史记录重跑为任务 <id>（N 步，原任务 <old>）` and refreshes. Button `data-action="task-history-rerun"` is disabled while busy, at the concurrency cap, or for entries without a plan (title explains which). `TaskSnapshot` gains `last_rerun`; history items gain `has_plan` / `plan_steps`; `handleStart` clears `last_rerun`.
- **`monitor/src/styles/app.css`**: `.task-history-row` is a 3-column grid (`minmax(0, 1fr) auto auto`) with a `.task-history-rerun` 22 px hairline button; the history header toggle and action group stay nowrap and the actions wrap as a right-aligned unit on narrow columns (fix commit `4528888`).
- **E2E**: new `monitor/scripts/prelude-rerun-e2e.js` (task tab → start → run a 6-step probe plan → wait for a history row with `has_plan` → click 重跑 → wait for the new task 6/6 and a second history row with its plan → read back the composer goal / plan JSON / `last_rerun` → scroll to the history panel). `verify-packaged-e2e.mjs` gains run kind `rerun` (25 checks: 8 step markers + `rerun_first_task`, `rerun_task_changed`, `rerun_last_run_ok`, `rerun_desktop`, `rerun_goal_restored`, `rerun_plan_restored`, `rerun_last_rerun`, `rerun_history_count`, `rerun_history_has_plan`). Tests: `task-history.test.mjs` +3 (sanitize / persist / bounds; dedupe keep + backfill; export includes plan, CSV `plan_steps`), `verify-packaged-e2e.test.mjs` +2 (valid rerun incl. `--macos-copy`; failure cases); monitor **74/74**.
- **CI macOS job**: output dir `docs/evidence/alpha30-macos/`, new `run_smoke rerun-light prelude-rerun-e2e.js light`, verify adds `--run "rerun-light:rerun:light:$OUT_DIR/rerun-light"`.
- **CI result**: first run `53308574656` (feat commit `b4b8b3f`) green first try (138/138); its `rerun-light.png` showed the history header breaking labels mid-word → CSS-only fix `4528888`. Run `53309693433` (commit `4528888`): all three jobs green — linux 56 s (14:20:25→14:21:21Z), windows 1 m 46 s (→14:22:11Z), macos 2 m 19 s (14:25:27→14:27:46Z, job `165093823640`, `macos-26-arm64`, macOS 26.7.3 25G342, Electron 45.8.2); release build 35.21 s, workspace tests 56, monitor 74/74 on all three platforms, packaged env `ok: true` (`26.0.0-alpha.30`), doctor / macos / mcp / harness / http smoke PASS; **`packaged e2e: PASS 138/138 checks`** — `main-light` 32/32 (desktop `vdmcp-3237-0`, shot 480×352, `shot_seq: 3`, 5 controls; PNG 100233 B), `main-dark` 33/33 (`vdmcp-3398-0`, `theme:dark` + activity tab, `shot_seq: 5`; PNG 113737 B), `task-light` 23/23 (`task-1` on `vdmcp-3693-0`, 6/6 in 1074 ms, history entry now carries the 6-step `plan`, `sse_state: connected`, 9 events; PNG 77140 B), `diag-light` 25/25 (zip `vdmcp-diagnostics-20270102-142727-814.zip` 3653 B, five stored entries 411/1060/1399/94/169 B, `python3 zipfile.testzip()` → `None`; PNG 59147 B), `rerun-light` **25/25** (steps `tab:task`, `click:task-start`, `task-started`, `click:task-run`, `task-run:6/6:ok`, `history-recorded`, `click:history-rerun`, `rerun:6/6:ok`, `history-recorded-2`; `task-1` on `vdmcp-4089-0` 6/6 in 974 ms → `task-2` on new `vdmcp-4122-0` 6/6 in 1075 ms; `goalRestored: true`, `planRestored: true`, `planSteps: 6`; `history_count: 2`, both `has_plan: true`, `plan_steps: 6`; `sse_events: 18`, `reconcile_count: 1`; `rerun-light.history.json` holds both full 6-step plans verbatim; PNG 112973 B 1120×688 showing two history rows with 重跑 buttons, restored goal + plan JSON and `上次运行 6/6 步 · 全部通过`).
- **Local**: `npm test` 74/74, `npm run build` clean, `cargo check --workspace` clean at `26.0.0-alpha.30`, `node --check` clean, workflow YAML parsed with PyYAML.
- **Evidence**: `docs/evidence/alpha30-macos/` (25 files incl. README with SHA-256 table, `report.json`, `verify.log`, five run sets, `rerun-light.history.json`, `task-light.history.json`, `exports/vdmcp-diagnostics-20270102-142727-814.zip`, `packaged-env.*`, cleaned `macos-ci.log`); design record `_devdocs/alpha30-history-rerun.md`.
- **Known limits**: unchanged — no personal Mac hardware run, no DMG / Developer ID signing + notarization, Windows Authenticode blocked on a certificate; the plan is captured only for runs submitted by the renderer (`runPlansRef`), so runs started through raw harness HTTP and legacy entries keep 重跑 disabled; a rerun restarts from step 1 with the verbatim saved plan (no per-step resume, no step editing before rerun).

## v26.0 Alpha 29 — 2027-01-02

One-click diagnostics bundle in the monitor. Version `26.0.0-alpha.29`. A user (or an agent on their behalf) can now attach a single support ZIP to a bug report: **导出诊断包** in the Sidebar footer (`data-action="export-diagnostics"`, spinner while exporting) and in the command palette (`下载` icon), written into the exports directory by the main process and confirmed in the activity log with the absolute path.

- **New `monitor/electron/diagnostics.cjs`** (pure Node, no Electron imports so `node --test` and the verifier can `require` it): `createLogRing({maxLines, maxBytes, maxLineChars})` (last 2000 lines / 512 KiB, per-line ≤ 2000 chars, ANSI stripped, `lines()` as `<ISO> [<level>] <text>`, `stats()` `{count, bytes, dropped}`); `sanitizeSnapshot(input, {maxBytes})` (256 KiB cap, strings ≤ 2000, arrays/objects ≤ 100 items, depth ≤ 6, cycles → `[circular]`, functions dropped, keys matching `token|secret|password|passwd|authorization|cookie|api_key|credential` → `[redacted]`, non-object / oversize → `{ok:false,error}`); `crc32`; `zipStore(files, now)` / `parseStoreZip(buf)` (stored method 0 only, checks signature/CRC, UTF-8 names, fixed DOS timestamp, no external deps); `bundleStamp(now)` (`YYYYMMDD-HHmmss-SSS`, local time); `buildBundle({env, snapshot, historyEntries, logs, now})`; `exportDiagnostics({..., outDir})` (filename `vdmcp-diagnostics-<stamp>.zip`, collision suffix `-2`/`-3`, temp file + rename, returns `{ok, path, filename, bytes, entries}`).
- **Bundle layout — five fixed entries**: `manifest.json` (`schema: 1`, `tool: "vdmcp-monitor"`, `version`, `generated_at`, `platform`, `files`: 4 entries with byte sizes), `env.json` (main-process env: `appVersion`, `electron`, `chrome`, `node`, `v8`, `platform`, `arch`, `packaged`, `serverPath`, `harnessPath`, `resourcesDir`, `userData`, `exportDir`, `historyFile`, `smoke`, `pid`, `logLines`, `logDropped`), `snapshot.json` (renderer UI snapshot: `selected_desktop`, `app {version, theme, live, tab, actions_open, palette_open}`, `env`, `status`, `windows`, `tasks`, last 60 `activity` rows), `task-history.json` (`{schema: 1, exported_at, count, entries}` from `loadHistory`), `main.log` (ring lines). Export dir = `VDMCP_MONITOR_EXPORT_DIR` → smoke mode `<out dir>/exports` → `<userData>/exports`. The renderer supplies only the snapshot; paths and filenames are chosen by the main process.
- **`monitor/electron/main.cjs`**: wraps `console.log/info/warn/error` into the ring (original stdout untouched — `smoke prelude:` protocol unchanged); seeds the ring with `vdmcp-monitor <version> boot pid=… platform=… electron=…`; IPC `vdmcp:diagnostics:export` behind `isTrustedSender`, logs `diagnostics export requested` before building and `diagnostics bundle written: <file> (<bytes> bytes)` / `diagnostics bundle failed: …` after. **`preload.cjs`** exposes frozen `diagnostics.export(snapshot)`; **`api.ts` / `types.ts`** add `exportDiagnostics()` + `DiagnosticsExportReply` / `VdmcpBridge.diagnostics`; **`App.tsx`** adds `handleExportDiagnostics()` (`推送 setDiagPath` + `pushLog("ok", "诊断包已导出：<path>")`), palette command `导出诊断包` (icon `download`), `__VDMCP_SMOKE__().diagnostics` = last exported path; **`Sidebar.tsx`** footer download button; **`CommandPalette.tsx`** `Download` icon.
- **E2E**: new `monitor/scripts/prelude-diagnostics-e2e.js` (new desktop → activity tab → click sidebar export → wait for `snapshot().diagnostics` → confirm `诊断包已导出` + path in the activity log; returns `{ok, steps, path, logSeen, state}`). `verify-packaged-e2e.mjs` gains run kind `diag` (`parseRunSpec` accepts `main|task|diag`): 4 step checks, `prelude_log_seen`, `prelude_path`, `diag_export_dir`, `diag_zip_exists`, `diag_zip_valid`, `diag_entries`, `diag_manifest`, `diag_env`, `diag_env_platform_macos` (with `--macos-copy`), `diag_snapshot`, `diag_history`, `diag_main_log`, `diag_no_secrets` → **25 checks**; report echoes `diag {path (basename), bytes, entries[5]}`.
- **Tests**: new `monitor/tests/diagnostics.test.mjs` (9: crc32 vector `123456789` → `0xcbf43926`, zip round-trip with UTF-8 names/binary/empty file, bad/truncated/bad-CRC/deflate rejection, log ring caps + ANSI, sanitize redaction + limits, `buildBundle` five entries + manifest consistency, empty/invalid input, `exportDiagnostics` collision suffix + no secret leak + no temp leftovers); `tests/verify-packaged-e2e.test.mjs` +3 diag tests (valid bundle all checks within `--macos-copy` and without; missing/corrupt/misplaced zip + snapshot mismatch + missing export step; unredacted secret in a hand-built zip). Monitor `npm test` **69/69**.
- **CI macOS job**: packaged E2E output dir → `docs/evidence/alpha29-macos/`; new `run_smoke diag-light prelude-diagnostics-e2e.js light`; verify step adds `--run "diag-light:diag:light:$OUT_DIR/diag-light"` (step renamed `… Alpha 28 copy + Alpha 29 diagnostics checks`); artifact `macos-monitor-e2e` points at the new directory.
- **CI result**: first run `53303329078` (commit `5a53c66`) linux/windows green, macOS `112/113` — only `diag_main_log` failed (ring empty at export because the smoke prelude stdout line is logged after the export returns). Fix commit `4e6aba0` seeds the ring with a boot line and records the export request/result. Run `53303798695` (commit `4e6aba0`): all three jobs green — linux 53 s (13:27:33→13:28:26Z), windows 1 m 55 s (→13:29:27Z), macos 3 m 08 s (13:32:33→13:35:41Z; `macos-26-arm64`, macOS 26.7.3 25G342, Electron 45.8.2); release build 1 m 00 s, workspace tests 56, monitor 69/69 (also 69/69 on Linux and Windows), packaged env smoke `ok: true` (`26.0.0-alpha.29`), earlier smokes all PASS; **`packaged e2e: PASS 113/113 checks`** — `main-light` 32/32 (`vdmcp-3829-0`, shot 480×352, `shot_seq: 4`, 5 controls; PNG 100591 B), `main-dark` 33/33 (`vdmcp-4007-0`, `theme:dark` + `tab:activity`; PNG 113643 B), `task-light` 23/23 (`task-1` on `vdmcp-4394-0`, 6/6, `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`; PNG 75915 B), `diag-light` **25/25** (`vdmcp-4440-0`, steps `click:new-desktop`/`tab:activity`/`click:export-diagnostics`/`diagnostics-exported`, `logSeen: true`; zip `vdmcp-diagnostics-20270102-133527-531.zip`, **3653 B**, `python3 zipfile.testzip()` → `None`, entries method 0: `manifest.json` 411 / `env.json` 1060 / `snapshot.json` 1399 / `task-history.json` 94 / `main.log` 169 B; manifest `schema: 1`, `tool: "vdmcp-monitor"`, version `26.0.0-alpha.29`, `platform: "darwin"`; env `packaged: true`, `smoke: true`, `logLines: 2`, `logDropped: 0`; snapshot `selected_desktop: vdmcp-4440-0` = final state; history `count: 0`; main.log carries the boot line + `diagnostics export requested`; PNG 59064 B 1120×688 showing the activity row `诊断包已导出：…/exports/vdmcp-diagnostics-20270102-133527-531.zip` and the new footer download icon).
- **Local**: `npm test` 69/69, `npm run build` clean, `cargo check --workspace` clean at `26.0.0-alpha.29`, `node --check` clean, workflow YAML parsed with PyYAML.
- **Evidence**: `docs/evidence/alpha29-macos/` (20 files: `README.md` with SHA-256 table, `report.json`, `verify.log`, `main-light.*`, `main-dark.*`, `task-light.*`, `task-light.history.json`, `diag-light.*`, `exports/vdmcp-diagnostics-20270102-133527-531.zip`, `packaged-env.*`, cleaned `macos-ci.log`); design record `_devdocs/alpha29-diagnostics-bundle.md`.
- **Known limits**: unchanged — no personal Mac hardware run, no DMG / Developer ID signing + notarization, Windows Authenticode blocked on a certificate; `main.log` collected before the "bundle written" line is appended (starts with boot + export request); the ZIP is stored uncompressed; smoke runs share `<out dir>/exports` (second run would get `-2`).

## v26.0 Alpha 28 — 2027-01-02

Platform-neutral UI copy on macOS. Version `26.0.0-alpha.28`. Alpha 27 showed the packaged macOS monitor still speaking Windows (launch placeholder `exe 路径，如 C:\Windows\System32\notepad.exe`, button `在当前私有桌面启动`, footer `UIA 就绪`, scan tooltip `扫描控件（UIA）`, private-desktop isolation note, `.exe` task plan example). This pass moves every platform-sensitive string into one typed table, keeps Windows byte-identical, and checks the rendered copy on the macOS runner.

- **New `monitor/src/copy.ts`**: `PlatformCopy` (17 keys), `WINDOWS_COPY` / `MACOS_COPY` / `OTHER_COPY`, `detectPlatform(nav)` (Win → `win32`, Mac → `darwin`, else `linux`), `hostPlatform()`, `platformCopy(platform)` (accepts `darwin`/`macos`, `win32`/`windows`, anything else → other). macOS wording: desktop noun `桌面会话`, `新建桌面会话`, launch placeholder `程序路径，如 /usr/bin/say`, launch button `在当前桌面会话启动`, engine `AX 就绪` / `AX 不可用`, `扫描控件（AX）`, `这个窗口没有可访问的 AX 控件。`, isolation note `共享桌面会话，非安全沙箱` (tooltip explains shared desktop session, no input/visibility isolation, not a sandbox), plan example `/usr/bin/say`, unsupported banner `当前系统不支持桌面后端（支持 Windows 与 macOS）。`. Windows values are identical to the previous literals (palette command still `新建私有桌面`, so `prelude-palette-e2e.js` keeps matching).
- **Components routed through the table**: `Inspector.tsx` (placeholder, launch button, launch-no-desktop, footer engine state), `Dock.tsx` (scan tooltip, empty controls), `Sidebar.tsx` (aria-label, new-desktop title/aria-label, empty list, isolation note + tooltip), `TaskPanel.tsx` (plan placeholder, task-started log, task-start tooltip), `WindowStage.tsx` (unsupported banner, empty stage title/body, new-desktop button, no-window body; `IS_MAC` from `hostPlatform()`), `App.tsx` (status log, created log, palette label).
- **Tests**: new `monitor/tests/platform-copy.test.mjs` (4 tests: detectPlatform, Windows strings unchanged from the old literals, macOS copy contains no `私有桌面` / `UIA` / `exe 路径` / `C:\` / `.exe` / `主桌面`, identical non-empty key set across platforms + env-string / unknown-platform resolution). `tests/verify-packaged-e2e.test.mjs` +2 tests (macOS copy passes and Windows wording / missing copy rejected; task-run copy checks + CLI `--macos-copy`), `VERSION` → alpha.28. Monitor `npm test` 57/57.
- **Copy capture + verification**: `prelude-e2e.js` records the rendered `launchPlaceholder`, `launchButton`, `engine`, `scanTitle`, `sideNote`, `sideNoteTitle` into `prelude.copy`; `prelude-task-e2e.js` records `planPlaceholder` and `startTitle`. `verify-packaged-e2e.mjs` gains `--macos-copy`: main runs +7 checks (`copy_fields`, `copy_no_windows_wording`, `copy_launch_placeholder_macos`, `copy_launch_button_macos`, `copy_engine_ax`, `copy_scan_title_ax`, `copy_side_note_shared`), task runs +2 (`copy_plan_placeholder_macos`, `copy_task_start_title_session`); `copy` echoed in the report; default behavior without the flag is the 72 Alpha 27 checks.
- **CI macOS job**: packaged E2E output dir → `docs/evidence/alpha28-macos/`; verify step runs with `--macos-copy` (step name quoted because it contains a colon); artifact `macos-monitor-e2e` points at the new directory.
- **CI result** (run `53301881390`, commit `0309773`, all three jobs green first try: linux 49 s, windows 1 m 47 s, macos 2 m 42 s; `macos-26-arm64`, macOS 26.7.3 25G342, Electron 45.8.2): release build 49.74 s, workspace tests 56, monitor 57/57 (Linux and Windows jobs: Rust 56, monitor 57/57), packaged env smoke `ok: true` (`26.0.0-alpha.28`), earlier smokes all PASS, **`packaged e2e: PASS 88/88 checks`** — `main-light` 32/32 (desktop `vdmcp-3967-0`, shot 480×352, `shot_seq: 5`, 5 controls; PNG 100153 B), `main-dark` 33/33 (`vdmcp-4190-0`, `theme:dark` + `tab:activity`, `shot_seq: 4`; PNG 112348 B), `task-light` 23/23 (`task-1` on `vdmcp-4412-0`, probe pid 4414 window 108, 6/6 in 990 ms — launch 276 / windows 0 / scan 31 / find 10 / act 664 / expect 7 — task shot 480×352, `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`, history entry `ok:true 6/6 今天`; PNG 75271 B). Real packaged-app copy captured: `程序路径，如 /usr/bin/say`, `在当前桌面会话启动`, `AX 就绪`, `扫描控件（AX）`, `共享桌面会话，非安全沙箱`, task plan example with `/usr/bin/say`, task-start tooltip `…新建一个桌面会话…`.
- **Local**: `npm test` 57/57, `npm run build` clean, `cargo check --workspace` clean, `node --check` clean, workflow YAML parsed with PyYAML.
- **Evidence**: `docs/evidence/alpha28-macos/` (17 files: `README.md`, `report.json`, `verify.log`, `main-light.*`, `main-dark.*`, `task-light.*`, `task-light.history.json`, `packaged-env.*`, cleaned `macos-ci.log`); design record `_devdocs/alpha28-macos-copy.md`.
- **Known limits**: unchanged — no personal Mac hardware run, no DMG / Developer ID signing + notarization, Windows Authenticode blocked on a trusted certificate; runner clamps the window to 1120×688.

## v26.0 Alpha 27 — 2027-01-02

Packaged monitor end-to-end on macOS. Version `26.0.0-alpha.27`. Alpha 26 closed the MCP-level macOS gaps; this pass closes the last verification item from the macOS roadmap — the packaged Electron monitor actually driving a desktop and the task console on the macOS runner. No production code changes.

- **Zero production code changes; verification + CI only.** The unsigned arm64 `VirtualDesktopMCP.app` (`npm run dist:mac -- --dir`, bundled `Contents/Resources/bin/vdmcp-mcp` / `vdmcp-harness`) is launched by direct exec on the runner and driven with the same real-renderer preludes Windows uses (every click React → preload bridge → IPC → main → bundled Rust binaries → macOS shared-desktop backend).
- **New `monitor/scripts/verify-packaged-e2e.mjs`**: checks each run's `<base>.log` (`smoke prelude: {...}` line — prelude return value), `<base>.json` (final `window.__VDMCP_SMOKE__()` snapshot) and `<base>.png` (PNG magic + IHDR size ≥ 1000×600), writes `report.json` and exits non-zero on any failed check. Common checks: `log_has_prelude_line`, `prelude_ok`, `state_json`, `state_bridge`, `state_version`, `png_signature`, `png_dimensions`, `theme_matches_mode`. `main`: `selected_desktop` (`vdmcp-…`), `windows`, `shot_captured`, `controls`, 12 `step:` markers, `result_note` (`已变化`), dark adds `dark_activity_tab`. `task`: `task_id`, `task_desktop`, `task_state_open`, `task_last_run` (6/6), `task_shot_captured`, `task_sse_connected`, `task_sse_events ≥ 1`, 6 `step:` markers.
- **New `monitor/tests/verify-packaged-e2e.test.mjs`** (9 tests): prelude-line parsing, PNG header parsing, run-spec parsing, valid light/dark main runs, version / unchanged-invoke / missing-step / small-PNG failures, missing files, valid task run with SSE, polling + 0-event failure, summary aggregation and CLI exit codes 0/1. Monitor `npm test` 51/51.
- **CI macOS job**: three new steps after the packaged env smoke — "Packaged monitor E2E": `prelude-e2e.js` light (`main-light`), `prelude-e2e.js` dark (`main-dark`), `prelude-task-e2e.js` light (`task-light`), outputs in `docs/evidence/alpha27-macos/`; "Verify packaged monitor E2E reports" runs the verifier into `report.json` / `verify.log`; new artifact `macos-monitor-e2e`. `prelude-task-e2e.js` goal text is now platform-neutral (`E2E：启动探针，点击 Increment 并确认 Count: 1`).
- **CI result** (run `53298758659`, commit `a07baf74d56cd50ca0436dd0064b0ba307cd16f7`, all three jobs green first try: linux 1 m 7 s, windows 1 m 32 s, macos 3 m 20 s — queued about five minutes; `macos-26-arm64` image `20261215.0569.1`, macOS 26.7.3 25G342; release build 1 m 06 s, workspace tests 56, monitor 51/51, packaged env smoke `ok:true` `26.0.0-alpha.27`; earlier smokes `doctor` ok / `macos smoke` / `mcp smoke` / `harness smoke` / `http smoke` all PASS): **`packaged e2e: PASS 72/72 checks`** — `main-light` 25/25 (desktop `vdmcp-4099-0`, windows 1, live shot 480×352, 5 controls: Increment AXButton, Enable me CheckBox, Count: 1 Text, Edit, VDMCP Target Text; `invoke · 界面已变化`, stage re-captured `Count: 1`; 1120×688 PNG 101804 B), `main-dark` 26/26 (`theme:dark`, desktop `vdmcp-4321-0`, probe pid 4327, activity log invoke/match 100/5 controls/screenshot 10203 B; PNG 114487 B), `task-light` 21/21 (harness task `task-1` on `vdmcp-4625-0`, 6/6 in 1270 ms — launch 510 / windows 0 / scan 29 / find 11 / act 704 / expect 13 — pid 4627 window 0x70, task shot 480×352, `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`, history entry `ok:true 6/6 今天`; PNG 76028 B). The packaged app's children inherited the runner's Accessibility + Screen Recording grants (launched by direct exec, not `open`).
- **Local**: `npm test` 51/51, `npm run build` clean, `node --check` clean, `cargo check --workspace` clean, workflow YAML parsed with PyYAML.
- **Evidence**: `docs/evidence/alpha27-macos/README.md` (`report.json`, `verify.log`, `main-light.*`, `main-dark.*`, `task-light.*`, `task-light.history.json`, `packaged-env.*`, cleaned `macos-ci.log`); design record `_devdocs/alpha27-macos-monitor-e2e.md`.
- **Observations / known limits**: macOS drawer still shows Windows-flavoured copy (launch path placeholder `exe 路径，如 C:\Windows\System32\notepad.e…`, button `在当前私有桌面启动`, footer `UIA 就绪`) — cosmetic only, flows all pass; runner clamps the window to 1120×688; still no personal Mac hardware run, no DMG / Developer ID signing + notarization; Windows Authenticode blocked on a trusted certificate.

## v26.0 Alpha 26 — 2027-01-02

macOS Streamable HTTP + cross-session `vd_attach`. Version `26.0.0-alpha.26`. Alpha 25 proved the stdio path; this pass covers the three paths monitors and remote agents use that had never run on macOS: `vd_attach` across MCP sessions, MCP over `--http` against the real binaries, and attaching to a harness task desktop from another process. No production code changes were needed — the new `desktop http-smoke` passed 44/44 checks on the macOS runner first try.

- **`vdmcpd` — new `vdmcp desktop http-smoke --server <vdmcp-mcp> --harness <vdmcp-harness> --target <vdmcp-target> --out <dir> [--timeout 15]`**: a small blocking HTTP/1.1 client and session helper drive two spawned services (`vdmcp-mcp --http 127.0.0.1:<ephemeral>`, `vdmcp-harness --http 127.0.0.1:<ephemeral> --server <vdmcp-mcp>`) with per-run bearer tokens passed through `VDMCP_HTTP_TOKEN` / `VDMCP_HARNESS_HTTP_TOKEN` (not argv). Writes `http-report.json`.
  - MCP `--http` guards: no token → 401 + `WWW-Authenticate: Bearer realm="vdmcp-mcp"`, wrong token → 401, foreign `Origin` → 403, missing `Mcp-Session-Id` → 400, unknown session → 404, `DELETE` → 204 then reuse → 404; session A `initialize`/`tools/list` (13 tools incl. `vd_attach`) → `vd_open` → `vd_launch` probe → `vd_windows` → `vd_screenshot` PNG block.
  - Cross-session attach: session B (separate `Server` in the same process) `vd_attach` → `attached: true` + verified; `vd_list` marks it attached; `vd_windows`/`vd_find`/`vd_act` invoke work; session A sees `Count: 1`; negatives (`Default`, missing desktop, duplicate attach) rejected; B detach reports `detached: true, killed: []`, B's list empty, A keeps its desktop, window and control (`Count: 2`).
  - Harness `--http` + task desktop attach: guard 401 + `realm="vdmcp-harness"`, 400/404; session H `initialize`, `tools/list`, `vd_task_start {}` → `task-1` on `vdmcp-<inner pid>-0`; session C on the `vdmcp-mcp` process attaches before launch (`windows: 0`), then sees the task window after a 6-step harness plan (`launch`, `windows`, `find`, `act invoke`, `expect text "Count: 1"`, `screenshot`), scans `Count: 1`, invokes → harness plan 2 (`expect text "Count: 2"`, `screenshot`) passes 2/2; C detaches and the task stays open with the same pid/window; C `DELETE` 204/404; `vd_task_close` kills the probe (reaped, gone); H `DELETE` 204/404.
- **CI macOS job**: runs `desktop http-smoke --out docs/evidence/alpha26-macos/http`, log `http-smoke.log`, artifact `macos-http-smoke` (44 checks, 13 evidence files).
- **Tests**: `parallel_tasks::set_max_running_changes_the_cap_at_runtime` flaked under load on the Linux VM (both 1.5 s plans finished before the later `set_max_running` call → `running_count` 0 instead of 2); plan sleep raised to 4 s and the two waits to 15 s (5/5 targeted reruns + two full workspace runs green).
- **CI result** (run `53297682796`, commit `0c9ae547cd0c9d29609092fc09cafbc8e22b240c`, all three jobs green first try: linux 58 s, windows 1 m 48 s, macos 2 m 51 s; macOS 26.7.3 / `macos-26-arm64`): release build 1 m 04 s, workspace tests 56, monitor 42/42, packaged env smoke `ok: true` (`26.0.0-alpha.26`), `doctor` ok, `desktop macos-smoke` PASS, `desktop mcp-smoke` PASS, `desktop harness-smoke` PASS, **`desktop http-smoke` PASS — 44/44 checks** (desktop `vdmcp-3324-0`, probe pid 3326, window 0x36; task `task-1` on `vdmcp-3340-0`, probe pid 3341, window 0x3f; probe logs `button 1` / `button 2`; `task-1-1.png` 10065 B Count: 1, `task-1-2.png` 10157 B Count: 2).
- **Local**: `cargo check` clean for Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`; `cargo test --workspace` 56 passed; monitor 42/42; Linux dry run of the smoke (guard removed locally, not committed) confirmed all transport checks and caught a wrong harness `--server` argument before CI.
- **Evidence**: `docs/evidence/alpha26-macos/README.md` (`http/http-report.json`, service/probe logs, screenshots, cleaned `macos-ci.log`, packaged env); design record `_devdocs/alpha26-macos-http-attach.md`. Known limits: still no personal Mac hardware run; no DMG / Developer ID signing; the packaged Electron monitor driving a desktop end-to-end is not covered on macOS (only its env smoke); Windows Authenticode signing blocked on a trusted certificate.

## v26.0 Alpha 25 — 2027-01-02

macOS end-to-end. Version `26.0.0-alpha.25`. Alpha 24 proved the macOS backend with `desktop macos-smoke`; this pass makes the real product path run on macOS — an MCP client driving `vdmcp-mcp` over stdio and `vdmcp-harness` driving its embedded `vdmcp-mcp` children — and wires both into the macOS CI job. Windows behaviour unchanged.

- **`vdmcp-core` macOS (`src/mac.rs`)**: `Desktop::launch` now hands the spawned `Child` to a detached waiter thread (`child.wait()`), so a process killed with SIGKILL is reaped instead of lingering as a zombie of `vdmcp-mcp` — `kill(pid, 0)` reports it gone (the harness smoke's "target gone after close" check depends on it) and long-lived sessions do not accumulate zombies.
- **AppKit probe (`crates/vdmcp-target/src/macos/main.swift`)**: `keyDown` logs `key <keyCode>` before the text line, mirroring the Win32 probe's `key <vk>` (macOS return = 36, Windows VK_RETURN = 13); the Edit field is polled every 100 ms (and on `controlTextDidChange`) so AXValue writes from another process are logged as `edit <value>` too (previously only user typing via the field editor logged `edit`).
- **`vdmcpd` smokes**: `desktop mcp-smoke` expects `key 36` on macOS (`key 13` elsewhere). `desktop harness-smoke`: on macOS the isolation check is `shared_desktop_visible` (the probe window *is* on the user desktop — documented shared-desktop semantics) instead of `no_leak_to_user_desktop`; all other steps unchanged.
- **CI macOS job**: new steps `macOS MCP smoke` (`vdmcp desktop mcp-smoke --server target/release/vdmcp-mcp --target target/release/vdmcp-target --out docs/evidence/alpha25-macos/mcp`) and `macOS harness smoke` (`--harness target/release/vdmcp-harness`, `--out …/harness`), logs `mcp-smoke.log` / `harness-smoke.log`, artifact `macos-e2e-smoke`. Both need Accessibility + Screen Recording, which the hosted runner has (Alpha 24); the TCC-free backend check stays `desktop macos-smoke`.
- **CI result** (run `53296283068`, commit `dcf0dc265227`, all three jobs green first try: linux 1 m 0 s, windows 1 m 54 s, macos 2 m 26 s; macOS 26.7.3 / `macos-26-arm64`): release build 56.04 s, workspace tests 56, monitor 42/42, packaged env smoke `ok: true` (`26.0.0-alpha.25`). macOS: `doctor` `platform_supported: true`, `permissions: accessibility=true screen_recording=true`, `verdict: ok`; `desktop macos-smoke` PASS; **`desktop mcp-smoke` PASS — 18/18 checks** (MCP handshake + 13 tools, `vd_status` supported, `vd_open`/`vd_list`/`vd_launch` → pid 2995 / window `0x27`, `vd_windows`, `vd_screenshot` PNG image block ≥ 2 colours, `vd_scan` 5 controls incl. Edit id 101, `vd_find` score 100, `vd_act` invoke Increment → `Count: 1` & probe stable 0 px, checkbox → `toggle_state: on`, `set_value` → `from mcp`, `vd_input` click → `click 60 40 left` / text → `text hi` / enter → `key 36`, `vd_screenshot {window:1}` rejected, close/close_desktop → `vd_list` empty); **`desktop harness-smoke` PASS — 12/12 checks** (task `vdmcp-harness-3081`, 17-step plan executed 17/17, `vd_task_status` 19/19 steps ok, screenshot saved to `out_dir`, `shared_desktop_visible: true`, unknown op rejected, `vd_task_close` killed pid 3085 and target gone).
- **Local**: `cargo check --workspace --target aarch64-apple-darwin` clean; Linux `cargo test --workspace` passed (one `parallel_tasks` case flaked under load and passed on rerun — pre-existing timing sensitivity).
- **Evidence**: `docs/evidence/alpha25-macos/README.md` (`mcp/`, `harness/`, `mcp-smoke.log`, `harness-smoke.log`, `packaged-env.*`, `macos-ci.log`); design record `_devdocs/alpha25-macos-e2e.md`. Known limits: still no personal Mac hardware run; no DMG / Developer ID signing; `vd_attach` cross-session attach, MCP over `--http`, and the packaged monitor driving a desktop end-to-end are not covered on macOS yet; Windows Authenticode signing blocked on a trusted certificate.

## v26.0 Alpha 24 — 2027-01-02

macOS desktop backend. Version `26.0.0-alpha.24`. macOS gets a **shared-desktop** implementation (there is no public `CreateDesktopW` equivalent): apps launched on a VDMCP desktop run on the current user desktop and are driven through Accessibility / CGEvent / screen capture, with one-time TCC permission grants. Windows behaviour is unchanged.

- **`vdmcp-core` macOS backend (`src/mac.rs`)**: a desktop is a named session registry entry under `$TMPDIR/vdmcp-desktops/<name>.desk` (`owner <pid>` + one `pid <n>` per launched app; a live owner blocks re-creation, stale entries are replaced, the owner's `Drop` removes the file). `launch` spawns the program and records its pid; `windows()` / `windows_of()` / `wait_for_window()` filter `CGWindowListCopyWindowInfo` (layer 0, on-screen) to the session's pids; `capture(hwnd)` requires Screen Recording (`CGPreflightScreenCaptureAccess`), runs `/usr/sbin/screencapture -x -o -t png -l <windowid>` and decodes the PNG (`png` crate, alpha forced opaque); input uses `CGEventPostToPid` — never warps the hardware pointer — with click coordinates relative to the CG window frame (top-left origin), extra buttons right, and Unicode keyboard text from `CGEventKeyboardSetUnicodeString`; named keys map to macOS virtual key codes; `kill` sends SIGKILL; `station_desktops()` lists live entries. `platform_supported()` is now `windows || macos`, and `vdmcp_core::permissions()` reports `{accessibility, screen_recording}`.
- **Window-addressed `CGEventPostToPid` events (the CI-found fix)**: the first run passed every check except input — AppKit silently dropped pointer events posted per-pid because they carry no window address (the window server is bypassed). Mouse events are now created from a private `CGEventSource` and stamped with fields **40** (target pid), **45** (source state relabelled to HID system state; a private state id is dropped), **51** (target window number), **58** (window-addressed routing), **91/92** (window under pointer / handler window); 51 and 58 are load-bearing. Keyboard events carry the private source, zero flags and field 40. The AppKit probe's view returns `true` from `acceptsFirstMouse`.
- **`vdmcp-uia` macOS layer (`src/mac.rs`)**: `AXUIElementCreateApplication(pid)` → `AXWindows` (picked by matching the CG window frame) → recursive `AXChildren` walk (depth ≤ 48, visited bound) mapped onto the shared control types and Windows-compatible `type_id`s; `scan` / `find` / `probe` / `invoke` (`AXPress`; Text rejects) / `set_value` / `get_value` (`AXValue`) / `signature` / `match_control` as on Windows; `Uia::new()` fails with an Accessibility hint when `AXIsProcessTrusted()` is false.
- **`vdmcp-target` macOS AppKit probe**: `build.rs` runs `xcrun swiftc -O` on `src/macos/main.swift` into `$OUT_DIR/vdmcp-target-probe` on macOS targets (empty placeholder elsewhere so `include_bytes!` always compiles). The helper is embedded in the binary and extracted/exec'd as `$TMPDIR/vdmcp-target-probe/probe-<hash>` so the launched pid stays the window owner. The window (480×320 content) has `Increment`, `Enable me`, `Count: 0`, an Edit with accessibility identifier `101`, logs `start / window_created / controls_created / button N / checkbox 0|1 / click x y left|right / text … / edit … / destroy` to `--log <path>`, and mirrors typed text into its title.
- **`vdmcpd`**: `doctor` prints `platform_supported`, backend (`macos shared desktop (CGWindowList + CGEventPostToPid + screencapture, AXUIElement UI trees)`), `permissions: accessibility=… screen_recording=…`, `station_desktops`, a verified probe desktop, and a `partial` verdict with System Settings hints when a TCC permission is missing. New `vdmcp desktop macos-smoke --target <path> --out <dir> --timeout 20`: TCC-free required checks (`desktop_verified`, `process_launched`, `window_found`, `window_listed_on_desktop`, `open_attached_verify`, `registry_cleanup`) plus TCC-gated `capture` / `ax` / `input` checks; `passed` requires the required checks **and** every TCC check that actually ran (skipped checks do not fail); writes `macos-smoke-report.json`, `macos-target.log` and `macos-smoke-capture.png`.
- **`vdmcp-mcp`**: tool descriptions / server instructions describe the macOS shared-desktop semantics; the "unsupported platform" tests are gated to `not(any(windows, macos))`.
- **CI macOS job**: `Doctor` step renamed and logs `docs/evidence/alpha24-macos/doctor.log`; new `macOS shared-desktop smoke` step; new artifact `macos-desktop-smoke` (if: always()).
- **CI results** (run `53294391691`, commit `0990150`, all three jobs green: linux 51 s, windows 1 m 54 s, macos 1 m 59 s; `macos-26-arm64` image `20261215.0569.1`, macOS 26.7.3): release build 51.22 s (Swift probe compiled on the runner), `cargo test --workspace` **56 passed** (core 11, harness 12, parallel 5, http 10, mcp 9, uia 9), monitor 42/42, unsigned `--dir` app, packaged env smoke `ok: true` (`26.0.0-alpha.24`, `darwin`, `packaged: true`; screenshot no longer shows the "unsupported" banner). `doctor`: `platform_supported: true`, `permissions: accessibility=true screen_recording=true`, `verdict: ok` — the hosted runner has both TCC permissions granted, so all gated checks ran for real: 6/6 required, `capture` 480×352 with 579 colours, AX 5 controls (`Increment` Button, `Enable me` CheckBox, `Count: 0` Text, id-101 Edit, window Text), `AXPress` → `button 1`, `set_value("vdmcp ok")` round-trip, click → `click 60 40 left`, typing → `text vdmcp ok` and window title `VDMCP Target | vdmcp ok`. `passed: true`, `required_ok: true`, `tcc_ok: true`. Earlier iterations: run `53293299788` (`af8842d`) — everything but input; run `53293975829` (`26feeae`) — all TCC checks pass after the window-addressing fix.
- **Local verification (Linux VM)**: `cargo check --workspace --target aarch64-apple-darwin` clean; `cargo test --workspace` 56 passed. One harness SSE test flaked once under load and passed on rerun.
- **Evidence**: `docs/evidence/alpha24-macos/README.md` (`doctor.log`, `smoke.log`, `macos-smoke-report.json`, `macos-target.log`, `macos-smoke-capture.png`, `packaged-env.{png,json,log}`, `macos-ci.log`); design record `_devdocs/alpha24-macos-backend.md`. Known limits: never run on personal Apple hardware; no DMG / Developer ID signing / notarization; pointer addressing relies on undocumented CGEvent fields 51/58; Windows Authenticode signing still blocked on a trusted certificate.

## v26.0 Alpha 23 (baseline) — 2027-01-02

macOS verification baseline. Version stays `26.0.0-alpha.22` — this pass adds CI coverage on a hosted Mac, one platform-aware shortcut hint and a backend gap audit; no desktop backend, protocol or UI layout change.

- **CI `macos` job (`.github/workflows/ci.yml`)**: `runs-on: macos-latest`, `timeout-minutes: 45`; steps: `cargo build --workspace --release` → `cargo test --workspace` → `cargo run -p vdmcpd --release -- doctor` → `actions/setup-node@v4` (Node 22, npm cache) → `npm ci` (with Electron binary) → `npm test` → `npm run build` → `CSC_IDENTITY_AUTO_DISCOVERY=false npm run dist:mac -- --dir` → packaged-app env smoke (`prelude-release-env.js`, `VDMCP_MONITOR_DISABLE_GPU=1`, `VDMCP_MONITOR_SMOKE_DELAY=2600`, asserts png/json/log + `smoke prelude:` line) → `actions/upload-artifact@v4` (`if: always()`) artifact `macos-packaged-env`.
- **macOS runner result** (run `53290829778`, push `3af464f`, all three jobs green: linux 55 s, windows 1m58 s, macos **1m42 s**; job `165034649732`; first run `53289842524` was also green in 1m53 s): GitHub-hosted `macos-26-arm64` (image `20261215.0569.1`, macOS **26.7.3** / 25G342, Apple Silicon, runner 2.338.2, region `westus`). Rust release build 37.07 s (34.79 s on first run); `cargo test --workspace` **50 passed** (core 7, harness lib 12, `parallel_tasks` 5 — the other 6 cases are Linux-gated — http 10, mcp 10, uia 6); `vdmcp doctor` → `platform_supported: false` / `verdict: unsupported (Windows-only backend)`; `npm test` **42/42**, `npm run build` clean (Vite 8.4.5); electron-builder 26.18.0 packages `release/mac-arm64/VirtualDesktopMCP.app` unsigned (`skipped macOS application code signing … CSC_IDENTITY_AUTO_DISCOVERY=false`).
- **Packaged env smoke on the macOS runner**: `ok: true`, `appVersion: 26.0.0-alpha.22`, `electron: 45.8.2`, `chrome: 156.0.8078.159`, `node: 24.24.0`, `platform: darwin`, `packaged: true`, `resourcesDir` inside `VirtualDesktopMCP.app/Contents/Resources`, `serverPath` / `harnessPath` under `Contents/Resources/bin/`; screenshot 1120×688 RGB (runner display clamps the 1440×900 window), theme light, sidebar shows `VirtualDesktopMCP / 监视台 · 26.0.0-alpha.22` and `已连接`, stage banner `当前系统不支持私有桌面（仅支持 Windows）。`.
- **Shortcut hint polish** (`3af464f`): `WindowStage.tsx` renders `⌘ K` on macOS (`/Mac/i`) and `Ctrl K` elsewhere — the first runner screenshot exposed a hard-coded `Ctrl K` although key handling already accepted `metaKey || ctrlKey`; the second run's screenshot shows `⌘ K`.
- **Gap audit (no macOS backend yet)**: `vdmcp-core` / `vdmcp-uia` compile `stub.rs` on non-Windows and return `Unsupported` (`platform_supported() == cfg!(windows)`); `vdmcp-target` is Win32-only; `vdmcp-harness` `host.rs` self-hosting is Windows-only; `vdmcp-mcp` tests assert `vd_open` reports `unsupported` on non-Windows. macOS has no private-desktop object equivalent to `CreateDesktopW`: an Accessibility / CGEvent / screen-capture backend would run in the user's shared session (windows visible) and needs one-time TCC grants (**Accessibility** + **Screen Recording**), which hosted runners cannot issue. No Mac is attached for real-hardware verification; AppKit probe app, Developer ID signing and notarization are also absent. Details and required checklist: `_devdocs/alpha23-macos.md`.
- **Evidence**: `docs/evidence/alpha23-macos-runner/README.md`, `macos-ci.log`, `packaged-env.{png,json,log}` (from run `53290829778`). Windows Authenticode signing remains blocked on a trusted certificate (Alpha 22 carry-over).

## v26.0 Alpha 22 — 2027-01-02

Release finish. Version `26.0.0-alpha.22`. No UI layout, Rust protocol or MCP behaviour change: this pass bumps the version everywhere, adds checked-in Windows release verification scripts, repeats the NSIS silent-install smoke, and records that Windows Authenticode signing is still blocked on a trusted certificate.

- **Version**: `26.0.0-alpha.22` in `Cargo.toml`, `Cargo.lock` (7 workspace packages), `monitor/package.json`, `monitor/package-lock.json` (2 entries) and the default `clientVersion` in `mcp-client.cjs` / `harness-http.cjs`.
- **Release verification scripts (`monitor/scripts/`)**: `prelude-release-env.js` returns the packaged `env()` (`ok: packaged === true`); `verify-win-signing.ps1` checks Authenticode on the setup, app exe and bundled `vdmcp-mcp.exe` / `vdmcp-harness.exe` with SHA-256/size/signer/timestamper details (report mode exits 0; `-RequireValid` exits 1 unless all 4 are `Valid`); `silent-install-smoke.ps1` runs `setup.exe /S /D=<fresh temp dir>` → launches the installed app with the release prelude → asserts `appVersion 26.0.0-alpha.22`, `packaged: true`, `resourcesDir` + both binary paths under the install dir → silent uninstall → asserts install dir, new Desktop/Start Menu shortcuts and new processes are gone. Writes `silent-install-summary.json`; uninstall runs even on failure; no `--no-sandbox` on Windows.
- **Windows Authenticode — blocked, no claim of signing**: Windows `Cert:\CurrentUser\My` and `Cert:\LocalMachine\My` code-signing stores had 0 certs; `CSC_LINK` / `WIN_CSC_LINK` unset; VM secrets had no signing section and no `.pfx`/`.p12` files exist. `npm run dist:win` logs `no code signing certificate configured, signing is skipped`; `win-signing-report.json` is `ok:false`, 0/4 `Valid`, 4/4 `NotSigned`; `-RequireValid` exits 1 (expected). No self-signed certificate was substituted. Once a trusted certificate is supplied via `WIN_CSC_LINK` (or `CSC_LINK`) + `CSC_KEY_PASSWORD` (or `win.signtoolOptions`), rerun `npm run dist:win`, then gate with `verify-win-signing.ps1 -RequireValid` and repeat the silent-install smoke.
- **Tests / builds**: `npm test` **42/42** on both platforms; Linux `cargo test --workspace` **56 passed** (core 7, harness lib 12, parallel 11, http 10, mcp 10, uia 6), Windows **44 passed** (core 7, harness 12, http 10, mcp 9, uia 6). `npm run build` and `cargo build --release` clean on both. Windows first hit `os error 5` on a locked `vdmcp-target.exe` from a stale `vdmcp-target.exe --version` process (PID 29428); stopping that test process and rerunning succeeded.
- **Linux VM**: `npm run dist:linux` → AppImage `VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage` **127,392,864 B** (SHA-256 `a098b43875051e6c7932e78995d5b628cdf2fa14e18b1ca98742778c6a207762`); `linux-unpacked` 74 files / `du -sb` **291,291,947 B**; packaged `linux-packaged-env.*` exits 0 with `ok:true`, `appVersion 26.0.0-alpha.22`, `packaged:true`, bundled binaries under `release/linux-unpacked` (snapshot `theme: dark`, `version: 26.0.0-alpha.22`).
- **Windows 11 real machine**: `npm run dist:win` → setup `VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe` **122,525,278 B** (SHA-256 `522f344580f68f4e500d4081801ed854afb2f2e46c7ba6d767b14e6fa9d803d3`), `win-unpacked` 76 files / **378,684,539 B**. `silent-install-smoke.ps1` exit 0, `silent-install-summary.json` `ok:true` with **20/20 checks** (`installer_exit_zero`, exe/uninstaller present, shortcut created, smoke exit 0, screenshot/snapshot written, probe parsed/ok/packaged, app version, platform win32, resources/server/harness under install dir, uninstaller ran/exit 0, install dir removed, new shortcuts removed, 0 residual processes). Installed-copy `installed-env.*` (`1440×900`, theme `dark`) shows `监视台 · 26.0.0-alpha.22` and `appVersion 26.0.0-alpha.22`, `packaged:true`; the two created shortcuts (Start Menu `VirtualDesktopMCP.lnk`, desktop `VirtualDesktopMCP.lnk`) were removed by uninstall.
- **Evidence**: `docs/evidence/alpha22/README.md`; design record `_devdocs/alpha22-release.md`. Known limits: Authenticode signing blocked on a trusted certificate (only unfinished Alpha 22 roadmap item); macOS verification not started; CI unchanged / not run on hosted runners; `cargo fmt --check` still excluded.

## v26.0 Alpha 21 — 2027-01-02

Stability and security hardening: hard resource bounds on the Rust transports and task model, a mandatory Chromium sandbox with exact-URL main-frame checks, bounded Node client/history buffers, and monitor tests in CI. Version `26.0.0-alpha.21`. No UI layout or MCP protocol change.

- **HTTP transport bounds (`vdmcp-http`)**: `MAX_SESSIONS = 64` (a new `initialize` at the cap returns HTTP 429 `too many sessions (max 64); close unused sessions with DELETE /mcp first`; `DELETE /mcp` frees a slot) and `MAX_SSE_QUEUE = 256` (`EventSink` now uses `SyncSender`; `EventHub::send` uses `try_send` and drops the newest event when full without detaching the stream, clearing the sink only on disconnect). New tests cover queue drop/detach and the session cap + reuse; `vdmcp-http` 10 tests.
- **Harness resource bounds (`vdmcp-harness`)**: `MAX_TASKS = 32` (checked before spawning the inner `vdmcp-mcp`), `MAX_PLAN_STEPS = 256`, `MAX_GOAL_CHARS = 200` on both `vd_task_start` and `vd_task_rename`, and `MAX_STEP_HISTORY = 100`. Step indexes and `step_count` / `vd_task_close.steps` now use cumulative `step_ok + step_failed` counters, trimming only the oldest history records; `Task.last_error` is surfaced in task views, so failures stay visible after trimming. New tests cover task limit + goal length, plan size, and history capping with cumulative counts + `last_error`; harness lib 12 tests (+ 11 `parallel_tasks` integration tests on Unix).
- **Electron hardening**: new pure module `monitor/electron/policy.cjs` validates the sender and navigation URL using exact origin (dev, rejecting `startsWith` prefix bypasses) or exact `file:` host + pathname (production `index.html`, ignoring query/hash), and requires `event.senderFrame === event.sender.mainFrame` (sub-frames rejected). `main.cjs` calls `app.enableSandbox()`, adds `nodeIntegrationInSubFrames: false` / `allowRunningInsecureContent: false` / `webSecurity: true`, blocks `will-attach-webview`, guards both `will-navigate` and `will-redirect`, denies every popup (the `shell` import and automatic `shell.openExternal` are gone), and denies permission requests, permission checks and device permissions. New `policy.test.mjs` (3 cases).
- **Node client and storage bounds**: `mcp-client.cjs` caps a single stdio line at 16 MiB (`MAX_STDIO_LINE_BYTES`): an oversized line/remainder clears the buffer, rejects pending calls and kills the child, and a stale child's `exit` can no longer fail a new session's pending calls. `harness-http.cjs` caps startup stderr lines at 64 KiB, RPC responses at 16 MiB (`MAX_HTTP_RESPONSE_BYTES`, destroys the response/request and rejects) and SSE frame buffers at 4 MiB (`MAX_SSE_BUFFER_BYTES`, clears the buffer). `task-history.cjs` refuses stores larger than 2 MiB (`MAX_STORE_BYTES`) by loading `[]`. Fixtures gained `vd_flood_line` and `fake_huge_response`; new tests cover each bound.
- **CI (`.github/workflows/ci.yml`)**: top-level `permissions: contents: read`, concurrency group (cancel only PRs), checkout with `persist-credentials: false`, job timeouts, and Node 22 in both Linux and Windows jobs running `npm ci` (`ELECTRON_SKIP_BINARY_DOWNLOAD=1`) → `npm test` → `npm run build` in `monitor/`. YAML validated with `yaml.safe_load`; not yet run on hosted GitHub Actions.
- **Version**: `26.0.0-alpha.21` in `Cargo.toml`, `Cargo.lock`, `monitor/package.json`, `monitor/package-lock.json` and the default `clientVersion` in `mcp-client.cjs` / `harness-http.cjs`.
- **Tests / builds**: `npm test` **42/42** on both platforms (35 previous + 3 policy, 1 mcp-client, 2 harness-http, 1 task-history); `npm run build` and `cargo build --workspace --release` clean on both. Linux `cargo test --workspace` **56 passed** (core 7, harness lib 12, harness parallel 11, http 10, mcp 10, uia 6); Windows **44 passed** (core 7, harness 12, http 10, mcp 9, uia 6 — `parallel_tasks.rs` is `#![cfg(unix)]` and one `vdmcp-mcp` test is `#![cfg(not(windows))]`). Release binaries report `26.0.0-alpha.21`.
- **Windows quirk found and fixed**: combining `app.enableSandbox()` with the smoke launcher's explicit `--no-sandbox` crashes Electron 45.8.2 on Windows (`0xC0000005`) before window creation. `monitor/scripts/smoke.mjs` (commit `0b34874`) now passes `--no-sandbox` only on Linux; Windows dev and packaged smoke run with the Chromium sandbox enabled.
- **Linux VM**: dev main + SSE `connect` light/dark and packaged `linux-unpacked` main + `connect` light/dark all exit 0 at 1440×900 (`version: 26.0.0-alpha.21`, connect snapshots `sse_state: connected`, `sse_events: 2`, `reconcile_count: 1`, `max_running: 4`; the no-prelude captures report `theme: dark` because headless Linux nativeTheme defaults to dark). `npm run dist:linux`: AppImage **127,392,969 B** (SHA-256 `ac056db38aa2f9dc7d509f56654294245bf2f72febe4e7aa8895338525a456d9`); `linux-unpacked` 74 files, `du -sb` **291,291,931 B** (file-size sum 291,275,547 B; bundled harness 889,056 B, mcp 2,228,584 B).
- **Windows 11 real machine**: dev `win-sse-verify.*` / `win-sse-verify-dark.*` and packaged `win-packaged-sse-light.*` / `win-packaged-sse-dark.*` all `ok:true` without `--no-sandbox`: real `launch + sleep 1400 + scan` task reaches `完成 3/3`, `sse_events` 1 → 3 → 6 (`delta 5`), two caps → 7/8, `reconcile_count` stays 1, history 1; snapshots `version: 26.0.0-alpha.21`, `sse_state: connected`, `sse_events: 8`, `max_running: 4`. All nine older preludes re-run with exit 0 / `ok:true` (`win-regression-summary.json`). `npm run dist:win`: setup **122,525,140 B**; `win-unpacked` 76 files / **378,684,539 B**; NSIS silent install/uninstall not repeated (Alpha 22 release-finish item).
- **Evidence**: `docs/evidence/alpha21/README.md`; design record `_devdocs/alpha21-hardening.md`. Known limits: CI not yet executed on GitHub-hosted runners; `cargo fmt --check` is not in CI because the existing tree is not rustfmt-clean.

## v26.0 Alpha 20 — 2026-01-02

The monitor task console now consumes the harness SSE stream as its primary update path instead of polling every 300 ms. Version `26.0.0-alpha.20`. No Rust protocol change: the `vdmcp-harness --http` / `GET /mcp` notification contract from Alpha 18 is used as-is.

- **Harness transport (`monitor/electron/harness-http.cjs`)**: new `HarnessHttpClient` spawns `vdmcp-harness` with `--http 127.0.0.1:0` and a per-launch random `VDMCP_HARNESS_HTTP_TOKEN` (passed only in the child env), parses the real listening URL from stderr (loopback `http:` origins only), performs Streamable HTTP `initialize` → `notifications/initialized` → `tools/call` with `Mcp-Session-Id`, and keeps one `GET /mcp` (`Accept: text/event-stream`) open per session. SSE frames are parsed incrementally (event blocks, multi-line `data:`, JSON-RPC notifications only), and a dropped stream reconnects on the **same session** with 100 ms → 2 s backoff. `stop()` kills the child and rejects pending calls; the next `callTool` restarts a fresh child/session. Server identity is checked (`serverInfo.name === "vdmcp-harness"`); failed startup/handshake kills the half-initialised child. `callTool` reuses `normalizeToolResult` from `mcp-client.cjs`.
- **Main / preload / types (`main.cjs`, `preload.cjs`, `types.ts`)**: `getHarness()` now returns `HarnessHttpClient`; `sendHarnessEvent()` forwards whitelisted `{kind:"task", event, task_id, task?, step?}`, `{kind:"cap", max_running, running_count}` and `{kind:"link", state}` over `vdmcp:harness:event`. The frozen bridge adds `harness.subscribe(listener)` (returns unsubscribe) and `harness.state()` (invoke `vdmcp:harness:state`). The `state()` query fixes a real startup race caught on the first Linux smoke: clicking the 任务 tab started the handshake before the late-mounted panel's subscription landed, so `connecting` / `connected` were emitted with no listener and `sse_state` stayed `unknown`. `TaskPanel` now seeds the current state once when it is still `unknown`, then relies on live events.
- **Task console (`TaskPanel.tsx`)**: push-first updates. `link` `connected` (from a non-connected state) triggers one immediate `reconcileOnce()`; task rows merge by `task_id` keeping local step `history`; `finished` settles via `settleFinished` with a per-run signature (`ms|ok|cancelled|executed/total|failed_error`) so SSE vs polling cannot double-settle or double-log; external `closed` events remove rows (local close registers `closingIdsRef` so its own `closed` push is ignored); `cap` updates `max_running`; `handleRun` clears the settled signature and never regresses SSE-advanced `executed` / `current_op`. Polling: connected + running → 5 s reconciliation only; disconnected → 300 ms while running, 1.5 s idle; `unknown` + idle → none. Snapshot adds `sse_state / sse_events / reconcile_count`.
- **Tests**: new `monitor/electron/harness-http.test.mjs` + fixtures (`fake-harness-http.cjs`, `fake-harness-hang.cjs`) cover loopback URL validation, handshake + repeated `tools/call`, task/cap notification delivery, JSON-RPC/tool errors, SSE drop → `reconnecting` → `connected` on the same session id, wrong server identity cleanup, child death rejecting in-flight calls + fresh-session restart, `stop()` rejecting pending calls + restartability, and startup timeout cleanup. `npm test` **35/35** (28 previous + 7 new); `cargo test --workspace` **51** green (no Rust behaviour change); `npm run build` and `cargo build --workspace --release` clean on both sides.
- **New E2E prelude `monitor/scripts/prelude-sse-e2e.js`**: Windows `verify` / `verify-dark` runs a real `launch + sleep 1400 + scan` task through the real Electron UI. Measurements (light and dark identical): baseline `sse_state: connected`, `sse_events: 0`, `reconcile_count: 1`; while running after step 1/3, `sse_events: 3`, `reconcile_count: 1` (unchanged); final `last_run: {executed:3,total:3,ok:true}`, `sse_events: 6` (`delta: 5`: running + progress×3 + finished), `reconcile_count` still `1`, history 1 row 「完成 3/3」; two `cap` pushes (3, back to 4) raise `sse_events` to 7/8 with `reconcile_count` still 1. Linux/packaged `connect` / `connect-dark` modes prove SSE connect + two `cap` pushes with `reconcile_count` unchanged (no Windows target required).
- **Linux VM**: release binaries + monitor `26.0.0-alpha.20`; dev `linux-dev-connect-light.*` / `linux-dev-connect-dark.*` and packaged `linux-packaged-sse-light.*` / `linux-packaged-sse-dark.*` all `ok:true` at 1440×900 (`sse_state: connected`, `sse_events: 2`, `reconcile_count: 1`, `max_running` 4). `npm run dist:linux`: AppImage **127,388,891 B**; `linux-unpacked` 74 files, `du -sb` **291,287,145 B** (file-size sum 291,270,761 B; bundled `vdmcp-harness` 892,240 B, `vdmcp-mcp` 2,226,304 B).
- **Windows 11 real machine**: dev `win-sse-verify-light.*` / `win-sse-verify-dark.*` `ok:true` (numbers above); packaged `win-packaged-sse-verify.*` `ok:true` with `version: 26.0.0-alpha.20`, `sse_state: connected`, `sse_events: 8`, `reconcile_count: 1`, history 1; all nine existing preludes re-run with exit 0 / `ok:true` (`win-regression-summary.json`: main, palette, task, parallel, tasks-polish `MAX_RUNNING=2`, branches, state-cap `MAX_RUNNING=1`, live, attach). `npm run dist:win`: setup **122,522,809 B**; `win-unpacked` 76 files / **378,678,705 B**. NSIS silent install/uninstall was not repeated (installer configuration unchanged from Alpha 18, already verified there).
- **Evidence**: `docs/evidence/alpha20/README.md`; design record `_devdocs/alpha20-monitor-sse.md`. Known limit: the monitor's `vd_task_*` tool calls run on the synchronous IPC timeout budget (240 s for `run`, 120 s for `wait`, etc.); long plans should keep using background `wait:false` + status/history, which is the only mode the task console uses.

## v26.0 Alpha 19 — 2026-12-30

Monitor UI redesign in the spirit of ByeSlop (remove template noise) and the Sails design language (warm paper, hairline structure, restrained accent). Existing features, copy contracts, `data-action` hooks and E2E behaviour are unchanged. Version `26.0.0-alpha.19`.

- **Visual tokens (`monitor/src/styles/tokens.css`)**: tighter radii (`14/10/8/6/4px`), warmer and quieter light surfaces (`#f3f2ee` shell, `#fcfbf9` inputs), deeper neutral dark theme (`#0e1013` / `#15181c`), brighter primary ink (`#181714`), and dedicated brand tokens `--brand-bg:#ffffff` / `--brand-ink:#1a1917` / `--brand-line` so the app mark stays a white tile with a dark Lucide `monitor` in both themes.
- **Shell & stage (`App.tsx`, `WindowStage.tsx`, `Sidebar.tsx`, `app.css`)**: the sidebar brand mark is a compact 26px white tile with a 1.8-stroke Lucide `monitor`; desktop rows are 32px with a 2px accent selection bar and no extra shadow. With no private desktop the stage collapses from nine rows to four and the dock takes the remaining twenty (`workbench.no-desktop .stage` / `.dock`, plus `.is-tasks.no-desktop`), so the task console fits above the fold at 1440×900 and 1120×720. The empty-state icon tile is removed and the copy is trimmed to one actionable line per state (`供 Agent 启动程序并操作窗口，不占用你的主桌面。` / `在「操作」中启动程序，窗口只会出现在这个私有桌面里。` / `打开实时刷新，或手动截取当前窗口。`); the sidebar footnote is now `隔离输入与可见性，非安全沙箱` with the full explanation kept in `title`.
- **Task console (`TaskPanel.tsx`, `app.css`)**: rewritten as a two-pane console. A single top toolbar owns the text filter, state select, 「只看运行中」 toggle and the concurrency cap input + apply (rendered only when tasks or history exist). Below it, the left column holds 活动任务 and the collapsible 历史记录 panel (export JSON/CSV/clear, day groups, failed reasons), and the right column holds 新建任务 (goal + 开始任务, plan textarea with a single-line example) followed by 当前任务 (status + progress, actions, last run/step, screenshot, step history) only when a task is selected. Task rows use a two-row grid (goal on line one, `meta` + state on line two); history rows use a two-column grid (goal left, state right, meta and error spanning both). All existing `data-action`, ids and class names (`task-item-wrap`, `task-history-row`, `task-progress-fill`, `task-runline`, …) are preserved. `task-empty` is no longer rendered when nothing is selected; `.task-grid.is-bare` centers the composer in a single max-720px column.
- **Controls & drawer**: buttons are 30px (smalls 27px) with `--r-sm`, inputs 30px; `Ctrl K` in the header is a ghost button wrapping a hairline `<kbd>`. `.drawer.inspector` is 356px with 8/14/14px insets, tighter paddings, a 17px serif title, and `.result-card` loses the decorative left grey border (separation comes from spacing and hairline rules). `.btn-sm`/`.tool-toggle` remain 27/28px touch-friendly targets; focus rings stay 2px accent.
- **Keyboard / focus**: the command palette captures the previously focused element and restores it when closed via `Esc`, `Ctrl K` or a command (`openPalette` / `closePalette` in `App.tsx`); `.palette-input:focus-within` now shows an accent underline while the search field is focused. A real `xdotool` run on Linux sent 36 Tab presses, Shift+Tab ×2, Ctrl+K, Tab ×3 and Esc: 43 focus events across 24 controls, every one matched `:focus-visible`, and Esc returned focus to the task state select.
- **Long images reserve space**: stage screenshots and task screenshots render with their intrinsic `width`/`height` from `ShotMeta`, so the layout does not jump when a frame arrives.
- **Tests**: `monitor/tests/task-history.test.mjs` CSV assertion no longer depends on the authoring day (checks `day` against `localDay(Number(recorded_at))`); `npm test` **28/28**, `npm run build` clean, `cargo build --workspace --release` and `cargo test --workspace` **51** green.
- **Linux VM**: release binaries `26.0.0-alpha.19`; seeded today/yesterday store → dev light (1440×900), dark (1440×900) and light (1120×720) history `verify` all `ok:true`; packaged `linux-unpacked` verify `ok:true`; `xdotool` keyboard walkthrough log included. AppImage 127,384,749 B; `linux-unpacked` 74 files, `du -sb` 291,261,523 B (file-size sum 291,245,139 B; bundled harness 892,240 B, mcp 2,226,320 B).
- **Windows 11 real machine**: all nine existing preludes re-ranked and passing on the real private desktop (`prelude-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-tasks-parallel-e2e`, `prelude-tasks-polish-e2e` with `VDMCP_HARNESS_MAX_RUNNING=2`, `prelude-task-branches-e2e`, `prelude-state-cap-e2e` with `VDMCP_HARNESS_MAX_RUNNING=1`, `prelude-live-e2e`, `prelude-attach-e2e`), each exit 0 / `ok:true`. Real history flow: `record` (3/3 pass + 2/2 fail with reason) → fresh-process `verify` light → `verify-dark` all `ok:true`; packaged `win-unpacked` history verify `ok:true`, snapshot `version: 26.0.0-alpha.19`.
- **Packaging**: Windows setup 122,518,096 B; `win-unpacked` 77 files / 378,652,818 B (bundled `vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B). Linux AppImage 127,384,749 B; `linux-unpacked` 74 files / 291,261,523 B. Evidence: `docs/evidence/alpha19/README.md`; design + ByeSlop review record: `_devdocs/alpha19-monitor-ui-redesign.md`.

## v26.0 Alpha 18 — 2026-12-24

Task history can be exported as JSON / CSV, and the Streamable HTTP transport now has a real SSE stream for server-initiated messages. Version `26.0.0-alpha.18`.

- **History export (`monitor/electron/task-history.cjs`)**: `buildExport(entries, format, now)` + `exportHistory(file, format, {exportDir, now})` — only `json` / `csv`, exports the whole persisted store newest-first (independent of the active filter), file name `task-history-YYYYMMDD-HHmmss-SSS.<ext>` in local time with `-2`, `-3` collision suffixes, directory created recursively. JSON: `{version:1, exported_at, count, entries}` pretty-printed. CSV: UTF-8 BOM + CRLF + RFC 4180 quoting, columns `recorded_at, recorded_at_ms, day, state, task_id, goal, desktop, executed, total, ms, failed_index, failed_op, failed_error`; legacy entries export `null` failed steps as empty cells. Empty store exports `count:0`; clear never removes exported files.
- **IPC / preload / renderer**: `historyExportDir()` → `VDMCP_MONITOR_EXPORT_DIR` → smoke `<screenshot dir>/exports` → `<userData>/exports`; new trusted IPC `vdmcp:history:export`; `window.vdmcp.history.export(format)`; in the history header, plain-text hairline buttons 「导出 JSON」 / 「导出 CSV」 (`data-action="task-history-export-json"` / `-csv`, disabled while writing), an inline `.task-history-export-note` (filename + count, `title` = path) and snapshot `history_export`; clearing resets the note. Hairline only — no card, pill, badge or toast.
- **SSE on `GET /mcp` (`vdmcp-http`)**: `LineHandler::event_hub() -> Option<EventHub>`; `EventHub` / `EventSink` push raw / JSON / `send_notification` / `send_request` (dropped with `false` when no stream is attached). `GET /mcp` needs `Mcp-Session-Id` (400 missing, 404 unknown) and `Accept` containing `text/event-stream` (406 otherwise); one stream per session (second concurrent GET → 409). Response is `200 text/event-stream` with `: connected`, `event: message` + one `data:` line per payload line, and `: keep-alive` after 15 s idle (`HttpServer::with_heartbeat`); no `Last-Event-ID` replay. `POST` keeps working while the stream is open; `DELETE` drops the handler immediately, detaches the sink and closes the stream (EOF). Client disconnect is detected via peek + timeout, clearing the single-stream flag. `vdmcp-mcp` exposes no hub: its stream is heartbeat-only.
- **Harness notifications (`vdmcp-harness`)**: `Server` owns an `EventHub` (installed into `Harness`, cloned into every `TaskCell`) and pushes `notifications/vdmcp/task` with `{event, task_id, task, step?}` — `started`, `running`, `progress` (with `step: {index, op, ok, error, ms}`, from sync run, background worker and `vd_task_step`), `finished` (with `task.last_run`; emitted before waking waiters so `closed` cannot overtake it), `renamed` (new `task.goal`), `closed` (`task` omitted) — plus `notifications/vdmcp/cap` `{max_running, running_count}` after `vd_task_set_max_running`.
- **Tests**: `monitor/tests/task-history.test.mjs` +4 export cases → `npm test` **28/28**. `cargo test --workspace` **51** green: core 7, harness lib 9 (+ cap-SSE HTTP test), harness parallel 11, vdmcp-http 8 (+ hub push / multi-line / heartbeat / 409 / DELETE test), vdmcp-mcp 10, vdmcp-uia stub 6. New `monitor/scripts/verify-harness-sse.mjs` checks the real binary over HTTP.
- **Linux VM**: release binaries `26.0.0-alpha.18`; `linux-harness-sse.json` `ok:true` (cap event, 409, EOF after DELETE); seeded today/yesterday store → dev and packaged `verify` with export clicks `ok:true`, exported JSON/CSV validated (BOM, CRLF, 13 columns, 2 rows, failure reason), `du -sb` 291,257,219 B / 74 files; AppImage 127,384,743 B.
- **Windows 11 real machine**: dev `state-history-record/verify/verify-dark/clear.*` all `ok:true` (`verify` exports JSON + CSV while the filter shows only B; files validated; clear removes the store but not exports); packaged `packaged-history-record/verify/clear.*` + exports `ok:true`; silent install `installed-history-verify.*` + exports `ok:true`, then uninstalled cleanly (directory removed, 0 residual processes); 9/9 older preludes pass regression; `packaged-win-env.*` `appVersion 26.0.0-alpha.18`; real harness SSE with `--tasks` (`win-harness-sse.json`, `win-packaged-harness-sse.json`) `ok:true`: cap + `started → running → progress ×2 → finished → renamed → closed` (9 SSE frames), 409, EOF after DELETE.
- **Packaging**: Windows setup 122,602,606 B; `win-unpacked` 79 files / 378,817,197 B (bundled `vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B). Linux AppImage 127,384,743 B; `linux-unpacked` 74 files / `du -sb` 291,257,219 B (file-size sum 291,240,835 B; `vdmcp-harness` 892,256 B, `vdmcp-mcp` 2,226,304 B). Evidence: `docs/evidence/alpha18/README.md`; design record: `_devdocs/alpha18-history-export-sse-notifications.md`.

## v26.0 Alpha 17 — 2026-12-24

Task history now shows **why** a run failed and groups entries by day. Version `26.0.0-alpha.17`.

- **Harness `last_run.failed_step.error`**: `FailedStep` in `crates/vdmcp-harness/src/lib.rs` now carries the failing step's error message (`{index, op, error}`), populated identically by the synchronous `vd_task_run` path and the background worker, trimmed and capped at 300 chars. `vd_task_status` / `vd_task_wait` surface it unchanged; the list-row shape is otherwise the same. New assertion in `parallel_tasks.rs::status_list_exposes_last_run_and_failed_step`.
- **Store `task-history.cjs`**: `sanitizeFailedStep` whitelists `error` (trim, max 300 chars, non-strings → `null`). `entryKey` is unchanged (`…|index:op`) so Alpha 16 entries dedupe as the same run; a new exported `mergeFailedStep` backfills `error` onto a re-recorded legacy entry while keeping its `id` and `recorded_at`. Old files with `{index, op}` load as `error: null`.
- **Task console**: failed history rows render a second line `.task-history-error` (plain text, 3rd ink, 2-line clamp, `title` full message). History is grouped by local calendar day — `.task-history-day` headers 今天 / 昨天 / YYYY-MM-DD, newest first (`groupPastByDay`, `dayLabel`). The text filter now also matches `failed_step.error`. `TaskSnapshot.history[]` adds `error` and `day`; no new controls, still hairline rows with no cards / pills / dots.
- **Tests**: `monitor/tests/task-history.test.mjs` +1 case (error trim/cap 300, legacy record → `error:null`, dedupe backfill keeps id + timestamp, non-string rejected) → `npm test` **24/24**. `cargo test --workspace` green (core 7, harness 8 + 11, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6). `prelude-task-history-e2e.js` now also requires `no control shows text` on the failed row, a 今天 day header, one error line, and a text filter on the error message → only history B.
- **Windows 11 real machine**: dev four-process E2E `state-history-record.*` → `state-history-verify.*` → `state-history-verify-dark.*` → `state-history-clear.*` all exit 0 / `ok:true` (B row shows the real error `no control shows text "Alpha16-不存在的控件文本"`, `days:["今天"]`, clear removes the store); packaged `packaged-history-record/verify/clear.*` `ok:true`; silently installed copy `installed-history-verify.*` `ok:true`, then uninstalled cleanly (directory removed, 0 residual processes); `regression-summary.json` 9/9 older preludes pass; `packaged-win-env.*` reports `appVersion 26.0.0-alpha.17`, `packaged:true`.
- **Linux VM**: seeded two-entry store (B today + error, A yesterday) → `linux-history-verify.*` and `packaged-linux-history-verify.*` pass the full read-only `verify` phase with `days:["今天","昨天"]` and the error line.
- **Packaging**: Windows setup 122,568,017 B; `win-unpacked` 79 files / 378,690,405 B (bundled `vdmcp-harness.exe` 807,936 B, `vdmcp-mcp.exe` 2,260,480 B). Linux AppImage 127,335,445 B; `linux-unpacked` 74 files / `du -sb` 291,144,794 B (file-size sum 291,128,410 B; `vdmcp-harness` 826,136 B, `vdmcp-mcp` 2,187,800 B). Evidence: `docs/evidence/alpha17/README.md`; design record: `_devdocs/alpha17-history-failure-reason-day-groups.md`.

## v26.0 Alpha 16 — 2026-12-24

Task history now survives monitor restarts. Version `26.0.0-alpha.16`.

- **Main-process history store `monitor/electron/task-history.cjs`**: finished runs (completed / failed / cancelled) are written to `<userData>/task-history.json` (`{version:1, entries:[...]}`, newest first, capped at 50) with atomic temp-file + rename writes. `VDMCP_MONITOR_HISTORY_FILE` overrides the path; in smoke mode the store defaults to `<screenshot>.history.json` so layout smoke runs never touch the real user history. Entries are sanitised field by field (`id, task_id, goal, desktop, ok, cancelled, executed, total, ms, failed_step, recorded_at`; `failed_step` only for failed, non-cancelled runs) and de-duplicated by their finished-run signature (`desktop|task_id|ms|executed|total|ok|cancelled|failed_step`) — repeated polls / 刷新状态 / reloads never duplicate, a re-recorded run only refreshes its goal and keeps its id + timestamp; a corrupt or missing file reads as an empty list and the next record rebuilds it.
- **Frozen preload bridge + trusted-sender IPC**: `window.vdmcp.history.{list, record, clear}` → `vdmcp:history:list|record|clear`; `clear` removes the store file (idempotent). New types `TaskHistoryEntry`, `TaskHistoryEntryInput`, `TaskHistoryReply`; renderer privileges are unchanged (contextIsolation, sandbox, no Node).
- **Monitor task console**: new collapsible **历史记录** section below the live list (`.task-history-panel`; header toggle `data-action="task-history-toggle"` with count, `data-action="task-history-clear"` 清空). Each read-only row shows goal, `task_id · desktop · MM-DD HH:mm`, and `完成 x/y` / `失败 · 第 N 步 op` (danger) / `已取消 x/y` (muted). History obeys the existing text + state filters (已完成 → ok runs, 失败 → not ok incl. cancelled, 运行中 / 未运行 / 只看运行中 → none). The filter row now also renders when only history exists, and the 「没有匹配的任务」 empty state only when live tasks exist. Finished runs are recorded automatically from `last_run`; closing a running task records a cancelled entry. `TaskSnapshot` adds `history_count`, `history_open`, `history`.
- **Unit tests**: `monitor/tests/task-history.test.mjs` (6 node:test cases: missing store + idempotent clear; newest-first recording, sanitisation, failed_step dropped on ok runs; dedupe keeps id + recorded_at and refreshes goal; new run / new harness session → new entry; cancelled runs + invalid payload rejection; 50-entry cap + corrupt-file recovery) → `npm test` **23/23**. `cargo test --workspace` green (core 7, harness 8 + 11, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6); release binaries report `26.0.0-alpha.16` (no Rust behaviour change).
- **New two-phase E2E `monitor/scripts/prelude-task-history-e2e.js`** (phases `record` / `verify` / `verify-dark` / `clear`, run as separate processes sharing `VDMCP_MONITOR_HISTORY_FILE`): record creates task A (`launch + sleep 700 + scan`) → 完成 3/3 and task B (`launch + expect` missing text) → 失败 · 第 2 步 expect; rows appear newest first; 刷新状态 + extra polling add no duplicates. Fresh-process verify: zero live tasks, both rows restored from disk; 失败 → only B, 已完成 → only A, text filter 历史 A → only A, collapse / expand works. Clear: rows gone, panel gone, `history.list()` empty, store file removed from disk.
- **Windows 11 real machine**: `state-history-record.*` → `state-history-verify.*` (light) → `state-history-verify-dark.*` → `state-history-clear.*` all exit 0 / `ok:true` across four processes (store `%TEMP%\vdmcp-a16-history.json`: 2 entries → removed after clear); packaged `VirtualDesktopMCP.exe` record → verify → clear `ok:true`; silently installed copy (`setup.exe /S /D=…`) verify `ok:true`, uninstalled afterwards (directory removed, no residual processes); `packaged-win-env.*`: `appVersion 26.0.0-alpha.16`, `packaged:true`, bundled `resources\bin`; 9 older preludes pass regression (`regression-summary.json`).
- **Linux VM**: release binaries `26.0.0-alpha.16`; `linux-history-verify.*` (dev, xvfb-run) and `packaged-linux-history-verify.*` (`linux-unpacked` executable) use a seeded two-entry store (the target desktop app is Windows-only) and pass the full read-only `verify` phase through the real preload → IPC → main store → renderer path.
- **Packaging**: Windows setup 122,566,482 B; `win-unpacked` 79 files / 378,675,479 B (bundled `vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe` 2,260,480 B). Linux AppImage 127,331,303 B; `linux-unpacked` 74 files / `du -sb` 291,140,529 B (file-size sum 291,124,145 B; `vdmcp-harness` 824,008 B, `vdmcp-mcp` 2,187,800 B). Evidence: `docs/evidence/alpha16/README.md`; design record: `_devdocs/alpha16-task-history-persistence.md`.

## v26.0 Alpha 15 — 2026-12-24

Task console follow-through: a state filter and a runtime-adjustable harness concurrency cap. Version `26.0.0-alpha.15`.

- **New harness tool `vd_task_set_max_running {max_running}`** (9th tool, `TASK_TOOLS` 8 → 9): changes the concurrency cap of the running session to an integer 1–16 (`{ok: true, previous, max_running, running_count}`), allowed while plans are running — raising the cap immediately lets a queued idle task start, lowering it below the current running count is allowed and only blocks new `vd_task_run` calls until enough finish. Validation: missing / non-integer → `argument \`max_running\` must be an integer`; out of range → `argument \`max_running\` must be between 1 and 16` (tool error, cap unchanged). `vd_task_status {}` always reports the current `max_running` & `running_count`.
- **Monitor task console**: a second filter sub-row carries a native state select `#vdmcp-task-filter-state` (全部状态 / 运行中 / 已完成 / 失败 / 未运行; bucket derived from `running` + `last_run`: running → 运行中, `last_run.ok` → 已完成, `last_run.ok === false` → 失败, no run yet → 未运行), combined with the existing text filter and 「只看运行中」 toggle; and a runtime cap control — `并发上限 [input #vdmcp-max-running 1–16] 应用` (`data-action="task-apply-max"` → `TASK_OPS.setmax` → `vd_task_set_max_running`, Enter also applies). Values that are not integers within 1–16 are rejected locally with 「并发上限必须是 1–16 的整数」 without calling the harness; success updates `maxRunning` / input, logs 「并发上限已设为 N（当前运行中 K）」 and refreshes the list; the input follows `vd_task_status.max_running` unless focused. `TaskSnapshot` adds `filter_state` / `max_draft`.
- **CSS fix found on the real device**: the generic `.input { width: 100% }` stretched the new select across the whole sub-row and pushed 「只看运行中」 and the cap control off-screen with a horizontal scrollbar; `.task-filter-select` now sets `width: auto; max-width: 116px; flex: 0 1 auto`, the sub-row wraps on narrow docks and `.task-cap-group` is `flex: none; margin-left: auto`.
- **Tests**: VM `cargo test --workspace` green (core 7, harness 8 + 11 integration, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6). New `set_max_running_changes_the_cap_at_runtime` (invalid values 0 / 17 / -3 / "2" / 2.5 / null / missing keep the cap; 1/1 rejects B; raise to 2 while A runs → B accepted at 2/2; lower to 1 while 2 run keeps running_count 2 but rejects new runs with `max_running 1`; after both finish the lowered cap applies; 16 accepted). The Alpha 14 `concurrency_cap_rejects_runs_beyond_max_running_and_recovers` test was made timing-robust (t0 sleeps 1.2 s, t1 6 s) because parallel test threads made the old 350 ms sleeps flaky. `npm run build`, `npm test` 17/17.
- **New real-DOM prelude `monitor/scripts/prelude-state-cap-e2e.js`** (run with `VDMCP_HARNESS_MAX_RUNNING=1`): starts A/B/C (C idle) → 「运行中 0/1」; A runs `launch + sleep 3500` → 1/1 at cap, idle B shows 「运行中 1/1 · 已达并发上限」 and 运行计划 disabled; raise the cap through the UI to 2 → status 「运行中 1/2」, B's 运行计划 enabled; B runs `launch + sleep 6000` → 2/2 at cap; state filter while running: 运行中 → 2 (A/B), 未运行 → 1 (C), 已完成 → empty hint, 失败 → empty hint, 全部 → 3; after A/B finish: 已完成 → 2 rows 「完成 4/4」/「完成 3/3」, 未运行 → 1; C runs a failing plan → row 「失败 · 第 2 步 expect」 (`.is-failed`), 失败 → only C, 已完成 → A/B, 已完成 + 只看运行中 → empty hint, toggle back → 2; cap validation "0" and "17" rejected locally with 「并发上限必须是 1–16 的整数」 and cap stays 2; "3" → 应用 → max_running 3; back to "2" → 运行中 0/2; final visual: state = 失败 → only C row, cap input 2.
- **Windows 11 real device**: dev build light (`state-cap-light.*`) and dark (`state-cap-dark.*`) E2E `ok:true`; packaged exe (`packaged-state-cap-light.*`) and silently installed copy (`installed-state-cap-light.*`) `ok:true`; 8 older preludes pass regression (7 base + `prelude-tasks-polish-e2e`, `regression-summary.json`). HTTP E2E (`%TEMP%\vdmcp-a15-e2e.mjs`, 41 checks: 9 tools, `vd_task_set_max_running` validation 0/17/"2" keeping the cap, raise 2→3 while 2 run → status 3/2, lower 3→2 → status 2/2, plus all Alpha 14 checks) passes **41/41** on release binaries (`win-http-live/report.json`), packaged `win-unpacked` binaries (`packaged-http/report.json`) and the installed copy (`installed-http/report.json`).
- **Linux VM**: `cargo test --workspace` green; release binaries report `26.0.0-alpha.15`; `linux-http-smoke.json` and `packaged-linux-http.json` **22/22** each (9 harness tools incl. `vd_task_set_max_running`; invalid 0 / 17 are tool errors `between 1 and 16`; `4 → 6` returns `{ok, previous:4, max_running:6, running_count:0}` and `status {}` shows 6; back to 4 returns `previous:6`; no hosted line on Linux; DELETE 204 → 404; CLI `--version` / `--help` flags; no residual processes); `packaged-linux-env.*`: `packaged:true`, `appVersion 26.0.0-alpha.15`.
- **Packaging**: Windows `VirtualDesktopMCP-26.0.0-alpha.15-win-x64-setup.exe` 122,563,314 B; `win-unpacked` 79 files / 378,659,890 B (bundled `vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe` 2,260,480 B); Linux `VirtualDesktopMCP-26.0.0-alpha.15-linux-x86_64.AppImage` 127,327,360 B; `linux-unpacked` 74 files / `du -sb` 291,126,930 B (file-size sum 291,110,546 B; bundled `vdmcp-harness` 824,024 B, `vdmcp-mcp` 2,187,800 B). `packaged-win-env.*` / `packaged-linux-env.*` `appVersion 26.0.0-alpha.15`. Note: on the real Windows box `electron-builder --win` stalled downloading the Electron zip (same version, flaky TLS through the proxy); re-running with `--config.electronDist=node_modules/electron/dist` (the already-installed Electron 45.8.2) packaged fine. Evidence: `docs/evidence/alpha15/README.md`; design record: `_devdocs/alpha15-state-filter-and-runtime-cap.md`.

## v26.0 Alpha 14 — 2026-12-23

Harness runs itself on a private `lpDesktop` (Windows) and the task console gets its polish pass — rename, filter, inline failed step, concurrency cap. Version `26.0.0-alpha.14`.

- **Harness self-hosts on a private desktop** (`crates/vdmcp-harness/src/host.rs`, Windows): when starting to serve (stdio or HTTP) `vdmcp-harness` creates `WinSta0\vdmcp-harness-<supervisor pid>`, re-launches itself there via `CreateProcessW` + `STARTUPINFOW.lpDesktop` with `STARTF_USESTDHANDLES` (stdin/stdout/stderr made inheritable first — this is how the hosted child stays connected to the control plane), `VDMCP_HARNESS_HOSTED` set in its environment, and stays as a silent supervisor inside a `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` job object that waits for the child and forwards its exit code. Children spawned by the harness (its per-task `vdmcp-mcp` children, their console windows) inherit that desktop. The hosted child reads back its thread desktop (`GetThreadDesktop` + `GetUserObjectInformationW`) and prints `vdmcp-harness <ver> — running on private desktop WinSta0\<name>` to stderr; `--help` / `--version` never host. `--no-private-desktop` / `VDMCP_HARNESS_NO_DESKTOP=1` opt out; creation failure logs a warning and falls back to the current desktop; non-Windows is a no-op. Real-device check: `EnumDesktopsW` lists `vdmcp-harness-<supervisor>`, two harness processes (supervisor → child), killing the supervisor removes both and the desktop.
- **New tool `vd_task_rename {task_id, goal}`** (`TASK_TOOLS` 7 → 8): trims `goal`, requires 1–200 characters, works while a plan runs (only `TaskCell.goal`, now a `Mutex<String>`, changes), returns `{ok, task_id, goal}`; unknown task / empty / too long are tool errors.
- **List rows carry `last_run` with `failed_step`**: `RunSummary.failed_step = {index, op}` (0-based index in the plan) is recorded by both sync and background runs; `vd_task_status` single-task and list rows use the same `last_run` summary `{ok, cancelled, executed, total, ms, failed_step}`. No per-row detail call is needed to show the failed step.
- **Concurrency cap**: `DEFAULT_MAX_RUNNING = 4`, `MAX_RUNNING_LIMIT = 16`, configurable by `--max-running <N>` / `VDMCP_HARNESS_MAX_RUNNING`; `Harness::with_max_running`; `vd_task_run` (background or sync) beyond the cap returns a tool error `concurrency limit reached: N plan(s) already running (max_running M); wait with vd_task_wait or cancel one with vd_task_close before starting another` and leaves the rejected task idle without `last_run`. `vd_task_status {}` adds `max_running` and `running_count`.
- **Monitor task console** (`monitor/src/components/TaskPanel.tsx`, `types.ts`, `styles/app.css`, `electron/main.cjs`): filter row (`#vdmcp-task-filter` matches goal / task_id / desktop, plus a plain 「只看运行中」 toggle, empty state 「没有匹配的任务」); inline rename (lucide `Pencil` button on the row, input + save/cancel, Enter/Esc, 「任务名不能为空」 locally, `rename` → `vd_task_rename` in `TASK_OPS`); row state text now `完成 x/y` / `已取消 x/y` / `失败 · 第 N 步 op` (`is-failed`, `--danger`) while idle with a `last_run`; status line shows `运行中 x/y` and `已达并发上限` (danger), `运行计划` is disabled at the cap with an explanatory title; `TaskSnapshot` adds `max_running / filter / only_running / renaming` and per-task `last_run`.
- **Monitor window robustness** (`monitor/electron/main.cjs`): `backgroundThrottling: false` — Chromium clamps timers of occluded windows to ~1 s, which broke the 300 ms task polling / 1.2 s live cadence and made the E2E's `sleep(120)` take ~1 s; smoke `capturePage()` now retries up to 5 × 350 ms on the transient `UnknownVizError`.
- **Tests**: VM `cargo test --workspace` green (core 7, harness 8 + 10, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6 — 3 new integration tests for cap / rename / list `failed_step`), `npm run build`, `npm test` 17/17. Windows 11 real device: new `monitor/scripts/prelude-tasks-polish-e2e.js` (run with `VDMCP_HARNESS_MAX_RUNNING=2`) passes light / dark / scroll on the dev build, and packaged + silently installed exes; 7 older preludes regress. HTTP E2E (35 checks) passes 35/35 on release binaries, packaged `win-unpacked` binaries and the installed copy (`docs/evidence/alpha14/{win-http-live,packaged-http,installed-http}/report.json`). Linux: `linux-http-smoke.json` and `packaged-linux-http.json` 17/17 each; `packaged-linux-env.*` `appVersion 26.0.0-alpha.14`.
- **Packaging**: Windows `VirtualDesktopMCP-26.0.0-alpha.14-win-x64-setup.exe` 122,477,102 B; `win-unpacked` 76 files / 378,497,753 B (bundled `vdmcp-harness.exe` 797,696 B, `vdmcp-mcp.exe` 2,260,480 B); Linux `VirtualDesktopMCP-26.0.0-alpha.14-linux-x86_64.AppImage` 127,327,328 B; `linux-unpacked` 74 files / `du -sb` 291,118,823 B (bundled `vdmcp-harness` 819,400 B, `vdmcp-mcp` 2,187,800 B). Evidence: `docs/evidence/alpha14/README.md`; design record: `_devdocs/alpha14-private-desktop-and-task-console-polish.md`.

## v26.0 Alpha 13 — 2026-12-23

Monitor parallel task console — the Alpha 12 harness backend (one `vdmcp-mcp` child per task, `vd_task_run {wait:false}`, `vd_task_wait`, cancellable `vd_task_close`) is now wired into the Electron monitor's 「任务」 tab. The Rust crates only bump their version: `vdmcp-mcp` (13 tools), `vdmcp-harness` (7 tools) and their behaviour are unchanged. Version `26.0.0-alpha.13`.

- **Multi-task list** (`monitor/src/components/TaskPanel.tsx`): the task tab keeps all tasks in one list (`.task-list` / `.task-item[data-action="task-select"]`) showing goal, `task_id · desktop · step_count 步` and state; selecting a row targets it. 「开始任务」 is no longer disabled while other tasks exist — it creates and selects a new task. Selected row uses only a 2px accent edge and a tint; running rows read 「运行中 executed/total · current_op」 — no badges, pills or coloured dots.
- **Background run**: 「运行计划」 submits `vd_task_run {wait:false}`; on `accepted:true` it clears the previous `lastRun/lastStep/shot/cursor` and marks the task `running:true, state:"running", executed:0, total:plan.length` immediately (log: 「已提交后台运行」).
- **Live progress**: while any task is running, every `POLL_INTERVAL_MS = 300` it calls `vd_task_status {}` and merges the list; when a task transitions running → idle it fetches that task's `status {task_id}` for `last_run` + the `history` tail, hydrates `lastRun/cursor`, surfaces failures (`计划在第 N 步（op）失败…`) and logs completion / cancellation / failure. Under the status line a `role="progressbar"` + 4px linear track shows the fill and `executed/total · current_op`. `下一步` / `任务截屏` / `运行计划` are disabled while the selected task runs.
- **Per-task cancel-close**: 「取消并关闭」 calls `vd_task_close` (usable while running), removes the row, hydrates the next selected task, and the log distinguishes 「已取消运行并关闭」 (`cancelled_run:true`) from 「已关闭」.
- **Switch / recover**: selecting another task clears per-task run state and hydrates from its `status` detail (`last_run` + `history`); remounting the tab re-reads the list and details. All previous DOM hooks (`#vdmcp-task-goal`, `#vdmcp-task-plan`, `data-action=task-*`, `.task-runline`, `.task-error`, `.task-shot`, `.task-history`) stay intact; `window.__VDMCP_SMOKE__().task` keeps its fields and adds `running/current_op/executed/total/running_count/tasks[]` (`App.tsx` smoke mapping adds the same four task-list fields).
- **Styles** (`monitor/src/styles/app.css`): `.task-list`, `.task-item` (goal/state/meta grid, hairline separators, `:focus-visible` accent outline), `.task-progress-track/.task-progress-fill/.task-progress-text`, on the existing Sails tokens.
- **Smoke hygiene** (`monitor/electron/main.cjs`): the teardown is now `smokeCleanup()` and runs on both success and failure, so an aborted prelude no longer leaves a `vdmcp-target.exe` inside a task desktop (one leftover from an aborted run was killed by PID on the real device).
- **Tests**: VM `cargo test --workspace` green (core 7, harness 8 + 7, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6), `npm run build`, `npm test` 17/17. New real-DOM E2E `monitor/scripts/prelude-tasks-parallel-e2e.js`: two tasks A/B running side by side (`running_count 2`, `0/6@launch`), both finish 6/6, each task screenshot 480×320, task D (`sleep 8000`) cancelled via 「取消并关闭」 (93 ms / 98 ms), final visual task C at `1/2 · sleep` (50 % bar). Windows 11 real device: light + dark `ok:true`, 6/6 older preludes regress, packaged exe and silently installed exe both pass the parallel task console E2E, `packaged-win-env.*` reports `appVersion 26.0.0-alpha.13`. VM Linux: release + `dist:linux` (bundled binaries report alpha.13 — build Rust release before `npm run dist:*`), `linux-http-smoke.json` 13/13, `packaged-linux-http.json` 13/13, `packaged-linux-env.*` `packaged:true`, `appVersion 26.0.0-alpha.13`.
- **Packaging**: Windows `VirtualDesktopMCP-26.0.0-alpha.13-win-x64-setup.exe` 122,462,958 B; `win-unpacked` 76 files / 378,447,014 B; Linux `VirtualDesktopMCP-26.0.0-alpha.13-linux-x86_64.AppImage` 127,315,100 B; `linux-unpacked` 74 files / `du -sb` 291,095,030 B. Evidence: `docs/evidence/alpha13/README.md`; design record: `_devdocs/alpha13-parallel-task-console.md`.

## v26.0 Alpha 12 — 2026-12-23

Parallel harness tasks — one `vdmcp-mcp` child per task, background plan runs
and `vd_task_wait`. The harness no longer funnels every task through a single
shared control pipe: `vd_task_start` lazily spawns a dedicated `vdmcp-mcp`
child for the task, and `vd_task_run {wait:false}` returns immediately while
the plan runs on a worker, polled with `vd_task_wait` (or `vd_task_status`).
`TASK_TOOLS` grows 6 → 7; `vdmcp-mcp` (13 tools) and the monitor UI are
unchanged. Version `26.0.0-alpha.12`.

- **One child per task** (`crates/vdmcp-harness/src/lib.rs`): `Harness` no
  longer owns a shared `McpClient`; it holds `tasks: Vec<Arc<TaskCell>>`, and
  `TaskCell` keeps `TaskCtx { client: McpClient, task: Task }` in a slot plus
  a `done` condvar, a `cancel: AtomicBool` and a read snapshot `TaskView`
  (`desktop`, `state`, `pid`, `window`, `shots`, `step/ok/failed_count`,
  `last_error`, `history`, `running`, `current_op`, `executed`, `total`,
  `last_run`). `vd_task_start` → `spawn_inner()` spawns and initializes the
  child (checks `serverInfo.name == "vdmcp-mcp"`) and runs `vd_open` on it;
  `vd_task_status {}` still starts nothing.
- **`vd_task_run` gains `wait`** (default `true`, backward compatible):
  `wait:false` returns `{ok:true, accepted:true, running:true, state:"running",
  executed:0, total, desktop, wait_tool:"vd_task_wait"}` and runs the plan on
  a background thread (`run_plan_in_background`), refreshing the snapshot
  after every step (`state:"running"`, non-empty `current_op` while a step is
  in flight) and storing `last_run` (`RunSummary {ok, cancelled, executed,
  total, steps, ms}`) when done — sync runs record `last_run` too.
- **New tool `vd_task_wait {task_id, timeout_ms?}`**: default timeout 30 s
  (`MAX_WAIT_TIMEOUT_MS = 86_400_000`, `0` = poll once). On timeout returns
  `isError:false, {ok:false, timed_out:true, running:true, state:"running",
  current_op, executed, total, desktop, timeout_ms}`; on completion
  `{ok: run.ok, task_id, timed_out:false, running:false, ran:true, cancelled,
  executed, total, steps, desktop, pid, window, state, ms}` (`isError =
  !run.ok`). Idle task that never ran a plan: `{ok:true, ran:false,
  timed_out:false, running:false, desktop, pid, window, state}`; idle task
  with a previous run returns that summary (including a sync `vd_task_run`).
  Unknown task / bad `timeout_ms` are tool errors.
- **Concurrency guard**: while a plan runs in the background, `vd_task_step`,
  `vd_task_run` and `vd_task_screenshot` return a tool error (`task <id> is
  running a plan in the background; wait for it with vd_task_wait or cancel
  it with vd_task_close`); `vd_task_status` is a non-blocking snapshot.
- **Cancel and cleanup**: `exec_step` takes `cancel: Option<&AtomicBool>`;
  `sleep` is sliced at 25 ms (`sleep_cancellable`, returns `(slept_ms,
  interrupted)`; the step stays ok with `{slept_ms, cancelled}`). The worker
  checks the flag before/after each step and at the end (`cancelled:true`,
  `all_ok:false`). `vd_task_close` cancels a running plan → `wait_idle(None)`
  → `vd_close_desktop {kill_processes:true}` on that task's own child →
  removes the task → drops the client (kill + wait child); its result gains
  `cancelled_run: bool`, and a failed close restores the ctx. `Harness::drop`
  (stdio EOF / HTTP `DELETE`) cancels and waits for all tasks, closes every
  still-open desktop, then drops each child.
- **Status**: a single task now reports `running`, `current_op`, `executed`,
  `total`, `last_run` and `history`; the task list item (`tasks[]`) adds
  `running`, `current_op`, `executed`, `total` (so progress is visible while
  a plan is in flight). After a run ends, `executed/total/current_op` reset —
  read the final numbers from `last_run`.
- **Monitor**: `TASK_OPS` whitelist adds `run.wait` and `wait` → `vd_task_wait`
  (`task_id`, `timeout_ms`, 240 s → 120 s client timeout); `types.ts`
  `TaskInfo`/`TaskStatusResult` gain the optional progress fields and
  `TaskRunResult` gains `accepted?`/`running?`. No UI changes.
- **Verification.**
  - VM (Linux): `cargo test --workspace` green — core 7, harness 8 unit + 7
    integration (new `crates/vdmcp-harness/tests/parallel_tasks.rs`,
    `#![cfg(unix)]`, python3 fake inner MCP server, per-task desktop names
    embedding its PID; a global `FORK_LOCK` serializes script writes and
    `vd_task_start` to avoid `ETXTBSY`), `vdmcp-http` 7, `vdmcp-mcp` 10,
    `vdmcp-uia` stub 6; `npm run build` + `npm test` 17/17; release binaries
    `26.0.0-alpha.12`; live HTTP smoke (`docs/evidence/alpha12/
    linux-http-smoke.json`, 13 checks: 13 mcp tools, 7 harness tools incl.
    `vd_task_wait`, `DELETE` 204/404, no residual processes); Linux AppImage
    rebuilt (127,315,066 B, `linux-unpacked` 291,088,177 B / 74 files),
    packaged-binary HTTP smoke (`packaged-linux-http.json`, 13/13) and
    packaged monitor env probe (`packaged-linux-env.*`, `packaged: true`,
    `appVersion 26.0.0-alpha.12`).
  - Windows 11 real device: MSVC debug (1 min 19 s) + release (2 min 46 s);
    `cargo test -p vdmcp-harness -p vdmcp-core -p vdmcp-http` all pass
    (unix-only integration skipped); real-device HTTP parallel E2E
    (`docs/evidence/alpha12/win-http-live/report.json`, **34/34 checks**):
    two tasks each spawn their own child (PIDs 24072 / 28800, desktops
    `vdmcp-24072-0` / `vdmcp-28800-0`), `wait:false` returns in 17 ms / 46 ms,
    both report `running` + `current_op:"launch"` simultaneously, busy
    rejections, `wait` timeout with progress, each 6-step plan 6/6 ok
    (2375 ms / 2244 ms, overlapping), two 4321 B screenshots, sync
    `vd_task_step`/`vd_task_run` compatibility, `vd_task_close` cancels a
    30 s sleep task (`cancelled_run:true`, 36 ms) and kills only its child,
    `DELETE` with a running task returns 204 (84 ms) and kills its child, no
    residual processes. Packaged `win-unpacked` binaries (`packaged-http/`)
    and silently installed copy (`installed-http/`, NSIS `/S`, uninstalled
    afterwards) both pass 34/34; `VirtualDesktopMCP-26.0.0-alpha.12-win-x64-
    setup.exe` 122,461,292 B, `win-unpacked` 378,440,173 B / 76 files;
    packaged monitor env probe `appVersion 26.0.0-alpha.12`, `packaged:true`.
  - Design record: `_devdocs/alpha12-parallel-tasks.md`; evidence README:
    `docs/evidence/alpha12/README.md`.

## v26.0 Alpha 11 — 2026-12-23

Streamable HTTP for the built-in harness — `vdmcp-harness` can now be reached
over the same JSON-RPC 2.0 Streamable HTTP transport as `vdmcp-mcp`, on its
own port (`7332/mcp`). The transport moved into a shared workspace crate
`vdmcp-http`, so both binaries use one implementation. Tool set, protocol
semantics and the stdio defaults are unchanged; version
`26.0.0-alpha.11`.

- **Shared transport crate `vdmcp-http`** (`crates/vdmcp-http`): `LineHandler`
  trait (`rpc_line`) + generic `HttpServer<F, T>` (`bind(addr, token, realm,
  factory)`, `local_addr`, `run`) + `serve(name, version, addr, token,
  factory)`; one handler per `initialize` session, created by the factory;
  default addresses stay per-binary (`vdmcp-mcp` 7331, `vdmcp-harness` 7332).
  Same rules as before: `/mcp` only (query ignored), `Mcp-Session-Id` (32 hex,
  128-bit via salted `RandomState`), `202` for notifications, `DELETE` → `204`,
  `405` for `GET`, loopback-only `Origin` (`403` otherwise), optional
  `Authorization: Bearer` (`401` + `WWW-Authenticate: Bearer realm="<name>"`),
  16 KB headers / 4 MB body, `MCP-Protocol-Version` checked against
  `2025-06-18` / `2025-03-26` / `2024-11-05`. No new external dependencies
  (only `serde_json`).
- **`vdmcp-mcp`** (`crates/vdmcp-mcp/src/http.rs`): now a thin adapter —
  `impl LineHandler for Server`, `serve(addr, token)` forwarding to the shared
  crate with realm `vdmcp-mcp`, and re-exports keeping the
  `vdmcp_mcp::http::*` API. Behaviour unchanged; the 5 transport tests moved
  to `vdmcp-http` (stub handler) plus new `session_handler_is_dropped_on_delete`
  and `loopback_addr_classification`; `vdmcp-mcp` keeps one real-socket
  integration test (`initialize` → `tools/list` 13 → `vd_status` → `DELETE` →
  `404`).
- **`vdmcp-harness --http`** (`crates/vdmcp-harness/src/{main,lib}.rs`):
  `--http [ADDR]` / `--http=<addr>` (default `127.0.0.1:7332`, env
  `VDMCP_HARNESS_HTTP_ADDR`), `--token <T>` / `--token=<T>` (fallback
  `VDMCP_HARNESS_HTTP_TOKEN` → `VDMCP_HTTP_TOKEN`), `--stdio` (back to the
  default), `--server <path>` honored by both transports. Non-loopback bind
  without a token refuses to start (exit 2). Every HTTP session gets its own
  `Harness` (`Server::new(Harness::new(server_path))`) — its own task table
  and its own lazily spawned `vdmcp-mcp` child; `vd_task_status {}` still
  answers without spawning. `DELETE /mcp` drops the session: `Harness::drop`
  calls `vd_close_desktop` for still-open tasks, then `McpClient::drop` kills
  the child. Startup line: `vdmcp-harness <version> — Streamable HTTP
  listening on http://ADDR/mcp (POST JSON-RPC 2.0; Ctrl-C to stop)`. New
  real-socket test `http_transport_serves_task_tools_and_ends_sessions`.
- **Verification.**
  - VM (Linux): `cargo test --workspace` all green — core 7, harness 8 (7 +
    HTTP 1), `vdmcp-http` 7, `vdmcp-mcp` 10 (9 + HTTP 1), `vdmcp-uia` stub 6;
    `npm run build` + `npm test` 17/17; release `vdmcp-mcp` / `vdmcp-harness`
    (10.8 s) both `--version` `26.0.0-alpha.11`; two live processes on
    7331/7332 (`docs/evidence/alpha11/linux-http-smoke.json`): mcp session →
    13 tools, notification 202, `DELETE` 204, reuse 404; harness session →
    `serverInfo.name=vdmcp-harness`, 6 `vd_task_*`, `vd_task_status {}` →
    `{ok:true,tasks:[]}`, missing session header 400, `DELETE` 204, reuse 404;
    `vdmcp-harness --http 0.0.0.0:7399` without a token refuses (exit 2).
  - Windows 11 (10.0.28020, 125% scaling): MSVC debug (12.0 s) and release
    workspace (1 min 53 s) builds; `cargo test -p vdmcp-http -p vdmcp-harness
    -p vdmcp-core` — 7 / 8 / 7 pass; real-device HTTP E2E
    (`docs/evidence/alpha11/win-http-live/e2e-report.json`, 20/20 checks):
    `vdmcp-harness.exe --http 127.0.0.1:7332 --server target\debug\vdmcp-mcp.exe`
    next to `vdmcp-mcp.exe --http 127.0.0.1:7331`; harness handshake, 6
    `vd_task_*`, empty status list, `vd_task_start` (lazy inner `vdmcp-mcp`
    child, private desktop `vdmcp-<pid>-0`), `vd_task_run` 6-step plan
    (`launch` target → `windows` → `find Increment` → `act invoke` →
    `expect text "Count: 1"` → `screenshot`) 6/6 ok, status `open` /
    `step_count 6` / `failed_count 0`, `vd_task_close` ok, missing session 400,
    unknown session 404, `DELETE` 204 then reuse 404 with the inner
    `vdmcp-mcp.exe` child gone, second instance with `--token` enforcing
    Bearer (`401` + `realm="vdmcp-harness"` without / wrong token, `200` with
    token, `400` with token but no session header, `204` on `DELETE`), foreign
    `Origin` 403, no residual `vdmcp-*` processes; task screenshot
    `task-1-1.png` (4321 B, 480×320) shows `Count: 1`.
  - Packaging: `VirtualDesktopMCP-26.0.0-alpha.11-win-x64-setup.exe`
    (122,443,449 B; `win-unpacked` 360.8 MB / 76 files);
    Linux AppImage `VirtualDesktopMCP-26.0.0-alpha.11-linux-x86_64.AppImage`
    (127,290,260 B). Packaged `win-unpacked` env probe: `packaged: true`, `appVersion: 26.0.0-alpha.11`, `serverPath` / `harnessPath` pointing at `win-unpacked\resources\bin\vdmcp-{mcp,harness}.exe`; the bundled `resources\bin\vdmcp-{mcp,harness}.exe` pass an 8-check HTTP E2E on a real private desktop (`packaged-http/`); silent NSIS install into an isolated directory → installed `resources\bin` binaries pass the same HTTP E2E (`installed-http/`); silent uninstall exits 0, removes the directory and leaves no processes. Linux: `linux-unpacked` env probe under xvfb (`packaged: true`, `appVersion: 26.0.0-alpha.11`) and the packaged binaries pass a two-port HTTP smoke (`packaged-linux-http.json`).

## v26.0 Alpha 10 — 2026-12-21

Live refresh, custom-named desktops and cleaner window lists — the monitor now
polls the selected desktop on its own, desktops opened with a custom
`vdmcp-<name>` can be attached across sessions, and Windows IME /
input-indicator helper windows no longer show up as app windows. Tool set and
protocol semantics are unchanged; version `26.0.0-alpha.10`.

- **Live refresh in the monitor** (`monitor/src/App.tsx`,
  `components/Dock.tsx`, `styles/app.css`):
  - `live` state, default **on**, persisted in `localStorage`
    (`vdmcp-monitor-live` = `"1"` / `"0"`); interval 1200 ms
    (`LIVE_INTERVAL_MS`).
  - Poll effect: skips while `busy`, no desktop or no window; each tick reads
    `windows`, reorders the stage tabs, falls back to the largest window (and
    clears `shot` / `controls` / `find` / `lastAct` / `query`) when the current
    hwnd disappeared, then captures that window and bumps `shot_seq`.
  - `capture(h, quiet, holdBusy)` — `handleAct` / `handleInput` hold `busy`
    until scan / capture / status refresh finish, so polling yields to actions
    and a failed action releases `busy` early.
  - Dock tool strip gains a plain-text `实时` toggle (`data-action="toggle-live"`,
    `aria-pressed`, active `color: var(--accent)`); command palette gains
    「关闭/开启实时刷帧」 (Lucide `activity`). No badges, pills or coloured dots.
  - Smoke snapshot gains `live`.
  - New real-DOM E2E `monitor/scripts/prelude-live-e2e.js`: live on → new
    desktop → launch target → drawer closed → `shot_seq` advances with no click
    → toggle off freezes `shot_seq` for 2.8 s → toggle on resumes → scan →
    pick Increment → find → invoke (`界面已变化`) → one more poll frame after
    the action.
- **Custom-named desktops attachable** (`vdmcp-core`, `vdmcp-mcp`,
  `vdmcp-harness`): `is_vdmcp_desktop_name` relaxed from
  `vdmcp-<digits>-<digits>` to `vdmcp-` + 1–48 chars `[A-Za-z0-9._-]`
  (`VDMCP_DESKTOP_SUFFIX_MAX`), case-sensitive prefix; `vd_open {name}` and
  `vd_attach {desktop}` share the validator (`invalid desktop name …` /
  `vdmcp-<name>` wording in tool descriptions and errors). Core tests 6 → 7,
  MCP tests 13 → 14 (new name sets accepted/rejected); harness description
  synced.
- **Helper-window filter** (`vdmcp-core` `lib.rs` / `win.rs`):
  `is_system_helper_window_class` matches `IME`, `MSCTFIME UI`,
  `UAC_InputIndicatorOverlayWnd`, `UAC Input Indicator`,
  `Touch Tooltip Window` (case-insensitive); `window_info()` reads the class
  with `GetClassNameW` and skips matches. On Windows 11 a target with an Edit
  control on a private desktop used to surface two extra 50×50 untitled
  `WS_VISIBLE` windows (input indicator) — `vd_windows` now reports
  `windows: 1` instead of 3. New test `system_helper_classes_are_filtered`.
- **Verification**: VM — `cargo test --workspace` (core 7, harness 7, mcp 14),
  `npm run build`, `npm test` 17/17, Linux release build, AppImage
  `VirtualDesktopMCP-26.0.0-alpha.10-linux-x86_64.AppImage` (127,237,142 B)
  and `linux-unpacked` (278 MB) smoke under `xvfb-run` (`packaged: true`,
  `resources/bin` paths). Windows 11 (MSVC) — debug / release builds,
  `prelude-live-e2e.js` light ×3 and dark ×1 all `ok: true` (`windows: 1`,
  `shot_seq` 7/8), regressions `prelude-e2e.js`, `prelude-palette-e2e.js`,
  `prelude-task-e2e.js`, `prelude-attach-e2e.js` all `ok: true`; NSIS
  `VirtualDesktopMCP-26.0.0-alpha.10-win-x64-setup.exe` (122,411,205 B;
  `win-unpacked` 360.7 MB / 76 files), env probe (`packaged: true`,
  `appVersion: 26.0.0-alpha.10`), packaged-exe live E2E light + dark, silent
  install → installed-exe live E2E → silent uninstall (directory and
  shortcuts removed). Evidence: `docs/evidence/alpha10/`; design record:
  `_devdocs/alpha10-live-refresh.md`.

## v26.0 Alpha 9 — 2026-12-21

Distribution and transport — the monitor is now a packaged desktop app with
the Rust binaries bundled inside, and `vdmcp-mcp` can serve MCP over Streamable
HTTP in addition to stdio. Tool set, protocol semantics and monitor UI are
unchanged; version `26.0.0-alpha.9`.

- **App icon** (`monitor/scripts/make-icon.py`, `npm run icon`): white rounded
  tile + Lucide `monitor` glyph (`#111111`, stroke 2, round caps/joins), drawn
  at 4× supersampling from `GLYPH_SCALE = 24.75`. Outputs `monitor/build/icon.svg`,
  `icon.png` (1024), `icon.ico` (16–256) and `monitor/electron/icon.png` (256,
  runtime window icon). `.gitignore` keeps the build PNGs and ignores
  `monitor/release/`.
- **electron-builder** (`monitor/package.json`, 26.18.0 pinned):
  - `pack` / `dist` / `dist:win` / `dist:linux` / `dist:mac` scripts;
    `react`/`react-dom`/`lucide-react` moved to `devDependencies` (Vite bundles
    them; `dependencies` is empty, no `node_modules` in the asar).
  - `files: dist/**, electron/**, package.json`;
    `extraResources: ../target/release → resources/bin` filtered to
    `vdmcp-mcp(.exe)` and `vdmcp-harness(.exe)`.
  - Windows: NSIS x64, `oneClick: false`, `perMachine: false`, choosable
    install directory, desktop shortcut, `artifactName
    VirtualDesktopMCP-${version}-win-${arch}-setup.${ext}`, `icon.ico`.
  - Linux: AppImage, `executableName: virtualdesktopmcp`, `desktopName` +
    `syncDesktopName`, category Utility, `icon.png`, `artifactName
    VirtualDesktopMCP-${version}-linux-${arch}.${ext}`.
  - macOS: dmg config ready (not verified on hardware). `repository` /
    `homepage` added (required for update-info generation).
- **Runtime resolution** (`monitor/electron/main.cjs`, `mcp-client.cjs`):
  `resourcesDir = app.isPackaged ? process.resourcesPath : null`;
  `findBinary` order is env override → `<resources>/bin/<exe>` →
  `<resources>/<exe>` → repo `target/release` → `target/debug`. `vdmcp:env`
  gains `packaged` and `resourcesDir`. Window gets the runtime icon.
  `npm test` 15 → 17 (packaged resource precedence, harness in resources);
  one timing assertion relaxed 150 ms → 600 ms for Windows jitter.
- **Streamable HTTP transport for `vdmcp-mcp`** (`crates/vdmcp-mcp/src/http.rs`,
  `main.rs`; std threads + `TcpListener`, no new crate dependencies):
  - `--http [ADDR]` / `--http=<addr>` (default `127.0.0.1:7331`, env
    `VDMCP_HTTP_ADDR`), `--token <T>` / `VDMCP_HTTP_TOKEN`, `--stdio`
    (default), `--help`, `--version`. Non-loopback address without a token
    refuses to start (exit 2).
  - Endpoint `/mcp`: POST JSON-RPC with `application/json` responses;
    `initialize` issues a 32-hex `Mcp-Session-Id`; notifications/client
    responses → 202 empty body; missing session header → 400; unknown or
    terminated session → 404; `DELETE` terminates (204); `GET`/others → 405
    with `Allow: POST, DELETE`.
  - Guards: `Origin` limited to local hosts (403 otherwise), optional Bearer
    token (401 + `WWW-Authenticate`), `MCP-Protocol-Version` allow-list
    (`2025-06-18`, `2025-03-26`, `2024-11-05`), 16 KB / 100 request headers,
    4 MB body (413), no chunked bodies (501), 20 s IO timeout, `-32700` /
    `-32600` JSON-RPC error bodies, per-session `Mutex<Server>`, responses
    `Connection: close` + `Cache-Control: no-store`.
  - Five real-socket tests in `http.rs`; `vdmcp-mcp` tests 8 → 13.
  - `vdmcp-harness` is unchanged (still stdio).
- **Verification**: VM — `cargo test --workspace`, `npm run build`, `npm test`
  17/17, Linux release build, `electron-builder --linux dir` (linux-unpacked
  278 MB) and AppImage (127,237,118 B), both started under xvfb with
  `packaged: true` and `serverPath` under `resources/bin`. Windows 11 — MSVC
  debug build 30 s, release build 2 min 25 s (`vdmcp-mcp.exe` 2,248,192 B,
  `vdmcp-harness.exe` 574,464 B), curl walk through real `--http`, NSIS build
  (`VirtualDesktopMCP-26.0.0-alpha.9-win-x64-setup.exe`, 122,409,374 B;
  `win-unpacked` 360.7 MB), packaged-exe E2E (light main flow and dark palette
  flow via the real DOM), and silent NSIS install → run installed exe E2E →
  silent uninstall (directory and shortcuts removed). Evidence:
  `docs/evidence/alpha9/`; design record: `_devdocs/alpha9-distribution.md`.

## v26.0 Alpha 8 — 2026-12-21

Studio monitor redesign — the Electron shell is rebuilt around one calm
surface: a narrow sidebar, a full-width stage, a bottom dock, an on-demand
actions drawer and a `Ctrl K` command palette. No new backend behaviour; the
Rust crates only bump their version to `26.0.0-alpha.8`.

- New shell (`monitor/src/App.tsx`, `Sidebar.tsx`, `WindowStage.tsx`,
  `Dock.tsx`, `Inspector.tsx`, `CommandPalette.tsx`, `TaskPanel.tsx`,
  `styles/tokens.css`, `styles/app.css`):
  - **Sidebar (232 px)** replaces `TopBar` + `DesktopRail`: brand + `监视台 · <version>`,
    private desktops (create `＋`, hover close/detach), a **任务桌面** group of
    unattached Harness task desktops with 附着 (`vd_attach`), and a footer with
    the connection state, a "仅隔离输入与可见性，非安全沙箱" note, refresh and
    theme buttons.
  - **Stage** is full width: eyebrow with desktop name and attach state, serif
    window title, plain-text window tabs (largest first, untitled helper
    windows filtered, shown only when >1), `Ctrl K` and 操作 buttons, and the
    `PrintWindow` capture in a single flat well (no dot grid, no floating
    badges). Error / unsupported-platform banners moved under the stage head.
  - **Dock**: one bottom panel with 控件 / 活动 / 任务 plain-text tabs (counts
    as small muted numerals, states as plain text, only errors carry an icon);
    capture + scan icon buttons and `宽×高 · 时间` live in its right tool strip.
  - **Actions drawer** (`Inspector`): closed by default; opens from 操作, from
    `Ctrl K` or by clicking a control row (prefills the query and focuses 查找).
    Same three sections (查找与操作 / 原始输入 / 启动程序); `Esc` or the close
    button dismisses it.
  - **Command palette** (`CommandPalette.tsx`): `Ctrl K` / `⌘ K` toggles a
    token-filtered list of actions, panels, private desktops and unattached
    task desktops; `↑`/`↓` select, `Enter` runs, `Esc` closes (handled globally
    in `App.tsx`).
  - **TaskPanel**: same `vd_task_*` logic and text assertions; status is a plain
    two-line meta (no chips/capsules).
- Design tokens: one warm-grey neutral scale, `--side`, `--tint-hover`,
  `--tint-active`, `--well`, `--scrim`, single accent (`#3557d4` light /
  `#8fa4ff` dark) reserved for presence/focus; serif display + sans body +
  mono data kept.
- E2E: new `monitor/scripts/prelude-palette-e2e.js` (palette + drawer focus +
  takeover); `prelude-e2e.js` and `prelude-attach-e2e.js` updated for the new
  DOM; `prelude-task-e2e.js` / `prelude-task-branches-e2e.js` pass unchanged.
- Verification: `npm run build`, `npm test` (15/15), `cargo build --workspace`
  (Windows, MSVC toolchain) `26.0.0-alpha.8`; Windows 11 real-machine E2E —
  `main-light/dark`, `attach-light/dark`, `palette-light/dark`,
  `task-light/dark`, `task-branches-light` all pass; `desktop mcp-smoke` PASS,
  `desktop harness-smoke` PASS. Evidence in `docs/evidence/alpha8/`.

## v26.0 Alpha 7 — 2026-12-21

Cross-session attach — the Electron monitor can now join a Harness task desktop
from its own `vdmcp-mcp` session, preview it on the centre stage and take over
manually. Version `26.0.0-alpha.7`.

- `vdmcp-core`: new `Desktop::open(name)` (`OpenDesktopW`, `DESKTOP_ALL_ACCESS`,
  verified through `GetUserObjectInformationW`); new pure
  `is_vdmcp_desktop_name` (`vdmcp-<digits>-<digits>` only); new
  `Desktop::visible_windows()` / `is_visible_window` (visible, non-zero area)
  so hidden zero-size helper windows (tooltips, IME/TSF, hook message windows)
  no longer show up in `vd_windows`, `vd_status` or the monitor. Stub updated.
- `vdmcp-mcp`: new tool `vd_attach {desktop}` (13 tools now). It refuses any
  name outside the `vdmcp-<digits>-<digits>` scheme, refuses a desktop already
  managed by the session, opens the existing desktop, verifies the name read
  back from the handle and lists its visible windows. `ManagedDesktop` gains
  `attached`; `vd_status` / `vd_list` report it. `vd_close_desktop` on an
  attached desktop only detaches: it kills only processes this session launched
  on it and drops the handle, leaving the desktop and the harness processes
  untouched (return payload: `attached`, `detached`, `killed`). `vd_windows`
  lists visible windows; `resolve_window` still validates against every
  window of the managed desktop. Instructions updated.
- `monitor/electron/main.cjs`: whitelist op `attach` → `vd_attach`
  (`keys: ["desktop"]`).
- Monitor renderer: `DesktopRail` gains a **任务桌面 · Harness** group from
  `vd_task_status {}` (open tasks whose desktop is not attached yet, each with
  an `attach-task` button), an `附着` badge / `Harness` owner / unplug button
  for attached desktops; `App.tsx` fetches tasks on connect, refresh, after a
  task starts and after a task closes, `handleAttachTask` attaches, switches to
  the Controls tab, refreshes status and selects the desktop;
  `handleTaskClosed` detaches automatically when the closed task's desktop was
  attached (switching to the next desktop if it was selected); windows are
  ordered largest-first so the main app window leads the stage tabs;
  `TaskPanel` re-hydrates from the harness on mount (switching dock tabs no
  longer blanks the console) and emits `onTasksChanged` / `onTaskClosed`;
  smoke snapshot gains `attached` and `tasks`. Styles for the rail task group
  and the `附着` tag use the existing Sails tokens.
- Fix found by the first real-machine run (`4ed8398`): `vd_windows` on a task
  desktop returned 9 windows (`Tooltip`, IME/TSF helpers, …); the monitor
  auto-selected the first (an invisible tooltip) and `PrintWindow` failed, so
  the stage stayed empty. `vd_windows` / `vd_status` now use
  `visible_windows()`; the desktop has one visible window and the stage shows
  it. Tests: `vdmcp-core` 6 (new `vdmcp_desktop_names`, `visible_window_filter`),
  `vdmcp-mcp` 8 (new `attach_rejects_names_outside_the_vdmcp_scheme`,
  `attach_accepts_scheme_names_and_fails_cleanly_when_missing`), `vdmcp-uia` 7,
  `vdmcp-harness` 7, `vdmcpd` 6; `npm test` 15; `cargo check --target
  x86_64-pc-windows-msvc` clean.
- Smoke: new `monitor/scripts/prelude-attach-e2e.js` (real DOM clicks only):
  任务 tab → goal + 6-step plan → 开始任务 → 运行计划 `6/6 ok` → rail lists
  the task desktop → 附着 (`vd_attach` from the monitor's own session) →
  `selected_desktop = vdmcp-…`, `attached` contains it, `windows = 3`,
  `shot = 480×320` → monitor session 扫描 → pick `Increment` → 查找 (100) →
  调用 Invoke → `invoke · 界面已变化`, stage `Count: 2`, `shot_seq 1 → 2`.
- Evidence: `docs/evidence/alpha7/live-attach-{light,dark}.{png,json}` from
  Windows 11 (Electron 45.8.2; light task desktop `vdmcp-25220-0`, dark
  `vdmcp-36956-0`), no residual `electron` / `vdmcp*` processes.
  Regressions on the same machine: `desktop mcp-smoke` PASS, `desktop
  harness-smoke` PASS, Alpha 6 `prelude-task-branches-e2e.js` (light) PASS.

## v26.0 Alpha 6 — 2026-12-21

Monitor task console — the Electron monitor now drives the built-in harness
(`vdmcp-harness`) through `vd_task_*`.

- `monitor/electron/mcp-client.cjs`: `McpStdioClient` gains `expectedServer`
  (handshake checks `serverInfo.name`, so the monitor never mistakes a plain
  `vdmcp-mcp` child for the harness), `label` (diagnostic text) and `env`
  (child environment overrides); `clientVersion` → `26.0.0-alpha.6`. New
  `resolveHarnessPath` — `$VDMCP_HARNESS_SERVER` → `target/release` →
  `target/debug`. The default `serverInfo.name` check stays `vdmcp-mcp`.
- `monitor/electron/main.cjs`: second, lazily spawned `McpStdioClient` for
  `vdmcp-harness`, started with `--server <resolved vdmcp-mcp>` so both MCP
  servers use the same binaries; new validated IPC channel `vdmcp:task` with
  a 6-op whitelist (`start/run/step/status/screenshot/close` →
  `vd_task_start/...`), per-op argument keys filtered, `run` timeout 240 s,
  others 30–120 s. `vdmcp:env` now reports `harnessPath`. `stopClients()` on
  `before-quit`. Smoke cleanup first closes every open task through the
  harness (`vd_task_status` → `vd_task_close`), then falls back to the
  monitor's own `vd_status` / `vd_close_desktop`.
- `monitor/electron/preload.cjs`: frozen bridge gains `task(op, args)` →
  `vdmcp:task`.
- Renderer: new **任务 (Task)** tab in the dock (`TaskPanel.tsx`, Lucide
  `ListChecks`) — goal + JSON step plan, 开始任务 / 运行计划 / 下一步 /
  刷新状态 / 任务截屏 / 关闭任务, status chips (task id, state, desktop,
  step counts, window, pid), run verdict line, inline task screenshot with
  saved path, step history table. Harness `isError` JSON payloads are parsed
  into a step-failure view (“卡在第 N 步”). Task events are pushed to the
  shared Activity log. `getTaskSnapshot()` exposes state to the smoke hook.
- Styles: task console block appended to `src/styles/app.css` (same Sails
  tokens; accent reserved for the primary action and live state).
- Tests: 15 cases (was 13) — `resolveHarnessPath` lookup/isolation of
  `$VDMCP_HARNESS_SERVER`; second identity handshake with
  `serverInfo.name = vdmcp-harness`, rejection of a mismatching identity with
  child cleanup, and explicit `expectedServer` mismatch error. `npm run
  build` + `npm test` pass on Linux and Windows 11; `cargo build --workspace`
  passes.
- Smoke: new `monitor/scripts/prelude-task-e2e.js` — real-DOM E2E in the Task
  tab: fill goal and a 6-step plan (`launch` → `windows` → `scan` → `find
  Increment` → `act invoke Increment` → `expect kind:text "Count: 1"`), click
  开始任务 → 运行计划 → `6/6 全部通过` → 任务截屏 480×320; dark run then
  switches to the Activity tab (3 task log rows).
- Evidence (`docs/evidence/alpha6/`): `live-task-light.png` /
  `live-task-dark.png` + JSON snapshots, Windows 11 real machine, Electron
  45.8.2, no residual processes after the run.
- Branch-coverage E2E (`scripts/prelude-task-branches-e2e.js`, light + dark on
  Windows 11): a plan failing at `#4/4` (`expect "Count: 2"`) shows the error
  banner and runline `上次运行止于 #4/4 步 · expect：…`; 下一步 after the plan is
  consumed reports `计划已经执行完毕，没有下一步`; the smoke prelude can return
  `{ reload: { delay } }` so `main.cjs` reloads the renderer (capped at 3
  reloads, `smoke.mjs` timeout 180 s) and 刷新状态 with no task id recovers
  `task-1` (步骤 4 · 成功 3 · 失败 1, window/pid chips, 4 history rows); a fresh
  task then runs 下一步 ×3 (`上一步 #1 launch · 成功`, `#2 scan`, `#3 act`) and
  任务截屏 480×320 (`Count: 1`). Evidence:
  `docs/evidence/alpha6/live-task-branches-{light,dark}.{png,json}`. The
  original 6-step prelude was re-run as a regression and still passes.
- Fixes found by that run: `vd_task_step` now returns `index`
  (`history.len() - 1`) — previously the 上一步 runline rendered `#NaN`; the
  monitor also falls back to `cursor` when `index` is missing. The failure
  runline was reworded from “上次运行 4/4 步 · 卡在 #4 …” to “上次运行止于 #N/T
  步 · op：…”.
- Known boundary: each `vdmcp-mcp` process owns its own managed-desktop
  list; the task's desktop lives in the harness's inner `vdmcp-mcp`, so it
  does not appear in the monitor rail/stage (which show the monitor's own
  session). The task console shows its own status, screenshot and history.
  A later alpha can add desktop attach/sharing.

## v26.0 Alpha 5 — 2026-12-21

- New `monitor/` sub-project: an Electron 45 desktop monitor in the
  PrimaFrame Quantum on Electron shell style (main → preload → renderer),
  React 19.3 + TypeScript 5.9 + Vite 8.4 + Lucide icons, laid out on the Sails
  design tokens (serif display / sans body, concentric radii, warm paper light
  theme + graphite dark theme, accent only for presence and focus,
  `prefers-reduced-motion`, tabular numerals, 12 × 24 grid).
- `monitor/electron/main.cjs`: single window (1440×900, min 1120×720),
  `contextIsolation + sandbox − nodeIntegration − webviewTag`, popups denied,
  navigation locked to the app URL, every permission request denied; one
  validated IPC channel `vdmcp:call` mapping a whitelist of 12 ops
  (`status/list/open/windows/launch/screenshot/scan/find/act/input/close/
  closeDesktop`) onto the `vd_*` tools.
- `monitor/electron/mcp-client.cjs`: dependency-free NDJSON JSON-RPC 2.0 stdio
  client — lazy spawn (server lookup `$VDMCP_MCP_SERVER` → `target/release` →
  `target/debug`), handshake once (`2025-06-18`), per-call timeouts, tool
  result normalisation (JSON text block → `data`, image block → PNG data URL,
  `isError` → thrown tool error), crash-safe pending rejection and clean
  restart, handshake-failure child cleanup.
- `monitor/electron/preload.cjs`: frozen `window.vdmcp = { call, env }` bridge.
- Renderer (`monitor/src/`): desktop rail (create/close, window & process
  counts), window stage (tabs, capture preview with size/colour/time badge,
  re-capture, UIA control dock with state dots, activity log), inspector
  (find → score card → invoke / set value, raw click / text / key, launch exe
  + args), light/dark toggle with persistence, empty/error/unsupported states.
- Tests: `monitor/tests/mcp-client.test.mjs` — 13 `node:test` cases against
  `tests/fixtures/fake-mcp.cjs` (handshake with noise lines, framing, image
  blocks, isError, JSON-RPC error, timeout, crash + restart, spawn failure,
  stop). Pass on Linux and Windows.
- Smoke: `monitor/scripts/smoke.mjs` headless Electron capture, optional
  renderer-side prelude (`scripts/prelude-e2e.js`) driving the real UI via
  `[data-action]` DOM clicks; main closes desktops created by the run so no
  target process survives.
- Evidence (`docs/evidence/alpha5/`): `monitor-smoke.png` (Linux VM, stub
  backend, empty state + unsupported banner), `live-light.png` /
  `live-dark.png` (Windows 11 real machine: create desktop → launch
  `vdmcp-target.exe` → capture 480×320 → scan 4 controls → find `Increment`
  score 100 → invoke → `Count: 1`, `invoke · 界面已变化`; dark run also shows
  the 6-row activity log). No `vdmcp*` / `electron*` process left afterwards.
- Workspace version bumped to `26.0.0-alpha.5`; `monitor/package.json` is
  `26.0.0-alpha.5`.

## v26.0 Alpha 4 — 2026-12-21

- New crate `vdmcp-harness` (lib + binary `vdmcp-harness`): a built-in task
  harness that is an MCP server of its own and an MCP client of `vdmcp-mcp`.
  Over stdio it spawns `vdmcp-mcp` (default: sibling binary, or
  `$VDMCP_MCP_SERVER`, or `--server <path>`), performs the MCP handshake once
  and executes every task step by calling `vdmcp-mcp` tools as JSON-RPC.
- 6 tools: `vd_task_start` (open a private desktop for a task, optional
  `goal` / `desktop` / `out_dir`), `vd_task_step` (one step), `vd_task_run`
  (declarative plan, stops at the first failed step unless
  `continue_on_error`), `vd_task_status` (per-task counters + history, or all
  tasks), `vd_task_screenshot` (PNG image block + metadata, saved to `out_dir`),
  `vd_task_close` (`vd_close_desktop`, forget the task).
- Step language (`{"op": ...}`): `open`, `launch`, `windows`, `scan`, `find`,
  `act`, `input`, `screenshot`, `sleep`, `expect`, `close`, `close_desktop`.
  Each task tracks its desktop, pid and current window; `launch` fills
  pid/window from `vd_launch`, `close` clears them.
- `expect` assertions: `text` (a control name or value contains the text),
  `toggle` (control `name` has `toggle_state` == `state`), `value` (control
  `automation_id` value equals), `log` (file contains), `last` (dotted path
  into the previous step's result, `equals` / `contains`), `file_exists`.
  Failed steps come back as `isError: true` with the JSON observation.
- Large inner results are trimmed before they return (`controls` →
  `controls_count`, `candidates` → top 3 + `candidates_count`).
- `vdmcpd`: `desktop harness-smoke --harness vdmcp-harness.exe --target
  vdmcp-target.exe --out smoke-out` drives the harness with a 17-step plan
  (find → invoke Increment → expect Count: 1 → toggle Enable me → set_value
  101 "from harness" → raw click/text/key → log assertions) and writes
  `harness-report.json` + `harness-screenshot.png`.
- Verified on Windows 11: `harness-smoke` 12/12 checks pass (evidence in
  `docs/evidence/alpha4/`); `mcp-smoke`, `uia-smoke`, `desktop smoke`
  regressions pass; 22 workspace unit tests pass.
- Workspace version 26.0.0-alpha.4.

## v26.0 Alpha 3 — 2026-12-21

- New crate `vdmcp-mcp` (binary `vdmcp-mcp`): stdio MCP server
  (newline-delimited JSON-RPC 2.0; `initialize`, `ping`, `tools/list`,
  `tools/call`; notifications ignored; `-32700` / `-32601` / `-32602`).
  12 tools: `vd_status`, `vd_open`, `vd_list`, `vd_windows`, `vd_launch`,
  `vd_screenshot` (PNG image block + metadata), `vd_scan`, `vd_find`, `vd_act`
  (match → stability probe → invoke / set_value → rescan + signature compare),
  `vd_input` (click / move / text / key / release_key), `vd_close`,
  `vd_close_desktop`. Window handles are accepted only for windows on managed
  virtual desktops. Tool failures are `isError: true` text blocks.
- `vdmcp-uia`: `Control.toggle_state` (`off` / `on` / `indeterminate`) is read
  from TogglePattern and included in the window signature, so check-box
  changes are visible to `vd_act`'s after-check.
- `vdmcp-mcp` declares per-monitor-v2 DPI awareness at startup. Measured on
  Windows 11 at 125%: a DPI-unaware process had posted input coordinates
  scaled by the system (client (60,40) arrived as (75,50) at the DPI-aware
  target); PMv2 fixes it (same as `vdmcp.exe`).
- `vdmcpd`: `desktop mcp-smoke` spawns `vdmcp-mcp`, drives a full session with a
  minimal JSON-RPC client and writes `mcp-report.json` + `mcp-screenshot.png`.
- Verified on Windows 11: `mcp-smoke` 18/18 checks pass (evidence in
  `docs/evidence/alpha3/`); `uia-smoke` and `desktop smoke` regressions pass.
- Workspace version 26.0.0-alpha.3; `vdmcp-core` stub gains `release_key`.

## v26.0 Alpha 2 — 2026-12-21

- New crate `vdmcp-uia` (Rust-native `IUIAutomation`, no PowerShell):
  - scan descendants from a window handle, clip to the client rect, record
    type / automation id / class / native hwnd / capabilities (invokable,
    toggleable, selectionItem, legacyDefault) / Edit value;
  - pure matching rules ported from PrimaPoint: normalise text, build
    candidates (polite prefixes, step words, location phrases, verbs,
    indicators, suffixes), score 100 / 82+n / 68+n, decisive hit = top score
    ≥ 82 and ≥ 6 ahead of the runner-up; WinForms `Pane` → Button/Edit/List/
    ComboBox/Text mapping; automation id is matched like a name;
  - stability probe (two scans `settle_ms` apart, ≤ 160 px then ≤ 90 px,
    stable when the centre moves ≤ 4 px);
  - semantic invoke: InvokePattern → TogglePattern → SelectionItemPattern →
    LegacyIAccessible DoDefaultAction → PostMessage click fallback;
  - ValuePattern get/set and window signature (hash of control signatures).
  - No `FromPoint` / `WindowFromPoint` (active-desktop semantics).
- `vdmcp-target` gains native child controls: Button "Increment", CheckBox
  "Enable me", Static "Count: N" and an Edit (control id 101).
- `vdmcp desktop uia-smoke`: end-to-end UIA self test, JSON report, non-zero
  exit on failure. Verified on Windows 11 (18 checks pass, evidence in
  `docs/evidence/alpha2/`).

## v26.0 Alpha 1 — 2026-12-21

- Workspace `VirtualDesktopMCP` (AGPLNC-3.0): `vdmcp-core`, `vdmcpd` (`vdmcp`), `vdmcp-target`.
- `vdmcp-core`: create / verify / close a private desktop object; launch a program with `lpDesktop = WinSta0\<name>`; enumerate its top-level windows; capture a window with `PrintWindow(PW_RENDERFULLCONTENT)` → RGBA → PNG; post client-area mouse / character / key messages with `PostMessageW`; terminate launched processes; enumerate desktops in the window station; leak-check against the user's desktop.
- `vdmcp`: `doctor`, `desktop list`, `desktop smoke` (end-to-end self test with JSON report).
- `vdmcp-target`: probe window for the smoke test.
- Non-Windows builds compile with an `Unsupported` stub.
