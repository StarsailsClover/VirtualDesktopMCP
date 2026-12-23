# Alpha 11 evidence — harness Streamable HTTP and shared `vdmcp-http`

Version `26.0.0-alpha.11`. The built-in harness (`vdmcp-harness`) now speaks
Streamable HTTP (`--http`, default `127.0.0.1:7332/mcp`) using the same
transport implementation as `vdmcp-mcp` (shared workspace crate `vdmcp-http`).
Design record: `_devdocs/alpha11-harness-http.md`.

| file | how it was run | what it shows |
| --- | --- | --- |
| `linux-http-smoke.json` | VM (Linux) release binaries: `vdmcp-mcp --http 127.0.0.1:7331` and `vdmcp-harness --http 127.0.0.1:7332 --server target/release/vdmcp-mcp`, driven over real sockets from Python `urllib` | Both startup lines (`26.0.0-alpha.11`); mcp `initialize` → `serverInfo.name=vdmcp-mcp`, 13 tools, notification `202`, `DELETE` `204`, reuse `404`; harness `initialize` → `serverInfo.name=vdmcp-harness`, 6 `vd_task_*` tools, notification `202`, `vd_task_status {}` → `{ok:true,tasks:[]}`, missing session header `400`, `DELETE` `204`, reuse `404`. |
| `packaged-linux-http.json` | VM `monitor/release/linux-unpacked/resources/bin/vdmcp-{mcp,harness}` on ports 7341 / 7342 | The packaged Linux binaries serve the same two HTTP endpoints: mcp 13 tools, harness 6 tools, `DELETE` `204`, reuse `404`; `allPassed: true`. |
| `packaged-linux-env.png` / `.json` / `.log` | `xvfb-run … release/linux-unpacked/virtualdesktopmcp --no-sandbox` with `VDMCP_MONITOR_SMOKE_*` and a `window.vdmcp.env()` prelude | Log line `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.11`, `resourcesDir`, `serverPath` / `harnessPath` → `resources/bin/vdmcp-{mcp,harness}`; snapshot `version: 26.0.0-alpha.11`, empty workspace. |
| `win-http-live/e2e-report.json` (+ `task-1-1.png`, `*-stderr.log`) | Windows 11 real device: `vdmcp-harness.exe --http 127.0.0.1:7332 --server target\debug\vdmcp-mcp.exe` next to `vdmcp-mcp.exe --http 127.0.0.1:7331`; real sockets via Node `fetch` | **18/18 checks** (`allPassed: true`): harness startup line, mcp startup line, mcp HTTP coexists (13 tools → `DELETE` `204`), initialize (`serverInfo` = `vdmcp-harness` / `26.0.0-alpha.11`, session id 32 chars), notification `202`, 6 `vd_task_*` tools, empty `vd_task_status`, `vd_task_start` (lazy inner `vdmcp-mcp` child, desktop `vdmcp-<pid>-0`), `vd_task_run` 6-step plan (`launch` target → `windows` → `find Increment` → `act invoke` → `expect text "Count: 1"` → `screenshot`) 6/6 ok (~1 s total), status `open` / `step_count 6` / `failed_count 0`, `vd_task_close` ok, missing session `400` & unknown session `404`, `DELETE` `204`, reuse `404`, inner `vdmcp-mcp.exe` child gone after `DELETE`, second harness instance on 7333 with `--token`: no token `401` + `WWW-Authenticate: Bearer realm="vdmcp-harness"`, wrong token `401`, token `200`, token-but-no-session `400`, list with token `200`, `DELETE` `204`, foreign `Origin` `403`, no residual `vdmcp-*` processes. `task-1-1.png` (4321 B, 480×320) shows the target window at `Count: 1`. |
| `packaged-http/report.json`, `packaged-http/task-1-1.png` | `monitor/release/win-unpacked/resources/bin/vdmcp-harness.exe --http 127.0.0.1:7334 --server …\resources\bin\vdmcp-mcp.exe` | The bundled packaged binaries pass an 8-check real-desktop HTTP E2E: startup line alpha.11, initialize, 6 tools, `vd_task_start`, 5-step `vd_task_run` (launch → find → act invoke → expect `Count: 1` → screenshot), `vd_task_close`, `DELETE` 204 → reuse 404 (`allPassed: true`). |
| `installed-http/report.json`, `installed-http/task-1-1.png` | Silent install `VirtualDesktopMCP-26.0.0-alpha.11-win-x64-setup.exe /S /D=%TEMP%\vdmcp-a11-install` (exit 0), then the installed `resources\bin\vdmcp-{harness,mcp}.exe` on port 7335 | Installed binaries (`--version` → `26.0.0-alpha.11`) pass the same 8-check HTTP E2E on a real private desktop (`allPassed: true`); silent uninstall `Uninstall VirtualDesktopMCP.exe /S` exits 0, the install directory is removed, and no `vdmcp-*` / `VirtualDesktopMCP` process referenced it afterwards. |
| `packaged-win-env.png` / `.json` / `.log` | `monitor/release/win-unpacked/VirtualDesktopMCP.exe` with a `window.vdmcp.env()` prelude | Log line `smoke prelude: {...}`: `packaged: true`, `appVersion: 26.0.0-alpha.11`, Electron 45.8.2, `resourcesDir`, `serverPath` / `harnessPath` → `win-unpacked\resources\bin\vdmcp-{mcp,harness}.exe`. |

## Installer / uninstaller check (silent, isolated directory)

- `VirtualDesktopMCP-26.0.0-alpha.11-win-x64-setup.exe` — 122,443,449 B;
  `win-unpacked` — 360.8 MB across 76 files; bundled
  `resources/bin/vdmcp-{mcp,harness}.exe` both report `26.0.0-alpha.11`.
- `setup.exe /S /D=C:\Users\Sails\AppData\Local\Temp\vdmcp-a11-install` →
  exit 0; `VirtualDesktopMCP.exe`, `Uninstall VirtualDesktopMCP.exe` and
  `resources\bin\vdmcp-{mcp,harness}.exe` present; installed binaries passed
  `installed-http`.
- `Uninstall VirtualDesktopMCP.exe /S` → exit 0; directory gone, no process
  left with the install path in its command line.

## Linux AppImage (Alpha 11)

- `VirtualDesktopMCP-26.0.0-alpha.11-linux-x86_64.AppImage` — 127,290,260 B;
  `linux-unpacked` — 278 MB; `resources/bin/vdmcp-{mcp,harness}` both report
  `26.0.0-alpha.11`.
