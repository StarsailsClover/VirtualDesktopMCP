# Alpha 27 — packaged monitor end-to-end (macOS runner) evidence

<!-- GitHub@StarsailsClover -->

GitHub Actions run [53298758659](https://github.com/StarsailsClover/VirtualDesktopMCP/actions/runs/53298758659)
on `v26.0` (commit `a07baf74d56cd50ca0436dd0064b0ba307cd16f7`), all three jobs
green on the first try:

| Job | ID | Result | Window (UTC) | Duration |
| --- | --- | --- | --- | ---: |
| linux | 165059567578 | success | 12:40:55 → 12:42:02 | 1 m 7 s |
| windows | 165059567825 | success | 12:40:55 → 12:42:27 | 1 m 32 s |
| macos | 165059567883 | success | 12:45:56 → 12:49:16 | 3 m 20 s |

The macOS job was queued from 12:40:52 to 12:45:56 before it started. Runner:
`macos-26-arm64`, image `20261215.0569.1`, macOS 26.7.3 (25G342).
`cargo build --workspace --release` finished in 1 m 06 s; `cargo test --workspace`
56 passed (core 11, harness lib 12, `parallel_tasks` 5, http 10, mcp 9, uia 9);
monitor `npm test` **51/51** (42 previous + 9 for the new verifier); unsigned
`dist:mac -- --dir` (`platform=darwin arch=arm64 electron=45.8.2`); packaged
env smoke `ok: true`, `appVersion: 26.0.0-alpha.27`, `packaged: true`,
`serverPath` / `harnessPath` under `VirtualDesktopMCP.app/Contents/Resources/bin`.
Earlier steps in the same job: `doctor` `verdict: ok` (`accessibility=true
screen_recording=true`), `macos smoke: PASS`, `mcp smoke: PASS`, `harness
smoke: PASS`, `http smoke: PASS`.

## What Alpha 27 adds

After the env smoke, the **packaged arm64 `.app`** (`Contents/MacOS/VirtualDesktopMCP`,
launched by direct exec from the job) was driven three times through the real
renderer with the same preludes that Windows uses. Every click goes
React → preload bridge → IPC → main process → bundled `resources/bin/vdmcp-mcp`
(or `vdmcp-harness` over Streamable HTTP) → macOS shared-desktop backend
(`AXUIElement` / `CGWindowList` / `screencapture` / `CGEventPostToPid`). The
packaged app's child binaries therefore ran with the job's Accessibility and
Screen Recording grants — the TCC attribution risk noted in the design doc did
not materialise when the bundle is spawned directly (not via `open`).

`node scripts/verify-packaged-e2e.mjs` parses each run's `smoke prelude: {...}`
line (prelude return value), the final `window.__VDMCP_SMOKE__()` JSON and
the PNG header: **`packaged e2e: PASS 72/72 checks`** (`verify.log`,
`report.json`).

| Run | Prelude | Verified checks | PNG |
| --- | --- | ---: | --- |
| `main-light` | `prelude-e2e.js` mode light | 25/25 | 1120×688, 101804 B |
| `main-dark` | `prelude-e2e.js` mode dark | 26/26 | 1120×688, 114487 B |
| `task-light` | `prelude-task-e2e.js` mode light | 21/21 | 1120×688, 76028 B |

### `main-light` — main desktop flow through the real DOM

Premise lines: `smoke prelude: {"ok":true,"steps":["click:new-desktop",
"click:open-actions","click:launch","window-captured","drawer-closed",
"click:scan","controls-scanned","click:control-row","click:find","found",
"click:invoke","invoked"],"note":"invoke · 界面已变化",...}`

- `新建私有桌面` → registry desktop **`vdmcp-4099-0`**; `操作` drawer → `启动程序`
  with `target/release/vdmcp-target` → probe window appears on the desktop and
  the live stage captures it (`windows: 1`, `shot: 480×352`, `shot_seq: 4`).
- `扫描` → **5 controls** (`Increment` Button AXButton, `Enable me` CheckBox,
  `Count: 1` Text, `(无名称)` Edit, `VDMCP Target` Text); clicking the
  `Increment` row opens the drawer pre-filled → `查找` finds `Increment`
  (score 100) → `调用 Invoke` → result **`invoke · 界面已变化`**, and the stage
  re-captures the probe now showing **`Count: 1`**.
- The screenshot shows the packaged shell `26.0.0-alpha.27`, the probe window
  in the stage, the control list and the drawer with `Button · AXButton
  (119, 367) 142×34`, and the footer `darwin · Electron 45.8.2`.

### `main-dark` — same flow in dark theme + activity tab

- Steps add `theme:dark` at the start and `tab:activity` at the end; desktop
  **`vdmcp-4321-0`**, `windows: 1`, `shot: 480×352`, `shot_seq: 4`,
  **5 controls**, `note: invoke · 界面已变化`.
- The dark screenshot shows the activity log: `invoke「Increment」· 界面已变化`
  → `匹配到「Increment」· 得分 100` → `扫描到 5 个控件` → `截屏 480×352
  (10203 字节)` → `已在 vdmcp-4321-0 启动 /Users/runner/work/VirtualDesktopMCP/
  VirtualDesktopMCP/target/release/vdmcp-target (pid 4327)，窗口「VDMCP
  Target」`.

### `task-light` — task console: harness over Streamable HTTP + SSE

Steps: `theme:light`, `tab:task`, `click:task-start`, `task-started`,
`click:task-run`, `task-run:6/6:ok`, `click:task-shot`, `task-shot`;
`runline: "上次运行 6/6 步 · 全部通过"`.

- Harness task **`task-1`** on harness desktop **`vdmcp-4625-0`** (`state: open`,
  `step_count: 6`, `ok_count: 6`, `failed_count: 0`), probe **pid 4627**,
  window `0x70` (112).
- Plan 6/6 ok in **1270 ms**: `#1 launch 510 ms`, `#2 windows 0 ms`,
  `#3 scan 29 ms`, `#4 find 11 ms`, `#5 act 704 ms`, `#6 expect 13 ms`;
  `last_run {executed: 6, total: 6, ok: true}`.
- `vd_task_screenshot` → task shot **480×352** shown in the task panel (probe
  with `Count: 1`); the same screenshot is in the task history entry.
- Monitor main process held the harness link: **`sse_state: connected`,
  `sse_events: 9`, `reconcile_count: 1`** — SSE notifications arrived over
  Streamable HTTP on macOS.
- `task-light.history.json` (the smoke-scoped store, 400 B) holds one entry:
  goal `E2E：启动探针，点击 Increment 并确认 Count: 1`, desktop `vdmcp-4625-0`,
  `ok: true`, `executed: 6`, `total: 6`, `ms: 1270`, `day: 今天`.

## Files

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `report.json` | 6849 | `28871ba4002c4f1dae16256ed8a7b2760e772f01a65686c58c9238149a382244` |
| `verify.log` | 166 | `faa6c65149fd134b95b49167a1b3306060823942245bcfd849ab81d54860fe25` |
| `main-light.log` | 1020 | `0ffeed6955c5c4d306c3e7091be0b0e46b8e0b7d20210ccef6eef23914854e93` |
| `main-light.json` | 751 | `3dde9df82c7cba49ad70153cd69a64e6e69655086d7a80fdb7ff2b67d812da09` |
| `main-light.png` | 101804 | `3d85f3f6eb4e38dbb1df39d4d55d24599171cda4f27b256d30a4455fa7503dc1` |
| `main-dark.log` | 1047 | `e906962d9b524d8e7368bcd34531496d95d668591b42fa5535d8e54739cfc088` |
| `main-dark.json` | 750 | `65d7a1a8849e13baf3b17519081c70e6b0bf6f8a3c14cfea3b7dce440e744dea` |
| `main-dark.png` | 114487 | `14f0cdb749ba31f8dd003a300874d39b91cb2de033c194685e085bc8aaca1902` |
| `task-light.log` | 1761 | `697a770b3738845470c88b82dceb192128b0720932661206b79634444577c305` |
| `task-light.json` | 1542 | `e52c118d3f532d419563a4317ae171b2d8ae14c34fc77702bf93811e66bddce3` |
| `task-light.png` | 76028 | `0657edebed42013496f1c059fb8f2101664b81ad17b0185ec0bbd25c3ab32cce` |
| `task-light.history.json` | 400 | `90643708a7436999fd24644f62d97b9d5b6ea6bd252371511dddbae26f6338e6` |
| `packaged-env.png` | 36140 | `b7d8352d8a1f6bedb8c370a43ee47b8a6734012ed9785ab22f5ff052e266f6be` |
| `packaged-env.json` | 723 | `9de42bb98c5f7dba9b21d6520f17088578eb99b0a58ea5a7da9127c28fcbe557` |
| `packaged-env.log` | 603 | `319b149193730c1c8daf6eb8e1474b5beb017cf7222b457e40f22bd4ac5030f3` |
| `macos-ci.log` | 67089 | `7ac185922bd4cb8eac35ad6f0aec699e0d594b8c0c0ef219850058c5fc5376c3` |

`macos-ci.log` is the macOS job log with the job/step columns, ISO timestamps
and ANSI colour codes stripped. `*.json` files are the final state snapshots
(`window.__VDMCP_SMOKE__()`) written by `electron/main.cjs`; the prelude return
values live in the `smoke prelude:` lines of `*.log`.

## Observations (non-blocking, not fixed in this pass)

- On macOS the packaged UI still shows Windows-flavoured copy in the actions
  drawer: the launch path placeholder (`exe 路径，如 C:\Windows\System32\notepad.e…`),
  the launch button caption (`在当前私有桌面启动`) and the footer status
  (`UIA 就绪 … darwin`). They are cosmetic only — the launch, scan, invoke and
  task flows above all worked — and are candidates for a later platform-copy
  polish.
- The main window is clamped to 1120×688 by the runner display; the prelude
  clicks by DOM, not coordinates, and the verifier only requires ≥ 1000×600.
- Not covered yet: personal Mac hardware, DMG, Developer ID signing +
  notarization, Windows Authenticode (blocked on a trusted certificate).
