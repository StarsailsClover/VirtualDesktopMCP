# Alpha 23 — macOS CI baseline (evidence)

<!-- GitHub@StarsailsClover -->

Workflow run `53290829778` (push `3af464f`, branch `v26.0`), 2027-01-02.
Design record and gap audit: `_devdocs/alpha23-macos.md`.

First macOS run was `53289842524` (push `8008ef2`): three jobs green, macOS
job `165031555438` 1m53s. It exposed a hard-coded `Ctrl K` palette hint in the
macOS screenshot; `WindowStage.tsx` was fixed to show `⌘ K` on macOS and the
run below re-verified the whole job.

## Run `53290829778` — all three jobs green

- linux `165034649517`: success, 55s.
- windows `165034649679`: success, 1m58s.
- macos `165034649732`: success, **1m42s** (11:37:04Z → 11:38:46Z), queued
  about 10 minutes on the shared pool; runner `macos-26-arm64` Apple Silicon,
  macOS **26.7.3** (25G342), runner agent 2.338.2, image `20261215.0569.1`,
  region `westus`, Node 22 + npm cache hit.

Steps observed in `macos-ci.log`:

- `cargo build --workspace --release` — 37.07 s.
- `cargo test --workspace` — **50 passed, 0 failed**: core 7, harness lib 12,
  `parallel_tasks` 5 (the other 6 cases are `#[cfg(target_os = "linux")]`),
  http 10, mcp 10, uia 6; test profile build 14.00 s.
- `cargo run -p vdmcpd --release -- doctor` — `platform_supported: false`,
  `verdict: unsupported (Windows-only backend)`, exit 0.
- `npm ci` (Electron 45.8.2 binary downloaded) → `npm test` **42/42**
  (`# pass 42`, `# fail 0`) → `npm run build` (Vite 8.4.5).
- `CSC_IDENTITY_AUTO_DISCOVERY=false npm run dist:mac -- --dir` —
  electron-builder 26.18.0, `platform=darwin arch=arm64 electron=45.8.2`,
  `appOutDir=release/mac-arm64`, log
  `skipped macOS application code signing … CSC_IDENTITY_AUTO_DISCOVERY=false`.
  Output `monitor/release/mac-arm64/VirtualDesktopMCP.app` (unsigned `--dir`,
  no dmg, no notarization).
- Packaged env smoke with `scripts/prelude-release-env.js`
  (`VDMCP_MONITOR_DISABLE_GPU=1`, `VDMCP_MONITOR_SMOKE_DELAY=2600`) — exit 0,
  `smoke prelude:` line:
  `ok: true`, `appVersion: 26.0.0-alpha.22`, `electron: 45.8.2`,
  `chrome: 156.0.8078.159`, `node: 24.24.0`, `platform: darwin`,
  `packaged: true`, `resourcesDir` at
  `…/VirtualDesktopMCP.app/Contents/Resources`, `serverPath` / `harnessPath`
  at `…/Contents/Resources/bin/vdmcp-mcp` and `vdmcp-harness`.
- Artifact `macos-packaged-env` uploaded. Local copies:

| File | Size | SHA-256 |
|---|---|---|
| `packaged-env.png` | 41,346 B | `8a68caf994bef891c3d67e98f14a00b61c9b3fe07cbd47f4f8f6f05a6dfa8e5e` |
| `packaged-env.json` | 723 B | `a993738f897b62c2d3304788d42a585b75852a8e2fee22c9a32e2229330d4c1b` |
| `packaged-env.log` | 603 B | `86919d7f0e48059f03442e2d7141d499eff46538052cebd10b2052592d8c2b67` |
| `macos-ci.log` | 48,082 B | `bf39ee2a65406b993bde54e2fef4d1889bbe026f8e77324c3e4db5b4a2a0db0a` |

`packaged-env.png` — 1120×688 RGB (the runner display clamps the requested
1440×900 window), theme `light`. Shows `VirtualDesktopMCP / 监视台 ·
26.0.0-alpha.22`, sidebar `已连接`, stage banner
`当前系统不支持私有桌面（仅支持 Windows）。`, and the palette button now
reads `⌘ K` (was `Ctrl K` in run `53289842524`). `packaged-env.json` snapshot:
`bridge: true`, `live: true`, `version: 26.0.0-alpha.22`, `theme: light`,
`windows: 0`, `tasks: []`.

`macos-ci.log` is the raw `gh run view --job=165034649732 --log` with the
`job`/`step` columns and ISO timestamps stripped, ANSI colours removed.

## Notes

- macOS was **not** verified on real hardware: no Mac is attached. TCC grants
  (Accessibility, Screen Recording) cannot be issued on hosted runners, so
  `vdmcp-core` / `vdmcp-uia` macOS behaviour remains `unsupported`
  (`stub.rs`); the monitor banner says so.
- Not produced: DMG, Developer ID signature, notarization.
