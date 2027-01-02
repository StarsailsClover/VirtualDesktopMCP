# Alpha 28 — platform-neutral UI copy (macOS runner) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53301881390](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53301881390)
on `v26.0` (commit `0309773c1522e6cf92277dcb6c64b29891142e9a`), all three jobs
green on the first try:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165069347817 | success | 13:10:00 → 13:10:49 | 49 s |
| windows | 165069347517 | success | 13:10:00 → 13:11:47 | 1 m 47 s |
| macos | 165069347792 | success | 13:10:01 → 13:12:43 | 2 m 42 s |

Runner: `macos-26-arm64`, macOS 26.7.3 (25G342), Electron 45.8.2.
`cargo build --workspace --release` finished in 49.74 s; `cargo test --workspace`
56 passed (core 11, harness lib 12, `parallel_tasks` 5, http 10, mcp 9, uia 9);
monitor `npm test` **57/57** (51 previous + 4 `platform-copy` + 2 new verifier
tests); unsigned `dist:mac -- --dir` (`platform=darwin arch=arm64`); packaged
env smoke `ok: true`, `appVersion: 26.0.0-alpha.28`, `packaged: true`. Earlier
steps in the same job: `doctor` ok, `macos smoke: PASS`, `mcp smoke: PASS`,
`harness smoke: PASS`, `http smoke: PASS`. Linux and Windows jobs: Rust 56
passed each, monitor 57/57 each.

## What Alpha 28 adds

The packaged arm64 `.app` was driven three times through the real renderer as
in Alpha 27, but the preludes now also capture the **platform-sensitive copy
actually rendered** (`prelude.copy`: main runs — launch placeholder, launch
button, footer engine state, scan tooltip, sidebar note text + tooltip; task
run — plan placeholder, task-start tooltip). `verify-packaged-e2e.mjs
--macos-copy` asserts them in addition to all Alpha 27 checks:
**`packaged e2e: PASS 88/88 checks`** (`verify.log`, `report.json`).

| Run | Checks | Copy checks | PNG |
| --- | ---: | ---: | --- |
| `main-light` | 32/32 | 7/7 | 1120×688, 100153 B |
| `main-dark` | 33/33 | 7/7 | 1120×688, 112348 B |
| `task-light` | 23/23 | 2/2 | 1120×688, 75271 B |

### Copy rendered by the packaged macOS app (from `prelude.copy`)

| Field | Captured value |
| --- | --- |
| `launchPlaceholder` | `程序路径，如 /usr/bin/say` |
| `launchButton` | `在当前桌面会话启动` |
| `engine` | `AX 就绪` (footer also shows `darwin · Electron 45.8.2`) |
| `scanTitle` | `扫描控件（AX）` |
| `sideNote` | `共享桌面会话，非安全沙箱` |
| `sideNoteTitle` | `macOS 使用当前用户的共享桌面会话：窗口会出现在你可见的桌面上，不做输入与可见性隔离，也不是安全沙箱。` |
| `planPlaceholder` (task) | `例如：[{"op":"launch","path":"/usr/bin/say"},{"op":"scan"}]` |
| `startTitle` (task) | `让内嵌 Harness 新建一个桌面会话并开始新任务（可同时存在多个任务）` |

### `main-light` — main desktop flow through the real DOM

- Registry desktop **`vdmcp-3967-0`**, `windows: 1`, live shot 480×352,
  `shot_seq: 5`, **5 controls**, `note: invoke · 界面已变化`.
- Screenshot (`26.0.0-alpha.28`): probe showing `Count: 1`, drawer with
  `Increment · Button · AXButton (119, 367) 142×34`, placeholder `程序路径，如
  /usr/bin/say`, button `在当前桌面会话启动`, footer `AX 就绪 · darwin ·
  Electron 45.8.2`, sidebar footer `共享桌面会话，非安全沙箱`.

### `main-dark` — same flow in dark theme + activity tab

- Desktop **`vdmcp-4190-0`**, `windows: 1`, shot 480×352, `shot_seq: 4`,
  **5 controls**, `theme:dark` + `tab:activity`. Activity log shows `已启动
  …/target/release/vdmcp-target (pid 4197)，窗口「VDMCP Target」`, `截屏 480×352
  (10203 字节)`, `扫描到 5 个控件`, `匹配到「Increment」· 得分 100`,
  `invoke「Increment」· 界面已变化`; drawer copy identical to `main-light`.

### `task-light` — task console

- Steps: `theme:light`, `tab:task`, `click:task-start`, `task-started`,
  `click:task-run`, `task-run:6/6:ok`, `click:task-shot`, `task-shot`;
  `runline: "上次运行 6/6 步 · 全部通过"`.
- Harness task **`task-1`** on **`vdmcp-4412-0`** (`state: open`,
  `step_count: 6`, `ok_count: 6`, `failed_count: 0`), probe **pid 4414**,
  window **108 (0x6c)**.
- Plan 6/6 ok in **990 ms**: `#1 launch 276 ms`, `#2 windows 0 ms`,
  `#3 scan 31 ms`, `#4 find 10 ms`, `#5 act 664 ms`, `#6 expect 7 ms`;
  `last_run {executed: 6, total: 6, ok: true}`; task shot **480×352**.
- **`sse_state: connected`, `sse_events: 9`, `reconcile_count: 1`**; history
  store (`task-light.history.json`, 399 B) holds one entry: goal
  `E2E：启动探针，点击 Increment 并确认 Count: 1`, `desktop: vdmcp-4412-0`,
  `ok: true`, `executed: 6`, `total: 6`, `ms: 990`, `day: 今天`.
- Screenshot shows the empty stage with the macOS copy `还没有桌面会话` /
  `新建桌面会话` (no desktop selected), sidebar `还没有桌面会话。`, task
  desktop `vdmcp-4412-0`, `task-1 · open`, 6/6 run and the 480×352 task shot.

## Files

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `report.json` | 8631 | `8fc8a84975552bcf557fed92ef96683a65498768980234818156fe37fbe9a09b` |
| `verify.log` | 166 | `84ca539579b925c942ae971c4b21e84aa15122de3b0e3e01dcfa196220c6a0de` |
| `main-light.log` | 1400 | `82933d06a72625d9128390a9157388b6082edcf2cf4cc07f12098690b64854dd` |
| `main-light.json` | 751 | `ba6f2719b4516415e51cc313bfed80bdab7ba2dfb98c71d6c1100ae08e47b993` |
| `main-light.png` | 100153 | `f98b20e01b6a33df1fae79a5310758977e3a8649d88f915b22f3ed53a4e8c061` |
| `main-dark.log` | 1427 | `f1855fab39158dd1da044e89bb7d76aed43b917d6fc014f5f8ff1402f959d03b` |
| `main-dark.json` | 750 | `0e2867af99656c960297274bd2e8be482cec8e367f403fb4c192460a1f4a7e1c` |
| `main-dark.png` | 112348 | `096455bd1eafd4cd4c916b4ff8ad6f10705383fb327fabaf2147f3d280914ac3` |
| `task-light.log` | 1973 | `8d8bc6f30c8a16815412cd32356168a7892cdc8e7fcda7d93245a925394c77a8` |
| `task-light.json` | 1541 | `4f16963440912173061a7e48b83b1dedd23e732019e13f4610aeb5b2273665f9` |
| `task-light.png` | 75271 | `004260d513f2f00c5673a0adb9280c6f29428814ec4d83f0747f6195f2d76ce8` |
| `task-light.history.json` | 399 | `e38d7654db17aa59eecdb66e8c539922e8f080fdaa3d75d4c41337fc008f733d` |
| `packaged-env.png` | 35870 | `bcca48d43398117d8da10f2b6752bc121381f074c9293429bc99eaa2f8182d37` |
| `packaged-env.json` | 723 | `d076113dba3c372352cb31b015824673771eb750e38775358adb98489423316e` |
| `packaged-env.log` | 603 | `be230dfebd3980990328e7d7864de10c81d04cdb05f2ce14f693c2e41e2e8ae9` |
| `macos-ci.log` | 69303 | `630dbd4b77027ff61d9a6b50286617c38839cbfe2691077965dce36e0f2f45c1` |

`macos-ci.log` is the macOS job log with the job/step columns, ISO timestamps
and ANSI colour codes stripped. `*.json` files are the final state snapshots
(`window.__VDMCP_SMOKE__()`) written by `electron/main.cjs`; the prelude return
values (including `copy`) live in the `smoke prelude:` lines of `*.log`.

## Observations (non-blocking)

- Windows copy is unchanged (palette command `新建私有桌面` etc.), so the
  Windows-only preludes (`prelude-palette-e2e.js` expecting `新建私有桌面`) are
  unaffected; the Windows CI job passed.
- The main window is still clamped to 1120×688 by the runner display; the
  verifier only requires ≥ 1000×600.
- Not covered yet: personal Mac hardware, DMG, Developer ID signing +
  notarization, Windows Authenticode (blocked on a trusted certificate).
