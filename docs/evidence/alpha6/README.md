# Alpha 6 evidence — Monitor task console (`vd_task_*`)

The monitor now also drives the built-in `vdmcp-harness` MCP server from a **任务 (Task)** tab.
Every action still goes through the frozen bridge: `React → window.vdmcp.task → IPC vdmcp:task
(whitelisted op) → McpStdioClient(vdmcp-harness) → vdmcp-harness.exe → inner vdmcp-mcp.exe`.

| file | what it shows | where |
| --- | --- | --- |
| `live-task-light.png` / `.json` | Real-machine E2E, light theme: switch to 任务 tab, fill goal and a 6-step plan (`launch` → `windows` → `scan` → `find Increment` → `act invoke Increment` → `expect kind:text "Count: 1"`), click 开始任务 (`task-1` on private desktop `vdmcp-34912-0`), click 运行计划 → `上次运行 6/6 步 · 全部通过`, click 任务截屏 → 480×320 task screenshot with `Count: 1`, step history (`#1 launch 278 ms 成功`, `#2 windows 0 ms 成功`, …). | Windows 11, 125% scaling, Electron 45.8.2 |
| `live-task-dark.png` / `.json` | Same flow in dark theme, then switches to the 活动 tab: 3 task log rows — 任务截屏 480×320 / 任务计划完成 6/6 步 / 任务 task-1 已开始（私有桌面 vdmcp-25300-0）. | Windows 11, 125% scaling |

## How the live evidence was produced

`scripts/prelude-task-e2e.js` runs inside the real renderer and only **clicks real DOM elements**
and fills real inputs (`[data-action="tab-task"]`, `#vdmcp-task-goal`, `#vdmcp-task-plan`,
`[data-action="task-start"]`, `[data-action="task-run"]`, `[data-action="task-shot"]`,
`[data-action="tab-activity"]`). It never calls the bridge directly.

Light steps returned by the prelude: `tab:task`, `click:task-start`, `task-started`,
`click:task-run`, `task-run:6/6:ok`, `click:task-shot`, `task-shot`.
Dark adds `theme:dark` in front and `tab:activity` at the end.

```powershell
cd monitor
npm install
npm run build
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-light.png `
  --prelude scripts\prelude-task-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light --delay 3200
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-dark.png `
  --prelude scripts\prelude-task-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark --delay 3200
```

Smoke cleanup first lists open tasks via the harness (`vd_task_status`) and closes each with
`vd_task_close`, then falls back to the monitor's own `vd_status` / `vd_close_desktop`, then stops
both MCP clients. A process check after the dark run showed 0 `electron` / `vdmcp*` / `vdmcp-target`
processes (2 within the first 0.5 s while shutdown settled).

## Notes

- The task console keeps its own status, screenshot and history: the task's desktop is owned by the
  harness's inner `vdmcp-mcp` and is **not** listed by the monitor's own `vdmcp-mcp` session, so the
  left rail and centre stage stay on the monitor session (empty state in these screenshots). This is
  a known boundary, recorded in README, ARCHITECTURE and `_devdocs/alpha6-task-console.md`.
- Not covered by the live E2E (code paths only): the 下一步 button (`vd_task_step`), 刷新状态
  recovering the first task from the list when no task id is held, and the failure branch
  (`isError` JSON payload → “卡在第 N 步”).
- `npm test` — 15 `node:test` cases against `tests/fixtures/fake-mcp.cjs` (13 from Alpha 5 plus
  `resolveHarnessPath` and second-identity handshake checks) pass on Linux and Windows.