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
runner: main-light 26 checks, main-dark 27, task-light 21 (74 in total).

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

_Pending._

## 5. CI run

_Pending._
