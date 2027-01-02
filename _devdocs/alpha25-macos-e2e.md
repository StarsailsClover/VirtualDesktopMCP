# Alpha 25 — macOS end-to-end: `vdmcp-mcp` and `vdmcp-harness` on the shared desktop

<!-- GitHub@StarsailsClover -->

Version `26.0.0-alpha.25`. Branch `v26.0`, 2027-01-02.

## 0. Goal

Alpha 24 proved the macOS *backend* (registry desktop, CGWindowList, capture,
AXUIElement trees, CGEvent input) with `desktop macos-smoke`, which talks to
`vdmcp-core` / `vdmcp-uia` directly. Alpha 25 closes the next gap: the real
product path on macOS — an MCP client spawning `vdmcp-mcp` over stdio (and
`vdmcp-harness` driving its embedded `vdmcp-mcp` children) — had never run on
macOS. The existing `desktop mcp-smoke` and `desktop harness-smoke` commands
were written for Windows semantics; this pass makes them work on macOS and
runs both in the macOS CI job.

## 1. What changed

| File | Change |
| --- | --- |
| `crates/vdmcp-core/src/mac.rs` | `launch()` moves the `Child` to a detached waiter thread (`child.wait()`), so a process killed with SIGKILL is reaped instead of lingering as a zombie of `vdmcp-mcp` — `kill(pid, 0)` now reports it gone (needed by the harness smoke's "target gone after close" check, and prevents zombie build-up in long-lived sessions). |
| `crates/vdmcp-target/src/macos/main.swift` | `keyDown` logs `key <keyCode>` before the text, mirroring the Win32 probe's `key <vk>` (macOS return = 36, Windows VK_RETURN = 13). The Edit field is polled every 100 ms (and in `controlTextDidChange`) so AXValue writes from another process are logged as `edit <value>` just like user typing. |
| `crates/vdmcpd/src/main.rs` | `desktop mcp-smoke`: the `vd_input` check expects `key 36` on macOS and `key 13` elsewhere. `desktop harness-smoke`: on macOS the isolation check becomes `shared_desktop_visible` (the probe window *is* on the user desktop — the documented shared-desktop semantics) instead of `no_leak_to_user_desktop`; everything else (task start, launch/windows steps, screenshot, 17-step plan, status, negative op, close/target gone) is unchanged. |
| `.github/workflows/ci.yml` | macOS job runs `desktop mcp-smoke` (`--out docs/evidence/alpha25-macos/mcp`) and `desktop harness-smoke` (`--out docs/evidence/alpha25-macos/harness`), logs to `mcp-smoke.log` / `harness-smoke.log`, and uploads artifact `macos-e2e-smoke`. |
| version | `26.0.0-alpha.25` everywhere. |

## 2. What the two e2e smokes cover on macOS

`vdmcp desktop mcp-smoke --server vdmcp-mcp --target vdmcp-target --out …/mcp`:

1. MCP handshake (`initialize`, `notifications/initialized`, `ping`) and
   `tools/list` (13 tools).
2. `vd_status` (`platform_supported: true`, `uia_supported: true`).
3. `vd_open` → registry desktop, `vd_list`, `vd_launch --log … wait:true` → probe
   pid + window, `vd_windows`.
4. `vd_screenshot` → PNG image block + `mcp-screenshot.png`, ≥ 2 distinct
   colours.
5. `vd_scan` (Increment / Enable me / Count: 0 / Edit id 101), `vd_find`
   ("点击 Increment 按钮" score 100), `vd_act` invoke Increment (`changed`,
   probe stable) → `Count: 1`.
6. `vd_act` on the checkbox → `toggle_state: on`; `vd_act set_value` on Edit 101
   → `from mcp`.
7. `vd_input`: click (60,40) → `click 60 40 left`, text `hi` → `text hi`, key
   `enter` → `key 36`.
8. Negative: `vd_screenshot {window: 1}` rejected as not on a managed desktop.
9. `vd_close`, `vd_close_desktop`, `vd_list` empty.

`vdmcp desktop harness-smoke --harness vdmcp-harness --target vdmcp-target --out …/harness`:
`vd_task_start` (spawns a `vdmcp-mcp` child and opens `vdmcp-harness-<pid>`) →
`vd_task_step launch` / `windows` → `shared_desktop_visible` → `vd_task_screenshot`
(image block + file in `out_dir`) → `vd_task_run` with the 17-step plan (find,
act invoke, expect `Count: 1`, checkbox toggle, set value, expect value, input
click / text / enter, expect log lines `click 60 40 left`, `text hi`,
`button 1`, `checkbox 1`, `edit from harness`) → `vd_task_status` counts →
negative unknown op → `vd_task_close` (killed list, task forgotten, target gone).

Both smokes need Accessibility + Screen Recording on the runner (they do real
capture / AX / input); the hosted macOS runner has both granted (Alpha 24
evidence).

## 3. Local verification

`cargo check --workspace --target aarch64-apple-darwin` clean; `cargo test --workspace`
on Linux passed (one `parallel_tasks` case flaked under load and passed on
rerun — pre-existing timing sensitivity, unrelated to this pass).

## 4. CI run

Run `53296283068` (commit `dcf0dc265227`) — all three jobs green on the first
try: linux 1 m 0 s, windows 1 m 54 s, macos 2 m 26 s (job `165051743170`,
`macos-26-arm64` image `20261215.0569.1`, macOS 26.7.3). Release build 56.04 s;
workspace tests 56; monitor 42/42; packaged env smoke `ok: true`
(`26.0.0-alpha.25`). macOS job steps: `doctor` ok → `desktop macos-smoke` PASS →
`desktop mcp-smoke` **PASS** (18/18 checks) → `desktop harness-smoke` **PASS**
(12/12 checks, 17-step plan executed 17/17, status 19/19) → package + env
smoke. Evidence: `docs/evidence/alpha25-macos/` (mcp/, harness/, both smoke
logs, packaged env, cleaned `macos-ci.log`).

## 5. Known limits / next candidates

- Still no personal Mac hardware run; no DMG / Developer ID signing.
- `desktop mcp-smoke` / `desktop harness-smoke` require TCC grants on macOS and
  therefore fail (rather than skip) on a runner without them; the TCC-free
  backend check remains `desktop macos-smoke`.
- Not covered on macOS yet: `vd_attach` cross-session attach through the real
  MCP server, MCP over Streamable HTTP (`--http`), and the packaged monitor
  actually driving a desktop end-to-end.
