# Alpha 19 — monitor UI redesign evidence

Version `26.0.0-alpha.19`, 2026-12-30, Windows 11 real machine + Linux VM.
Design record and ByeSlop review: `_devdocs/alpha19-monitor-ui-redesign.md`.

All screenshots in this directory come from the real Electron monitor and are
used as-is. Linux runs seed the history store with two entries (history A
passed, history B failed) because the target program is Windows-only; Windows
runs use both the seeded store (`win-history-verify.*`) and the real
`record → verify` flow (`win-history-record.*` → `win-history-verify-real.*`
→ `win-history-verify-dark.*`).

## Linux VM (Electron 45.8.2, xvfb 1440×900 / 1120×720)

- `linux-before-task-1440.png` — baseline before the redesign (no private
  desktop, seeded history): the stage hero occupies the top ~425px and pushes
  the task console down.
- `linux-history-verify.{png,json,log}` — seeded history verify at 1440×900
  light: compact stage banner, toolbar on one row, history left / composer
  right; `ok:true`, `version: 26.0.0-alpha.19`.
- `linux-history-verify-dark.{png,json,log}` — same verify in dark theme.
- `linux-history-verify-1120.{png,json,log}` — 1120×720 light: two-pane layout
  kept, no horizontal overflow.
- `linux-keyboard-walkthrough.log` + `linux-keyboard-focus.png` — real
  `xdotool` key input: 36 Tab, 2 Shift+Tab, Ctrl+K, 3 Tab, Esc → 43 `focusin`
  events over 24 distinct controls, every one `:focus-visible`; the final
  focus event after Esc is the task state `<select>` (focus restored). Inputs
  / selects use a 3px focus ring, buttons a 2px accent outline.
- `packaged-linux-history-verify.{png,json,log}` — `release/linux-unpacked/virtualdesktopmcp`
  running the same verify through its bundled preload/renderer.
- Packaging: AppImage `VirtualDesktopMCP-26.0.0-alpha.19-linux-x86_64.AppImage`
  127,384,749 B; `linux-unpacked` 74 files, `du -sb` 291,261,523 B (file-size
  sum 291,245,139 B; `vdmcp-harness` 892,240 B, `vdmcp-mcp` 2,226,320 B).

## Windows 11 real machine (real private desktops)

All runs used absolute `D:\Workspace\01-Active\Domain-Projects\VirtualDesktopMCP\target\release\vdmcp-target.exe`
as the launched target, a per-run temp `VDMCP_MONITOR_HISTORY_FILE` and
`VDMCP_MONITOR_WINDOW_SIZE=1440x900`; native stderr is in the `.log` files.
Each named `.png` has a matching `.json` state snapshot and `.log` output.

### Histories

- `win-history-record.{png,json,log}` — `prelude-task-history-e2e.js --mode record`:
  task A `launch + sleep 700 + scan` → `完成 3/3`; task B `launch + expect`
  missing text → `失败 · 第 2 步 expect` with the real error; no duplicates on
  refresh.
- `win-history-verify-real.{png,json,log}` — fresh process verify (light),
  restores both rows from disk, exercises failed / completed / text filters and
  exports JSON + CSV (`ok:true`).
- `win-history-verify-dark.{png,json,log}` — fresh process verify-dark
  (`ok:true`).
- `win-history-verify.{png,json,log}` — seeded-store verify (today/yesterday,
  export note shown).
- `win-packaged-history-verify.{png,json,log}` — packaged
  `release/win-unpacked/VirtualDesktopMCP.exe --no-sandbox` via
  `VDMCP_MONITOR_SMOKE_OUT` + `VDMCP_MONITOR_SMOKE_PRELUDE`; `ok:true`, state
  snapshot `version: 26.0.0-alpha.19`.

### Regression of all nine existing preludes (each exit 0, `ok:true`)

| Prelude | Evidence | Notes |
|---|---|---|
| `prelude-e2e.js` | `win-main-e2e.*` | create desktop → launch → scan → Increment → find → invoke `Count: 1` → drawer stays open |
| `prelude-palette-e2e.js` | `win-palette-e2e.*` | Ctrl K command palette path; palette open at capture |
| `prelude-task-e2e.js` | `win-task-e2e.*` | task start → 6-step plan → `6/6` pass → task screenshot |
| `prelude-tasks-parallel-e2e.js` | `win-tasks-parallel.*` | two background tasks in parallel, cancel-close, progress bar |
| `prelude-tasks-polish-e2e.js` | `win-tasks-polish.*` | `VDMCP_HARNESS_MAX_RUNNING=2`; cap 2/2, rename, filters, failed-step row |
| `prelude-task-branches-e2e.js` | `win-task-branches.*` | failure branch, exhausted plan, reload recovery, single-step, screenshot |
| `prelude-state-cap-e2e.js` | `win-state-cap.*` | `VDMCP_HARNESS_MAX_RUNNING=1`; runtime setmax, state filters, validation |
| `prelude-live-e2e.js` | `win-live-e2e.*` | live refresh advances frames, toggle freeze/resume, invoke |
| `prelude-attach-e2e.js` | `win-attach-e2e.*` | attach from task desktop, manual takeover, invoke |

### Packaging

- `win-dist.log` — `npm run dist:win` output (electron-builder 26.18.0,
  unsigned NSIS).
- Windows setup `VirtualDesktopMCP-26.0.0-alpha.19-win-x64-setup.exe`
  122,518,096 B; `win-unpacked` 77 files / 378,652,818 B (bundled
  `vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B).
- **Not repeated in Alpha 19**: NSIS silent-install run + uninstall check. The
  installer configuration is unchanged from Alpha 18 (which passed that flow);
  Alpha 19 verifies the unpacked package and the dev build only.

## Unit / build checks (run before evidence capture)

- Linux VM: `npm run build` (tsc + vite), `npm test` 28/28,
  `cargo test --workspace` 51 passed, `cargo build --workspace --release`.
- Windows: `cargo build --workspace --release`, `npm run build`, `npm test`
  28/28.

## Known limits

- `win-history-verify.png/.log` (seeded) and Linux screenshots seed the
  history store because the Windows target program cannot run on Linux and
  seeding isolates visual layout from task timing; the real Windows flow is
  covered separately by `win-history-record.*` → `win-history-verify-real.*`.
- The earlier `win-history-verify-real.log` from a mis-typed first attempt
  was overwritten by the passing run; no failing logs are kept.
