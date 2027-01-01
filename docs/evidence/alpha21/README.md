# Alpha 21 — stability and security hardening (evidence)

Version `26.0.0-alpha.21`, 2027-01-02, Linux VM + Windows 11 real machine.
Design record: `_devdocs/alpha21-hardening.md`.

All screenshots come from the real Electron monitor and are used as-is. Linux
cannot launch the Windows-only desktop target; Linux runs exercise the real
monitor shell, sandboxed renderer, HTTP/SSE transport, link state and `cap`
notifications (`connect` / `connect-dark` in `prelude-sse-e2e.js`). Windows dev
and packaged runs exercise the full background task lifecycle (`launch + sleep
1400 + scan`) through SSE (`verify` / `verify-dark`).

## Linux VM (Electron 45.8.2, xvfb 1440×900, light/dark)

- `linux-dev-main-light.{png,json,log}` — dev build, no prelude, main shell.
  Snapshot `version: 26.0.0-alpha.21`; theme reports `dark` because the headless
  Linux VM's nativeTheme defaults to dark (the `-light` suffix only reflects the
  smoke CLI's default `--mode light` argument). No SSE panel mounted (`unknown`).
- `linux-dev-connect-light.{png,json,log}` — dev build, `connect`: baseline
  `sse_state: connected`, `sse_events: 0`, `reconcile_count: 1`; two direct
  `vd_task_set_max_running` calls (3, back to 4) arrive as `cap` pushes →
  `sse_events: 2`, `max_running: 4`, `reconcile_count` unchanged at 1.
- `linux-dev-connect-dark.{png,json,log}` — same in dark theme.
- `linux-packaged-main-light.{png,json,log}` — packaged
  `release/linux-unpacked/virtualdesktopmcp --no-sandbox`, main shell, snapshot
  `version: 26.0.0-alpha.21` (theme `dark` for the same reason as above).
- `linux-packaged-connect-light.{png,json,log}` — packaged, same connect checks,
  snapshot `version: 26.0.0-alpha.21`, `sse_events: 2`, `reconcile_count: 1`,
  `max_running: 4`.
- `linux-packaged-connect-dark.{png,json,log}` — same in dark theme.
- `linux-dist.log` — `npm run dist:linux` output. AppImage
  `VirtualDesktopMCP-26.0.0-alpha.21-linux-x86_64.AppImage` **127,392,969 B**
  (SHA-256 `ac056db38aa2f9dc7d509f56654294245bf2f72febe4e7aa8895338525a456d9`);
  `linux-unpacked` 74 files, `du -sb` **291,291,931 B** (file-size sum
  291,275,547 B; bundled `vdmcp-harness` 889,056 B, `vdmcp-mcp` 2,228,584 B).
- `linux-cargo-test.log`, `linux-build.log`, `linux-npm-test.log`,
  `linux-monitor-build.log` — `cargo test --workspace` **56 passed**,
  `cargo build --workspace --release` clean (`vdmcp-harness 26.0.0-alpha.21`),
  `npm test` **42/42**, `npm run build` clean.

## Windows 11 real machine (real private desktops)

All runs used the absolute target
`D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe`,
an isolated `%TEMP%` history store per run, an isolated export directory and
`VDMCP_MONITOR_WINDOW_SIZE=1440x900`. After the sandbox fix, **no run passed
`--no-sandbox`**: `app.enableSandbox()` is mandatory in `main.cjs`, and on
Windows Electron 45 an explicit `--no-sandbox` together with
`app.enableSandbox()` crashes with `0xC0000005` before window creation.

- `win-sse-verify.{png,json,log}` — Windows dev build, `prelude-sse-e2e.js
  --mode verify` (light): real `launch + sleep 1400 + scan` task on its private
  desktop. `before_run {events:1, reconcile:1}` → mid-run (running, 1/3)
  `{sse_events:3, reconcile_count:1}` → final `{running:false, last_run:
  {executed:3,total:3,ok:true}, sse_events:6, reconcile_count:1,
  history_count:1, delta_sse_events:5}`, live row and history row both
  「完成 3/3」. Two `cap` pushes (3, back to 4) → `sse_events` 7 → 8 with
  `reconcile_count` still 1. Snapshot: `version: 26.0.0-alpha.21`, theme
  `light`, `sse_state: connected`, `max_running: 4`, history 1. `ok:true`.
  (File name follows the mode `verify`, which is the light theme.)
- `win-sse-verify-dark.{png,json,log}` — same in dark theme (`ok:true`,
  identical counters, snapshot theme `dark`).
- `win-packaged-sse-light.png`, `win-packaged-sse-light-prelude.json`,
  `win-packaged-sse-light.out.log` — packaged
  `monitor\release\win-unpacked\VirtualDesktopMCP.exe` (no `--no-sandbox`) with
  the same prelude/mode light; exit 0, `ok:true`, prelude `steps: 9`,
  snapshot `version: 26.0.0-alpha.21`, `theme: light`, `sse_state: connected`,
  `sse_events: 8`, `reconcile_count: 1`, `max_running: 4`, `history_count: 1`.
- `win-packaged-sse-dark.png`, `win-packaged-sse-dark-prelude.json`,
  `win-packaged-sse-dark.out.log` — packaged dark theme,
  same checks and counters.
- `win-regression-summary.json` — all nine existing preludes re-run on the dev
  build (light, 1440×900), each exit 0 / `ok:true`: main, palette, task,
  parallel, tasks-polish (`VDMCP_HARNESS_MAX_RUNNING=2`), branches, state-cap
  (`VDMCP_HARNESS_MAX_RUNNING=1`), live, attach.
- `win-dist.log` — `npm run dist:win` output (electron-builder 26.18.0,
  unsigned NSIS). Setup `VirtualDesktopMCP-26.0.0-alpha.21-win-x64-setup.exe`
  **122,525,140 B**; `win-unpacked` 76 files / **378,684,539 B**. NSIS silent
  install/uninstall was not repeated in Alpha 21 (installer configuration
  unchanged; release-finish item for Alpha 22).
- `win-cargo-test.log`, `win-cargo-build.log`, `win-npm-test.log`,
  `win-monitor-build.log` — `cargo test --workspace` **44 passed**,
  `cargo build --workspace --release` clean (`vdmcp-harness 26.0.0-alpha.21`),
  `npm test` **42/42**, `npm run build` clean.

## Unit counts and platform note

- Linux `cargo test --workspace`: **56 passed** — core 7, harness lib 12,
  harness `parallel_tasks` 11, vdmcp-http 10, vdmcp-mcp 10, vdmcp-uia 6.
- Windows `cargo test --workspace`: **44 passed** — core 7, harness lib 12,
  vdmcp-http 10, vdmcp-mcp 9, vdmcp-uia 6. `parallel_tasks.rs` is
  `#![cfg(unix)]` (11 tests) and one `vdmcp-mcp` test is
  `#[cfg(not(windows))]` (1 test).
- `npm test` is **42/42** on both platforms (35 previous + 3 `policy.test.mjs`,
  1 `mcp-client`, 2 `harness-http`, 1 `task-history`).

## How to reproduce

- Linux dev:

  `VDMCP_MONITOR_HISTORY_FILE=/tmp/a21-history.json VDMCP_MONITOR_EXPORT_DIR=/tmp/vdmcp-ui/exports xvfb-run -a -s "-screen 0 1440x900x24" node scripts/smoke.mjs --prelude scripts/prelude-sse-e2e.js --mode connect --out ../docs/evidence/alpha21/linux-dev-connect-light.png`

  (`--mode connect-dark` for dark; omit `--prelude` for the main shell.)

- Windows dev (light; `--mode verify-dark` for dark,
  `VDMCP_MONITOR_WINDOW_SIZE=1440x900`, isolated
  `VDMCP_MONITOR_HISTORY_FILE` per run):

  `node scripts/smoke.mjs --prelude scripts/prelude-sse-e2e.js --target D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe --mode verify --out ..\docs\evidence\alpha21\win-sse-verify.png`

  `smoke.mjs` passes `--no-sandbox` only on Linux; do not add it on Windows.

- Packaged Windows: run `release\win-unpacked\VirtualDesktopMCP.exe` with
  `VDMCP_MONITOR_SMOKE_OUT` / `VDMCP_MONITOR_SMOKE_INFO` /
  `VDMCP_MONITOR_SMOKE_PRELUDE` / `VDMCP_MONITOR_SMOKE_OPTS` (`{target,mode}`)
  and `VDMCP_MONITOR_SMOKE_DELAY=2600`, `VDMCP_MONITOR_DISABLE_GPU=1`; pass no
  CLI flags so the Chromium sandbox stays enabled.
