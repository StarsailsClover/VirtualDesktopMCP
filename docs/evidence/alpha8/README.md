# Alpha 8 evidence — Studio monitor shell

The monitor was rebuilt around one calm surface: a 232 px sidebar, a full-width
stage, a bottom dock, an on-demand actions drawer and a `Ctrl K` command
palette. No backend behaviour changed; version `26.0.0-alpha.8`. Design record:
`_devdocs/alpha8-monitor-redesign.md`.

Captured on Windows 11 (10.0.28020, 125% scaling), Electron 45.8.2, real
`vdmcp.exe` / `vdmcp-mcp.exe` / `vdmcp-harness.exe` / `vdmcp-target.exe` built
from this commit's workspace. Every run is driven only by real DOM events
through `monitor/scripts/smoke.mjs --prelude …`; snapshots come from
`window.__VDMCP_SMOKE__` and the smoke cleans up its tasks/desktops.

| file | prelude | what it shows |
| --- | --- | --- |
| `main-light.png` / `.json` | `prelude-e2e.js` | Light. Sidebar `新建私有桌面` → `.desktop-item.is-active`; 操作 drawer (`actions_open: true`) → 启动程序 → target window 480×320 on the stage; close drawer → dock scan 4 controls → pick `Increment` → find → invoke → `界面已变化`, `shot_seq 1→2`; `panels: 0`. |
| `main-dark.png` / `.json` | `prelude-e2e.js` | Same flow in dark; ends with the 活动 tab open in the dock. |
| `attach-light.png` / `.json` | `prelude-attach-e2e.js` | Light. Task tab → 6-step plan `6/6 ok` (`Count: 1`) → sidebar 任务桌面 lists the desktop → 附着 → `vd_attach` from the monitor's own session → stage previews `VDMCP Target` 480×320, `attached: ["vdmcp-…"]`; dock scan 4 → pick `Increment` → find → invoke → `界面已变化`, `shot_seq 1→2`; drawer closed for a clean final shot. |
| `attach-dark.png` / `.json` | `prelude-attach-e2e.js` | Same attach & takeover flow in dark. |
| `palette-light.png` / `.json` | `prelude-palette-e2e.js` (new) | `Ctrl K` opens the palette (input focused) → `新建` → `Enter` creates and selects a desktop → `Ctrl K` → `启动程序` → drawer opens with `#vdmcp-launch-path` focused → launch → scan → pick `Increment` → find → invoke → `界面已变化` → `Esc` closes drawer → `Ctrl K` reopens with empty query and ≥ 6 commands (`palette_open: true`). |
| `palette-dark.png` / `.json` | `prelude-palette-e2e.js` | Same palette flow in dark. |
| `task-light.png` / `.json` | `prelude-task-e2e.js` | Light. Task tab: fill goal + 6-step plan → 开始任务 → 运行计划 → `6/6 ok`, task screenshot 480×320, step history; final state `task.state: open`, `cursor: 6`. |
| `task-dark.png` / `.json` | `prelude-task-e2e.js` | Same task console in dark. |
| `task-branches-light.png` / `.json` | `prelude-task-branches-e2e.js` | Regression: failing plan stops at `#4/4 expect` → 下一步 on an exhausted plan → renderer reload → 刷新状态 recovers `task-2` → 下一步 ×3 → 任务截屏 480×320 (`cursor: 3`). |

Snapshot schema (all `.json`): `title`, `theme`, `bridge`, `selected_desktop`,
`attached`, `tasks`, `windows`, `shot {width,height}`, `shot_seq`, `controls`,
`task {task_id, desktop, state, step_count, ok_count, failed_count, cursor,
last_run, shot}`, `panels` (expected `0`), `actions_open`, `palette_open`,
`version` (`26.0.0-alpha.8`).

## Other checks in the same run

- `npm run build` (`tsc --noEmit && vite build`) — pass.
- `npm test` — 15/15.
- `vdmcp.exe desktop mcp-smoke --server … --target …` — PASS.
- `vdmcp.exe desktop harness-smoke --harness … --target …` — PASS.

Note on toolchains: on this Windows host the default `windows-gnu` toolchain's
`dlltool` fails to create import libraries (`CreateProcess` on `--temp-prefix
kernel32.dll:`), so the workspace was built with `cargo +stable-x86_64-pc-windows-msvc
build --workspace`, which finished in 21 s and produced the `alpha.8` binaries.