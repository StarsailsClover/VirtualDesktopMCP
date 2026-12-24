# VirtualDesktopMCP

<!-- GitHub@StarsailsClover -->

**An MCP server that gives an Agent a private Windows desktop — invisible to the user's screen and untouched by the user's mouse and keyboard — plus a built-in Harness that works inside it.**

> Status: **v26.0 Alpha 15** (desktop backend + Rust-native UIA + MCP server over stdio **and Streamable HTTP** with cross-session `vd_attach` for `vdmcp-<name>` desktops + built-in task harness, itself over stdio **and Streamable HTTP**, with parallel tasks — one `vdmcp-mcp` child per task, `vd_task_run {wait:false}`, `vd_task_wait`, `vd_task_rename`, a runtime-adjustable concurrency cap (`vd_task_set_max_running`), and the harness process itself hosting on a private `lpDesktop` `WinSta0\vdmcp-harness-<pid>` with inherited stdio handles — plus a monitor parallel task console (multi-task list, text + state filter, inline rename, failed-step marker, editable concurrency cap, background runs, live progress bar, per-task cancel-close) + packaged Electron monitor with the studio shell and live refresh + self-test CLI). Licensed under **AGPLNC-3.0**.

## What Alpha 1 is

A Rust workspace with three crates:

| Crate | What it does |
|---|---|
| `vdmcp-core` | Windows desktop backend: create a private desktop object (`CreateDesktopW`), launch programs on it (`lpDesktop = WinSta0\<name>`), enumerate its windows, capture a window off-screen (`PrintWindow(PW_RENDERFULLCONTENT)`), post input to a window (`PostMessageW`), kill processes. Non-Windows targets return `Unsupported`. |
| `vdmcp-uia` | UI Automation layer: Rust-native `IUIAutomation` scan (client-rect clipped), text matching ported from PrimaPoint (score 100 / 82+n / 68+n, decisive ≥ 82 and ≥ 6 ahead), stability probe, semantic actions (Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage click), ValuePattern get/set, window signature. No `FromPoint` / `WindowFromPoint`. |
| `vdmcp-mcp` → binary `vdmcp-mcp` | MCP server over stdio (newline-delimited JSON-RPC 2.0) or, with `--http`, Streamable HTTP (default `127.0.0.1:7331/mcp`, `Mcp-Session-Id`, local-only `Origin`, optional Bearer token; shared `vdmcp-http` transport since Alpha 11), 13 tools: `vd_status`, `vd_open`, `vd_list`, `vd_attach`, `vd_windows`, `vd_launch`, `vd_screenshot` (PNG image block), `vd_scan`, `vd_find`, `vd_act`, `vd_input`, `vd_close`, `vd_close_desktop`. `vd_attach` joins a `vdmcp-<name>` desktop created by another session in the same window station (the `vdmcp-` prefix plus 1–48 chars of `[A-Za-z0-9._-]`, including `vdmcp-<pid>-<n>` generated names; the same rule validates `vd_open {name}`; attached desktops are not owned — `vd_close_desktop` only detaches). `vd_windows` / `vd_status` list visible non-empty windows only, skipping Windows IME / input-indicator helper windows (`IME`, `MSCTFIME UI`, `UAC_InputIndicatorOverlayWnd`, `UAC Input Indicator`, `Touch Tooltip Window`). Window handles are accepted only for windows on managed (opened or attached) desktops; PMv2 DPI aware. |
| `vdmcp-harness` → binary `vdmcp-harness` | Built-in task harness: an MCP server of its own (`vd_task_start`, `vd_task_run`, `vd_task_wait`, `vd_task_step`, `vd_task_status`, `vd_task_rename`, `vd_task_set_max_running`, `vd_task_screenshot`, `vd_task_close`) itself served over stdio (default) or Streamable HTTP (`--http`, default `127.0.0.1:7332/mcp`, Alpha 11), and acting as an MCP client of `vdmcp-mcp` over stdio. Since Alpha 12 every task lazily spawns and owns its own `vdmcp-mcp` child (`vd_task_start`), so tasks run in parallel; `vd_task_run {wait:false}` returns immediately and the plan runs in the background, collected with `vd_task_wait {task_id, timeout_ms?}` (default 30 s) or polled with the non-blocking `vd_task_status`. `vd_task_close` cancels a running plan and closes the task's desktop and child; `DELETE /mcp` / stdio EOF cleans up all tasks. Since Alpha 14, on Windows the harness process hosts itself on a private desktop `WinSta0\vdmcp-harness-<pid>` (inherited stdio keeps the control-plane connection; its children inherit the desktop; `--no-private-desktop` / `VDMCP_HARNESS_NO_DESKTOP=1` opt out); `vd_task_rename` sets a task goal (1–200 chars, also while running), list rows carry `last_run` with `failed_step`, and `vd_task_run` enforces `max_running` (default 4, `--max-running` / `VDMCP_HARNESS_MAX_RUNNING`, 1–16), which `vd_task_set_max_running {max_running}` can change at runtime (1–16, also while plans run; lowering below the running count only blocks new runs). Steps (`launch`, `find`, `act`, `input`, `expect`, ...) are executed by calling `vdmcp-mcp` tools. |
| `vdmcpd` → binary `vdmcp` | CLI: `vdmcp doctor`, `vdmcp desktop list`, `vdmcp desktop smoke`, `vdmcp desktop uia-smoke`, `vdmcp desktop mcp-smoke`, `vdmcp desktop harness-smoke`. |
| `vdmcp-target` | Probe window used by the smoke tests (paints a colour + label, logs clicks / characters / keys, mirrors typed text into its title, hosts Button "Increment", CheckBox "Enable me", Static "Count: N" and an Edit with id 101). |
| `monitor/` → Electron app `VirtualDesktopMCP · 监视台` | **Alpha 15 monitor (packaged)**: a PrimaFrame Quantum on Electron style shell (main → preload → renderer) built with React 19, TypeScript, Vite and Lucide icons on Sails design tokens — a narrow sidebar, a full-width stage, a bottom dock and a `Ctrl K` command palette. It spawns `vdmcp-mcp` as a stdio child and lets a human watch/operate the private desktops: create/close desktops, launch programs on them, view `PrintWindow` captures, scan UIA controls, find / invoke / set value, post raw input, and read an activity log. The **任务 (Task)** tab lazily spawns `vdmcp-harness` and drives `vd_task_*` as a parallel task console: a multi-task list (start several tasks, click a row to select it), `运行计划` submits `vd_task_run {wait:false}` in the background and polls `vd_task_status` every 300 ms for a progress bar (`executed/total · current_op`), plus single-step, status, task screenshot and 「取消并关闭」 (cancels a running plan with `vd_task_close` and closes the task). Alpha 14 adds a goal filter and a 「只看运行中」 toggle, inline rename (`vd_task_rename`, pencil on the row; empty names rejected), failed steps right on the list row (「失败 · 第 N 步 op」 from `last_run.failed_step`), and the harness concurrency cap (status line 「运行中 x/y · 已达并发上限」, 运行计划 disabled at the cap). Alpha 15 adds a state filter select (`#vdmcp-task-filter-state`: 全部状态 / 运行中 / 已完成 / 失败 / 未运行, combined with the text filter and 「只看运行中」) and an editable concurrency cap in the same sub-row (`#vdmcp-max-running` 1–16 + 应用 → `vd_task_set_max_running`, applied live without restarting the harness; invalid input is rejected locally with 「并发上限必须是 1–16 的整数」). The sidebar lists Harness task desktops and can attach to one (`vd_attach`) from the monitor's own session, so the task desktop appears on the stage for live preview and manual takeover. The stage refreshes itself while the **实时** toggle is on (default on, 1.2 s, remembered across restarts). |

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

**Streamable HTTP (Alpha 9).** Start `vdmcp-mcp --http` (default `127.0.0.1:7331`, or `--http 127.0.0.1:7331` / `--http=<addr>` / `VDMCP_HTTP_ADDR`) and point a Streamable HTTP client at `http://127.0.0.1:7331/mcp`. `POST initialize` returns a 32-hex `Mcp-Session-Id` that every later `POST` must echo; notifications and client responses get `202` with an empty body; `DELETE` with the session header terminates the session (`204`); `GET` returns `405`. `Origin` is accepted only from `localhost` / `127.0.0.1` / `[::1]` (other origins `403`). Set `--token <T>` or `VDMCP_HTTP_TOKEN` to require `Authorization: Bearer <T>`; a non-loopback bind without a token refuses to start. Requests are limited to 16 KB of headers and a 4 MB body.

**Alpha 11 — the harness speaks the same transport.** `vdmcp-harness --http` (default `127.0.0.1:7332`, also `--http <addr>` / `--http=<addr>` / `VDMCP_HARNESS_HTTP_ADDR`, `--token <T>` / `VDMCP_HARNESS_HTTP_TOKEN` with `VDMCP_HTTP_TOKEN` as fallback, `--stdio` to go back to the default; `--server <path>` is honored in both modes) serves the eight `vd_task_*` tools at `http://127.0.0.1:7332/mcp` with the same session / `Origin` / Bearer rules and `WWW-Authenticate: Bearer realm="vdmcp-harness"`. Each `initialize` creates a fresh `Harness` with its own task table and its own lazily spawned `vdmcp-mcp` child; `DELETE /mcp` drops the session (open desktops are closed, the child is killed). A non-loopback address without a token refuses to start (exit 2). The transport lives in the shared `vdmcp-http` workspace crate used by both binaries.

### Or let the built-in harness drive: `vd_task_*`

Register `vdmcp-harness` instead (command `vdmcp-harness`, no arguments for stdio — or `--http [ADDR]` for Streamable HTTP; it finds `vdmcp-mcp` as a sibling binary, via `$VDMCP_MCP_SERVER`, or `--server <path>`). Every task lazily spawns its own `vdmcp-mcp` child and speaks to it as an MCP client, so several tasks can run at once.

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
vd_task_run   {task_id, plan, wait: false}  → accepted:true, running:true (plan runs in the background)
vd_task_wait  {task_id, timeout_ms?}        blocks until done or timeout (default 30 s; returns progress)
vd_task_step  {task_id, step}               or drive it one step at a time (rejected while a plan runs)
vd_task_status / vd_task_rename {task_id, goal} / vd_task_set_max_running {max_running} / vd_task_screenshot / vd_task_close
```

Step ops: `open`, `launch`, `windows`, `scan`, `find`, `act`, `input`, `screenshot`, `sleep`, `expect`, `close`, `close_desktop`. `expect` kinds: `text`, `toggle`, `value`, `log` (`file` + `contains`), `last` (dotted `path` into the previous step's result + `equals` / `contains`), `file_exists`. A failed step returns `isError: true` with the JSON observation; `vd_task_run` stops at the first failure unless `continue_on_error: true`. While a background plan runs, `vd_task_step` / `vd_task_run` / `vd_task_screenshot` return a tool error and `vd_task_status` stays non-blocking (showing `running`, `current_op`, `executed/total`, `last_run`); `vd_task_close` cancels the plan (sliced `sleep` reacts within 25 ms) and returns `cancelled_run`. Since Alpha 14, `vd_task_status {}` also reports `max_running` and `running_count`, every list item carries `last_run` (`{ok, cancelled, executed, total, ms, failed_step}`), and a `vd_task_run` beyond the cap (default 4, `--max-running <N>` / `VDMCP_HARNESS_MAX_RUNNING`, 1–16) returns a tool error `concurrency limit reached: N plan(s) already running (max_running M)…`. On Windows the harness hosts itself on `WinSta0\vdmcp-harness-<pid>` with inherited stdio handles; `--no-private-desktop` skips that. Since Alpha 15, `vd_task_set_max_running {max_running}` changes the cap of the running session at runtime (integer 1–16; returns `{ok, previous, max_running, running_count}`); it may raise or lower the cap while plans run — lowering below the current running count is allowed and simply blocks new runs until enough finish.

Exit code is non-zero if any smoke check fails.

On Linux/macOS the workspace still compiles and unit tests run; desktop operations return `unsupported`.

### Electron monitor (Alpha 10)

`monitor/` is a standalone Electron 45 app (not part of the Cargo workspace). It is a **control plane** for the same `vdmcp-mcp` binary, plus a task console in front of `vdmcp-harness`:

```powershell
cd monitor
npm install
npm run build          # tsc --noEmit && vite build
npm test               # node --test tests/*.test.mjs (17 cases, fixture MCP server)
npm start              # electron .   (loads dist/index.html, spawns vdmcp-mcp)
npm run dev            # vite dev server on 127.0.0.1:5199; set VDMCP_MONITOR_DEV_URL=http://127.0.0.1:5199/ for electron .
npm run smoke          # headless Electron capture -> docs/evidence/alpha5/monitor-smoke.png (+ .json)
npm run icon           # regenerate build/icon.{svg,png,ico} + electron/icon.png (needs Pillow)
npm run dist:win       # electron-builder --win -> release/win-unpacked + NSIS setup.exe (needs ../target/release binaries)
npm run dist:linux     # electron-builder --linux -> AppImage
```

What it does:

- **Sidebar** — brand and `监视台 · <version>`, private desktops (`vd_status` / `vd_open` / `vd_close_desktop`; create with **＋**, close or detach with the row action), and a **任务桌面** group listing open Harness tasks whose desktop is not attached yet, each with a 附着 (`vd_attach`) button. Attached rows show an unplug action that only detaches (it never closes a task desktop). The footer shows the connection state, a note that isolation is input/visibility only (not a security sandbox), refresh and theme buttons.
- **Stage** — an eyebrow with desktop name and attach state, the selected window title in serif, plain-text window tabs (largest window first, untitled helper windows hidden, shown only when more than one window exists), `Ctrl K` and 操作 buttons on the right, and the `vd_screenshot` preview (`PrintWindow(PW_RENDERFULLCONTENT)`) on a single flat well. Empty, error and unsupported-platform states are rendered inline.
- **Dock** — one bottom panel with three plain-text tabs: 控件 (the `vd_scan` UIA control table: name, type, automation id, state as plain text), 活动 (the activity log of every call; only errors carry an icon) and 任务 (the embedded harness console). Capture, scan and the plain-text **实时** (`data-action="toggle-live"`) live toggle plus the screenshot meta (`宽×高 · 时间`) sit in the dock's right tool strip.
- **Live refresh** — on by default, persisted in `localStorage["vdmcp-monitor-live"]`, every 1.2 s: re-lists the selected desktop's windows (if the current window vanished it falls back to the largest one and clears the stale shot/scan/match), re-captures the window and advances `shot_seq` with no click. It skips a tick while a manual action holds the monitor busy, and turning 实时 off freezes the frame. The smoke snapshot includes `live`.
- **Actions drawer** — opens on demand from the stage's 操作 button, from `Ctrl K` or by clicking a control row. Three sections: 查找与操作 (`vd_find` → score + control card → `vd_act` invoke / set value), 原始输入 (`vd_input` click / text / key via `PostMessage`), 启动程序 (`vd_launch` exe + args into the current private desktop). Slides in from the right (368 px), `Esc` or the close button dismisses it.
- **Command palette (`Ctrl K` / `⌘ K`)** — token-filtered search across actions (new desktop, refresh, scan, capture, open the drawer sections, close/detach desktop), panels (controls / activity / tasks / theme), private desktops and unattached task desktops (attach). `↑`/`↓` select, `Enter` runs, `Esc` closes.
- **Attach & manual takeover** — start a task on the 任务 tab, click 附着 on its desktop in the sidebar: the monitor's own `vdmcp-mcp` session calls `vd_attach` (restricted to `vdmcp-<name>`: the prefix plus 1–48 chars of `[A-Za-z0-9._-]`, never `Default`/`Winlogon`/arbitrary desktops — the same rule `vd_open {name}` uses), selects the desktop, lists its visible windows and previews the first one; from there 扫描 / 查找 / 调用 / 原始输入 / 启动程序 all run from the monitor session on the task's desktop. Closing a task while attached detaches the monitor automatically.
- **Task console** — goal field + JSON step plan (`[{"op":"launch","path":"..."},{"op":"scan"},{"op":"act","query":"Increment"},{"op":"expect","kind":"text","text":"Count: 1"}]`), buttons 开始任务 / 运行计划 / 下一步 / 刷新状态 / 任务截屏 / 关闭任务, a plain two-line status (task id + state; desktop, step counts, pid, window), a run verdict line, an inline task screenshot and the step history. Every button maps to one of nine whitelisted `vd_task_*` tools (`rename` → `vd_task_rename`, `setmax` → `vd_task_set_max_running`) on a lazily spawned `vdmcp-harness` (pinned to the same `vdmcp-mcp` via `--server`). Alpha 14 adds the filter row (`#vdmcp-task-filter` + 「只看运行中」), inline rename, `失败 · 第 N 步 op` on the row, and the `运行中 x/y · 已达并发上限` cap hint. Alpha 15 adds the state filter select and the `并发上限 [n] 应用` control (1–16) in the filter sub-row. Task events are also written to the Activity log.
- Light/dark themes (persisted, follows the OS on first run) on one warm-grey neutral surface with a single accent reserved for presence and focus; serif display + sans body, monospaced data, concentric radii, `prefers-reduced-motion` honoured, keyboard-focusable controls. No dot-grid background, no floating stage badges, no count pills or coloured status dots.

Security defaults: `contextIsolation: true`, `sandbox: true`, `nodeIntegration: false`, `webviewTag: false`, popups denied (`setWindowOpenHandler`), navigation locked to the app URL, all permission requests denied, and a strict CSP in `index.html`. The renderer only sees a frozen `window.vdmcp` bridge (`call(op, args)` / `task(op, args)` / `env()`); the main process validates the sender and maps two whitelists onto MCP tools — 13 `vd_*` ops including `attach` → `vd_attach` (the monitor's own `vdmcp-mcp` child) and 8 `vd_task_*` ops (the `vdmcp-harness` child, with its own handshake identity check `serverInfo.name === "vdmcp-harness"`; `run` accepts `wait`, and there are `wait` → `vd_task_wait` and `rename` → `vd_task_rename` ops). Arbitrary MCP methods cannot be invoked from the page.

How it finds the servers: `vdmcp-mcp` from `$VDMCP_MCP_SERVER`, then (packaged builds) `resources/bin/`, then `resources/`, then `../target/release/`, then `../target/debug/`; `vdmcp-harness` from `$VDMCP_HARNESS_SERVER` with the same packaged-first fallback chain.

**Packaging (Alpha 15).** `electron-builder` (pinned 26.18.0) produces a Windows NSIS installer (`VirtualDesktopMCP-26.0.0-alpha.15-win-x64-setup.exe`, 122,563,314 B, assisted install, choosable directory, desktop shortcut), a Linux AppImage (`VirtualDesktopMCP-26.0.0-alpha.15-linux-x86_64.AppImage`, 127,327,360 B) and has a macOS dmg config ready. `files` packs only `dist/`, `electron/` and `package.json`; `extraResources` copies the release `vdmcp-mcp` and `vdmcp-harness` binaries into `resources/bin/`, so the installed app is self-contained. The icon is a white rounded tile with the Lucide `monitor` glyph (`monitor/build/icon.{svg,png,ico}`, runtime `monitor/electron/icon.png`). When packaged, `window.vdmcp.env()` reports `packaged: true`, `resourcesDir` and the resolved `serverPath` / `harnessPath`. Windows builds are not code-signed.

Ownership boundary (Alpha 7): each `vdmcp-mcp` process keeps its own managed-desktop list, and a task's desktop is created and owned by the harness's inner `vdmcp-mcp`. The monitor never takes ownership: it opens a second handle with `vd_attach` (`OpenDesktopW`, same user/session/window station, name must match `vdmcp-<name>` — prefix plus 1–48 chars of `[A-Za-z0-9._-]`), and `vd_close_desktop` on an attached desktop only releases that handle (it kills nothing the monitor's session did not launch and never destroys the desktop). Closing a task still goes through `vd_task_close`, which kills the harness-launched processes and closes the harness handle; if the monitor was attached to that desktop it detaches right after.

Live evidence (Windows 11 real machine, Electron 45.8.2): Alpha 5 `docs/evidence/alpha5/live-light.png` and `live-dark.png` (`scripts/prelude-e2e.js`); Alpha 6 task console `docs/evidence/alpha6/live-task-light.png` and `live-task-dark.png` (`scripts/prelude-task-e2e.js`: fill goal + 6-step plan → 开始任务 → 运行计划 → `6/6 ok` → 任务截屏 480×320 → dark: activity tab) plus `live-task-branches-light.png` / `live-task-branches-dark.png` (`scripts/prelude-task-branches-e2e.js`: failing plan `#4/4 expect` → exhausted 下一步 → renderer reload → 刷新状态 recovers the task → 下一步 ×3 → 任务截屏 `Count: 1`); Alpha 7 attach & takeover `docs/evidence/alpha7/live-attach-light.png` and `live-attach-dark.png` (`scripts/prelude-attach-e2e.js`: task 6/6 `Count: 1` → sidebar lists the task desktop → 附着 → stage previews `VDMCP Target` 480×320 → monitor's own session scans 4 controls, picks Increment, 查找 (100) → 调用 Invoke → `界面已变化`, stage `Count: 2`); Alpha 8 studio shell `docs/evidence/alpha8/` — `main-light/dark`, `attach-light/dark`, `palette-light/dark` (new `scripts/prelude-palette-e2e.js`: `Ctrl K` → 新建私有桌面 → `Ctrl K` → 启动程序 focuses `#vdmcp-launch-path` → launch → scan → pick Increment → invoke → `界面已变化` → `Esc` → `Ctrl K` reopens empty) and `task-light/dark`, `task-branches-light`; Alpha 9 distribution `docs/evidence/alpha9/` — packaged-exe env probe (`packaged: true`, `resources/bin` paths), packaged-exe light main flow + dark palette flow, and installed-copy light main flow after a silent NSIS install (uninstall removes directory and shortcuts); Alpha 10 live refresh `docs/evidence/alpha10/` — `live-light/dark` (14/15 real-DOM steps: auto-refresh with no click, paused while 实时 is off, resumed, invoke → `界面已变化`, one more poll frame; `windows: 1`), `live-dock-light` (drawer closed, active 实时 toggle visible), `packaged-win-env`, `packaged-win-live-light/dark` (packaged exe passes the live flow), and `installed-win-live-light` (installed copy after silent NSIS install; uninstall removes directory and shortcuts); Alpha 11 harness HTTP `docs/evidence/alpha11/` — `linux-http-smoke.json`, `packaged-linux-http.json`, `win-http-live/` (real-device HTTP E2E, 20/20 checks: 6-step task plan lands `Count: 1` and `DELETE` terminates the inner `vdmcp-mcp` child), `packaged-http/`, `installed-http/`, `packaged-win-env.*`, `packaged-linux-env.*`; Alpha 12 parallel harness tasks `docs/evidence/alpha12/` — `linux-http-smoke.json` and `packaged-linux-http.json` (13 checks each, 7 harness tools incl. `vd_task_wait`), `win-http-live/`, `packaged-http/`, `installed-http/` (real-device parallel E2E, 34/34 checks each: two tasks with their own `vdmcp-mcp` children overlapping in the background, `vd_task_wait` timeout/completion, busy rejection, `vd_task_close` cancelling a 30 s sleep, `DELETE` cleaning up a running task, no residual processes), `packaged-win-env.*`, `packaged-linux-env.*`; Alpha 13 parallel task console `docs/evidence/alpha13/` — `tasks-light/dark` (live build), `packaged-tasks-light` and `installed-tasks-light` (real-DOM parallel E2E: tasks A/B running side by side with the progress bar, both finish 6/6, each task screenshot 480×320, a `sleep 8000` task cancelled with 「取消并关闭」, final task shown at `1/2 · sleep`), `regression/` (six older preludes still pass), `linux-http-smoke.json` and `packaged-linux-http.json` (13/13 each), `packaged-win-env.*`, `packaged-linux-env.*` (all `appVersion 26.0.0-alpha.13`); Alpha 14 private-desktop harness & task console polish `docs/evidence/alpha14/` — `win-http-live/`, `packaged-http/`, `installed-http/` (35/35 each: harness stderr `running on private desktop WinSta0\vdmcp-harness-<pid>` + the desktop enumerated on `WinSta0`, supervisor→child processes, 8 tools, rename incl. while running, concurrency cap rejection at 2/2 for background and sync calls, list `last_run.failed_step`, killing the supervisor removes child + desktop), `tasks-polish-light/dark/light-bottom` (real-DOM E2E: A/B at 2/2 cap → run disabled + 「运行中 2/2 · 已达并发上限」, rows 「完成 6/6」 / 「失败 · 第 2 步 expect」, rename + validation, text filter + 「只看运行中」, final D/E at 「运行中 1/2 · sleep」 with 50 % bar), `packaged-tasks-polish-light`, `installed-tasks-polish-light`, `regression/` (7 older preludes), `linux-http-smoke.json` / `packaged-linux-http.json` (17/17 each), `packaged-win-env.*`, `packaged-linux-env.*` (all `26.0.0-alpha.14`); Alpha 15 state filter & runtime cap `docs/evidence/alpha15/` — `state-cap-light.*` / `state-cap-dark.*` (real-DOM E2E with `VDMCP_HARNESS_MAX_RUNNING=1`: 0/1 → A runs 1/1 at cap, idle B 运行计划 disabled + 「运行中 1/1 · 已达并发上限」; 应用 cap 2 via `#vdmcp-max-running` → 1/2, B runs → 2/2; state filter 运行中 → A/B, 未运行 → C, 已完成 / 失败 → empty hint, 全部 → 3; after A/B finish 已完成 → 「完成 4/4」/「完成 3/3」; C fails → row 「失败 · 第 2 步 expect」, 失败 → only C; 已完成 + 只看运行中 → empty hint; invalid caps 0 / 17 rejected locally, 3 applied, back to 2; final visual state = 失败 → only C), `packaged-state-cap-light.*`, `installed-state-cap-light.*`, `win-http-live/` / `packaged-http/` / `installed-http/` (41/41 checks each: 9 tools, `vd_task_set_max_running` validation 0 / 17 / "2" keeps the cap, raise 2→3 while 2 run → status 3 with running_count 2, lower 3→2 → status 2, all Alpha 14 checks), `regression-summary.json` (8 older preludes pass), `linux-http-smoke.json` / `packaged-linux-http.json` (22/22 each: 9 tools, setmax 0 / 17 errors, 4→6 reflected in status, back to 4 previous 6), `packaged-win-env.*`, `packaged-linux-env.*` (all `26.0.0-alpha.15`).

## Repository layout

```text
crates/vdmcp-core     desktop backend (win.rs / stub.rs)
crates/vdmcp-uia      UI Automation layer (win.rs / stub.rs + pure rules in lib.rs)
crates/vdmcp-mcp      MCP stdio server binary `vdmcp-mcp` (tools + JSON-RPC layer)
crates/vdmcp-harness  Built-in task harness binary `vdmcp-harness` (`vd_task_*` + MCP client; stdio or `--http`)
crates/vdmcp-http     Shared Streamable HTTP transport (`LineHandler` trait + generic `HttpServer`) used by both servers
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
| Alpha 8 | Studio monitor redesign: narrow sidebar, full-width stage, bottom dock, on-demand actions drawer, `Ctrl K` command palette; no dot-grid, badges, pills or coloured status dots |
| Alpha 9 | Distribution + transport: electron-builder packaging (NSIS / AppImage / dmg config) with bundled Rust binaries and a white-tile Lucide `monitor` icon; `vdmcp-mcp --http` Streamable HTTP (sessions, local `Origin`, optional Bearer token) |
| Alpha 10 | Live refresh in the monitor (default on, persisted, 1.2 s), `vdmcp-<name>` custom-named desktops attachable via `vd_attach`, Windows IME / input-indicator helper windows filtered out |
| Alpha 11 | Streamable HTTP for the built-in harness (`vdmcp-harness --http`, default `127.0.0.1:7332/mcp`, one task table + one `vdmcp-mcp` child per session) on a transport shared with `vdmcp-mcp` via the new `vdmcp-http` crate (this) |
| Alpha 12 | Parallel harness tasks: one `vdmcp-mcp` child per task, `vd_task_run {wait:false}` background plans, new `vd_task_wait` (timeout + progress), `vd_task_status` progress snapshots, cancellable `sleep` and `vd_task_close` (this) |
| Alpha 13 | Parallel task console in the monitor: multi-task list, `vd_task_run {wait:false}` background submission with 300 ms polling, live progress bar, per-task 「取消并关闭」, task screenshots, smoke cleanup on failure (this) |
| Alpha 14 | Harness self-hosts on a private `lpDesktop` (Windows; `WinSta0\vdmcp-harness-<pid>`, inherited stdio handles, kill-on-close job, `--no-private-desktop`); task console: `vd_task_rename` (8 tools), goal filter + 只看运行中, inline rename, failed step on the row (`last_run.failed_step`), concurrency cap `max_running`; monitor `backgroundThrottling: false`; smoke `capturePage()` retry (this) |
| Alpha 15 | Task console: state filter select (`#vdmcp-task-filter-state`: 全部状态 / 运行中 / 已完成 / 失败 / 未运行, combined with text filter + 只看运行中) and editable runtime concurrency cap (`#vdmcp-max-running` + 应用 → 9th harness tool `vd_task_set_max_running {max_running}` 1–16; local validation 「并发上限必须是 1–16 的整数」); CSS fix (`width: auto` vs the generic `.input{width:100%}`) so the cap control stays in view; timing-robust cap tests (this) |
| Alpha 15+ | Hardening, SSE streaming / server-initiated messages, code signing and macOS verification |

## License

**AGPLNC-3.0** — GNU AGPL-3.0 with the Anthropic Exclusion. See [LICENSE](LICENSE).
SPDX: `LicenseRef-AGPLNC-3.0`. This is a source-available copyleft license, not an OSI-approved open source license.