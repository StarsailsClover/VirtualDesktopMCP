# Alpha 14 evidence — harness private-desktop self-hosting + task console polish

Version `26.0.0-alpha.14`. Two themes:

1. **Harness runs itself on a private `lpDesktop`** (Windows): `vdmcp-harness` creates
   `WinSta0\vdmcp-harness-<supervisor pid>`, re-launches itself on it with inherited
   stdin/stdout/stderr handles (the control-plane connection), and the supervisor waits
   inside a kill-on-close job object. Its inner `vdmcp-mcp` children inherit that desktop.
   `--no-private-desktop` / `VDMCP_HARNESS_NO_DESKTOP=1` opt out; Linux is a no-op.
2. **Task console polish**: `vd_task_rename` (8th tool), goal filter + 「只看运行中」,
   inline rename, failed step shown on the list row (`last_run.failed_step`), concurrency
   cap (`max_running`, default 4, `--max-running` / `VDMCP_HARNESS_MAX_RUNNING`, 1–16),
   `backgroundThrottling: false` in the monitor window, retry for `capturePage()`.

Design record: `_devdocs/alpha14-private-desktop-and-task-console-polish.md`.

## Windows 11 real device (release binaries / final package)

| file | how it was run | what it shows |
| --- | --- | --- |
| `win-http-live/report.json` | `node %TEMP%\vdmcp-a14-e2e.mjs` with `target\release\vdmcp-{harness,mcp,target}.exe`, port 7352, `VDMCP_HARNESS_MAX_RUNNING=2` | **35/35 checks**: startup line + `running on private desktop WinSta0\vdmcp-harness-32444`; `EnumDesktopsW` lists `vdmcp-harness-32444`; supervisor 32444 + child 13252; 8 tools incl. `vd_task_rename`; `vd_task_status {}` → `max_running:2, running_count:0`; rename A (trim) + rename while running; tasks A/B run `sleep 1600` in parallel to 2/2, task C rejected by both background and sync `vd_task_run` (`concurrency limit reached: 2 plan(s) already running (max_running 2)…`) and left untouched; wait A/B ok; C's `launch → expect missing text` fails and the list row carries `last_run.failed_step = {index:1, op:"expect"}`; rename validation (empty / too long / unknown task); close all + `DELETE` 204 → 404; killing the supervisor removes child + desktop; `--no-private-desktop --max-running 3` probe (single process, no hosted line, `max_running:3`); no residual `vdmcp-*` processes. |
| `packaged-http/report.json` | same script against `monitor\release\win-unpacked\resources\bin\vdmcp-{harness,mcp}.exe`, port 7354, target `target\release\vdmcp-target.exe` | **35/35** (supervisor 34732 → child 11156, desktop `vdmcp-harness-34732`). |
| `installed-http/report.json` | Silent install `VirtualDesktopMCP-26.0.0-alpha.14-win-x64-setup.exe /S /D=%TEMP%\vdmcp-a14-install`, then the installed `resources\bin` binaries on port 7355; uninstalled afterwards | **35/35** (supervisor 41856 → child 36120, desktop `vdmcp-harness-41856`); uninstall exit 0, directory removed, no residual processes. |
| `tasks-polish-light.{png,json,log}` | Dev build (`npm run build`), `node scripts/smoke.mjs --out docs/evidence/alpha14/tasks-polish-light.png --prelude scripts/prelude-tasks-polish-e2e.js --target target\debug\vdmcp-target.exe --mode light --delay 800` with `VDMCP_HARNESS_MAX_RUNNING=2` (and `VDMCP_HARNESS_SERVER` / `VDMCP_MCP_SERVER` pointing at the alpha.14 debug binaries) | Real-DOM E2E `ok:true`: tasks A/B/C → A & B run the 6-step plan in parallel (2/2), C idle → status 「运行中 2/2 · 已达并发上限」 + 运行计划 disabled (title mentions 并发上限); A/B finish 「完成 6/6」; C's failing plan → row 「失败 · 第 2 步 expect」 with `.is-failed` and `last_run.failed_step={index:1,op:"expect"}`; rename A ok, B empty rejected then renamed and closed (2 rows left); text filter hits C / empty state / clears, 「只看运行中」 empty & restored; final visual: D & E run `launch + sleep 8000` at `运行中 1/2 · sleep`, selected D shows the 50 % bar, 4 rows, `running_count 2 / max_running 2`. Screenshot scrolled to top (filter row + list + status line). |
| `tasks-polish-dark.{png,json,log}` | same with `--mode dark` | Same flow in dark theme (`ok:true`). |
| `tasks-polish-light-bottom.{png,json,log}` | same with `--mode scroll` (light theme, dock scrolled to bottom before capture) | Same flow; screenshot shows the failed C row, running D/E rows, status line 「运行中 2/2 · 已达并发上限」, the `1/2 · sleep` progress bar and the step history row. |
| `packaged-tasks-polish-light.{png,json,log}` | `monitor\release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` env, `VDMCP_HARNESS_MAX_RUNNING=2`, same prelude, target `target\release\vdmcp-target.exe` | Packaged exe (bundled alpha.14 binaries) passes the same parallel-console E2E (`ok:true`; snapshot `version 26.0.0-alpha.14`, 4 tasks, `running_count 2`, `max_running 2`). |
| `installed-tasks-polish-light.{png,json,log}` | Installed copy after silent NSIS install; same env/prelude | Same E2E `ok:true` (4 tasks / 2 running / max 2 / alpha.14); uninstall clean. |
| `packaged-win-env.{png,json,log}` | `win-unpacked\VirtualDesktopMCP.exe` with a `window.vdmcp.env()` prelude | `packaged:true`, `appVersion 26.0.0-alpha.14`, Electron 45.8.2, `serverPath/harnessPath` → `win-unpacked\resources\bin\vdmcp-{mcp,harness}.exe`. |
| `regression/prelude-*.{png,json,log}` | Dev build with `scripts/smoke.mjs` for each older prelude (`prelude-e2e`, `prelude-live-e2e`, `prelude-attach-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-task-branches-e2e`, `prelude-tasks-parallel-e2e`) | All seven still pass (21 files). `prelude-task-branches-e2e` failed once *after* its prelude returned `ok:true` with `capturePage` → `[Error: UnknownVizError]`; `main.cjs` now retries `capturePage()` (5 × 350 ms) and the rerun passed. |

## Linux (VM)

| file | how it was run | what it shows |
| --- | --- | --- |
| `linux-http-smoke.json` | Release binaries: `target/release/vdmcp-mcp --http 127.0.0.1:7361`, `target/release/vdmcp-harness --http 127.0.0.1:7362 --server target/release/vdmcp-mcp` (Python `urllib`, real sockets) | **17/17**: both startup lines `26.0.0-alpha.14`; no hosted-desktop line on Linux; mcp `initialize` 13 tools, notification 202, `DELETE` 204 → reuse 404; harness `initialize` → 8 tools incl. `vd_task_rename`; `vd_task_status {}` → `{ok:true,tasks:[],max_running:4,running_count:0}`; `vd_task_wait` & `vd_task_rename` on unknown task are tool errors; missing session 400; `DELETE` 204 → 404; `--version` & `--help` (`--max-running`, `--no-private-desktop`, env names) verified; no residual processes. |
| `packaged-linux-http.json` | `monitor/release/linux-unpacked/resources/bin/vdmcp-{mcp,harness}` on ports 7371 / 7372 | Same **17/17** against the packaged Linux binaries. |
| `packaged-linux-env.{png,json,log}` | `xvfb-run -a -s "-screen 0 1440x900x24" monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` and a `window.vdmcp.env()` prelude | `smoke prelude` log: `packaged:true`, `appVersion 26.0.0-alpha.14`, Electron 45.8.2, `serverPath/harnessPath` → `resources/bin/vdmcp-{mcp,harness}`; snapshot `version 26.0.0-alpha.14`. |

## Packaging (final builds, bundled binaries report `26.0.0-alpha.14`)

- Windows: `VirtualDesktopMCP-26.0.0-alpha.14-win-x64-setup.exe` — 122,477,102 B;
  `win-unpacked` — 378,497,753 B across 76 files; bundled
  `resources/bin/vdmcp-harness.exe` 797,696 B, `vdmcp-mcp.exe` 2,260,480 B.
- Linux: `VirtualDesktopMCP-26.0.0-alpha.14-linux-x86_64.AppImage` — 127,327,328 B;
  `linux-unpacked` — 74 files, `du -sb` 291,118,823 B (file sizes sum
  291,102,439 B; bundled `vdmcp-harness` 819,400 B, `vdmcp-mcp` 2,187,800 B).

## Notes

- `electron-builder` bundles the prebuilt `target/release` binaries as-is; build Rust release
  for the new version before `npm run dist:*`.
- `backgroundThrottling: false` is required for the 300 ms task polling and 1.2 s live
  refresh to keep cadence when the window is occluded (Chromium otherwise clamps timers to
  1 s — observed in the first E2E attempts).
- The HTTP E2E driver is a throwaway Node script outside the repo (`%TEMP%\vdmcp-a14-e2e.mjs`,
  parameterised by `A14_HARNESS`, `A14_MCP`, `A14_TARGET`, `A14_PORT`, `A14_OUT`); its checks
  and details are recorded in each `report.json`.