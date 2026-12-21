# Alpha 10 — 监视台实时刷帧、自定义命名桌面可附着、输入法辅助窗口过滤

> 版本：`26.0.0-alpha.10` ・ 日期：2026-12-21 ・ 许可证：AGPLNC-3.0

Alpha 10 把真机实测中暴露的三个问题一起收掉：监视台选中桌面后画面不会自己变（必须手动点截屏）；`vd_open {name}` 能建的自定义桌面名（如 `vdmcp-editor`）不能被 `vd_attach` 附着；Windows 11 在私有桌面上给带 Edit 控件的窗口额外挂出 50×50 的输入法/输入指示器辅助窗口，混进了 `vd_windows` 与监视台舞台。工具集仍是 13 个 `vd_*` + 6 个 `vd_task_*`，协议语义不变。

## 1. 监视台实时刷帧（`monitor/src/App.tsx`）

- 新状态 `live`：默认开，读 `localStorage["vdmcp-monitor-live"]`（`"1"` / `"0"`），`toggleLive()` 写回；常量 `LIVE_INTERVAL_MS = 1200`。
- 轮询 effect（依赖 `[live]`）：每 1200 ms 读 `liveState.current`（由 `ref` 同步 `busy` / 桌面 / `hwnd` / `live`）与 `pollBusy`；`busy`、无桌面或无 `hwnd` 时跳过本轮。每轮：
  1. `callOp("windows", { desktop })` → `stageOrder` → `setWindows`；
  2. 当前 `hwnd` 不在新列表里 → 切到最大窗口并清空 `shot` / `controls` / `find` / `lastAct` / `query`；
  3. `callOp("screenshot", { window: target })` → `setShot({ url, meta, at: Date.now(), seq: ++shotSeq.current })`。
  匿名异步 tick 由 `setInterval` 驱动；cleanup 清 interval 并置 `cancelled`，避免切换或卸载后回写。
- 竞态处理：`capture(h, quiet = false, holdBusy = false)` 新增 `holdBusy`；`handleAct` / `handleInput` 全程保持 `busy`，直到 scan / capture / refreshStatusOnly 完成才 `setBusy(null)`，轮询在 `busy` 时自动让路；失败路径提前释放 `busy`。
- UI：dock 右侧工具条新增纯文字「实时」开关（`data-action="toggle-live"`，`aria-pressed`，`title` 提示「实时刷帧（每 1.2 秒）」）；激活态 `.tool-toggle.is-active` 使用 `var(--accent)`（强调色只用于在场/焦点，不新增徽章或彩色点）。命令面板新增「关闭/开启实时刷帧」（Lucide `activity`）。
- smoke 快照新增 `live` 字段。
- 新增真实 DOM E2E `monitor/scripts/prelude-live-e2e.js`：确认/打开「实时」→ 新建桌面 → 操作抽屉启动 target → 关抽屉 → 不点击等待 `shot_seq` 自增 ≥ 2（`live:auto-refresh`）→ 点「实时」关闭，等 400 ms 记录 `sFrozen`，再等 2800 ms 断言 `shot_seq` 不变（`live:paused`）→ 重新打开并等 `shot_seq` 增加（`live:resumed`）→ 扫描 → 点 Increment 行 → 查找 → 调用 Invoke → `界面已变化` → 再等一轮轮询自增（`live:after-invoke`）。无 catch，最终返回 `{ ok: true, steps, note, state }`。

## 2. 自定义命名桌面可跨会话附着（`vdmcp-core` / `vdmcp-mcp` / `vdmcp-harness`）

- `vdmcp-core::is_vdmcp_desktop_name`：从 `vdmcp-<digits>-<digits>` 放宽为 `vdmcp-` 前缀 + 1–48 个 `[A-Za-z0-9._-]`（`VDMCP_DESKTOP_SUFFIX_MAX = 48`）；前缀大小写敏感，拒绝 `vdmcp-`、`VDMCP-editor`、含 `/`、空格、中文、超长与 `Default` 等系统桌面名。
- `vdmcp-mcp`：`vd_open {name}` 与 `vd_attach {desktop}` 共用同一校验函数；`vd_open` 拒绝时返回 `invalid desktop name …`；`vd_attach` 错误文案与工具描述改为 `vdmcp-<name>` 约定。
- `vdmcp-harness`：`vd_task_start` 的 `desktop` 参数描述同步新规则；行为未变。
- 测试：`vdmcp-core` 6 → 7（新增命名用例并覆盖接受/拒绝边界）；`vdmcp-mcp` 13 → 14（`open_rejects_names_outside_the_vdmcp_scheme`、`attach_accepts_scheme_names_and_fails_cleanly_when_missing`、`attach_rejects_names_outside_the_vdmcp_scheme` 改为新命名集）；`vdmcp-harness` 保持 7。
- 真机确认：自定义名 `vdmcp-probe` / `vdmcp-probe2` 真实 `vd_open` 成功且在私有桌面启动 target 后 `vd_windows` 只返回目标窗口。

## 3. Windows 输入法 / 输入指示器辅助窗口过滤（`vdmcp-core`）

- 现象：Windows 11 真机上，带 Edit 控件的 target 窗口在私有桌面运行后，`vd_windows` 返回 3 个窗口：`VDMCP Target`（480×320，有标题）+ 两个 50×50、无标题、`WS_VISIBLE`、与 target 同 pid 的窗口（位于屏幕右下角）。监视台按面积选窗口时它们排在后面，但计数和窗口列表被污染。
- 排查：这些窗口的 HWND 对另一进程/另一桌面调用 `GetClassNameW` 返回 `ERROR_INVALID_WINDOW_HANDLE (1400)`，PowerShell 探针拿不到类名；在 `vdmcp-mcp` 进程内临时追踪类名后确认：除 `IME`、`MSCTFIME UI` 外，还有 `UAC_InputIndicatorOverlayWnd`、`UAC Input Indicator`（以及不可见的 `Touch Tooltip Window`、`CiceroUIWndFrame`、`CicLoaderWndClass`）。只过滤前两个时 `windows` 仍为 3，补全后才降到 1。
- 修复：`vdmcp-core::is_system_helper_window_class(class)` 大小写不敏感匹配 5 个系统辅助窗口类：`IME`、`MSCTFIME UI`、`UAC_InputIndicatorOverlayWnd`、`UAC Input Indicator`、`Touch Tooltip Window`；`win.rs::window_info()` 开头用 `GetClassNameW` 取类名（`window_class(hwnd)`），命中即返回 `None`。`vd_windows` / `vd_status` / 监视台舞台共享这一过滤。测试 `system_helper_classes_are_filtered` 覆盖 8 个正例与 5 个反例（`VDMCPTarget`、`Notepad`、`IME Window` 等）。

## 4. 版本与验证

- 版本统一 `26.0.0-alpha.10`：`Cargo.toml`、`Cargo.lock`、`monitor/package.json`、`monitor/package-lock.json`、`monitor/electron/mcp-client.cjs` 默认 `clientVersion`。
- VM（Linux）：`cargo test --workspace` 全过（core 7、harness 7、mcp 14、uia stub 6 等）；`npm run build` 成功（`dist/assets/index-Dybcu8jS.js` 273.55 kB、`index-bVy-iVp1.css` 25.04 kB）；`npm test` 17/17；`cargo build --release -p vdmcp-mcp -p vdmcp-harness` 14 s。
- VM 分发：`electron-builder --linux` 生成 `VirtualDesktopMCP-26.0.0-alpha.10-linux-x86_64.AppImage`（127,237,142 B；`linux-unpacked` 278 MB）；`xvfb-run` 启动 `linux-unpacked/virtualdesktopmcp --no-sandbox`，环境探测报告 `packaged: true`、`appVersion: 26.0.0-alpha.10`、`serverPath` / `harnessPath` 指向 `resources/bin/`，退出码 0。
- Windows 11（10.0.28020，125% 缩放，Electron 45.8.2）：
  - MSVC debug / release 均通过（每次核心改动后 debug ~25 s、release ~60 s）；`vdmcp-mcp.exe --version` / `vdmcp-harness.exe --version` 均为 `26.0.0-alpha.10`。
  - 开发态实时 E2E：`prelude-live-e2e.js` 浅色连续 3 次 `ok: true`（14 步，`windows: 1`，`shot_seq: 7`），深色 1 次 `ok: true`（15 步，含 `theme:dark`，`shot_seq: 8`）；回归 `prelude-e2e.js`、`prelude-palette-e2e.js`、`prelude-task-e2e.js`、`prelude-attach-e2e.js` 全部 `ok: true`。
  - 打包：`npm run dist:win`（带代理）生成 `VirtualDesktopMCP-26.0.0-alpha.10-win-x64-setup.exe`（122,411,205 B）与 `win-unpacked`（360.7 MB / 76 文件），`resources/bin` 内置 `vdmcp-mcp.exe`、`vdmcp-harness.exe`。
  - 打包版冒烟：环境探测 `packaged: true`、`resourcesDir: ...\win-unpacked\resources`、`serverPath: ...\resources\bin\vdmcp-mcp.exe`、`harnessPath: ...\resources\bin\vdmcp-harness.exe`、`appVersion: 26.0.0-alpha.10`；`prelude-live-e2e.js` 浅色与深色均 `ok: true`、`windows: 1`、`shot_seq: 7`。
  - 静默安装 `setup.exe /S /D=<隔离目录>` → 退出码 0；安装目录含 `VirtualDesktopMCP.exe`、`Uninstall VirtualDesktopMCP.exe`、`resources\bin\vdmcp-{mcp,harness}.exe`；桌面与开始菜单创建 `VirtualDesktopMCP.lnk`。已安装副本跑实时 E2E 浅色 `ok: true`（`windows: 1`，`shot_seq: 8`）。`Uninstall VirtualDesktopMCP.exe /S` → 退出码 0；安装目录与两个快捷方式均已移除；无残留 `vdmcp-*` / `VirtualDesktopMCP` 进程。
- 证据：`docs/evidence/alpha10/`（README 列出每个文件的运行方式与断言）。