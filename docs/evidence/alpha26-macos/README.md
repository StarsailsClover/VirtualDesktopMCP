# Alpha 26 — macOS Streamable HTTP + cross-session `vd_attach` evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53297682796](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53297682796)
on `v26.0` (commit `0c9ae547cd0c9d29609092fc09cafbc8e22b240c`), all three jobs green:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165056192547 | success | 12:30:57 → 12:31:55 | 58 s |
| windows | 165056192191 | success | 12:30:56 → 12:32:44 | 1 m 48 s |
| macos | 165056192419 | success | 12:30:57 → 12:33:48 | 2 m 51 s |

macOS runner: `macos-26-arm64`, image `20261215.0569.1`, macOS 26.7.3 (25G342).
`cargo build --workspace --release` finished in 1 m 04 s; `cargo test --workspace`
56 passed (core 11, harness lib 12, `parallel_tasks` 5, http 10, mcp 9, uia 9);
monitor `npm test` 42/42; unsigned `dist:mac -- --dir` (`platform=darwin arch=arm64
electron=45.8.2`); packaged env smoke `smoke prelude: {"ok":true,"appVersion":
"26.0.0-alpha.26",...,"packaged":true}`. The macOS job ran, in order: `doctor`
ok → `desktop macos-smoke` PASS → `desktop mcp-smoke` PASS → `desktop harness-smoke`
PASS → **`desktop http-smoke` PASS (44/44 checks, first run)** → monitor build /
package / env smoke.

## `desktop http-smoke` — `vdmcp-mcp --http` + `vdmcp-harness --http` over real sockets

`http/http-report.json`: `version 26.0.0-alpha.26`, `transport streamable-http`,
**`passed: true`**, **44/44 checks true**. Two services were spawned on ephemeral
loopback ports (`vdmcp-mcp` `127.0.0.1:49319`, `vdmcp-harness` `127.0.0.1:49320
--server …/vdmcp-mcp`) with bearer tokens passed via `VDMCP_HTTP_TOKEN` /
`VDMCP_HARNESS_HTTP_TOKEN`, logs in `http/http-mcp.log` and `http/http-harness.log`.
Four MCP sessions were opened over HTTP (`a`, `b`, `c` on `vdmcp-mcp`; `h` on
`vdmcp-harness`), each with its own 32-hex `Mcp-Session-Id`.

Phase A — `vdmcp-mcp --http`:

- guards: `initialize` without `Authorization` → 401 + `WWW-Authenticate: Bearer
  realm="vdmcp-mcp"`; wrong token → 401; `Origin: http://evil.example` → 403;
  `tools/list` without `Mcp-Session-Id` → 400; unknown session → 404;
- session A: `initialize` (`serverInfo.name = vdmcp-mcp`, `notifications/initialized`
  → 202) → `tools/list` 13 tools incl. `vd_attach` → `vd_open {}` → desktop
  `vdmcp-3324-0` → `vd_launch` probe pid 3326, window `0x36` (54) → `vd_windows`
  → `vd_screenshot` PNG image block saved as `http-mcp-screenshot.png` (10203 B,
  480×352, ≥ 2 colours);
- session B: second `initialize` (different session id) → `vd_attach {desktop:
  vdmcp-3324-0}` → `attached: true`, `verified`, `qualified_name`, `windows: 1`;
  B `vd_list` shows the desktop `attached: true`; B `vd_windows` shows hwnd 54;
  B `vd_find "点击 Increment 按钮"` → `Increment` score 100; B `vd_act` invoke →
  `method: invoke`, `changed: true`, probe stable 0 px moved; then **A** `vd_scan`
  reads `Count: 1` — the attached session acted on A's desktop;
- negatives from B: `Default` → "cannot be attached"; `vdmcp-999999-9` → "cannot
  open desktop"; re-attach of the same desktop → "already managed";
- detach: B `vd_close_desktop` → `attached: true, detached: true, killed: []`,
  B `vd_list` empty; **A** still owns the desktop (`attached: false`), still sees
  hwnd 54 and `Count: 1`, invokes Increment again → `Count: 2`;
- session end: B `DELETE /mcp` → 204, reuse of B's id → 404;
- cleanup: A `vd_close {pid: 3326}` → ok; A `vd_close_desktop` → `attached:
  false, detached: false`; A `vd_list` empty; A `DELETE` → 204; the probe is
  gone (`Desktop::kill` fails — reaped by the Alpha 25 waiter thread).

Probe log `http/http-attach-target.log`:

```
start
window_created
controls_created
button 1
button 2
```

Phase B — `vdmcp-harness --http` + a third MCP session attached to the task desktop:

- guards: harness without token → 401 + `WWW-Authenticate: Bearer
  realm="vdmcp-harness"`; missing / unknown session → 400 / 404;
- session H: `initialize` (`serverInfo.name = vdmcp-harness`, notification 202),
  `tools/list` (9 tools; the 6 `vd_task_start/run/step/status/screenshot/close`
  checked);
- H `vd_task_start` (goal + `out_dir`, no desktop name) → task `task-1`, desktop
  `vdmcp-3340-0` opened by the harness's own `vdmcp-mcp` child, `verified: true`,
  `server.name = vdmcp-mcp`;
- session C (on the `vdmcp-mcp --http` process) `vd_attach {desktop:
  vdmcp-3340-0}` **before any launch** → `attached: true`, `windows: 0`;
- H `vd_task_run` plan 1 (6 steps: `launch`, `windows`, `find`, `act invoke`,
  `expect text "Count: 1"`, `screenshot`) → 6/6 executed, 0 failed; H
  `vd_task_status` → `state: open`, pid 3341, window `0x3f` (63), `failed_count: 0`;
- C `vd_windows` on the task desktop → `[VDMCP Target, hwnd 63, pid 3341]`;
  C `vd_scan` → `Count: 1` + `Increment`; C `vd_act` invoke → `changed: true`;
- H `vd_task_run` plan 2 (`expect text "Count: 2"`, `screenshot`) → 2/2 — the
  invoke issued by the attached session landed on the task desktop;
- C `vd_close_desktop` → `attached: true, detached: true, killed: []`, C list
  empty; H `vd_task_status` still `state: open`, same pid/window,
  `failed_count: 0`;
- C `DELETE` → 204, reuse → 404;
- H `vd_task_close` → `killed: [3341]`, `vd_task_status` is a tool error
  (forgotten), probe gone; H `DELETE` → 204, reuse → 404.

Probe log `http/http-harness-target.log`: `start / window_created /
controls_created / button 1 / button 2`.

Task screenshots (480×352, saved by the harness `screenshot` plan step into
`out_dir`): `http/task-1-1.png` 10065 B (after plan 1, window shows `Count: 1`)
and `http/task-1-2.png` 10157 B (after plan 2, `Count: 2`).

## Files

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `http-smoke.log` | 1592 | `6ab36429ecf3ec3fe43d429c80c06c22ee7563e68d85fdf69a3bbcd71a4a3e5d` |
| `http/http-report.json` | 11981 | `a633c1e0775a5af73b51202f6485ba89cff6f6ce11233cb16f966063066cf830` |
| `http/http-mcp.log` | 131 | `9e21138d53d4a74a5b9aea4e0318b80416a90b2635003a88d2a3de8bc03e5586` |
| `http/http-harness.log` | 135 | `ccb2e9bbccd4896b2cc64e955c77ef2acb8d6fc93864b86ac74e89b7498ef533` |
| `http/http-attach-target.log` | 56 | `6895e16d86518ab429880b56dd0b8cd71d6255be6109710762c54b0176e43212` |
| `http/http-harness-target.log` | 56 | `6895e16d86518ab429880b56dd0b8cd71d6255be6109710762c54b0176e43212` |
| `http/http-mcp-screenshot.png` | 10203 | `34ec1496efc9392110171f08e123a3cf1b820cc47619a5e0f23b62d8d5fe97be` |
| `http/task-1-1.png` | 10065 | `6fa2686b48689d5cf09a87e552703d1b2ebbffd5955d37ba9f09b78efbc1287b` |
| `http/task-1-2.png` | 10157 | `d96233e76bd6cbb4792b7ccd4d6bfad72d736f12f739259e3adea658babf7565` |
| `packaged-env.png` | 36181 | `4f18dd5ec0bf4a3dc5e9c28c46bbe031ebf83e54112df951462139ceebd518d4` |
| `packaged-env.json` | 723 | `7776cf590d4357186b35a3b4c17c30e9451cc690ad0a83722a2d5aa020fe1bb2` |
| `packaged-env.log` | 603 | `8dbaf71f7e1bbc721ee9b297e8312815a21fbdb39aaa8ac5d3ee3a4f1c031d3b` |
| `macos-ci.log` | 58076 | `5a67a56d114fa9ee2685350458a5adad227df45fa1d6856ba386c6acaae6d933` |

`macos-ci.log` is the macOS job log with the job/step columns, ISO timestamps
and ANSI colour codes stripped. `http/http-mcp-screenshot.png` is the probe as
first captured (Count: 0) and is byte-identical to the Alpha 25 captures
(`34ec1496…`); the two task screenshots differ because the counter text changed.
