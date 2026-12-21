# Alpha 10 evidence — live refresh, custom-named attach, helper-window filter

Version `26.0.0-alpha.10`. The monitor now polls the selected desktop on its
own (`实时` toggle in the dock, default on, 1.2 s interval, persisted), custom
names created with `vd_open {name}` (`vdmcp-<name>`, 1–48 `[A-Za-z0-9._-]`)
are attachable with `vd_attach`, and Windows input / input-indicator helper
windows (`IME`, `MSCTFIME UI`, `UAC_InputIndicatorOverlayWnd`,
`UAC Input Indicator`, `Touch Tooltip Window`) are filtered out of
`vd_windows` / `vd_status` / the monitor stage. Design record:
`_devdocs/alpha10-live-refresh.md`.

Captured on Windows 11 (10.0.28020, 125% scaling), Electron 45.8.2. Dev runs
use `monitor/scripts/smoke.mjs` (`electron .` + `target/release/vdmcp-mcp.exe`);
packaged / installed runs launch `VirtualDesktopMCP.exe` directly with the same
`VDMCP_MONITOR_SMOKE_*` environment variables and the bundled
`resources/bin/vdmcp-mcp.exe`. Every run drives real DOM events through
`monitor/scripts/prelude-live-e2e.js` (or the env probe); snapshots come from
`window.__VDMCP_SMOKE__`.

| file | how it was run | what it shows |
| --- | --- | --- |
| `live-light.png` / `.json` | dev smoke + `prelude-live-e2e.js` (light) | Full live flow: `live:on`, 新建桌面 → 操作抽屉启动 target → `drawer-closed`, auto-refresh with no click (`live:auto-refresh`), `live:paused` (toggle off — `shot_seq` frozen for 2.8 s), `live:resumed`, `click:scan`, `click:control-row`, `click:find`, `click:invoke`, `invoked` (`invoke · 界面已变化`), `live:after-invoke`. Snapshot: `version 26.0.0-alpha.10`, `live: true`, `windows: 1`, `shot 480×320`, `shot_seq: 7`, `controls: 4`. Run 3 times in a row, all `ok: true`. |
| `live-dark.png` / `.json` | dev smoke + `prelude-live-e2e.js` (dark) | Same flow in dark (`theme:dark` + 14 steps), `live: true`, `windows: 1`, `shot_seq: 8`, `controls: 4`. |
| `live-dock-light.png` / `.json` | dev smoke + short dock-state variant (light) | Drawer closed so the dock tool strip is visible: the plain-text `实时` toggle is active (accent), stage shows `VDMCP Target` `Count: 0` with no drawer, `live: true`, `windows: 1`, `shot_seq: 3`. |
| `packaged-win-env.png` / `.json` / `.log` | `release/win-unpacked/VirtualDesktopMCP.exe` + env-probe prelude (`window.vdmcp.env()`) | `packaged: true`, `appVersion: 26.0.0-alpha.10`, `resourcesDir: ...\win-unpacked\resources`, `serverPath: ...\resources\bin\vdmcp-mcp.exe`, `harnessPath: ...\resources\bin\vdmcp-harness.exe`, Electron 45.8.2. |
| `packaged-win-live-light.png` / `.json` / `.log` | packaged `VirtualDesktopMCP.exe` + `prelude-live-e2e.js` (light) | The packaged app passes the whole 14-step live flow with `windows: 1`, `shot_seq: 7`, `controls: 4`, `live: true`. |
| `packaged-win-live-dark.png` / `.json` / `.log` | packaged `VirtualDesktopMCP.exe` + `prelude-live-e2e.js` (dark) | Same in dark (15 steps), `windows: 1`, `shot_seq: 7`. |
| `installed-win-live-light.png` / `.json` / `.log` | installed copy after silent NSIS install into an isolated directory + `prelude-live-e2e.js` (light) | The installed app passes the live flow (`windows: 1`, `shot_seq: 8`, `controls: 4`, `version 26.0.0-alpha.10`), proving the bundled `resources/bin/*` work from the installed tree. |

## Installer / uninstaller check (silent, isolated directory)

- `VirtualDesktopMCP-26.0.0-alpha.10-win-x64-setup.exe` — 122,411,205 B (116.7 MB);
  `win-unpacked` — 360.7 MB across 76 files; bundled `vdmcp-mcp.exe` and
  `vdmcp-harness.exe` under `resources/bin/` (both `--version` → `26.0.0-alpha.10`).
- `setup.exe /S /D=<isolated dir>` → exit 0; installed tree contains
  `VirtualDesktopMCP.exe`, `Uninstall VirtualDesktopMCP.exe`,
  `resources/bin/vdmcp-mcp.exe`, `resources/bin/vdmcp-harness.exe`; desktop
  shortcut `VirtualDesktopMCP.lnk` and Start-menu `VirtualDesktopMCP.lnk`
  created.
- `Uninstall VirtualDesktopMCP.exe /S` → exit 0; the installation directory
  was removed and both shortcuts were gone; no `vdmcp-target` / `vdmcp-mcp` /
  `vdmcp-harness` / `VirtualDesktopMCP` process left running.

## Other checks in the same run

- Windows `cargo +stable-x86_64-pc-windows-msvc build --workspace` (debug) and
  `--release -p vdmcp-mcp -p vdmcp-harness` pass; `cargo test -p vdmcp-core --lib`
  7/7; `npm run build` (dist hashes identical to Linux: `index-Dybcu8jS.js`,
  `index-bVy-iVp1.css`); `npm test` 17/17.
- Dev regressions after the live change and helper-window filter:
  `prelude-e2e.js`, `prelude-palette-e2e.js`, `prelude-task-e2e.js`,
  `prelude-attach-e2e.js` — all `ok: true`; `windows: 1` on every flow that
  leaves a target window open.
- Helper-window diagnosis: two extra 50×50 untitled `WS_VISIBLE` windows with
  the target's pid sat at the bottom-right of the monitor. An in-process class
  trace showed `IME`, `MSCTFIME UI`, `UAC_InputIndicatorOverlayWnd`,
  `UAC Input Indicator` (plus invisible `Touch Tooltip Window`,
  `CiceroUIWndFrame`, `CicLoaderWndClass`); filtering only the first two still
  returned `windows: 3`, filtering all five returns `windows: 1`.
- VM (Linux): `cargo test --workspace` pass (core 7, harness 7, mcp 14);
  `npm run build`; `npm test` 17/17; Linux release build; AppImage
  `VirtualDesktopMCP-26.0.0-alpha.10-linux-x86_64.AppImage` (127,237,142 B) and
  `linux-unpacked` (278 MB) launched under `xvfb-run` report `packaged: true`
  with `serverPath` / `harnessPath` under `resources/bin`.

Build note: Windows packaging needs proxy env for electron-builder downloads
(`HTTP_PROXY`/`HTTPS_PROXY=http://127.0.0.1:7890`); the package is not code-signed.