# Alpha 21 — stability and security hardening (resource bounds, Electron, CI)

Version `26.0.0-alpha.21`, branch `v26.0`, license AGPLNC-3.0. No UI layout or
protocol change: Alpha 21 puts hard ceilings on the long-lived transports and
task model, makes the Electron sandbox mandatory, and adds monitor checks to CI.

## 0. Goal

Alpha 20 made the task console push-driven, which also made the cost of an
unbounded input visible: an SSE client that stops reading, a harness session
that never closes tasks, a malformed stdio line, or a huge HTTP response could
grow buffers or state without limit. Alpha 21 closes those gaps in four layers:

1. **Rust transport (`vdmcp-http`)**: bounded SSE queues and a session cap.
2. **Rust harness (`vdmcp-harness`)**: bounded tasks, plan size, goal length and
   per-task step history.
3. **Electron shell + Node clients**: exact top-level frame checks, mandatory
   Chromium sandbox, no webviews/popups/permissions, bounded stdio/HTTP/SSE
   input and a bounded history store.
4. **CI**: read-only token permissions, non-persisted checkout credentials,
   job timeouts, concurrency cancellation, and `npm ci && npm test && npm run
   build` on both Linux and Windows.

## 1. Implementation

### 1.1 `crates/vdmcp-http/src/lib.rs`

- `MAX_SESSIONS = 64`: `initialize` checks the session table under the lock
  before inserting. At the cap it returns HTTP 429
  `too many sessions (max 64); close unused sessions with DELETE /mcp first`.
  `reason(429)` is `Too Many Requests`; `DELETE /mcp` frees a slot for reuse.
- `MAX_SSE_QUEUE = 256`: `EventSink` now holds a `SyncSender<String>` created
  with `mpsc::sync_channel(MAX_SSE_QUEUE)`. `EventHub::send` uses `try_send`:
  - `Ok` → delivered;
  - `Full` → the newest event is dropped, the sink stays attached (the stream
    is not silently detached and reconnect logic keeps its session);
  - `Disconnected` → the sink is cleared.
  `send_json` / `send_notification` / `send_request` keep returning `bool`.
- New tests: `sse_queue_is_bounded_and_detaches_only_on_disconnect` and
  `session_limit_returns_429_and_delete_frees_a_slot`.

### 1.2 `crates/vdmcp-harness/src/lib.rs`

- `MAX_TASKS = 32`: `vd_task_start` checks open tasks before spawning the inner
  `vdmcp-mcp` child and returns a tool error (`task limit reached: ... close one
  with vd_task_close first`).
- `MAX_PLAN_STEPS = 256`: `vd_task_run` rejects a larger plan
  (`plan too large: N steps (max 256)`) before touching the task.
- `MAX_GOAL_CHARS = 200`: enforced on `vd_task_start` and `vd_task_rename`
  (`argument \`goal\` is too long (max 200 characters)`).
- `MAX_STEP_HISTORY = 100`: `Task` now carries `last_error: Option<String>`.
  `record()` computes the step index from cumulative `step_ok + step_failed`
  (not `history.len()`), pushes the new record, drains the oldest records when
  over 100, and updates `last_error` on failure. `TaskView` / `step_count` /
  `vd_task_close.steps` use the cumulative counters, so trimming history never
  makes progress counts go backwards.
- New tests: `task_limit_and_goal_length_are_bounded`,
  `plan_step_count_is_bounded`,
  `step_history_is_capped_but_counts_and_last_error_stay_cumulative`.

### 1.3 Electron hardening

- New pure module `monitor/electron/policy.cjs` (no Electron import, testable
  under `node --test`):
  - `isTrustedFrameUrl(frameUrl, { devUrl, appUrl })`: in dev both URLs must
    be `http:`/`https:` and the frame origin must equal the dev origin (no
    `startsWith` prefix bypass). In production both must be `file:` and the
    host + pathname must match the app's `index.html` exactly (query/hash
    ignored; `index.html.evil`, sibling paths and extra segments rejected).
  - `isTrustedSender(event, opts)`: requires `event.sender.mainFrame` and
    `event.senderFrame === event.sender.mainFrame` (sub-frames / iframes are
    rejected), then applies `isTrustedFrameUrl`.
- `monitor/electron/main.cjs`:
  - `app.enableSandbox()` at startup; preload only uses `contextBridge` /
    `ipcRenderer`, which work in the sandbox.
  - `webPreferences` adds `nodeIntegrationInSubFrames: false`,
    `allowRunningInsecureContent: false`, `webSecurity: true` (alongside
    `contextIsolation`, `sandbox`, `nodeIntegration: false`, `webviewTag:
    false`, `backgroundThrottling: false`).
  - `will-attach-webview` → `preventDefault()`; `will-navigate` and
    `will-redirect` share `guardNavigation` (only own URL allowed);
    `setWindowOpenHandler` always denies; the `shell` import and automatic
    `shell.openExternal` were removed.
  - The default session denies permission requests, permission checks and
    device permissions.
  - IPC sender check and navigation check both use `policy.cjs`.
- New `monitor/tests/policy.test.mjs` (3 cases: production exact index path;
  dev exact origin + prefix bypass rejected; IPC top-frame acceptance / child
  frame rejection).

### 1.4 Node clients and history store bounds

- `monitor/electron/mcp-client.cjs`: exported `MAX_STDIO_LINE_BYTES = 16 MiB`.
  A stdio line (or unterminated remainder) over the cap clears the buffer,
  rejects all pending calls with an error mentioning the limit and that the
  child was terminated, and kills the child (`child` / `serverInfo` cleared).
  `child.on("exit")` now ignores exits from a previous child (`this.child !==
  child`) so a stale exit cannot fail a new session's pending calls.
- `monitor/electron/harness-http.cjs`: exported `MAX_HTTP_RESPONSE_BYTES = 16
  MiB`, `MAX_SSE_BUFFER_BYTES = 4 MiB`; internal
  `MAX_STARTUP_LINE_BYTES = 64 KiB` (oversized startup stderr tail is trimmed
  to the last 4 KiB). `_rpc` counts response bytes and on overflow destroys
  the request/response, clears the pending call and rejects with
  `响应超过上限（... bytes）`; `end` ignores an already-oversized response.
  `_consumeSse` clears the frame buffer once it exceeds the 4 MiB cap.
- `monitor/electron/task-history.cjs`: exported `MAX_STORE_BYTES = 2 MiB`;
  `loadHistory` returns `[]` when the file's `stat.size` exceeds it.
- Tests: `fake-mcp.cjs` gained `vd_flood_line` (17 MiB without newline) and
  `mcp-client.test.mjs` verifies rejection, child termination and successful
  restart; `fake-harness-http.cjs` gained `fake_huge_response` (17 × 1 MiB
  chunks) and `harness-http.test.mjs` verifies rejection + same-session reuse
  and SSE buffer clearing (normal/partial buffer preserved); history test
  writes a valid JSON store one byte over the cap and verifies `[]` then a
  fresh record works. Node total: **42/42** (35 previous + 7 new).

### 1.5 CI (`.github/workflows/ci.yml`)

- Top-level `permissions: contents: read` and `concurrency` (`cancel-in-progress`
  only for pull requests).
- Linux job: `timeout-minutes: 30`, `persist-credentials: false`, existing
  `cargo test --workspace` + Windows-target `cargo check`, plus Node 22 setup,
  `npm ci` in `monitor/` with `ELECTRON_SKIP_BINARY_DOWNLOAD=1`, `npm test`,
  `npm run build`.
- Windows job: `timeout-minutes: 40`, `persist-credentials: false`, existing
  `cargo build --workspace` / `cargo test --workspace` / `vdmcpd doctor`, plus
  the same Node 22 `npm ci` / `npm test` / `npm run build`.
- YAML validated with Python `yaml.safe_load` (jobs `linux`, `windows`;
  permissions `contents: read`). **Not yet executed on hosted GitHub Actions**
  in this alpha; the same commands were run locally on both platforms.

### 1.6 Version

`26.0.0-alpha.21` in `Cargo.toml`, `Cargo.lock` (7 workspace entries),
`monitor/package.json`, `monitor/package-lock.json` (2 entries), and the default
`clientVersion` in `mcp-client.cjs` / `harness-http.cjs`.

## 2. Bug found during Windows verification — `--no-sandbox` + `enableSandbox`

First Windows dev smoke run exited with `3221225477` (`0xC0000005`, access
violation) before producing a screenshot or prelude output. A minimal probe
(`BrowserWindow` + `capturePage`) reproduced it only when **both**
`app.enableSandbox()` and the explicit `--no-sandbox` CLI flag were present;
either alone captured fine on Electron 45.8.2.

`monitor/scripts/smoke.mjs` had always passed `--no-sandbox` for headless Linux
and CI. Fix (commit `0b34874`): the smoke launcher adds `--no-sandbox` only on
Linux; Windows dev and packaged smoke now run with the Chromium sandbox enabled
(and never pass `--no-sandbox`). All later Windows runs succeeded with the fix.
Linux behaviour is unchanged.

## 3. Tests and verification

### 3.1 Unit / build

| Check | Linux VM | Windows 11 |
|---|---|---|
| `npm test` | **42/42** | **42/42** |
| `npm run build` | clean | clean |
| `cargo test --workspace` | **56** passed | **44** passed |
| `cargo build --workspace --release` | clean | clean |
| `vdmcp-harness --version` | `26.0.0-alpha.21` | `26.0.0-alpha.21` |

Linux Rust breakdown: core 7, harness lib 12, harness `parallel_tasks` 11,
vdmcp-http 10, vdmcp-mcp 10, vdmcp-uia 6 = 56. Windows shows 44 because
`crates/vdmcp-harness/tests/parallel_tasks.rs` is `#![cfg(unix)]` (11 tests) and
one `vdmcp-mcp` test is `#[cfg(not(windows))]` (1 test); the remaining counts
are core 7, harness 12, http 10, mcp 9, uia 6 = 44.

New / changed Rust coverage:

- http 10 (8 before + 2): bounded SSE queue drop-latest / detach-on-disconnect;
  64-session cap → 429, DELETE frees a slot.
- harness lib 12 (9 before + 3): task limit + goal length (start + rename),
  plan step cap, step history trimming with cumulative counters and
  `last_error`.

### 3.2 Linux VM smoke (Electron 45.8.2, xvfb 1440×900)

- Dev main (no prelude) and SSE connect in light/dark:
  `linux-dev-main-light.*`, `linux-dev-connect-light.*`,
  `linux-dev-connect-dark.*` — all exit 0; connect snapshots show
  `version: 26.0.0-alpha.21`, `sse_state: connected`, `sse_events: 2`,
  `reconcile_count: 1`, `max_running: 4`. The no-prelude main captures report
  `theme: dark` (headless Linux nativeTheme default), so the legacy `-light`
  filename only reflects the default `--mode light` CLI argument.
- Packaged `monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox`:
  `linux-packaged-main-light.*`, `linux-packaged-connect-light.*`,
  `linux-packaged-connect-dark.*` — same checks and snapshot version
  `26.0.0-alpha.21`.
- `npm run dist:linux` (`linux-dist.log`): AppImage
  `VirtualDesktopMCP-26.0.0-alpha.21-linux-x86_64.AppImage` **127,392,969 B**
  (SHA-256 `ac056db38aa2f9dc7d509f56654294245bf2f72febe4e7aa8895338525a456d9`);
  `linux-unpacked` 74 files, `du -sb` **291,291,931 B** (file-size sum
  291,275,547 B; bundled `vdmcp-harness` 889,056 B, `vdmcp-mcp` 2,228,584 B).

### 3.3 Windows 11 real machine

All runs used an isolated `%TEMP%` history store, separate export dir,
`VDMCP_MONITOR_WINDOW_SIZE=1440x900`, `VDMCP_MONITOR_DISABLE_GPU=1`, and the
absolute target `D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe`.

- Dev SSE `prelude-sse-e2e.js --mode verify` / `verify-dark`: `ok:true`,
  `before_run {events:1, reconcile:1}` → mid `{running:true, executed:1, total:3,
  sse_events:3, reconcile:1}` → final `{last_run:{3,3,ok}, sse_events:6,
  reconcile:1, history_count:1, delta:5}`, two caps 3 → 4 push events to 7 → 8
  with `reconcile_count` still 1. State snapshots: `version:
  26.0.0-alpha.21`, theme light/dark, `sse_state: connected`, `sse_events: 8`,
  `reconcile_count: 1`, `max_running: 4`, `history_count: 1`.
- Packaged `monitor\release\win-unpacked\VirtualDesktopMCP.exe` (no
  `--no-sandbox`): `verify` and `verify-dark` both exit 0 / `ok:true` with the
  same counters and snapshot version.
- Nine existing preludes re-run on the dev build (light, 1440×900), all exit 0 /
  `ok:true`: main, palette, task, tasks-parallel, tasks-polish
  (`VDMCP_HARNESS_MAX_RUNNING=2`), task-branches, state-cap
  (`VDMCP_HARNESS_MAX_RUNNING=1`), live, attach.
- `npm run dist:win` (`win-dist.log`, electron-builder 26.18.0, unsigned NSIS):
  setup `VirtualDesktopMCP-26.0.0-alpha.21-win-x64-setup.exe` **122,525,140 B**;
  `win-unpacked` 76 files / **378,684,539 B**. Silent install/uninstall is the
  Alpha 22 release-finish item and was not repeated here.

## 4. Packaging summary

| Artifact | Size |
|---|---|
| Windows setup `VirtualDesktopMCP-26.0.0-alpha.21-win-x64-setup.exe` | 122,525,140 B |
| `win-unpacked/` | 76 files / 378,684,539 B |
| Linux AppImage `VirtualDesktopMCP-26.0.0-alpha.21-linux-x86_64.AppImage` | 127,392,969 B |
| `linux-unpacked/` | 74 files / `du -sb` 291,291,931 B (file-size sum 291,275,547 B) |

## 5. Limits and follow-ups

- CI YAML has been validated and its commands run locally, but the workflow has
  not yet been observed on GitHub-hosted runners.
- `cargo fmt --check` is not in CI because the existing tree is not rustfmt-clean
  (pre-existing baselines, unrelated files).
- On Windows, an explicit `--no-sandbox` flag combined with
  `app.enableSandbox()` crashes Electron 45 before window creation; this is a
  Chromium/Electron behaviour, not an app-level callback. Smoke no longer passes
  the flag on Windows; packaged/user launches never did.
- The SSE queue drops the newest event when full. Clients recover through the
  existing reconnect/reconcile path and are not detached on a full queue.
- Next planned release: Alpha 22 release finish (silent-install smoke, Windows
  Authenticode, final release notes), then macOS.
