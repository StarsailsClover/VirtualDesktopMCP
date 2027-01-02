# Alpha 29 — one-click diagnostics bundle (macOS runner) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53303798695](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53303798695)
on `v26.0` (commit `4e6aba0200c7fda016c3203a76f93643153452a3`), all three jobs green:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165075357979 | success | 13:27:33 → 13:28:26 | 53 s |
| windows | 165075358162 | success | 13:27:32 → 13:29:27 | 1 m 55 s |
| macos | 165075358354 | success | 13:32:33 → 13:35:41 | 3 m 08 s |

Runner: `macos-26-arm64`, macOS 26.7.3 (25G342), Electron 45.8.2.
`cargo build --workspace --release` finished in 1 m 00 s; `cargo test --workspace`
56 passed; monitor `npm test` **69/69** (57 previous + 9 `diagnostics.test.mjs` +
3 diag tests in `verify-packaged-e2e.test.mjs`, also 69/69 on Linux and
Windows); unsigned `dist:mac -- --dir`; packaged env smoke `ok: true`,
`appVersion: 26.0.0-alpha.29`, `packaged: true`. Earlier steps in the same job:
`doctor` ok, `macos smoke: PASS`, `mcp smoke: PASS`, `harness smoke: PASS`,
`http smoke: PASS`.

The same run on the previous commit `5a53c66` (run `53303329078`) had linux and
windows green and macOS `112/113`: only `diag_main_log` failed, because the log
ring only captured stdout lines written via `console.*` and the smoke prelude
line is logged after the export, so `main.log` was empty at export time. Fixed
in `4e6aba0` by seeding the ring with a boot line (`vdmcp-monitor <version> boot
pid=… platform=… electron=…`) and pushing `diagnostics export requested` /
`diagnostics bundle written: <file> (<bytes> bytes)` (or a warn on failure)
around the IPC handler.

Docs commit `1ac3f43` (run `53304979006`): linux and windows green; the first
macos attempt never got a runner (`runner_name: ""`, empty steps) and was
cancelled after ~15 min — a re-run of the failed job (attempt 2) went green
(13:58:57 → 14:01:58Z, 3 m 01 s).

## What Alpha 29 adds

One-click **导出诊断包** (Sidebar footer button `data-action="export-diagnostics"`
and command palette command `导出诊断包`) writes a single stored ZIP into the
exports directory (`<userData>/exports`, smoke mode `<out dir>/exports`,
`VDMCP_MONITOR_EXPORT_DIR` override). The packaged arm64 `.app` is driven a
fourth time through the real renderer (`prelude-diagnostics-e2e.js`: new
desktop → activity tab → click export → wait for `snapshot().diagnostics` →
read the activity log). `verify-packaged-e2e.mjs` gains the `diag` run kind: it
opens the zip from `<base dir>/exports` and checks the five fixed entries,
manifest, env, snapshot, task history, log, redaction, and final state.

**`packaged e2e: PASS 113/113 checks`** (`verify.log`, `report.json`).

| Run | Checks | PNG |
| --- | ---: | --- |
| `main-light` | 32/32 (unchanged) | 1120×688, 100591 B |
| `main-dark` | 33/33 (unchanged) | 1120×688, 113643 B |
| `task-light` | 23/23 (unchanged) | 1120×688, 75915 B |
| `diag-light` | 25/25 (new) | 1120×688, 59064 B |

### `diag-light` — export flow through the real DOM

- Steps: `click:new-desktop`, `tab:activity`, `click:export-diagnostics`,
  `diagnostics-exported`; `logSeen: true`; desktop **`vdmcp-4440-0`**,
  `theme: light`, `version: 26.0.0-alpha.29`.
- Exported path (from prelude and final snapshot `diagnostics`):
  `docs/evidence/alpha29-macos/exports/vdmcp-diagnostics-20270102-133527-531.zip`
  — archived here as `exports/vdmcp-diagnostics-20270102-133527-531.zip`,
  **3653 B**, `python3 zipfile.testzip()` → `None`, all five entries stored
  (method 0):

  | Entry | Bytes | CRC32 |
  | --- | ---: | --- |
  | `manifest.json` | 411 | `0xc28a1a32` |
  | `env.json` | 1060 | `0xf023bef7` |
  | `snapshot.json` | 1399 | `0x403ca90e` |
  | `task-history.json` | 94 | `0x606cee6f` |
  | `main.log` | 169 | `0x480e8436` |

- `manifest.json`: `schema: 1`, `tool: "vdmcp-monitor"`, `version:
  "26.0.0-alpha.29"`, `platform: "darwin"`,
  `generated_at: "2027-01-02T13:35:27.531Z"`, `files` = the four data entries
  with matching byte sizes.
- `env.json` (from prelude env carried into the snapshot and the main-process
  env block): `appVersion 26.0.0-alpha.29`, `electron 45.8.2`, `node 24.24.0`,
  `platform darwin`, `packaged true`, `smoke true`, `logLines 2`,
  `logDropped 0`; paths under `/Users/runner/work/VirtualDesktopMCP/...`.
- `snapshot.json`: `app {version, theme: "light", live: true, tab: "activity",
  actions_open: false, palette_open: false}`, top-level `selected_desktop:
  "vdmcp-4440-0"` (matches the final state snapshot), `windows: []`,
  `tasks: []`, `activity` log entries, `env` echo, `status`.
- `task-history.json`: `schema 1`, `count 0`, `entries []` (fresh smoke
  history store).
- `main.log` (169 B, the two lines present at export time):
  ```
  2027-01-02T13:35:23.003Z [info] vdmcp-monitor 26.0.0-alpha.29 boot pid=4435 platform=darwin electron=45.8.2
  2027-01-02T13:35:27.527Z [info] diagnostics export requested
  ```
- Screenshot: activity tab rows `13:35:27 诊断包已导出：/Users/runner/work/…/
  vdmcp-diagnostics-20270102-133527-531.zip` and `13:35:26 已创建桌面会话
  vdmcp-4440-0`; footer shows the new download icon between the isolation note
  and refresh button; version `26.0.0-alpha.29` in the sidebar header.

### Regression runs (unchanged expectations)

- `main-light`: desktop `vdmcp-3829-0`, `windows: 1`, live shot 480×352,
  `shot_seq: 4`, 5 controls — 32/32.
- `main-dark`: `theme: dark`, `tab: activity`, desktop `vdmcp-4007-0`,
  `shot_seq: 3`; 33/33.
- `task-light`: `task-1` on `vdmcp-4394-0`, 6/6 ok, history entry `今天`,
  `sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`; 23/23.

## Observations

- `main.log` is collected before the "bundle written" line is appended (that
  line goes into the ring for the *next* bundle), so the archived zip's log has
  the boot line and the export request; it still proves the ring wrapper works.
- The zip is deliberately stored (no compression) with a fixed DOS timestamp;
  `main.log` contains no secrets and `snapshot.json` carries no secret keys
  (`diag_no_secrets` passes by inspecting keys in `env.json`/`snapshot.json`).
- The export directory for smoke runs is shared (`<evidence dir>/exports`), so
  a second diag run in the same job would get a `-2` suffix; the verifier's
  name regex accepts that suffix.

## Files and SHA-256

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `diag-light.json` | 882 | `3b3579b87711ce1aeb28f1650f1803d8f1b5ded0c73d17f410a008b53baaca69` |
| `diag-light.log` | 1170 | `37fc7451316170bd3169da149fef5dea7eb868d1c44e2b35e1c42f67b3481ddf` |
| `diag-light.png` | 59064 | `ac476cb0a0532960c79e74cf82ec2ae9b8af0e74c6b549fe60eecc44d72eb51b` |
| `exports/vdmcp-diagnostics-20270102-133527-531.zip` | 3653 | `2111a12e568019512960225fc5276ac9944e53e1514be0a30f295a76c038e101` |
| `macos-ci.log` | 73112 | `79a2cb3cea35c90ee8e0a2d6821979ef43b13a6a3d721877a60ad6235c1b873f` |
| `main-dark.json` | 769 | `3da67dab94dd0a1addd0e0baf6677865e9e5a97643d7c1e21208c546c2df38f6` |
| `main-dark.log` | 1446 | `58339d54a7aa0135efe3db9dfb687f5448cf66c0da46f552a06b2a6f0acef82d` |
| `main-dark.png` | 113643 | `69ae2d7fad49fbc51ae5fb61b3ee83b1da67d5a88335d2efa323aa3cd8bf47a9` |
| `main-light.json` | 770 | `1becb28958985b0e0313d21dc73c7bc7e75fccbca0d467516711977c9e88fbd6` |
| `main-light.log` | 1419 | `c2d5ab8549b1c1598df3b312424a732bee0d6d2cd3f85135a3f10b795fe1baec` |
| `main-light.png` | 100591 | `a4cd671d8baa03e7ad6c425db24bf60b133655712198aaadd87abecbef288971` |
| `packaged-env.json` | 742 | `1ddc332a9444af8451414805e3dd98c667e05762afbb63403f72666d54ad876c` |
| `packaged-env.log` | 603 | `2949fd4b26964860d60febfe4951423ab5c36288f50944ad84a133d2ac753994` |
| `packaged-env.png` | 36086 | `4bcc2ed3320323680faf7670726805e01b1cccbe27edbc13119867087a6a1b04` |
| `report.json` | 11297 | `1a53d78798b73c4b6a16621ded55e9e1d6c38e83e8f31ee3053a67dd86183e9f` |
| `task-light.history.json` | 400 | `eee58d0b06f981adea78a2492e7c46830c2bcbe82d1fb030863b7ed6d30ba89d` |
| `task-light.json` | 1561 | `14672c15063df9a0a85cb9d35edc6297ab04a148071c9b9301bd2009c72c7274` |
| `task-light.log` | 1993 | `6fc93847a30e3a7e15f47c0ed2183ad1811e6373c754a5aaf5d5c5e376dfcfe9` |
| `task-light.png` | 75915 | `d5f43dc5971c56ccfadb41d1b690c99ed1ae707affe0ab5cce8fff26a9580ddc` |
| `verify.log` | 213 | `2aa6c14026eb76ca43b528e26cea58d71eb43215063513ea7ba389b1bd5b8184` |
