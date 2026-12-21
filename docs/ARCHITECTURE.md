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
  `vdmcp-mcp`. The inner server is spawned lazily on the first
  `vd_task_start` (path: `--server`, `$VDMCP_MCP_SERVER`, else sibling
  `vdmcp-mcp(.exe)`), the handshake runs once, and every step is a
  `tools/call` over newline-delimited JSON-RPC 2.0.
- A task owns one desktop (`vd_open`), tracks the `pid` and current `window`
  from its `launch` step, an optional `out_dir` for PNG screenshots, and a
  history of step records (`op`, `ok`, `error`, `result`, `ms`).
- Tools: `vd_task_start`, `vd_task_run` (declarative plan; stops at the first
  failure unless `continue_on_error`), `vd_task_step` (one step),
  `vd_task_status` (counters + recent history, or all tasks),
  `vd_task_screenshot` (PNG image block + metadata, saved when `out_dir` is
  set), `vd_task_close` (`vd_close_desktop` + forget the task).
- Step ops: `open`, `launch`, `windows`, `scan`, `find`, `act`, `input`,
  `screenshot`, `sleep`, `expect`, `close`, `close_desktop`. `expect` kinds:
  `text` (control name or value contains), `toggle` (`toggle_state`),
  `value` (`automation_id` → `value`), `log` (file contains), `last` (dotted
  path into the previous step's result, `equals` / `contains`), `file_exists`.
  Failed steps are `isError: true` tool results carrying the JSON observation.
- Bulky inner results are trimmed before returning: `controls` →
  `controls_count`, `candidates` → top 3 + `candidates_count`.
- `Harness::drop` best-effort closes open desktops and kills the inner server.
- Not yet done: running the harness process itself with
  `lpDesktop = WinSta0\<name>` and reconnecting to the control plane (its
  children would then inherit the private desktop); an LLM planner inside the
  harness — today the outer agent supplies the plan or individual steps.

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

## Next layers (not yet implemented)
- Alpha 6+: Streamable HTTP transport, multi-desktop, packaging
  (electron-builder, app icons), wiring `vd_task_*` (harness) into the
  monitor.

## Measured quirks (Windows 11 10.0.28020, 125% scaling)

- `EnumDesktopWindows` on a freshly created desktop with **no windows yet**
  returns FALSE / ERROR_INVALID_HANDLE (6). After a GUI process is launched on
  it, the same call succeeds. `Desktop::windows()` therefore treats an empty
  result as zero windows.
- `PostMessage` mouse coordinates are interpreted by the target in **its own**
  DPI context. A DPI-unaware target sees client coordinates divided by the
  scale factor (125% → 60,40 arrives as 48,32). Both `vdmcp` and `vdmcp-target`
  are Per-Monitor-V2 DPI aware, so coordinates are physical pixels.
