# Alpha 16 evidence — persisted task history across monitor restarts

Version `26.0.0-alpha.16` (branch `v26.0`). Feature record: `_devdocs/alpha16-task-history-persistence.md`.

The prelude `monitor/scripts/prelude-task-history-e2e.js` is run in separate processes that share one history store (`VDMCP_MONITOR_HISTORY_FILE`), so every phase is a real restart of the monitor and of its spawned `vdmcp-harness`:

| phase | what it proves |
|---|---|
| `record` | task A (`launch + sleep 700 + scan`) finishes → 「历史 A：通过的计划 … 完成 3/3」; task B (`launch + expect` missing text) fails → 「历史 B：失败的计划 … 失败 · 第 2 步 expect」; newest first; repeated 刷新状态 / polling adds no duplicates |
| `verify` / `verify-dark` | fresh process, zero live tasks: both rows restored from disk; state filter 失败 → only B, 已完成 → only A; text filter 「历史 A」 → only A; collapse / expand works (read-only) |
| `clear` | fresh process: 2 rows still there → 清空 → count 0, panel gone, `history.list()` empty; the store file is removed from disk |

## Windows 11 real machine (Electron 45.8.2)

- `state-history-record.png` / `.json` / `.log` — dev build (`scripts/smoke.mjs`), release `target\release` binaries, history file `%TEMP%\vdmcp-a16-history.json`, `ok:true`. Store on disk after the run: 2 entries:
  - `task-2 | 历史 B：失败的计划 | ok=false | 2/2 | failed_step 1:expect | vdmcp-15652-0`
  - `task-1 | 历史 A：通过的计划 | ok=true | 3/3 | failed_step — | vdmcp-40916-0`
- `state-history-verify.png` / `.json` / `.log` — fresh process, light theme, `ok:true`: restored 2 rows, failed → B only, completed → A only, text filter, collapse/expand.
- `state-history-verify-dark.png` / `.json` / `.log` — same in the dark theme, `ok:true`.
- `state-history-clear.png` / `.json` / `.log` — fresh process: restored 2 rows → 清空 → `after: {count: 0, listed: 0}`; `%TEMP%\vdmcp-a16-history.json` no longer exists afterwards.
- `packaged-history-record.*` / `packaged-history-verify.*` / `packaged-history-clear.*` — packaged `win-unpacked\VirtualDesktopMCP.exe` (bundled `resources\bin` binaries, no `VDMCP_*_SERVER` overrides) driving its own separate store `%TEMP%\vdmcp-a16-history-packaged.json`: record `ok:true`, fresh-process verify `ok:true`, clear `ok:true` and store removed.
- `installed-history-verify.*` — silently installed copy (`setup.exe /S /D=…\vdmcp-a16-install`) reading the packaged run's two-entry store (`%TEMP%\vdmcp-a16-history-installed.json`): `ok:true`; then `Uninstall VirtualDesktopMCP.exe /S` exit 0, install directory removed, no residual `VirtualDesktopMCP.exe` / `vdmcp-*.exe` processes.
- `packaged-win-env.png` / `.json` / `.log` — packaged env probe: `appVersion 26.0.0-alpha.16`, `electron 45.8.2`, `packaged: true`, `serverPath` / `harnessPath` inside `win-unpacked\resources\bin`.
- `regression-summary.json` — 9 older preludes re-run on the same build, all exit 0 and `ok:true`: `prelude-e2e`, `prelude-live-e2e`, `prelude-attach-e2e`, `prelude-palette-e2e`, `prelude-task-e2e`, `prelude-task-branches-e2e`, `prelude-tasks-parallel-e2e`, `prelude-tasks-polish-e2e` (`VDMCP_HARNESS_MAX_RUNNING=2`), `prelude-state-cap-e2e` (`VDMCP_HARNESS_MAX_RUNNING=1`).

## Linux VM (xvfb, Electron 45.8.2)

The target desktop app is Windows-only, so the Linux runs exercise the read-only `verify` phase with a seeded two-entry store whose shape matches a real recording (set `VDMCP_MONITOR_HISTORY_FILE` to a copy of the seed):

- `linux-history-verify.png` / `.json` / `.log` — dev build via `xvfb-run node scripts/smoke.mjs --prelude scripts/prelude-task-history-e2e.js --mode verify`, `ok:true`: restored rows 「历史 B：失败的计划 … 失败 · 第 2 步 expect」 / 「历史 A：通过的计划 … 完成 3/3」, filters and collapse/expand pass through the real preload → IPC → main-process store → renderer path.
- `packaged-linux-history-verify.png` / `.json` / `.log` — `monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` with the same prelude, `ok:true`.

## Packages measured

| Platform | Artifact | Size |
|---|---|---|
| Windows | `VirtualDesktopMCP-26.0.0-alpha.16-win-x64-setup.exe` | 122,566,482 B |
| Windows | `win-unpacked/` | 79 files, 378,675,479 B (`vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe` 2,260,480 B) |
| Linux | `VirtualDesktopMCP-26.0.0-alpha.16-linux-x86_64.AppImage` | 127,331,303 B |
| Linux | `linux-unpacked/` | 74 files, `du -sb` 291,140,529 B, file-size sum 291,124,145 B (`vdmcp-harness` 824,008 B, `vdmcp-mcp` 2,187,800 B) |

Unit tests: `npm test` 23/23 (17 previous + 6 new in `monitor/tests/task-history.test.mjs`); `cargo test --workspace` green (core 7, harness 8 + 11, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6). Release binaries report `26.0.0-alpha.16`.