# Alpha 6 evidence — Monitor task console (`vd_task_*`)

The monitor now also drives the built-in `vdmcp-harness` MCP server from a **任务 (Task)** tab.
Every action still goes through the frozen bridge: `React → window.vdmcp.task → IPC vdmcp:task
(whitelisted op) → McpStdioClient(vdmcp-harness) → vdmcp-harness.exe → inner vdmcp-mcp.exe`.

| file | what it shows | where |
| --- | --- | --- |
| `live-task-light.png` / `.json` | Real-machine E2E, light theme: switch to 任务 tab, fill goal and a 6-step plan (`launch` → `windows` → `scan` → `find Increment` → `act invoke Increment` → `expect kind:text "Count: 1"`), click 开始任务 (`task-1` on private desktop `vdmcp-34912-0`), click 运行计划 → `上次运行 6/6 步 · 全部通过`, click 任务截屏 → 480×320 task screenshot with `Count: 1`, step history (`#1 launch 278 ms 成功`, `#2 windows 0 ms 成功`, …). | Windows 11, 125% scaling, Electron 45.8.2 |
| `live-task-dark.png` / `.json` | Same flow in dark theme, then switches to the 活动 tab: 3 task log rows — 任务截屏 480×320 / 任务计划完成 6/6 步 / 任务 task-1 已开始（私有桌面 vdmcp-25300-0）. | Windows 11, 125% scaling |
| `live-task-branches-light.png` / `.json` | Branch run, light theme: after a failing plan (`expect "Count: 2"` fails at `#4/4`), an exhausted-plan click, a **window reload** and 刷新状态 recovery, a fresh task was stepped three times with 下一步 (`launch` → `scan` → `act Invoke`), then 任务截屏. Final state: runline `上一步 #3 act · 成功（700 ms）`, task screenshot 480×320 with `Count: 1`, history `#1 launch 298 ms 成功`, `#2 scan 49 ms 成功`, status chips `task-2` / `vdmcp-12844-1` / 步骤 3 · 成功 3 · 失败 0. | Windows 11, 125% scaling, Electron 45.8.2 |
| `live-task-branches-dark.png` / `.json` | Same branch flow in dark theme (runline `上一步 #3 act · 成功（696 ms）`, screenshot `Count: 1`). | Windows 11, 125% scaling |

## Branch-coverage run (second pass, same Alpha 6)

`scripts/prelude-task-branches-e2e.js` runs inside the real renderer in two phases (only DOM clicks / input events):

1. **Failure branch** — 开始任务, then 运行计划 with `[launch, scan, act Invoke Increment, expect kind:text "Count: 2"]`. The probe reaches `Count: 1`, so `#4 expect` fails: harness returns `isError` with the JSON payload, the console shows the error banner `计划在第 4 步（expect）失败：no control shows text "Count: 2"`, runline `上次运行止于 #4/4 步 · expect：…` (class `is-err`), cursor = 4. Asserted in the prelude.
2. **Exhausted plan** — 下一步 after the plan is consumed → `计划已经执行完毕，没有下一步`, cursor stays 4.
3. The prelude then returns `{ reload: { delay: 1400 } }`; `main.cjs` reloads the window and re-runs the prelude (smoke-only handshake, capped at 3 reloads, `smoke.mjs` timeout raised to 180 s).
4. **Status recovery** — after the reload the renderer state is empty while the main-process harness still holds the task. 刷新状态 (no task id) lists tasks and adopts the first one: `task-1` on `vdmcp-12844-0`, 步骤 4 · 成功 3 · 失败 1, window + pid chips filled, history rows `#1 launch 560 ms 成功`, `#2 scan 220 ms 成功`, `#3 act 798 ms 成功`, `#4 expect 33 ms no control shows text "Count: 2"`.
5. **Single-step** — 关闭任务, start a fresh task, then 下一步 ×3: runlines `上一步 #1 launch · 成功（298 ms）`, `上一步 #2 scan · 成功（49 ms）`, `上一步 #3 act · 成功（700 ms）`; 任务截屏 → 480×320 with `Count: 1`.
6. Dark run repeats the same flow with `--mode dark`; both runs ended with no residual `electron` / `vdmcp*` / `vdmcp-target` processes. The original `prelude-task-e2e.js` flow (`6/6 全部通过`) was re-run as a regression after the `main.cjs` smoke change and still passes.

Bug found by this run (fixed in `9360d5a`): `vd_task_step` did not return `index`, so the monitor's 上一步 runline rendered `#NaN`. The harness now includes `index` in the step payload, and the monitor falls back to `cursor` when it is missing.

```powershell
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-branches-light.png `
  --prelude scripts\prelude-task-branches-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light --delay 3200
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-branches-dark.png `
  --prelude scripts\prelude-task-branches-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark --delay 3200
```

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
- All task-console paths are now covered by live E2E: the 6-step plan run (`prelude-task-e2e.js`)
  and — in `prelude-task-branches-e2e.js` — the failure branch, the exhausted-plan 下一步, 刷新状态
  recovery after a renderer reload, and 下一步 single-step execution. A `vd_task_step` failure
  (`isError` JSON → step-failed runline) is still only covered in the run path; the step failure
  parsing shares `parseToolPayload` with `handleRun`.
- `npm test` — 15 `node:test` cases against `tests/fixtures/fake-mcp.cjs` (13 from Alpha 5 plus
  `resolveHarnessPath` and second-identity handshake checks) pass on Linux and Windows.