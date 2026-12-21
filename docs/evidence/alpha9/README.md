# Alpha 9 evidence — distribution (electron-builder) + Streamable HTTP

Version `26.0.0-alpha.9`. The monitor is now a distributable desktop app with
the two Rust binaries bundled under `resources/bin/`, and `vdmcp-mcp` gained a
`--http` Streamable HTTP transport. Design record: `_devdocs/alpha9-distribution.md`.

Captured on Windows 11 (10.0.28020, 125% scaling), Electron 45.8.2. Every
Electron run below uses the **packaged** `VirtualDesktopMCP.exe` (not the dev
`electron .` shell) and drives only real DOM events through the same preludes
as Alpha 8 (`monitor/scripts/prelude-e2e.js`, `prelude-palette-e2e.js`),
talking to the bundled `resources/bin/vdmcp-mcp.exe` and
`resources/bin/vdmcp-harness.exe`; snapshots come from `window.__VDMCP_SMOKE__`.

| file | how it was run | what it shows |
| --- | --- | --- |
| `packaged-win-env.png` / `.json` / `.log` | `release/win-unpacked/VirtualDesktopMCP.exe` with an environment-probe prelude (`window.vdmcp.env()`) | `.log` line `smoke prelude: {...}`: `packaged: true`, `resourcesDir: ...\win-unpacked\resources`, `serverPath: ...\resources\bin\vdmcp-mcp.exe`, `harnessPath: ...\resources\bin\vdmcp-harness.exe`, `appVersion: 26.0.0-alpha.9`, `electron: 45.8.2`. Snapshot `.json`: `version: 26.0.0-alpha.9`, empty workspace. |
| `packaged-win-light.png` / `.json` / `.log` | `release/win-unpacked/VirtualDesktopMCP.exe` + `prelude-e2e.js` (light) | Full flow on the packaged app: 新建私有桌面 → 操作 drawer → 启动程序 (target window 480×320) → 扫描 4 controls → pick `Increment` → 查找 → 调用 Invoke → `invoke · 界面已变化`, `shot_seq 2`; `version: 26.0.0-alpha.9`. |
| `packaged-win-palette-dark.png` / `.json` / `.log` | `release/win-unpacked/VirtualDesktopMCP.exe` + `prelude-palette-e2e.js` (dark) | `Ctrl K` command palette flow in dark, ending with the palette open (13 commands); invoke → `界面已变化`. |
| `installed-win-light.png` / `.json` / `.log` | Silent NSIS install of `VirtualDesktopMCP-26.0.0-alpha.9-win-x64-setup.exe` into an isolated directory, then the installed `VirtualDesktopMCP.exe` + `prelude-e2e.js` (light) | The installed copy passes the same full flow (`invoke · 界面已变化`, `shot_seq 2`, `version: 26.0.0-alpha.9`), proving `resources/bin/*` ships inside the installer. |

## Installer / uninstaller check (silent, isolated directory)

- `VirtualDesktopMCP-26.0.0-alpha.9-win-x64-setup.exe` — 122,409,374 B (116.74 MB);
  `win-unpacked` — 360.7 MB across 77 files; bundled `vdmcp-mcp.exe` 2,248,192 B,
  `vdmcp-harness.exe` 574,464 B.
- `setup.exe /S /D=<isolated dir>` → exit 0; installed tree contains
  `VirtualDesktopMCP.exe`, `Uninstall VirtualDesktopMCP.exe`,
  `resources/bin/vdmcp-mcp.exe`, `resources/bin/vdmcp-harness.exe`; desktop
  shortcut `VirtualDesktopMCP.lnk` and Start-menu `VirtualDesktopMCP.lnk`
  created.
- `Uninstall VirtualDesktopMCP.exe /S` → exit 0; the installation directory
  was removed and both shortcuts were gone.

## Other checks in the same run

- Windows `cargo +stable-x86_64-pc-windows-msvc build --workspace` (debug) — 30 s;
  `--release -p vdmcp-mcp -p vdmcp-harness` — 2 min 25 s.
- `npm run build` (`tsc --noEmit && vite build`) — pass; `npm test` — 17/17.
- Real `vdmcp-mcp.exe --http` on Windows (curl): initialize 200 with a 32-hex
  `Mcp-Session-Id`, notification 202, `tools/call vd_status` ok (`platform: windows`),
  GET 405, foreign `Origin` 403, DELETE 204, afterwards 404.
- VM (Linux): `cargo test --workspace`, `npm run build`, `npm test` 17/17,
  Linux release build (29 s), `electron-builder --linux dir` (linux-unpacked
  278 MB) and AppImage (`VirtualDesktopMCP-26.0.0-alpha.9-linux-x86_64.AppImage`,
  127,237,118 B); both started under xvfb and reported `packaged: true` with
  `serverPath` under `resources/bin`.

Build note: Windows packaging needs proxy env for electron-builder downloads
(`HTTP_PROXY`/`HTTPS_PROXY=http://127.0.0.1:7890`); the package is not code-signed.