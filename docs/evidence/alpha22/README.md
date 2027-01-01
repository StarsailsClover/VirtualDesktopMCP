# Alpha 22 — release finish (evidence)

Version `26.0.0-alpha.22`, 2027-01-02, Linux VM + Windows 11 real machine.
Design record: `_devdocs/alpha22-release.md`.

Alpha 22 is a release-finish pass: no UI layout, Rust protocol or MCP behaviour
change. It bumps the version everywhere, adds reusable Windows release
verification scripts, re-runs the silent-install smoke and records the
Authenticode certificate status honestly: **Windows builds are still unsigned**
(4/4 artifacts `NotSigned`; the `-RequireValid` gate exits 1 as expected).

## Linux VM (Electron 45.8.2, xvfb 1440×900)

- `linux-npm-test.log` — `npm test`: **42 passed, 0 failed**.
- `linux-cargo-test.log` — `cargo test --workspace`: **56 passed** (core 7,
  harness lib 12, parallel 11, http 10, mcp 10, uia 6).
- `linux-cargo-build.log` — `cargo build --release` clean (release binaries
  report `26.0.0-alpha.22`).
- `linux-monitor-build.log` — `npm run build` clean (Vite 8.4.5).
- `linux-dist.log` — `npm run dist:linux` (electron-builder 26.18.0, AppImage):
  `VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage` **127,392,864 B**
  (SHA-256 `a098b43875051e6c7932e78995d5b628cdf2fa14e18b1ca98742778c6a207762`);
  `linux-unpacked` 74 files, `du -sb` **291,291,947 B**.
- `linux-packaged-env.{png,json,log}` — packaged
  `release/linux-unpacked/virtualdesktopmcp --no-sandbox` with
  `scripts/prelude-release-env.js`, exit 0:
  `ok: true`, `appVersion: 26.0.0-alpha.22`, `packaged: true`,
  `platform: linux`; `serverPath` / `harnessPath` / `resourcesDir` point into
  the packaged `release/linux-unpacked` tree. Snapshot `theme: dark` (headless
  Linux nativeTheme defaults to dark) and `version: 26.0.0-alpha.22`.

## Windows 11 real machine (Electron 45.8.2)

- `win-npm-test.log` — `npm test`: **42 passed, 0 failed**.
- `win-cargo-test.log` — `cargo test --workspace`: **44 passed** (core 7,
  harness 12, http 10, mcp 9, uia 6; `parallel_tasks.rs` is `#![cfg(unix)]`
  and one `vdmcp-mcp` test is `#![cfg(not(windows))]`).
- `win-cargo-build.log`, `win-monitor-build.log`, `win-dist.log` — release build
  and `npm run dist:win` (electron-builder 26.18.0) succeed. The log explicitly
  reports `no code signing certificate configured, signing is skipped` for the
  bundled binaries, app exe, uninstaller helper and setup.
- `win-signing-report.json` / `.log` — `verify-win-signing.ps1` report mode
  (`exit 0`): **0/4 Valid, 4/4 NotSigned**, `ok: false`:
  - installer `VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe`:
    122,525,278 B, SHA-256 `522f344580f68f4e500d4081801ed854afb2f2e46c7ba6d767b14e6fa9d803d3`
  - app `win-unpacked\VirtualDesktopMCP.exe`: 250,922,496 B, SHA-256 `8109b21dc9cdff9d12984b7fe2f485f346b916b6b1a74acd2ad6e0104d83e5fd`
  - `win-unpacked\resources\bin\vdmcp-mcp.exe`: 2,300,928 B, SHA-256 `0ea52a6f16a824c086199e0c958ea5638977b8d905523250c2440a6c8d3240bc`
  - `win-unpacked\resources\bin\vdmcp-harness.exe`: 880,128 B, SHA-256 `28adaee06f61f91f7ed63cb81a8a44f11809c3535c029ec60e102ef59d2a1cf8`
  `verify-win-signing.ps1 -RequireValid` exits **1** on this unsigned build
  (expected gate behaviour, observed manually).
  `win-unpacked`: 76 files / **378,684,539 B**.
- `silent-install-summary.json` / `silent-install-run.log` —
  `scripts/silent-install-smoke.ps1 -Setup <setup.exe> -OutDir docs/evidence/alpha22 -Version 26.0.0-alpha.22`:
  `ok: true`, all 20 checks true, no failed checks / error. Flow:
  `setup.exe /S /D=%TEMP%\vdmcp-silent-install-<id>` (exit 0) → installed
  `VirtualDesktopMCP.exe` launched with `prelude-release-env.js` (exit 0) →
  raw uninstaller `/S` (exit 0). Asserted: installed exe exists, uninstaller
  found, Start Menu + Desktop shortcuts created, screenshot/snapshot written,
  probe `ok: true`, `packaged: true`, `appVersion: 26.0.0-alpha.22`,
  `platform: win32`, `resourcesDir` / `serverPath` / `harnessPath` under the
  install directory, install directory removed, both new shortcuts removed,
  0 new `VirtualDesktopMCP` / `vdmcp*` processes. New shortcuts recorded:
  `%APPDATA%\Microsoft\Windows\Start Menu\Programs\VirtualDesktopMCP.lnk` and
  desktop `VirtualDesktopMCP.lnk` (actual desktop folder is redirected to
  `D:\Users\Sails\Desktop` on this machine).
- `installed-env.{png,json,out.log,err.log}` — the installed-copy smoke
  (stderr empty). `smoke prelude` log line:
  `ok: true`, `appVersion: 26.0.0-alpha.22`, `electron: 45.8.2`,
  `chrome: 156.0.8078.159`, `node: 24.24.0`, `platform: win32`, `packaged: true`,
  `serverPath` / `harnessPath` under the temp install dir's `resources\bin`;
  snapshot `version: 26.0.0-alpha.22`, `theme: dark` (OS dark theme), 1440×900.
  The screenshot visibly shows `监视台 · 26.0.0-alpha.22` in the sidebar brand.

## Authenticode status (blocked, no trusted certificate)

Checked on 2027-01-02 before deciding not to claim a signature:

- Windows `Cert:\CurrentUser\My` and `Cert:\LocalMachine\My` `CodeSigningCert`
  stores: **0** certificates each.
- `CSC_LINK` / `WIN_CSC_LINK` unset in the Windows environment; `signtool.exe`
  not on `PATH`.
- VM `~/.codex/private/AGENTS-secrets.md` has no certificate/code-signing
  section (keyword scan 0 hits); no `.pfx` / `.p12` files under the VM home.
- electron-builder log: `no code signing certificate configured, signing is
  skipped`; report: 4/4 `NotSigned`.

No self-signed certificate was substituted for a trusted release signature.
To finish signing later, supply a trusted code-signing certificate through
`WIN_CSC_LINK` (preferred by electron-builder's Windows signer) or `CSC_LINK`,
plus `CSC_KEY_PASSWORD` (or `win.signtoolOptions` in `monitor/package.json`),
rerun `npm run dist:win`, then run:

`pwsh -NoProfile -ExecutionPolicy Bypass -File monitor/scripts/verify-win-signing.ps1 -RequireValid`

## Reproduce

- Linux VM (`export PATH="$HOME/.cargo/bin:$PATH"` first if cargo is not on
  PATH):
  - `(cd monitor && npm test)` → `linux-npm-test.log`
  - `cargo test --workspace`, `cargo build --release` → `linux-*-test/build.log`
  - `(cd monitor && npm run build && xvfb-run -a npm run dist:linux)` →
    `linux-monitor-build.log`, `linux-dist.log`
  - Packaged env probe:

    `VDMCP_MONITOR_SMOKE_OUT=... VDMCP_MONITOR_SMOKE_INFO=... VDMCP_MONITOR_SMOKE_PRELUDE=$PWD/monitor/scripts/prelude-release-env.js VDMCP_MONITOR_SMOKE_OPTS='{"target":"","mode":"release"}' VDMCP_MONITOR_SMOKE_DELAY=2600 VDMCP_MONITOR_DISABLE_GPU=1 xvfb-run -a -s "-screen 0 1440x900x24" ./monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox`

- Windows (`powershell`/`pwsh`, repo root; do not pass `--no-sandbox` on
  Windows):
  - `npm test` in `monitor\`, `cargo test --workspace`, `cargo build --release`
  - `npm run build`, `npm run dist:win` in `monitor\`
  - `pwsh -NoProfile -File monitor\scripts\verify-win-signing.ps1 -OutFile docs\evidence\alpha22\win-signing-report.json`
  - `pwsh -NoProfile -File monitor\scripts\silent-install-smoke.ps1 -Setup monitor\release\VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe -OutDir docs\evidence\alpha22 -Version 26.0.0-alpha.22`

## Limits

- Windows Authenticode signing is **not done** — blocked on a trusted
  certificate (see above); the shipped artifacts are unsigned.
- macOS verification has not started; it is the next roadmap layer after
  Alpha 22.
- CI YAML was unchanged in Alpha 22 and is still only locally validated; it
  has not been observed on GitHub-hosted runners.
- `cargo fmt --check` remains excluded because the pre-existing tree is not
  rustfmt-clean.
- Windows `cargo build --release` first failed with `os error 5` on
  `target\release\vdmcp-target.exe` because a stale `vdmcp-target.exe --version`
  process (PID 29428) was still running; after stopping that project test
  process the build succeeded. No project source change was needed.
