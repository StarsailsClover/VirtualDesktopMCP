# Alpha 5 evidence — Electron monitor (`monitor/`)

The monitor is a PrimaFrame Quantum on Electron style shell (main → preload → renderer)
built with React 19, TypeScript, Vite and Lucide icons on Sails design tokens. It is a
**control plane**: the renderer never spawns processes and never talks to `vdmcp-mcp`
directly — every action goes `React → window.vdmcp.call → IPC (whitelisted op) →
McpStdioClient (NDJSON JSON-RPC) → vdmcp-mcp.exe → private Windows desktop`.

| file | what it shows | where |
| --- | --- | --- |
| `monitor-smoke.png` / `.json` | Headless Electron (xvfb) started with the production `dist/` bundle, connected to the Linux stub `vdmcp-mcp` 26.0.0-alpha.5. Shows the empty state: 0 desktops, "当前系统不支持私有桌面（仅支持 Windows）" banner, `UIA 不可用`, 3 panels. | Cloud Linux VM (`npm run smoke`) |
| `live-light.png` / `.json` | Real-machine E2E, light theme: click 新建 → private desktop `vdmcp-18232-0` created → click 启动 with `target\debug\vdmcp-target.exe` → window captured 480×320 → click 扫描 (4 UIA controls) → pick `Increment` row → 查找 (score 100) → 调用 Invoke → screenshot refreshed showing `Count: 1`, note `invoke · 界面已变化`. | Windows 11, 125% scaling, Electron 45.8.2 |
| `live-dark.png` / `.json` | Same flow in dark theme, switched to the 活动 tab: 6 log rows (desktop created, launch, capture, scan, match, invoke). | Windows 11, 125% scaling |
| `live-1280x800.png` / `.json` | Same live flow with `VDMCP_MONITOR_WINDOW_SIZE=1280x800` (the app's minimum-height class of window, 1583×957 physical px at 125%): verifies the populated layout at the narrower breakpoint — the capture viewport reserves a 40 px top strip so the dimension badge and 截屏/扫描 actions stay clear of the image, and window chips ellipsize (full title in tooltip) when four windows are listed. | Windows 11, 125% scaling |

## How the live evidence was produced

The live runs use the same `scripts/smoke.mjs` harness with the renderer-side prelude
`scripts/prelude-e2e.js`. The prelude is executed inside the real renderer and only
**clicks real DOM elements** (`[data-action="new-desktop"]`, `#vdmcp-launch-path`,
`[data-action="launch"]`, `[data-action="scan"]`, `.ctl-row`, `[data-action="find"]`,
`[data-action="invoke"]`, `[data-action="theme"]`, `[data-action="tab-activity"]`) — it
never calls the bridge directly, so every step crosses React → preload → IPC → MCP.

```powershell
cd monitor
npm install
npm run build
node scripts/smoke.mjs --out ..\docs\evidence\alpha5\live-light.png `
  --prelude scripts\prelude-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light
node scripts/smoke.mjs --out ..\docs\evidence\alpha5\live-dark.png `
  --prelude scripts\prelude-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark
```

After the screenshot, `main.cjs` closes every desktop created during the smoke run
(`vd_close_desktop` with `kill_processes: true`), stops the MCP child, and exits.
A process check right after both runs showed no remaining `vdmcp*` or `electron*`
processes.

## Notes

- `windows` in the JSON is the count returned by `vd_windows` for the selected desktop;
  hidden helper windows such as `Default IME` / `MSCTFIME UI` are listed by the backend
  and therefore also appear as window chips — the UI does not hide backend results.
- The Linux stub screenshot says `26.0.0-alpha.5` and is only a layout/connection smoke;
  it is not evidence of a real private desktop.
- Unit tests (`npm test`, 13 cases in `tests/mcp-client.test.mjs` against
  `tests/fixtures/fake-mcp.cjs`) pass on both Linux and Windows.
- The `live-*` screenshots were re-captured after commit `47ed3f9` (overlay strip fix);
  before it, a tall 480×320 capture in the 1280×800 window slid under the dimension
  badge and the two viewport actions.