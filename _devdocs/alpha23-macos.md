# Alpha 23 — macOS verification baseline and desktop-backend gap audit

<!-- GitHub@StarsailsClover -->

Version stays `26.0.0-alpha.22` (CI + one shortcut-hint polish; no backend or
protocol change). Branch `v26.0`, 2027-01-02.

## 0. Goal

Alpha 22 closed the Windows/Linux release loop and named **macOS verification**
as the next roadmap layer. No Mac is attached to the working environment
(only a Windows 11 machine and a Linux VM), so this pass starts the layer with
what can be verified for real without local Apple hardware:

1. Add a `macos` job to CI that runs on GitHub's hosted macOS runner:
   release build, workspace tests, `vdmcpd doctor`, monitor `npm ci` /
   `npm test` / `npm run build`, an unsigned `--dir` macOS app package, and a
   packaged-app environment smoke (`prelude-release-env.js`).
2. Record what macOS actually does today: the Electron monitor and the
   MCP / Harness / HTTP crates are cross-platform, while the desktop backend
   (`vdmcp-core`) and the UI Automation layer (`vdmcp-uia`) have **no macOS
   implementation** — macOS compiles the `stub.rs` modules and every desktop
   operation returns `unsupported`.
3. List the gap and everything a real-hardware verification needs.

## 1. CI matrix — new `macos` job

`.github/workflows/ci.yml` now has three jobs (`linux`, `macos`, `windows`).
The `macos` job (`runs-on: macos-latest`, `timeout-minutes: 45`) runs:

1. `cargo build --workspace --release` — release binaries that the packaging
   step copies through `extraResources` (`vdmcp-mcp`, `vdmcp-harness`; no `.exe`
   suffix on macOS).
2. `cargo test --workspace` — the Unix-only `parallel_tasks.rs` runs here as on
   Linux; its six Linux-specific cases are `#[cfg(target_os = "linux")]`.
3. `cargo run -p vdmcpd --release -- doctor` — expected to print
   `platform_supported: false` / `verdict: unsupported (Windows-only backend)`
   and exit 0.
4. `npm ci` (Electron binary downloaded; required by packaging and the smoke),
   `npm test`, `npm run build`.
5. `CSC_IDENTITY_AUTO_DISCOVERY=false npm run dist:mac -- --dir` — unsigned
   unpacked app (`release/mac-arm64/VirtualDesktopMCP.app`); no DMG, no
   signing, no notarization.
6. Packaged env smoke: runs the built `.app` executable with
   `VDMCP_MONITOR_SMOKE_PRELUDE=scripts/prelude-release-env.js`,
   `VDMCP_MONITOR_DISABLE_GPU=1`, `VDMCP_MONITOR_SMOKE_DELAY=2600`; asserts
   `packaged-env.png` / `.json` exist and the `smoke prelude:` line was logged.
7. `actions/upload-artifact@v4` (`if: always()`) uploads the three env files
   as artifact `macos-packaged-env`.

## 2. macOS runner results

Final verification run `53290829778` (push `3af464f`, all three jobs green:
linux 55 s, windows 1m58s, macos **1m42s**; macOS job `165034649732`,
11:37:04Z → 11:38:46Z). The first run `53289842524` (push `8008ef2`) was
also green (macos job `165031555438`, 1m53s) and produced the same numbers
except the screenshot still showed `Ctrl K`.

- Runner: GitHub-hosted **macos-26-arm64** image (`20261215.0569.1`),
  macOS **26.7.3** (25G342), Apple Silicon (`arm64`), runner agent 2.338.2,
  region `westus`. The macOS job queued roughly 6–10 minutes on the shared
  pool before starting.
- Rust: `cargo build --workspace --release` finished in 37.07 s (34.79 s on
  the first run); release binaries `26.0.0-alpha.22`. `cargo test --workspace`
  — **50 passed** (core 7, harness lib 12, `parallel_tasks` 5, http 10,
  mcp 10, uia 6; the remaining 6 `parallel_tasks` cases are
  `#[cfg(target_os = "linux")]`).
- `vdmcp doctor`: `platform_supported: false` →
  `verdict: unsupported (Windows-only backend)` (exit 0).
- Monitor: `npm ci` with Node 22 and npm cache hit; `npm test` **42/42**
  (`# pass 42`, `# fail 0`); `npm run build` clean (Vite 8.4.5).
- Packaging: electron-builder 26.18.0, Electron 45.8.2, `darwin arm64`,
  output `monitor/release/mac-arm64/VirtualDesktopMCP.app`;
  `skipped macOS application code signing … CSC_IDENTITY_AUTO_DISCOVERY=false`
  (unsigned as intended).
- Packaged env smoke (real Electron app on the runner, `1440×900` requested;
  the runner display clamps the window to the captured **1120×688**, theme
  `light`):

  ```json
  {"ok":true,"appVersion":"26.0.0-alpha.22","electron":"45.8.2","chrome":"156.0.8078.159","node":"24.24.0","platform":"darwin","serverPath":"…/monitor/release/mac-arm64/VirtualDesktopMCP.app/Contents/Resources/bin/vdmcp-mcp","harnessPath":"…/VirtualDesktopMCP.app/Contents/Resources/bin/vdmcp-harness","packaged":true,"resourcesDir":"…/VirtualDesktopMCP.app/Contents/Resources"}
  ```

  The screenshot shows `VirtualDesktopMCP / 监视台 · 26.0.0-alpha.22`, the
  bundled MCP server connected (`已连接`), and the stage banner
  **`当前系统不支持私有桌面（仅支持 Windows）。`** — exactly the current
  macOS truth.
- Screenshot review of the first run found one macOS UI mismatch: the palette
  button used a hard-coded `Ctrl K` hint although `App.tsx` already handles
  `Ctrl/⌘ K`. `WindowStage.tsx` now shows `⌘ K` on macOS (`/Mac/i` platform
  test) and keeps `Ctrl K` elsewhere (`3af464f`). The second run re-verified
  build, tests, packaging and the macOS screenshot, which now shows `⌘ K`.

Evidence (job log + packaged env png/json/log, from run `53290829778`):
`docs/evidence/alpha23-macos-runner/`.

## 3. Gap audit — what macOS has today vs what the roadmap names

| Layer | Windows | macOS today | Needed for "macOS desktop backend" |
|---|---|---|---|
| `vdmcp-core` desktop backend | `win.rs`: `CreateDesktopW`, `lpDesktop`, `EnumDesktopWindows`, `PrintWindow`, `PostMessageW`, `TerminateProcess` | `stub.rs`: every call returns `CoreError::Unsupported`; `platform_supported() == cfg!(windows)` | macOS implementation: window listing (CGWindowList / AX), launch, capture, input, kill |
| `vdmcp-uia` accessibility | `win.rs`: native `IUIAutomation` scan/find/probe/invoke/set_value/get_value/signature | `stub.rs`: every call returns `Error::Unsupported`; `platform_supported() == cfg!(windows)` | AXUIElement client: roles → `Control.control_type`, title/description/value/identifier, AXPress / value set, window-clipped coords |
| Capture | `PrintWindow(PW_RENDERFULLCONTENT)` — works on an inactive desktop | n/a | ScreenCaptureKit or `CGWindowListCreateImage` (deprecated in macOS 14) / `screencapture -l`; requires **Screen Recording** permission |
| Input | `PostMessageW` directly to the window | n/a | `CGEventPostToPid` (does not move the hardware pointer) or AX actions; requires **Accessibility** permission |
| Private desktop isolation | real hidden desktop object (`WinSta0\<name>`), invisible to the user | no public macOS equivalent of desktop objects / hidden GUI sessions | **Design decision required**: a macOS backend cannot reproduce "invisible private desktop" with AX + CGEvent + screen capture; it would run on the user's shared desktop unless apps are virtualised or run in a separate user session |
| Harness self-hosting | `host.rs`: re-launch child on `WinSta0\vdmcp-harness-<pid>` with inherited stdio + kill-on-close Job Object | `#[cfg(not(windows))]` no-op at call sites; hosted desktop is `None` | optional: no equivalent needed if shared-desktop semantics are accepted |
| Probe app `vdmcp-target` | Win32 window with Button/CheckBox/Static/Edit + click/key log | non-Windows binary only prints `vdmcp-target is a Windows-only probe` and exits 2 | a macOS AppKit/Swift probe app exposing the same controls and `--log` |
| Electron monitor | verified on Windows 11 | **verified on macOS 26 arm64 runner**: unit tests, build, unsigned `--dir` package, packaged env smoke, UI shows unsupported banner | TCC-dependent flows can only be tested on real hardware |
| `vdmcp-mcp` / `vdmcp-harness` / `vdmcp-http` | full | compile + tests pass; `vdmcp-mcp` tests explicitly expect `unsupported` for `vd_open` on non-Windows | update those `#[cfg(not(windows))]` expectations when the macOS backend lands |
| Distribution | NSIS setup (unsigned, blocked on cert) | `--dir` unsigned app built; dmg config exists but not built/verified; no Developer ID / notarization | Developer ID signing + notarization + hardened runtime for Gatekeeper |

Key semantic point: on Windows "virtual desktop" means a real desktop object
inside `WinSta0`, so the program is invisible and input never touches the user.
macOS exposes no such API to a regular user process. Accessibility
(`AXUIElement`), `CGEvent` and screen capture APIs can drive an app and read
its UI, but they operate on the **current user session** — windows launched on
macOS would be visible on the user's screen and the AX/input APIs need
user-granted TCC permissions. Any macOS backend therefore needs an explicit
scope decision: shared-desktop automation under the VDMCP tool surface (with
clear docs that isolation is Windows-only), or a heavier VM/separate-session
approach.

## 4. Real-hardware verification requirements (not available in this environment)

The Linux VM and the GitHub macOS runner are both Apple-hardware-as-a-service
for compile/package/shell checks, but neither can grant TCC permissions
programmatically. Real-hardware macOS verification needs:

1. A Mac (Apple Silicon or Intel, macOS version recorded) with a logged-in GUI
   session, or explicit approval to stop at CI coverage.
2. One-time TCC grants for the candidate runtime binary (and for the probe app):
   **System Settings → Privacy & Security → Accessibility** (AXUIElement +
   `CGEventPostToPid`) and **Screen Recording** (window capture), then restart
   the app so the permissions take effect.
3. A macOS probe app (AppKit) mirroring `vdmcp-target`'s controls
   (Button "Increment", CheckBox "Enable me", Static "Count: N", Edit) and
   action log.
4. The smoke matrix on that Mac: `vdmcp doctor`, launch → windows → capture
   (non-blank frame check) → AX scan/find → press/type/set-value → assert probe
   log, plus the monitor's packaged env smoke.
5. Signing/notarization decision: Developer ID Application certificate +
   `notarytool` credentials for a distributable dmg; until then the dmg/app is
   unsigned and Gatekeeper-quarantined on other Macs.

## 5. Limits and follow-ups

- macOS desktop backend is **not implemented**; macOS keeps returning
  `unsupported` for every `vd_*` desktop tool.
- Real-hardware TCC verification has not happened (no Mac attached).
- `npm run dist:mac` currently builds only an unsigned `--dir` app in CI; dmg
  creation and notarization are not verified.
- Windows Authenticode signing remains blocked on a trusted certificate
  (Alpha 22 carry-over).
- Next Alpha candidate: decide macOS semantics, implement `vdmcp-core` macOS
  backend + AX-based `vdmcp-uia` + AppKit probe app, then run the checklist in
  §4 on real hardware.
