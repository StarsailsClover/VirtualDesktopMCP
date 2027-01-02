# VirtualDesktopMCP ToDo

<!-- GitHub@StarsailsClover -->

> 开始：2026-12-21（Asia/Shanghai）｜ 目标：v26.0 Alpha 1 桌面后端 + 冒烟 CLI
> 主开发在云主机 Linux；Windows（ZC的STRIKE6）用于实机验证。

## v26.0 Alpha 1

- [x] 仓库骨架：workspace、LICENSE（AGPLNC-3.0）、README（EN/ZH）、CHANGELOG、CONTRIBUTING、CI
- [x] `vdmcp-core`：Desktop 对象（create / verify / close / unique_name）
- [x] `vdmcp-core`：launch（CreateProcessW + lpDesktop）、windows / windows_of / wait_for_window、kill
- [x] `vdmcp-core`：capture（PrintWindow → GetDIBits → RGBA → PNG）
- [x] `vdmcp-core`：input（move / click / type_text / press_key / release_key，全部 PostMessage）
- [x] `vdmcp-target`：冒烟探针窗口
- [x] `vdmcp`：doctor / desktop list / desktop smoke（JSON 报告）
- [x] Linux `cargo check` + `cargo test` 通过；`cargo check --target x86_64-pc-windows-msvc` 通过
- [x] Windows 实机（ZC的STRIKE6，Win11 10.0.28020，125% 缩放，非管理员）：`cargo build` + `cargo test` + `desktop smoke` 通过（证据 `docs/evidence/alpha1/`）
- [x] 推送到 GitHub `StarsailsClover/VirtualDesktopMCP`（默认分支 `v26.0`）


## v26.0 Alpha 2

- [x] `vdmcp-uia` crate: pure rules (normalise / candidates / score / decisive threshold / Pane mapping / automation id)
- [x] `vdmcp-uia`: Rust IUIAutomation client (MTA COM, ElementFromHandle, descendants, client-rect clipping, capabilities, value)
- [x] `vdmcp-uia`: stability probe (120 ms, 160/90 px search, 4 px threshold)
- [x] `vdmcp-uia`: semantic invoke chain Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage click
- [x] `vdmcp-uia`: ValuePattern get/set, window signature
- [x] `vdmcp-target`: Button / CheckBox / Static / Edit child controls
- [x] `vdmcp desktop uia-smoke` + 6 unit tests (Linux) + Windows cross-check
- [x] Windows 实机：`uia-smoke` 18 项检查全部通过（证据 `docs/evidence/alpha2/`）；Alpha 1 `desktop smoke` 回归通过

## v26.0 Alpha 3

- [x] `vdmcp-mcp` crate: stdio JSON-RPC 2.0 server (initialize / ping / tools/list / tools/call; notifications ignored; protocol errors -32700/-32601/-32602)
- [x] 12 tools: vd_status, vd_open, vd_list, vd_windows, vd_launch, vd_screenshot (PNG image block), vd_scan, vd_find, vd_act (invoke / set_value + probe + after-check), vd_input, vd_close, vd_close_desktop
- [x] Window handles restricted to windows on managed virtual desktops
- [x] `vdmcp-uia`: Control.toggle_state in scan + signature (checkbox change visible)
- [x] `vdmcp-mcp`: PMv2 DPI awareness (fixes posted click coords scaled 1.25x at 125% scaling)
- [x] `vdmcp desktop mcp-smoke` end-to-end client (6 unit tests in vdmcp-mcp, Linux stdio pipe test, Windows cross-check)
- [x] Windows 实机：`mcp-smoke` 18/18 通过（证据 `docs/evidence/alpha3/`）；`uia-smoke` / `desktop smoke` 回归通过

## v26.0 Alpha 4

- [x] `vdmcp-harness` crate (lib + bin): stdio MCP server exposing 6 `vd_task_*` tools; spawns `vdmcp-mcp` as a child and calls its tools as an MCP client (stdio JSON-RPC 2.0, initialize once)
- [x] Tools: vd_task_start / vd_task_run / vd_task_step / vd_task_status / vd_task_screenshot / vd_task_close
- [x] Step language: open, launch, windows, scan, find, act, input, screenshot, sleep, expect (text / toggle / value / log / last / file_exists), close, close_desktop
- [x] Task state: desktop, pid, current window, out_dir screenshots, step counters, history, last result; Drop closes open desktops
- [x] Large inner results trimmed (controls_count, top 3 candidates)
- [x] 7 unit tests (Linux) + `cargo check --target x86_64-pc-windows-msvc`
- [x] `vdmcp desktop harness-smoke` end-to-end (17-step plan, 12 checks)
- [x] Windows 实机：`harness-smoke` 12/12 通过（证据 `docs/evidence/alpha4/`）；`mcp-smoke` / `uia-smoke` / `desktop smoke` 回归通过；无残留进程

## v26.0 Alpha 5

- [x] `monitor/` 子项目骨架：package.json（26.0.0-alpha.5）、tsconfig、vite.config、index.html（严格 CSP）
- [x] `electron/mcp-client.cjs`：零依赖 NDJSON stdio JSON-RPC 客户端（懒启动、一次握手、超时、图像块/JSON 文本归一化、isError、崩溃拒单与重启、握手失败清理子进程）
- [x] `electron/main.cjs`：PFQE 风格壳，安全默认（contextIsolation/sandbox/无 nodeIntegration/webviewTag、拒弹窗、导航锁、拒权限），单一 IPC 白名单 `vdmcp:call` → `vd_*`；smoke 钩子含可选 prelude 与桌面清理
- [x] `electron/preload.cjs`：冻结的 `window.vdmcp = { call, env }`
- [x] 渲染层 React 19 + TS：TopBar（衬线字标、连接状态、刷新、主题）、DesktopRail、WindowStage（窗口标签、截图预览、控件表、活动日志）、Inspector（查找/Invoke/设值、原始输入、启动程序）；空态/错误态/不支持平台横幅
- [x] Sails 设计令牌：浅色暖纸 / 深色石墨、衬线标题 + 无衬线正文、同心圆角 18/14/10/7、强调色只用于在场与焦点、tabular-nums、prefers-reduced-motion、12 列 × 24 行栅格（窄屏 2·6·4 / 堆叠）
- [x] 单测 13 项（fixture 假 MCP 服务器）Linux + Windows 通过
- [x] VM 无头 Electron smoke（xvfb，Linux stub vdmcp-mcp 26.0.0-alpha.5）：连接成功、空态、UIA 不可用横幅
- [x] Windows 11 真机 E2E（`prelude-e2e.js` 只点真实 DOM）：新建桌面 → 启动 vdmcp-target.exe → 480×320 截屏 → 扫描 4 个控件 → 查找 Increment（100 分）→ Invoke（Count: 1，界面已变化）；浅色 + 深色（活动日志 6 条）截图；无残留进程（证据 `docs/evidence/alpha5/`）
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、`_devdocs/alpha5-monitor-design.md`

## v26.0 Alpha 6

- [x] `mcp-client.cjs`：`McpStdioClient` 新增 `expectedServer` / `label` / `env`（握手校验 `serverInfo.name`）；新增 `resolveHarnessPath`（`$VDMCP_HARNESS_SERVER` → release → debug）；版本 26.0.0-alpha.6
- [x] `main.cjs`：懒启动第二个客户端 `vdmcp-harness`（`--server` 指向同一个 `vdmcp-mcp`）；新 IPC `vdmcp:task`（start/run/step/status/screenshot/close 六个白名单 + 参数键过滤 + 分操作超时）；`stopClients()`；smoke 清理先关任务再兜底关桌面
- [x] `preload.cjs`：冻结桥新增 `task(op, args)`
- [x] `TaskPanel.tsx` + `WindowStage`「任务」标签：目标 + JSON 计划、开始任务 / 运行计划 / 下一步 / 刷新状态 / 任务截屏 / 关闭任务、状态条、运行结论、任务截屏、步骤历史；任务事件写入活动日志
- [x] 单测 15 项（新增 `resolveHarnessPath` 与第二身份握手 2 例）Linux + Windows 通过；`npm run build`、`cargo build --workspace` 通过
- [x] Windows 11 真机 E2E（`prelude-task-e2e.js` 只点真实 DOM）：填目标 + 6 步计划 → 开始任务 → 运行计划 6/6 全部通过 → 任务截屏 480×320 → 浅色/深色截图；无残留进程（证据 `docs/evidence/alpha6/`）
- [x] Windows 11 真机 E2E 第二轮（`prelude-task-branches-e2e.js`，浅色 + 深色）：失败分支（第 4 步 expect 失败 → `上次运行止于 #4/4 步 · expect：…`）→ 计划耗尽「下一步」→ 窗口重载后「刷新状态」恢复任务（task-1，4 步 / 3 成功 / 1 失败）→ 关闭并新建任务 → 「下一步」×3 → 任务截屏 480×320；无残留进程（证据 `docs/evidence/alpha6/live-task-branches-*.png`）
- [x] 真机发现并修复：`vd_task_step` 返回补 `index`（`9360d5a`），`TaskPanel` 上一步行在缺 `index` 时回退 `cursor`，不再显示 `#NaN`；smoke prelude 支持 `{reload:{delay}}` 重载握手（上限 3 次）
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、`_devdocs/alpha6-task-console.md`、`docs/evidence/alpha6/README.md`

## v26.0 Alpha 7

- [x] `vdmcp-core`：`Desktop::open(name)`（`OpenDesktopW` + 名字回读校验）；`is_vdmcp_desktop_name` 纯函数（仅 `vdmcp-<数字>-<数字>`）；`Desktop::visible_windows()` / `is_visible_window`（可见且非零尺寸）
- [x] `vdmcp-mcp`：新工具 `vd_attach {desktop}`（共 13 个工具）——拒绝非 `vdmcp-<数字>-<数字>` 名称与已受管桌面，打开已有桌面、校验名字、返回窗口数；`ManagedDesktop.attached`；`vd_status`/`vd_list` 带 `attached`；附着桌面 `vd_close_desktop` 仅解除附着（只结束本会话在其上启动的进程，不销毁桌面、不动 Harness 进程）；`vd_windows`/`vd_status` 只列可见非空窗口
- [x] `monitor/electron/main.cjs`：白名单新增 `attach` → `vd_attach`
- [x] 监视台渲染层：`DesktopRail` 新增「任务桌面 · Harness」分组（未附着任务桌面 +「附着」按钮）、已附着桌面显示「附着」徽标 / `Harness` 归属 / 拔插头解除附着；`App.tsx` 维护 `tasks`（连接、刷新、任务开始、任务关闭时经 `vd_task_status {}` 获取），`handleAttachTask`（attach → 切控件页 → 刷新状态 → 选中桌面 → 取窗口并截屏），`handleTaskClosed`（任务关闭时自动解除附着）；窗口按面积从大到小排序让主窗口排首位；`TaskPanel` 挂载时从 Harness 恢复任务（切换停靠标签不再空白），并回调 `onTasksChanged` / `onTaskClosed`；smoke 快照新增 `attached` / `tasks`
- [x] 真机首跑发现并修复（`4ed8398`）：`vd_windows` 在任务桌面上返回 9 个窗口（含隐藏 `Tooltip`/IME 辅助窗口），监视台选中首个 Tooltip 导致 `PrintWindow` 失败、舞台无画面；改为只列可见非空窗口后任务桌面 1 个可见窗口，舞台正常预览
- [x] 单测：`vdmcp-core` 6（新增 `vdmcp_desktop_names`、`visible_window_filter`）、`vdmcp-mcp` 8（新增 `attach_rejects_names_outside_the_vdmcp_scheme`、`attach_accepts_scheme_names_and_fails_cleanly_when_missing`）、`vdmcp-uia` 7、`vdmcp-harness` 7、`vdmcpd` 6；`npm test` 15/15；`cargo check --target x86_64-pc-windows-msvc` 通过；版本 `26.0.0-alpha.7`
- [x] Windows 11 真机 E2E（`monitor/scripts/prelude-attach-e2e.js`，只点真实 DOM）：任务台 6 步计划 `6/6 ok`（`Count: 1`）→ 左栏自动列出任务桌面（`rail-task-listed`）→ 点「附着」→ `selected_desktop = vdmcp-…`、`attached` 含该桌面、`shot = 480×320` → 监视台自己的会话扫描 4 控件 → 选中 Increment → 查找 100 → 调用 Invoke → `界面已变化`、舞台 `Count: 2`、`shot_seq 1→2`；浅色（`vdmcp-25220-0`）与深色（`vdmcp-36956-0`）各一轮，无残留进程（证据 `docs/evidence/alpha7/`）
- [x] 真机回归：`desktop mcp-smoke` PASS、`desktop harness-smoke` PASS、Alpha 6 `prelude-task-branches-e2e.js`（浅色）PASS
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、`_devdocs/alpha7-attach-takeover.md`、`docs/evidence/alpha7/README.md`

## 后续

- [ ] Alpha 9+：Streamable HTTP transport、多桌面并行、打包（electron-builder、图标）、Harness 自身以 lpDesktop 运行并回连；附着桌面的后台轮询/实时刷帧（目前选中桌面时截屏，之后手动 截屏 / 扫描 / 刷新）；允许附着自定义命名的桌面；舞台隐藏无标题辅助窗口标签

## v26.0 Alpha 8（监视台 UI 重做：去繁杂、去 AI 味）

- [x] 设计记录 `_devdocs/alpha8-monitor-redesign.md`：参考（Linear / Raycast / Arc 式克制的工具界面）、信息架构、令牌、构成、交互（命令面板 / 操作抽屉）
- [x] 设计令牌 `tokens.css`：去掉卡片阴影堆叠与点阵底，统一暖灰中性色阶 + 单一强调色（焦点/在场），Sails 衬线标题 / 无衬线正文
- [x] 新外壳：`Sidebar.tsx`（品牌 + 单一桌面/任务桌面列表 + 底部连接/版本/刷新/主题）替代 `TopBar` + `DesktopRail`
- [x] `WindowStage.tsx`：窗口标题 + 纯文字窗口标签（隐藏无标题辅助窗口）+ 舞台主画面（去点阵/去浮层徽章与按钮）；错误横幅移到舞台
- [x] `Dock.tsx`：底部单面板，纯文字标签（控件/活动/任务），截屏/扫描收进右侧工具条，去徽章/计数胶囊/彩色状态点
- [x] `Inspector.tsx` → 右侧「操作」抽屉（查找与操作 / 原始输入 / 启动程序），`Ctrl K` / 工具条 / 点控件行自动打开；Esc 关闭
- [x] `CommandPalette.tsx`：`Ctrl K` 命令面板（模糊/分词过滤、↑↓ 选择、Enter 执行、Esc 关闭；桌面/任务桌面/操作均在列）
- [x] `TaskPanel.tsx`：去 chip 堆叠改 plain meta 行；保留全部 `vd_task_*` 能力与 E2E 文本断言
- [x] 版本升到 `26.0.0-alpha.8`（Cargo workspace、monitor/package.json + lock、mcp-client）
- [x] 新增 `prelude-palette-e2e.js`；更新 `prelude-e2e.js` / `prelude-attach-e2e.js`（新 DOM）；`prelude-task-*.js` 回归
- [x] `npm run build`、`npm test`、VM 无头 smoke
- [x] Windows 11 真机：main / attach / palette / task 浅深色 + 分支回归，证据 `docs/evidence/alpha8/`
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、evidence README、提交并推送 `v26.0`

## v26.0 Alpha 9（打包：electron-builder + 白底 Lucide 显示器图标；Streamable HTTP 传输）

- [x] 应用图标：白底圆角方块 + Lucide `monitor`（电脑屏幕）图标；`monitor/build/icon.svg`、`icon.png`（1024）、`icon.ico`（多尺寸），生成脚本 `monitor/scripts/make-icon.py`
- [x] `monitor/electron/main.cjs`：窗口 `icon`；`electron-builder` 配置（appId / productName / files / extraResources 内置 `vdmcp-mcp` + `vdmcp-harness` / win nsis / linux AppImage / mac dmg），脚本 `pack` / `dist` / `dist:win` / `dist:linux`；`.gitignore` 忽略 `monitor/release/`
- [x] `monitor/electron/mcp-client.cjs` + `main.cjs`：打包后从 `process.resourcesPath/bin` 解析 Rust 二进制；`findBinary` 兼容 `resourcesDir` 参数并补单测
- [x] `vdmcp-mcp`：Streamable HTTP 传输（`--http [addr]`，默认 `127.0.0.1:7331`，端点 `/mcp`）：POST JSON-RPC（`application/json` 响应）、`initialize` 下发 `Mcp-Session-Id`、通知/响应 202、未知会话 404、缺会话 400、GET 405、DELETE 终止、Origin 校验（仅本机）、可选 `VDMCP_HTTP_TOKEN` Bearer；请求体上限；`--help`/`--version`
- [x] `vdmcp-mcp` HTTP 测试：initialize → session → tools/list → tools/call(vd_status) → notification 202 → DELETE → 404；Origin 403；token 401；非法 JSON 400；GET 405
- [x] 版本升到 `26.0.0-alpha.9`（Cargo workspace + lock、monitor package.json + lock、mcp-client）
- [x] VM：`cargo test --workspace`、`cargo build --release`（Linux）、`npm run build`、`npm test`、Linux 目录打包冒烟
- [x] Windows 真机：MSVC release 编译；`electron-builder --win` 产出 NSIS 安装包 + `win-unpacked`；用打包后的 exe 跑一遍真机 E2E（内置二进制、asar 资源路径）；记录体积
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、`_devdocs/alpha9-distribution.md`、证据 `docs/evidence/alpha9/`、ToDo 勾选、提交推送 `v26.0`

## v26.0 Alpha 10（实时刷帧 + 自定义命名桌面可附着 + 输入法辅助窗口过滤）

- [x] 监视台实时刷帧：`live` 状态默认开、`localStorage["vdmcp-monitor-live"]` 持久化、`LIVE_INTERVAL_MS = 1200`；轮询 effect 读 `liveState` ref / `pollBusy`，跳过 busy / 无桌面 / 无 hwnd；`windows` → `stageOrder` → 当前 hwnd 消失则回退最大窗口并清空旧状态 → `screenshot` → `shot_seq++`；dock 纯文字「实时」开关（`data-action="toggle-live"`、`aria-pressed`、激活色 `var(--accent)`）；命令面板「关闭/开启实时刷帧」；`capture(h, quiet, holdBusy)` 让 `handleAct` / `handleInput` 全程持有 busy；smoke 快照加 `live`
- [x] 新增真实 DOM E2E `monitor/scripts/prelude-live-e2e.js`：自动刷帧（无需点击）→ 关「实时」冻结 2.8 秒 → 恢复 → 扫描 / 选 Increment / 查找 / Invoke（`界面已变化`）→ 调用后再来一帧
- [x] 桌面命名放宽：`is_vdmcp_desktop_name` = `vdmcp-` 前缀（大小写敏感）+ 1–48 个 `[A-Za-z0-9._-]`（`VDMCP_DESKTOP_SUFFIX_MAX`）；`vd_open {name}` 与 `vd_attach {desktop}` 共用校验；`vd_task_start` 描述同步；core 测试 6 → 7、MCP 测试 13 → 14
- [x] 辅助窗口过滤：`vdmcp-core::is_system_helper_window_class`（`IME`、`MSCTFIME UI`、`UAC_InputIndicatorOverlayWnd`、`UAC Input Indicator`、`Touch Tooltip Window`，大小写不敏感）；`win.rs::window_class` 用 `GetClassNameW`，`window_info` 命中即跳过；测试 `system_helper_classes_are_filtered`；真机 `vd_windows` 从 3 窗口降到 1
- [x] 版本升到 `26.0.0-alpha.10`（Cargo workspace + lock、monitor package.json + lock、mcp-client）
- [x] VM：`cargo test --workspace`（core 7、harness 7、mcp 14）、`npm run build`、`npm test` 17/17；Linux release 构建；`electron-builder --linux` 产出 `VirtualDesktopMCP-26.0.0-alpha.10-linux-x86_64.AppImage`（127,237,142 B，`linux-unpacked` 278 MB），`xvfb-run` 冒烟 `packaged: true`、`resources/bin` 路径正确
- [x] Windows 11 真机：MSVC debug / release 重编（`--version` 均 `26.0.0-alpha.10`）；`prelude-live-e2e.js` 浅色 ×3 + 深色 ×1 均 `ok: true`（`windows: 1`、`shot_seq` 7/8）；回归 `prelude-e2e.js` / `prelude-palette-e2e.js` / `prelude-task-e2e.js` / `prelude-attach-e2e.js` 均 `ok: true`；`live-dock-light` 证据（抽屉关闭时可见开启态「实时」开关）
- [x] Windows 打包与安装验证：`npm run dist:win` → `VirtualDesktopMCP-26.0.0-alpha.10-win-x64-setup.exe`（122,411,205 B）+ `win-unpacked`（360.7 MB / 76 文件）；打包版环境探测 `packaged: true` / `appVersion: 26.0.0-alpha.10`；打包版 exe 实时 E2E 浅色 + 深色均 `ok: true`；静默安装 `/S /D=<隔离目录>` 退出 0、快捷方式创建；已安装副本实时 E2E 浅色 `ok: true`；静默卸载退出 0、目录与快捷方式移除、无残留进程
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE（含 Alpha 10 章节与实测 quirk）、`_devdocs/alpha10-live-refresh.md`、`docs/evidence/alpha10/README.md`、ToDo 勾选、提交推送 `v26.0`

## v26.0 Alpha 11（Harness 的 Streamable HTTP 传输：共享传输 crate `vdmcp-http`）

- [x] 新 crate `crates/vdmcp-http`：泛型 Streamable HTTP 传输（`HttpServer<T>` + `LineHandler` trait，工厂 `Fn() -> T` 每会话一个实例），无新增外部依赖；`DEFAULT_HTTP_ADDR` / `MCP_PATH` / `SUPPORTED_PROTOCOL_VERSIONS` / `is_local_origin` / `is_loopback`；`serve(label, version, realm, addr, token, factory)`
- [x] `vdmcp-mcp` 改用 `vdmcp-http`（保留 `vdmcp_mcp::http` 重导出），行为不变；原 5 个真实 socket 测试迁到 `vdmcp-http`（canned stub server），`vdmcp-mcp` 保留真实 `Server` 的 HTTP 集成测试
- [x] `vdmcp-harness` 新增 `--http [ADDR]` / `--http=<addr>` / `--token <T>` / `--stdio`（默认 stdio 不变；默认地址 `127.0.0.1:7332`，env `VDMCP_HARNESS_HTTP_ADDR`；token 取 `VDMCP_HARNESS_HTTP_TOKEN` → `VDMCP_HTTP_TOKEN`；非回环无 token 拒绝启动 exit 2）；`--server <path>` 对两种传输都生效；每个 HTTP 会话一个独立 `Harness`（独立任务表、独立内嵌 `vdmcp-mcp` 子进程），`DELETE` 会话时 Drop 关闭仍开放的桌面并杀掉子进程
- [x] 测试：`vdmcp-http` 真实 socket 用例（initialize/session/tools/notification/delete、坏请求/Origin/路径/版本、Bearer token、会话隔离、Origin 分类、loopback 分类）；`vdmcp-harness` HTTP 集成测试（serverInfo `vdmcp-harness`、tools/list 6 个 `vd_task_*`、`vd_task_status {}`、DELETE 后 404）；`vdmcp-mcp` HTTP 集成测试（13 工具、`vd_status`、DELETE 后 404）
- [x] 版本升到 `26.0.0-alpha.11`（Cargo workspace + lock、monitor package.json + lock、mcp-client）；`cargo test --workspace`、`npm run build`、`npm test` 通过
- [x] Windows 真机：MSVC debug + release 编译；`vdmcp-harness.exe --http` 真机真实 socket 走查（initialize → vd_task_start → vd_task_run 启动 target → vd_task_status → vd_task_close → DELETE）；两种传输并存（mcp 7331 / harness 7332）；无残留进程
- [x] 打包与证据：Windows NSIS + Linux AppImage 重打（alpha.11），打包版环境探测；证据 `docs/evidence/alpha11/`
- [x] 文档：README EN/ZH、CHANGELOG、ARCHITECTURE、`_devdocs/alpha11-harness-http.md`、`docs/evidence/alpha11/README.md`、ToDo 勾选、提交推送 `v26.0`；经验库如适用

## v26.0 Alpha 12（并行任务：一任务一子进程、`wait:false` 后台执行、`vd_task_wait`）

- [x] `vdmcp-harness`：每个任务在 `vd_task_start` 时懒启动并独占一个 `vdmcp-mcp` 子进程（`TaskCtx { client, task }`），任务间不再共享控制面管道；`vd_task_status {}` 仍不触发任何子进程启动
- [x] `vd_task_run` 新增 `wait`（默认 `true`，向后兼容）；`wait:false` 立即返回 `{accepted:true,running:true,state:"running",total}`，计划在后台线程执行，每步结束后刷新只读快照（`history`、计数、`current_op`、`executed/total`）
- [x] 新工具 `vd_task_wait {task_id, timeout_ms=30000}`：阻塞直到后台计划结束或超时（`{ok:false,timed_out:true,running:true,current_op,executed,total}`）；空闲时直接返回上次运行摘要（`ran:true/false`）；`TASK_TOOLS` 6 → 7
- [x] 并发保护：运行中的任务拒绝 `vd_task_step` / `vd_task_run` / `vd_task_screenshot`（工具错误，提示用 `vd_task_wait` 或 `vd_task_close`）；`vd_task_status` 永不阻塞
- [x] 取消与清理：`sleep` 分片（25 ms）检查取消标志；`vd_task_close` 对运行中任务先取消并等待在途步骤返回，再 `vd_close_desktop` 并移除任务；`Harness::drop`（stdio EOF / HTTP `DELETE`）取消并等待所有 worker，关闭仍开放的桌面，杀掉每个任务的内嵌子进程
- [x] 测试（Linux，python3 假内层 MCP server，`#[cfg(unix)]`）：两任务并行（sleep 重叠，墙钟明显小于串行）、运行中 `status` 显示 `running/current_op`、busy 拒绝、`wait` 超时后再次等待成功、`close` 取消长 sleep、每任务独立子进程 PID 且关闭后退出、同步 `vd_task_run` 与 `vd_task_wait` 兼容；`cargo test --workspace`、release 构建、`npm run build` / `npm test`
- [x] monitor：`TASK_OPS` 白名单补 `wait`（`vd_task_wait`，`task_id`/`timeout_ms`），`types.ts` 补 `TaskInfo` 可选字段；UI 结构不变
- [x] 版本升到 `26.0.0-alpha.12`（Cargo workspace + lock、monitor package.json + lock、mcp-client）
- [x] Windows 真机：拉取后 MSVC debug + release 编译；`cargo test -p vdmcp-harness -p vdmcp-core -p vdmcp-http`；真机 HTTP 并行 E2E（两任务各跑 launch/find/act/expect/screenshot + sleep，`wait:false` 同时 running，两独立子进程，`wait` 超时/完成，busy 拒绝，close 取消，DELETE 清理，无残留进程；截图证据）
- [x] 打包与验证：Linux AppImage + Windows NSIS 重打（alpha.12）；打包版与静默安装后的内置二进制各跑一遍并行 E2E（子集）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 12 章节 + Next layers）、`_devdocs/alpha12-parallel-tasks.md`、`docs/evidence/alpha12/README.md`、ToDo 勾选、提交推送 `v26.0` 并同步 Windows

完成记录：VM `6bde918`（核心 + Linux 冒烟）、Windows `476ed15`（列表 `executed/total` 补丁 + Windows 真机/打包/安装证据）；Linux alpha.12 AppImage 重打（127,315,066 B）+ `packaged-linux-http.json` 13/13 + `packaged-linux-env.*`；文档 `_devdocs/alpha12-parallel-tasks.md`、`docs/evidence/alpha12/README.md`、CHANGELOG、README EN/ZH、ARCHITECTURE 更新；`vdmcp-harness --help` 文案同步并行语义。

## v26.0 Alpha 13（监视台并行任务台：多任务列表、后台运行、实时进度、按任务取消关闭）

- [x] 版本升到 `26.0.0-alpha.13`（Cargo workspace + lock、monitor package.json + lock、mcp-client）；Rust 逻辑不变（`vdmcp-mcp` 13 工具、`vdmcp-harness` 7 工具）
- [x] 重写 `monitor/src/components/TaskPanel.tsx`：多任务列表 `.task-list`（`data-action="task-select"`，goal/meta/state，选中左侧 2px accent）、`开始任务` 不再因已有任务禁用、`运行计划` 改 `vd_task_run {wait:false}` 后台提交、`anyRunning` 时 300 ms 轮询 `vd_task_status {}`、结束时取单任务 `status` 水合 `last_run + history`、错误计划提示 `计划在第 N 步（op）失败…`、进度条（`role=progressbar`，`executed/total · current_op`）、运行中禁用下一步/截屏、`取消并关闭`（`vd_task_close`，日志区分「已取消运行并关闭」/「已关闭」）、切换/重挂恢复
- [x] `monitor/src/App.tsx` smoke `tasks` 映射补 `running/current_op/executed/total`；`monitor/src/styles/app.css` 新增任务列表与线性进度条样式（Sails 令牌，无徽章/胶囊/彩点）
- [x] `monitor/electron/main.cjs`：烟测清理抽成 `smokeCleanup()`，成功与失败路径都执行（避免 prelude 报错后留下任务桌面里的 `vdmcp-target.exe`）
- [x] 新增真实 DOM E2E `monitor/scripts/prelude-tasks-parallel-e2e.js`：A/B 两任务并行（`running_count 2`，`0/6@launch`）→ 各自 6/6 全部通过 → A/B 任务截屏 480×320 → 任务 D（`sleep 8000`）`取消并关闭` → 活动日志确认 → 最终 C 在后台 `1/2 · sleep`（50% 进度条）供截图
- [x] VM：`cargo test --workspace` 全绿、`cargo build --release`（二进制报 alpha.13）、`npm run build`、`npm test` 17/17；重打 AppImage `VirtualDesktopMCP-26.0.0-alpha.13-linux-x86_64.AppImage`（127,315,100 B；`linux-unpacked` 74 文件 / `du -sb` 291,095,030 B；内置二进制均 alpha.13）；HTTP 冒烟 `linux-http-smoke.json` 与 `packaged-linux-http.json` 各 13/13；`xvfb-run` 环境探测 `packaged-linux-env.*`（`packaged:true`、`appVersion 26.0.0-alpha.13`）
- [x] Windows 11 真机：MSVC debug + release 编译；开发版并行任务台 E2E 浅色 `ok:true`（取消 D 93 ms、A/B 桌面 `vdmcp-38244-0`/`vdmcp-7716-0`、PIDs 5552/8388）与深色 `ok:true`（取消 98 ms）；6 个旧 prelude 回归通过（`prelude-e2e` 首跑偶发超时后重跑通过）
- [x] Windows 打包与安装验证：`VirtualDesktopMCP-26.0.0-alpha.13-win-x64-setup.exe` 122,462,958 B、`win-unpacked` 76 文件 / 378,447,014 B（内置 `vdmcp-mcp.exe` 2,260,480 B、`vdmcp-harness.exe` 754,176 B）；打包版并行 E2E `ok:true`（取消 85 ms）；`packaged-win-env.*` `appVersion 26.0.0-alpha.13`；静默安装后已安装副本并行 E2E `ok:true`，静默卸载退出 0、目录移除、无残留 `vdmcp-*` 进程
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 13 章节 + Next layers）、`_devdocs/alpha13-parallel-task-console.md`、`docs/evidence/alpha13/README.md`、ToDo 勾选、提交推送 `v26.0`

完成记录：`00e94b7`（监视台并行任务台）、`ebcfa45`（E2E prelude + 失败路径烟测清理）、`1f76fcc`（Windows 证据：tasks-light/dark、packaged/installed、packaged-win-env、6 个回归）；Linux 证据与文档见后续提交。

## v26.0 Alpha 14（Harness 私有桌面自托管 + 任务台打磨）

- [x] 版本升到 `26.0.0-alpha.14`（Cargo workspace + lock、monitor package.json + lock、mcp-client）
- [x] `vdmcp-harness`：新 `src/host.rs`（Windows）——服务启动前 `CreateDesktopW("vdmcp-harness-<pid>")` + `CreateProcessW(lpDesktop, STARTF_USESTDHANDLES, CREATE_NO_WINDOW)` 自托管子进程并继承 stdin/stdout/stderr；supervisor 等子进程透传退出码，Job Object `KILL_ON_JOB_CLOSE` 防残留；`VDMCP_HARNESS_HOSTED`；hosted 子进程 stderr 打印 `running on private desktop WinSta0\vdmcp-harness-<pid>`；`--no-private-desktop` / `VDMCP_HARNESS_NO_DESKTOP=1`；失败回退并警告；`--help`/`--version` 不自托管；非 Windows no-op
- [x] `vd_task_rename {task_id, goal}`（`TASK_TOOLS` 7 → 8；trim 后 1–200 字符；`TaskCell.goal: Mutex<String>` 运行中可改名）
- [x] `RunSummary.failed_step = {index, op}`（同步与后台都记录）；`vd_task_status` 单任务与列表项 `last_run` 同构输出；`status {}` 加 `max_running` / `running_count`
- [x] 并发上限：`DEFAULT_MAX_RUNNING=4`、`MAX_RUNNING_LIMIT=16`、`--max-running <N>` / `VDMCP_HARNESS_MAX_RUNNING`、`Harness::with_max_running`；`vd_task_run` 后台/同步超限时工具错误 `concurrency limit reached…` 且不触碰被拒任务
- [x] 集成测试（`tests/parallel_tasks.rs`，`#[cfg(unix)]` 假内层 MCP）：`concurrency_cap_rejects_runs_beyond_max_running_and_recovers`、`rename_updates_the_label_even_while_a_plan_is_running`、`status_list_exposes_last_run_and_failed_step`
- [x] 监视台 TaskPanel：过滤行（`#vdmcp-task-filter` + 「只看运行中」 `task-filter-running` + `.task-filter-empty`）、行内重命名（`task-rename` 铅笔按钮 → `task-rename-input` + save/cancel，Enter/Esc，空名「任务名不能为空」）、行状态 `完成 x/y` / `已取消 x/y` / `失败 · 第 N 步 op`（`is-failed`）、并发上限提示 `运行中 x/y · 已达并发上限` 与到上限禁用「运行计划」；`TASK_OPS.rename`；`types.ts` `TaskFailedStep` / `TaskLastRun` / `max_running` / `running_count`；快照新字段
- [x] `main.cjs`：`backgroundThrottling: false`（遮挡时 Chromium 定时器钳到 1 s）；烟测 `capturePage()` 对 `UnknownVizError` 重试 5×350 ms
- [x] 新真实 DOM E2E `monitor/scripts/prelude-tasks-polish-e2e.js`（需 `VDMCP_HARNESS_MAX_RUNNING=2`）：A/B 并跑到 2/2 上限 → C 运行禁用与上限提示 → A/B 完成 6/6 → C 失败行进「失败 · 第 2 步 expect」→ A 重命名、B 空名校验后改名并关闭 → 过滤 / 只看运行中 → D/E 并行 `1/2 · sleep` 50% 进度条（scroll 模式截底部）
- [x] VM：`cargo test --workspace`（core 7、harness 8+10、http 7、mcp 10、uia 6）、`npm run build`、`npm test` 17/17；release + `dist:linux` 产出 `VirtualDesktopMCP-26.0.0-alpha.14-linux-x86_64.AppImage`（127,327,328 B；`linux-unpacked` 74 文件 / `du -sb` 291,118,823 B；内置 harness 819,400 B / mcp 2,187,800 B 均 alpha.14）；HTTP 冒烟 `linux-http-smoke.json` 与 `packaged-linux-http.json` 各 17/17；`packaged-linux-env.*` `appVersion 26.0.0-alpha.14`
- [x] Windows 11 真机：debug/release 编译；真机 HTTP E2E 35/35 × 3（`win-http-live` / `packaged-http` / `installed-http`）；`EnumDesktopsW` 验证 hosted 桌面存在、supervisor→child、杀 supervisor 连带清理；`--no-private-desktop --max-running 3` 探针；任务台打磨 E2E：开发版浅色/深色/底部滚动、打包版、静默安装版均 `ok:true`；7 个旧 prelude 回归通过；`packaged-win-env.*` `appVersion 26.0.0-alpha.14`；静默卸载干净无残留
- [x] 打包：Windows setup `122,477,102 B`、`win-unpacked` 76 文件 / `378,497,753 B`（内置 harness 797,696 B / mcp 2,260,480 B）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 14 章节 + Next layers + quirks）、`_devdocs/alpha14-private-desktop-and-task-console-polish.md`、`docs/evidence/alpha14/README.md`、ToDo 勾选、提交推送 `v26.0`

完成记录：`4e0d5ae`（核心 + 监视台 + 版本）、`bca42e3`（backgroundThrottling + prelude/host.rs 修复）、`8cdcc9b`（capturePage 重试）、`51757b9`（Windows 证据）。

## v26.0 Alpha 15（任务台状态筛选 + 运行时并发上限 `vd_task_set_max_running`）

- [x] 版本升到 `26.0.0-alpha.15`（Cargo workspace + lock、monitor package.json + lock、mcp-client 默认 clientVersion）
- [x] `vdmcp-harness`：`TASK_TOOLS` 8 → 9，新增 `vd_task_set_max_running {max_running}`（整数 1–16；缺参 / 非整数 / 越界均为工具错误且不改上限；成功返回 `{ok, previous, max_running, running_count}`；运行中可升可降，降到底于 running_count 只挡新运行不杀在跑任务；`vd_task_run` 描述同步）
- [x] 集成测试 `set_max_running_changes_the_cap_at_runtime`（非法值 0/17/-3/"2"/2.5/null/缺参；1/1 拒 B；运行中升 2 → B 被接受；2 运行中降 1 仍允许且新任务被拒；结束后 cap 1 生效；16 接受）；Alpha 14 并发测试时序稳定化（t0 `sleep 1200`、t1 `sleep 6000`）
- [x] 监视台 `TaskPanel.tsx`：`TaskStateFilter` + `taskStateBucket`（全部 / 运行中 / 已完成 / 失败 / 未运行）；`TaskSnapshot` 加 `filter_state` / `max_draft`；第二过滤行 `#vdmcp-task-filter-state` 下拉框 + 「只看运行中」 + `#vdmcp-max-running` 输入框（1–16）+ 「应用」；`TASK_OPS.setmax` → `vd_task_set_max_running`；非法值本地拒绝并提示「并发上限必须是 1–16 的整数」；成功后日志「并发上限已设为 N（当前运行中 K）」并刷新
- [x] `app.css`：`.task-filter-row-sub` / `.task-filter-select`（`width:auto; max-width:116px`，修 `.input{width:100%}` 造成的溢出与横向滚动条，commit `4246a13`）/ `.task-cap-group` / `.task-cap-input` / `.task-cap-apply`
- [x] 新真实 DOM E2E `monitor/scripts/prelude-state-cap-e2e.js`（`VDMCP_HARNESS_MAX_RUNNING=1`）：0/1 → A 1/1 达上限、B 禁用 → 应用 2 → B 运行 2/2 → 运行中状态筛选 → A/B 完成 → C 失败行「失败 · 第 2 步 expect」→ 各状态筛选与叠加「只看运行中」空态 → 本地校验 0 / 17 → 3 生效 → 回到 2；返回 `ok:true`
- [x] VM Linux：`cargo test --workspace`（core 7、harness 8+11、http 7、mcp 10、uia 6）连跑 3 次稳定、`npm run build` + `npm test` 17/17；release 二进制 `26.0.0-alpha.15`；`dist:linux` 重打 AppImage（含 CSS 修复）127,327,360 B、`linux-unpacked` 74 文件 / `du -sb` 291,126,930 B（file-size sum 291,110,546 B；harness 824,024 B、mcp 2,187,800 B）；`linux-http-smoke.json` / `packaged-linux-http.json` 各 22/22；`packaged-linux-env.*` `appVersion 26.0.0-alpha.15`
- [x] Windows 11 真机：MSVC release 编译成功；开发版 `state-cap-light.*` / `state-cap-dark.*` `ok:true`；打包版 `packaged-state-cap-light.*`、静默安装版 `installed-state-cap-light.*` `ok:true`；`win-http-live/` / `packaged-http/` / `installed-http/` 各 41/41；8 个旧 prelude 回归全过（`regression-summary.json`）
- [x] 打包：Windows setup `122,563,314 B`、`win-unpacked` 79 文件 / `378,659,890 B`（内置 harness 804,864 B、mcp 2,260,480 B）；`packaged-win-env.*` `appVersion 26.0.0-alpha.15`（本机 electron 下载不稳，改用 `--config.electronDist=node_modules/electron/dist` 复用已装 Electron 45.8.2）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（工具 9 + Alpha 15 章节 + Measured quirks + Next layers）、`_devdocs/alpha15-state-filter-and-runtime-cap.md`、`docs/evidence/alpha15/README.md`、ToDo 勾选、提交推送 `v26.0` 并同步 Windows

完成记录：`1cdf697`（核心 + 监视台 + 版本）、`4246a13`（CSS 溢出修复）、随后文档与证据提交（Linux 证据在 VM、Windows 证据在 Windows 侧分别提交）。

## v26.0 Alpha 16（任务历史持久化：主进程 JSON 存储 + 历史记录区 + 跨重启回看）

- [x] 版本升到 `26.0.0-alpha.16`（Cargo.toml / Cargo.lock、monitor package.json / lock、mcp-client 默认 clientVersion）；Rust 行为无改动，重编 release 二进制
- [x] 新增 `monitor/electron/task-history.cjs`：`<userData>/task-history.json`（`{version:1, entries}`，最新在前，上限 50），临时文件 + rename 原子写入；`VDMCP_MONITOR_HISTORY_FILE` 覆盖路径，smoke 模式默认写到截图旁 `<out>.history.json`；字段逐项白名单清洗（`failed_step` 仅失败且非取消时保留）；签名 `desktop|task_id|ms|executed|total|ok|cancelled|failed_step` 去重（保留原 id 与 recorded_at，只刷新 goal / desktop）；缺失 / 损坏文件读出空数组；`clearHistory` 删除文件且幂等
- [x] `main.cjs`：新增 `vdmcp:history:list|record|clear` 三个 IPC，全部先做 `isTrustedSender` 校验；`preload.cjs` 暴露冻结的 `window.vdmcp.history = { list, record, clear }`；`types.ts` 新增 `TaskHistoryEntry / TaskHistoryEntryInput / TaskHistoryReply` 与 `VdmcpBridge.history`
- [x] `TaskPanel.tsx`：`past / pastOpen / recordedKeys` 状态；挂载时 `history.list()` 恢复；`useEffect([tasks])` 自动记录非运行中任务的 `last_run`（`recordedKeys` 去重）；`handleClose` 对运行中任务补记一条 `cancelled:true`；`visiblePast` 复用文本 / 状态 / 只看运行中筛选（只留历史时也渲染过滤行；仅存在活动任务时才显示「没有匹配的任务」空态）；可折叠「历史记录」区（`data-action="task-history-toggle"` / `task-history-clear`，行 `.task-history-row` 只读：目标 / `ID · 桌面 · MM-DD HH:mm` / `完成 x/y` / `失败 · 第 N 步 op`（danger）/ `已取消 x/y`（muted））；`TaskSnapshot` 增加 `history_count / history_open / history`
- [x] `app.css`：新增 `.task-history-panel / -head / -toggle / -count / -clear / -list / -empty / -row / -goal / -meta / -state`（hairline、无卡片 / 胶囊 / 彩点；不与旧 `.task-history` 步骤历史冲突）
- [x] 单测 `monitor/tests/task-history.test.mjs`（6 用例：空库与幂等清空、最新在前 + 清洗、去重保留 id/时间并刷新目标、新运行 / 新会话分开、取消与非法载荷拒绝、50 条上限 + 损坏文件恢复）→ `npm test` 23/23
- [x] 两阶段真实 DOM E2E `monitor/scripts/prelude-task-history-e2e.js`（`record / verify / verify-dark / clear`，各阶段独立进程共享 `VDMCP_MONITOR_HISTORY_FILE`）：A `launch+sleep 700+scan` 完成 3/3；B `launch+expect` 失败「失败 · 第 2 步 expect」；最新在前；刷新状态不重复；新进程无活动任务时恢复两条并可筛选 / 折叠；清空后面板消失、`history.list()` 为空、磁盘存储文件被删除
- [x] Windows 11 真机：开发版 `state-history-record.*` → `state-history-verify.*`（浅色）→ `state-history-verify-dark.*`（深色）→ `state-history-clear.*` 四个进程全部 exit 0 / `ok:true`（清空后 `%TEMP%\vdmcp-a16-history.json` 不存在）；打包版 `packaged-history-record/verify/clear.*` `ok:true`；静默安装版 `installed-history-verify.*` `ok:true` 并卸载干净（目录移除、无残留进程）；`packaged-win-env.*` `appVersion 26.0.0-alpha.16`、`packaged:true`；9 个旧 prelude 回归全过（`regression-summary.json`）
- [x] VM Linux：`cargo test --workspace`（core 7、harness 8+11、http 7、mcp 10、uia 6）全绿、`npm test` 23/23、release 二进制 `26.0.0-alpha.16`；`linux-history-verify.*` 与 `packaged-linux-history-verify.*` 用预置两条历史（目标程序仅 Windows）在真实 Electron 上跑完整 verify 阶段 `ok:true`；`dist:linux` 产出 AppImage 127,331,303 B、`linux-unpacked` 74 文件 / `du -sb` 291,140,529 B（file-size sum 291,124,145 B；harness 824,008 B、mcp 2,187,800 B）
- [x] Windows 打包：setup `122,566,482 B`、`win-unpacked` 79 文件 / `378,675,479 B`（内置 harness 804,864 B、mcp 2,260,480 B）；`--config.electronDist=node_modules/electron/dist` 复用已装 Electron 45.8.2
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 16 章节 + Next layers）、`_devdocs/alpha16-task-history-persistence.md`、`docs/evidence/alpha16/README.md`、ToDo 勾选、提交推送 `v26.0` 并同步两端

完成记录：`8c45d9a`（主进程存储 + 桥 + 任务台历史区 + 单测 + prelude + Linux 预置库验证证据）；Windows 真机 / 打包 / 安装证据与文档在其后一次提交。

## v26.0 Alpha 17（任务历史：失败原因 + 按天分组）

- [x] 版本升到 `26.0.0-alpha.17`（Cargo.toml / Cargo.lock、monitor package.json / lock、mcp-client 默认 clientVersion）
- [x] Harness：`FailedStep` 增加 `error`（同步 `vd_task_run` 与后台 `run_plan_in_background` 两条路径都记录 `outcome.error`，trim + 按字符截 300）；`last_run.failed_step` 输出 `{index, op, error}`；`parallel_tasks.rs::status_list_exposes_last_run_and_failed_step` 断言 error 含 `unknown step op`
- [x] 存储 `task-history.cjs`：`sanitizeFailedStep` 白名单 `error`（300 字符，非字符串 → null）；`entryKey` 保持不含 error；新增 `mergeFailedStep` 在重录同一运行时为 Alpha 16 旧记录回填 `error`（保留 id 与 recorded_at）
- [x] `types.ts` / `TaskPanel.tsx`：`TaskFailedStep.error?`；失败历史行追加 `.task-history-error[data-history-error]`（两行截断，title 全文）；`pad2 / dayKeyOf / dayLabel / groupPastByDay` 按本地天分组（今天 / 昨天 / YYYY-MM-DD）；`visiblePast` 文本过滤匹配失败原因；`TaskSnapshot.history[]` 增加 `error / day`
- [x] `app.css`：新增 `.task-history-group / -day / -error`（10.5px 三级墨色分组头、11px 三级墨色两行截断原因；hairline、无卡片 / 胶囊 / 彩点）
- [x] 单测 `monitor/tests/task-history.test.mjs` 新增 1 用例（300 截断、旧记录 null、去重回填保留 id/时间、非字符串拒绝）→ `npm test` 24/24；`cargo test --workspace` 全绿（core 7、harness 8+11、http 7、mcp 10、uia 6）
- [x] `prelude-task-history-e2e.js`：record / verify / verify-dark 断言失败原因文本 `no control shows text`、唯一 error 行、`今天` 分组；verify 新增「文本过滤失败原因 → 仅 B」步骤；返回 `days / errors`
- [x] Linux VM：release 二进制 `26.0.0-alpha.17`；预置库（B 今天 + error / A 昨天）跑 `linux-history-verify.*` 与 `packaged-linux-history-verify.*`，`ok:true`，`days:["今天","昨天"]`、失败原因行正确；`dist:linux` 产出 AppImage 127,335,445 B、`linux-unpacked` 74 文件 / `du -sb` 291,144,794 B（file-size sum 291,128,410 B；harness 826,136 B、mcp 2,187,800 B）
- [x] Windows 11 真机：开发版四进程 `state-history-record/verify/verify-dark/clear.*` 全部 exit 0 / `ok:true`（真实失败原因进入历史、今天分组、清空删文件）；打包 `packaged-history-record/verify/clear.*` `ok:true`；静默安装版 `installed-history-verify.*` `ok:true` 并卸载干净（目录移除、残留进程 0）；`regression-summary.json` 9 个旧 prelude 全过；`packaged-win-env.*` `appVersion 26.0.0-alpha.17`、`packaged:true`
- [x] Windows 打包：setup `122,568,017 B`、`win-unpacked` 79 文件 / `378,690,405 B`（内置 harness 807,936 B、mcp 2,260,480 B）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 17 章节 + Next layers）、`_devdocs/alpha17-history-failure-reason-day-groups.md`、`docs/evidence/alpha17/README.md`、ToDo 勾选、提交推送并同步两端

## v26.0 Alpha 18（历史导出 JSON / CSV + SSE 流式主动消息）

- [x] 版本升到 `26.0.0-alpha.18`（Cargo.toml / Cargo.lock、monitor package.json / lock、mcp-client 默认 clientVersion）
- [x] `task-history.cjs`：`buildExport(entries, format, now)`（JSON 完整结构；CSV 带 BOM、CRLF、转义、state/day/failed_* 列）、`exportHistory(file, format, { exportDir, now })`（只接受 json/csv，文件名 `task-history-YYYYMMDD-HHmmss-SSS.<ext>`，冲突加序号）
- [x] 主进程 `vdmcp:history:export` IPC（受信任来源 + 格式白名单 + 导出目录 `VDMCP_MONITOR_EXPORT_DIR` / smoke 旁 `exports` / `<userData>/exports`）；preload `history.export(format)`；`types.ts` 类型
- [x] `TaskPanel.tsx`：历史区头部「导出 JSON / 导出 CSV」纯文字操作（hairline，无卡片/胶囊）+ 行内导出结果提示（`.task-history-export-note`，显示文件名与条数），snapshot 增加 `history_export`；`app.css` 新样式与键盘焦点
- [x] 单测 `task-history.test.mjs`：JSON/CSV 内容与转义、BOM、空历史、非法格式、文件名唯一、旧记录 error=null
- [x] `vdmcp-http`：`EventHub` / `EventSink` + `LineHandler::event_hub()`；`GET /mcp`（需 `Accept: text/event-stream`）建立每会话单条 SSE 流，`event: message` + `data: <json-rpc>`，keep-alive 注释，`DELETE` 关流，第二条 GET → 409，缺 Accept → 406，HEAD 不受影响；单元测试
- [x] Harness：`Server` 持有 `EventHub`，`Harness` 在 `vd_task_start` / `run(wait:true|false)` / 每步 progress / 完成 / `rename` / `close` / `set_max_running` 时发 `notifications/vdmcp/task` 与 `notifications/vdmcp/cap`；HTTP 集成测试收到 cap 事件与 SSE 生命周期
- [x] README EN/ZH（HTTP 文档 GET /mcp SSE、通知方法契约、历史导出位置）、ARCHITECTURE Alpha 18 章节、CHANGELOG、devdoc、`docs/evidence/alpha18/README.md`
- [x] Linux VM：`cargo test --workspace`、`npm test`、`npm run build`、`cargo build --workspace --release`、预置历史 + 导出/SSE 验证、`npm run dist:linux` 验证
- [x] Windows 真机：开发版 E2E（导出 JSON/CSV 按钮落盘校验 + 失败/完成历史、SSE 任务事件流实测）、回归、打包与打包版/静默安装验证
- [x] 提交（代码 + 证据 + 文档）、bundle 同步、VM 推送远端并核对两端 SHA；截图交付

完成记录：`1a74aca`（历史导出 + SSE 传输 + Harness 通知 + 单测 + Linux 证据）；Windows 真机 / 打包 / 安装证据与文档在其后一次提交。

## v26.0 Alpha 19（监视台 UI 去 AI 味重设计）

- [x] 版本升到 `26.0.0-alpha.19`（Cargo.toml / Cargo.lock、monitor package.json / lock、mcp-client 默认 clientVersion）
- [x] `tokens.css`：收紧圆角（14/10/8/6/4）、暖纸浅色 / 深冷色表面、独立品牌令牌 `--brand-bg/#ffffff` + `--brand-ink/#1a1917`（两主题白底深色 monitor）
- [x] `App.tsx`：`.workbench` 增加 `is-tasks` / `no-desktop` 状态类；命令面板 `openPalette` / `closePalette` 记忆并归还焦点
- [x] `WindowStage.tsx` / `Sidebar.tsx`：三处空态文案精简为单句；空态去图标方块；品牌标 26px 白底深色 1.8 线宽 monitor；脚注精简、完整安全说明保留在 `title`；截图补 intrinsic 宽高
- [x] `TaskPanel.tsx`：重写为工具栏 + 两栏任务台（左：活动任务 + 历史记录；右：新建任务 + 仅选中时渲染当前任务），任务行 goal 独占首行、state 与 meta 同行；历史行 goal/state 同行、meta/error 跨列；删除 `.task-empty`；所有 data-action / id / 历史 class 保留
- [x] `app.css`：Shell / 舞台 / 停靠区 / Inspector / 命令面板重做；无桌面时舞台占 1–4 行、停靠区占 5–24 行（覆盖规则置于 `.workbench.is-tasks .dock` 之后）；任务区 ≤1024px 单列、≤1180px 收窄侧列；`.palette-input:focus-within` accent 下划线
- [x] `monitor/tests/task-history.test.mjs`：CSV 日期断言改为 `localDay(Number(recorded_at))`；`npm test` 28/28；`cargo test --workspace` 51 绿；`npm run build` / `cargo build --release` 通过
- [x] Linux VM：release 二进制与监视台构建 `26.0.0-alpha.19`；预置历史 verify 浅色 1440 / 深色 1440 / 浅色 1120 全 `ok:true`；`xdotool` 真实键盘走查 43 次 focusin / 24 控件全部 `:focus-visible`、Esc 归还焦点；`npm run dist:linux` 产出 AppImage 127,384,749 B、`linux-unpacked` 74 文件 / `du -sb` 291,261,523 B；打包版 verify `ok:true`
- [x] Windows 11 真机：9 个既有 prelude（main / palette / task / parallel / polish(MAX_RUNNING=2) / branches / state-cap(MAX_RUNNING=1) / live / attach）全部 exit 0、`ok:true`；真实历史 `record → verify-real → verify-dark` 全部 `ok:true`；打包 `win-unpacked` verify `ok:true`、快照 `version: 26.0.0-alpha.19`
- [x] Windows 打包：setup 122,518,096 B；`win-unpacked` 77 文件 / 378,652,818 B（harness 882,688 B、mcp 2,298,368 B）；本轮未重复 NSIS 静默安装/卸载验证（安装配置未变，Alpha 18 已验证）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 19 章节 + 布局覆盖特异性记录）、`_devdocs/alpha19-monitor-ui-redesign.md`（ByeSlop 10 条 + 六层 + 保留信息清单 + 键盘/双宽度走查）、`docs/evidence/alpha19/README.md`、ToDo 勾选
- [x] 提交文档与全部证据（`6480aa1`）、bundle 同步 Windows、push 远端 `v26.0` 并核对两端 SHA 一致（代码 `875ac48` + 文档证据 `6480aa1`）；截图交付

完成记录：代码提交 `875ac48`（tokens / app.css / App / WindowStage / Sidebar / TaskPanel / 日期单测 + 版本升至 alpha.19）；Windows 证据临时分支 `def46f3`，Linux 与 Windows 证据及文档在后续文档提交。

## v26.0 Alpha 20（监视台接入 Harness SSE 实时推送）

- [x] 版本升到 `26.0.0-alpha.20`（Cargo.toml / Cargo.lock、monitor package.json / lock、`mcp-client.cjs` 与 `harness-http.cjs` 默认 clientVersion）
- [x] `monitor/electron/harness-http.cjs`：以 `--http 127.0.0.1:0` + 环境变量随机 Bearer token 启动 `vdmcp-harness`，解析就绪端口（仅回环 http）；实现 Streamable HTTP（initialize / notifications/initialized / Mcp-Session-Id / tools/call）、SSE `GET /mcp` 增量解析与同会话断线重连（100 ms → 2 s 退避、400/404 清会话、409 重试）、启动/握手失败清理子进程、子进程退出拒绝 pending 并在下次调用重启、`stop()` 收尾（拒绝 pending、杀子进程、可重启）
- [x] `main.cjs` / `preload.cjs` / `types.ts`：`getHarness()` 改用 `HarnessHttpClient`（`client` 仍 stdio）；`sendHarnessEvent` 白名单转发 `task` / `cap` / `link` 到 `vdmcp:harness:event`；冻结 `window.vdmcp.harness.subscribe(listener)` + `harness.state()`（受信任 IPC `vdmcp:harness:state`），修复实测发现的晚挂载丢 link 事件竞态
- [x] `TaskPanel.tsx`：订阅先于 hydrate，`unknown` 时用 `harness.state()` 补齐链路；推送直接合并任务行 / cap / 关闭（`closingIdsRef` 忽略本地关闭回声）；`finished` 经 `settleFinished` 签名（`ms|ok|cancelled|executed/total|failed_error`）与轮询去重；`connected` 转换立即对账；connected 且运行中 5 s 对账，断线回退 300 ms（空闲 1.5 s），`unknown` 空闲不轮询；`handleRun` 清除签名且不回退 SSE 已推进的 `executed/current_op`；snapshot 增加 `sse_state / sse_events / reconcile_count`
- [x] 单测 `monitor/tests/harness-http.test.mjs`（7 用例：回环 URL / 握手与会话复用 + task/cap 通知 / JSON-RPC 与工具错误 / SSE 断开重连同会话 / 身份不符清理 / 子进程死亡拒单并重启 / `stop()` 拒单与可重启 / 启动超时清理）+ fake fixture（`fake-harness-http.cjs`、`fake-harness-hang.cjs`）→ Linux 与 Windows `npm test` 均 **35/35**
- [x] 新 E2E `monitor/scripts/prelude-sse-e2e.js`：Windows `verify` / `verify-dark` 真实 `launch + sleep 1400 + scan` 任务全程推送驱动（`mid: executed 1/3, sse_events 3, reconcile_count 1` → `after: 3/3 ok, sse_events 6, reconcile_count 1, history 1, delta 5`；cap 3→4 后 `sse_events` 8，reconcile 仍为 1）；Linux `connect` / `connect-dark` 验证 SSE 连接 + 两次 cap 推送且 reconcile 不变
- [x] Linux VM：`npm run build`、`npm test` 35/35、`cargo test --workspace` 51 绿、`cargo build --workspace --release`（`vdmcp-harness 26.0.0-alpha.20`）；开发版 `linux-dev-connect-light/dark.*` 与打包版 `linux-packaged-sse-light/dark.*` 全 `ok:true`（1440×900）；`npm run dist:linux` 产出 AppImage 127,388,891 B、`linux-unpacked` 74 文件 / `du -sb` 291,287,145 B（file-size sum 291,270,761 B；harness 892,240 B、mcp 2,226,304 B）
- [x] Windows 11 真机：`npm test` 35/35、release 构建 `26.0.0-alpha.20`；开发版 `win-sse-verify-light/dark.*` 与打包 `win-unpacked` 的 `win-packaged-sse-verify.*` 全 exit 0 / `ok:true`（打包快照 `version: 26.0.0-alpha.20`）；9 个旧 prelude 回归 exit 0 / `ok:true`（`win-regression-summary.json`）
- [x] Windows 打包：`npm run dist:win` 产出 setup `122,522,809 B`、`win-unpacked` 76 文件 / `378,678,705 B`；本轮未重复 NSIS 静默安装/卸载（安装配置自 Alpha 18 起未变）
- [x] 文档：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 20 章节 + Next layers 改为 Alpha 21/22 路线）、`_devdocs/alpha20-monitor-sse.md`、`docs/evidence/alpha20/README.md`、ToDo 勾选；提交、bundle 同步两端、push 并核对 SHA；交付截图

完成记录：代码提交 `2236cb6`（HarnessHttpClient / 主进程与 preload 接入 / TaskPanel 推送优先 / 单测 + fixture / prelude / 版本升至 alpha.20；含 `harness.state` 晚挂载竞态修复）；文档与全部证据在其后一次提交。

## v26.0 Alpha 21（稳定性与安全加固）

- [x] Rust 传输层资源上限：`vdmcp-http` SSE 队列从无界 `mpsc::channel` 改为有界 `sync_channel`（`MAX_SSE_QUEUE`，队满丢新消息但不摘流，断连才清 hub），单服务器会话上限 `MAX_SESSIONS`（超出返回 429，DELETE 后可再建），补单测（队满不摘流/断连摘流、会话上限与释放）
- [x] Harness 资源上限：单会话任务上限 `MAX_TASKS`、单计划步数上限 `MAX_PLAN_STEPS`、任务目标长度上限 `MAX_GOAL_CHARS`（start 与 rename 统一校验）、每任务步骤历史上限 `MAX_STEP_HISTORY`（保留最近步骤，`step_count` 改用累计计数），补单测
- [x] 监视台 Electron 加固：抽出纯函数 `electron/policy.cjs` 严格校验 IPC 来源（仅主 frame + 精确 URL/origin，修复 `startsWith` 前缀绕过与子 frame 放行）、`app.enableSandbox()`、`will-attach-webview` 拒绝、`will-redirect` 与 `will-navigate` 导航锁、拒绝所有权限请求/检查/设备权限、窗口打开一律 deny（不再自动 `shell.openExternal`）、`webPreferences` 收紧（`webSecurity`、`allowRunningInsecureContent:false`、`nodeIntegrationInSubFrames:false`）、新增 `policy.test.mjs`
- [x] Node 客户端与历史存储资源上限：`mcp-client.cjs` stdio 单行上限（超限杀子进程并拒绝 pending）、`harness-http.cjs` 启动行缓冲上限与 HTTP 响应体上限（SSE 4 MB 帧缓冲上限保留并补测）、`task-history.cjs` 读取文件大小上限；扩展 `harness-http.test.mjs` / `mcp-client.test.mjs` / `task-history.test.mjs`
- [x] CI 加固：`.github/workflows/ci.yml` 顶层 `permissions: contents: read`、checkout 不持久化凭据、job 超时，Linux/Windows 两端新增监控台 `npm ci && npm test && npm run build`（跳过 Electron 二进制下载），校验 YAML
- [x] 版本升到 `26.0.0-alpha.21`（Cargo.toml / Cargo.lock、monitor package/lock、默认 clientVersion），更新 README 状态/说明
- [x] 验证：Linux VM `cargo test --workspace`、`cargo build --workspace --release`、`npm test`、`npm run build`、开发版与打包版 smoke；Windows 真机 `npm test`、`npm run build`、release 构建、旧 prelude 回归 + SSE verify、`dist:win` 与打包版 smoke；`dist:linux` 与 Linux 打包版 smoke
- [x] 文档与证据：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 21 章节 + Next layers 更新）、`_devdocs/alpha21-hardening.md`、`docs/evidence/alpha21/README.md`、ToDo 勾选；提交、bundle 同步两端、push 并核对 SHA；交付截图

完成记录：代码提交 `06fd2f4`（Rust 传输层与 Harness 资源上限 / Electron 加固 / Node 客户端与历史存储上限 / CI / 版本升至 alpha.21）；Windows 验证发现并修复 `smoke.mjs` 在 `app.enableSandbox()` 下仍传 `--no-sandbox` 导致 Electron 45 崩溃（`0xC0000005`）的问题，提交 `0b34874`；文档与全部证据在其后一次提交。验证结果：npm 42/42 双端；Rust 测试 Linux 56、Windows 44（`parallel_tasks.rs` 仅 Unix、另 1 项 mcp 测试非 Windows）；Linux 开发/打包与 Windows 开发/打包 smoke 全过；Windows 9 个旧 prelude 回归全过。


## v26.0 Alpha 22（发布收尾：静默安装烟测、签名核验与最终发布说明）

- [x] 版本升到 `26.0.0-alpha.22`（Cargo.toml / Cargo.lock 7 处、monitor package.json / package-lock 2 处、`mcp-client.cjs` 与 `harness-http.cjs` 默认 clientVersion）
- [x] 新增 `monitor/scripts/prelude-release-env.js`：返回打包版 `env()` 与 `ok: packaged === true`
- [x] 新增 `monitor/scripts/verify-win-signing.ps1`：核验 NSIS 安装包、app exe、`vdmcp-mcp.exe`、`vdmcp-harness.exe` 四项 Authenticode 状态，输出 JSON 报告（sha256/大小/签名者/时间戳）；报告模式 exit 0，`-RequireValid` 在未全部 `Valid` 时 exit 1
- [x] 新增 `monitor/scripts/silent-install-smoke.ps1`：`setup.exe /S /D=<全新无空格临时目录>` → 用 release prelude 运行已安装副本（无 `--no-sandbox`、清空二进制覆盖变量）→ 断言版本/`packaged`/资源路径均位于安装目录 → 静默卸载（`finally` 兜底）→ 断言安装目录、新增快捷方式、新增进程全部清除；写出 `silent-install-summary.json`
- [x] Windows 真机：`npm test` 42/42、`cargo test --workspace` 44、`npm run build`、`cargo build --release`、`npm run dist:win`；签名报告 `win-signing-report.json`；静默安装烟测 `silent-install-summary.json`
- [x] 核验签名凭据并如实记录阻塞：Windows `Cert:\CurrentUser\My` / `LocalMachine\My` CodeSigningCert 均 0；`WIN_CSC_LINK` / `CSC_LINK` 未设置；VM secrets 无签名章节、无 `.pfx`/`.p12`；electron-builder 日志 `no code signing certificate configured, signing is skipped`；报告 0/4 `Valid`、4/4 `NotSigned`；`-RequireValid` exit 1（预期）
- [ ] 使用受信任 Windows Authenticode 证书重新签名并验收（阻塞：当前无证书；证书到位后设置 `WIN_CSC_LINK` 或 `CSC_LINK` + `CSC_KEY_PASSWORD`（或 `win.signtoolOptions`），重跑 `npm run dist:win`，`verify-win-signing.ps1 -RequireValid` 全 `Valid` 并重跑静默安装烟测）
- [x] Linux VM：`npm test` 42/42、`cargo test --workspace` 56、`cargo build --release`、`npm run build`、`npm run dist:linux`；`linux-packaged-env.*` 打包版 env 烟测 exit 0（`appVersion 26.0.0-alpha.22`、`packaged: true`）
- [x] 文档与证据：CHANGELOG、README EN/ZH、ARCHITECTURE（Alpha 22 章节 + Next layers）、`_devdocs/alpha22-release.md`、`docs/evidence/alpha22/README.md`、ToDo 勾选
- [x] 提交文档与全部证据、同步 Windows、push 远端 `v26.0` 并核对两端 HEAD 与远端 SHA；交付截图

完成记录：代码提交 `448cae0`（版本升至 alpha.22 + release env prelude / 签名核验 / 静默安装烟测脚本）；文档与全部证据在其后一次提交。验证结果：双端 npm 42/42；Rust Linux 56、Windows 44；Windows 静默安装烟测 `ok: true`、20/20 项检查、2 个快捷方式创建后清除、安装目录移除、残留进程 0；Windows Authenticode 4/4 `NotSigned`（阻塞于受信任证书，未伪造签名）。

## v26.0 Alpha 23（macOS 验证：CI 基线 + 后端差距审计）

- [x] `.github/workflows/ci.yml` 新增 `macos` job：release 构建、`cargo test --workspace`、`vdmcpd doctor`、监视台 `npm ci/test/build`、`npm run dist:mac -- --dir`（未签名）、打包版 `prelude-release-env.js` env 烟测、上传证据 artifact
- [x] 在 GitHub `macos-latest` runner 实跑并归档证据到 `docs/evidence/alpha23-macos-runner/`
- [x] 审计 macOS 后端差距：`vdmcp-core` / `vdmcp-uia` 仅 Windows 实现，macOS 走 `stub.rs` 返回 Unsupported；`vdmcp-target` 为 Win32-only；无 macOS 真机与 TCC（Accessibility / Screen Recording）授权环境
- [x] 文档：`_devdocs/alpha23-macos.md`、CHANGELOG、README EN/ZH、ARCHITECTURE（Next layers）、ToDo 勾选
- [x] 提交、推送 `v26.0` 并核对远端 SHA

完成记录（2027-01-02，Alpha 23 基线，版本仍为 `26.0.0-alpha.22`）：提交 `8008ef2`（ci.yml 新增 macos job）、`3af464f`（WindowStage 命令面板提示按平台显示 `⌘ K` / `Ctrl K`）、`b9236e7`（证据与文档）。GitHub Actions run `53290829778` 三 job 全绿（linux 55 s、windows 1m58 s、macos 1m42 s，job `165034649732`，runner `macos-26-arm64` / macOS 26.7.3）；`cargo test --workspace` 50 passed（core 7、harness 12、parallel 5、http 10、mcp 10、uia 6），`npm test` 42/42，`vdmcpd doctor` 报 `platform_supported: false`，`dist:mac -- --dir` 产出未签名 `VirtualDesktopMCP.app`，打包版 env 烟测 `ok: true`（`appVersion 26.0.0-alpha.22`、`electron 45.8.2`、`platform darwin`、`packaged true`，截图 1120×688、提示 `⌘ K`、横幅“当前系统不支持私有桌面（仅支持 Windows）。”）。证据在 `docs/evidence/alpha23-macos-runner/`，设计记录 `_devdocs/alpha23-macos.md`。

局限：macOS 桌面后端未实现（`vdmcp-core` / `vdmcp-uia` 在非 Windows 走 `stub.rs` 返回 `Unsupported`；`vdmcp-target` 为 Win32-only）；无 macOS 真机，无法自动授予 TCC（Accessibility / Screen Recording），也未验证 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书。

下一层候选：先定 macOS 语义（共享桌面 + TCC 授权，或虚拟化方案），再实现 macOS `vdmcp-core` 后端（窗口枚举 / 启动 / 截屏 / 输入 / 结束进程）、基于 AXUIElement 的 `vdmcp-uia` 与 AppKit 探针 App，最后在真机上按 `_devdocs/alpha23-macos.md` §4 清单验证。

## v26.0 Alpha 24（macOS 共享桌面后端：Core / UIA / AppKit 探针 / macos-smoke / CI 实跑）

- [x] `vdmcp-core` macOS 后端（`src/mac.rs`）：`$TMPDIR/vdmcp-desktops` 注册表 `Desktop`（create/open/verify/launch/windows/windows_of/wait_for_window/capture/kill/station_desktops）、`CGWindowListCopyWindowInfo` 过滤、`screencapture -l` + png 解码、`CGEventPostToPid` 输入；`platform_supported()` = windows || macos；新增 `Permissions` / `permissions()`
- [x] 事件寻址修复：鼠标事件用私有 `CGEventSource` + 字段 40/45/51/58/91/92（目标 pid / HID 源状态 / 目标窗口 / 窗口寻址路由 / 指针下窗口与处理窗口），键盘事件带私有源、0 flags、字段 40；探针 view `acceptsFirstMouse` 返回 true
- [x] `vdmcp-uia` macOS 层（`src/mac.rs`）：AXUIElement 树遍历、角色/type_id 映射、scan/find/probe/invoke(`AXPress`)/set_value/get_value/signature/match_control；未授权 Accessibility 时给出提示错误
- [x] `vdmcp-target`：`build.rs` 在 macOS 目标用 `xcrun swiftc` 编译 `src/macos/main.swift` 为嵌入探针（其他目标写空占位）；`main.rs` 解包到 `$TMPDIR/vdmcp-target-probe/probe-<hash>` 并 `exec`（保持 pid）；AppKit 窗口含 Increment / Enable me / Count: 0 / Edit(id 101)，日志与 Win32 探针一致
- [x] `vdmcpd`：`doctor` 报告 backend + `permissions()` + `partial` 判定；新增 `desktop macos-smoke`（必需项不依赖 TCC，TCC 门控 capture/ax/input，`passed = required_ok && tcc_ok`，输出 `macos-smoke-report.json` / `macos-target.log` / `macos-smoke-capture.png`）
- [x] `vdmcp-mcp`：工具描述与 instructions 补充 macOS 共享桌面语义；unsupported 平台测试门控收窄为 `not(any(windows, macos))`
- [x] `.github/workflows/ci.yml` macOS job：Doctor 改名并写 `docs/evidence/alpha24-macos/doctor.log`；新增 `macos-smoke` 步骤；新增 artifact `macos-desktop-smoke`
- [x] 版本升至 `26.0.0-alpha.24`（Cargo.toml / Cargo.lock 7 处 / monitor package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 本机验证：`cargo check --workspace --target aarch64-apple-darwin` 通过；Linux `cargo test --workspace` 56 项通过（一个 harness SSE 单测在负载下偶发失败，重跑通过）
- [x] CI 实跑 3 轮：`53293299788`（af8842d，input 失败 → 定位为 CGEventPostToPid 无窗口地址）→ `53293975829`（26feeae，全部通过）→ `53294391691`（0990150，最终版：linux 51 s / windows 1 m 54 s / macos 1 m 59 s 全绿；macOS 26.7.3 runner 上 TCC accessibility=true screen_recording=true，6/6 必需项 + 截屏 480×352 579 色 + AX 5 控件 / AXPress → `button 1` / set_value `vdmcp ok` + 点击 `click 60 40 left` / 键入 `text vdmcp ok` 标题更新，`passed: true`）
- [x] 文档与证据：`_devdocs/alpha24-macos-backend.md`、`docs/evidence/alpha24-macos/README.md` 及 9 个证据文件、CHANGELOG、README EN/ZH、ARCHITECTURE、ToDo 勾选

完成记录（2027-01-02，Alpha 24，版本 `26.0.0-alpha.24`）：代码提交 `af8842d`（macOS 后端 + AppKit 探针 + macos-smoke + CI）、`26feeae`（窗口寻址 CGEvent 修复）、`0990150`（`passed` 门控 TCC 检查）；评审中发现两处过程失误已修正：一条坏提交 `a9b0c79` 误提交后由 `0990150` 修正（对应旧 CI 运行已取消），以及一次 `cargo check | tail` 掩盖了非零退出码。GitHub Actions run `53294391691` 三 job 全绿；macOS 打包版 env 烟测 `ok: true`（`appVersion 26.0.0-alpha.24`、`platform darwin`、`packaged true`），截图中“当前系统不支持私有桌面”横幅已消失，舞台显示“还没有私有桌面 / 新建私有桌面”。

局限：未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；指针寻址依赖未公开的 CGEvent 字段 51/58；Windows Authenticode 仍阻塞于受信任证书。

## v26.0 Alpha 25（macOS 端到端：MCP + Harness 在共享桌面上的真实验证）

- [x] `vdmcp-core` macOS：`Desktop::launch` 把 `Child` 交给独立等待线程 `child.wait()` 回收（SIGKILL 后不再以僵尸形式残留，`kill(pid, 0)` 报已消失；长会话不堆积僵尸）
- [x] AppKit 探针：`keyDown` 记录 `key <keyCode>`（回车 36，对应 Win32 探针的 `key 13`）；Edit 字段每 100 ms 轮询（并在 `controlTextDidChange` 中）记录 `edit <value>`，AXValue 从外部写入也能被日志观察到
- [x] `vdmcpd`：`desktop mcp-smoke` 在 macOS 期望 `key 36`；`desktop harness-smoke` 在 macOS 用 `shared_desktop_visible` 取代 `no_leak_to_user_desktop`
- [x] `.github/workflows/ci.yml` macOS job：新增 `macOS MCP smoke` 与 `macOS harness smoke` 步骤，日志 `mcp-smoke.log` / `harness-smoke.log`，新增 artifact `macos-e2e-smoke`
- [x] 版本升至 `26.0.0-alpha.25`（Cargo.toml / Cargo.lock 7 处 / monitor package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 本机验证：`cargo check --workspace --target aarch64-apple-darwin` 通过；Linux `cargo test --workspace` 通过（`parallel_tasks` 一项在负载下偶发失败，重跑通过）
- [x] CI 实跑一轮即全绿：run `53296283068`（commit `dcf0dc265227`），linux 1 m 0 s / windows 1 m 54 s / macos 2 m 26 s（job `165051743170`，macos-26-arm64 20261215.0569.1，macOS 26.7.3）；release 构建 56.04 s，工作区测试 56，监视台 42/42，打包 env 烟测 `ok: true`（`26.0.0-alpha.25`）；macOS：doctor ok → `desktop macos-smoke` PASS → `desktop mcp-smoke` PASS（18/18 项）→ `desktop harness-smoke` PASS（12/12 项，17 步计划 17/17，状态 19/19）
- [x] 文档与证据：`_devdocs/alpha25-macos-e2e.md`、`docs/evidence/alpha25-macos/README.md` 及 mcp/、harness/、日志与打包 env 证据、CHANGELOG、README EN/ZH、ARCHITECTURE、ToDo 勾选

完成记录（2027-01-02，Alpha 25，版本 `26.0.0-alpha.25`）：代码提交 `dcf0dc265227`；CI run `53296283068` 三 job 全绿且端到端冒烟一次通过——`desktop mcp-smoke` 18/18（vd_open → vd_launch pid 2995 / window 0x27 → vd_screenshot PNG 图像块 → vd_scan 5 控件 → vd_find 100 分 → vd_act invoke Increment `Count: 1` → 勾选框 `toggle_state: on` → set_value `from mcp` → vd_input `click 60 40 left` / `text hi` / `key 36` → 非法窗口拒绝 → 关闭后 vd_list 为空）；`desktop harness-smoke` 12/12（任务桌面 `vdmcp-harness-3081`，17 步计划全过，状态 19/19，截图写入 out_dir，关闭后 pid 3085 已消失）。证据在 `docs/evidence/alpha25-macos/`。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；macOS 上尚未覆盖 `vd_attach` 跨会话附着、MCP over `--http`、打包版监视台端到端驱动桌面；Windows Authenticode 仍阻塞于受信任证书。

## v26.0 Alpha 26（macOS Streamable HTTP + 跨会话 `vd_attach` 端到端）

- [x] `vdmcpd` 新增 `desktop http-smoke`：极简阻塞 HTTP/1.1 客户端 + `HttpMcp` 会话助手，在随机回环端口拉起 `vdmcp-mcp --http` 与 `vdmcp-harness --http --server vdmcp-mcp`，Bearer token 经环境变量传入（不进 argv）
- [x] MCP `--http` 守卫：无 token → 401 + `WWW-Authenticate: Bearer realm="vdmcp-mcp"`、错 token → 401、外来 `Origin` → 403、缺会话 → 400、未知会话 → 404、`DELETE` → 204 后再用 → 404
- [x] 跨会话附着（同进程两个 `Server`）：会话 A `vd_open` / `vd_launch` / `vd_windows` / `vd_screenshot`；会话 B `vd_attach` → `attached:true` / 已验证 / 列表标记附着 / `vd_windows` / `vd_find` / `vd_act` invoke → A 读到 `Count: 1`；`Default`、不存在、重复附着均被拒；B 解除附着一律不杀进程，A 仍持有桌面、窗口与控件（再调用 → `Count: 2`）
- [x] Harness `--http` + 任务桌面附着：无 token → 401 + `realm="vdmcp-harness"`、缺会话 400 / 未知 404、`tools/list`；`vd_task_start {}` → `task-1` / `vdmcp-<pid>-0`；会话 C（`vdmcp-mcp --http` 进程，与任务桌面属主是不同进程）在启动前 `vd_attach`（`windows: 0`）；6 步计划全过；C 看到任务窗口、扫描 `Count: 1` 并调用；Harness 计划 2 断言 `Count: 2` 通过；C 解除附着后任务仍打开；C `DELETE` 204/404；`vd_task_close` 杀掉探针（已回收）；H `DELETE` 204/404
- [x] CI macOS job：`desktop http-smoke` 输出到 `docs/evidence/alpha26-macos/http`，日志 `http-smoke.log`，artifact `macos-http-smoke`
- [x] 版本升至 `26.0.0-alpha.26`（Cargo.toml / Cargo.lock 7 处 / monitor package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 顺带修复无关偶发测试：`parallel_tasks::set_max_running_changes_the_cap_at_runtime` 计划 sleep 1.5 s → 4 s、两处 wait 超时 5 s → 15 s（小内存 VM 上 1.5 s 计划会在后续调用前结束，`running_count` 0 ≠ 2；改后 5/5 定向重跑 + 2 次全量通过）
- [x] 本机验证：Linux / `aarch64-apple-darwin` / `x86_64-pc-windows-msvc` `cargo check` 通过；Linux 放行守卫干跑确认全部传输层检查为真（并发现 harness `--server` 误传自身）；`cargo test --workspace` 56 通过；监视台 42/42
- [x] CI 实跑首轮全绿：run `53297682796`（commit `0c9ae547cd0c9d29609092fc09cafbc8e22b240c`），linux 58 s / windows 1 m 48 s / macos 2 m 51 s（job `165056192419`，macos-26-arm64 20261215.0569.1，macOS 26.7.3 25G342）；release 构建 1 m 04 s，工作区测试 56，监视台 42/42，打包 env 烟测 `ok:true`（`26.0.0-alpha.26`）；`desktop http-smoke` PASS 44/44（桌面 `vdmcp-3324-0` / pid 3326 / 窗口 0x36；任务 `task-1` 于 `vdmcp-3340-0` / pid 3341 / 窗口 0x3f；探针日志 `button 1` / `button 2`）
- [x] 文档与证据：`_devdocs/alpha26-macos-http-attach.md`、`docs/evidence/alpha26-macos/README.md` 及 13 个证据文件、CHANGELOG、README EN/ZH、ARCHITECTURE

完成记录（2027-01-02，Alpha 26，版本 `26.0.0-alpha.26`）：无生产代码改动——新自测证明 macOS 注册表桌面的 `Desktop::open` + 实时 pid 列表重读、HTTP 传输守卫与会话生命周期、Harness 任务桌面被第三进程附着全部按设计工作。证据在 `docs/evidence/alpha26-macos/`（`http/http-report.json` 44/44，`task-1-1.png` 10065 B 为 `Count: 1`，`task-1-2.png` 10157 B 为 `Count: 2`）。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；macOS 上打包版监视台端到端驱动桌面未覆盖（其 env 烟测只证明启动与版本/路径）；Windows Authenticode 仍阻塞于受信任证书。

## v26.0 Alpha 27（macOS 打包版监视台端到端）

- [x] 设计文档 `_devdocs/alpha27-macos-monitor-e2e.md`：范围（打包 `.app` 由真实 DOM prelude 驱动主流程浅色/深色与任务台）、检查矩阵、风险（TCC 归属、屏幕钳制、主题持久化、单实例锁）
- [x] 新增 `monitor/scripts/verify-packaged-e2e.mjs`：解析 `<base>.log` 最后一条 `smoke prelude: {...}`、`<base>.json` 终态快照、`<base>.png` 头与尺寸（≥1000×600）；通用 8 项 + main 专属（桌面/窗口/截屏/控件/12 步标记/结果文案，深色加活动页签）+ task 专属（任务/桌面/状态/6/6/任务截屏/SSE 连接/事件数/6 步标记）；写 `report.json`，失败退出非零
- [x] 新增 `monitor/tests/verify-packaged-e2e.test.mjs`（9 个单测：prelude 行解析、PNG 头、run 规格、浅/深主流程、版本/未变化/缺步/小图失败、缺文件、任务 SSE、轮询 0 事件失败、汇总与 CLI 退出码 0/1）；`npm test` 51/51
- [x] CI macOS job：打包 env 烟测后依次运行打包版 `VirtualDesktopMCP.app` 的 `main-light`（`prelude-e2e.js` light）、`main-dark`（`prelude-e2e.js` dark）、`task-light`（`prelude-task-e2e.js` light），输出 `docs/evidence/alpha27-macos/`；新增校验步骤写 `report.json` / `verify.log`；新增 artifact `macos-monitor-e2e`
- [x] `prelude-task-e2e.js` 目标文案改为平台中立（`E2E：启动探针，点击 Increment 并确认 Count: 1`）
- [x] 版本升至 `26.0.0-alpha.27`（Cargo.toml / Cargo.lock 7 处 / monitor/package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 本机验证：`npm test` 51/51、`npm run build` 通过、`node --check` 通过、`cargo check --workspace` 通过（版本 alpha.27）、PyYAML 解析工作流（修正步骤名中的未加引号冒号）
- [x] CI 实跑首轮全绿：run `53298758659`（commit `a07baf74d56cd50ca0436dd0064b0ba307cd16f7`），linux 1 分 7 秒 / windows 1 分 32 秒 / macos 3 分 20 秒（12:45:56→12:49:16Z，排队约 5 分钟；job `165059567883`，macos-26-arm64 20261215.0569.1，macOS 26.7.3 25G342）；release 构建 1 分 06 秒、工作区测试 56、监视台 51/51、打包 env 烟测 `ok:true`（`26.0.0-alpha.27`，packaged arm64）；`doctor` ok、macos/mcp/harness/http smoke 全部 PASS；**`packaged e2e: PASS 72/72 checks`**：`main-light` 25/25（桌面 `vdmcp-4099-0`、windows 1、实时截屏 480×352、shot_seq 4、5 控件、`invoke · 界面已变化`、重截到 `Count: 1`）、`main-dark` 26/26（`theme:dark`、`tab:activity`、桌面 `vdmcp-4321-0`、探针 pid 4327）、`task-light` 21/21（`task-1` 于 `vdmcp-4625-0`，6/6 用时 1270 ms —— launch 510 / windows 0 / scan 29 / find 11 / act 704 / expect 13 —— pid 4627 窗口 0x70，任务截屏 480×352，`sse_state: connected`、`sse_events: 9`、`reconcile_count: 1`，历史 `ok:true 6/6 今天`）；打包应用子进程继承 runner 的 Accessibility + Screen Recording 授权
- [x] 文档与证据：`_devdocs/alpha27-macos-monitor-e2e.md` §4/§5、`docs/evidence/alpha27-macos/README.md` 及 16 个证据文件、CHANGELOG、README EN/ZH、ARCHITECTURE、经验库

完成记录（2027-01-02，Alpha 27，版本 `26.0.0-alpha.27`）：零生产代码改动——打包版 `.app` 用与 Windows 相同的真实渲染层 prelude 走通主流程（浅色/深色）与任务台，新增校验脚本与单测。证据在 `docs/evidence/alpha27-macos/`。

观察（未修）：macOS 抽屉仍显示 Windows 风格文案（`exe 路径，如 C:\Windows\System32\notepad.e…`、`在当前私有桌面启动`、底部 `UIA 就绪`），仅观感问题；runner 屏幕把窗口钳到 1120×688。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书。


## v26.0 Alpha 28（macOS 界面文案去 Windows 化）

- [x] 设计文档 `_devdocs/alpha28-macos-copy.md`：范围（新增文案表 + 组件替换 + 打包版 macOS 实跑文案断言）、文案对照表、检查矩阵、风险（Windows 命令面板 `新建私有桌面` 不变以保 `prelude-palette-e2e.js`）
- [x] 新增 `monitor/src/copy.ts`：`PlatformCopy`（17 键）、`WINDOWS_COPY`（与原字面量逐字一致）/ `MACOS_COPY` / `OTHER_COPY`、`detectPlatform(nav)`、`hostPlatform()`、`platformCopy(platform)`（接受 `darwin`/`macos`、`win32`/`windows`，其余回退 other）
- [x] 接入组件：`Inspector.tsx`（启动占位符 / 启动按钮 / 无桌面按钮 / 页脚引擎状态）、`Dock.tsx`（扫描 title 与空控件文案）、`Sidebar.tsx`（aria-label、新建桌面 title/aria-label、空列表、隔离说明与 tooltip）、`TaskPanel.tsx`（计划占位符、任务开始日志、开始按钮 title）、`WindowStage.tsx`（不支持横幅、空舞台标题/正文/按钮、无窗口正文；`IS_MAC` 改由 `hostPlatform()` 推导）、`App.tsx`（状态日志、创建日志、命令面板标签）
- [x] macOS 文案：`桌面会话` / `新建桌面会话`、占位符 `程序路径，如 /usr/bin/say`、按钮 `在当前桌面会话启动`、引擎 `AX 就绪` / `AX 不可用`、`扫描控件（AX）`、`共享桌面会话，非安全沙箱`、任务计划示例含 `/usr/bin/say`、不支持横幅 `当前系统不支持桌面后端（支持 Windows 与 macOS）。`；Windows 文案逐字不变；其他平台中性文案
- [x] 新增 `monitor/tests/platform-copy.test.mjs`（4 个单测：detectPlatform、Windows 文案逐字不变、macOS 文案无 `私有桌面`/`UIA`/`exe 路径`/`C:\`/`.exe`/`主桌面`、三平台键集一致且非空 + env 字符串与未知平台回退）
- [x] 文案捕获：`prelude-e2e.js` 捕获实际渲染的 `launchPlaceholder`/`launchButton`/`engine`/`scanTitle`/`sideNote`/`sideNoteTitle` 到 `prelude.copy`；`prelude-task-e2e.js` 捕获 `planPlaceholder` 与 `startTitle`
- [x] `verify-packaged-e2e.mjs` 新增 `--macos-copy`：主流程 +7 项（`copy_fields`、`copy_no_windows_wording`、`copy_launch_placeholder_macos`、`copy_launch_button_macos`、`copy_engine_ax`、`copy_scan_title_ax`、`copy_side_note_shared`），任务 +2 项（`copy_plan_placeholder_macos`、`copy_task_start_title_session`）；报告回显 `copy`；不带参数时仍为 Alpha 27 的 72 项；`verify-packaged-e2e.test.mjs` +2 个单测（含 CLI `--macos-copy`），`VERSION` → alpha.28
- [x] CI macOS job：打包 E2E 输出目录改为 `docs/evidence/alpha28-macos/`，校验步骤加 `--macos-copy`（步骤名含冒号已加引号），artifact `macos-monitor-e2e` 指向新目录
- [x] 版本升至 `26.0.0-alpha.28`（Cargo.toml / Cargo.lock 7 处 / monitor/package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 本机验证：`npm test` 57/57、`npm run build` 通过、`cargo check --workspace` 通过、`node --check` 通过、PyYAML 解析工作流通过、`grep` 确认 Windows 措辞仅存于 `src/copy.ts`
- [x] CI 实跑首跑全绿：run `53301881390`（commit `0309773c1522e6cf92277dcb6c64b29891142e9a`），linux 49 秒（13:10:00→13:10:49Z）/ windows 1 分 47 秒（→13:11:47Z）/ macos 2 分 42 秒（13:10:01→13:12:43Z，job `165069347792`，macos-26-arm64，macOS 26.7.3 25G342，Electron 45.8.2）；release 构建 49.74 s、工作区测试 56、监视台 57/57（Linux/Windows 同样 Rust 56 + npm 57/57）、打包 env `ok: true`（26.0.0-alpha.28）、doctor / macos / mcp / harness / http smoke 全 PASS、**`packaged e2e: PASS 88/88 checks`**（main-light 32/32、main-dark 33/33、task-light 23/23）
- [x] 文档与证据：`docs/evidence/alpha28-macos/README.md` 及 16 个证据文件（含 SHA-256 表、清洗后的 `macos-ci.log`）、CHANGELOG、README EN/ZH、ARCHITECTURE、`_devdocs/alpha28-macos-copy.md` §4/§5、经验库

完成记录（2027-01-02，Alpha 28，版本 `26.0.0-alpha.28`）：打包版 macOS 监视台实际渲染的文案已全部平台化——从 `prelude.copy` 捕获：`程序路径，如 /usr/bin/say`、`在当前桌面会话启动`、`AX 就绪`、`扫描控件（AX）`、`共享桌面会话，非安全沙箱`（tooltip 说明共享桌面会话不做隔离且非沙箱）、任务计划示例 `/usr/bin/say`、任务开始 tooltip `…新建一个桌面会话…`；Windows 文案逐字未变（palette 仍能匹配 `新建私有桌面`）。16 项新文案断言全真，88/88 项打包版 E2E 首跑全绿。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书；runner 窗口仍钳制在 1120×688。


## v26.0 Alpha 29（监视台诊断包导出）

- [x] 设计文档 `_devdocs/alpha29-diagnostics-bundle.md`：范围（纯 Node 诊断核心 + 主进程日志环 / IPC + 渲染层入口 + 打包版 macOS E2E 校验）、诊断包五条目格式与脱敏/限额、检查矩阵（diag 25 项）、风险
- [x] 新增 `monitor/electron/diagnostics.cjs`（纯 Node）：`createLogRing`（2000 行 / 512 KiB，单行 ≤ 2000 字符，去 ANSI）、`sanitizeSnapshot`（256 KiB、字符串 ≤ 2000、数组/对象 ≤ 100、深度 ≤ 6、循环 `[circular]`、密钥键 → `[redacted]`、非对象/超限 `{ok:false,error}`）、`crc32`、`zipStore` / `parseStoreZip`（仅 stored、校验签名/CRC、UTF-8 名、固定 DOS 时间）、`bundleStamp`、`buildBundle`、`exportDiagnostics`（`vdmcp-diagnostics-<stamp>.zip`，冲突 `-2`/`-3`，临时文件 + rename）
- [x] `monitor/electron/main.cjs`：console 环形包装（stdout 原样）、日志环播种启动行、`diagnosticsEnv()`、IPC `vdmcp:diagnostics:export`（`isTrustedSender`，导出目录 `VDMCP_MONITOR_EXPORT_DIR` → smoke `<out dir>/exports` → `<userData>/exports`，构建前记 `diagnostics export requested`，完成后记 written / failed）
- [x] `preload.cjs` 冻结 `diagnostics.export(snapshot)`；`types.ts` `DiagnosticsExportReply` / `VdmcpBridge.diagnostics`；`api.ts` `exportDiagnostics()`；`App.tsx` `handleExportDiagnostics()`、palette 命令「导出诊断包」、`__VDMCP_SMOKE__().diagnostics`；`Sidebar.tsx` 页脚 `data-action="export-diagnostics"` 按钮；`CommandPalette.tsx` `Download` 图标
- [x] 新增 `monitor/scripts/prelude-diagnostics-e2e.js`（新建桌面 → 活动标签 → 点击导出 → 等 `snapshot().diagnostics` → 读活动日志 `logSeen`）；`monitor/scripts/verify-packaged-e2e.mjs` 新增 `diag` 运行类型（25 项：4 步 + `prelude_log_seen` / `prelude_path` / `diag_export_dir` / `diag_zip_exists` / `diag_zip_valid` / `diag_entries` / `diag_manifest` / `diag_env` / `diag_env_platform_macos` / `diag_snapshot` / `diag_history` / `diag_main_log` / `diag_no_secrets`），报告回显 `diag {path, bytes, entries}`
- [x] 单测：新增 `monitor/tests/diagnostics.test.mjs`（9 项）；`verify-packaged-e2e.test.mjs` +3 项 diag 用例（有效包含 `--macos-copy` 与不带参数；缺包/坏包/位置错/快照不符/缺导出步骤；未脱敏密钥）；监视台 `npm test` 69/69
- [x] CI macOS job：输出目录 → `docs/evidence/alpha29-macos/`；新增 `run_smoke diag-light prelude-diagnostics-e2e.js light`；verify 增加 `--run "diag-light:diag:light:$OUT_DIR/diag-light"`；artifact 路径更新；YAML 校验通过
- [x] 版本升至 `26.0.0-alpha.29`（Cargo.toml / Cargo.lock 7 处 / monitor/package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs）
- [x] 本机验证：`npm test` 69/69、`npm run build` 通过、`cargo check --workspace` 通过（26.0.0-alpha.29）、`node --check` 通过、PyYAML 解析工作流通过
- [x] CI 实跑：首跑 run `53303329078`（commit `5a53c66`）linux/windows 绿、macOS 112/113 仅 `diag_main_log` 失败 → 修复 commit `4e6aba0`（日志环播种启动行并在 IPC 中记录导出请求/结果）→ run `53303798695` 三 job 全绿：linux 53 秒（13:27:33→13:28:26Z）、windows 1 分 55 秒（→13:29:27Z）、macos 3 分 08 秒（13:32:33→13:35:41Z，job `165075358354`），release 1 m 00 s、工作区测试 56、监视台 69/69、打包 env `ok: true`（26.0.0-alpha.29）、doctor / macos / mcp / harness / http smoke 全 PASS、**`packaged e2e: PASS 113/113`**（main-light 32/32、main-dark 33/33、task-light 23/23、diag-light 25/25）
- [x] 文档与证据：`docs/evidence/alpha29-macos/`（20 文件：README 含 ZIP 条目表与 SHA-256 表、report.json、verify.log、四次运行产物、`exports/vdmcp-diagnostics-20270102-133527-531.zip` 3653 B、packaged-env.*、清洗后的 macos-ci.log）、CHANGELOG、README EN/ZH、ARCHITECTURE（新增 Alpha 29 节并从 Next layers 移除 diagnostics bundle）、`_devdocs/alpha29-diagnostics-bundle.md` §5、经验库 `EXP-20270102-008`

完成记录（2027-01-02，Alpha 29，版本 `26.0.0-alpha.29`）：监视台新增一键「导出诊断包」，生成存储型 ZIP（`manifest.json` / `env.json` / `snapshot.json` / `task-history.json` / `main.log`）到导出目录；打包版 macOS runner 真实 DOM 驱动导出，校验 25/25 项，整体 113/113 项；ZIP 3653 B 经 Python `zipfile` 复核可读（CRC 全通过）。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书；`main.log` 为导出时快照（含启动行与导出请求，written 行进入下一个包）；ZIP 不压缩。


## v26.0 Alpha 30（历史任务重跑）

- [x] 设计文档 `_devdocs/alpha30-history-rerun.md`：范围（历史条目持久化运行计划 + 历史行「重跑」按钮 + 打包版 macOS E2E 校验）、`sanitizePlan` 限额、25 项检查矩阵、风险
- [x] `monitor/electron/task-history.cjs`：`sanitizePlan`（非空数组 ≤ 256 步、每步普通对象可序列化、紧凑 JSON ≤ 16384 字节、JSON 往返克隆、`op` 非空 ≤ 64 字符，否则 `null`）；`sanitizeEntry` 带 `plan`；去重时保留或回填 `plan`；JSON 导出含完整 `plan`；`CSV_COLUMNS` 末尾新增 `plan_steps`；导出 `MAX_PLAN_STEPS`/`MAX_PLAN_BYTES`/`sanitizePlan`
- [x] `monitor/src/types.ts`：`TaskHistoryEntry.plan?`、`TaskHistoryEntryInput.plan?`
- [x] `monitor/src/components/TaskPanel.tsx`：`runPlansRef` 在 `vd_task_run` 前记录 `task_id → steps`（提交失败删除、取消关闭时带入取消记录）；历史记录 effect 附带 `plan`；`handleRerun(entry)`（忙 / 达并发上限 / 无计划拦截；回填 goal + 2 空格缩进计划 JSON；`vd_task_start {goal}` → `vd_task_run {task_id, plan, wait:false}`；选中新任务、同步任务列表与 `prevRunning`、`settledRunsRef`；`last_rerun {from_id, from_task_id, task_id, goal, steps}`；日志 `已从历史记录重跑为任务 <id>（N 步，原任务 <old>）`；refresh + onTasksChanged）；历史行「重跑」按钮 `data-action="task-history-rerun"`（`!hasPlan || busy || atCap` 时禁用，title 区分有无计划）；`TaskSnapshot` 新增 `last_rerun` 与每行 `has_plan` / `plan_steps`；`handleStart` 清空 `last_rerun`
- [x] `monitor/src/styles/app.css`：`.task-history-row` 三列栅格 `minmax(0, 1fr) auto auto` + `.task-history-rerun` 22 px 细线按钮；头部 toggle 与动作组不折词、动作组整体右对齐换行
- [x] 新增 `monitor/scripts/prelude-rerun-e2e.js`：任务标签 → 开始 → 运行 6 步探针计划 → 等历史行带计划 → 点击重跑 → 等新任务 6/6 与第二条带计划的历史行 → 回读输入区目标 / 计划 JSON / `last_rerun` → 滚动到历史面板
- [x] `monitor/scripts/verify-packaged-e2e.mjs` 新增运行类型 `rerun`（25 项：8 个步骤标记 + `rerun_first_task`/`rerun_task_changed`/`rerun_last_run_ok`/`rerun_desktop`/`rerun_goal_restored`/`rerun_plan_restored`/`rerun_last_rerun`/`rerun_history_count`/`rerun_history_has_plan`），报告回显 `last_rerun` 与 `history_count`
- [x] 单测：`task-history.test.mjs` +3（净化/持久化/上限、去重保留与回填、导出含计划且 CSV 有 `plan_steps` 列），`task-history.test.mjs` 共 15/15；`verify-packaged-e2e.test.mjs` +2（有效重跑含 `--macos-copy` 25/25、失败场景：同 task_id、未回填目标/计划、运行失败、缺步骤、无计划历史）；监视台 `npm test` **74/74**
- [x] CI macOS job：输出目录 `docs/evidence/alpha30-macos/`；新增 `run_smoke rerun-light prelude-rerun-e2e.js light`；verify 增加 `--run "rerun-light:rerun:light:$OUT_DIR/rerun-light"`；YAML 校验通过
- [x] 版本升至 `26.0.0-alpha.30`（Cargo.toml / Cargo.lock 7 处 / monitor/package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs / verify-packaged-e2e.test.mjs）
- [x] 本机验证：`npm test` 74/74、`npm run build` 通过（JS 301.82 kB / gzip 93.80 kB、CSS 36.09 kB）、`cargo check --workspace` 通过（26.0.0-alpha.30）、`node --check` 通过、PyYAML 解析工作流通过
- [x] CI 实跑：首跑 run `53308574656`（feat commit `b4b8b3f`）三 job 首跑全绿、138/138，但截图显示窄列下「历史记录」「导出 JSON」被折成两行 → CSS 修复 commit `4528888` → run `53309693433` 三 job 全绿：linux 56 秒（14:20:25→14:21:21Z）、windows 1 分 46 秒（→14:22:11Z）、macos 2 分 19 秒（14:25:27→14:27:46Z，job `165093823640`，macos-26-arm64、macOS 26.7.3 25G342、Electron 45.8.2）；release 构建 35.21 s、工作区测试 56、监视台 74/74（三平台）、打包 env `ok: true`（`26.0.0-alpha.30`）、doctor / macos / mcp / harness / http smoke 全 PASS、**`packaged e2e: PASS 138/138`**（main-light 32/32、main-dark 33/33、task-light 23/23、diag-light 25/25、rerun-light 25/25）
- [x] 文档与证据：`docs/evidence/alpha30-macos/`（25 文件：README 含 SHA-256 表、`report.json`、`verify.log`、五组运行产物、`rerun-light.history.json`、`task-light.history.json`、`exports/vdmcp-diagnostics-20270102-142727-814.zip` 3653 B、`packaged-env.*`、清洗后的 `macos-ci.log`）、CHANGELOG、README EN/ZH、ARCHITECTURE（新增 Alpha 30 节，Next layers 改为「历史任务从某一步继续」）、`_devdocs/alpha30-history-rerun.md` §4/§5、经验库 `EXP-20270102-009`

完成记录（2027-01-02，Alpha 30，版本 `26.0.0-alpha.30`）：监视台历史记录现在随每条运行保存净化后的计划；历史行「重跑」按钮一键用同一目标、同一份计划在新桌面会话新建任务并立即运行，输入区回填目标与计划 JSON，快照记录 `last_rerun`。打包版 macOS runner 实跑 `rerun-light` 25/25（`task-1` on `vdmcp-4089-0` 6/6 974 ms → `task-2` on `vdmcp-4122-0` 6/6 1075 ms，历史 2 条各带 6 步计划，`goalRestored`/`planRestored` 为真），整体 138/138。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书；计划只对渲染层提交的运行入历史（原始 harness HTTP 发起的运行与旧记录保留禁用态「重跑」按钮）；重跑从第 1 步按原计划重新开始，不支持从某一步继续或先编辑步骤。


## v26.0 Alpha 31（历史任务按步续跑）

- [x] 设计文档 `_devdocs/alpha31-history-resume.md`：范围（历史计划展开 + 每步「从此步」+ 原任务续跑 + 打包版 macOS E2E 校验）、检查矩阵（resume 30 项）、风险
- [x] 新增 `monitor/src/planSummary.ts`：`describeStep`（按 op 固定字段顺序的步骤标签 + 未知 op 的 `k=v` 回退 + 畸形步骤返回空串）、`resumeSlice`（全校验保存的计划并切出后缀，返回 `{steps, from: 1-based, total}` 或 null）、`liveTaskForEntry`（同 `task_id` + 同 `desktop` 且 `state === "open"`、非运行中）
- [x] `monitor/src/components/TaskPanel.tsx`：`openPlanId`、`lastResume`、`resumeOffsetsRef`；带计划的历史行「计划 N 步」开关（`data-action="task-history-steps"`，`aria-expanded`）→ `<ol class="task-history-plan">` 步骤行（`data-step-index`/`data-step-op`/标签/「从此步」按钮 `data-action="task-history-resume"`，无 live task / 运行中 / 忙 / 达并发上限时禁用并提示用重跑）；`handleResume` 校验后在原任务上 `vd_task_run {task_id, plan: slice.steps, wait:false}`，回填目标与完整计划，`runPlansRef` 保留完整计划，记录 `last_resume` 与日志；`settleFinished` 应用 cursor 偏移；`handleStart`/`handleRun`/`handleRerun` 清 `last_resume`；`EMPTY_SNAPSHOT` 与快照加 `last_resume`
- [x] `monitor/src/styles/app.css`：`.task-history-plan-toggle`（row 3）、`.task-history-error` 移到 row 4、`.task-history-plan`（row 5 虚线顶边）、`.task-history-step`（序号 · 等宽标签省略 · 按钮）、`.task-history-resume`（20 px 细线按钮，含 hover / disabled / focus-visible）
- [x] 新增 `monitor/scripts/prelude-resume-e2e.js`：任务标签 → 目标 `E2E：历史续跑：从第 6 步继续探针计划` + 7 步计划（launch / windows / scan / find Increment / act invoke / expect Count: 1 / scan）→ 开始 → 运行 7/7 → 等历史行带计划 → 点开计划 → 7 行 + 7 个可用按钮 → 点第 6 步从此步 → 等原任务 2/2 → 等第二条历史 → 回读目标/计划/`last_resume`/任务数 → 滚动到历史面板
- [x] `monitor/scripts/verify-packaged-e2e.mjs` 新增运行类型 `resume`（30 项：8 公共 + 10 步骤标记 + 12 项 resume 检查），`parseRunSpec` 接受 `resume`，报告回显 `last_resume` 与 `tasks_len`
- [x] 单测：新增 `monitor/tests/resume-plan.test.mjs`（5 项）；`verify-packaged-e2e.test.mjs` +2 项 resume 用例（有效 30/30 含 `--macos-copy`；失败场景：新任务、桌面不符、后缀失败、目标/计划未恢复、缺步骤行、按钮禁用、标签错、`last_resume` 错、多任务、缺第二条历史、后缀计划）；`VERSION` → alpha.31；监视台 `npm test` **81/81**
- [x] CI macOS job：输出目录 `docs/evidence/alpha31-macos/`；新增 `run_smoke resume-light prelude-resume-e2e.js light`；verify 增加 `--run "resume-light:resume:light:$OUT_DIR/resume-light"`；步骤名更新；YAML 校验通过
- [x] 版本升至 `26.0.0-alpha.31`（Cargo.toml / Cargo.lock 7 处 / monitor/package.json / package-lock 2 处 / mcp-client.cjs / harness-http.cjs / verify-packaged-e2e.test.mjs）
- [x] 本机验证：`npm test` 81/81、`npm run build` 通过（2239 模块，JS 306.33 kB / gzip 95.08 kB、CSS 37.62 kB）、`cargo check --workspace` 通过（26.0.0-alpha.31）、`node --check` 通过、PyYAML 解析工作流通过
- [x] CI 实跑：首跑 run `53312679476`（feat commit `dafffe8`）linux / windows 绿、macOS 仅 `resume-light` 超时（E2E 第 7 步又点了一次 Increment，首轮后计数为 2，续跑后缀的 `expect Count: 1` 失败）→ 修复 commit `67fbb60`（第 7 步改为只读 `scan`，仅测试）→ run `53313315734`：linux 1 分 03 秒（14:51:52→14:52:55Z）、windows 1 分 38 秒（→14:53:30Z）绿；macOS 首轮排队 15 分 02 秒无 runner 被取消（job `165105168715`）→ `rerun-failed-jobs` → job `165110751668` 绿（15:07:17→15:10:47Z，3 分 30 秒，macos-26-arm64、macOS 26.7.3 25G342、镜像 `20261215.0569.1`、Electron 45.8.2）；release 构建 56.00 s、工作区测试 56、监视台 81/81（三平台）、打包 env `ok: true`（`26.0.0-alpha.31`）、doctor / macos / mcp / harness / http smoke 全 PASS、**`packaged e2e: PASS 168/168`**（main-light 32/32、main-dark 33/33、task-light 23/23、diag-light 25/25、rerun-light 25/25、resume-light 30/30）
- [x] 文档与证据：`docs/evidence/alpha31-macos/`（28 文件：README 含运行表 + SHA-256 表、`report.json`、`verify.log`、六组运行产物、`resume-light.history.json`、`rerun-light.history.json`、`task-light.history.json`、`exports/vdmcp-diagnostics-20270102-151013-424.zip` 3653 B、`packaged-env.*`、清洗后的 `macos-ci.log`）、CHANGELOG、README EN/ZH、ARCHITECTURE（新增 Alpha 31 节，Next layers 移除 per-step resume）、`_devdocs/alpha31-history-resume.md` §4/§5、经验库 `EXP-20270102-010`

完成记录（2027-01-02，Alpha 31，版本 `26.0.0-alpha.31`）：监视台带计划的历史行可展开「计划 N 步」，每一步有「从此步」按钮，在原任务（同 task_id / 同桌面会话，保留窗口中计数状态）上只跑剩余后缀；回填目标与完整计划，续跑写入的历史仍带完整计划；`last_resume` 记录来源条目、起始步骤、后缀步数与总步数。打包版 macOS runner 实跑 `resume-light` 30/30（`task-1` on `vdmcp-4836-0` 7/7 1782 ms → 第 6 步从此步 → 同任务 2/2 24 ms，历史 2 条各带 7 步计划，`cursor: 7`、`step_count: 9`、`tasks_len: 1`），整体 168/168。

局限：仍未在个人 Apple 硬件上运行；无 DMG、Developer ID 签名与公证；Windows Authenticode 仍阻塞于受信任证书；按步续跑限定在当前 harness 会话内（原任务须仍 open 且空闲，否则「从此步」禁用，回退到「重跑」）；计划列表是只读查看器，续跑前不能编辑步骤。
