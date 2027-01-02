# Alpha 24 — macOS shared-desktop backend, AXUIElement UI trees and AppKit probe

<!-- GitHub@StarsailsClover -->

Version `26.0.0-alpha.24`. Branch `v26.0`, 2027-01-02.

## 0. Goal

Alpha 23 proved the workspace builds, tests, packages and launches on GitHub's
macOS runner, and audited the gap: `vdmcp-core` and `vdmcp-uia` compiled the
`stub.rs` modules on macOS, `vdmcp-target` was Win32-only and `vdmcpd doctor`
said `platform_supported: false`. This pass implements the macOS desktop
backend so `vdmcp-core`, `vdmcp-uia`, `vdmcp-target`, `vdmcpd`, `vdmcp-mcp`
and the Electron monitor all work on macOS.

## 1. Semantics: shared desktop + TCC permissions

macOS has no public equivalent of `CreateDesktopW` (private desktop objects
inside a window station). A macOS "desktop" is therefore a **shared-desktop
session**:

- A `Desktop` is a named registry entry under `$TMPDIR/vdmcp-desktops/<name>.desk`
  (plain text: `owner <pid>` + one `pid <n>` line per launched app). Creating
  an existing live desktop fails; a stale entry (dead owner) is replaced.
- Launched apps run on the user's current desktop (they are not hidden).
  `windows()` filters `CGWindowListCopyWindowInfo` (layer 0, on-screen) by the
  pids registered on that desktop, so a desktop only sees the windows of the
  processes launched on it.
- Input is delivered per-process with `CGEventPostToPid` (no hardware cursor
  movement). Click coordinates are client-relative to the CG window frame
  (top-left origin). Text is sent as Unicode keyboard events
  (`CGEventKeyboardSetUnicodeString`), keys via macOS virtual key codes.
  `CGEventPostToPid` skips the window server, so AppKit silently drops pointer
  events that carry no window address: every mouse event is created from a
  private `CGEventSource` and stamped with fields **40** (target pid), **45**
  (source state relabelled to HID system state — a private state id is
  dropped), **51** (target window number) and **58** (window-addressed
  routing), **91/92** (window under pointer / handler window). 51 and 58 are
  load-bearing (either alone delivers nothing); the location stays global
  top-left. Keyboard events carry the private source, zero flags and field 40.
  This is what turned the CI click/typing checks from failing (run
  `53293299788`) into passing (run `53293975829`).
- Screenshots use `/usr/sbin/screencapture -x -o -t png -l <windowid>` and are
  decoded with the `png` crate.
- UI trees use Accessibility (`AXUIElementCreateApplication`), walking
  `AXChildren`, mapping AX roles onto the same shared control types and
  Windows-compatible `type_id`s. `invoke` performs `AXPress`; `set_value` /
  `get_value` use `AXValue`.
- TCC: Accessibility gates AX + `CGEventPostToPid`; Screen Recording gates
  `screencapture` and window names. `vdmcpd doctor` reports both
  (`vdmcp_core::permissions()`) and gives a `partial` verdict with the exact
  System Settings → Privacy & Security hint when a permission is missing.
  Desktop registry operations (create / verify / open / launch / list windows /
  cleanup) work **without** any TCC permission.

## 2. Code map

| File | What it does |
| --- | --- |
| `crates/vdmcp-core/src/lib.rs` | `cfg` dispatch windows → `win`, macOS → `mac`, other → `stub`; `platform_supported()` = windows \|\| macos; new `Permissions` + `permissions()`. |
| `crates/vdmcp-core/src/mac.rs` | `Desktop` registry, `launch`, `windows`/`windows_of`/`wait_for_window`, `capture` (+ PNG decode), `move_client`/`click_client`/`type_text`/`press_key`/`release_key`, `kill`, `station_desktops`, `permissions`, unit tests. |
| `crates/vdmcp-uia/src/lib.rs` | same `cfg` dispatch for the UIA layer; `platform_supported()` = windows \|\| macos. |
| `crates/vdmcp-uia/src/mac.rs` | AXUIElement traversal, role/type mapping, `scan`/`find`/`probe`/`invoke`/`set_value`/`get_value`/`signature`/`match_control`, untrusted-Accessibility error hint, unit tests. |
| `crates/vdmcp-target/build.rs` | On macOS targets runs `xcrun swiftc -O` to build `src/macos/main.swift` into `$OUT_DIR/vdmcp-target-probe`; writes an empty placeholder elsewhere (so `include_bytes!` always compiles). |
| `crates/vdmcp-target/src/macos/main.swift` | AppKit probe window (480×320): `Increment` button, `Enable me` checkbox, `Count: 0` label, text field with accessibility identifier `101`; logs `start`, `window_created`, `controls_created`, `button N`, `checkbox 0/1`, `click x y left\|right`, `text …`, `edit …`, `destroy` to `--log <path>` (default `NSTemporaryDirectory()/vdmcp-target.log`). |
| `crates/vdmcp-target/src/main.rs` | macOS `main` extracts the embedded helper to `$TMPDIR/vdmcp-target-probe/probe-<hash>` (chmod 755) and `exec`s it so the launched pid stays the window owner pid. |
| `crates/vdmcpd/src/main.rs` | `doctor` reports backend + TCC permissions; new `vdmcp desktop macos-smoke --target <path> --out <dir> --timeout 20`. |
| `crates/vdmcp-mcp/src/lib.rs` | Tool descriptions / server instructions describe macOS shared-desktop semantics; the "unsupported platform" tests are gated to `not(any(windows, macos))`. |
| `.github/workflows/ci.yml` | macOS job: doctor log + `desktop macos-smoke` + `macos-desktop-smoke` artifact. |

`vdmcp-harness` keeps its no-op `imp` on macOS: there is no private desktop to
re-host into, so harness tasks simply use the shared-desktop sessions created
through the embedded MCP server.

## 3. `desktop macos-smoke` — what is checked without a Mac

`vdmcpd desktop macos-smoke` launches `vdmcp-target` through the macOS
`Desktop` and writes `macos-smoke-report.json` plus `macos-target.log` and
(if Screen Recording is granted) `macos-smoke-capture.png` to `--out`.

Required checks (no TCC needed; the command fails if any is false):

| Check | Meaning |
| --- | --- |
| `desktop_verified` | `Desktop::create` + `verify()` returns the created name. |
| `process_launched` | `launch` returned a live pid (probe helper embedded and exec'd). |
| `window_found` | `wait_for_window(pid)` found a window > 40 px wide/high. |
| `window_listed_on_desktop` | `desktop.windows()` contains that window. |
| `open_attached_verify` | a second handle (`Desktop::open`) verifies the same desktop. |
| `registry_cleanup` | after `kill(pid)` and dropping the owner, `Desktop::open` fails. |

TCC-gated checks (recorded under `tcc_checks`, skipped with a reason when the
permission is absent):

- `capture` (Screen Recording): `capture(hwnd)` succeeds, `distinct_colours() > 1`,
  PNG saved to `macos-smoke-capture.png`.
- `ax` (Accessibility): `scan` finds `Increment` Button, `Enable me` CheckBox
  (toggleable), `Count: 0` Text and Edit with `automation_id == "101"`;
  `match_control("点击 Increment 按钮")` picks the button; `invoke` logs
  `button 1`; `set_value` + `get_value` round-trips `vdmcp ok`.
- `input` (Accessibility): `move_client(60,40)` + `click_client(60,40,Left)`
  log `click 60 40 left`; `type_text("vdmcp ok")` logs `text vdmcp ok`;
  when Screen Recording is also granted the window title must contain
  `vdmcp ok` (window names come from CGWindowList and need that permission).

## 4. Local verification (Linux VM, no Mac)

- `cargo check --workspace --target aarch64-apple-darwin` — type-checks the
  macOS branches of `vdmcp-core`, `vdmcp-uia`, `vdmcp-target`, `vdmcpd`,
  `vdmcp-mcp` (including the `extern "C"` bindings and the macOS-only call
  sites). It cannot link, cannot run `swiftc` (build.rs falls back to the stub
  with a warning) and cannot execute anything.
- `cargo test --workspace` on Linux — 56 tests pass, including the `stub`
  paths and the new macOS-only unit tests compiled out.

## 5. CI runs (macOS runner)

| Run | Commit | What it showed |
| --- | --- | --- |
| `53293299788` | `af8842d` | First green run of the new backend: `cargo check --target aarch64-apple-darwin` passed, Swift probe compiled on the runner, `doctor` → `platform_supported: true`, TCC `accessibility=true screen_recording=true` on the hosted runner (so both TCC checks ran for real!). Required checks 6/6 true; `capture` 480×352, 579 distinct colours; `ax` 5 controls, `AXPress` on Increment → `button 1`, `set_value("vdmcp ok")` round-tripped; **`input` failed** (`click_logged=false`, `text_logged=false`). |
| `53293975829` | `26feeae` | After window-addressed mouse events + acceptsFirstMouse: everything passed — `input` `click_logged=true`, `text_logged=true`, window title `VDMCP Target | vdmcp ok`; AX, capture, input all `ok: true`. |
| `53294391691` | `0990150` | Final: `passed` now also requires every TCC check that ran; all three jobs green (linux 51 s, windows 1 m 54 s, macos 1 m 59 s), workspace tests 56 on all platforms, packaged env smoke `ok: true` (`26.0.0-alpha.24`); evidence archived under `docs/evidence/alpha24-macos/`. |

Runs `53293975829` and later also show the packaged macOS app on the runner:
the "当前系统不支持私有桌面" banner is gone (the monitor now sees
`platform_supported: true` and renders the normal "还没有私有桌面 / 新建私有桌面"
stage), sidebar `监视台 · 26.0.0-alpha.24`, palette hint `⌘ K`.

## 6. Known limits / follow-ups

- Verified on the GitHub-hosted macOS runner (`macos-26-arm64`, macOS 26.7.x)
  where Accessibility and Screen Recording were already granted to the runner
  process. On a real Mac the user must grant Accessibility + Screen Recording
  in System Settings → Privacy & Security for the app running `vdmcp`
  (terminal, Electron app, …); without them the TCC checks report `skipped`
  and the required checks still pass.
- `CGEventPostToPid` pointer events rely on undocumented CGEvent fields
  51/58 (found through public reverse-engineering reports, verified on the
  runner). A future macOS release could change that; the smoke's `input`
  check would catch it.
- `screencapture -l` expects a CGWindowID; we pass the CG window number
  returned by `CGWindowListCopyWindowInfo`.
- The AppKit probe's `keyDown` typing path and `AXPress` depend on the app
  being frontmost / key; `NSApp.activate(ignoringOtherApps: true)` is called
  on launch but a real Mac may need a click to focus first.
- Real-hardware checklist remains in `_devdocs/alpha23-macos.md` §4 (TCC
  grants, DMG, Developer ID signing + notarization, packaged app smoke with
  permissions).
