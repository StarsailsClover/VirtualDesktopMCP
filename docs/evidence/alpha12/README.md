# Alpha 12 evidence — parallel harness tasks (`vd_task_wait`, per-task `vdmcp-mcp` children)

Version `26.0.0-alpha.12`. Every harness task lazily spawns its own
`vdmcp-mcp` child on `vd_task_start`, `vd_task_run {wait:false}` runs a plan
on a background worker, `vd_task_wait` blocks for the result (or returns
progress on timeout), and `vd_task_close` / `DELETE /mcp` cancel a running
plan and kill the task's child. Design record:
`_devdocs/alpha12-parallel-tasks.md`.

| file | how it was run | what it shows |
| --- | --- | --- |
| `linux-http-smoke.json` | VM (Linux) release binaries: `vdmcp-mcp --http 127.0.0.1:7361` and `vdmcp-harness --http 127.0.0.1:7362 --server target/release/vdmcp-mcp`, driven from Python `urllib` over real sockets | Both startup lines (`26.0.0-alpha.12`); mcp `initialize` → 13 tools, notification `202`, `DELETE` `204`, reuse `404`; harness `initialize` → `serverInfo.name=vdmcp-harness`, 7 `vd_task_*` tools including `vd_task_wait`, notification `202`, `vd_task_status {}` → `{ok:true,tasks:[]}`, `vd_task_wait` on an unknown task is a tool error, missing session header `400`, `DELETE` `204`, reuse `404`; no residual `vdmcp-*` processes (`allPassed: true`, 13 checks). |
| `packaged-linux-http.json` | VM `monitor/release/linux-unpacked/resources/bin/vdmcp-{mcp,harness}` on ports 7371 / 7372 | Same 13 checks against the packaged Linux binaries (7 harness tools incl. `vd_task_wait`); `allPassed: true`. |
| `packaged-linux-env.png` / `.json` / `.log` | `xvfb-run -a monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` and a `window.vdmcp.env()` prelude | Log line `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.12`, Electron 45.8.2, `resourcesDir`, `serverPath` / `harnessPath` → `resources/bin/vdmcp-{mcp,harness}`; snapshot `version: 26.0.0-alpha.12`, empty workspace. |
| `win-http-live/report.json` (+ `harness-stderr.log`, `shots/a/task-1-1.png`, `shots/b/task-2-1.png`) | Windows 11 real device: `vdmcp-harness.exe --http 127.0.0.1:7352 --server target\debug\vdmcp-mcp.exe`, real sockets via Node `fetch` | **34/34 checks** (`allPassed: true`): two tasks each spawn their own inner `vdmcp-mcp` child (PIDs 24072 / 28800; desktops `vdmcp-24072-0` / `vdmcp-28800-0`); idle `vd_task_wait` → `ran:false`; `vd_task_run {wait:false}` returns in 17 ms / 46 ms; `vd_task_status` shows both tasks `running` with `current_op:"launch"` and `executed/total`; `vd_task_step` / `vd_task_run` / `vd_task_screenshot` are rejected while running; `vd_task_wait` with a 120 ms timeout returns progress (`timed_out:true`), the next wait completes; each 6-step plan (`launch` target → `windows` → `find Increment` → `act invoke` → `expect "Count: 1"` → `screenshot`) is 6/6 ok in 2375 ms / 2244 ms (overlapping); sync `vd_task_step` and sync `vd_task_run` still work and are returned by an idle wait; `vd_task_close` cancels a 30 s `sleep` task in 36 ms (`cancelled_run:true`, `steps:1`) and its child exits; closing B leaves A's child alive; `DELETE /mcp` with a running task D returns `204` in 84 ms (reuse `404`), and A/D children exit while the harness itself stays up; no residual `vdmcp-*` processes. Each task screenshot is a 4321 B PNG (`task-*-1.png`, 480×320) of the target at `Count: 1`. |
| `packaged-http/report.json` (+ `shots/`) | `monitor\release\win-unpacked\resources\bin\vdmcp-harness.exe --http 127.0.0.1:7354 --server …\resources\bin\vdmcp-mcp.exe` | The bundled `win-unpacked` binaries pass the same 34/34 parallel E2E (`allPassed: true`). |
| `installed-http/report.json` (+ `shots/`) | Silent install `VirtualDesktopMCP-26.0.0-alpha.12-win-x64-setup.exe /S /D=%TEMP%\vdmcp-a12-install` (exit 0), then the installed `resources\bin\vdmcp-{harness,mcp}.exe` on port 7355 | Installed binaries pass the same 34/34 parallel E2E (`allPassed: true`); silent uninstall `Uninstall VirtualDesktopMCP.exe /S` exits 0, the install directory is removed, no residual processes. |
| `packaged-win-env.png` / `.json` / `.log` | `monitor\release\win-unpacked\VirtualDesktopMCP.exe` with a `window.vdmcp.env()` prelude | Log line `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.12`, Electron 45.8.2, `resourcesDir`, `serverPath` / `harnessPath` → `win-unpacked\resources\bin\vdmcp-{mcp,harness}.exe`; snapshot `version: 26.0.0-alpha.12`, empty workspace. |

## Packaging

- Windows: `VirtualDesktopMCP-26.0.0-alpha.12-win-x64-setup.exe` —
  122,461,292 B; `win-unpacked` — 378,440,173 B across 76 files; bundled
  `resources/bin/vdmcp-{mcp,harness}.exe` both report `26.0.0-alpha.12`
  (`vdmcp-mcp.exe` 2,260,480 B, `vdmcp-harness.exe` 754,176 B).
- Linux: `VirtualDesktopMCP-26.0.0-alpha.12-linux-x86_64.AppImage` —
  127,315,066 B; `linux-unpacked` — 74 files, 291,088,177 B; bundled
  `resources/bin/vdmcp-{mcp,harness}` both report `26.0.0-alpha.12`.

## E2E script

The real-device E2E driver is a throwaway Node script kept outside the repo
(`%TEMP%\vdmcp-a12-e2e.mjs`, parameterized by `A12_LABEL`, `A12_HARNESS`,
`A12_MCP`, `A12_TARGET`, `A12_PORT`, `A12_VERSION`, `A12_OUT`; default label
`win-http-live`, port 7352, target `target\debug\vdmcp-target.exe`). Its checks and assertions are recorded in each
`report.json` under `checks` / `details`.
