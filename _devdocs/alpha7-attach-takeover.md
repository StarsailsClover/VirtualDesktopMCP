# Alpha 7 — Cross-session attach & manual takeover

Status: **done** (2026-12-21, `v26.0.0-alpha.7`)

## Goal

Let the Electron monitor join the desktop a `vdmcp-harness` task is working on,
show it on the centre stage and let a human take over — while the harness
remains the owner and the Task tab stays the orchestrator.

## Protocol (Rust)

| Layer | Change |
| --- | --- |
| `vdmcp-core` | `Desktop::open(name)` → `OpenDesktopW(PCWSTR(name), 0, false, DESKTOP_ALL_ACCESS)`, then `verify()` reads the name back from the handle. `is_vdmcp_desktop_name(name)` accepts only `vdmcp-<digits>-<digits>`. `Desktop::visible_windows()` / `is_visible_window` keep `visible && w > 0 && h > 0`. Stub returns `Unsupported`. |
| `vdmcp-mcp` | `vd_attach {desktop}` (tool 13). Refuses names outside the scheme, refuses desktops already managed by the session, opens + verifies, pushes `ManagedDesktop { desktop, pids: [], attached: true }`, returns `{ok, desktop, qualified_name, verified, attached: true, windows}`. `vd_status` / `vd_list` include `attached`. `vd_close_desktop` on an attached desktop kills only pids this session launched there (normally none) and drops the handle — the desktop and harness processes survive (`detached: true`). `vd_windows` / `vd_status` count only `visible_windows()`. `resolve_window` still validates against raw `windows()` of every managed desktop (attached included). `initialize.instructions` mentions `vd_attach`. |
| `vdmcp-harness` | Unchanged. `vd_task_start` / `vd_task_status` already return `desktop` (`vdmcp-<inner pid>-<n>` when no custom name was passed); `vd_task_close` kills the harness-launched processes and closes the harness's handle. |

### Why attach is safe to expose

- Attaching requires the desktop to exist in the caller's window station
  (`WinSta0`, same user / session) — `OpenDesktopW` fails otherwise.
- Only `vdmcp-<digits>-<digits>` may be attached, so `Default`, `Winlogon`,
  `WinSta0\Default` or arbitrary desktops in the station can never be targeted
  by a stray tool call.
- `resolve_window` still refuses any hwnd that is not on a managed desktop, so
  the user's own windows are never reachable through an attached session.
- Closing an attached desktop detaches only; the owner decides its lifecycle.
- This is not a sandbox: the harness and the monitor run as the same user.

### Bug found on the first real-machine run (`4ed8398`)

`vd_windows` on the task desktop returned 9 windows: `Tooltip`, `CicLoad`,
`TF_FloatingLangBar_WndTitle`, IME/TSF helpers and `D…` besides the app window.
`EnumDesktopWindows` returns invisible top-level windows too, and the first was
an invisible `Tooltip` whose `PrintWindow` fails (zero area) — the monitor
selected it as `list[0]` and the stage stayed on "还没有画面".

Fix: `Desktop::visible_windows()` filters with `is_visible_window`
(`visible && width > 0 && height > 0`); `vd_windows`, `vd_status` and
`vd_attach` use it, `resolve_window` / `windows_of` / `wait_for_window` keep
raw `windows()`. After the fix the task desktop reported 1 visible window
(`VDMCP Target`, 480×320) and the monitor (`stageOrder`, largest first) shows
it as the first tab and auto-selects it.

## Monitor (`monitor/`)

- `electron/main.cjs`: `OPS.attach = { tool: "vd_attach", keys: ["desktop"] }`.
- `src/types.ts`: `DesktopInfo.attached?: boolean`.
- `src/App.tsx`
  - `tasks: TaskInfo[]` refreshed via `callTask("status", {})` on initial
    connect, on `handleRefresh`, after a task starts (`onTasksChanged`) and
    after a task closes (`handleTaskClosed`).
  - `handleAttachTask(name)`: `callOp("attach", {desktop})` → log
    `已附着任务桌面 …（N 个窗口）` → `setTab("controls")` →
    `refreshStatusOnly()` → `selectDesktop(name)` (existing
    `vd_windows` → `vd_screenshot` flow).
  - `handleTaskClosed(desktop)`: if that desktop is attached in this session,
    `vd_close_desktop` (detach) → refresh status → if it was the selected
    desktop clear and select the next one → refresh tasks.
  - `stageOrder(list)`: windows sorted by area descending.
  - smoke snapshot adds `attached: string[]` and `tasks: [{task_id, desktop, state}]`.
- `src/components/DesktopRail.tsx`
  - attached rows: `附着` badge (accent-soft tag), `Harness` owner meta,
    `Unplug` button titled `取消附着 …（不销毁任务桌面）`;
  - **任务桌面 · Harness** group: tasks whose desktop is not attached yet;
    each row `data-task-desktop` with button `data-action="attach-task"`
    `data-desktop="<name>"`.
- `src/components/TaskPanel.tsx`: hydrates from `vd_task_status {}` on mount
  (dock tab switches unmount it; previously the console came back blank while
  the harness still held the task); calls `onTasksChanged` after start and
  `onTaskClosed(desktop)` after close.
- `src/components/WindowStage.tsx`: passes those callbacks to `TaskPanel`.
- `src/styles/app.css`: `.desktop-line`, `.desk-tag`, `.rail-tasks`,
  `.rail-subhead`, `.staged-list`, `.task-desk-item`, `.task-desk-main` using
  the existing Sails tokens (accent-soft for the attached tag, concentric
  radii, `tabular-nums`).

## Real-machine E2E (Windows 11, Electron 45.8.2)

`monitor/scripts/prelude-attach-e2e.js` (real DOM clicks only):

1. 任务 tab → fill goal + 6-step plan → 开始任务 (`task-1`, `vdmcp-<pid>-0`)
   → 运行计划 → `6/6 ok`, probe at `Count: 1`.
2. Left rail lists the task desktop under 任务桌面 · Harness
   (`rail-task-listed`).
3. Click 附着 → `vd_attach` in the monitor's own session → Controls tab →
   `vd_status` → `vd_windows` → `vd_screenshot`: `attached` contains the
   desktop, `windows = 3` (the probe shows three visible windows: `VDMCP
   Target` + two untitled ones), `shot = 480×320`.
4. Manual takeover from the monitor session: 扫描 → 4 controls → click the
   `Increment` row → 查找 (score 100, Button #2) → 调用 Invoke →
   `invoke · 界面已变化`; stage screenshot refreshes with `Count: 2`
   (`shot_seq 1 → 2`).

Results: light (`vdmcp-25220-0`) and dark (`vdmcp-36956-0`) both passed; no
residual `electron` / `vdmcp*` processes after either run. Regressions:
`vdmcp desktop mcp-smoke` PASS (13-tool list, `vd_windows` filtered),
`vdmcp desktop harness-smoke` PASS, Alpha 6 `prelude-task-branches-e2e.js`
(light) PASS.

Commands:

```powershell
cd monitor
npm run build
node scripts/smoke.mjs --out ..\docs\evidence\alpha7\live-attach-light.png `
  --prelude scripts\prelude-attach-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light --delay 3200
node scripts/smoke.mjs --out ..\docs\evidence\alpha7\live-attach-dark.png `
  --prelude scripts\prelude-attach-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark --delay 3200
```

## Known limits / next

- No background frame stream: the stage captures when the desktop/window is
  selected and after each act / input / 截屏 / 扫描; a running task's progress
  shows up on the next explicit capture or refresh.
- Attach is limited to `vdmcp-<digits>-<digits>`; custom names passed to
  `vd_open {name}` or `vd_task_start {desktop}` are not attachable.
- The probe's two untitled helper windows that report `WS_VISIBLE` still
  appear as `（无标题）` tabs (harmless; the main window is first and selected).
- `vd_task_close` then detach is two steps; if the renderer is killed while
  attached, the OS cleans the handle with the process and the harness's own
  close still destroys the desktop.