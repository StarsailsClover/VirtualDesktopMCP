# VirtualDesktopMCP

<!-- GitHub@StarsailsClover -->

**An MCP server that gives an Agent a private Windows desktop — invisible to the user's screen and untouched by the user's mouse and keyboard — plus a built-in Harness that works inside it.**

> Status: **v26.0 Alpha 8** (desktop backend + Rust-native UIA + stdio MCP server with cross-session `vd_attach` + built-in task harness + Electron monitor with a redesigned studio shell: sidebar, full stage, bottom dock, actions drawer, `Ctrl K` command palette + self-test CLI). Licensed under **AGPLNC-3.0**.

## What Alpha 1 is

A Rust workspace with three crates:

| Crate | What it does |
|---|---|
| `vdmcp-core` | Windows desktop backend: create a private desktop object (`CreateDesktopW`), launch programs on it (`lpDesktop = WinSta0\<name>`), enumerate its windows, capture a window off-screen (`PrintWindow(PW_RENDERFULLCONTENT)`), post input to a window (`PostMessageW`), kill processes. Non-Windows targets return `Unsupported`. |
| `vdmcp-uia` | UI Automation layer: Rust-native `IUIAutomation` scan (client-rect clipped), text matching ported from PrimaPoint (score 100 / 82+n / 68+n, decisive ≥ 82 and ≥ 6 ahead), stability probe, semantic actions (Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage click), ValuePattern get/set, window signature. No `FromPoint` / `WindowFromPoint`. |
| `vdmcp-mcp` → binary `vdmcp-mcp` | MCP server over stdio (newline-delimited JSON-RPC 2.0), 13 tools: `vd_status`, `vd_open`, `vd_list`, `vd_attach`, `vd_windows`, `vd_launch`, `vd_screenshot` (PNG image block), `vd_scan`, `vd_find`, `vd_act`, `vd_input`, `vd_close`, `vd_close_desktop`. `vd_attach` joins a `vdmcp-<pid>-<n>` desktop created by another session in the same window station (attached desktops are not owned; `vd_close_desktop` only detaches). `vd_windows` / `vd_status` list visible non-empty windows only. Window handles are accepted only for windows on managed (opened or attached) desktops; PMv2 DPI aware. |
| `vdmcp-harness` → binary `vdmcp-harness` | Built-in task harness: an MCP server of its own (`vd_task_start`, `vd_task_run`, `vd_task_step`, `vd_task_status`, `vd_task_screenshot`, `vd_task_close`) that acts as an MCP client of `vdmcp-mcp` over stdio. A task owns a private desktop; steps (`launch`, `find`, `act`, `input`, `expect`, ...) are executed by calling `vdmcp-mcp` tools. |
| `vdmcpd` → binary `vdmcp` | CLI: `vdmcp doctor`, `vdmcp desktop list`, `vdmcp desktop smoke`, `vdmcp desktop uia-smoke`, `vdmcp desktop mcp-smoke`, `vdmcp desktop harness-smoke`. |
| `vdmcp-target` | Probe window used by the smoke tests (paints a colour + label, logs clicks / characters / keys, mirrors typed text into its title, hosts Button "Increment", CheckBox "Enable me", Static "Count: N" and an Edit with id 101). |
| `monitor/` → Electron app `VirtualDesktopMCP · 监视台` | **Alpha 8 studio monitor**: a PrimaFrame Quantum on Electron style shell (main → preload → renderer) built with React 19, TypeScript, Vite and Lucide icons on Sails design tokens — a narrow sidebar, a full-width stage, a bottom dock and a `Ctrl K` command palette. It spawns `vdmcp-mcp` as a stdio child and lets a human watch/operate the private desktops: create/close desktops, launch programs on them, view `PrintWindow` captures, scan UIA controls, find / invoke / set value, post raw input, and read an activity log. The **任务 (Task)** tab lazily spawns `vdmcp-harness` and drives `vd_task_*` (start a task, run a JSON step plan, single-step, status, task screenshot, close). The sidebar lists Harness task desktops and can attach to one (`vd_attach`) from the monitor's own session, so the task desktop appears on the stage for live preview and manual takeover. |

### How a "virtual desktop" works here

- A **desktop object** is created in the current window station `WinSta0`. Programs started with `lpDesktop = "WinSta0\\<name>"` live on it: their windows are never composited onto the user's screen.
- The desktop is **not active**, so screen DC capture does not work; `PrintWindow` asks the window to render itself into a memory DC instead.
- Input is posted **directly to a window handle** with `PostMessageW`. `SendInput` is never used: it injects at the session input queue and would land on whatever desktop is active (the user's).
- Children of a process launched on the private desktop inherit that desktop automatically.

**Boundary, stated plainly:** this is an **input and visibility** boundary, not a security boundary. The agent runs as the same user in the same session and shares files, registry and network with the host. Do not describe it as a sandbox.

## Build and run (Windows)

```powershell
cargo build --workspace
cargo test --workspace

cargo run -p vdmcpd -- doctor
cargo run -p vdmcpd -- desktop list

# End-to-end smoke: create desktop → launch probe on it → capture → click/type → verify → kill
cargo run -p vdmcpd -- desktop smoke --target target\debug\vdmcp-target.exe --out smoke-out

# UIA smoke: scan → match by text → probe → invoke/toggle → set Edit value → verify
cargo run -p vdmcpd -- desktop uia-smoke --target target\debug\vdmcp-target.exe --out smoke-out

# MCP smoke: spawn vdmcp-mcp, drive a full session over stdio (13 tools), write mcp-report.json + mcp-screenshot.png
cargo run -p vdmcpd -- desktop mcp-smoke --server target\debug\vdmcp-mcp.exe --target target\debug\vdmcp-target.exe --out smoke-out

# Harness smoke: spawn vdmcp-harness, start a task, run a 17-step declarative plan, check status and close
cargo run -p vdmcpd -- desktop harness-smoke --harness target\debug\vdmcp-harness.exe --target target\debug\vdmcp-target.exe --out smoke-out
```

### Use it from an MCP client

Register a stdio server with command `vdmcp-mcp` (no arguments). Typical session:
`vd_open` → `vd_launch` → `vd_windows` / `vd_screenshot` / `vd_scan` → `vd_find` → `vd_act` → `vd_close` → `vd_close_desktop`.
To watch or take over a desktop owned by another session (e.g. a Harness task desktop `vdmcp-<pid>-<n>`), call `vd_attach {desktop}` and use the same `vd_*` tools; `vd_close_desktop` on it only detaches.

### Or let the built-in harness drive: `vd_task_*`

Register `vdmcp-harness` instead (command `vdmcp-harness`, no arguments; it finds `vdmcp-mcp` as a sibling binary, via `$VDMCP_MCP_SERVER`, or `--server <path>`). It spawns `vdmcp-mcp` and speaks to it as an MCP client.

```text
vd_task_start {goal, out_dir?}            → task_id, desktop (private)
vd_task_run   {task_id, plan: [            one declarative plan, each step is an MCP call
    {"op": "launch", "path": "...exe", "args": [...]},
    {"op": "act", "query": "点击 Increment 按钮", "action": "invoke"},
    {"op": "expect", "kind": "last", "path": "changed", "equals": true},
    {"op": "expect", "kind": "text", "text": "Count: 1"},
    {"op": "act", "query": "101", "action": "set_value", "text": "from harness"},
    {"op": "expect", "kind": "value", "automation_id": "101", "equals": "from harness"},
    {"op": "input", "kind": "click", "x": 60, "y": 40}
]}
vd_task_step  {task_id, step}               or drive it one step at a time
vd_task_status / vd_task_screenshot / vd_task_close
```

Step ops: `open`, `launch`, `windows`, `scan`, `find`, `act`, `input`, `screenshot`, `sleep`, `expect`, `close`, `close_desktop`. `expect` kinds: `text`, `toggle`, `value`, `log` (`file` + `contains`), `last` (dotted `path` into the previous step's result + `equals` / `contains`), `file_exists`. A failed step returns `isError: true` with the JSON observation; `vd_task_run` stops at the first failure unless `continue_on_error: true`.

Exit code is non-zero if any smoke check fails.

On Linux/macOS the workspace still compiles and unit tests run; desktop operations return `unsupported`.

### Electron monitor (Alpha 8)

`monitor/` is a standalone Electron 45 app (not part of the Cargo workspace). It is a **control plane** for the same `vdmcp-mcp` binary, plus a task console in front of `vdmcp-harness`:

```powershell
cd monitor
npm install
npm run build          # tsc --noEmit && vite build
npm test               # node --test tests/*.test.mjs (15 cases, fixture MCP server)
npm start              # electron .   (loads dist/index.html, spawns vdmcp-mcp)
npm run dev            # vite dev server on 127.0.0.1:5199; set VDMCP_MONITOR_DEV_URL=http://127.0.0.1:5199/ for electron .
npm run smoke          # headless Electron capture -> docs/evidence/alpha5/monitor-smoke.png (+ .json)
```

What it does:

- **Sidebar** — brand and `监视台 · <version>`, private desktops (`vd_status` / `vd_open` / `vd_close_desktop`; create with **＋**, close or detach with the row action), and a **任务桌面** group listing open Harness tasks whose desktop is not attached yet, each with a 附着 (`vd_attach`) button. Attached rows show an unplug action that only detaches (it never closes a task desktop). The footer shows the connection state, a note that isolation is input/visibility only (not a security sandbox), refresh and theme buttons.
- **Stage** — an eyebrow with desktop name and attach state, the selected window title in serif, plain-text window tabs (largest window first, untitled helper windows hidden, shown only when more than one window exists), `Ctrl K` and 操作 buttons on the right, and the `vd_screenshot` preview (`PrintWindow(PW_RENDERFULLCONTENT)`) on a single flat well. Empty, error and unsupported-platform states are rendered inline.
- **Dock** — one bottom panel with three plain-text tabs: 控件 (the `vd_scan` UIA control table: name, type, automation id, state as plain text), 活动 (the activity log of every call; only errors carry an icon) and 任务 (the embedded harness console). Capture and scan icon buttons plus the screenshot meta (`宽×高 · 时间`) sit in the dock's right tool strip.
- **Actions drawer** — opens on demand from the stage's 操作 button, from `Ctrl K` or by clicking a control row. Three sections: 查找与操作 (`vd_find` → score + control card → `vd_act` invoke / set value), 原始输入 (`vd_input` click / text / key via `PostMessage`), 启动程序 (`vd_launch` exe + args into the current private desktop). Slides in from the right (368 px), `Esc` or the close button dismisses it.
- **Command palette (`Ctrl K` / `⌘ K`)** — token-filtered search across actions (new desktop, refresh, scan, capture, open the drawer sections, close/detach desktop), panels (controls / activity / tasks / theme), private desktops and unattached task desktops (attach). `↑`/`↓` select, `Enter` runs, `Esc` closes.
- **Attach & manual takeover** — start a task on the 任务 tab, click 附着 on its desktop in the sidebar: the monitor's own `vdmcp-mcp` session calls `vd_attach` (restricted to `vdmcp-<digits>-<digits>` names, never `Default`/`Winlogon`/arbitrary desktops), selects the desktop, lists its visible windows and previews the first one; from there 扫描 / 查找 / 调用 / 原始输入 / 启动程序 all run from the monitor session on the task's desktop. Closing a task while attached detaches the monitor automatically.
- **Task console** — goal field + JSON step plan (`[{"op":"launch","path":"..."},{"op":"scan"},{"op":"act","query":"Increment"},{"op":"expect","kind":"text","text":"Count: 1"}]`), buttons 开始任务 / 运行计划 / 下一步 / 刷新状态 / 任务截屏 / 关闭任务, a plain two-line status (task id + state; desktop, step counts, pid, window), a run verdict line, an inline task screenshot and the step history. Every button maps to one of six whitelisted `vd_task_*` tools on a lazily spawned `vdmcp-harness` (pinned to the same `vdmcp-mcp` via `--server`). Task events are also written to the Activity log.
- Light/dark themes (persisted, follows the OS on first run) on one warm-grey neutral surface with a single accent reserved for presence and focus; serif display + sans body, monospaced data, concentric radii, `prefers-reduced-motion` honoured, keyboard-focusable controls. No dot-grid background, no floating stage badges, no count pills or coloured status dots.

Security defaults: `contextIsolation: true`, `sandbox: true`, `nodeIntegration: false`, `webviewTag: false`, popups denied (`setWindowOpenHandler`), navigation locked to the app URL, all permission requests denied, and a strict CSP in `index.html`. The renderer only sees a frozen `window.vdmcp` bridge (`call(op, args)` / `task(op, args)` / `env()`); the main process validates the sender and maps two whitelists onto MCP tools — 13 `vd_*` ops including `attach` → `vd_attach` (the monitor's own `vdmcp-mcp` child) and 6 `vd_task_*` ops (the `vdmcp-harness` child, with its own handshake identity check `serverInfo.name === "vdmcp-harness"`). Arbitrary MCP methods cannot be invoked from the page.

How it finds the servers: `vdmcp-mcp` from `$VDMCP_MCP_SERVER`, then `../target/release/vdmcp-mcp(.exe)`, then `../target/debug/vdmcp-mcp(.exe)`; `vdmcp-harness` from `$VDMCP_HARNESS_SERVER`, then `../target/release/vdmcp-harness(.exe)`, then `../target/debug/vdmcp-harness(.exe)`.

Ownership boundary (Alpha 7): each `vdmcp-mcp` process keeps its own managed-desktop list, and a task's desktop is created and owned by the harness's inner `vdmcp-mcp`. The monitor never takes ownership: it opens a second handle with `vd_attach` (`OpenDesktopW`, same user/session/window station, name must match `vdmcp-<digits>-<digits>`), and `vd_close_desktop` on an attached desktop only releases that handle (it kills nothing the monitor's session did not launch and never destroys the desktop). Closing a task still goes through `vd_task_close`, which kills the harness-launched processes and closes the harness handle; if the monitor was attached to that desktop it detaches right after.

Live evidence (Windows 11 real machine, Electron 45.8.2): Alpha 5 `docs/evidence/alpha5/live-light.png` and `live-dark.png` (`scripts/prelude-e2e.js`); Alpha 6 task console `docs/evidence/alpha6/live-task-light.png` and `live-task-dark.png` (`scripts/prelude-task-e2e.js`: fill goal + 6-step plan → 开始任务 → 运行计划 → `6/6 ok` → 任务截屏 480×320 → dark: activity tab) plus `live-task-branches-light.png` / `live-task-branches-dark.png` (`scripts/prelude-task-branches-e2e.js`: failing plan `#4/4 expect` → exhausted 下一步 → renderer reload → 刷新状态 recovers the task → 下一步 ×3 → 任务截屏 `Count: 1`); Alpha 7 attach & takeover `docs/evidence/alpha7/live-attach-light.png` and `live-attach-dark.png` (`scripts/prelude-attach-e2e.js`: task 6/6 `Count: 1` → sidebar lists the task desktop → 附着 → stage previews `VDMCP Target` 480×320 → monitor's own session scans 4 controls, picks Increment, 查找 (100) → 调用 Invoke → `界面已变化`, stage `Count: 2`); Alpha 8 studio shell `docs/evidence/alpha8/` — `main-light/dark`, `attach-light/dark`, `palette-light/dark` (new `scripts/prelude-palette-e2e.js`: `Ctrl K` → 新建私有桌面 → `Ctrl K` → 启动程序 focuses `#vdmcp-launch-path` → launch → scan → pick Increment → invoke → `界面已变化` → `Esc` → `Ctrl K` reopens empty) and `task-light/dark`, `task-branches-light`.

## Repository layout

```text
crates/vdmcp-core     desktop backend (win.rs / stub.rs)
crates/vdmcp-uia      UI Automation layer (win.rs / stub.rs + pure rules in lib.rs)
crates/vdmcp-mcp      MCP stdio server binary `vdmcp-mcp` (tools + JSON-RPC layer)
crates/vdmcp-harness  Built-in task harness binary `vdmcp-harness` (`vd_task_*` + MCP client)
crates/vdmcpd         CLI binary `vdmcp` (doctor / desktop smoke tests)
crates/vdmcp-target   probe window for smoke tests
monitor/              Electron 45 + React 19 + Vite monitor (electron/, src/, tests/, scripts/)
docs/ARCHITECTURE.md  design notes
_devdocs/ToDo.md      current task list
```

## Roadmap

| Version | Theme |
|---|---|
| v26.0 Alpha 1 | Desktop backend + smoke CLI |
| Alpha 2 | `vdmcp-uia`: Rust `IUIAutomation` scan / match / probe / semantic actions |
| Alpha 3 | `vdmcp-mcp`: stdio MCP server with 12 `vd_*` tools |
| Alpha 4 | `vdmcp-harness`: built-in task harness (`vd_task_*` MCP server driving `vdmcp-mcp` as an MCP client) |
| Alpha 5 | Electron monitor (PrimaFrame Quantum on Electron + React 19 + Sails design system + Lucide) |
| Alpha 6 | Monitor task console — embedded `vdmcp-harness` (`vd_task_*`) with plan runner, single-step, status, screenshot and close |
| Alpha 7 | Cross-session `vd_attach`: monitor attaches to a Harness task desktop from the rail, previews it on the stage and takes over manually |
| Alpha 8 | Studio monitor redesign: narrow sidebar, full-width stage, bottom dock, on-demand actions drawer, `Ctrl K` command palette; no dot-grid, badges, pills or coloured status dots (this) |
| Alpha 9+ | Streamable HTTP transport, multi-desktop, hardening, packaging (electron-builder, icons), harness running on `lpDesktop` with callback |

## License

**AGPLNC-3.0** — GNU AGPL-3.0 with the Anthropic Exclusion. See [LICENSE](LICENSE).
SPDX: `LicenseRef-AGPLNC-3.0`. This is a source-available copyleft license, not an OSI-approved open source license.