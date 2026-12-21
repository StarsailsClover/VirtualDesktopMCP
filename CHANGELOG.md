# Changelog

<!-- GitHub@StarsailsClover -->

## v26.0 Alpha 5 — 2026-12-21

- New `monitor/` sub-project: an Electron 45 desktop monitor in the
  PrimaFrame Quantum on Electron shell style (main → preload → renderer),
  React 19.3 + TypeScript 5.9 + Vite 8.4 + Lucide icons, laid out on the Sails
  design tokens (serif display / sans body, concentric radii, warm paper light
  theme + graphite dark theme, accent only for presence and focus,
  `prefers-reduced-motion`, tabular numerals, 12 × 24 grid).
- `monitor/electron/main.cjs`: single window (1440×900, min 1120×720),
  `contextIsolation + sandbox − nodeIntegration − webviewTag`, popups denied,
  navigation locked to the app URL, every permission request denied; one
  validated IPC channel `vdmcp:call` mapping a whitelist of 12 ops
  (`status/list/open/windows/launch/screenshot/scan/find/act/input/close/
  closeDesktop`) onto the `vd_*` tools.
- `monitor/electron/mcp-client.cjs`: dependency-free NDJSON JSON-RPC 2.0 stdio
  client — lazy spawn (server lookup `$VDMCP_MCP_SERVER` → `target/release` →
  `target/debug`), handshake once (`2025-06-18`), per-call timeouts, tool
  result normalisation (JSON text block → `data`, image block → PNG data URL,
  `isError` → thrown tool error), crash-safe pending rejection and clean
  restart, handshake-failure child cleanup.
- `monitor/electron/preload.cjs`: frozen `window.vdmcp = { call, env }` bridge.
- Renderer (`monitor/src/`): desktop rail (create/close, window & process
  counts), window stage (tabs, capture preview with size/colour/time badge,
  re-capture, UIA control dock with state dots, activity log), inspector
  (find → score card → invoke / set value, raw click / text / key, launch exe
  + args), light/dark toggle with persistence, empty/error/unsupported states.
- Tests: `monitor/tests/mcp-client.test.mjs` — 13 `node:test` cases against
  `tests/fixtures/fake-mcp.cjs` (handshake with noise lines, framing, image
  blocks, isError, JSON-RPC error, timeout, crash + restart, spawn failure,
  stop). Pass on Linux and Windows.
- Smoke: `monitor/scripts/smoke.mjs` headless Electron capture, optional
  renderer-side prelude (`scripts/prelude-e2e.js`) driving the real UI via
  `[data-action]` DOM clicks; main closes desktops created by the run so no
  target process survives.
- Evidence (`docs/evidence/alpha5/`): `monitor-smoke.png` (Linux VM, stub
  backend, empty state + unsupported banner), `live-light.png` /
  `live-dark.png` (Windows 11 real machine: create desktop → launch
  `vdmcp-target.exe` → capture 480×320 → scan 4 controls → find `Increment`
  score 100 → invoke → `Count: 1`, `invoke · 界面已变化`; dark run also shows
  the 6-row activity log). No `vdmcp*` / `electron*` process left afterwards.
- Workspace version bumped to `26.0.0-alpha.5`; `monitor/package.json` is
  `26.0.0-alpha.5`.

## v26.0 Alpha 4 — 2026-12-21

- New crate `vdmcp-harness` (lib + binary `vdmcp-harness`): a built-in task
  harness that is an MCP server of its own and an MCP client of `vdmcp-mcp`.
  Over stdio it spawns `vdmcp-mcp` (default: sibling binary, or
  `$VDMCP_MCP_SERVER`, or `--server <path>`), performs the MCP handshake once
  and executes every task step by calling `vdmcp-mcp` tools as JSON-RPC.
- 6 tools: `vd_task_start` (open a private desktop for a task, optional
  `goal` / `desktop` / `out_dir`), `vd_task_step` (one step), `vd_task_run`
  (declarative plan, stops at the first failed step unless
  `continue_on_error`), `vd_task_status` (per-task counters + history, or all
  tasks), `vd_task_screenshot` (PNG image block + metadata, saved to `out_dir`),
  `vd_task_close` (`vd_close_desktop`, forget the task).
- Step language (`{"op": ...}`): `open`, `launch`, `windows`, `scan`, `find`,
  `act`, `input`, `screenshot`, `sleep`, `expect`, `close`, `close_desktop`.
  Each task tracks its desktop, pid and current window; `launch` fills
  pid/window from `vd_launch`, `close` clears them.
- `expect` assertions: `text` (a control name or value contains the text),
  `toggle` (control `name` has `toggle_state` == `state`), `value` (control
  `automation_id` value equals), `log` (file contains), `last` (dotted path
  into the previous step's result, `equals` / `contains`), `file_exists`.
  Failed steps come back as `isError: true` with the JSON observation.
- Large inner results are trimmed before they return (`controls` →
  `controls_count`, `candidates` → top 3 + `candidates_count`).
- `vdmcpd`: `desktop harness-smoke --harness vdmcp-harness.exe --target
  vdmcp-target.exe --out smoke-out` drives the harness with a 17-step plan
  (find → invoke Increment → expect Count: 1 → toggle Enable me → set_value
  101 "from harness" → raw click/text/key → log assertions) and writes
  `harness-report.json` + `harness-screenshot.png`.
- Verified on Windows 11: `harness-smoke` 12/12 checks pass (evidence in
  `docs/evidence/alpha4/`); `mcp-smoke`, `uia-smoke`, `desktop smoke`
  regressions pass; 22 workspace unit tests pass.
- Workspace version 26.0.0-alpha.4.

## v26.0 Alpha 3 — 2026-12-21

- New crate `vdmcp-mcp` (binary `vdmcp-mcp`): stdio MCP server
  (newline-delimited JSON-RPC 2.0; `initialize`, `ping`, `tools/list`,
  `tools/call`; notifications ignored; `-32700` / `-32601` / `-32602`).
  12 tools: `vd_status`, `vd_open`, `vd_list`, `vd_windows`, `vd_launch`,
  `vd_screenshot` (PNG image block + metadata), `vd_scan`, `vd_find`, `vd_act`
  (match → stability probe → invoke / set_value → rescan + signature compare),
  `vd_input` (click / move / text / key / release_key), `vd_close`,
  `vd_close_desktop`. Window handles are accepted only for windows on managed
  virtual desktops. Tool failures are `isError: true` text blocks.
- `vdmcp-uia`: `Control.toggle_state` (`off` / `on` / `indeterminate`) is read
  from TogglePattern and included in the window signature, so check-box
  changes are visible to `vd_act`'s after-check.
- `vdmcp-mcp` declares per-monitor-v2 DPI awareness at startup. Measured on
  Windows 11 at 125%: a DPI-unaware process had posted input coordinates
  scaled by the system (client (60,40) arrived as (75,50) at the DPI-aware
  target); PMv2 fixes it (same as `vdmcp.exe`).
- `vdmcpd`: `desktop mcp-smoke` spawns `vdmcp-mcp`, drives a full session with a
  minimal JSON-RPC client and writes `mcp-report.json` + `mcp-screenshot.png`.
- Verified on Windows 11: `mcp-smoke` 18/18 checks pass (evidence in
  `docs/evidence/alpha3/`); `uia-smoke` and `desktop smoke` regressions pass.
- Workspace version 26.0.0-alpha.3; `vdmcp-core` stub gains `release_key`.

## v26.0 Alpha 2 — 2026-12-21

- New crate `vdmcp-uia` (Rust-native `IUIAutomation`, no PowerShell):
  - scan descendants from a window handle, clip to the client rect, record
    type / automation id / class / native hwnd / capabilities (invokable,
    toggleable, selectionItem, legacyDefault) / Edit value;
  - pure matching rules ported from PrimaPoint: normalise text, build
    candidates (polite prefixes, step words, location phrases, verbs,
    indicators, suffixes), score 100 / 82+n / 68+n, decisive hit = top score
    ≥ 82 and ≥ 6 ahead of the runner-up; WinForms `Pane` → Button/Edit/List/
    ComboBox/Text mapping; automation id is matched like a name;
  - stability probe (two scans `settle_ms` apart, ≤ 160 px then ≤ 90 px,
    stable when the centre moves ≤ 4 px);
  - semantic invoke: InvokePattern → TogglePattern → SelectionItemPattern →
    LegacyIAccessible DoDefaultAction → PostMessage click fallback;
  - ValuePattern get/set and window signature (hash of control signatures).
  - No `FromPoint` / `WindowFromPoint` (active-desktop semantics).
- `vdmcp-target` gains native child controls: Button "Increment", CheckBox
  "Enable me", Static "Count: N" and an Edit (control id 101).
- `vdmcp desktop uia-smoke`: end-to-end UIA self test, JSON report, non-zero
  exit on failure. Verified on Windows 11 (18 checks pass, evidence in
  `docs/evidence/alpha2/`).

## v26.0 Alpha 1 — 2026-12-21

- Workspace `VirtualDesktopMCP` (AGPLNC-3.0): `vdmcp-core`, `vdmcpd` (`vdmcp`), `vdmcp-target`.
- `vdmcp-core`: create / verify / close a private desktop object; launch a program with `lpDesktop = WinSta0\<name>`; enumerate its top-level windows; capture a window with `PrintWindow(PW_RENDERFULLCONTENT)` → RGBA → PNG; post client-area mouse / character / key messages with `PostMessageW`; terminate launched processes; enumerate desktops in the window station; leak-check against the user's desktop.
- `vdmcp`: `doctor`, `desktop list`, `desktop smoke` (end-to-end self test with JSON report).
- `vdmcp-target`: probe window for the smoke test.
- Non-Windows builds compile with an `Unsupported` stub.
