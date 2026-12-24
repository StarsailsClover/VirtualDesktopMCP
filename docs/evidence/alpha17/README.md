# Alpha 17 evidence — task history failure reasons and day grouping

Version `26.0.0-alpha.17` (branch `v26.0`). Feature record: `_devdocs/alpha17-history-failure-reason-day-groups.md`.

`monitor/scripts/prelude-task-history-e2e.js` is still run as separate processes sharing one history store (`VDMCP_MONITOR_HISTORY_FILE`), so every phase is a real restart of the monitor and its harness. Alpha 17 extends the prelude: the failed history row must show the real error text and the list must be grouped by local day.

| phase | what it proves |
|---|---|
| `record` | task A (`launch + sleep 700 + scan`) → 「历史 A：通过的计划 … 完成 3/3」; task B (`launch + expect` missing text) → 「历史 B：失败的计划 … 失败 · 第 2 步 expect」 plus the real error line `no control shows text "Alpha16-不存在的控件文本"`; one `今天` day header; repeated 刷新状态 / polling adds no duplicates |
| `verify` / `verify-dark` | fresh process, zero live tasks: both rows restored from disk; failed row keeps the error line; `今天` header present; 失败 → only B, 已完成 → only A; text filter 「历史 A」 → only A; **text filter 「no control shows text」 → only B**; collapse / expand works (read-only) |
| `clear` | fresh process: 2 rows still there → 清空 → count 0, panel gone, `history.list()` empty; store file removed from disk |

## Windows 11 real machine (Electron 45.8.2)

Dev build (`scripts/smoke.mjs`), release `target\release` binaries, store `%TEMP%\vdmcp-a17-history.json`:

- `state-history-record.png` / `.json` / `.log` — `ok:true`, `phase:"record"`: A `task-1` complete 3/3; B `task-2` failed at step 2 `expect` with `failed_step.error = no control shows text "Alpha16-不存在的控件文本"`, `days:["今天"]`, one error line; refresh adds no duplicates.
- `state-history-verify.png` / `.json` / `.log` — fresh process, light theme, `ok:true`: restored 2 rows / 1 day header `今天` / 1 error line; state + text filters (including the error-message filter) and collapse/expand pass.
- `state-history-verify-dark.png` / `.json` / `.log` — same in dark theme, `ok:true`.
- `state-history-clear.png` / `.json` / `.log` — `ok:true`; `after: {count: 0, listed: 0}`; `%TEMP%\vdmcp-a17-history.json` no longer exists afterwards.
- `regression-summary.json` — 9 older preludes re-run on the same build, all exit 0 and `ok:true`: `prelude-e2e`, `prelude-live-e2e`, `prelude-attach-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-task-branches-e2e`, `prelude-tasks-parallel-e2e`, `prelude-tasks-polish-e2e` (`VDMCP_HARNESS_MAX_RUNNING=2`), `prelude-state-cap-e2e` (`VDMCP_HARNESS_MAX_RUNNING=1`).

Packaged build (`monitor\release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox`, bundled `resources\bin` binaries, own store `%TEMP%\vdmcp-a17-history-packaged.json`):

- `packaged-history-record.*` / `packaged-history-verify.*` / `packaged-history-clear.*` — all exit 0 / `ok:true`; record shows the real error line and `今天`; verify from a fresh process restores both rows and the error line; clear removes the store file.
- `packaged-win-env.*` — env probe: `appVersion: "26.0.0-alpha.17"`, `electron: "45.8.2"`, `packaged: true`, `serverPath` / `harnessPath` inside `win-unpacked\resources\bin`.

Silently installed copy:

- `installed-history-verify.*` — installed with `setup.exe /S /D=%TEMP%\vdmcp-a17-install`; reads a copy of the real recorded store (`%TEMP%\vdmcp-a17-history-installed-verify.json`: B today + error, A today) through the installed `VirtualDesktopMCP.exe`; `ok:true`, restored 2 rows with the error line and `今天` header. Then `Uninstall VirtualDesktopMCP.exe /S` exit 0, install directory removed, 0 residual `VirtualDesktopMCP*` / `vdmcp-*` processes.

## Linux VM (xvfb, Electron 45.8.2)

The target desktop app is Windows-only, so the Linux runs exercise the full read-only `verify` phase with a seeded two-entry store whose shape matches a real recording (B = today with the error; A = yesterday; same `VDMCP_MONITOR_HISTORY_FILE` for both runs):

- `linux-history-verify.png` / `.json` / `.log` — dev build via `xvfb-run -a node scripts/smoke.mjs --prelude scripts/prelude-task-history-e2e.js --target linux-verify --mode verify`, `ok:true`: `restored.days = ["今天","昨天"]`, `restored.errors = ["no control shows text \"Alpha16-不存在的控件文本\""]`; rows, filters and collapse/expand pass through the real preload → IPC → main-process store → renderer path.
- `packaged-linux-history-verify.png` / `.json` / `.log` — `monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox`, `ok:true`, same two rows and two day groups.

## Packages measured

| Platform | Artifact | Size |
|---|---|---|
| Windows | `VirtualDesktopMCP-26.0.0-alpha.17-win-x64-setup.exe` | 122,568,017 B |
| Windows | `win-unpacked/` | 79 files, 378,690,405 B (`vdmcp-harness.exe` 807,936 B, `vdmcp-mcp.exe` 2,260,480 B) |
| Linux | `VirtualDesktopMCP-26.0.0-alpha.17-linux-x86_64.AppImage` | 127,335,445 B |
| Linux | `linux-unpacked/` | 74 files, `du -sb` 291,144,794 B, file-size sum 291,128,410 B (`vdmcp-harness` 826,136 B, `vdmcp-mcp` 2,187,800 B) |

Unit tests: `npm test` 24/24 (17 previous + 6 Alpha 16 + 1 Alpha 17); `cargo test --workspace` green (core 7, harness 8 + 11, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6). Release binaries report `26.0.0-alpha.17`.