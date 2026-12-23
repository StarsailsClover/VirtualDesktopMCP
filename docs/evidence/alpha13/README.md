# Alpha 13 evidence — monitor parallel task console

Version `26.0.0-alpha.13`. The Rust crates only bumped their version; the
change is the Electron monitor's **任务 (Task)** tab: a multi-task list,
background plan submission (`vd_task_run {wait:false}`), 300 ms status polling
with a progress bar (`executed/total · current_op`), and per-task
「取消并关闭」 (`vd_task_close`). Design record:
`_devdocs/alpha13-parallel-task-console.md`.

| file | how it was run | what it shows |
| --- | --- | --- |
| `tasks-light.png` / `.json` / `.log` | Windows 11 real device: `npm run build` then `node scripts/smoke.mjs --out docs/evidence/alpha13/tasks-light.png --prelude scripts/prelude-tasks-parallel-e2e.js --target target\debug\vdmcp-target.exe --mode light --delay 800` | Real-DOM E2E `ok:true`: task A and B created (two rows, own desktops `vdmcp-38244-0` / `vdmcp-7716-0`, own child PIDs 5552 / 8388); both submitted with `wait:false` and observed running side by side (`running_count 2`, rows show 「运行中 0/6 · launch」, progress bar present, 下一步/任务截屏 disabled, 取消并关闭 enabled); both finish 6/6 (`step_count 6 / failed_count 0`, verdict 「6/6 步 · 全部通过」); screenshot A and B each 480×320 (`src` 5786 chars); task D (`sleep 8000`) cancelled via 取消并关闭 in 93 ms, list back to 2 rows, activity log shows 「已取消运行并关闭」; final visual: task C (`launch` + `sleep 6000`) running in the background at `1/2 · sleep` (progress 50%), three tasks listed, one running. Snapshot `version 26.0.0-alpha.13`. |
| `tasks-dark.png` / `.json` / `.log` | same with `--mode dark` | Same flow in dark theme (`ok:true`, cancel 98 ms, final `1/2 · sleep`, three tasks / one running, `version 26.0.0-alpha.13`). |
| `packaged-tasks-light.png` / `.json` / `.log` | `monitor\release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` env + the same prelude, target `target\release\vdmcp-target.exe` | The packaged exe (bundled alpha.13 binaries) passes the same parallel task console E2E (`ok:true`, cancel 85 ms, final `1/2 · sleep`, 3 tasks / 1 running, `version 26.0.0-alpha.13`). |
| `installed-tasks-light.png` / `.json` / `.log` | Silent install `VirtualDesktopMCP-26.0.0-alpha.13-win-x64-setup.exe /S /D=%TEMP%\vdmcp-a13-install`, run the installed exe with the same env/prelude, then `Uninstall VirtualDesktopMCP.exe /S` | Installed copy passes the same E2E (`ok:true`, 3 tasks / 1 running, `version 26.0.0-alpha.13`); uninstall exits 0, install dir removed, no residual `vdmcp-*` processes. |
| `packaged-win-env.png` / `.json` / `.log` | `win-unpacked\VirtualDesktopMCP.exe` with a `window.vdmcp.env()` prelude | Log line `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.13`, Electron 45.8.2, `resourcesDir`, `serverPath` / `harnessPath` → `win-unpacked\resources\bin\vdmcp-{mcp,harness}.exe`; snapshot `version 26.0.0-alpha.13`, empty workspace. |
| `regression/prelude-*.png` / `.json` / `.log` | Windows 11 real device, same live build, each existing prelude run with `scripts/smoke.mjs --prelude scripts/<name>.js --target target\debug\vdmcp-target.exe --mode light` | All six older flows still pass: `prelude-e2e` (launch → scan → find → invoke → 「界面已变化」), `prelude-live-e2e` (auto-refresh / pause / resume), `prelude-attach-e2e` (task desktop attach + takeover), `prelude-palette-e2e` (Ctrl K palette), `prelude-task-e2e` (single task run → shot), `prelude-task-branches-e2e` (failing plan → exhausted 下一步 → reload → 刷新状态 recovery → step → shot). `prelude-e2e` timed out once on 「窗口出现且已截屏」 and passed on rerun; the other five passed first try. |
| `linux-http-smoke.json` | VM (Linux) release binaries: `target/release/vdmcp-mcp --http 127.0.0.1:7361` and `target/release/vdmcp-harness --http 127.0.0.1:7362 --server target/release/vdmcp-mcp`, Python `urllib` over real sockets | 13/13: both startup lines `26.0.0-alpha.13`; mcp `initialize` → 13 tools, notification 202, `DELETE` 204, reuse 404; harness `initialize` → 7 tools incl. `vd_task_wait`, notification 202, `vd_task_status {}` → `{ok:true,tasks:[]}`, `vd_task_wait` unknown task is a tool error, missing session 400, `DELETE` 204, reuse 404; no residual `vdmcp-*` processes. |
| `packaged-linux-http.json` | VM `monitor/release/linux-unpacked/resources/bin/vdmcp-{mcp,harness}` on ports 7371 / 7372 | Same 13/13 against the packaged Linux binaries, `serverInfo.version` `26.0.0-alpha.13`. |
| `packaged-linux-env.png` / `.json` / `.log` | `xvfb-run -a -s "-screen 0 1440x900x24" monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` and a `window.vdmcp.env()` prelude | Log `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.13`, Electron 45.8.2, `serverPath` / `harnessPath` → `resources/bin/vdmcp-{mcp,harness}`; snapshot `version: 26.0.0-alpha.13`. |

## Packaging (final builds, bundled binaries report `26.0.0-alpha.13`)

- Windows: `VirtualDesktopMCP-26.0.0-alpha.13-win-x64-setup.exe` —
  122,462,958 B; `win-unpacked` — 378,447,014 B across 76 files; bundled
  `resources/bin/vdmcp-mcp.exe` 2,260,480 B, `vdmcp-harness.exe` 754,176 B.
- Linux: `VirtualDesktopMCP-26.0.0-alpha.13-linux-x86_64.AppImage` —
  127,315,100 B; `linux-unpacked` — 74 files, `du -sb` 291,095,030 B
  (2,187,800 B + 802,808 B bundled binaries).

## Notes

- The new E2E prelude is committed at
  `monitor/scripts/prelude-tasks-parallel-e2e.js`; `electron/main.cjs` now runs
  its smoke cleanup on both success and failure (`smokeCleanup()`), so an
  aborted prelude no longer leaves a `vdmcp-target.exe` running inside a task
  desktop.
- `electron-builder` bundles the prebuilt `target/release` binaries as-is;
  build Rust release for the new version **before** `npm run dist:*` (the
  version assertions in the HTTP smoke and env probes caught a stale bundle
  during this round).