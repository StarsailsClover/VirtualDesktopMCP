# Alpha 20 — monitor consumes harness SSE (push-first task console)

Version `26.0.0-alpha.20`, branch `v26.0`, license AGPLNC-3.0. No Rust
protocol or UI layout change: the monitor reuses the Alpha 18 streamable HTTP
transport and `GET /mcp` SSE notifications (`notifications/vdmcp/task` and
`notifications/vdmcp/cap`) and replaces its 300 ms task polling as the primary
update path.

## 0. Goal

Alpha 13–19 kept the task console fresh by calling `vd_task_status {}` every
300 ms while a background plan ran. That worked, but it is polling a push-ready
server: every open monitor generated steady RPC traffic, progress could lag a
poll interval behind the worker, and link loss was invisible. Alpha 20 makes
the monitor a push consumer:

1. `vdmcp-harness` runs over Streamable HTTP on an ephemeral loopback port
   with a per-launch bearer token.
2. Main holds one long-lived SSE stream per session and forwards sanitised
   `task` / `cap` / `link` events to the renderer.
3. `TaskPanel` merges pushes into its list / cap / history directly, with a
   low-frequency reconciliation while running and the old fast poll only as a
   disconnected fallback.

## 1. Server contract used (verified in Rust, unchanged)

- `vdmcp-harness --http 127.0.0.1:0` prints
  `vdmcp-harness <ver> — Streamable HTTP listening on http://127.0.0.1:<port>/mcp ...`
  to stderr. `VDMCP_HARNESS_HTTP_TOKEN` enables optional Bearer auth.
- `POST /mcp`: `initialize` → `200` JSON + `Mcp-Session-Id`;
  `notifications/initialized` → `202`; `tools/call` → `200` JSON; errors are
  `{error:{code,message}}`. Subsequent POSTs need the session header. Every
  server response carries `Connection: close`.
- `GET /mcp` with `Accept: text/event-stream` + session header opens the one
  stream per session (missing Accept → 406, no session → 400, unknown → 404,
  second concurrent GET → 409). Frames are `event: message\ndata: {...}\n\n`
  with `: connected` / `: keep-alive` comments. There is no replay / no
  `Last-Event-ID`; `DELETE /mcp` closes the session and the stream. Stream
  lifetime spans multiple plans on the same session.
- Notifications: `notifications/vdmcp/task` with
  `{event, task_id, task, step?}` (`started / running / progress / finished /
  renamed / closed`; `closed` has only `event` + `task_id`; `progress.step` is
  `{index, op, ok, error, ms}`; `finished.task.last_run` carries
  `ok/cancelled/executed/total/ms/failed_step.error`) and
  `notifications/vdmcp/cap` with `{max_running, running_count}`.

## 2. Implementation

### 2.1 `monitor/electron/harness-http.cjs` — `HarnessHttpClient`

- Constructor `(command, args=[], options={})` with `clientName`,
  `clientVersion` (default `26.0.0-alpha.20`), `timeoutMs` (60 s),
  `startupTimeoutMs` (20 s), `expectedServer` (`vdmcp-harness`), `label`,
  `env` (extra child env), `token` (defaults to 24 random bytes hex),
  `onNotification(method, params)`, `onState(state)`.
- Spawns `args + ["--http", "127.0.0.1:0"]` with `stdio: ["ignore","pipe","pipe"]`,
  `windowsHide: true`, env = `process.env` + extra env +
  `VDMCP_HARNESS_HTTP_TOKEN`. Parses `READY_RE` from stderr; accepts only
  `http:` loopback URLs (`127.0.0.1` / `localhost` / `[::1]`), strips a
  trailing slash.
- `ensure()` serialises startup through `startPromise`: already ready returns
  `serverInfo`; process alive but session lost re-handshakes on the same
  child; otherwise spawns. `_start()` wraps both the ready wait and
  `ensureHandshake()` in one try/catch that kills the child, clears runtime
  fields and fails pending calls — no half-initialised harness leaks.
- `ensureHandshake()` sets `connecting`, runs `initialize` (protocol
  `2025-06-18`, checks `serverInfo.name === expectedServer`, stores
  `Mcp-Session-Id`), sends `notifications/initialized`, sets `sseWanted` and
  opens the stream (schedules a retry if the first open fails).
- `callTool(name, args, timeoutMs)` → `ensure` → `tools/call` →
  `normalizeToolResult` (shared with `mcp-client.cjs`). JSON-RPC error
  messages: `tools/call 失败（<code>）：<message>`; tool `isError` replies are
  normalised to a thrown error with `toolError: true`.
- SSE: `_openSseOnce()` uses `Accept: text/event-stream`,
  `Cache-Control: no-cache`, Bearer + session headers. `200` stores
  `sseReq/sseRes`, resets backoff to 100 ms and emits `connected`. Non-200:
  `400`/`404` mean the session is gone → `down`, clear session/serverInfo;
  `409` or other status → `reconnecting` + retry. Body chunks are split on
  blank lines (`\r?\n\r?\n`), `event:`/multiple `data:` lines are parsed, and
  only JSON-RPC notifications (`method` string, no `id`) are dispatched.
- Unexpected stream end/error keeps the process and session: emits
  `reconnecting`, retries after 100 ms → 2 s exponential backoff
  (`unref` timer), so in-flight tasks survive. Child exit clears child,
  baseUrl, sessionId, serverInfo, SSE state and rejects all pending calls with
  the exit reason; the next call restarts.
- `stop()` sets `closed`, clears SSE/retry timers, rejects pending calls with
  `已停止`, kills the child, emits `down`. A later `callTool` restarts cleanly.

### 2.2 Main / preload / types

- `main.cjs` `getHarness()` now creates `HarnessHttpClient(harnessPath, args, {
  expectedServer: "vdmcp-harness", label: "vdmcp-harness",
  clientVersion: app.getVersion(), onNotification, onState })`. `args` still
  pins `--server <vdmcp-mcp path>` when resolved. `client` (the monitor's own
  `vdmcp-mcp`) remains `McpStdioClient`.
- `sendHarnessEvent(payload)` sends only when `mainWindow` is alive.
  `onNotification` whitelists:
  `{kind:"task", event, task_id, task?, step?}` (strings checked; objects
  passed only if object) and `{kind:"cap", max_running, running_count}`
  (coerced to numbers, `|| 0`); `onState` sends `{kind:"link", state}`.
- `preload.cjs` adds a frozen `harness` group:
  `subscribe(listener)` registers one `ipcRenderer.on("vdmcp:harness:event")`
  and returns an unsubscribe closure; `state()` invokes
  `vdmcp:harness:state`.
- `main.cjs` registers trusted IPC `vdmcp:harness:state` returning
  `harness ? harness.sseState : "unknown"`.
- `types.ts` adds `HarnessLinkState`, `HarnessTaskEvent`, `HarnessCapEvent`,
  `HarnessLinkEvent`, `HarnessEvent` and the two `harness` bridge methods.
  Smoke snapshot fields are on `TaskSnapshot`: `sse_state`, `sse_events`,
  `reconcile_count`.

### 2.3 `TaskPanel.tsx` — push-first state machine

- **Subscription / late-mount seed**: subscribe in a mount effect declared
  before the hydrate effect; then call `bus.state()` once. If the local
  `sseStateRef` is still `unknown` and the returned state is `connected`,
  `connecting` or `reconnecting`, feed it through the same `link` handler.
  This is the fix for the race found in the first Linux smoke (see §3).
- **Link**: persist state in `sseStateRef` + React state; on transition to
  `connected` from any non-connected state, call `reconcileOnce()` once.
- **Task pushes**: increment `sse_events`; `closed` (not in
  `closingIdsRef`) removes the row, clears selection/run state for the selected
  task and refreshes; `finished` deletes `prevRunning`, merges the row and
  calls `settleFinished(row)`; other events merge by `task_id` keeping local
  `history` (`mergeTaskRow`); `started` selects the task if nothing is
  selected. `handleClose` records the id in `closingIdsRef` and removes it in
  `.finally`, so the server's own `closed` push cannot race the local close.
- **Settlement dedupe**: `settleFinished(f)` computes a signature
  `ms|ok|cancelled|executed/total|failed_error` in `settledRunsRef`. A second
  call for the same signature returns immediately; if the detail reply has no
  `last_run` (e.g. task closed mid-flight) the signature is dropped. Both the
  SSE `finished` path and reconciliation use it, so history and logs are
  written once.
- **`cap` push**: updates `maxRunning` immediately (no `刷新状态` needed).
- **Run submit race**: `handleRun` clears the task's settled signature; when
  the `vd_task_run` reply returns it keeps `max(executed, local executed)` and
  preserves `current_op` already advanced by SSE.
- **Reconciliation**: `reconcileOnce()` calls `status {}`, increments
  `reconcile_count`, updates `maxRunning`, merges rows preserving history,
  converts tasks previously seen running that are now idle through
  `settleFinished`. `refresh()` also records running tasks in `prevRunning`.
- **Polling effect** (`[anyRunning, sseState]`):
  - connected + any running → 5 s timer for reconciliation;
  - connected + idle → no timer;
  - disconnected (`reconnecting` / `down` etc.) → 300 ms while running, 1.5 s
    idle;
  - `unknown` + idle → no timer (before the first link event).

### 2.4 Version

`Cargo.toml`, `Cargo.lock` (7 workspace package entries), `monitor/package.json`,
`monitor/package-lock.json` (2 entries), `monitor/electron/mcp-client.cjs`
default `clientVersion`, and `harness-http.cjs` default client version are
`26.0.0-alpha.20`.

## 3. Bug found during verification — lost link events on late mount

First Linux smoke (`connect`) timed out waiting for `sse_state === "connected"`;
the snapshot stayed `sse_state: "unknown"`, `sse_events: 0`,
`reconcile_count: 0` even though `vd_task_status` returned `ok:true`.

Root cause confirmed with temporary main/preload probes (removed afterwards):
main emitted `link: connecting` then `link: connected` during the mount-time
`status` call, while the preload `subscribe registered` logs arrived after
those events. The task panel is mounted on the 任务 tab click; the IPC status
call starts the harness handshake synchronously from the effect, but the
contextBridge subscription from the isolated world lands slightly later. Link
events are not replayed, so the renderer never learned the stream was up.

Fix: trusted `vdmcp:harness:state` IPC + `harness.state()`; the mount effect
subscribes first and seeds the current link state only while local state is
still `unknown` (live events always win). Re-run: baseline `connected`,
`reconcile_count: 1`, two cap pushes raise `sse_events` 0 → 1 → 2 with
`reconcile_count` unchanged on both Linux and Windows (dev + packaged).

## 4. Tests and verification

### 4.1 Unit / build

| Check | Result |
|---|---|
| Linux `npm test` | **35/35** (28 previous + 7 new `harness-http.test.mjs`) |
| Windows `npm test` | **35/35** |
| `npm run build` | clean both; version `vdmcp-monitor@26.0.0-alpha.20` |
| `cargo test --workspace` (VM) | **51** green across all crates (no Rust changes) |
| `cargo build --workspace --release` | clean VM + Windows; `vdmcp-harness 26.0.0-alpha.20` |

`harness-http.test.mjs` cases:
1. `isLoopbackUrl` accepts only `http:` loopback origins; ready regex matches.
2. Handshake opens session + SSE; `fake_echo` calls share one session
   (`calls=1`, `calls=2`); `fake_notify` task/cap notifications reach
   `onNotification`; JSON-RPC error message and tool `isError` reject.
3. `fake_drop_sse` → state includes `reconnecting` then a second `connected`,
   same `Mcp-Session-Id`, further notifications/calls work.
4. Wrong `FAKE_HARNESS_NAME` → rejects `/意外的内部 MCP 服务器/`, child killed.
5. `fake_die` → pending call rejects, `running=false`, `serverInfo/sessionId`
   null, `down`; next call spawns a new pid + session, SSE reconnects.
6. `stop()` rejects pending call with `/已停止/`, `running=false`,
   `state=down`, then next call restarts cleanly.
7. Binary that never prints the ready line → startup timeout rejects within
   the test budget and leaves no child running.

Fixtures: `monitor/tests/fixtures/fake-harness-http.cjs` (Bearer check, session
ids with pid tag, ready line, SSE, 409/404/406 behaviour, `fake_echo`,
`fake_notify`, `fake_drop_sse`, `fake_hang`, `fake_die`, `fake_error`) and
`fake-harness-hang.cjs` (never-ready child for timeout cleanup).

### 4.2 `prelude-sse-e2e.js`

- `verify` / `verify-dark` (Windows real machine, `opts.target` required):
  open task tab → wait `sse_state === connected` + first reconcile → create
  task with `launch + sleep 1400 + scan` → click run → wait until
  `executed >= 1 && running === true` and assert `reconcile_count` unchanged
  and `sse_events` grew → wait for `running=false`, `last_run={executed:3,
  total:3,ok:true}`, history row 「完成 3/3」 and live row, assert
  `reconcile_count` still unchanged and `delta_sse_events >= 4` → direct
  `window.vdmcp.task("setmax", {max_running:3})` / back to 4 and assert
  `max_running` follows via `cap` pushes with `reconcile_count` unchanged.
- `connect` / `connect-dark` (Linux / packaged, no target): same link wait +
  first reconcile then two `cap` pushes with `reconcile_count` unchanged.

Measured Windows dev + packaged (light and dark identical):
`baseline {connected, 0 events, reconcile 1}`;
`before_run {events 1, reconcile 1}`;
`mid {running true, executed 1, total 3, sse_events 3, reconcile 1}`;
`after_run {running false, last_run {3,3,ok}, sse_events 6, reconcile 1,
history_count 1, delta 5}`; cap 3 → events 7, cap 4 → events 8, reconcile 1.

### 4.3 Platform results

- **Linux VM (dev)**: `linux-dev-connect-light.*` / `linux-dev-connect-dark.*`
  `ok:true`; connect baseline events 0 reconcile 1 → caps events 1 → 2,
  final `connected`, `max_running 4`, reconcile 1.
- **Linux VM (packaged `linux-unpacked`)**: `linux-packaged-sse-light.*` /
  `linux-packaged-sse-dark.*` `ok:true`, same numbers, snapshot
  `version: 26.0.0-alpha.20`.
- **Windows 11 dev**: `win-sse-verify-light.*` / `win-sse-verify-dark.*`
  `ok:true` with the numbers above (two independent processes, separate
  `%TEMP%` history stores).
- **Windows 11 packaged `win-unpacked`**:
  `win-packaged-sse-verify.*` `ok:true`, state snapshot `version:
  26.0.0-alpha.20`, `sse_state: connected`, `sse_events: 8`, `reconcile_count:
  1`, `history_count: 1`.
- **Regression (Windows dev, light, 1440×900)**: all nine older preludes
  exit 0 / `ok:true` (`prelude-e2e`, `prelude-palette-e2e`,
  `prelude-task-e2e`, `prelude-tasks-parallel-e2e`,
  `prelude-tasks-polish-e2e` with `VDMCP_HARNESS_MAX_RUNNING=2`,
  `prelude-task-branches-e2e`, `prelude-state-cap-e2e` with
  `VDMCP_HARNESS_MAX_RUNNING=1`, `prelude-live-e2e`,
  `prelude-attach-e2e`); summary in `win-regression-summary.json`.

## 5. Packaging

| Artifact | Size |
|---|---|
| Windows setup `VirtualDesktopMCP-26.0.0-alpha.20-win-x64-setup.exe` | 122,522,809 B |
| `win-unpacked/` | 76 files / 378,678,705 B |
| Linux AppImage `VirtualDesktopMCP-26.0.0-alpha.20-linux-x86_64.AppImage` | 127,388,891 B |
| `linux-unpacked/` | 74 files / `du -sb` 291,287,145 B (file-size sum 291,270,761 B; bundled harness 892,240 B, mcp 2,226,304 B) |

Windows installer is still unsigned. NSIS silent install/uninstall was not
repeated in Alpha 20 (installer configuration unchanged since Alpha 18, which
verified it); both unpacked packages were exercised with the SSE prelude.

## 6. Limits and follow-ups

- The harness SSE stream has no replay / `Last-Event-ID`. A dropped stream
  reconnects on the same session, and the renderer's first reconcile after
  `connected` closes the missed-event window; if the harness process itself
  exits, its in-memory tasks are gone and the next call starts a fresh
  session (as before).
- Linux still cannot execute Windows desktop plans (backend returns
  `unsupported`), so Linux evidence covers the real HTTP/SSE transport, cap
  pushes and renderer subscription; full task-lifecycle push evidence is on
  Windows 11 dev + packaged builds.
- Next planned releases (Alpha 21 stability/security hardening, Alpha 22
  release finish/signing, then macOS) remain in `docs/ARCHITECTURE.md` Next
  layers.
