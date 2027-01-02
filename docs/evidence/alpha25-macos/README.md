# Alpha 25 — macOS end-to-end (MCP + Harness) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53296283068](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53296283068)
on `v26.0` (commit `dcf0dc265227`), all three jobs green:

| Job | ID | Result | Duration |
| --- | --- | --- | --- |
| linux | 165051743214 | success | 1 m 0 s |
| windows | 165051742908 | success | 1 m 54 s |
| macos | 165051743170 | success | 2 m 26 s |

macOS runner: `macos-26-arm64`, image `20261215.0569.1`, macOS 26.7.3 (25G342).
`cargo build --workspace --release` 56.04 s; `cargo test --workspace` 56 passed
(core 11, harness lib 12, `parallel_tasks` 5, http 10, mcp 9, uia 9); monitor
`npm test` 42/42; unsigned `dist:mac -- --dir` app; packaged env smoke
`ok: true` (`appVersion 26.0.0-alpha.25`, `packaged: true`).

The macOS job ran, in order: `doctor` (`platform_supported: true`,
`permissions: accessibility=true screen_recording=true`, `verdict: ok`) →
`desktop macos-smoke` (`PASS`) → `desktop mcp-smoke` (`PASS`, new) →
`desktop harness-smoke` (`PASS`, new) → monitor build / package / env smoke.

## `desktop mcp-smoke` — `vdmcp-mcp` over stdio drives the probe on macOS

`mcp/mcp-report.json`: `version 26.0.0-alpha.25`, desktop `vdmcp-2994-0`, probe
pid 2995, window `0x27`, **`passed: true`**, 18/18 checks true:

`initialize_ok`, `ping_ok`, `tools_list_ok` (13 tools), `vd_status_ok`,
`vd_open_ok`, `vd_list_ok`, `vd_launch_ok`, `vd_windows_ok`,
`vd_screenshot_ok` (PNG image block → `mcp/mcp-screenshot.png`, 10203 B,
≥ 2 distinct colours), `vd_scan_ok` (Increment / Enable me / Count: 0 /
Edit id 101), `vd_find_ok` (score 100), `vd_act_invoke_ok` (`method: invoke`,
`changed: true`, probe stable 0 px moved), `counter_text_updated` (`Count: 1`),
`vd_act_checkbox_ok` (`toggle_state: on`), `vd_act_set_value_ok`
(`method: value.set_value`, value `from mcp`), `vd_input_ok`
(`click 60 40 left`, `text hi`, `key 36`), `negative_window_rejected`
(`window=1` is not on a managed desktop), `close_ok` (vd_close,
vd_close_desktop, vd_list empty).

`mcp/mcp-target.log`:

```
start
window_created
controls_created
button 1
checkbox 1
edit from mcp
click 60 40 left
key 0
text hi
key 36
text hi
```

## `desktop harness-smoke` — `vdmcp-harness` task plan over its embedded `vdmcp-mcp`

`harness/harness-report.json`: desktop `vdmcp-harness-3081`, task `task-1`,
probe pid 3085, `plan_len: 17`, **`passed: true`**, 12/12 checks true:

`initialize_ok`, `ping_ok`, `tools_list_ok`, `task_start_ok`, `launch_step_ok`,
`windows_step_ok`, `shared_desktop_visible` (macOS variant of the Windows
`no_leak_to_user_desktop` check), `screenshot_ok` (image block + `out_dir` file
`harness/task-1-1.png` = `harness/harness-screenshot.png`, 10203 B), `plan_ok`
(17/17 executed, no failed steps), `status_ok` (`step_count 19 = ok_count 19`,
`failed_count 0`, state `open`), `negative_step_rejected` (unknown op → tool
error), `close_ok` (`vd_task_close` killed pid 3085, task forgotten, target
gone — the child reaper change makes `kill(pid, 0)` fail as expected).

`harness/harness-target.log`:

```
start
window_created
controls_created
button 1
checkbox 1
edit from harness
click 60 40 left
key 0
text hi
key 36
text hi
```

The two captures (`mcp-screenshot.png`, `harness-screenshot.png`,
`harness/task-1-1.png`) are byte-identical (sha256 `34ec1496…`): the probe
window as first rendered (`Count: 0`, empty Edit), captured through
`screencapture -l` via `vd_screenshot` / `vd_task_screenshot`.

## Files

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `mcp/mcp-report.json` | 9163 | `076285ba6e58e3e1cb8ae6aa4b096ec3657cdf614f5709bd9a2fb36e7955173c` |
| `mcp/mcp-screenshot.png` | 10203 | `34ec1496efc9392110171f08e123a3cf1b820cc47619a5e0f23b62d8d5fe97be` |
| `mcp/mcp-target.log` | 119 | `b7936040e8346d95afda104d6960ca01ff112af8e25226dd130c74bb1221080f` |
| `mcp-smoke.log` | 588 | `4c4be6c9c60cf38cfbb28f28f68c0bdbe675ab64e226bd7a526f2052515d7845` |
| `harness/harness-report.json` | 22342 | `a48303d74170044bb5660912c1dced3140ff322bfb900ebdc92189627aeae74a` |
| `harness/harness-screenshot.png` | 10203 | `34ec1496efc9392110171f08e123a3cf1b820cc47619a5e0f23b62d8d5fe97be` |
| `harness/harness-target.log` | 123 | `ab7d755a0a60fb1412cb239d57463746849550c7dcb00074df36b70552e1287c` |
| `harness/task-1-1.png` | 10203 | `34ec1496efc9392110171f08e123a3cf1b820cc47619a5e0f23b62d8d5fe97be` |
| `harness-smoke.log` | 442 | `6a14e90c938698d6bfb18938debe259bba378d76927bbb756691a1553fda8468` |
| `packaged-env.png` | 36159 | `527afc10e5048bf3abf106f8d7ab79ffe06d85e6d39374956e08583b7922889e` |
| `packaged-env.json` | 723 | `a1d60b12535440547291f7bbb1ddc6a7e6f38f1d5c6b8a96c082a54e8439b5ab` |
| `packaged-env.log` | 603 | `e186e0a9e13c694479ac4d55e4587084a3f1681cbe99af2b6e7231c3f1239859` |
| `macos-ci.log` | 54647 | `a5cdb337e79ab114308e92b08cf47b38941104ce2659010726dcd2b3be76803c` |

`macos-ci.log` is the macOS job log with the job/step columns, ISO timestamps
and ANSI colour codes stripped.
