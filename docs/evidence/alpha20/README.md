# Alpha 20 — monitor consumes harness SSE (evidence)

Version `26.0.0-alpha.20`, 2026-01-02, Windows 11 real machine + Linux VM.
Design record: `_devdocs/alpha20-monitor-sse.md`.

All screenshots in this directory come from the real Electron monitor and are
used as-is. Linux cannot launch the Windows-only desktop target, so Linux runs
exercise the real HTTP/SSE transport, link state and `cap` notifications
(`connect` / `connect-dark` modes of `monitor/scripts/prelude-sse-e2e.js`);
Windows dev and packaged runs exercise the full background task lifecycle
(`launch + sleep 1400 + scan`) through SSE (`verify` / `verify-dark`).

## Linux VM (Electron 45.8.2, xvfb 1440×900, light/dark)

- `linux-dev-connect-light.{png,json,log}` — dev build, `connect`: baseline
  `sse_state: connected`, `sse_events: 0`, `reconcile_count: 1`; two direct
  `vd_task_set_max_running` calls (3, back to 4) arrive as `cap` pushes →
  `sse_events` 1 → 2, `max_running` 3 → 4, `reconcile_count` unchanged at 1.
- `linux-dev-connect-dark.{png,json,log}` — same in dark theme.
- `linux-packaged-sse-light.{png,json,log}` — packaged
  `release/linux-unpacked/virtualdesktopmcp --no-sandbox`, same checks,
  snapshot `version: 26.0.0-alpha.20`.
- `linux-packaged-sse-dark.{png,json,log}` — same in dark theme.
- `linux-dist.log` — `npm run dist:linux` output. AppImage
  `VirtualDesktopMCP-26.0.0-alpha.20-linux-x86_64.AppImage` 127,388,891 B;
  `linux-unpacked` 74 files, `du -sb` 291,287,145 B (file-size sum
  291,270,761 B; bundled `vdmcp-harness` 892,240 B, `vdmcp-mcp` 2,226,304 B).

## Windows 11 real machine (real private desktops)

All runs used the absolute target
`D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe`,
an isolated `%TEMP%` history store and `VDMCP_MONITOR_WINDOW_SIZE=1440x900`.

- `win-sse-verify-light.{png,json,log}` — dev build, `prelude-sse-e2e.js
  --mode verify`: a real `launch + sleep 1400 + scan` task runs on its private
  desktop. `before_run {events:1, reconcile:1}` → mid-run (running, 1/3)
  `{sse_events:3, reconcile_count:1}` → final `{running:false, last_run:
  {executed:3,total:3,ok:true}, sse_events:6, reconcile_count:1,
  history_count:1, delta_sse_events:5}`, live row and history row both
  「完成 3/3」. Two `cap` pushes (3, back to 4) → `sse_events` 7 → 8 with
  `reconcile_count` still 1. `ok:true`.
- `win-sse-verify-dark.{png,json,log}` — same in the dark theme
  (`ok:true`, identical counters).
- `win-packaged-sse-verify.{png,json,log}` — packaged
  `monitor\release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox` with the
  same prelude/mode; `ok:true` with the same counters, state snapshot
  `version: 26.0.0-alpha.20`, `sse_state: connected`, `sse_events: 8`,
  `reconcile_count: 1`, `history_count: 1`.
- `win-regression-summary.json` — all nine existing preludes re-run on the dev
  build (light, 1440×900), each exit 0 / `ok:true`: main, palette, task,
  parallel, tasks-polish (`VDMCP_HARNESS_MAX_RUNNING=2`), branches, state-cap
  (`VDMCP_HARNESS_MAX_RUNNING=1`), live, attach.
- `win-dist.log` — `npm run dist:win` output (electron-builder 26.18.0,
  unsigned NSIS). Setup `VirtualDesktopMCP-26.0.0-alpha.20-win-x64-setup.exe`
  122,522,809 B; `win-unpacked` 76 files / 378,678,705 B. NSIS silent
  install/uninstall was not repeated in Alpha 20 (installer configuration
  unchanged from Alpha 18, already verified there).

## Unit / build checks (before evidence capture)

- Linux VM: `npm test` **35/35** (28 previous + 7 new
  `harness-http.test.mjs` cases), `npm run build` clean, `cargo test
  --workspace` **51** green, `cargo build --workspace --release` clean
  (`vdmcp-harness 26.0.0-alpha.20`).
- Windows: `npm test` **35/35**, `npm run build` clean, `cargo build
  --workspace --release` clean, `vdmcp-harness.exe --version` =
  `26.0.0-alpha.20`.

## How to reproduce the SSE checks

- Linux dev (per mode `connect` / `connect-dark`):

  `VDMCP_MONITOR_HISTORY_FILE=/tmp/a20-history.json VDMCP_MONITOR_EXPORT_DIR=/tmp/vdmcp-ui/exports xvfb-run -a -s "-screen 0 1440x900x24" node scripts/smoke.mjs --prelude scripts/prelude-sse-e2e.js --mode connect --out ../docs/evidence/alpha20/linux-dev-connect-light.png`

- Windows dev (light; `verify-dark` for dark, `VDMCP_MONITOR_WINDOW_SIZE=1440x900`):

  `node scripts/smoke.mjs --prelude scripts/prelude-sse-e2e.js --target D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe --mode verify --out ..\docs\evidence\alpha20\win-sse-verify-light.png`

- Packaged Windows: run `release\win-unpacked\VirtualDesktopMCP.exe --no-sandbox`
  with `VDMCP_MONITOR_SMOKE_OUT` / `VDMCP_MONITOR_SMOKE_INFO` /
  `VDMCP_MONITOR_SMOKE_PRELUDE` / `VDMCP_MONITOR_SMOKE_OPTS` (`{target,mode}`)
  and `VDMCP_MONITOR_SMOKE_DELAY=2600`, `VDMCP_MONITOR_DISABLE_GPU=1`.
