# Alpha 24 — macOS shared-desktop evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53294391691](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53294391691)
on `v26.0` (commit `09901505a404`), all three jobs green:

| Job | ID | Result | Duration |
| --- | --- | --- | --- |
| linux | 165047699773 | success | 51 s |
| windows | 165047700237 | success | 1 m 54 s |
| macos | 165047700116 | success | 1 m 59 s |

macOS runner: `macos-26-arm64`, image `20261215.0569.1`, macOS 26.7.3 (25G342).
`cargo build --workspace --release` 51.22 s (the embedded Swift probe compiled on
the runner via `xcrun swiftc`), `cargo test --workspace` 56 passed (core 11 =
7 + 4 macOS-only, harness lib 12, `parallel_tasks` 5, http 10, mcp 9 — one
non-Windows test now `not(any(windows, macos))` — uia 9 = 6 + 3 macOS-only),
monitor `npm test` 42/42, `npm run build` clean, `dist:mac -- --dir` produced
the unsigned `VirtualDesktopMCP.app` (electron-builder 26.18.0, Electron 45.8.2,
`arm64`).

## `vdmcp doctor` (macOS job)

```
platform_supported: true
backend: macos shared desktop (CGWindowList + CGEventPostToPid + screencapture, AXUIElement UI trees)
permissions: accessibility=true screen_recording=true
station_desktops:
probe_desktop: vdmcp-doctor-2852-0 (verified: vdmcp-doctor-2852-0)
verdict: ok
```

The hosted runner already has Accessibility and Screen Recording granted to
the job process, so the TCC-gated checks ran for real (they would report
`skipped` on a runner without those permissions).

## `vdmcp desktop macos-smoke` (macOS job)

`smoke.log` / `macos-smoke-report.json` / `macos-target.log`:

- desktop `vdmcp-mac-2855-0`, probe pid 2857, window `0x1e` "VDMCP Target"
  480×352 at (100,316).
- Required checks (no TCC): `desktop_verified`, `process_launched`,
  `window_found`, `window_listed_on_desktop`, `open_attached_verify`,
  `registry_cleanup` — **6/6 true**; `required_ok: true`.
- TCC checks: **all `ok: true`**, `tcc_ok: true`:
  - `capture`: 480×352, **579** distinct colours → `macos-smoke-capture.png`.
  - `ax`: 5 controls (`Button:"Increment"`, `CheckBox:"Enable me"`,
    `Text:"Count: 0"`, `Edit:""` id `101`, `Text:"VDMCP Target"`);
    `match_control("点击 Increment 按钮")` → `Increment`; `invoke` via `AXPress`
    → probe log `button 1`; `set_value("vdmcp ok")` → `get_value` = `vdmcp ok`.
  - `input`: `move_client(60,40)` + `click_client(60,40,Left)` → probe log
    `click 60 40 left`; `type_text("vdmcp ok")` → log `text vdmcp ok`, window
    title `VDMCP Target | vdmcp ok`.
- `passed: true`.

Probe log (`macos-target.log`):

```
start
window_created
controls_created
button 1
click 60 40 left
text vdmcp ok
```

Iteration history (same CI, earlier commits):

- run `53293299788` (commit `af8842d`): backend compiled + ran, capture and AX
  checks passed, **input failed** (`click_logged=false`, `text_logged=false`) —
  `CGEventPostToPid` drops pointer events that carry no window address.
- run `53293975829` (commit `26feeae`): after stamping fields 40/45/51/58/91/92
  and accepting first mouse, all TCC checks passed.
- run `53294391691` (commit `0990150`): same, plus `passed` now also requires
  every TCC check that ran.

## Packaged macOS app

`packaged-env.{png,json,log}` (from the same run): `ok: true`,
`appVersion: 26.0.0-alpha.24`, `electron: 45.8.2`, `platform: darwin`,
`packaged: true`; snapshot `version: 26.0.0-alpha.24`, `live: true`.
Screenshot 1120×688, light: sidebar `VirtualDesktopMCP / 监视台 · 26.0.0-alpha.24`,
palette hint `⌘ K`, stage shows **"还没有私有桌面 / 新建私有桌面"** — the
"当前系统不支持私有桌面（仅支持 Windows）" banner is gone because macOS now
reports `platform_supported: true`.

## Files

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `doctor.log` | 279 | `e16cabe3aeaddeaa47b3f1a9116cd0a2ea936b942ea95028e0e1b58c55be1d98` |
| `smoke.log` | 1059 | `31179ae9c867b77695601a8c5d9ce4d2a39bf8f75931efdc83a3bf4e4e315df4` |
| `macos-smoke-report.json` | 1409 | `0f6da0417107045653a343e1179667798d3350c027a88bcd4c79bcd15610e6b3` |
| `macos-target.log` | 78 | `7958f725606ba912a419d3fb61d08697bea8a97cdec95360ea1498955a97896c` |
| `macos-smoke-capture.png` | 10207 | `b729a493bf1c1cc1c8b8544383e2d6a37495059065c6a1a0413e85e650832454` |
| `packaged-env.png` | 36159 | `b9fe247ed3b5373689e43b1d66b36837bef9ee232d0b8562713a57af6e74cd46` |
| `packaged-env.json` | 723 | `f1fb915f9f7a063da3102a1e8cb57da9aaca369b8681980200a766efa6c0ce0b` |
| `packaged-env.log` | 603 | `8f5f4981547c653d3c295ffe95d9c29982a84f4d5e30105391b14dac2d9760b1` |
| `macos-ci.log` | 51570 | `dbc7899955b2d5a684c716b7461f85b9b96f3e8f758a8e3241721a39339b72de` |

`macos-ci.log` is the macOS job log with the job/step columns, ISO timestamps
and ANSI colour codes stripped.
