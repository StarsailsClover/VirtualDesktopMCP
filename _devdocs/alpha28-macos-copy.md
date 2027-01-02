# Alpha 28 — platform-neutral UI copy on macOS

Version `26.0.0-alpha.28`. Branch `v26.0`, 2027-01-02. Runner: GitHub
`macos-26-arm64` (macOS 26.7.3 25G342).

## 1. Goal and scope

Alpha 27 proved the packaged macOS monitor drives the shared desktop end to end,
but the screenshots showed the renderer still speaking Windows: the actions
drawer placeholder `exe 路径，如 C:\Windows\System32\notepad.exe`, the launch
button `在当前私有桌面启动`, the footer `UIA 就绪`, the sidebar note
`隔离输入与可见性，非安全沙箱`, the scan tooltip `扫描控件（UIA）` and the task
plan example `{"op":"launch","path":"C:\\path\\to\\app.exe"}`. On macOS there is
no private desktop (it is the current user's shared desktop session) and the
scan engine is AXUIElement (AX), not UIA.

Alpha 28 moves every platform-sensitive string into one typed table and picks
the table from the renderer host. Windows copy stays byte-identical (the
Windows prelude `prelude-palette-e2e.js` still looks for `新建私有桌面`), macOS
gets session/AX wording, any other platform gets neutral wording.

| File | Change |
| --- | --- |
| `monitor/src/copy.ts` | new: `PlatformCopy` interface, `WINDOWS_COPY` / `MACOS_COPY` / `OTHER_COPY`, `detectPlatform(nav)`, `hostPlatform()`, `platformCopy(platform)` (accepts `darwin`/`macos`, `win32`/`windows`, anything else → other) |
| `monitor/src/components/Inspector.tsx` | launch placeholder, launch button, launch-no-desktop label and footer engine state from `COPY` |
| `monitor/src/components/Dock.tsx` | scan tooltip and empty-controls text from `COPY` |
| `monitor/src/components/Sidebar.tsx` | sidebar aria-label, new-desktop tooltip/aria-label, empty list, isolation short note + tooltip from `COPY` |
| `monitor/src/components/TaskPanel.tsx` | plan placeholder, task-started log (`${COPY.desktopNoun}`), task-start tooltip from `COPY` |
| `monitor/src/components/WindowStage.tsx` | unsupported banner, empty stage title/body, new-desktop button, no-window body from `COPY`; `IS_MAC` now derived from `hostPlatform()` |
| `monitor/src/App.tsx` | logs `状态已刷新，当前没有${COPY.desktopNoun}`, `已创建${COPY.desktopNoun} …`, palette command label `COPY.newDesktop` |
| `monitor/tests/platform-copy.test.mjs` | new: 4 tests (detectPlatform, Windows strings unchanged, macOS copy has no `私有桌面`/`UIA`/`exe 路径`/`C:\`/`.exe`/`主桌面`, identical non-empty key set across platforms, env strings / unknown platform) |
| `monitor/scripts/prelude-e2e.js` | captures the rendered copy actually shown by the packaged app (`launchPlaceholder`, `launchButton`, `engine`, `scanTitle`, `sideNote`, `sideNoteTitle`) into `prelude.copy` |
| `monitor/scripts/prelude-task-e2e.js` | captures `planPlaceholder` and the task-start tooltip `startTitle` into `prelude.copy` |
| `monitor/scripts/verify-packaged-e2e.mjs` | new `--macos-copy` flag: main runs assert 7 copy checks (fields present, no Windows wording, macOS placeholder, launch button, `AX 就绪`, `AX` scan title, shared-session side note); task runs assert 2 (POSIX plan placeholder without `.exe` / `C:\`, task-start tooltip says `桌面会话`); `copy` echoed in the report |
| `monitor/tests/verify-packaged-e2e.test.mjs` | +2 tests (macOS copy passes / Windows wording rejected / missing copy; task copy checks + CLI `--macos-copy`), `VERSION` → alpha.28 |
| `.github/workflows/ci.yml` (macos job) | packaged E2E output dir → `docs/evidence/alpha28-macos/`; verify step runs with `--macos-copy` (step name quoted because it contains a colon) |
| version | `26.0.0-alpha.28` everywhere |

### String table

| Key | Windows (unchanged) | macOS | Other |
| --- | --- | --- | --- |
| `desktopNoun` | 私有桌面 | 桌面会话 | 桌面 |
| `newDesktop` | 新建私有桌面 | 新建桌面会话 | 新建桌面 |
| `noDesktops` | 还没有私有桌面。 | 还没有桌面会话。 | 还没有桌面。 |
| `stageEmptyTitle` | 还没有私有桌面 | 还没有桌面会话 | 还没有桌面 |
| `stageAgentText` | 供 Agent 启动程序并操作窗口，不占用你的主桌面。 | 供 Agent 启动程序并操作窗口，运行在当前用户的共享桌面会话中。 | 供 Agent 启动程序并操作窗口。 |
| `stageNoWindowText` | 在「操作」中启动程序，窗口只会出现在这个私有桌面里。 | 在「操作」中启动程序，窗口会出现在当前桌面会话里。 | 在「操作」中启动程序，窗口会出现在这个桌面里。 |
| `unsupportedBanner` | 当前系统不支持私有桌面（仅支持 Windows）。 | 当前系统不支持桌面后端（支持 Windows 与 macOS）。 | 同 macOS |
| `isolationShort` | 隔离输入与可见性，非安全沙箱 | 共享桌面会话，非安全沙箱 | 非安全沙箱 |
| `isolationNote` | 私有桌面只隔离窗口的输入与可见性，不是安全沙箱；不会占用你主桌面的鼠标和键盘。 | macOS 使用当前用户的共享桌面会话：窗口会出现在你可见的桌面上，不做输入与可见性隔离，也不是安全沙箱。 | 桌面后端在当前系统不可用。 |
| `launchPlaceholder` | exe 路径，如 C:\Windows\System32\notepad.exe | 程序路径，如 /usr/bin/say | 可执行文件路径 |
| `launchButton` | 在当前私有桌面启动 | 在当前桌面会话启动 | 在当前桌面启动 |
| `launchNoDesktop` | 先新建或选择一个桌面 | 先新建或选择一个桌面会话 | 先新建或选择一个桌面 |
| `engineReady` / `engineUnavailable` | UIA 就绪 / UIA 不可用 | AX 就绪 / AX 不可用 | 后端就绪 / 后端不可用 |
| `scanTitle` | 扫描控件（UIA） | 扫描控件（AX） | 扫描控件 |
| `scanEmpty` | 这个窗口没有可访问的 UIA 控件。 | 这个窗口没有可访问的 AX 控件。 | 这个窗口没有可访问的控件。 |
| `planPlaceholder` | `…C:\\path\\to\\app.exe…` | `…/usr/bin/say…` | `…/path/to/app…` |

## 2. Check matrix (verify-packaged-e2e.mjs `--macos-copy`)

| Run | New checks | Count |
| --- | --- | --- |
| `main-light` / `main-dark` | `copy_fields`, `copy_no_windows_wording`, `copy_launch_placeholder_macos`, `copy_launch_button_macos`, `copy_engine_ax`, `copy_scan_title_ax`, `copy_side_note_shared` | 7 each |
| `task-light` | `copy_plan_placeholder_macos`, `copy_task_start_title_session` | 2 |

Without `--macos-copy` the 72 Alpha 27 checks are unchanged (default local runs).

## 3. Risks / notes

- Windows palette command `新建私有桌面` is unchanged, so `prelude-palette-e2e.js` (Windows-only) keeps matching.
- `copy_engine_ax` expects `AX 就绪`, which requires `status.uia_supported === true`; the macOS backend reports `vdmcp_uia::platform_supported()` = true (also asserted by `desktop mcp-smoke`), and the packaged env smoke already passed on the runner.
- The copy is captured before the dark-mode activity-tab click, while the actions drawer is still open; `pathInput` / `launchBtn` DOM nodes stay mounted through invoke.
- Sidebar note text is whitespace-collapsed in the prelude (`\s+` → single space), so the JSX line breaks do not affect matching.
- Linux (and any non-Windows, non-macOS host) gets the neutral table; the unsupported banner is the only UI shown there.

## 4. Local verification

Linux VM (Node v22.24.0, Rust workspace), at version `26.0.0-alpha.28`:

- `npm test` (monitor): **57/57** — 51 Alpha 27 tests + 4 in
  `tests/platform-copy.test.mjs` + 2 new in `tests/verify-packaged-e2e.test.mjs`.
- `npm run build` (`tsc` + `vite`): clean, 2238 modules, bundle 297.75 kB
  (gzip 92.66 kB), CSS 35.56 kB (gzip 7.09 kB).
- `cargo check --workspace`: clean (`vdmcp-mcp` / `vdmcpd` at `26.0.0-alpha.28`).
- `node --check` on `prelude-e2e.js`, `prelude-task-e2e.js` and
  `verify-packaged-e2e.mjs`: clean; workflow parsed with PyYAML.
- `grep` over `monitor/src/**/*.ts(x)`: Windows-only wording (`私有桌面`, `UIA 就绪`,
  `notepad`, `exe 路径`) only remains inside `src/copy.ts` (`WINDOWS_COPY`).

## 5. CI run

Run `53301881390` (commit `0309773`), all three jobs green first try:

| Job | ID | Window (UTC) | Duration |
| --- | --- | --- | ---: |
| linux | 165069347817 | 13:10:00 → 13:10:49 | 49 s |
| windows | 165069347517 | 13:10:00 → 13:11:47 | 1 m 47 s |
| macos | 165069347792 | 13:10:01 → 13:12:43 | 2 m 42 s |

macOS (`macos-26-arm64`, macOS 26.7.3 25G342, Electron 45.8.2): release build
49.74 s, workspace tests 56, monitor 57/57, unsigned `dist:mac -- --dir`,
packaged env smoke `ok: true` (`26.0.0-alpha.28`), `doctor` ok, `macos smoke`
/ `mcp smoke` / `harness smoke` / `http smoke` all PASS. Packaged E2E with
`--macos-copy`: **`packaged e2e: PASS 88/88 checks`** — `main-light` 32/32
(desktop `vdmcp-3967-0`, shot 480×352, `shot_seq: 5`, 5 controls, PNG 100153 B),
`main-dark` 33/33 (`vdmcp-4190-0`, `theme:dark` + `tab:activity`, `shot_seq: 4`,
PNG 112348 B), `task-light` 23/23 (`task-1` on `vdmcp-4412-0`, 6/6 in 990 ms,
task shot 480×352, `sse_state: connected`, `sse_events: 9`,
`reconcile_count: 1`, PNG 75271 B). All 16 new copy checks true; the copy
captured from the real packaged app:

- `launchPlaceholder`: `程序路径，如 /usr/bin/say`
- `launchButton`: `在当前桌面会话启动`
- `engine`: `AX 就绪`
- `scanTitle`: `扫描控件（AX）`
- `sideNote` / `sideNoteTitle`: `共享桌面会话，非安全沙箱` / `macOS 使用当前用户的共享桌面会话：窗口会出现在你可见的桌面上，不做输入与可见性隔离，也不是安全沙箱。`
- `planPlaceholder`: `例如：[{"op":"launch","path":"/usr/bin/say"},{"op":"scan"}]`
- `startTitle`: `让内嵌 Harness 新建一个桌面会话并开始新任务（可同时存在多个任务）`

Linux and Windows jobs: Rust 56 passed, monitor 57/57. Evidence:
`docs/evidence/alpha28-macos/` (17 files incl. README with SHA-256 table).
