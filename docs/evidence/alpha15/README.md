# Alpha 15 evidence — task console state filter + runtime concurrency cap

Version `26.0.0-alpha.15` (branch `v26.0`). Feature record: `_devdocs/alpha15-state-filter-and-runtime-cap.md`.

## Harness / HTTP E2E

Each script run boots `vdmcp-mcp` and `vdmcp-harness --http` (Streamable HTTP) and checks the 9 harness tools, including the new `vd_task_set_max_running`.

- `linux-http-smoke.json` — VM Linux, release `target/release` binaries, **22/22** checks passed.
- `packaged-linux-http.json` — VM Linux, bundled binaries from `monitor/release/linux-unpacked/resources/bin`, **22/22** checks passed.
- `win-http-live/report.json` — Windows 11 real machine, release binaries, **41/41** checks passed.
- `packaged-http/report.json` — Windows 11, bundled binaries from `monitor/release/win-unpacked/resources/bin`, **41/41** checks passed.
- `installed-http/report.json` — Windows 11, bundled binaries of a silently installed copy (`setup.exe /S /D=…`), **41/41** checks passed; the copy was uninstalled afterwards with `Uninstall VirtualDesktopMCP.exe /S` (directory removed, no residual `vdmcp-*.exe` / `VirtualDesktopMCP.exe` processes).

Common checks: empty `status {}` carries `max_running: 4` and `running_count: 0`; unknown task `wait` / `rename` errors; `setmax` with `0` and `17` returns a tool error `between 1 and 16` and leaves the cap unchanged; `setmax 6` → `{ok, previous: 4, max_running: 6, running_count: 0}` → `status {}` shows `6` → back to 4 returns `previous: 6`; missing session → HTTP 400; `DELETE` → 204 then 404; no residual processes; CLI `--version` / `--help` flags. There is no `hosted desktop` line on Linux.

Windows-only extra checks (41 total) include `setmax` validation of `0` / `17` / `"2"`, raising `2 → 3` while two plans run (`previous 2`, `running_count 2`, `status` reflects 3), lowering `3 → 2` while they still run (`running_count 2`), back to 2, plus every Alpha 14 check (hosted harness desktop, private-desktop task processes, parallel plans, rename, concurrency cap, etc.).

## Real-DOM monitor E2E (Windows 11, Electron 45.8.2)

`monitor/scripts/prelude-state-cap-e2e.js`, launched with `VDMCP_HARNESS_MAX_RUNNING=1` (light and dark):

- `state-cap-light.png` / `.log` — dev build (`scripts/smoke.mjs --prelude scripts/prelude-state-cap-e2e.js --mode light`), `ok: true`.
- `state-cap-dark.png` / `.log` — same in dark mode, `ok: true`.
- `packaged-state-cap-light.png` / `.log` — packaged `VirtualDesktopMCP.exe` (`win-unpacked`) driving its bundled `resources/bin` binaries, `ok: true`.
- `installed-state-cap-light.png` / `.log` — silently installed copy, bundled binaries, `ok: true` (uninstalled afterwards).
- `packaged-win-env.png` / `.json` / `.log` — packaged env probe: `appVersion 26.0.0-alpha.15`, `electron 45.8.2`, `packaged: true`, `serverPath` / `harnessPath` inside `win-unpacked\resources\bin`.

Flow verified by the prelude: A runs at cap 1/1 with idle B disabled and the 「运行中 1/1 · 已达并发上限」 hint → apply cap 2 in the UI → 1/2, B runs → 2/2 → state filter while running: 运行中 → A/B, 未运行 → C, 已完成 / 失败 → empty state, 全部 → 3 → A/B finish (「完成 4/4」 / 「完成 3/3」) → C runs a failing plan → row 「失败 · 第 2 步 expect」, 失败 → only C, 已完成 → A/B, 已完成 + 只看运行中 → empty state → invalid caps 0 / 17 rejected locally with 「并发上限必须是 1–16 的整数」 and the cap stays 2 → 3 applied → back to 2 → final snapshot with state = 失败 → only C row and cap input 2.

`regression-summary.json` — summary of the 8 older preludes re-run on the same build (`prelude-e2e`, `prelude-live-e2e`, `prelude-attach-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-task-branches-e2e`, `prelude-tasks-parallel-e2e`, `prelude-tasks-polish-e2e` with `VDMCP_HARNESS_MAX_RUNNING=2`), all passed.

## Linux packaged env probe

- `packaged-linux-env.png` / `.json` / `.log` — `xvfb-run` launch of `monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` with the env prelude: `packaged: true`, `appVersion 26.0.0-alpha.15`, `electron 45.8.2`, `serverPath` / `harnessPath` pointing at `linux-unpacked/resources/bin/vdmcp-{mcp,harness}`.

## Packages measured

| Platform | Artifact | Size |
|---|---|---|
| Windows | `VirtualDesktopMCP-26.0.0-alpha.15-win-x64-setup.exe` | 122,563,314 B |
| Windows | `win-unpacked/` | 79 files, 378,659,890 B total (`vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe` 2,260,480 B) |
| Linux | `VirtualDesktopMCP-26.0.0-alpha.15-linux-x86_64.AppImage` | 127,327,360 B |
| Linux | `linux-unpacked/` | 74 files, `du -sb` 291,126,930 B, file-size sum 291,110,546 B (`vdmcp-harness` 824,024 B, `vdmcp-mcp` 2,187,800 B) |

Note: Windows packaging initially stalled downloading Electron 45.8.2; it was produced with `npx electron-builder --win --config.electronDist=node_modules/electron/dist` reusing the already-installed Electron. Windows installers are not code-signed.
