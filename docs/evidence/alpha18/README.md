# Alpha 18 evidence — history export (JSON / CSV) + SSE server notifications

Version `26.0.0-alpha.18` (branch `v26.0`). Feature record: `_devdocs/alpha18-history-export-sse-notifications.md`.

Alpha 18 adds two things: (1) the task-console history panel exports the whole persisted store as JSON or CSV via main-process IPC, and (2) `GET /mcp` on the shared Streamable HTTP transport opens a per-session SSE stream where the harness pushes `notifications/vdmcp/task` and `notifications/vdmcp/cap`. The history prelude (`prelude-task-history-e2e.js`) now also clicks 「导出 JSON」 / 「导出 CSV」 during `verify` while a filter is active (only one row visible) and asserts the inline result note, counts and paths; the outer checks below validate the written files.

## Windows 11 real machine (Electron 45.8.2)

Dev build (`scripts/smoke.mjs`), release `target\release` binaries, store `%TEMP%\vdmcp-a18-history.json`, export dir `%TEMP%\vdmcp-a18-exports`:

- `state-history-record.png` / `.json` / `.log` — `ok:true`, `phase:"record"`: task A (`launch + sleep 700 + scan`) → 「历史 A：通过的计划 … 完成 3/3」; task B (`launch + expect` missing text) → 「历史 B：失败的计划 … 失败 · 第 2 步 expect」 with the real error line; refresh adds no duplicates.
- `state-history-verify.png` / `.json` / `.log` — fresh process, light theme, `ok:true`; restored 2 rows / `今天` header / error line; state filters, text filters (incl. error text), then 「导出 JSON」 → `task-history-*.json` and 「导出 CSV」 → `task-history-*.csv` while the filter still shows only B; inline note shows the filename and 「2 条」; filter state unchanged; collapse/expand passes.
- `state-history-verify-dark.png` / `.json` / `.log` — same checks in the dark theme, `ok:true` (no export click in this mode).
- `state-history-clear.png` / `.json` / `.log` — `ok:true`; history cleared and `%TEMP%\vdmcp-a18-history.json` removed; exported files in the export dir are untouched.
- `win-dev-export.json` / `.csv` + `win-dev-history-export-files.json` — the two files written by this run; independent check `ok:true`: JSON `version:1, count:2`, entries newest-first (B then A), B `failed_step.error` matches the real `expect` error, A `failed_step:null`; CSV has UTF-8 BOM, CRLF, 13-column header, 2 rows, `failed_op=expect` + quoted/escaped `failed_error` for B, empty failed columns for A, `day = recorded_at UTC date part`.
- `regression-summary.json` — 9 older preludes re-run on the same build, all exit 0 with `ok:true`: `prelude-e2e`, `prelude-live-e2e`, `prelude-attach-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-task-branches-e2e`, `prelude-tasks-parallel-e2e`, `prelude-tasks-polish-e2e` (`VDMCP_HARNESS_MAX_RUNNING=2`), `prelude-state-cap-e2e` (`VDMCP_HARNESS_MAX_RUNNING=1`).

Packaged build (`monitor\release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox`, bundled `resources\bin`, own store `%TEMP%\vdmcp-a18-history-packaged.json`, export dir `%TEMP%\vdmcp-a18-exports-packaged`):

- `packaged-history-record.*` / `packaged-history-verify.*` / `packaged-history-clear.*` — all exit 0 / `ok:true`; record creates both real history rows, verify restores them and writes both exports, clear removes the store.
- `win-packaged-export.json` / `.csv` + `win-packaged-history-export-files.json` — `ok:true`, same assertions as dev.
- `packaged-win-env.*` — env probe: `appVersion: "26.0.0-alpha.18"`, `electron: "45.8.2"`, `chrome: "156.0.8078.159"`, `node: "24.24.0"`, `packaged: true`, `serverPath` / `harnessPath` inside `win-unpacked\resources\bin`.

Silently installed copy (`setup.exe /S /D=%TEMP%\vdmcp-a18-install`):

- `installed-history-verify.*` — reads a real recorded store copy (`%TEMP%\vdmcp-a18-history-installed.json`, B + A created by the dev build) through the installed `VirtualDesktopMCP.exe`; `ok:true`, both exports written.
- `win-installed-export.json` / `.csv` + `win-installed-history-export-files.json` — `ok:true`, same file checks.
- Uninstall: `Uninstall VirtualDesktopMCP.exe /S` exit 0, install directory removed, 0 residual `VirtualDesktopMCP*` / `vdmcp-*` processes.

## Harness SSE — real binaries (`monitor/scripts/verify-harness-sse.mjs`)

The script launches `vdmcp-harness --http 127.0.0.1:0 --no-private-desktop`, initializes a session, opens `GET /mcp` with `Accept: text/event-stream`, and drives real MCP `tools/call` requests over `POST /mcp` while collecting SSE frames:

- `linux-harness-sse.json` — Linux release binary `26.0.0-alpha.18`, `ok:true`: `: connected`, second concurrent GET → `409`, `vd_task_set_max_running {max_running:1}` → `notifications/vdmcp/cap {max_running:1, running_count:0}`, `DELETE` → `204` and SSE EOF.
- `win-harness-sse.json` — Windows release `target\release\vdmcp-harness.exe` with `--tasks`, `ok:true`: one real task (`vd_task_start` → `vd_task_run {wait:false}` with two `sleep` steps). 9 SSE frames total: cap(1), `started`, `running`, `progress` step 0 (`sleep`, ok, 350 ms), `progress` step 1 (`sleep`, ok, 250 ms), `finished` (`last_run: {executed:2,total:2,ok:true}`), `renamed` (`goal: "Alpha18 SSE 重命名"`), `closed` (`task` omitted), cap(2); concurrent GET 409, SSE EOF after DELETE, stream still alive after the task lifecycle.
- `win-packaged-harness-sse.json` — same `--tasks` run against the bundled `win-unpacked\resources\bin\vdmcp-harness.exe`, `ok:true`, identical 7 task events + caps in order.

## Linux VM (xvfb, Electron 45.8.2)

Target desktop apps are Windows-only, so the Linux monitor runs exercise the full read-only `verify` phase with a seeded two-entry store (B = today with error; A = yesterday; `VDMCP_MONITOR_HISTORY_FILE` + `VDMCP_MONITOR_EXPORT_DIR`):

- `linux-history-verify.png` / `.json` / `.log` — dev build via `xvfb-run -a node scripts/smoke.mjs --prelude scripts/prelude-task-history-e2e.js --target linux-verify --mode verify`; `ok:true`, `version 26.0.0-alpha.18`; restore + filters + JSON/CSV export all pass, filter state unchanged (1 row still visible).
- `linux-export.json` / `.csv` + `linux-history-export-files.json` — exported files; independent check `ok:true` (JSON 2 entries, B error preserved, A null; CSV BOM + CRLF + 13 columns + 2 rows).
- `packaged-linux-history-verify.png` / `.json` / `.log` — `monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox`, `ok:true`, same assertions.
- `packaged-linux-export.json` / `.csv` + `packaged-linux-history-export-files.json` — `ok:true`.

## Packages measured

| Platform | Artifact | Size |
|---|---|---|
| Windows | `VirtualDesktopMCP-26.0.0-alpha.18-win-x64-setup.exe` | 122,602,606 B |
| Windows | `win-unpacked/` | 79 files, 378,817,197 B (`vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B) |
| Linux | `VirtualDesktopMCP-26.0.0-alpha.18-linux-x86_64.AppImage` | 127,384,743 B |
| Linux | `linux-unpacked/` | 74 files, `du -sb` 291,257,219 B, file-size sum 291,240,835 B (`vdmcp-harness` 892,256 B, `vdmcp-mcp` 2,226,304 B) |

Unit tests: `npm test` 28/28 (24 previous + 4 Alpha 18 export cases); `cargo test --workspace` green — core 7, harness lib 9 (+1 cap SSE), harness parallel 11, vdmcp-http 8 (+1 SSE push/heartbeat/409/DELETE), vdmcp-mcp 10, vdmcp-uia stub 6 (51 total). Release binaries report `26.0.0-alpha.18` on both Windows and Linux.