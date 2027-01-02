# Architecture

<!-- GitHub@StarsailsClover -->

## Alpha 1 — desktop backend

```text
vdmcp (CLI)
  └─ vdmcp-core
       Desktop::create          CreateDesktopW("VD-<pid>-<n>") in WinSta0
       Desktop::launch          CreateProcessW with STARTUPINFOW.lpDesktop = "WinSta0\<name>"
       Desktop::windows         EnumDesktopWindows (pid, title, rect, visible)
       Desktop::capture         GetWindowDC + CreateCompatibleDC/Bitmap + PrintWindow(PW_RENDERFULLCONTENT)
                                + GetDIBits (top-down 32bpp BI_RGB) → BGRA→RGBA → PNG
       Desktop::click_client    PostMessageW: WM_MOUSEMOVE → WM_LBUTTONDOWN/UP (client coords)
       Desktop::type_text       PostMessageW: WM_CHAR per character (newline → '\r')
       Desktop::press_key       PostMessageW: WM_KEYDOWN (release_key sends WM_KEYUP)
```

Why not `SendInput`: it injects at the session input queue and lands on the
*active* desktop — on a private desktop it would hit the user's screen. Why not
screen-DC capture: the private desktop is never composited.

Why one `WM_CHAR` per character and one `WM_KEYDOWN` per key: a normal message
loop calls `TranslateMessage`, which synthesises `WM_CHAR` from key messages;
posting both double-delivers every character.

Thread safety: handles are stored as integers inside `Desktop` and `WindowInfo`
(`hwnd: i64`), so values are `Send + Sync` without `unsafe impl`.

## Alpha 2 — vdmcp-uia

```text
vdmcp desktop uia-smoke
  └─ vdmcp-uia
       Uia::new               CoInitializeEx(MTA) + CoCreateInstance(CUIAutomation8)
       scan(hwnd)             ElementFromHandle → FindAll(TreeScope_Descendants, TrueCondition)
                              → filter (type map incl. WinForms Pane by class, offscreen, ≥4px,
                                intersect client rect) → Control{name,type,automation_id,class,
                                native_hwnd, rect, clipped, enabled, invokable, toggleable,
                                selection_item, legacy_default, value}
       find(query)            pure match_control(): normalise → candidates → score → decisive
       probe(control, 120ms)  two rescans: ≤160px from original centre, ≤90px between scans,
                              stable if centre moves ≤ 4 px
       invoke(control)        InvokePattern → TogglePattern → SelectionItemPattern →
                              LegacyIAccessible DoDefaultAction → PostMessage click fallback
       set_value / get_value  ValuePattern SetValue / CurrentValue
       signature(hwnd)        hash of scanned control signatures (before/after verification)
```

Matching rules (ported from PrimaPoint `electron/uia.cjs` and covered by unit tests):
`100` exact name, `82 + min(10, len)` candidate inside name, `68 + min(12, len)` name
inside candidate; decisive = top ≥ 82 and ≥ 6 ahead of the runner-up. `automation_id` is
scored like a name. Punctuation includes 「」《》 in addition to PrimaPoint's set.
No `FromPoint` / `WindowFromPoint` anywhere (active-desktop semantics).
`Uia` is created and used on one thread; COM is uninitialised on drop when it was
initialised here.

## Alpha 3 — vdmcp-mcp

```text
MCP client ──stdio (newline-delimited JSON-RPC 2.0)──► vdmcp-mcp
   initialize / ping / tools/list / tools/call        Server::handle_line → dispatch
   notifications (no id) are ignored                   Session (managed desktops + launched pids)
                                                       └─ vdmcp-core (create/launch/windows/capture/input/kill)
                                                       └─ vdmcp-uia  (scan/find/probe/invoke/set_value/signature)
```

Tools: `vd_status`, `vd_open`, `vd_list`, `vd_windows`, `vd_launch`,
`vd_screenshot` (image/png content block + metadata text block), `vd_scan`,
`vd_find`, `vd_act` (invoke | set_value; match → probe → act → rescan +
signature compare → `changed`), `vd_input` (click/move/text/key/release_key),
`vd_close`, `vd_close_desktop`.

Rules:
- A `window` handle is accepted only if it currently belongs to a window on a
  managed virtual desktop (`resolve_window`), so a stray handle cannot make the
  server capture or touch the user's own windows.
- Tool-level failures → `{isError: true, content: [text]}`; protocol errors →
  JSON-RPC error (`-32700` parse, `-32601` method, `-32602` unknown tool).
- `vdmcp-mcp` sets `SetProcessDpiAwarenessContext(PMv2)` at startup: posted
  input coordinates are physical pixels and UIA rectangles match them
  (measured at 125% scaling: a DPI-unaware process had (60,40) delivered as
  (75,50) to a DPI-aware target window).
- `Control.signature()` now includes `toggle_state`, so toggling a check box
  is visible to `vd_act`'s after-check.

Verification: `vdmcp desktop mcp-smoke --server vdmcp-mcp.exe --target
vdmcp-target.exe --out smoke-out` (a minimal Rust JSON-RPC client, 18 checks,
evidence in `docs/evidence/alpha3/`).

## Alpha 4 — vdmcp-harness

```text
outer MCP client ──stdio──► vdmcp-harness ──stdio (MCP client)──► vdmcp-mcp ──► vdmcp-core / vdmcp-uia
   vd_task_* tools            Harness (tasks, step executor)        vd_* tools      private desktop
```

- The harness is both an MCP server (`vd_task_*`) and an MCP client of
  `vdmcp-mcp`. **Since Alpha 12 each task lazily spawns its own inner
  `vdmcp-mcp` child** on `vd_task_start` (path: `--server`,
  `$VDMCP_MCP_SERVER`, else sibling `vdmcp-mcp(.exe)`), so tasks no longer
  share one control pipe; see the Alpha 12 section below.
- A task owns one desktop (`vd_open`), tracks the `pid` and current `window`
  from its `launch` step, an optional `out_dir` for PNG screenshots, and a
  history of step records (`op`, `ok`, `error`, `result`, `ms`).
- Tools (9 since Alpha 15): `vd_task_start`, `vd_task_run` (declarative plan;
  stops at the first failure unless `continue_on_error`; `wait:false` runs it
  in the background; rejected with `concurrency limit reached…` when
  `max_running` plans already run), `vd_task_wait` (block until a background
  plan ends or `timeout_ms` elapses, default 30 s), `vd_task_step` (one step),
  `vd_task_status` (non-blocking snapshot: counters, `running`, `current_op`,
  `executed/total`, `last_run` with `failed_step`, recent history, or all
  tasks + `max_running` / `running_count`), `vd_task_rename` (Alpha 14: set a
  task's goal / label, 1–200 chars, allowed while running),
  `vd_task_set_max_running` (Alpha 15: `{max_running}` integer 1–16, changes
  the session cap at runtime even while plans run; returns
  `{ok, previous, max_running, running_count}`; lowering below the running
  count only blocks new runs),
  `vd_task_screenshot` (PNG image block + metadata, saved when `out_dir` is
  set), `vd_task_close` (cancel a running plan, `vd_close_desktop` + drop the
  task's child + forget the task; returns `cancelled_run`).
- Step ops: `open`, `launch`, `windows`, `scan`, `find`, `act`, `input`,
  `screenshot`, `sleep`, `expect`, `close`, `close_desktop`. `expect` kinds:
  `text` (control name or value contains), `toggle` (`toggle_state`),
  `value` (`automation_id` → `value`), `log` (file contains), `last` (dotted
  path into the previous step's result, `equals` / `contains`), `file_exists`.
  Failed steps are `isError: true` tool results carrying the JSON observation.
- Bulky inner results are trimmed before returning: `controls` →
  `controls_count`, `candidates` → top 3 + `candidates_count`.
- `Harness::drop` best-effort closes open desktops and kills the inner server.
- Alpha 14 hosts the harness process itself on a private desktop
  `WinSta0\vdmcp-harness-<pid>` and keeps the control-plane connection alive
  through inherited stdio handles (see the Alpha 14 section); since Alpha 15
  the concurrency cap is runtime-adjustable via `vd_task_set_max_running`. Not yet done: an
  LLM planner inside the harness — today the outer agent supplies the plan or
  individual steps.

Verification: `vdmcp desktop harness-smoke --harness vdmcp-harness.exe
--target vdmcp-target.exe --out smoke-out` (12 checks, 17-step plan, evidence
in `docs/evidence/alpha4/`).

## Alpha 5 — Electron monitor (`monitor/`)

A separate Electron 45 app (own `package.json`, not a Cargo crate) that acts
as the human-facing control plane for `vdmcp-mcp`:

- Shell follows PrimaFrame Quantum on Electron: `electron/main.cjs`
  (window, privilege hardening, IPC) → `electron/preload.cjs` (frozen
  `window.vdmcp = { call(op, args), env() }`) → React 19 renderer in
  `src/` bundled by Vite 8 to `dist/` (relative base, loaded from disk).
- `main.cjs` owns the only `McpStdioClient` (`electron/mcp-client.cjs`,
  zero-dependency NDJSON JSON-RPC 2.0). It validates the IPC sender and maps
  a fixed whitelist (`status/list/open/windows/launch/screenshot/scan/find/
  act/input/close/closeDesktop`) onto the 12 `vd_*` tools; the page can not
  call arbitrary MCP methods. Server lookup: `$VDMCP_MCP_SERVER` →
  `target/release` → `target/debug` next to the repo root.
- BrowserWindow defaults: `contextIsolation: true`, `sandbox: true`,
  `nodeIntegration: false`, `webviewTag: false`; `setWindowOpenHandler`
  denies popups; `will-navigate` only allows the app URL; all permission
  requests are denied; `index.html` carries a strict CSP (`'self'` only).
- Renderer layout on a 12-column × 24-row grid: topbar (rows 1–2), desktop
  rail (2 cols), window stage (7 cols; narrower window 6), inspector
  (3 cols; narrower 4); stacks below 1000 px. Tokens live in
  `src/styles/tokens.css` (Sails: serif display / sans body / mono data,
  concentric radii 18/14/10/7, warm-paper light + graphite dark, accent only
  for presence and focus, `prefers-reduced-motion`, tabular numerals).
- State lives in `App.tsx`: status → desktop → windows → window → capture →
  controls; every mutating action (launch, act, input, close) re-reads status,
  re-captures, and appends to the activity log. `vd_act` also triggers a quiet
  re-scan so control states (toggle/value/count) stay fresh.
- Smoke hooks: `VDMCP_MONITOR_SMOKE_OUT` → `capturePage()` to PNG + JSON state
  snapshot, `VDMCP_MONITOR_SMOKE_PRELUDE` → a renderer-side script that drives
  the real DOM before capture, then desktops created by the run are closed.
- Design record: `_devdocs/alpha5-monitor-design.md`; evidence:
  `docs/evidence/alpha5/` (Linux stub smoke + Windows 11 live light/dark E2E).

## Alpha 6 — Task console in the monitor (`vdmcp-harness`)

The monitor gains a second, lazily spawned MCP client so a human can drive the
built-in task harness from the same window:

- **Two identities, one binary set.** `main.cjs` keeps the original
  `McpStdioClient` for `vdmcp-mcp` (`serverInfo.name = vdmcp-mcp`) and a
  `getHarness()` singleton for `vdmcp-harness`, spawned with
  `--server <resolveServerPath()>` so the harness's inner MCP client uses the
  same `vdmcp-mcp` binary. The stdio client constructor takes
  `expectedServer` (default `vdmcp-mcp`), `label` and `env`; a handshake whose
  `serverInfo.name` differs is rejected and the child is killed.
  `resolveHarnessPath` follows `$VDMCP_HARNESS_SERVER` → `target/release` →
  `target/debug`, mirroring `resolveServerPath`.
- **Whitelisted IPC.** `vdmcp:task` (sender-validated like `vdmcp:call`)
  maps six ops `start/run/step/status/screenshot/close` onto the six
  `vd_task_*` tools after filtering argument keys per op. `run` gets a 240 s
  timeout (a plan can launch, sleep and expect), others 30–120 s. The bridge
  is still frozen: `window.vdmcp = { call, task, env }`.
- **TaskPanel** (`src/components/TaskPanel.tsx`) owns the task UI state
  (goal, plan text, task id, last run, last step, inline screenshot, cursor,
  busy, error) and exposes `getTaskSnapshot()` to the smoke hook. Buttons:
  开始任务 (`vd_task_start` then immediate `vd_task_status`), 运行计划
  (parses the plan text as a JSON array → `vd_task_run`; if the harness
  returns `isError` with a JSON payload it is parsed and shown as “卡在第 N
  步”), 下一步 (`plan[cursor]` → `vd_task_step`), 刷新状态 (`vd_task_status`,
  recovering the first task when no id is held), 任务截屏
  (`vd_task_screenshot`, PNG shown inline with saved path), 关闭任务
  (`vd_task_close`, state cleared). Task events go to the shared Activity log.
- **Process hygiene.** Smoke cleanup now first closes every open task via
  the harness (`vd_task_status` → `vd_task_close` for each), then runs the
  existing `vd_status` / `vd_close_desktop` fallback through the monitor's
  own client, then `stopClients()`. `before-quit` stops both clients.
- **Known boundary.** Managed desktops are per `vdmcp-mcp` process. A task's
  desktop is created by the harness's inner `vdmcp-mcp`, so the monitor's own
  client (`vd_status` / `vd_windows`) cannot see it: the rail and stage stay
  on the monitor session, while the Task tab shows the task's own status,
  screenshot and history. Desktop attach/sharing across processes is left
  for a later alpha.
- Step payload: `vd_task_step` returns `index = history.len() - 1` alongside
  `op/ok/error/ms/step_count`; the TaskPanel's 上一步 runline uses it (and
  falls back to the advanced `cursor` if an older harness omits it).
- Smoke reload handshake (smoke-only, `SMOKE_OUT` guard): the prelude may
  return `{ reload: { delay } }`; `main.cjs` reloads the renderer and re-runs
  the prelude on the next `did-finish-load` (max 3 reloads). Used to verify
  刷新状态 recovering an open harness task after the renderer state is lost;
  `smoke.mjs` timeout is 180 s.
- Design record: `_devdocs/alpha6-task-console.md`; evidence:
  `docs/evidence/alpha6/` (`live-task-light.png` / `live-task-dark.png` +
  JSON snapshots, Windows 11 real machine, E2E `scripts/prelude-task-e2e.js`,
  6-step plan `6/6 全部通过`, task screenshot 480×320; branch E2E
  `scripts/prelude-task-branches-e2e.js`, `live-task-branches-*.png`: failing
  plan `#4/4 expect`, exhausted 下一步, reload + status recovery (4 steps /
  3 ok / 1 failed), single-step ×3, task screenshot `Count: 1`).

## Alpha 7 — Cross-session attach & manual takeover

A task desktop is created and owned by the harness's inner `vdmcp-mcp`
process. Alpha 7 lets the monitor's **own** `vdmcp-mcp` session join that
desktop without taking ownership:

- **`Desktop::open(name)`** (`vdmcp-core`): `OpenDesktopW(PCWSTR(name), 0,
  false, DESKTOP_ALL_ACCESS)` in the caller's window station, then
  `verify()` reads the name back from the handle and must equal `name`.
  Available only when the desktop exists in the same window station and the
  caller has access (same user / session).
- **`is_vdmcp_desktop_name(name)`** (pure, tested): only
  `vdmcp-<digits>-<digits>` may be attached. `Default`, `Winlogon`,
  `WinSta0\Default`, custom `vd_open` names and anything else are refused by
  `vd_attach` before any Win32 call.
- **`vd_attach {desktop}`** (`vdmcp-mcp`, tool 13): refuses names outside the
  scheme and desktops already managed (opened or attached) by the session;
  opens the desktop, verifies the name, counts visible windows and pushes a
  `ManagedDesktop { desktop, pids: [], attached: true }`. From then on the
  ordinary `vd_windows` / `vd_screenshot` / `vd_scan` / `vd_find` / `vd_act` /
  `vd_input` / `vd_launch` work on it unchanged (`resolve_window` checks
  handles against every managed desktop, attached ones included).
- **Ownership stays with the creator.** `vd_close_desktop` on an attached
  desktop kills only processes *this* session launched on it (normally none)
  and drops the handle — `CloseDesktop` then only detaches; the desktop and
  the harness processes are untouched. The payload reports
  `{attached: true, detached: true, killed: []}`. `vd_status` / `vd_list`
  include `"attached": bool` per desktop.
- **Visible windows only.** `EnumDesktopWindows` also returns the zero-size
  hidden helper windows every desktop carries (`Tooltip`, IME / TSF text
  services, hook message windows). `Desktop::visible_windows()` /
  `is_visible_window` (`visible && width > 0 && height > 0`) is used by
  `vd_windows`, `vd_status` window counts and `vd_attach`'s window count;
  `Desktop::windows()` (raw) stays behind `resolve_window`,
  `windows_of` / `wait_for_window` so hidden or not-yet-shown app windows
  are still launchable/capturable when their handle is known. Measured on
  Windows 11: a task desktop with `vdmcp-target.exe` reported 9 raw windows
  (first was an invisible `Tooltip` whose `PrintWindow` fails) vs 1 visible
  app window.
- **Monitor (`monitor/`).** `main.cjs` whitelist adds `attach` → `vd_attach`.
  `App.tsx` keeps `tasks` from `vd_task_status {}` (fetched on connect, on
  refresh, after a task starts and after a task closes) and passes them to
  `DesktopRail`, which shows a **任务桌面 · Harness** group for open tasks
  whose desktop is not attached yet (button `data-action="attach-task"`).
  `handleAttachTask(name)` → `vd_attach` → `setTab("controls")` →
  `vd_status` → `selectDesktop(name)` → `vd_windows` → `vd_screenshot` of the
  largest window (monitor sorts windows by area descending so the main app
  window leads the tabs and is auto-selected). Attached rail rows show a
  `附着` badge, `Harness` in the owner slot and an unplug button that only
  calls `vd_close_desktop` (detach). `TaskPanel` re-hydrates from the harness
  on mount (dock tab switches unmount it) and reports task start/close;
  `handleTaskClosed` detaches from a closed task's desktop when attached
  (and selects the next desktop if it was on stage). After attach, 扫描 /
  查找 / 调用 Invoke / 设值 / 原始输入 / 启动程序 all execute through the
  monitor's own `vdmcp-mcp` session on the task desktop.
- **Smoke cleanup.** Tasks are closed first via `vd_task_close`; the
  monitor-side attached handle is then detached by the existing
  `vd_status` → `vd_close_desktop` fallback, so the desktop object is
  destroyed when both handles are gone. No residual `electron` / `vdmcp*`
  processes after either Alpha 7 run.
- Design record: `_devdocs/alpha7-attach-takeover.md`; evidence:
  `docs/evidence/alpha7/` (`live-attach-light.png` / `live-attach-dark.png` +
  JSON snapshots, real-DOM E2E `scripts/prelude-attach-e2e.js`: task plan
  `6/6` `Count: 1` → rail lists `vdmcp-<pid>-0` → 附着 → stage
  `VDMCP Target` 480×320 → scan 4 → pick `Increment` → find 100 → Invoke →
  `界面已变化`, `Count: 2`, `shot_seq 1 → 2`).

## Alpha 8 — studio monitor shell

- **Layout.** `App.tsx` renders a 232 px `<Sidebar>`, a `<main class="workbench">`
  (12-column × 24-row grid: stage rows 1–15, dock rows 16–24; with the Task tab
  active stage 1–9 / dock 10–24) and, when open, an absolutely positioned
  `<div class="drawer inspector">` (368 px) floating on the right. No backend
  behaviour changed.
- **Sidebar** (`components/Sidebar.tsx`) replaces `TopBar` + `DesktopRail`:
  brand + `监视台 · <version>`, desktops (create `data-action="new-desktop"`,
  row `.desktop-item.is-active`, hover close/detach), the 任务桌面 group
  (`.task-desk-item[data-task-desktop]`, `data-action="attach-task"`), footer
  note, connection state, refresh and theme buttons.
- **Stage** (`components/WindowStage.tsx`): serif `.window-title`, plain-text
  `.win-tab` tabs over titled windows only when more than one, `Ctrl K` and
  操作 buttons, single flat `.viewport` with `.shot-img`, inline empty / error /
  unsupported states. Exports `ShotState`, `ActionSection`, `controlStateText()`.
- **Dock** (`components/Dock.tsx`): `.dock-head` tabs
  `data-action="tab-controls|tab-activity|tab-task"`, `.dock-tools` with
  `480×320 · 18:41:53`-style meta and `capture` / `scan` icon buttons; body
  renders the control table (name / type / Automation ID / state as plain
  text), the activity log (icon only on errors) or `<TaskPanel>`.
- **Actions drawer** (`components/Inspector.tsx`): props `focus: {section, at}`
  and `onClose`; `useEffect` focuses the matching field (query / text / path)
  and scrolls it into view. Kept selectors: `find`, `invoke`, `set-value`,
  `launch`, `close-actions`, `#vdmcp-launch-path`, `.result-card .result-name`,
  `.result-note`.
- **Command palette** (`components/CommandPalette.tsx`): token filter over
  label/group/hint/keywords; `ArrowUp/Down`, `Enter` (closes then runs),
  `Esc` handled globally in `App.tsx`; commands cover actions, panels, desktop
  switching and attaching task desktops.
- **Smoke snapshot** gains `actions_open` and `palette_open`; `panels` stays 0.
- Verification: Windows 11 real machine, Electron 45.8.2 — `main-light/dark`,
  `attach-light/dark`, `palette-light/dark` (new `prelude-palette-e2e.js`),
  `task-light/dark`, `task-branches-light`; evidence `docs/evidence/alpha8/`.

## Alpha 9 — distribution (electron-builder) + Streamable HTTP

- **Packaged layout.** `electron-builder` builds from `monitor/`: `files` are
  `dist/**/*`, `electron/**/*` and `package.json` (inside `resources/app.asar`;
  renderer deps are bundled by Vite, so `dependencies` is empty and no
  `node_modules` ships); `extraResources` copies
  `target/release/{vdmcp-mcp,vdmcp-harness}[.exe]` to `resources/bin/`.
  Targets: Windows NSIS x64 (assisted installer, choosable directory, desktop
  shortcut), Linux AppImage (`virtualdesktopmcp`, `virtualdesktopmcp.desktop`),
  macOS dmg (config only at Alpha 9; Alpha 23 adds an unsigned `--dir` app
  build in CI). Output goes to `monitor/release/` (git-ignored).
- **Icon.** `monitor/scripts/make-icon.py` draws a white rounded tile with the
  Lucide `monitor` glyph (`#111111`, stroke 2, 4× supersampling) into
  `monitor/build/icon.svg|png|ico` and `monitor/electron/icon.png` (runtime
  `BrowserWindow` icon).
- **Binary lookup.** `main.cjs` passes `BINARY_LOOKUP = { repoRoot,
  resourcesDir }` where `resourcesDir = app.isPackaged ?
  process.resourcesPath : null`. `mcp-client.cjs#findBinary` resolves in order:
  env override (`VDMCP_MCP_SERVER` / `VDMCP_HARNESS_SERVER`) →
  `<resourcesDir>/bin/<exe>` → `<resourcesDir>/<exe>` → `<repo>/target/release`
  → `<repo>/target/debug`. `vdmcp:env` additionally reports `packaged` and
  `resourcesDir`.
- **Streamable HTTP transport** (`crates/vdmcp-mcp/src/http.rs`, std threads +
  `TcpListener`, no new crates). `vdmcp-mcp [--stdio] | [--http [ADDR]] [--token
  T]`, default `127.0.0.1:7331` (`VDMCP_HTTP_ADDR`), endpoint `/mcp`.
  `initialize` POST → 200 JSON + `Mcp-Session-Id` (32 hex); later POSTs must
  carry the session header (request → 200 JSON, notification or client
  response → 202 empty; missing → 400, unknown/terminated → 404); `DELETE`
  terminates (204); `GET`/others → 405 `Allow: POST, DELETE` (Alpha 18 turns `GET /mcp` into the SSE stream; see Alpha 18). Session state is
  `Arc<Mutex<Server>>`, one thread per connection, `Connection: close`.
  Guards: local-only `Origin` (403), optional Bearer token (401 with
  `WWW-Authenticate`), `MCP-Protocol-Version` allow-list, 16 KB / 100 headers,
  4 MB body (413), chunked rejected (501), 20 s IO timeout, `-32700`/`-32600`
  error bodies. Non-loopback bind without a token exits with code 2.
  `vdmcp-harness` stays stdio.
- **Verification.** VM: `cargo test --workspace`, `npm test` 17/17, Linux dir +
  AppImage packaging and xvfb smoke (`packaged: true`, `serverPath` under
  `resources/bin`). Windows 11: MSVC release build, curl walk through `--http`,
  NSIS installer (`VirtualDesktopMCP-26.0.0-alpha.9-win-x64-setup.exe`,
  122,409,374 B), packaged-exe E2E (light main flow, dark palette flow),
  silent install → installed-exe E2E → silent uninstall. Evidence:
  `docs/evidence/alpha9/`; design record: `_devdocs/alpha9-distribution.md`.

## Alpha 10 — live refresh, custom-named attach, helper-window filter

- **Live refresh** (`monitor/src/App.tsx`, `components/Dock.tsx`):
  `live` state defaults to on and persists in `localStorage["vdmcp-monitor-live"]`
  (`"1"`/`"0"`); `LIVE_INTERVAL_MS = 1200`. The poll effect (deps `[live]`)
  reads a `liveState` ref (`busy`, desktop, hwnd, live) plus `pollBusy`, skips
  while busy or when there is no desktop / hwnd, then each tick: `windows` →
  `stageOrder` → `setWindows`; if the current hwnd is gone picks the largest
  window and clears `shot` / `controls` / `find` / `lastAct` / `query`; then
  `screenshot` for that window and `setShot({ url, meta, at, seq: ++shotSeq })`.
  Interval cleanup sets `cancelled`. `capture(h, quiet, holdBusy)` keeps
  `busy` held across `handleAct` / `handleInput` (scan + capture + status
  refresh) so polling yields to manual actions; failure paths release `busy`
  early. Dock gains a plain-text `实时` toggle (`data-action="toggle-live"`,
  `aria-pressed`, `.tool-toggle.is-active { color: var(--accent) }`); command
  palette gains toggle-live (`activity`). Snapshot: `live`. New E2E
  `scripts/prelude-live-e2e.js`: live on → new desktop → launch → drawer
  closed → `shot_seq` grows with no click → off freezes it for 2.8 s →
  on resumes → scan → pick Increment → find → invoke (`界面已变化`) → one
  more poll frame.
- **Desktop naming** (`vdmcp-core::is_vdmcp_desktop_name`): `vdmcp-` prefix
  (case-sensitive) + 1–48 chars of `[A-Za-z0-9._-]` (`VDMCP_DESKTOP_SUFFIX_MAX`).
  `vd_open {name}` and `vd_attach {desktop}` share it (`invalid desktop name …`
  for open, `vdmcp-<name>` wording in attach errors and tool descriptions);
  `vd_task_start`'s `desktop` description synced. Core tests 6 → 7, MCP tests
  13 → 14.
- **Helper-window filter** (`vdmcp-core` `is_system_helper_window_class`,
  `win.rs::window_class` via `GetClassNameW`): skip `IME`, `MSCTFIME UI`,
  `UAC_InputIndicatorOverlayWnd`, `UAC Input Indicator`,
  `Touch Tooltip Window` in `window_info()`. On Windows 11 a target with an
  Edit control on a private desktop creates four `WS_VISIBLE` 50×50 untitled
  helper windows (two IME, two input-indicator) with the app's own pid at the
  bottom-right of the monitor; filtering only IME left `windows: 3`, filtering
  all five gives `windows: 1`.
- **Verification.** VM: `cargo test --workspace` (core 7, harness 7, mcp 14),
  `npm run build`, `npm test` 17/17, Linux release build, AppImage
  `VirtualDesktopMCP-26.0.0-alpha.10-linux-x86_64.AppImage` (127,237,142 B) and
  `linux-unpacked` (278 MB) smoke under xvfb (`packaged: true`,
  `resources/bin` paths). Windows 11: debug + release MSVC builds;
  `prelude-live-e2e.js` light ×3 / dark ×1 all `ok: true` (`windows: 1`,
  `shot_seq` 7/8); regressions `prelude-e2e.js`, `prelude-palette-e2e.js`,
  `prelude-task-e2e.js`, `prelude-attach-e2e.js` all `ok: true`; NSIS
  `VirtualDesktopMCP-26.0.0-alpha.10-win-x64-setup.exe` (122,411,205 B;
  `win-unpacked` 360.7 MB / 76 files), packaged env probe (`packaged: true`,
  `appVersion: 26.0.0-alpha.10`), packaged-exe live E2E light + dark, silent
  install → installed-exe live E2E → silent uninstall (directory and shortcuts
  removed). Evidence: `docs/evidence/alpha10/`; design record:
  `_devdocs/alpha10-live-refresh.md`.

## Alpha 11 — shared Streamable HTTP transport, harness `--http`

- **One transport, two servers** (`crates/vdmcp-http`): the Streamable HTTP
  implementation that lived in `vdmcp-mcp/src/http.rs` is now a workspace
  crate (only `serde_json`, no new dependencies). `LineHandler` is one
  newline-delimited JSON-RPC instance (`fn rpc_line(&mut self, line: &str) ->
  Option<String>`); `HttpServer<F, T>` (`bind(addr, token, realm, factory)`,
  `local_addr`, `run`) calls `factory` once per `initialize` and keeps one
  `Arc<Mutex<T>>` per session; `serve(name, version, addr, token, factory)`
  binds and prints `"{name} {version} — Streamable HTTP listening on
  http://{addr}/mcp (POST JSON-RPC 2.0; Ctrl-C to stop)"` to stderr. Routing
  and guards are unchanged: `/mcp` only (query ignored), 32-hex
  `Mcp-Session-Id` (two salted `RandomState` hashes → 128 bits), `202` for
  notifications/client responses, `DELETE` → `204` (missing header `400`,
  unknown session `404`), `GET` → `405` + `Allow: POST, DELETE` (Alpha 18 turns `GET` into the SSE stream; see Alpha 18), loopback
  `Origin` only (`localhost`, `127.0.0.1`, `[::1]` → else `403`), optional
  Bearer token (`401` + `WWW-Authenticate: Bearer realm="<name>"`),
  `MCP-Protocol-Version` in `2025-06-18` / `2025-03-26` / `2024-11-05`,
  16 KB headers / 4 MB body / 20 s IO timeout, `-32700` / `-32600` on bad
  bodies. `DELETE` drops the handler after removing it from the map (outside
  the map lock), so cleanup never blocks other sessions.
- **`vdmcp-mcp`** (`src/http.rs`): a thin adapter — `impl LineHandler for
  Server` delegating to `handle_line`, `DEFAULT_HTTP_ADDR = "127.0.0.1:7331"`,
  `serve(addr, token)` → shared `serve(SERVER_NAME, VERSION, …)`, and
  re-exports (`HttpServer`, `LineHandler`, `MCP_PATH`,
  `SUPPORTED_PROTOCOL_VERSIONS`, `is_local_origin`, `is_loopback`) so
  `vdmcp_mcp::http::*` and `main.rs` stay unchanged. The 5 socket tests moved
  to `vdmcp-http` against a canned `Stub` handler; new
  `session_handler_is_dropped_on_delete` and `loopback_addr_classification`.
  `vdmcp-mcp` keeps one real-socket integration test against the real
  `Server` (13 tools, `vd_status`, `DELETE` → `404`).
- **`vdmcp-harness`** (`src/main.rs`, `src/lib.rs`): `--http [ADDR]` (optional
  value: next arg only if it does not start with `-`), `--http=<addr>`,
  `--token <T>` / `--token=<T>`, `--stdio` (resets to stdio; last flag wins),
  `--server <path>` for both transports. Default address `127.0.0.1:7332`
  (`VDMCP_HARNESS_HTTP_ADDR` overrides); token `--token` →
  `VDMCP_HARNESS_HTTP_TOKEN` → `VDMCP_HTTP_TOKEN`. Non-loopback address
  without a token → message + exit 2. `impl LineHandler for Server` and
  `serve_http(addr, token, server_path)` → shared `serve` with
  `SERVER_NAME = "vdmcp-harness"` (also the auth realm). The factory builds
  `Server::new(Harness::new(server_path.clone()))` per session: an independent
  task table and an independent, lazily spawned `vdmcp-mcp` child (spawned on
  the first tool that needs it, e.g. `vd_task_start`; `vd_task_status {}`
  answers without one). `DELETE /mcp` drops the handler → `Harness::drop`
  calls `vd_close_desktop` on tasks still open → `McpClient::drop` kills and
  waits the child. New real-socket test
  `http_transport_serves_task_tools_and_ends_sessions`: `initialize`
  (`serverInfo.name = vdmcp-harness`, version) → `202` notification → 6
  `vd_task_*` → `vd_task_status {}` = `{ok:true,tasks:[]}` → missing session
  `400` → `DELETE` `204` → reuse `404`.
- **Verification.** VM: `cargo test --workspace` — core 7, harness 8,
  `vdmcp-http` 7, `vdmcp-mcp` 10, `vdmcp-uia` stub 6; `npm run build`,
  `npm test` 17/17; release binaries 10.8 s; two live processes on 7331/7332
  (`docs/evidence/alpha11/linux-http-smoke.json`), non-loopback refusal exit
  2. Windows 11: MSVC debug (12.0 s) + release workspace (1 min 53 s);
  `cargo test -p vdmcp-http -p vdmcp-harness -p vdmcp-core` (7 / 8 / 7);
  real-device HTTP E2E (`docs/evidence/alpha11/win-http-live/`): harness +
  mcp HTTP servers side by side on 7332/7331; initialize, 6 `vd_task_*`,
  `vd_task_start`, `vd_task_run` 6-step plan on the real target window
  (`Count: 1`, screenshot saved), status, close, `DELETE` (inner
  `vdmcp-mcp.exe` exits), Bearer token (`realm="vdmcp-harness"`), foreign
  `Origin` 403, no residual processes — 20/20 checks. Packaging:
  `VirtualDesktopMCP-26.0.0-alpha.11-win-x64-setup.exe` (122,443,449
  B) and `VirtualDesktopMCP-26.0.0-alpha.11-linux-x86_64.AppImage`
  (127,290,260 B). Design record: `_devdocs/alpha11-harness-http.md`.

## Alpha 12 — parallel harness tasks (one `vdmcp-mcp` child per task)

Harness (`crates/vdmcp-harness/src/lib.rs`) no longer owns a shared
`McpClient`. It holds `tasks: Vec<Arc<TaskCell>>`; a `TaskCell` keeps
`TaskCtx { client: McpClient, task: Task }` in a `Mutex<Slot>` together with
`running: bool`, a `done` condvar, a `cancel: AtomicBool` and a read
snapshot `TaskView` (`desktop`, `state`, `pid`, `window`, `shots`,
`step_count`, `ok_count`, `failed_count`, `last_error`, `history`, `running`,
`current_op`, `executed`, `total`, `last_run`). `vd_task_status {}` never
spawns anything.

- **Per-task child.** `vd_task_start` calls `spawn_inner()`: `McpClient::spawn`
  + `initialize` (checks `serverInfo.name == "vdmcp-mcp"`) and `vd_open` on
  that child; the task's desktop name is `vdmcp-<child pid>-<n>`. Tools reach
  the ctx via `take_ctx()` / `put_ctx()` / `publish()` / `wait_idle(timeout)`.
- **Background plans.** `vd_task_run {wait:false}` (default `wait:true`,
  backward compatible) returns `{ok:true, accepted:true, running:true,
  state:"running", executed:0, total, desktop, wait_tool:"vd_task_wait"}` and
  hands the plan to `run_plan_in_background` on a worker thread. The snapshot
  is refreshed after every step (`current_op` while a step is in flight,
  `executed/total`), `RunSummary {ok, cancelled, executed, total, steps, ms}`
  is stored as `last_run` at the end (sync runs record it too), then the ctx
  goes back to the slot, `running=false` and `notify_all`. After a run ends
  `executed/total/current_op` reset — the final numbers live in `last_run`.
- **`vd_task_wait {task_id, timeout_ms?}`.** Default `timeout_ms` 30000,
  clamped to `MAX_WAIT_TIMEOUT_MS = 86_400_000`; `0` polls once. On timeout:
  `isError:false, {ok:false, timed_out:true, running:true, state:"running",
  current_op, executed, total, desktop, timeout_ms}`. On completion:
  `{ok:run.ok, task_id, timed_out:false, running:false, ran:true, cancelled,
  executed, total, steps, desktop, pid, window, state, ms}` with
  `isError = !run.ok`. An idle task that never ran a plan returns `{ok:true,
  ran:false, timed_out:false, running:false, desktop, pid, window, state}`;
  an idle task with a previous run returns that summary (including a sync
  `vd_task_run`). Unknown task / invalid `timeout_ms` are tool errors.
- **Concurrency guard.** While a background plan runs, `vd_task_step`,
  `vd_task_run` and `vd_task_screenshot` return a tool error (`task <id> is
  running a plan in the background; wait for it with vd_task_wait or cancel
  it with vd_task_close`); `vd_task_status` is always non-blocking.
- **Cancel.** `exec_step` takes `cancel: Option<&AtomicBool>` (sync calls pass
  `None`); `sleep` uses `sleep_cancellable(ms, cancel)` in 25 ms slices
  (`SLEEP_SLICE_MS`) and reports `{slept_ms, cancelled}` (the step stays ok).
  The worker checks the flag before/after each step and at the end
  (`cancelled:true`, `all_ok:false`). `vd_task_close` cancels a running plan →
  `wait_idle(None)` waits for the in-flight step → `vd_close_desktop
  {kill_processes:true}` on that task's own child → removes the task → drops
  the client (kill + wait child); result gains `cancelled_run: bool`; a failed
  close restores the ctx and clears the cancel flag. `Harness::drop` (stdio
  EOF / HTTP `DELETE`) cancels and waits for all tasks, closes every
  `state=="open"` desktop via its own child, then drops each client.
- **Status output.** A single task adds `running`, `current_op`, `executed`,
  `total`, `last_run`, `history`; each `tasks[]` item adds `running`,
  `current_op`, `executed`, `total` (the last two shipped as a follow-up
  commit after the real-device E2E caught the missing `total`).
- **Monitor.** `monitor/electron/main.cjs` `TASK_OPS`: `run` gains key `wait`,
  new `wait: { tool: "vd_task_wait", keys: ["task_id","timeout_ms"],
  timeoutMs: 120000 }`. `monitor/src/types.ts`: `TaskInfo` /
  `TaskStatusResult` gain `running/current_op/executed/total/last_run`,
  `TaskRunResult` gains `accepted?/running?` with `steps?` optional. No UI
  structure change. `vdmcp-mcp` (13 tools) is untouched.
- **Tests and verification.**
  - `crates/vdmcp-harness/tests/parallel_tasks.rs` (`#![cfg(unix)]`, 7
    integration tests against a python3 fake inner MCP server that records
    each spawned PID and embeds it in the desktop name
    `vdmcp-fake-<pid>-<n>`): two overlapping tasks, `status` showing
    `running`/`current_op`, busy rejection, `wait` timeout then completion,
    `close` cancelling a long sleep, per-task child PIDs exiting on close,
    sync `vd_task_run` + `vd_task_wait` compatibility. A global `FORK_LOCK`
    serializes script creation and `vd_task_start` (concurrent fork while an
    executable is still being written caused `ETXTBSY`).
  - VM Linux: `cargo test --workspace` (core 7, harness 8 + 7, vdmcp-http 7,
    vdmcp-mcp 10, uia stub 6), `npm run build` + `npm test` 17/17; release
    binaries `26.0.0-alpha.12`; `docs/evidence/alpha12/linux-http-smoke.json`
    13/13; AppImage `VirtualDesktopMCP-26.0.0-alpha.12-linux-x86_64.AppImage`
    (127,315,066 B; `linux-unpacked` 74 files, 291,088,177 B);
    `packaged-linux-http.json` 13/13 on ports 7371/7372;
    `packaged-linux-env.*` (`packaged:true`, `appVersion 26.0.0-alpha.12`).
  - Windows 11 real device: MSVC debug 1 min 19 s, release 2 min 46 s;
    `cargo test -p vdmcp-harness -p vdmcp-core -p vdmcp-http` pass;
    `win-http-live/report.json` 34/34 checks (PIDs 24072/28800, desktop names
    `vdmcp-24072-0` / `vdmcp-28800-0`, deferred submit 17 ms / 46 ms, both
    `running` with `current_op:"launch"`, 6-step plans 2375 ms / 2244 ms
    overlapping, `close` cancels a 30 s sleep in 36 ms with
    `cancelled_run:true`, closing B leaves A's child alive, `DELETE` with a
    running task returns 204 in 84 ms and both children exit, no residual
    processes); `packaged-http/` and `installed-http/` (silent NSIS install,
    then uninstalled) each 34/34; setup exe 122,461,292 B, `win-unpacked` 76
    files / 378,440,173 B; `packaged-win-env.*` `appVersion
    26.0.0-alpha.12`.
  - Design record: `_devdocs/alpha12-parallel-tasks.md`; evidence README:
    `docs/evidence/alpha12/README.md`.

## Alpha 13 — monitor parallel task console

The harness gained parallel tasks in Alpha 12, but the monitor still behaved as
if there were one task: starting a second task was disabled, `运行计划` blocked
on a synchronous `vd_task_run`, and there was no progress or cancel control.
Alpha 13 wires the existing backend into the 「任务」 tab; the Rust crates only
bump the version to `26.0.0-alpha.13` (no behaviour change, tool counts stay
13 for `vdmcp-mcp` and 7 for `vdmcp-harness`).

- **Multi-task list** (`monitor/src/components/TaskPanel.tsx`): `tasks[]`
  replaces the single `task`; one `.task-item[data-action="task-select"]` row
  per task shows goal, `task_id · desktop · step_count 步` and state (running
  rows: 「运行中 executed/total · current_op」). `开始任务` is always available
  when the harness is reachable; it creates and selects the new task. `task =
  tasks.find(t => t.task_id === selectedId)`; `selectedRef` / `taskRef` hold
  the latest values for async callbacks. Visual language: 2px accent left edge
  + tint for selection, accent only for progress/selection; no badges, pills or
  dots.
- **Background run**: `运行计划` → `vd_task_run {wait:false}`; on
  `accepted:true` it clears `lastRun/lastStep/shot/cursor` and optimistically
  sets `running:true, state:"running", executed:0, total`, logs
  「已提交后台运行」 and calls `onTasksChanged()`.
- **Polling**: when `anyRunning` is true an effect polls `vd_task_status {}`
  every `POLL_INTERVAL_MS = 300`, merges list fields into local tasks (keeping
  locally hydrated `lastRun/history`), and for each task whose `prevRunning`
  flipped true → false (`settleFinished`) fetches `vd_task_status {task_id}`
  for the full `last_run` + `history`, hydrating `lastRun/cursor` when that
  task is selected, raising `计划在第 N 步（op）失败…` for failed runs, and
  logging completion / cancellation / failure. Polling only reads snapshots —
  it never spawns a child.
- **Progress**: while the selected task runs, a `role="progressbar"` with
  `aria-valuemin/max/now`, 4px `.task-progress-track` + `.task-progress-fill`
  (width = executed/total) and `.task-progress-text` reading
  `executed/total · current_op` sits under the status line. `下一步`,
  `任务截屏` and `运行计划` are disabled while `running`; `取消并关闭` stays
  enabled.
- **Cancel-close**: `handleClose` calls `vd_task_close` (which cancels a
  running plan and returns `cancelled_run`), removes the task, selects the
  first remaining task and hydrates it; the activity log distinguishes
  「已取消运行并关闭」 from 「已关闭」.
- **Switch / recover**: `selectTask` clears `lastRun/lastStep/shot/cursor/
  error` and hydrates from that task's `status` detail (`last_run` + history
  tail); remounting the tab re-reads list + detail. `handleStep` resumes at
  `cursor` from the hydrated history, same as before.
- **Smoke snapshot / DOM hooks**: `TaskSnapshot` keeps its old fields and adds
  `running/current_op/executed/total/running_count/tasks[]` (per item:
  `task_id/goal/desktop/state/running/current_op/executed/total/step_count/
  failed_count/pid/window`); `App.tsx` smoke `tasks` mapping adds the same
  four list fields. Old hooks (`#vdmcp-task-goal`, `#vdmcp-task-plan`,
  `data-action=task-*`, `.task-runline/.is-ok/.is-err`, `.task-error`,
  `.task-shot`, `.task-history/.task-hist-row`) are unchanged, so all six older
  preludes still pass.
- **Smoke cleanup on failure** (`monitor/electron/main.cjs`): teardown is now
  `smokeCleanup()` (close harness tasks → close this session's desktops →
  stop clients) called on both the success and the catch path; previously an
  aborted prelude exited without cleanup and left a `vdmcp-target.exe` inside
  a task desktop (observed once on Windows; killed by PID).
- **Tests and verification.**
  - VM Linux: `cargo test --workspace` green (core 7, harness 8 + 7,
    vdmcp-http 7, vdmcp-mcp 10, uia stub 6), `npm run build`, `npm test`
    17/17; release binaries report `26.0.0-alpha.13`; AppImage
    `VirtualDesktopMCP-26.0.0-alpha.13-linux-x86_64.AppImage` (127,315,100 B;
    `linux-unpacked` 74 files, `du -sb` 291,095,030 B, bundled binaries
    `vdmcp-mcp` 2,187,800 B / `vdmcp-harness` 802,808 B, both report
    alpha.13); `docs/evidence/alpha13/linux-http-smoke.json` 13/13 and
    `packaged-linux-http.json` 13/13 (ports 7361/7362 and 7371/7372);
    `packaged-linux-env.*` (`packaged:true`, `appVersion 26.0.0-alpha.13`).
    Note: `electron-builder` bundles the prebuilt `target/release` binaries;
    Rust release must be built for the new version before `npm run dist:*`
    (a stale alpha.12 bundle during this round was caught by the version
    assertions and rebuilt).
  - Windows 11 real device: MSVC debug 46 s, release 3 min 59 s. New real-DOM
    E2E `monitor/scripts/prelude-tasks-parallel-e2e.js` on the dev build:
    light `ok:true` — tasks A/B in own desktops `vdmcp-38244-0` /
    `vdmcp-7716-0` (PIDs 5552 / 8388), submitted with `wait:false`, both
    running (`running_count 2`, rows 「运行中 0/6 · launch」, progressbar
    present, 下一步/任务截屏 disabled, 取消并关闭 enabled), both finish 6/6,
    task screenshots 480×320 for A and B, task D (`sleep 8000`) cancelled via
    取消并关闭 in 93 ms (list back to 2 rows, activity log 「已取消运行并关闭」),
    final visual task C at `1/2 · sleep` (50 % bar, 3 tasks / 1 running);
    dark `ok:true` (cancel 98 ms). Six older preludes regress 6/6
    (`regression/`; `prelude-e2e` timed out once at 「窗口出现且已截屏」 and
    passed on rerun).
  - Packaging: setup exe 122,462,958 B, `win-unpacked` 76 files /
    378,447,014 B (bundled `vdmcp-mcp.exe` 2,260,480 B, `vdmcp-harness.exe`
    754,176 B). Packaged exe passes the parallel console E2E (`ok:true`,
    cancel 85 ms, final `1/2 · sleep`, `version 26.0.0-alpha.13`);
    `packaged-win-env.*` `appVersion 26.0.0-alpha.13`. Silent NSIS install,
    the installed exe passes the same E2E (`ok:true`, 3 tasks / 1 running),
    silent uninstall removes the directory, no residual `vdmcp-*` processes.
  - Design record: `_devdocs/alpha13-parallel-task-console.md`; evidence
    README: `docs/evidence/alpha13/README.md`.

## Alpha 14 — harness private-desktop self-hosting + task console polish

### Harness on `lpDesktop`, reconnected to the control plane

`crates/vdmcp-harness/src/host.rs` (Windows) turns `vdmcp-harness` into a
two-process pair whenever it starts serving (stdio or Streamable HTTP):

```text
supervisor (original pid, stays on its desktop, silent)
  ├─ vdmcp_core::Desktop::create("vdmcp-harness-<supervisor pid>")   WinSta0\vdmcp-harness-<pid>
  ├─ SetHandleInformation(STD_IN/OUT/ERR, HANDLE_FLAG_INHERIT)
  ├─ env VDMCP_HARNESS_HOSTED=<desktop>
  ├─ CreateProcessW(same exe, same args, lpDesktop="WinSta0\vdmcp-harness-<pid>",
  │     STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW / SW_HIDE, bInheritHandles=true,
  │     CREATE_NO_WINDOW)
  ├─ CreateJobObjectW + JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE + AssignProcessToJobObject(child)
  └─ WaitForSingleObject(child) → exit with child's code; CloseHandle(job/proc) + CloseDesktop
hosted child (on the private desktop)
  ├─ inherits stdin/stdout/stderr pipes → the same stdio MCP client / monitor / HTTP caller
  ├─ GetThreadDesktop + GetUserObjectInformationW(UOI_NAME) → stderr line
  │     "vdmcp-harness <ver> — running on private desktop WinSta0\vdmcp-harness-<pid>"
  └─ serves MCP as before (stdio loop or vdmcp_http::serve)
```

- **Why inherited stdio = "reconnecting"**: the hosted child cannot rely on
  being launched by the client directly; it keeps the supervisor's stdio
  handles, so the control plane never notices the hop. The supervisor only
  waits (it never reads stdin, so it cannot steal MCP bytes).
- **Children inherit the desktop**: the per-task `vdmcp-mcp` children spawned
  by `Harness::spawn_inner` (and any console window the OS creates for them)
  inherit `vdmcp-harness-<pid>`; `vdmcp-mcp`'s `vd_open` still creates task
  desktops (`vdmcp-<childpid>-<n>`) in `WinSta0`, so task semantics and
  `vd_attach` are unchanged.
- **Lifecycle**: the supervisor holds the desktop handle and a kill-on-close
  job object; killing the supervisor (even `TerminateProcess`) closes the job
  and tears down the child (and its descendants), and the desktop disappears
  once the child is gone (verified on Windows 11: two harness processes
  32444 → 13252, `EnumDesktopsW` lists `vdmcp-harness-32444`; after
  `Stop-Process -Force 32444` no harness processes and no such desktop remain).
- **Opt-out / fallback**: `--no-private-desktop` or
  `VDMCP_HARNESS_NO_DESKTOP=1` skips hosting (single process, no hosted line);
  if `CreateDesktopW` / `CreateProcessW` fails the harness logs one warning to
  stderr and serves on the current desktop. `--help` / `--version` never
  host; non-Windows `host.rs` is a no-op.
- **Underlying dependencies**: `vdmcp-harness` now depends on `vdmcp-core`
  (windows only) and enables `windows` crate features `Win32_Foundation`,
  `Win32_Security`, `Win32_System_Console`, `Win32_System_JobObjects`,
  `Win32_System_StationsAndDesktops`, `Win32_System_Threading`,
  `Win32_UI_HiDpi`, `Win32_UI_WindowsAndMessaging`.

### Harness tool surface changes

- **`vd_task_rename {task_id, goal}`** (7 → 8 tools): trims `goal`, requires
  1–200 characters, returns `{ok, task_id, goal}`; changes only
  `TaskCell.goal` (now `Mutex<String>`) so it works while a plan is running;
  unknown task / empty / too long are tool errors and leave the old label.
- **`last_run.failed_step`**: `RunSummary` gains
  `failed_step: Option<FailedStep { index (0-based in the plan), op }>`,
  recorded by the first failed step in both the sync loop and the background
  worker. `vd_task_status` single-task and list rows serialize
  `{ok, cancelled, executed, total, ms, failed_step}` (success → `null`), and
  every list row now includes `last_run` so the monitor can show a failed
  step without a detail call.
- **Concurrency cap**: `DEFAULT_MAX_RUNNING = 4`, `MAX_RUNNING_LIMIT = 16`;
  `--max-running <N>` / `VDMCP_HARNESS_MAX_RUNNING` / `Harness::with_max_running`.
  `tool_task_run` counts `running_plans()` (cells whose slot is `running`)
  before taking the context and returns `concurrency limit reached: N plan(s)
  already running (max_running M); wait with vd_task_wait or cancel one with
  vd_task_close before starting another` (a tool error, `isError:true`) for
  both background and sync runs. Rejected runs leave the task idle with no
  `last_run`. `vd_task_status {}` adds `max_running` and `running_count`.

### Monitor task console polish

- `TaskPanel.tsx`: filter row (`#vdmcp-task-filter` matches goal / task_id /
  desktop case-insensitively; 「只看运行中」 toggle `data-action="task-filter-running"`,
  `aria-pressed`, accent-soft when on; `.task-filter-empty` 「没有匹配的任务」);
  row wrapper `.task-item-wrap` (flex, owns the bottom hairline and the active
  left 2px accent) around the existing `.task-item[data-action="task-select"]`
  button plus a row-level lucide `Pencil` trigger (`data-action="task-rename"`,
  `opacity:0` until hover / active / focus-visible). Editing replaces the row
  with `data-action="task-rename-input"` + save (`task-rename-save`) / cancel
  (`task-rename-cancel`), Enter commits, Esc cancels; empty draft is rejected
  locally (「任务名不能为空」). `commitRename` calls `rename` → `vd_task_rename`,
  updates `tasks[].goal`, logs 「任务 <id> 已重命名为「…」」.
- Row state (`taskRowState`): running → `运行中 executed/total · current_op`
  (`is-running`); idle with `last_run` → `完成 x/y` / `已取消 x/y` /
  `失败 · 第 N 步 op` (`is-failed` → `--danger`) / `失败 x/y`; else raw
  `state`. Selected rows show the same text as before for running tasks
  (compatible with the Alpha 13 prelude assertions).
- Cap UI: `maxRunning` comes from `status {}.max_running`; the status line
  appends `· 运行中 x/y` and `· 已达并发上限` (`.task-status-count.is-cap`,
  `--danger`), `运行计划` is disabled at the cap with a title explaining it,
  and `handleRun` guards locally as well (the harness remains authoritative).
- Snapshot: `TaskSnapshot` adds `max_running`, `filter`, `only_running`,
  `renaming`; each `tasks[]` item adds `last_run` (`TaskLastRun` in
  `types.ts` with `failed_step?: {index, op} | null`). `TASK_OPS` gains
  `rename: { tool: "vd_task_rename", keys: ["task_id", "goal"], timeoutMs: 15000 }`.
- `main.cjs`: `webPreferences.backgroundThrottling: false` (occluded Chromium
  windows clamp timers to ~1 s, which froze the 300 ms task poll and 1.2 s
  live refresh and stretched the E2E's `sleep(120)` to ~1 s); smoke
  `capturePage()` retries up to 5 × 350 ms on transient `UnknownVizError`
  after the prelude already succeeded.

### Tests and verification

- VM Linux: `cargo test --workspace` green (core 7, harness 8 + 10,
  vdmcp-http 7, vdmcp-mcp 10, uia stub 6). New integration tests in
  `crates/vdmcp-harness/tests/parallel_tasks.rs`:
  `concurrency_cap_rejects_runs_beyond_max_running_and_recovers`,
  `rename_updates_the_label_even_while_a_plan_is_running`,
  `status_list_exposes_last_run_and_failed_step`. `npm run build`,
  `npm test` 17/17. Release binaries report `26.0.0-alpha.14`; AppImage
  `VirtualDesktopMCP-26.0.0-alpha.14-linux-x86_64.AppImage` (127,327,328 B;
  `linux-unpacked` 74 files, `du -sb` 291,118,823 B, file-size sum
  291,102,439 B, bundled `vdmcp-harness` 819,400 B / `vdmcp-mcp`
  2,187,800 B). `docs/evidence/alpha14/linux-http-smoke.json` and
  `packaged-linux-http.json` 17/17 each (no hosted line on Linux, 8 tools,
  `max_running:4 / running_count:0`, unknown-task wait & rename errors,
  missing session 400, DELETE 204 → 404, `--version`/`--help` flags, no
  residual processes); `packaged-linux-env.*` `packaged:true`,
  `appVersion 26.0.0-alpha.14`.
- Windows 11 real device (MSVC): debug build 27–38 s, release 2 min 11 s.
  `docs/evidence/alpha14/win-http-live/report.json` **35/35** on release
  binaries, `packaged-http/report.json` 35/35 on `win-unpacked` binaries and
  `installed-http/report.json` 35/35 on the silently installed copy
  (supervisor→child 32444→13252 / 34732→11156 / 41856→36120; desktops
  `vdmcp-harness-<supervisor>` enumerated; 8 tools; rename incl. while
  running; cap rejection for background + sync at 2/2; list
  `last_run.failed_step = {index:1, op:"expect"}` from a real
  `launch → expect missing text` failure; DELETE 204 → 404; killing the
  supervisor removes child + desktop; `--no-private-desktop --max-running 3`
  probe is a single process with `max_running:3`; no residual `vdmcp-*`).
- New real-DOM prelude `monitor/scripts/prelude-tasks-polish-e2e.js`
  (needs `VDMCP_HARNESS_MAX_RUNNING=2`): dev build light / dark / scroll
  `ok:true` (`tasks-polish-light/dark/light-bottom.*`), packaged exe
  (`packaged-tasks-polish-light.*`) and installed exe
  (`installed-tasks-polish-light.*`) `ok:true`; final snapshot 4 tasks,
  `running_count 2`, `max_running 2`, `selected D 1/2 · sleep`, status line
  「运行中 2/2 · 已达并发上限」. Covers: A/B running 2/2 → C idle run button
  disabled + cap hint; A/B finish 「完成 6/6」; C failing plan row
  「失败 · 第 2 步 expect」 with `.is-failed` + `.task-error` step 2; rename A
  ok, B empty rejected then renamed and closed (2 rows); text filter hits C /
  empty state / clears; 「只看运行中」 empty then 2 rows (D/E) then back to 4.
  Older preludes regress 7/7 (`regression/`: e2e, live, attach, palette,
  task, task-branches, tasks-parallel); `prelude-task-branches-e2e` hit the
  transient `capturePage` `UnknownVizError` once after its prelude returned
  `ok:true`, which motivated the retry loop, and passed on rerun.
- Packaging: setup exe 122,477,102 B; `win-unpacked` 76 files /
  378,497,753 B (bundled `vdmcp-harness.exe` 797,696 B, `vdmcp-mcp.exe`
  2,260,480 B); `packaged-win-env.*` `appVersion 26.0.0-alpha.14`.
- Design record: `_devdocs/alpha14-private-desktop-and-task-console-polish.md`;
  evidence README: `docs/evidence/alpha14/README.md`.

## Alpha 15 — task console state filter + runtime concurrency cap

### Harness: ninth tool `vd_task_set_max_running`

- `TASK_TOOLS` grows 8 → 9: `vd_task_set_max_running {max_running}` sits after
  `vd_task_rename` and before `vd_task_screenshot`. The argument must be an
  integer in `1..=16` (`DEFAULT_MAX_RUNNING = 4`, `MAX_RUNNING_LIMIT = 16`);
  missing → `missing argument \`max_running\``, non-integer → `argument
  \`max_running\` must be an integer`, out of range → `argument \`max_running\`
  must be between 1 and 16` — all tool errors (`isError: true`), cap untouched.
- Success returns `{ok: true, previous, max_running, running_count}` and only
  changes `Harness::max_running`; no restart, no desktop or task is touched.
  The cap is checked when a `vd_task_run` is admitted (background or sync), so
  raising it immediately admits a waiting idle task, and lowering it to or
  below the current `running_count` is allowed — running plans are not killed,
  new `vd_task_run` calls fail with the existing `concurrency limit reached:
  N plan(s) already running (max_running M)…` until enough finish.
- `vd_task_run`'s description mentions the runtime tool; `vd_task_status {}`
  (unchanged shape) always reports the live `max_running` / `running_count`.
- Harness integration tests (`crates/vdmcp-harness/tests/parallel_tasks.rs`):
  new `set_max_running_changes_the_cap_at_runtime` covers invalid inputs (0,
  17, -3, "2", 2.5, null, missing), 1/1 blocking B, raising to 2 while A runs,
  2/2 execution, lowering to 1 while 2 run (allowed, new runs blocked, cap 1
  applies after both finish) and 16. The Alpha 14
  `concurrency_cap_rejects_runs_beyond_max_running_and_recovers` test now uses
  `sleep 1200` for t0 and `sleep 6000` for t1 over the fake inner server so the
  assertions are not sensitive to scheduler jitter under parallel test threads.

### Monitor task console

- `TaskPanel.tsx` exports `TaskStateFilter = "all" | "running" | "completed" |
  "failed" | "idle"` and `taskStateBucket(t)` (`t.running` → running; no
  `last_run` → idle; `last_run.ok` → completed; else failed). `TaskSnapshot`
  gains `filter_state` and `max_draft` (initially `"all"` / `""`).
- Second filter sub-row `.task-filter-row-sub`: native select
  `#vdmcp-task-filter-state` (`data-action="task-filter-state"`, options 全部
  状态 / 运行中 / 已完成 / 失败 / 未运行), the plain-text 「只看运行中」 toggle
  (`data-action="task-filter-running"`), and `.task-cap-group` on the right —
  `并发上限` + `#vdmcp-max-running` (`type=number min=1 max=16 step=1`,
  class `input task-cap-input num`) + 「应用」 (`data-action="task-apply-max"`).
  Visible rows apply `onlyRunning`, then `stateFilter`, then the text query;
  the empty state stays `.task-filter-empty` 「没有匹配的任务」.
- `applyMaxRunning()` validates `/^\d+$/` and 1–16 locally; invalid input sets
  the task error 「并发上限必须是 1–16 的整数」 and logs 「设置并发上限失败：…」
  without calling the harness. Valid input calls `TASK_OPS.setmax` →
  `vd_task_set_max_running {max_running:n}` (15 s timeout), updates
  `maxRunning` / `maxDraft`, logs 「并发上限已设为 N（当前运行中 K）」 and
  refreshes. The input syncs from `vd_task_status.max_running` when it changes
  unless `#vdmcp-max-running` has focus; Enter in the input also applies. The
  per-task 运行计划 button remains disabled at the cap with the 「运行中 x/y ·
  已达并发上限」 hint.
- CSS: the generic `.input { width: 100% }` rule originally stretched the new
  select across the sub-row (pushing 「只看运行中」 and the cap group off-screen
  with a horizontal scrollbar — caught by the light-mode screenshot on the
  Windows real device). Fix (commit `4246a13`): `.task-filter-select { flex: 0 1
  auto; width: auto; max-width: 116px; height: 28px; padding: 0 4px 0 8px;
  font-size: 11.5px }`, `.task-filter-row-sub { flex-wrap: wrap; gap: 6px;
  margin-top: -2px }`, `.task-cap-group { margin-left: auto; flex: none; display:
  inline-flex; align-items: center; gap: 4px; min-width: 0 }`,
  `.task-cap-input { width: 46px; height: 28px; padding: 0 4px; font-size: 12px;
  text-align: center }` (native spinners dimmed to 0.55), and a hairline
  `.task-cap-apply` button (hover / disabled / focus-visible states).

### Tests and verification

- VM Linux: `cargo test --workspace` green (core 7, harness 8 unit + 11
  integration, vdmcp-http 7, vdmcp-mcp 10, vdmcp-uia stub 6); harness tests run
  three times in a row without flakes; `npm run build`, `npm test` 17/17;
  `vdmcp-harness --version` / `vdmcp-mcp --version` → `26.0.0-alpha.15`.
- New prelude `monitor/scripts/prelude-state-cap-e2e.js` (requires
  `VDMCP_HARNESS_MAX_RUNNING=1`): 0/1 → A runs 1/1, idle B disabled + cap hint
  → 应用 cap 2 in the UI → 「运行中 1/2」, B runs → 2/2 → state filter while
  running (运行中 → A/B, 未运行 → C, 已完成 / 失败 → empty state, 全部 → 3) →
  A/B finish (「完成 4/4」 / 「完成 3/3」; 已完成 → 2, 未运行 → 1) → C runs a
  failing plan `launch` + `expect` → row 「失败 · 第 2 步 expect」 (`.is-failed`),
  失败 → only C, 已完成 → A/B, 已完成 + 只看运行中 → empty state, toggle off →
  2 rows → cancel C → local validation of "0" and "17" (error text
  「并发上限必须是 1–16 的整数」, cap stays 2) → "3" → 应用 → `max_running 3` →
  back to "2" → 「运行中 0/2」 → final visual snapshot with state = 失败 → only
  C row and cap input `2`. Returns `{ok:true, steps, ...}`.
- Windows 11 real machine: dev build light (`state-cap-light.png/.log`) and
  dark (`state-cap-dark.png/.log`) pass `ok:true`; packaged exe
  (`packaged-state-cap-light.*`) and silently installed copy
  (`installed-state-cap-light.*`) pass `ok:true`; 8 older preludes pass
  regression (`regression-summary.json`).
- HTTP E2E (`%TEMP%\vdmcp-a15-e2e.mjs`, 41 checks: 9 tools, validation of 0 /
  17 / "2" keeps the cap, raise 2→3 while 2 run → status 3 with running_count
  2, lower 3→2 → status 2, back to 2, plus all Alpha 14 checks) passes 41/41 in
  `win-http-live/`, `packaged-http/` and `installed-http/`. Linux
  `linux-http-smoke.json` and `packaged-linux-http.json` pass 22/22 each
  (`setmax` 0 / 17 → tool errors `between 1 and 16`; 4 → 6 returns
  `{ok, previous:4, max_running:6, running_count:0}`, `status {}` shows 6, back
  to 4 returns `previous:6`; no hosted line on Linux; DELETE 204 → 404).
- Packaging: Windows setup 122,563,314 B; `win-unpacked` 79 files /
  378,659,890 B (bundled `vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe`
  2,260,480 B); Linux AppImage 127,327,360 B; `linux-unpacked` 74 files /
  `du -sb` 291,126,930 B (file-size sum 291,110,546 B; `vdmcp-harness`
  824,024 B, `vdmcp-mcp` 2,187,800 B). `packaged-win-env.*` /
  `packaged-linux-env.*` report `appVersion 26.0.0-alpha.15` (`packaged:true`).
- Design record: `_devdocs/alpha15-state-filter-and-runtime-cap.md`; evidence
  README: `docs/evidence/alpha15/README.md`.

## Alpha 16 — persisted task history

### Main-process store (`monitor/electron/task-history.cjs`)

- Finished runs (completed / failed / cancelled) survive the monitor (and its
  spawned harness) exiting. The store is a single JSON file
  `<userData>/task-history.json`: `{ "version": 1, "entries": [...] }`, newest
  first, capped at `MAX_ENTRIES = 50`. Writes are atomic (same-directory temp
  file `${file}.${pid}.tmp` + rename).
- Path resolution: `VDMCP_MONITOR_HISTORY_FILE` wins; otherwise in smoke mode
  (calling with `VDMCP_MONITOR_SMOKE_OUT` set) the store sits next to the
  screenshot (`<out without .png>.history.json`) so layout smoke runs and old
  preludes never touch the real history; otherwise
  `<userData>/task-history.json`.
- Entry shape `{id, task_id, goal, desktop, ok, cancelled, executed, total, ms,
  failed_step, recorded_at}`. `sanitizeEntry` whitelists and truncates every
  field (task_id 80, goal 200, desktop 120, integers clamped from 0);
  `failed_step` is `{index, op}` only for failed, non-cancelled runs and
  forced to `null` otherwise; invalid payloads return `{ok: false, error:
  "历史记录格式无效"}` and are not written. `id` comes from
  `crypto.randomUUID()` (kept when read back from disk).
- De-duplication key `entryKey`: `desktop|task_id|ms|executed|total|ok|
  cancelled|failed_step(index:op)`. Re-recording the same run returns
  `added: false`, keeps its `id` and `recorded_at`, and only refreshes
  `goal` / `desktop`. The desktop name embeds the harness pid
  (`vdmcp-<pid>-<n>`) while task ids restart at `task-1` in every harness
  session, so the desktop component is what separates runs from different
  sessions with the same task id.
- `loadHistory` returns `[]` for a missing / unreadable / corrupt file and
  de-duplicates ids; `recordHistory` then rewrites a clean file.
  `clearHistory` removes the file (missing file is already cleared).

### IPC and preload

- `main.cjs` registers `vdmcp:history:list`, `vdmcp:history:record` and
  `vdmcp:history:clear`; every handler checks `isTrustedSender(event)` first
  and returns `{ok: false, error, entries: []}` for untrusted pages.
- `preload.cjs` exposes a frozen nested bridge `window.vdmcp.history =
  Object.freeze({ list(), record(entry), clear() })`; the renderer keeps
  `contextIsolation`, `sandbox`, no `nodeIntegration` and never sees `fs`.
- `types.ts` adds `TaskHistoryEntry`, `TaskHistoryEntryInput`,
  `TaskHistoryReply` and the optional `history` member on `VdmcpBridge`.

### Renderer (TaskPanel)

- State: `past: TaskHistoryEntry[]`, `pastOpen` (default `true`),
  `recordedKeys` ref. On mount `history.list()` hydrates the section; failures
  are swallowed (history is best-effort and never blocks the console).
- Auto-recording: an effect over `tasks` hands every non-running task with a
  non-cancelled `last_run` to `history.record({task_id, goal, desktop, ok,
  cancelled, executed, total, ms, failed_step})`; `recordedKeys` (same
  signature as `entryKey`, `pastEntryKey()`) keeps it to one RPC per run and
  the main store dedupes as a second line of defence. `handleClose` records
  `{ok: false, cancelled: true, executed, total}` when the closed task was
  still running (the task leaves the live list immediately, so the effect would
  never see it).
- Rendering: below the live `.task-list`, when `past.length > 0`:
  `.task-history-panel` → `.task-history-head` with the toggle button
  `data-action="task-history-toggle"` (ChevronDown/Right + 「历史记录」 +
  `.task-history-count.num`) and `.task-history-clear`
  `data-action="task-history-clear"` (清空). Rows `.task-history-row`
  (`role="listitem"`, `data-history-id`, `data-history-task`, read-only —
  not selectable): `.task-history-goal`, `.task-history-meta.num`
  (`task-N · desktop · MM-DD HH:mm`), `.task-history-state` with
  `pastRowState()`: `完成 x/y` · `失败 · 第 N 步 op` (+`.is-failed`, danger)
  · `已取消 x/y` (+`.is-muted`).
- Filtering: `visiblePast` reuses the same `needle`, `stateFilter` and
  `onlyRunning`. `onlyRunning` / `running` / `idle` → no history rows;
  `completed` → `ok` runs; `failed` → non-`ok` runs including cancelled
  (mirrors `taskStateBucket` for live tasks); text matches
  `goal + task_id + desktop`. Empty result → `.task-history-empty`
  「没有匹配的历史记录」.
- The filter row renders when `tasks.length > 0 || past.length > 0`, so after
  a restart (no live tasks) history can still be filtered by state / text; the
  live empty state 「没有匹配的任务」 renders only when live tasks exist (a first
  cut showed it above pure-history screens and was fixed before the packaging
  runs). `TaskSnapshot` adds `history_count`, `history_open` and
  `history` (filtered rows with `state` text and `failed_step`).
- Existing `.task-history` (single-task step history) is untouched; all new
  classes use the `.task-history-panel / -head / -toggle / -clear / -list /
  -empty / -row / -goal / -meta / -state` names. Sails style: hairline rows,
  no cards / pills / badges / coloured dots; danger colour only for the failed
  step text.

### Tests and verification

- Unit: `monitor/tests/task-history.test.mjs` (6 cases) → `npm test` 23/23.
- New E2E prelude `monitor/scripts/prelude-task-history-e2e.js`, phases
  `record` / `verify` / `verify-dark` / `clear` run as separate processes
  sharing `VDMCP_MONITOR_HISTORY_FILE` (every phase is a fresh Electron +
  fresh harness):
  - record: task A `launch + sleep 700 + scan` → 「历史 A：通过的计划 … 完成
    3/3」; task B `launch + expect` missing text → 「历史 B：失败的计划 … 失败 ·
    第 2 步 expect」; newest first; 刷新状态 + 900 ms extra polling keep the
    count at 2. On-disk store has 2 entries (B with `failed_step
    {index:1, op:"expect"}`, A without).
  - verify / verify-dark: zero live tasks, both rows restored from disk;
    失败 → only B, 已完成 → only A, all + text 「历史 A」 → only A, clear text →
    2 rows, collapse → list gone → expand → 2 rows.
  - clear: 2 rows → 清空 → count 0, no `.task-history-panel`,
    `history.list()` empty; after exit the store file is gone.
- Windows 11 real machine (Electron 45.8.2): the four dev phases exit 0 /
  `ok:true`; packaged `VirtualDesktopMCP.exe` record → verify → clear
  `ok:true` (separate packaged store removed after clear); silently installed
  copy (`setup.exe /S /D=…`) verify `ok:true`, uninstalled with directory
  removed and no residual processes; `packaged-win-env.*`: `appVersion
  26.0.0-alpha.16`, `packaged: true`; `regression-summary.json`: 9 older
  preludes pass (incl. `prelude-state-cap-e2e` with `VDMCP_HARNESS_MAX_RUNNING=1`
  and `prelude-tasks-polish-e2e` with 2).
- Linux VM: `cargo test --workspace` green; release binaries `26.0.0-alpha.16`;
  `linux-history-verify.*` (dev, `xvfb-run`) and
  `packaged-linux-history-verify.*` (`linux-unpacked` exe) run the full
  `verify` phase against a seeded two-entry store (the target desktop app is
  Windows-only) — real preload → IPC → main store → renderer path.
- Packaging: Windows setup 122,566,482 B; `win-unpacked` 79 files /
  378,675,479 B (bundled `vdmcp-harness.exe` 804,864 B, `vdmcp-mcp.exe`
  2,260,480 B). Linux AppImage 127,331,303 B; `linux-unpacked` 74 files /
  `du -sb` 291,140,529 B (file-size sum 291,124,145 B; `vdmcp-harness`
  824,008 B, `vdmcp-mcp` 2,187,800 B).
- Design record: `_devdocs/alpha16-task-history-persistence.md`; evidence
  README: `docs/evidence/alpha16/README.md`.

## Alpha 17 — history failure reasons + day grouping

### Harness (`last_run.failed_step.error`)

- `FailedStep` now stores `error: String` next to `index` / `op` and
  serialises as `{index, op, error}`. Both the synchronous `vd_task_run` loop
  and `run_plan_in_background` build it from the failing step's
  `StepOutcome.error` via `summarize_failed_error`: trimmed and capped at
  `MAX_FAILED_ERROR_CHARS = 300` chars (chars, not bytes). Every failed run
  carries a non-empty reason; cancelled runs still carry no `failed_step`; a
  later successful run clears it. `summary_json()` is unchanged otherwise, so
  `vd_task_status` (single / list) and `vd_task_wait` expose the reason.

### Store (`monitor/electron/task-history.cjs`)

- `sanitizeFailedStep` returns `{index, op, error}`; `error` is
  `cleanText(raw.error, MAX_ERROR = 300)` or `null`. Alpha 16 files that only
  have `{index, op}` load as `error: null`.
- `entryKey` is deliberately unchanged (still ends with `index:op`), so a
  re-observed run maps to the same entry. New exported `mergeFailedStep(prev,
  next)` keeps `prev` and backfills `next.error` when `index` + `op` match
  and `error` is non-empty; `recordHistory` applies it when de-duplicating, so a
  legacy entry gains the reason without changing its `id` or `recorded_at`.
  `ok` / `cancelled` entries still force `failed_step: null`.

### Renderer (`TaskPanel.tsx`, `types.ts`, `app.css`)

- `TaskFailedStep.error?: string | null`; `TaskSnapshotHistoryItem` adds
  `error` and `day`, filled from `e.failed_step?.error` and
  `dayLabel(e.recorded_at)`.
- Failed history rows append `.task-history-error[data-history-error]` under
  the state line: plain text in the 3rd ink, 11 px, two-line clamp, `title`
  holds the full message. `pastRowState()` text is unchanged.
- `pad2 / dayKeyOf / dayLabel / groupPastByDay`: local-midnight difference →
  `今天` (0) / `昨天` (1) / `YYYY-MM-DD` otherwise. `visiblePast` is grouped
  by `dayKeyOf(recorded_at)` while preserving newest-first order. Markup:
  `.task-history-group[role=presentation]` → `.task-history-day[role=presentation]
  [data-history-day]` + rows. New CSS: `.task-history-group / -day /
  -error`; still hairlines, no cards / pills / badges / dots.
- `visiblePast` text match now includes `failed_step.error`, so typing a
  reason fragment (e.g. `no control shows text`) filters to those failures.
  State buckets are untouched (cancelled still counts as failed).

### Tests and verification

- Unit: `monitor/tests/task-history.test.mjs` 7 cases → `npm test` 24/24
  (new: 300-char cap, legacy `{index, op}` → `error: null`, dedupe backfill
  keeps `id` + `recorded_at`, non-string error → `null`).
- Rust: `cargo test --workspace` green; `status_list_exposes_last_run_and_failed_step`
  asserts `failed_step.error` contains `unknown step op` in list and sync
  rows.
- `prelude-task-history-e2e.js`: `record` now requires the failed row to
  contain `no control shows text`, exactly one error line and a 今天 header;
  `verify` / `verify-dark` assert the same from disk plus a new text-filter
  step 「no control shows text」 → only B. Returned payload adds `days` and
  `errors`.
- Windows 11 real machine: dev `state-history-record/verify/verify-dark/clear.*`
  all exit 0 / `ok:true` (real error from `expect` in the store, `days:["今天"]`,
  clear removes the file); packaged `packaged-history-record/verify/clear.*`
  `ok:true`; silent install `installed-history-verify.*` `ok:true` then clean
  uninstall; `regression-summary.json` 9/9 older preludes pass;
  `packaged-win-env.*` `appVersion 26.0.0-alpha.17`, `packaged:true`.
- Linux VM: seeded store (B today + error, A yesterday) → both
  `linux-history-verify.*` (dev) and `packaged-linux-history-verify.*`
  pass `verify` with `days:["今天","昨天"]` and the error line.
- Packaging: Windows setup 122,568,017 B; `win-unpacked` 79 files /
  378,690,405 B (bundled `vdmcp-harness.exe` 807,936 B, `vdmcp-mcp.exe`
  2,260,480 B). Linux AppImage 127,335,445 B; `linux-unpacked` 74 files /
  `du -sb` 291,144,794 B (file-size sum 291,128,410 B; `vdmcp-harness`
  826,136 B, `vdmcp-mcp` 2,187,800 B).
- Design record: `_devdocs/alpha17-history-failure-reason-day-groups.md`;
  evidence README: `docs/evidence/alpha17/README.md`.

## Alpha 18 — history export (JSON / CSV) + SSE server-initiated messages

### History export (`monitor/electron/task-history.cjs`, `TaskPanel.tsx`)

- `buildExport(entries, format, now)` / `exportHistory(file, format, {exportDir, now})`:
  only `json` / `csv`; exports the **whole** persisted store (newest first,
  independent of the active UI filter). JSON is `{version:1, exported_at,
  count, entries}` (2-space pretty + trailing newline). CSV is UTF-8 with BOM,
  CRLF rows, RFC 4180 quoting only when needed, columns `recorded_at
  (ISO-8601), recorded_at_ms, day (local YYYY-MM-DD), state
  (completed|cancelled|failed), task_id, goal, desktop, executed, total, ms,
  failed_index, failed_op, failed_error`. File name
  `task-history-YYYYMMDD-HHmmss-SSS.<ext>` (local time), collision suffixes
  `-2`, `-3`, …; directory created recursively; empty store exports `count:0`
  (CSV still has the header). Clearing the history deletes only the store file.
- Main process: `historyExportDir()` → `VDMCP_MONITOR_EXPORT_DIR`, else (smoke
  mode) `<screenshot dir>/exports`, else `<userData>/exports`; IPC
  `vdmcp:history:export` with the trusted-sender check; preload exposes
  `window.vdmcp.history.export(format)`.
- Renderer: plain-text hairline buttons 「导出 JSON」 / 「导出 CSV」
  (`data-action="task-history-export-json"` / `-csv`, disabled while a write
  is pending) next to 清空, and one inline note `.task-history-export-note`
  (`已导出 <filename>（N 条）`, `title` = full path). Snapshot adds
  `history_export {format, filename, path, count} | null`; clearing resets it.
  No card / pill / badge / toast.

### SSE on `GET /mcp` (`crates/vdmcp-http/src/lib.rs`)

- `LineHandler::event_hub(&self) -> Option<EventHub>` (default `None`) is read
  once right after `initialize` creates the session handler. `EventHub` is a
  cloneable outlet holding at most one attached `EventSink` (an
  `mpsc::Sender<String>`), with `send`, `send_json`,
  `send_notification(method, params)`, `send_request(id, method, params)` and
  `is_attached()`. Pushes with no attached stream (or after the client went
  away) return `false` and are dropped — best-effort, no replay buffer.
- `GET /mcp` requires `Mcp-Session-Id` (missing 400, unknown 404) and
  `Accept` containing `text/event-stream` as a media type (parameters ignored,
  comma-separated list allowed; otherwise 406). One stream per session: a
  concurrent second GET → 409 Conflict. Success returns `200`,
  `Content-Type: text/event-stream; charset=utf-8`, `Cache-Control: no-cache`,
  `Connection: close`, `X-Accel-Buffering: no`, then `: connected`.
- Frames: `event: message` + `data: <json-rpc>` per line of the payload;
  `: keep-alive` comment after the heartbeat interval without writes (default
  `SSE_HEARTBEAT = 15 s`, `HttpServer::with_heartbeat` for tests). No `id:` /
  `retry:` fields, no `Last-Event-ID` replay.
- `Session` now owns `handler: Arc<Mutex<T>>`, the hub, the single-stream flag
  and a closed flag; `SseStream` holds only the hub / flags / receiver, never
  the handler. While a stream is open `POST /mcp` keeps working on the same
  session. `DELETE /mcp` drops the session handler immediately, detaches the
  sink and closes the socket (EOF); hub pushes return `false` afterwards. A
  client disconnect is detected through a 2 ms read timeout + `peek`, which
  detaches the sink and clears the single-stream flag so a later GET can
  re-attach. `RouteReply { Response, Sse }` lets `route` return either;
  `Allow` is now `POST, GET, DELETE`.
- `vdmcp-mcp` does not override `event_hub` (always `None`): its SSE stream is
  valid, writes `: connected` and heartbeats, and never carries notifications.

### Harness notifications (`crates/vdmcp-harness/src/lib.rs`)

- `Server` owns the `EventHub` returned from `event_hub()` and installs a clone
  into its `Harness` (`set_event_hub`); every `TaskCell` carries a hub clone
  so the background worker emits without borrowing the harness.
- `notifications/vdmcp/task` params `{event, task_id, task, step?}`, with
  `task` shaped exactly like a `vd_task_status {}` list row (`task_id, goal,
  desktop, state, running, current_op, executed, total, pid, window,
  step_count, ok_count, failed_count, last_run`). Events: `started`
  (`vd_task_start`), `running` (`vd_task_run`, sync and `wait:false`),
  `progress` (after each executed step in sync run, background worker and
  `vd_task_step`, carrying `step: {index, op, ok, error, ms}`), `finished`
  (run ended, success / failure / cancelled; `task.last_run` present),
  `renamed` (`vd_task_rename`, new `task.goal`), `closed` (`vd_task_close`,
  `task` omitted). The background worker emits `finished` before waking
  waiters so a concurrent `vd_task_close` cannot deliver `closed` first.
- `notifications/vdmcp/cap` params `{max_running, running_count}`, emitted
  only after `vd_task_set_max_running` succeeds.
- Stdio mode uses a detached hub (pushes are no-ops). Sync `vd_task_run` mirrors
  the running state into `TaskView` and publishes after each step so the SSE
  rows carry live counts.

### Tests and verification

- Unit: `npm test` **28/28** (+4 export cases). Rust: `cargo test --workspace`
  **51** tests green — core 7, harness lib 9 (+ `http_sse_stream_receives_cap_notification`),
  harness parallel 11, vdmcp-http 8 (+ `sse_stream_pushes_server_initiated_messages_and_heartbeats`,
  which covers hub pushes, multi-line data framing, heartbeat, 409, DELETE
  detach, and the existing handler-drop test now also holds an open SSE stream),
  vdmcp-mcp 10, vdmcp-uia stub 6.
- `monitor/scripts/verify-harness-sse.mjs`: spawns `vdmcp-harness --http
  127.0.0.1:0 --no-private-desktop`, opens the SSE stream, checks cap on
  `set_max_running`, 409 on a second GET, EOF after DELETE; with `--tasks`
  runs a real background plan and asserts `started → running → progress ×2 →
  finished → renamed → closed` plus a cap push after the lifecycle. Runs:
  `docs/evidence/alpha18/linux-harness-sse.json`, `win-harness-sse.json`,
  `win-packaged-harness-sse.json` (all `ok:true`, 9 SSE frames in task mode).
- Monitor E2E `prelude-task-history-e2e.js` `verify` now clicks both export
  buttons while a filter leaves one visible row, asserts the snapshot
  `history_export` and inline note, and keeps the filter state; exported files
  are validated independently (BOM, CRLF, 13 columns, 2 rows, failure reason,
  null failed step for the ok row) on Linux dev/packaged and Windows
  dev/packaged/installed. Windows dev four-process record → verify (light) →
  verify-dark → clear all `ok:true`; packaged record/verify/clear and silent
  install verify `ok:true`, uninstall clean (0 residual processes); 9/9 older
  preludes pass.
- Packages: Windows setup 122,602,606 B; `win-unpacked` 79 files /
  378,817,197 B (`vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B).
  Linux AppImage 127,384,743 B; `linux-unpacked` 74 files / `du -sb`
  291,257,219 B (file-size sum 291,240,835 B; `vdmcp-harness` 892,256 B,
  `vdmcp-mcp` 2,226,304 B).
- Design record: `_devdocs/alpha18-history-export-sse-notifications.md`;
  evidence README: `docs/evidence/alpha18/README.md`.

## Alpha 19 — monitor UI redesign (ByeSlop + Sails)

Version `26.0.0-alpha.19`; no Rust behaviour changed. The monitor keeps every
Alpha 1–18 feature and test hook, and reworks how the existing information is
laid out and styled.

- **Tokens**: `tokens.css` uses tighter radii `14/10/8/6/4`, warm paper light
  surfaces (`#f3f2ee` shell, `#eceae4` sidebar, `#fcfbf9` inputs) and deep cool
  dark surfaces (`#0e1013` / `#121518` / `#15181c`). `--brand-bg:#ffffff` and
  `--brand-ink:#1a1917` keep the 26px brand tile white with a dark Lucide
  `monitor` in both themes. `--accent` is reserved for selection (2px left bar,
  active task row), focus rings and the 3px progress fill.
- **Stage collapse without a desktop**: `App.tsx` adds `is-tasks` and
  `no-desktop` classes to `.workbench`. In `app.css`, `.workbench.no-desktop
  .stage` and `.workbench.is-tasks.no-desktop .stage` span rows 1–4, while
  `.workbench.no-desktop .dock` (placed after `.workbench.is-tasks .dock` to
  win the cascade) spans rows 5–24. The no-desktop empty state becomes a short
  horizontal banner: the `.empty-icon` tile is hidden, the title is 15px
  single-line, `.empty-text` ellipsizes (hidden ≤1180px) and the action sits
  at the right. The regular `.empty` no longer draws an icon tile; `.shot-img`
  and task screenshot `<img>` elements carry intrinsic `width`/`height`.
- **Task console**: `TaskPanel.tsx` returns a toolbar + `.task-grid`
  (`minmax(256px,316px) minmax(0,1fr)`, 24px column gap). Left `.task-side`:
  `活动任务` list (whole-row buttons, inline rename trigger, two-row grid
  `goal goal / meta state`) and the existing collapsible 历史记录 section
  (header buttons 导出 JSON/CSV/清空, export note, day headers, two-column rows
  with error line spanning both columns). Right `.task-main`: 新建任务
  (goal input + 开始任务, plan textarea with a single-line example) and, only
  when a task is selected, 当前任务 (status/progress, action row, run/step
  verdicts, screenshot, step history). `.task-grid.is-bare` is a single
  `minmax(0,720px)` column. The old `.task-empty` block and its copy are gone.
  ≤1024px the grid becomes one column; ≤1180px the sidebar column narrows to
  220–250px. `.dock-body` remains the only scroll container (no nested task
  scrollbars). All `data-action` attributes, ids and the historical class names
  used by `monitor/scripts/prelude-*.js` are unchanged.
- **Inspector / palette / controls**: `.drawer.inspector` is 356px wide with
  8/14/14px insets and 16px body padding; `.result-card` lost its decorative
  left border. Buttons and inputs are 30px (smalls 27px), `icon-btn` 28px;
  the header `Ctrl K` control is a borderless ghost button wrapping a hairline
  `<kbd>`. `App.tsx` captures the active element before opening the palette and
  restores it with `requestAnimationFrame` on close (`Esc`, `Ctrl K` or a
  command); `.palette-input:focus-within` draws an accent underline.
- **Verification**: same `prelude-*.js` scripts run unchanged; `xdotool`
  keyboard pass on Linux (43 focus events, 24 controls, all `:focus-visible`,
  `Esc` focus return); Linux seeded-history light/dark/1120 and packaged
  verify; Windows 11 nine preludes + real history record/verify/dark + packaged
  verify. See `docs/evidence/alpha19/README.md` and
  `_devdocs/alpha19-monitor-ui-redesign.md`.

## Alpha 20 — monitor consumes harness SSE

Version `26.0.0-alpha.20`; Rust crates are unchanged (the Alpha 18 `GET /mcp`
notification contract is reused as-is). The monitor's task console moves from
300 ms polling to a push-first model with polling only as a fallback.

- **Transport (`monitor/electron/harness-http.cjs`)**: `HarnessHttpClient`
  replaces `McpStdioClient` for `vdmcp-harness` only; the monitor's own
  `vdmcp-mcp` session stays stdio. It spawns the harness with `--http
  127.0.0.1:0` plus a random 24-byte `VDMCP_HARNESS_HTTP_TOKEN` in the child
  environment, and parses `Streamable HTTP listening on http://127.0.0.1:<port>/mcp`
  from stderr (only `http:` loopback origins accepted). Requests are
  Streamable HTTP: `POST /mcp` `initialize` stores `Mcp-Session-Id` after
  checking `serverInfo.name === "vdmcp-harness"`, then
  `notifications/initialized` (202) and `tools/call` (200 JSON, tool errors
  reject). A single `GET /mcp` (`Accept: text/event-stream` + session header +
  bearer) stays open; frames are parsed as event blocks, and JSON-RPC
  messages without an `id` are dispatched to `onNotification`. Transport state
  is `connecting | connected | reconnecting | down`.
- **SSE lifecycle**: when the stream closes unexpectedly the client keeps the
  process, session id and tasks, emits `reconnecting`, and retries on the same
  session with 100 ms → 2 s exponential backoff (reset to 100 ms on success).
  `400` / `404` on the stream are treated as a dead session (`down`, cleared
  session/serverInfo); `409` and other statuses retry. Child exit rejects all
  pending calls, emits `down`, and clears runtime fields; the next `callTool`
  spawns a fresh process/session. `stop()` kills the child, clears timers and
  rejects pending calls; `callTool` after `stop()` restarts. Startup or
  handshake failures (timeout, wrong identity, bad ready line) kill the child
  so no half-initialised harness leaks.
- **Main → preload → renderer**: `main.cjs` `getHarness()` constructs the HTTP
  client with `onNotification` / `onState`; `sendHarnessEvent` sends sanitised
  payloads over `vdmcp:harness:event` (`kind: task` only when `task_id` is a
  string, optional `task` / `step` objects; `kind: cap` with coerced numbers;
  `kind: link` with the state string). Preload exposes a frozen
  `window.vdmcp.harness.subscribe(listener)` (returns unsubscribe) and
  `harness.state()` → trusted IPC `vdmcp:harness:state` returning the current
  `harness.sseState` or `unknown`.
- **Late-mount race**: clicking the 任务 tab calls `vd_task_status` on mount,
  which starts the harness handshake; the renderer's `contextBridge`
  subscription is delivered a moment later, so the first `connecting` /
  `connected` link events can have no listener. `TaskPanel` now subscribes
  first, then calls `harness.state()` and seeds a single `link` event only if
  its local `sseStateRef` is still `unknown`. Events that arrive after the
  subscription take precedence; the seed never overwrites a live state.
- **TaskPanel (`monitor/src/components/TaskPanel.tsx`)**: link `connected`
  from any non-connected state triggers one immediate full reconciliation
  (`status {}`), merging rows by `task_id` while keeping local step history.
  Task pushes merge rows directly (`started` also selects when nothing is
  selected); `finished` merges and calls `settleFinished`, which dedupes by a
  per-run signature (`ms|ok|cancelled|executed/total|failed_error`) so an SSE
  `finished` and a reconciliation (or the fallback poll) cannot double-write
  history or double-log. External `closed` removes the row and re-selects;
  local close adds the id to `closingIdsRef` so its own `closed` push is
  ignored. `cap` updates `maxRunning`. `handleRun` clears the settled
  signature and preserves SSE-advanced `executed` / `current_op` when the
  submit reply arrives. Polling effect depends on `[anyRunning, sseState]`:
  connected + running → 5 s reconciliation; disconnected → 300 ms running /
  1.5 s idle; `unknown` + idle → no timer. Snapshot exposes `sse_state`,
  `sse_events`, `reconcile_count`.
- **Verification**: Node tests `monitor/tests/harness-http.test.mjs` (7 cases
  against fake HTTP harness fixtures) → `npm test` 35/35. New
  `monitor/scripts/prelude-sse-e2e.js` proves on Windows 11 dev and packaged
  builds that a real background task's progress arrives while `reconcile_count`
  stays at 1 (`sse_events` 1 → 3 → 6, `delta 5`) and that `cap` pushes update
  `max_running` with no reconciliation; Linux dev/packaged connect/cap smoke
  passes in light/dark. Nine older preludes pass regression. See
  `docs/evidence/alpha20/README.md` and `_devdocs/alpha20-monitor-sse.md`.

## Alpha 21 — stability and security hardening

Version `26.0.0-alpha.21`; no UI layout or MCP protocol change. Alpha 21 puts
hard bounds on the long-lived transports and task model, makes the Chromium
sandbox mandatory, and adds monitor checks to CI.

- **Rust transport (`crates/vdmcp-http/src/lib.rs`)**: `MAX_SESSIONS = 64`
  (initializing past the cap returns HTTP 429 `too many sessions (max 64);
  close unused sessions with DELETE /mcp first`; `DELETE /mcp` frees a slot)
  and `MAX_SSE_QUEUE = 256`. `EventSink` holds a `SyncSender`; `EventHub::send`
  uses `try_send` and drops the newest event on `Full` (the stream stays
  attached) and clears the sink only on `Disconnected`. Tests: bounded queue
  drop / detach; session cap + slot reuse.
- **Rust harness (`crates/vdmcp-harness/src/lib.rs`)**: `MAX_TASKS = 32`
  (checked before spawning an inner `vdmcp-mcp`), `MAX_PLAN_STEPS = 256`,
  `MAX_GOAL_CHARS = 200` on `vd_task_start` and `vd_task_rename`, and
  `MAX_STEP_HISTORY = 100`. `Task.last_error` is exposed in task views;
  step indexes and `step_count` / `vd_task_close.steps` use cumulative
  `step_ok + step_failed` counters while `history.drain` drops only the
  oldest records. Tests cover the task cap + goal length, plan size, history
  trimming with cumulative counts + `last_error`.
- **Electron shell (`monitor/electron/policy.cjs`, `main.cjs`)**:
  `isTrustedFrameUrl` compares the parsed URL exactly — dev requires
  `http(s)` and `frame.origin === dev.origin`; production requires `file:`
  with identical host + pathname to `index.html` (query/hash ignored).
  `isTrustedSender` additionally requires `event.senderFrame ===
  event.sender.mainFrame` (sub-frames rejected). `main.cjs` calls
  `app.enableSandbox()`, sets `nodeIntegrationInSubFrames: false`,
  `allowRunningInsecureContent: false`, `webSecurity: true`, blocks
  `will-attach-webview`, guards `will-navigate` + `will-redirect`, denies all
  popups (no `shell.openExternal`), and denies permission requests, checks
  and device permissions. `policy.test.mjs` covers exact production path,
  dev origin + prefix bypass rejection, and IPC main-frame enforcement.
- **Node clients and history store (`monitor/electron/`)**:
  `mcp-client.cjs` bounds a stdio line at 16 MiB (`MAX_STDIO_LINE_BYTES`);
  an oversized line/remainder rejects pending calls and kills the child, and
  `exit` from a previous child is ignored. `harness-http.cjs` bounds startup
  stderr lines at 64 KiB, RPC responses at 16 MiB (`MAX_HTTP_RESPONSE_BYTES`,
  destroys the response/request and rejects) and SSE frame buffers at 4 MiB
  (`MAX_SSE_BUFFER_BYTES`, clears the buffer). `task-history.cjs` treats a
  store larger than 2 MiB (`MAX_STORE_BYTES`) as `[]`. New fixture tools
  `vd_flood_line` / `fake_huge_response` and tests cover each bound
  (`npm test` 42/42).
- **CI (`.github/workflows/ci.yml`)**: top-level `permissions: contents:
  read`, concurrency group (cancel only PRs), checkout
  `persist-credentials: false`, job timeouts (30 / 40 min), and Node 22 in
  both Linux and Windows jobs running `npm ci`
  (`ELECTRON_SKIP_BINARY_DOWNLOAD=1`) → `npm test` → `npm run build` in
  `monitor/`. YAML validated with `yaml.safe_load`; not yet run on hosted
  GitHub Actions.
- **Windows quirk**: `app.enableSandbox()` combined with the smoke launcher's
  explicit `--no-sandbox` crashes Electron 45.8.2 on Windows (`0xC0000005`)
  before window creation. `monitor/scripts/smoke.mjs` now passes
  `--no-sandbox` only on Linux (commit `0b34874`); Windows dev and packaged
  smoke run with the Chromium sandbox on.
- **Verification**: Linux `cargo test --workspace` 56 passed (core 7, harness
  lib 12, parallel 11, http 10, mcp 10, uia 6); Windows 44 passed (core 7,
  harness 12, http 10, mcp 9, uia 6 — `parallel_tasks.rs` is Unix-only and
  one mcp test is non-Windows); `npm test` 42/42 both; `npm run build` and
  `cargo build --workspace --release` clean both. Linux dev/packaged
  main/connect (light/dark) and Windows 11 dev/packaged `verify` /
  `verify-dark` all pass at 1440×900; nine older preludes pass regression.
  Linux AppImage 127,392,969 B, `linux-unpacked` 74 files / 291,291,931 B;
  Windows setup 122,525,140 B, `win-unpacked` 76 files / 378,684,539 B.
  Evidence: `docs/evidence/alpha21/README.md`; design record:
  `_devdocs/alpha21-hardening.md`.

## Alpha 22 — release finish and verification tooling

Version `26.0.0-alpha.22`; no UI layout, Rust protocol or MCP behaviour change.
The release-finish pass bumps the version, adds two repeatable Windows release
verification scripts (plus an env prelude), and records the Authenticode
certificate status instead of claiming an unsigned build is signed.

- **Version bump**: `Cargo.toml`, 7 `vdmcp-*` entries in `Cargo.lock`,
  `monitor/package.json`, root + workspace entries in
  `monitor/package-lock.json`, and the default `clientVersion` in
  `monitor/electron/mcp-client.cjs` / `harness-http.cjs`.
- **`monitor/scripts/prelude-release-env.js`**: smoke prelude returning
  `{ ok: env.packaged === true, ...env }` from the packaged `window.vdmcp.env()`
  so the install smoke can assert `appVersion`, `packaged`, `platform`, and
  `resourcesDir` / `serverPath` / `harnessPath` under the install tree.
- **`monitor/scripts/verify-win-signing.ps1`**: uses
  `Get-AuthenticodeSignature` on the NSIS setup, `win-unpacked\VirtualDesktopMCP.exe`,
  `resources\bin\vdmcp-mcp.exe` and `resources\bin\vdmcp-harness.exe`;
  emits a JSON report (`ok`, `all_valid`, valid/total counts, per-file
  `status`, `sha256`, `size`, signer and timestamper details). Report mode
  exits 0; `-RequireValid` is the release gate and exits 1 unless all four are
  `Valid`.
- **`monitor/scripts/silent-install-smoke.ps1`**: silent per-user NSIS install
  (`setup.exe /S /D=<fresh space-free temp dir>`), installed
  `VirtualDesktopMCP.exe` release-env smoke with `--no-sandbox` absent on
  Windows (clears `VDMCP_MCP_SERVER` / `VDMCP_HARNESS_SERVER` so bundled
  binaries are used), asserts probe fields and paths under the install dir,
  then raw `Uninstall*.exe /S` in `finally`; asserts install directory,
  newly created Desktop/Start Menu `*VirtualDesktopMCP*.lnk` shortcuts and new
  `VirtualDesktopMCP` / `vdmcp*` process IDs are gone. Writes
  `silent-install-summary.json` in `-OutDir` and exits 1 on any failed check.
- **Authenticode status (blocked)**: no code-signing certificate in Windows
  `Cert:\CurrentUser\My` / `Cert:\LocalMachine\My`, no `WIN_CSC_LINK` /
  `CSC_LINK`, no `.pfx`/`.p12` under the VM home, no signing section in VM
  secrets. `npm run dist:win` logs `no code signing certificate configured,
  signing is skipped`; `win-signing-report.json` is 0/4 `Valid`, 4/4
  `NotSigned`; `-RequireValid` exits 1 (expected). To finish signing, provide
  a trusted PFX via `WIN_CSC_LINK` (or `CSC_LINK`) + `CSC_KEY_PASSWORD`
  (electron-builder's Windows signer prefers `WIN_CSC_LINK`; it also accepts
  `win.signtoolOptions`), rerun `npm run dist:win`, then rerun the gate and
  the silent-install smoke.
- **Verification**: `npm test` 42/42 on both platforms; Linux Rust **56
  passed**, Windows Rust **44 passed**; `npm run build` + `cargo build
  --release` clean on both. Linux AppImage
  `VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage` **127,392,864 B**
  (SHA-256 `a098b43875051e6c7932e78995d5b628cdf2fa14e18b1ca98742778c6a207762`),
  `linux-unpacked` 74 files / `du -sb` 291,291,947 B; packaged env smoke exit
  0 (`ok:true`, `appVersion 26.0.0-alpha.22`, `packaged:true`). Windows setup
  `VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe` **122,525,278 B**
  (SHA-256 `522f344580f68f4e500d4081801ed854afb2f2e46c7ba6d767b14e6fa9d803d3`),
  `win-unpacked` 76 files / 378,684,539 B; silent-install smoke `ok:true`,
  **20/20 checks**, 2 shortcuts created then removed, install dir removed, 0
  residual processes; installed-copy env smoke `appVersion 26.0.0-alpha.22`,
  `packaged:true`. Evidence: `docs/evidence/alpha22/README.md`; design record:
  `_devdocs/alpha22-release.md`.

## Alpha 23 — macOS CI baseline

- `.github/workflows/ci.yml` adds a `macos` job on `macos-latest` (GitHub
  `macos-26-arm64`, macOS 26.7.3): `cargo build --workspace --release`,
  `cargo test --workspace` (**50 passed**: core 7, harness lib 12,
  `parallel_tasks` 5 — the other 6 cases are `#[cfg(target_os = "linux")]` —
  http 10, mcp 10, uia 6), `vdmcpd doctor` (`platform_supported: false`),
  monitor `npm ci` / `npm test` (**42/42**) / `npm run build`,
  `CSC_IDENTITY_AUTO_DISCOVERY=false npm run dist:mac -- --dir`, and a packaged
  env smoke with `prelude-release-env.js`: `ok: true`, `appVersion:
  26.0.0-alpha.22`, `platform: darwin`, `packaged: true`, both bundled
  binaries under `VirtualDesktopMCP.app/Contents/Resources/bin/`. Artifact
  `macos-packaged-env` carries png/json/log.
- `WindowStage.tsx` shows `⌘ K` on macOS and `Ctrl K` elsewhere (key handling
  already accepted `metaKey || ctrlKey`).
- macOS desktop backend is still absent: `vdmcp-core` / `vdmcp-uia` compile
  `stub.rs` on non-Windows and return `unsupported`; `vdmcp-target` is Win32
  only. macOS has no private-desktop object, so an Accessibility / CGEvent /
  screen-capture backend would run in the shared user session and needs
  TCC grants. Details: `_devdocs/alpha23-macos.md`, evidence:
  `docs/evidence/alpha23-macos-runner/`.
- Next layers text below is updated accordingly.

## Alpha 24 — macOS shared-desktop backend

- **Semantics**: macOS has no private-desktop object, so a VDMCP desktop is a
  *shared-desktop session*. `vdmcp-core/src/mac.rs` keeps a registry under
  `$TMPDIR/vdmcp-desktops/<name>.desk` (`owner <pid>` + one `pid` line per
  launched app; stale owners are replaced; the owner's drop removes the file).
  Apps launched on the session run on the current user desktop; `windows()`
  filters `CGWindowListCopyWindowInfo` (layer 0, on-screen) to the session's
  pids. No isolation is claimed.
- **Capture**: `/usr/sbin/screencapture -x -o -t png -l <windowid>` decoded with
  the `png` crate; gated by `CGPreflightScreenCaptureAccess` (Screen Recording).
- **Input**: `CGEventPostToPid` from a private `CGEventSource`. Pointer events
  are addressed to the window with CGEvent fields **40** (pid), **45** (HID
  source state relabel), **51** (target window), **58** (window-addressed
  routing), **91/92** (window under pointer / handler) — without 51+58 AppKit
  silently drops them (found in CI run `53293299788`). Coordinates are the CG
  window frame origin + client offsets (top-left). Keyboard text is Unicode
  via `CGEventKeyboardSetUnicodeString` (private source, zero flags, field 40).
- **UI trees (`vdmcp-uia/src/mac.rs`)**: `AXUIElementCreateApplication(pid)` →
  `AXWindows` → recursive `AXChildren`; control types and Windows-compatible
  `type_id`s mirror `win.rs`; `invoke` = `AXPress`, value via `AXValue`; needs
  Accessibility (`AXIsProcessTrusted`), otherwise a hint error is returned.
- **Probe**: `vdmcp-target/build.rs` compiles `src/macos/main.swift` with
  `xcrun swiftc` into `$OUT_DIR/vdmcp-target-probe`; `main.rs` embeds and
  exec's it so the launched pid is the window owner. The AppKit window has
  `Increment`, `Enable me`, `Count: 0`, Edit id `101`, logs the same events as
  the Win32 probe into `--log`, and accepts first mouse.
- **`vdmcpd`**: `doctor` reports backend + `permissions()` (Accessibility /
  Screen Recording) + `partial` verdict; new `desktop macos-smoke` runs the
  TCC-free required checks plus TCC-gated capture / AX / input checks and gates
  `passed` on both (`required_ok && tcc_ok`).
- **CI**: macOS job runs doctor (log) → `desktop macos-smoke` → uploads
  `macos-desktop-smoke`. Run `53294391691` (macOS 26.7.3 arm64, both TCC
  permissions granted on the runner): 6/6 required, capture 480×352 / 579
  colours, AX 5 controls + `AXPress` + `set_value`, click `click 60 40 left`,
  text `text vdmcp ok` → title `VDMCP Target | vdmcp ok`; `passed: true`.
  Workspace tests 56 on macOS and Linux. Evidence:
  `docs/evidence/alpha24-macos/`; design: `_devdocs/alpha24-macos-backend.md`.
- **Not covered**: no personal Mac hardware run; no DMG / Developer ID signing
  or notarization; pointer routing depends on undocumented CGEvent fields;
  `vdmcp-harness` keeps its no-op host `imp` on macOS (tasks use shared-desktop
  sessions created through the embedded MCP server).

## Alpha 25 — macOS end-to-end (MCP + Harness)

- `vdmcp-core/src/mac.rs`: `Desktop::launch` hands the `Child` to a detached
  waiter thread, so SIGKILL'ed probes are reaped and `kill(pid, 0)` reports
  them gone (no zombie build-up in long-lived `vdmcp-mcp` sessions).
- AppKit probe (`vdmcp-target/src/macos/main.swift`): `keyDown` logs
  `key <keyCode>` (return = 36) like the Win32 probe's `key <vk>`; the Edit
  field is polled every 100 ms so AXValue writes log `edit <value>` too.
- `vdmcpd`: `desktop mcp-smoke` expects `key 36` on macOS; `desktop
  harness-smoke` checks `shared_desktop_visible` (probe on the user desktop —
  the documented macOS semantics) instead of `no_leak_to_user_desktop`.
- CI macOS job runs `desktop mcp-smoke` (18/18 checks: `vdmcp-mcp` over stdio,
  handshake → 13 tools → open/launch/windows → screenshot PNG block → scan/find
  → act invoke/toggle/set_value → input click/text/enter → negative window →
  close) and `desktop harness-smoke` (12/12 checks: `vd_task_start` → launch /
  windows steps → screenshot saved to `out_dir` → 17-step plan 17/17 → status
  19/19 → unknown op rejected → `vd_task_close` kills target) and uploads
  artifact `macos-e2e-smoke`. Run `53296283068` (commit `dcf0dc265227`): all
  three jobs green (linux 1 m 0 s, windows 1 m 54 s, macos 2 m 26 s), both
  smokes PASS on the first try, packaged env smoke `ok: true`
  (`26.0.0-alpha.25`). Evidence: `docs/evidence/alpha25-macos/`; design:
  `_devdocs/alpha25-macos-e2e.md`.
- Not covered on macOS yet: `vd_attach` cross-session attach via the real MCP
  server, MCP over Streamable HTTP, packaged monitor driving a desktop.

## Alpha 26 — Streamable HTTP + cross-session `vd_attach` on macOS

- New `vdmcp desktop http-smoke --server <vdmcp-mcp> --harness <vdmcp-harness>
  --target <vdmcp-target> --out <dir> [--timeout 15]` in `crates/vdmcpd`. A small
  blocking HTTP/1.1 client (`http_request`, `HttpMcp`) drives two spawned
  services on ephemeral loopback ports with per-run bearer tokens passed via
  `VDMCP_HTTP_TOKEN` / `VDMCP_HARNESS_HTTP_TOKEN`, and checks both services'
  guards (401 + `WWW-Authenticate` realm, wrong token, foreign `Origin` 403,
  missing session 400, unknown session 404, `DELETE` 204 then 404).
- Phase A (`vdmcp-mcp --http`): session A `initialize` → 13 tools → `vd_open`
  → `vd_launch` probe → `vd_windows` → `vd_screenshot` PNG block; session B
  `vd_attach` → attached + verified, `vd_list` marked attached, `vd_windows` /
  `vd_find` / `vd_act` invoke → session A reads `Count: 1`; `Default` /
  missing / duplicate attach rejected; B detach reports `attached: true,
  detached: true, killed: []`, B list empty, A keeps desktop/window/control
  (`Count: 2`); A closes everything and the probe is reaped (gone).
- Phase B (`vdmcp-harness --http`): session H `vd_task_start {}` → `task-1` on
  `vdmcp-<inner pid>-0`; session C on the `vdmcp-mcp --http` process (a third
  process from the task-desktop owner) attaches before launch (`windows: 0`);
  harness 6-step plan (`launch`, `windows`, `find`, `act invoke`, `expect text
  "Count: 1"`, `screenshot`) passes 6/6; C sees the task window, scans
  `Count: 1`, invokes; harness plan 2 (`expect text "Count: 2"`, `screenshot`)
  passes 2/2; C detaches (task stays open, same pid/window); C `DELETE`
  204/404; `vd_task_close` kills the probe (gone) and H `DELETE` 204/404.
- No production code changes were needed: the macOS backend's registry-file
  `Desktop::open` + live pid-list re-read already supports cross-process
  attach. Run `53297682796` (commit `0c9ae547`): all three jobs green first
  try (linux 58 s, windows 1 m 48 s, macos 2 m 51 s), `desktop http-smoke`
  PASS 44/44 on the macOS runner; evidence `docs/evidence/alpha26-macos/`;
  design `_devdocs/alpha26-macos-http-attach.md`.
- Also fixed an unrelated flaky test: `parallel_tasks::
  set_max_running_changes_the_cap_at_runtime` slept 1.5 s per plan, which under
  load finished before the later calls; now 4 s with 15 s waits.

## Alpha 27 — packaged monitor end-to-end on macOS

- No production code changes. New CI steps in the macOS job launch the packaged
  unsigned arm64 `VirtualDesktopMCP.app` (`dist:mac -- --dir`, bundled
  `Contents/Resources/bin/vdmcp-mcp` + `vdmcp-harness`) by direct exec with the
  existing smoke hook (`VDMCP_MONITOR_SMOKE_OUT` / `_INFO` / `_PRELUDE` /
  `_OPTS`) and the real renderer preludes: `prelude-e2e.js` in light
  (`main-light`) and dark (`main-dark`) mode, and `prelude-task-e2e.js`
  (`task-light`). Clicks go React → preload bridge → IPC → main process →
  bundled binaries → macOS shared-desktop backend. Because the `.app` is
  spawned directly (not via `open`), its children inherit the runner's
  Accessibility + Screen Recording grants.
- New `monitor/scripts/verify-packaged-e2e.mjs` (+ 9 unit tests in
  `monitor/tests/verify-packaged-e2e.test.mjs`, monitor `npm test` 51/51):
  parses the last `smoke prelude: {...}` line of `<base>.log`, the final
  `window.__VDMCP_SMOKE__()` snapshot in `<base>.json` and `<base>.png` (PNG
  magic + IHDR ≥ 1000×600); writes `report.json`, exits non-zero on failure.
  Common checks: `log_has_prelude_line`, `prelude_ok`, `state_json`,
  `state_bridge`, `state_version`, `png_signature`, `png_dimensions`,
  `theme_matches_mode`. `main` adds `selected_desktop`, `windows`,
  `shot_captured`, `controls`, 12 `step:` markers, `result_note`, dark adds
  `dark_activity_tab`; `task` adds `task_id`, `task_desktop`, `task_state_open`,
  `task_last_run`, `task_shot_captured`, `task_sse_connected`,
  `task_sse_events`, 6 `step:` markers.
- Run `53298758659` (commit `a07baf7`): all three jobs green first try (linux
  1 m 7 s, windows 1 m 32 s, macos 3 m 20 s; macOS 26.7.3 `macos-26-arm64`
  image `20261215.0569.1`); `packaged e2e: PASS 72/72 checks` —
  `main-light` 25/25 (desktop `vdmcp-4099-0`, windows 1, shot 480×352,
  `shot_seq: 4`, 5 controls incl. `Increment` AXButton, find score 100,
  `invoke · 界面已变化`, live stage re-captures `Count: 1`), `main-dark` 26/26
  (`theme:dark` + `tab:activity`, desktop `vdmcp-4321-0`, pid 4327), `task-light`
  21/21 (harness `task-1` on `vdmcp-4625-0`, 6/6 in 1270 ms — launch 510 /
  windows 0 / scan 29 / find 11 / act 704 / expect 13 — pid 4627 window `0x70`,
  task shot 480×352, `sse_state: connected`, `sse_events: 9`,
  `reconcile_count: 1`, history entry `ok:true 6/6 今天`). Screenshots
  1120×688 (runner display clamp; the window asks for 1440×900).
- `prelude-task-e2e.js` goal text is platform-neutral (`E2E：启动探针，点击
  Increment 并确认 Count: 1`). Evidence: `docs/evidence/alpha27-macos/`;
  design: `_devdocs/alpha27-macos-monitor-e2e.md`.
- Cosmetic observation (not fixed): on macOS the actions drawer still shows
  Windows-flavoured copy — launch path placeholder `exe 路径，如
  C:\Windows\System32\notepad.e…`, launch button `在当前私有桌面启动`,
  footer `UIA 就绪`.

## Alpha 28 — platform-neutral UI copy on macOS

- `monitor/src/copy.ts` is the single table for platform-sensitive renderer
  copy: `PlatformCopy` (17 keys), `WINDOWS_COPY` (byte-identical to the old
  literals), `MACOS_COPY`, `OTHER_COPY`, `detectPlatform(nav)` /
  `hostPlatform()` (navigator probe: Windows → `win32`, Mac → `darwin`, else
  `linux`) and `platformCopy(platform)` (accepts `darwin`/`macos`,
  `win32`/`windows`, anything else → other). The renderer modules read
  `const COPY = platformCopy(hostPlatform())` at module load, so no hook or
  context is needed.
- macOS wording: desktop noun `桌面会话` (`新建桌面会话`, `还没有桌面会话。`),
  launch placeholder `程序路径，如 /usr/bin/say`, launch button `在当前桌面会话
  启动`, engine footer `AX 就绪` / `AX 不可用`, scan tooltip `扫描控件（AX）`,
  empty controls `这个窗口没有可访问的 AX 控件。`, sidebar note `共享桌面会话，
  非安全沙箱` (tooltip explains the shared desktop session, no input/visibility
  isolation, not a sandbox), task plan example with `/usr/bin/say`, unsupported
  banner `当前系统不支持桌面后端（支持 Windows 与 macOS）。`. Windows keeps
  `私有桌面` / `UIA` / `notepad.exe`, so the Windows-only
  `prelude-palette-e2e.js` (expects `新建私有桌面`) is unaffected.
- Copy is verified where it matters — in the packaged app on the macOS runner:
  `prelude-e2e.js` captures `launchPlaceholder`, `launchButton`, `engine`,
  `scanTitle`, `sideNote`, `sideNoteTitle`; `prelude-task-e2e.js` captures
  `planPlaceholder` and `startTitle`; both return them as `prelude.copy`.
  `verify-packaged-e2e.mjs --macos-copy` adds 7 checks per main run (`copy_fields`,
  `copy_no_windows_wording`, `copy_launch_placeholder_macos`,
  `copy_launch_button_macos`, `copy_engine_ax`, `copy_scan_title_ax`,
  `copy_side_note_shared`) and 2 for task runs (`copy_plan_placeholder_macos`,
  `copy_task_start_title_session`); without the flag the 72 Alpha 27 checks are
  unchanged. Unit tests: `tests/platform-copy.test.mjs` (4) + 2 new verifier
  tests, monitor `npm test` 57/57.
- Run `53301881390` (commit `0309773`): all three jobs green (linux 49 s,
  windows 1 m 47 s, macos 2 m 42 s; macOS 26.7.3), **`packaged e2e: PASS 88/88
  checks`** — `main-light` 32/32 (`vdmcp-3967-0`, shot 480×352, `shot_seq: 5`,
  5 controls, PNG 100153 B), `main-dark` 33/33 (`vdmcp-4190-0`, `theme:dark` +
  `tab:activity`, `shot_seq: 4`, PNG 112348 B), `task-light` 23/23 (`task-1` on
  `vdmcp-4412-0`, pid 4414 window 108, 6/6 in 990 ms, task shot 480×352,
  `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`, PNG 75271 B).
  Captured copy matched the macOS table exactly (`程序路径，如 /usr/bin/say`,
  `在当前桌面会话启动`, `AX 就绪`, `扫描控件（AX）`, `共享桌面会话，非安全沙箱`,
  `/usr/bin/say` plan example, `…新建一个桌面会话…` task-start tooltip).
  Evidence: `docs/evidence/alpha28-macos/`; design:
  `_devdocs/alpha28-macos-copy.md`.

## Alpha 29 — one-click diagnostics bundle

- `monitor/electron/diagnostics.cjs` is pure Node (no Electron imports) so both
  `node --test` and the packaged verifier can `require` it: `createLogRing`
  (2000 lines / 512 KiB, line ≤ 2000 chars, ANSI stripped), `sanitizeSnapshot`
  (256 KiB cap, strings ≤ 2000, arrays/objects ≤ 100, depth ≤ 6, cycles,
  secret-looking keys → `[redacted]`), `crc32`, `zipStore` / `parseStoreZip`
  (stored entries only, CRC-checked, UTF-8 names, fixed DOS timestamp),
  `buildBundle`, `exportDiagnostics`.
- One bundle = one stored ZIP `vdmcp-diagnostics-<YYYYMMDD-HHmmss-SSS>.zip`
  (collision suffix `-2`/`-3`, temp+rename) in the exports directory
  (`VDMCP_MONITOR_EXPORT_DIR` → smoke `<out dir>/exports` → `<userData>/exports`)
  with five fixed entries: `manifest.json` (schema 1, tool `vdmcp-monitor`,
  version, generated_at, platform, `files` byte sizes), `env.json` (main-process
  env: versions, platform/arch, packaged, server/harness/resources paths,
  userData, exportDir, historyFile, smoke, pid, log stats), `snapshot.json`
  (renderer UI: `selected_desktop`, `app {version, theme, live, tab,
  actions_open, palette_open}`, `env`, `status`, `windows`, `tasks`, last 60
  `activity`), `task-history.json` (`{schema: 1, exported_at, count, entries}`
  from `loadHistory`), `main.log` (console ring).
- `main.cjs` wraps `console.log/info/warn/error` into the ring (stdout
  untouched, so `smoke prelude:` lines still parse), seeds it with a boot line,
  and serves IPC `vdmcp:diagnostics:export` behind `isTrustedSender`: the
  renderer only sends the UI snapshot (via frozen `window.vdmcp.diagnostics.export`),
  paths and filename are chosen in the main process. The handler logs
  `diagnostics export requested` before building and the written file / failure
  after.
- UI: Sidebar footer icon button `data-action="export-diagnostics"` (spinner
  while busy) and command palette command `导出诊断包` (`download` icon); on
  success the activity tab gets `诊断包已导出：<path>` and
  `__VDMCP_SMOKE__().diagnostics` records the last exported path.
- Verification: `prelude-diagnostics-e2e.js` (new desktop → activity tab →
  click export → wait for `snapshot().diagnostics` → read the activity log) plus
  the `diag` run kind of `verify-packaged-e2e.mjs` — 25 checks: 4 steps,
  `prelude_log_seen`, `prelude_path`, `diag_export_dir`, `diag_zip_exists`,
  `diag_zip_valid`, `diag_entries`, `diag_manifest`, `diag_env`,
  `diag_env_platform_macos` (with `--macos-copy`), `diag_snapshot`,
  `diag_history`, `diag_main_log`, `diag_no_secrets`.
- Unit tests: `tests/diagnostics.test.mjs` (9) + 3 diag tests in
  `tests/verify-packaged-e2e.test.mjs`; monitor `npm test` 69/69.
- Run `53303798695` (commit `4e6aba0`): all three jobs green (linux 53 s,
  windows 1 m 55 s, macos 3 m 08 s), **`packaged e2e: PASS 113/113`** —
  `diag-light` 25/25 (`vdmcp-4440-0`, zip
  `vdmcp-diagnostics-20270102-133527-531.zip`, 3653 B: manifest 411 /
  env 1060 / snapshot 1399 / task-history 94 / main.log 169). First run
  `53303329078` (commit `5a53c66`) failed only `diag_main_log` (ring empty at
  export time) and was fixed by seeding the ring with the boot line.
  Evidence: `docs/evidence/alpha29-macos/`; design:
  `_devdocs/alpha29-diagnostics-bundle.md`.

## Alpha 30 — rerun from persisted history

- `monitor/electron/task-history.cjs`: `sanitizePlan(raw)` keeps a plan only if
  it is a non-empty array of ≤ 256 plain objects that JSON-serialise, ≤ 16384
  bytes as compact JSON, cloned through a JSON round-trip, each step's `op` a
  non-empty string ≤ 64 chars; otherwise `null` (the entry still loads).
  `sanitizeEntry` returns `plan`; dedupe keeps the previous plan or backfills it
  when a re-record carries one; JSON export includes `plan`; `CSV_COLUMNS`
  appends `plan_steps`; exports `MAX_PLAN_STEPS`, `MAX_PLAN_BYTES`,
  `sanitizePlan`.
- `monitor/src/components/TaskPanel.tsx`: the harness history knows nothing of
  the plan, so the renderer records it itself — `runPlansRef` maps `task_id` to
  the parsed steps right before `vd_task_run` (`handleRun`, `handleRerun`) and
  is deleted on a failed submit or after `handleClose` writes the cancelled
  entry with the plan. The history effect sends `plan: runPlansRef.current.get(id) ?? null`.
  `handleRerun(entry)` refuses while busy or at the concurrency cap (same
  wording as a run-plan submit), refuses entries without a plan, sets the
  composer `goal` and 2-space plan JSON, calls `vd_task_start {goal}` then
  `vd_task_run {task_id, plan, wait:false}`, selects the new task, keeps the
  task list and `prevRunning` in sync, records `last_rerun {from_id,
  from_task_id, task_id, goal, steps}`, logs `已从历史记录重跑为任务 <id>（N 步，原任务 <old>）`
  and refreshes. History rows add a `重跑` button
  (`data-action="task-history-rerun"`, `data-history-rerun=<entry id>`,
  disabled when `!hasPlan || busy || atCap`). The smoke snapshot adds
  `last_rerun` and per-row `has_plan` / `plan_steps`.
- `monitor/src/styles/app.css`: `.task-history-row` grid columns become
  `minmax(0, 1fr) auto auto` (goal, state, rerun button) and the header toggle
  / action group stay nowrap with the actions wrapping right-aligned.
- Verification: `prelude-rerun-e2e.js` drives task tab → start → run a 6-step
  probe plan → wait for a history row with a plan → click 重跑 → wait for a new
  task 6/6 and a second history row → read back the composer goal / plan JSON /
  `last_rerun`. `verify-packaged-e2e.mjs` kind `rerun` (25 checks): 8 step
  markers plus `rerun_first_task`, `rerun_task_changed`, `rerun_last_run_ok`,
  `rerun_desktop`, `rerun_goal_restored`, `rerun_plan_restored`,
  `rerun_last_rerun`, `rerun_history_count`, `rerun_history_has_plan`.
- Unit tests: `tests/task-history.test.mjs` +3, `tests/verify-packaged-e2e.test.mjs`
  +2; monitor `npm test` 74/74.
- Run `53309693433` (commit `4528888`): all three jobs green (linux 56 s,
  windows 1 m 46 s, macos 2 m 19 s), **`packaged e2e: PASS 138/138`** —
  `rerun-light` 25/25 (`task-1` on `vdmcp-4089-0` 6/6 in 974 ms → `task-2` on
  `vdmcp-4122-0` 6/6 in 1075 ms; `goalRestored` / `planRestored` true;
  `history_count: 2` both with 6-step plans; `rerun-light.history.json` holds
  both plans verbatim). First run `53308574656` (commit `b4b8b3f`) was also
  green; fix `4528888` is CSS only (history header wrapping). Evidence:
  `docs/evidence/alpha30-macos/`; design: `_devdocs/alpha30-history-rerun.md`.

## Alpha 31 — resume a history run from a saved plan step

- `monitor/src/planSummary.ts` (pure, DOM/React free, importable by `node --test`):
  `describeStep(step)` builds the compact row label from the step's `op` with a
  fixed per-op field order (`open path`, `launch path args`, `windows`, `scan`,
  `find query`, `act query action value`, `input action query text key`,
  `screenshot path`, `sleep ms`, `expect kind text name equals contains state
  automation_id path`, `close query`, `close_desktop`) and a generic `k=v`
  fallback for unknown ops; strings are trimmed, numbers/booleans stringified,
  arrays take their first non-empty scalar, non-objects and missing `op` give
  `""`. `resumeSlice(plan, fromIndex)` validates the whole stored plan
  (non-empty array, every step a plain object with a non-empty string `op`,
  `fromIndex` an integer in range) and returns
  `{steps: plan.slice(fromIndex), from: fromIndex + 1, total: plan.length}` or
  `null`. `liveTaskForEntry(task_id, desktop, tasks)` returns the task in
  `tasks` with the same `task_id` **and** `desktop`, `state === "open"` and not
  running, else `null`.
- `monitor/src/components/TaskPanel.tsx`: `openPlanId` (one expanded plan at a
  time), `lastResume: TaskResumeInfo | null`, `resumeOffsetsRef: Map<task_id,
  fromIndex>`. A history row with a plan renders a `计划 N 步` toggle
  (`data-action="task-history-steps"`, `data-history-steps=<entry id>`,
  `aria-expanded`) and, when open, `<ol class="task-history-plan">` with one
  `<li class="task-history-step" data-step-index data-step-op>` per saved step:
  1-based index, `describeStep` label and a `从此步` button
  (`data-action="task-history-resume"`, `data-history-resume=<entry id>`,
  `data-step-index`, Play icon, `aria-label="从第 N 步继续"`). The button is
  disabled when there is no live task (`resumeWhy`: original task not in this
  harness session / closed / running — title points at 重跑), while busy, or at
  the concurrency cap. `handleResume(entry, fromIndex)` validates
  `resumeSlice` and `liveTaskForEntry`, sets busy, clears last run / step /
  shot, sets `cursor = fromIndex`, restores the goal and the **full** plan
  JSON into the composer, selects the original task, clears its settled-run
  signature, stores the **full** plan in `runPlansRef`, records the offset in
  `resumeOffsetsRef`, calls `vd_task_run {task_id, plan: slice.steps,
  wait:false}` on the existing task (never `vd_task_start`), marks
  `prevRunning`, sets `last_resume {from_id, task_id, goal, from_step, steps,
  total}`, logs `已从历史记录第 N 步继续任务 <id>（执行第 N–M 步，共 K 步）` and
  refreshes; on a failed submit it drops the offset and reports
  `续跑失败：…`. `settleFinished` reads the offset for the task, drops it, and
  sets `cursor = fromIndex + res.executed` so 下一步 continues in composer
  coordinates; `handleStart` / `handleRun` / `handleRerun` clear `last_resume`
  and the run paths clear the offset. The snapshot adds `last_resume`.
- History entry of a resumed run: the suffix run settles on the same task and
  desktop, its signature (`ms`, `executed/total`, `ok`) differs from the full
  run, so `recordHistory` stores it as a second entry (new id); both entries
  keep `plan` = the full 7-step plan (`plan_steps: 7`) while the resumed entry's
  `executed/total` are 2/2.
- `monitor/src/styles/app.css`: `.task-history-plan-toggle` (grid row 3),
  `.task-history-error` moved to row 4, `.task-history-plan` (row 5, dashed top
  hairline), `.task-history-step` (index · mono ellipsis label · button),
  `.task-history-resume` (20 px hairline button with hover / disabled /
  focus-visible).
- Verification: `prelude-resume-e2e.js` drives task tab → goal + 7-step plan
  (`launch`, `windows`, `scan`, `find Increment`, `act Increment invoke`,
  `expect text Count: 1`, `scan`) → start → run 7/7 → wait for the history row
  → click 计划 N 步 → 7 step rows with 7 enabled buttons → click 从此步 on
  step 6 → wait for the same task to settle 2/2 → wait for history count 2 →
  read back composer goal / plan JSON, `last_resume`, task count, labels.
  `verify-packaged-e2e.mjs` kind `resume` (30 checks): 8 common + 10 step
  markers (`click:task-start`, `task-started`, `click:task-run`,
  `task-run:7/7:ok`, `history-recorded`, `click:history-steps`,
  `steps-expanded`, `click:history-resume`, `resume:2/2:ok`,
  `history-recorded-2`) + `resume_task_same`, `resume_desktop`,
  `resume_last_run_ok`, `resume_goal_restored`, `resume_plan_restored`,
  `resume_steps_expanded`, `resume_buttons_enabled`, `resume_last_resume`,
  `resume_single_task`, `resume_history_count`, `resume_history_has_plan`,
  `resume_second_entry`; `parseRunSpec` accepts `resume`; report echoes
  `state.task.last_resume` and `state.task.tasks_len`.
- Unit tests: new `tests/resume-plan.test.mjs` (5), `tests/verify-packaged-e2e.test.mjs`
  +2; monitor `npm test` 81/81.
- Run `53313315734` (commit `67fbb60`): all three jobs green (linux 1 m 03 s,
  windows 1 m 38 s, macos re-run 3 m 30 s after a 15 m runnerless queue),
  **`packaged e2e: PASS 168/168`** — `resume-light` 30/30 (`task-1` on
  `vdmcp-4836-0` 7/7 in 1782 ms → 从此步 on step 6 → same `task-1` /
  `vdmcp-4836-0` 2/2 in 24 ms; `history_count: 2` with both `plan_steps: 7`;
  `last_resume {from_step: 6, steps: 2, total: 7}`, `from_id` = original entry;
  `cursor: 7`, `step_count: 9`; `tasks_len: 1`; `goalRestored` /
  `planRestored` true). First run `53312679476` (commit `dafffe8`) failed only
  `resume-light` because the E2E plan's step 7 clicked Increment again; `67fbb60`
  made step 7 a read-only `scan` (tests only). Evidence:
  `docs/evidence/alpha31-macos/`; design: `_devdocs/alpha31-history-resume.md`.

## Next layers (not yet implemented)
- macOS real-hardware verification (TCC grants for a user-facing app, DMG,
  Developer ID signing + notarization); the backend and the MCP / Harness
  end-to-end path run and pass on the GitHub macOS runner.
- Windows Authenticode signing: blocked on a trusted code-signing certificate
  (no cert in either machine's Windows stores, no cert file/secrets entry, no
  `WIN_CSC_LINK`/`CSC_LINK`); rerun `npm run dist:win` with `WIN_CSC_LINK` +
  `CSC_KEY_PASSWORD` (or `win.signtoolOptions`) then
  `verify-win-signing.ps1 -RequireValid` until all 4 artifacts report `Valid`.
- Optional: custom name / reuse for the harness host desktop, EN/ZH UI
  switch.

## Measured quirks (Windows 11 10.0.28020, 125% scaling)

- Chromium clamps timers of an **occluded** Electron window to ~1 s
  (`setTimeout(120)` measured ~1.0 s), which breaks the 300 ms task poll and
  the 1.2 s live refresh; the monitor sets `backgroundThrottling: false`.
- `webContents.capturePage()` can reject once with `UnknownVizError` right
  after the window was occluded / switched; retrying after ~350 ms succeeds.
- `.input { width: 100% }` is global; a compact custom control that reuses the
  `input` class (such as the task state `select`) must override `width: auto`
  and `max-width`, or it stretches its flex row and pushes siblings off-screen.
- The `no-desktop` grid overrides must come after `.workbench.is-tasks .dock`
  in `app.css`: same specificity (three classes) would otherwise let the
  two-column task rule win and leave the stage at rows 1–9.
- `EnumDesktopsW` in a PowerShell helper must use a Unicode-delegated
  callback (otherwise names come back truncated to their first character).

- `EnumDesktopWindows` on a freshly created desktop with **no windows yet**
  returns FALSE / ERROR_INVALID_HANDLE (6). After a GUI process is launched on
  it, the same call succeeds. `Desktop::windows()` therefore treats an empty
  result as zero windows.
- `PostMessage` mouse coordinates are interpreted by the target in **its own**
  DPI context. A DPI-unaware target sees client coordinates divided by the
  scale factor (125% → 60,40 arrives as 48,32). Both `vdmcp` and `vdmcp-target`
  are Per-Monitor-V2 DPI aware, so coordinates are physical pixels.
- Window handles on an inactive private desktop cannot be queried with
  `GetClassNameW` from another process / desktop (`ERROR_INVALID_WINDOW_HANDLE`,
  1400); from inside `vdmcp-mcp` (the process that created the desktop) the
  class name is returned normally. Class-based filters must run in-process.
- Windows 11 creates `IME` and `MSCTFIME UI` helper windows plus
  `UAC_InputIndicatorOverlayWnd` / `UAC Input Indicator` for a GUI thread that
  owns an Edit control; all are `WS_VISIBLE`, 50×50, untitled and carry the
  app's own pid, so only a class-name filter (not size / pid / visibility)
  removes them.
