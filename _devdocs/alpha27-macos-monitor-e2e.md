# Alpha 27 — packaged monitor end-to-end on macOS

Version `26.0.0-alpha.27`. Branch `v26.0`, 2027-01-02. Runner: GitHub
`macos-26-arm64` (macOS 26.7.3 25G342).

## 1. Goal and scope

Alpha 26 closed the MCP-level macOS gaps (`desktop http-smoke`: Streamable HTTP
against the real binaries, cross-session `vd_attach` both on a plain desktop and
on a harness task desktop). The one macOS item left in `README` / `ARCHITECTURE`
→ "Next layers" is **the packaged Electron monitor driving a desktop end to
end**: so far the packaged app was only probed with `prelude-release-env.js`
(launch, version, resolved binary paths), never clicked through.

Alpha 27 runs the packaged unsigned `VirtualDesktopMCP.app` (built by
`npm run dist:mac -- --dir`, arm64, bundled `Contents/Resources/bin/vdmcp-mcp`
and `vdmcp-harness`) on the macOS runner with the existing real-renderer
preludes:

| Run | Prelude | What it drives through the real DOM |
| --- | --- | --- |
| `main-light` | `scripts/prelude-e2e.js` (`mode: light`) | `新建私有桌面` → registry desktop `vdmcp-<pid>-0` → actions drawer `启动程序` → `vdmcp-target` window appears and the live stage captures it (PNG) → `扫描` AX controls → click the `Increment` row → `查找` → `调用 Invoke` → `invoke · 界面已变化` and the stage refreshes |
| `main-dark` | `scripts/prelude-e2e.js` (`mode: dark`) | same core flow in dark theme, then switches to the activity tab |
| `task-light` | `scripts/prelude-task-e2e.js` (`mode: light`) | `任务` tab → `vd_task_start` (task `task-1`, harness desktop `vdmcp-<inner pid>-0`) → 6-step plan `launch / windows / scan / find / act invoke / expect text "Count: 1"` (6/6 ok) → `vd_task_screenshot`; harness runs over Streamable HTTP + SSE from the monitor main process (`sse_state: connected`, `sse_events > 0`) |

No production code changes are expected: the smoke hook in
`electron/main.cjs` (`VDMCP_MONITOR_SMOKE_OUT` / `_INFO` / `_PRELUDE` /
`_OPTS`), the frozen preload bridge, the packaged `extraResources` binaries and
both preludes already exist and are regression-tested on Windows. What is new:

| File | Change |
| --- | --- |
| `monitor/scripts/verify-packaged-e2e.mjs` | new Node verifier: per run reads the `.log` line `smoke prelude: {...}` and the `.json` final state snapshot, checks PNG magic + dimensions and the expected facts for `main` / `task` runs; writes `<out>` JSON summary and exits non-zero on any failed check |
| `monitor/tests/verify-packaged-e2e.test.mjs` | unit tests for the verifier using synthetic fixtures (valid main/task runs, wrong version, missing step, disconnected SSE, bad PNG, ...) |
| `.github/workflows/ci.yml` (macos job) | three "Packaged monitor E2E" steps (after the packaged env smoke) writing to `docs/evidence/alpha27-macos/`, a verify step, and artifact `macos-monitor-e2e` |
| `monitor/scripts/prelude-task-e2e.js` | goal text in the task console is platform-neutral (`E2E：启动探针，点击 Increment 并确认 Count: 1`) instead of naming `vdmcp-target.exe` |
| version | `26.0.0-alpha.27` everywhere |

## 2. Check matrix (verify-packaged-e2e.mjs)

Common per run: `log_has_prelude_line`, `prelude_ok`, `state_json`,
`state_bridge`, `state_version`, `png_signature`, `png_dimensions`
(≥ 1000×600; the runner clamps 1440×900 to 1120×688), `theme_matches_mode`.

`main` runs additionally: `selected_desktop` (`vdmcp-…`), `windows ≥ 1`,
`shot_captured` (width/height > 0), `controls ≥ 1`, `step:<marker>` for each of
`click:new-desktop`, `click:open-actions`, `click:launch`, `window-captured`,
`drawer-closed`, `click:scan`, `controls-scanned`, `click:control-row`,
`click:find`, `found`, `click:invoke`, `invoked`; `dark_activity_tab`
(`tab:activity`, dark only); `result_note` (contains `已变化`).

`task` runs additionally: `task_id`, `task_desktop` (`vdmcp-…`),
`task_state_open`, `task_last_run` (6/6, ok), `task_shot_captured`,
`task_sse_connected`, `task_sse_events ≥ 1`, and `step:` markers
`click:task-start`, `task-started`, `click:task-run`, `task-run:6/6:ok`,
`click:task-shot`, `task-shot`.

The verifier parses the **last** `smoke prelude: {...}` line of `<base>.log`
(prelude return value), reads `<base>.json` (final state snapshot written by
`electron/main.cjs`), and checks `<base>.png` magic + IHDR size. Totals on the
runner: main-light 25 checks, main-dark 26, task-light 21 (72 in total).

## 3. Risks / notes

- **TCC attribution for the packaged app**: the runner already grants
  Accessibility + Screen Recording to the job's responsible process (proved by
  `doctor` and the Alpha 24–26 smokes). The packaged `.app` is launched by
  direct exec (not `open`), so its children (`vdmcp-mcp` → AX / CGWindowList /
  `screencapture`) should inherit the same responsible process. If the TCC
  checks are denied for the bundle, the main runs will time out at
  `控件列表出现` and the log will show the failed `vd_scan`; this pass would then
  record that as a real limitation with evidence.
- **Runner display clamp**: the 1440×900 window is clamped to 1120×688 by the
  runner; the prelude clicks by DOM, not coordinates, and the screenshot
  assertion only requires ≥ 1000×600.
- **Theme persistence**: the theme is stored in `localStorage`; each prelude
  normalises it to the requested mode, so run order does not matter.
- **Single-instance lock**: the three runs are sequential; each run's smoke
  hook closes harness tasks and app desktops (`smokeCleanup`) and exits with
  `app.exit(code)`.
- **History store**: in smoke mode the history file lives next to the
  screenshot (`<out>.history.json`), never in the user's real store.

## 4. Local verification

- Monitor: `npm test` **51/51** (42 existing + 9 new in
  `tests/verify-packaged-e2e.test.mjs`: prelude-line parsing, PNG header parsing,
  run-spec parsing, valid light/dark main runs, version/note/step/PNG-size
  failures, missing files, valid task run with SSE, polling/0-event failure,
  summary aggregation and CLI exit codes 0/1).
- `npm run build` (tsc + vite) clean; `node --check` on the new verifier and the
  edited `prelude-task-e2e.js` clean; `cargo check --workspace` clean with
  version `26.0.0-alpha.27`; `.github/workflows/ci.yml` parsed with PyYAML after
  the edit (an unquoted `: ` in the first step name was fixed before pushing).
- The packaged macOS E2E itself cannot run on this Linux VM (no macOS backend,
  no Electron packaged app); it is exercised by the macOS CI job below.

## 5. CI run

Run `53298758659` (commit `a07baf74d56cd50ca0436dd0064b0ba307cd16f7`) — all
three jobs green on the first try: linux 1 m 7 s (12:40:55 → 12:42:02Z),
windows 1 m 32 s (12:40:55 → 12:42:27Z), macos 3 m 20 s (12:45:56 → 12:49:16Z;
queued about five minutes after the run started at 12:40:52Z; job
`165059567883`, `macos-26-arm64` image `20261215.0569.1`, macOS 26.7.3 25G342).
Release build 1 m 06 s; workspace tests 56; monitor 51/51; `doctor verdict: ok`;
`macos smoke` / `mcp smoke` / `harness smoke` / `http smoke` PASS; packaged env
smoke `ok: true` (`26.0.0-alpha.27`, packaged `arm64`).

The new steps ran after the env smoke and **passed first try — TCC grants were
inherited by the packaged app's children** (no "controls list never appears"
timeout):

- `main-light` **25/25**: desktop `vdmcp-4099-0`, `windows: 1`, live shot
  480×352 (`shot_seq: 4`), 5 controls, drawer shown `Increment · AXButton
  (119, 367) 142×34`, `invoke · 界面已变化`, packaged screenshot 1120×688
  (101804 B).
- `main-dark` **26/26**: `theme:dark` + `tab:activity`, desktop `vdmcp-4321-0`,
  `windows: 1`, shot 480×352 (`shot_seq: 4`), 5 controls, `invoke · 界面已变化`;
  activity log lines at 12:48:45–12:48:48 (launch pid 4327, screenshot 10203 B,
  5 controls, match score 100, invoke changed); PNG 114487 B.
- `task-light` **21/21**: task `task-1` on `vdmcp-4625-0`, state open, 6/6 ok in
  1270 ms (launch 510 / windows 0 / scan 29 / find 11 / act 704 / expect 13),
  pid 4627 window `0x70` (112), task shot 480×352, monitor harness link
  `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`; history entry
  `ok: true, executed: 6, total: 6, day: 今天`; PNG 76028 B.
- Verifier: `packaged e2e: PASS 72/72 checks` (`report.json`, `verify.log`).

Evidence: `docs/evidence/alpha27-macos/` (README with per-file bytes and
SHA-256, 16 files + README). Cosmetic observation recorded there: the macOS
drawer still shows Windows-flavoured copy (`exe 路径，如 C:\Windows\...`,
`在当前私有桌面启动`, footer `UIA 就绪`).
