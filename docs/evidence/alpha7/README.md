# Alpha 7 evidence — Attach to a Harness task desktop & manual takeover

The monitor now lists Harness task desktops in the left rail, attaches to one from its **own**
`vdmcp-mcp` session (`vd_attach`), previews it on the centre stage and lets a human take over.
Path: `React → window.vdmcp.call("attach") → IPC vdmcp:call (whitelist) → McpStdioClient(vdmcp-mcp)
→ vdmcp-mcp.exe (this session) → Desktop::open(vdmcp-<pid>-<n>) → OpenDesktopW`.

| file | what it shows | where |
| --- | --- | --- |
| `live-attach-light.png` / `.json` | Light theme. 任务 tab: 6-step plan runs `6/6 ok` on `task-1` (`vdmcp-25220-0`, probe at `Count: 1`); the rail's 任务桌面 · Harness group listed the desktop, 附着 attached it (`attached: ["vdmcp-25220-0"]`, rail shows a `附着` badge, `Harness` owner, 3 窗口). Centre stage previews `VDMCP Target` 480×320 with `Count: 2`; Controls tab shows 4 controls with `Increment` picked; Inspector shows `Increment · Button #2 · 100` and `invoke · 界面已变化`; snapshot: `selected_desktop = vdmcp-25220-0`, `shot_seq = 2`, `controls = 4`. | Windows 11, 125% scaling, Electron 45.8.2 |
| `live-attach-dark.png` / `.json` | Same flow in dark theme on `vdmcp-36956-0` (`shot_seq 1→2`, `Count: 2`, `invoke · 界面已变化`). | Windows 11, 125% scaling |

## Flow (prelude `monitor/scripts/prelude-attach-e2e.js`, real DOM clicks only)

1. 任务 tab → fill goal and a 6-step plan (`launch` → `windows` → `scan` → `find Increment` →
   `act invoke Increment` → `expect kind:text "Count: 1"`) → 开始任务 → 运行计划 → `6/6 ok`.
2. The rail's **任务桌面 · Harness** group lists `vdmcp-…` (from `vd_task_status {}` after the
   task started) → click 附着 (`data-action="attach-task"`).
3. `vd_attach` runs in the monitor's own session → tab switches to 控件 → `vd_status` →
   `selectDesktop`: `vd_windows` (visible, non-empty windows only) → `vd_screenshot` (largest
   first). Asserted: `selected_desktop == task desktop`, `attached` contains it, `windows > 0`,
   `shot 480×320`.
4. Manual takeover through the monitor session: 扫描 (dock) → 4 controls → click the `Increment`
   row → 查找 → 调用 Invoke → `invoke · 界面已变化`. Asserted: stage screenshot refreshed
   (`shot_seq` grew) and its content now reads `Count: 2`.

Prelude steps (light): `tab:task`, `click:task-start`, `task-started:vdmcp-25220-0`,
`click:task-run`, `task-run:6/6:ok`, `rail-task-listed`, `click:attach-task`,
`attached:vdmcp-25220-0:win=3:shot=480x320`, `click:scan`, `scan:4`, `pick:Increment`,
`click:find`, `click:invoke`, `takeover:invoke · 界面已变化`, `shot_seq:1->2`. Dark adds
`theme:dark` in front.

## Bug caught by the first real-machine run (`4ed8398`)

`vd_windows` returned 9 windows on the task desktop — the first was an invisible `Tooltip`
(plus IME/TSF/hook helpers), and `PrintWindow` on it failed, so the stage showed “还没有画面”
with the title `Tooltip`. `vdmcp-core` now exposes `Desktop::visible_windows()` /
`is_visible_window` (`visible && width > 0 && height > 0`); `vd_windows`, `vd_status` and
`vd_attach` use it, while `resolve_window` / `windows_of` / `wait_for_window` keep the raw list.
The monitor also sorts windows by area descending so the main window leads the tabs.

## Regression on the same machine

- `vdmcp.exe desktop mcp-smoke --server vdmcp-mcp.exe --target vdmcp-target.exe` → PASS
- `vdmcp.exe desktop harness-smoke --harness vdmcp-harness.exe --target vdmcp-target.exe` → PASS
- `node scripts/smoke.mjs --prelude scripts/prelude-task-branches-e2e.js --mode light` (temp
  output) → PASS (failure branch, exhausted plan, reload, single-step ×3, task screenshot)
- Process check 1–2 s after each run: no `electron` / `vdmcp*` / `vdmcp-target` processes.

## Reproduce

```powershell
cd monitor
npm run build
node scripts/smoke.mjs --out ..\docs\evidence\alpha7\live-attach-light.png `
  --prelude scripts\prelude-attach-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light --delay 3200
node scripts/smoke.mjs --out ..\docs\evidence\alpha7\live-attach-dark.png `
  --prelude scripts\prelude-attach-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark --delay 3200
```

## Notes

- Smoke cleanup closes tasks via `vd_task_close` first, then the monitor-side handle is detached
  by the existing `vd_status` → `vd_close_desktop` fallback (on an attached desktop this only
  detaches), so the desktop object is destroyed once both handles are gone.
- The probe reports 3 visible windows (`VDMCP Target` + two untitled helper windows that carry
  `WS_VISIBLE`); the untitled ones remain as `（无标题）` tabs, harmless.
- `vd_close_desktop` on an attached desktop never kills harness-launched processes and never
  destroys the desktop; the owner (`vd_task_close`) still does.