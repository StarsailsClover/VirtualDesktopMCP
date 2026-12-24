# Alpha 16 — 任务历史持久化（关闭 / 重启监视台后仍可回看完成与失败的任务）

- 日期：2026-12-24
- 版本：`26.0.0-alpha.16`（分支 `v26.0`）
- 范围：主进程 JSON 历史存储 `monitor/electron/task-history.cjs`、冻结 preload 桥 `window.vdmcp.history`、任务台「历史记录」区（可折叠 / 清空 / 与文本与状态筛选叠加）、结束运行的自动记录、跨进程（真实重启）E2E。
- 相关提交：`8c45d9a`（代码 + 单测 + Linux 预置库验证证据）；Windows 真机证据与文档在其后一个提交。

## 1. 目标与取舍

Alpha 15 之后任务台已有并行任务、后台运行、进度条、失败步标记、文本 / 状态筛选、运行时并发上限，但任务本体由 `vdmcp-harness` 保存在内存里：**关闭监视台 → Harness 子进程随之退出 → 所有已完成 / 失败的任务和失败步都消失**。

Alpha 16 把「结束的运行」持久化到磁盘：

- **存在监视台主进程，而不是 Harness**：Harness 的 `vd_task_status {}` 语义保持「本次会话的活任务」，不因历史越积越多而增长；HTTP 模式的 MCP 客户端也不受 UI 历史影响。历史是监视台本地的阅读记录。
- 记录粒度是**一次运行**（`last_run` 或一次取消关闭），而不是任务对象：同一任务先后跑两次计划会留下两条记录，分别带各自的 `完成 x/y` / `失败 · 第 N 步 op`。
- 只存小 JSON（默认上限 50 条），不引入数据库依赖。

## 2. 主进程存储 `monitor/electron/task-history.cjs`

- 文件：`<userData>/task-history.json`，形状 `{ "version": 1, "entries": [...] }`，最新在前。
  - 环境变量 `VDMCP_MONITOR_HISTORY_FILE` 优先（两阶段 E2E 让多个进程共享同一个库；也可供用户自定义位置）。
  - **smoke 模式**（设置了 `VDMCP_MONITOR_SMOKE_OUT`）默认写到 `<截图路径去掉 .png>.history.json`，因此布局冒烟 / 旧 prelude 永远不会污染真实用户历史。
- 写入：`saveHistory` 先写同目录临时文件 `${file}.${pid}.tmp` 再 `rename` 覆盖，避免半截文件。
- 单条记录字段（全部白名单清洗）：
  `{ id, task_id, goal, desktop, ok, cancelled, executed, total, ms, failed_step, recorded_at }`
  - `id`：`crypto.randomUUID()`（来自磁盘且合法的 id 会保留）；`task_id` 去首尾空白后截 80；`goal` 1–200；`desktop` 120；`executed/total/ms` 为非负整数；`recorded_at` 为毫秒时间戳。
  - `failed_step`：仅当 `ok === false && cancelled === false` 时保留 `{index, op}`；完成或取消的运行强制为 `null`。
  - 无效记录（非对象、缺 `task_id` 等）返回 `{ok:false, error:"历史记录格式无效"}`，不落盘。
- 去重签名 `entryKey`：`desktop|task_id|ms|executed|total|ok|cancelled|failed_step(index:op)`。
  - 同一运行被轮询 / 刷新 / 重载反复看到 → `added:false`，只刷新 `goal`（支持结束后改名）与 `desktop`，保留原 `id` 与 `recorded_at`。
  - 不同运行（`ms` 不同）或新 Harness 会话（`desktop` 名内嵌 harness pid，`vdmcp-<pid>-<n>`，不会撞 key）→ 新记录。任务 ID 每次 Harness 启动都从 `task-1` 重新编号，所以签名里必须包含 `desktop`。
- 上限 `MAX_ENTRIES = 50`，超出裁掉最旧；文件缺失 / 损坏 / 非 JSON 一律读成空数组，下一次记录会重建文件。
- `clearHistory` 删除整个存储文件；文件不存在视为已清空（幂等）。

## 3. IPC 与冻结 preload 桥

- `main.cjs` 新增三个 `ipcMain.handle`：`vdmcp:history:list|record|clear`，全部先做 `isTrustedSender(event)` 校验（非 `file://…/dist/index.html` 或开发 URL 的调用直接拒绝），只转发清洗后的数据。
- `preload.cjs` 暴露 `window.vdmcp.history = Object.freeze({ list(), record(entry), clear() })`；`bridge` 仍整体 `Object.freeze`，渲染进程依旧 `contextIsolation` + `sandbox`，没有 `nodeIntegration`，拿不到 `fs`。
- `types.ts`：新增 `TaskHistoryEntry`、`TaskHistoryEntryInput`、`TaskHistoryReply`，`VdmcpBridge.history?`。

## 4. 任务台 UI（Sails 风格，纯文字 + hairline）

- 位置：紧接活动任务列表下方（活动任务区域之后），标题行 `.task-history-head`：
  - 左侧折叠按钮 `data-action="task-history-toggle"`：`ChevronDown/Right`（Lucide 13px）+「历史记录」+ 数字（`.task-history-count.num`）。
  - 右侧「清空」`data-action="task-history-clear"`（纯文字，hover 仅加下划线，不引入红色大按钮）。
- 列表 `.task-history-list`（`role="list"`），每行 `.task-history-row`（只读，不可选中）：
  1. `.task-history-goal`：任务目标，空则「未命名任务」；
  2. `.task-history-meta.num`：`task-2 · vdmcp-40552-0 · 12-24 16:05`（ID · 私有桌面 · 本地时间 `MM-DD HH:mm`）；
  3. `.task-history-state`：`完成 x/y` / `失败 · 第 N 步 op`（`.is-failed`，danger 色）/ `已取消 x/y`（`.is-muted`）。
- 与筛选叠加（同一 `stateFilter` / `filter` / `onlyRunning`）：
  - 文本过滤匹配 `goal + task_id + desktop`；
  - 已完成 → 只留 `ok`；失败 → 只留非 `ok`（含已取消，与活动任务的 `taskStateBucket` 一致）；运行中 / 未运行 / 只看运行中 → 历史为空；空结果 `.task-history-empty`「没有匹配的历史记录」。
  - 过滤行在 `tasks.length > 0 || past.length > 0` 时都渲染，所以**重启后没有任何活动任务也能按状态 / 文本过滤历史**；`没有匹配的任务` 空态只在确实存在活动任务时才显示（修复了首版在纯历史画面误显示该空态的问题）。
- 自动记录（无需用户操作）：
  - `useEffect([tasks])`：任何非运行中、带非取消 `last_run` 的任务 → 组装输入 → `window.vdmcp.history.record(input)`；同运行的 RPC 用 `recordedKeys` ref 去重，重复轮询不发请求；主进程再做一次签名去重。
  - `handleClose`：关闭正在运行的任务（`cancelled_run:true`）时补记一条 `{ok:false, cancelled:true, executed, total}`，因为它立刻离开活动列表。
- 清空：`clearPast()` 调用 `history.clear()` → 成功则 `setPast([])` 并写活动日志「已清空任务历史记录」；失败在 `.task-error` 报错。
- `TaskSnapshot` 新增 `history_count`、`history_open`、`history`（过滤后的可见行：`id / task_id / goal / desktop / ok / cancelled / executed / total / state / failed_step / recorded_at`），供 E2E 断言。
- 既有 `.task-history`（单任务步骤历史）类名保持不变，新样式统一用 `.task-history-panel / -head / -toggle / -clear / -list / -empty / -row / -goal / -meta / -state`，不复用旧类。

## 5. 测试

### 5.1 单元（Linux 与 Windows 均跑）

- 新增 `monitor/tests/task-history.test.mjs`（`node:test`，6 个用例）：
  1. 缺失库读出空数组、`clearHistory` 幂等；
  2. 最新在前、自动生成 id、字段清洗、`ok` 运行丢弃 `failed_step`、磁盘文件 `{version:1, entries}`；
  3. 同一运行重复记录去重，保留原 id 与 `recorded_at`，改名只刷新 `goal`；
  4. 同一任务的新运行（`ms` 不同）与新 Harness 会话（`desktop` 不同）各成一条；
  5. 取消的运行无 `failed_step`；`null / undefined / 42 / "task-1" / [] / 缺 id / 空白 id` 全部拒绝且不改库；
  6. 记录到 `MAX_ENTRIES + 5` 条后只保留 50 条（最新在前），写坏文件后读出空数组并可重新记录。
- `npm test`：**23/23**（原 17 + 新 6）。
- `cargo test --workspace`（VM）：core 7、harness 8 单元 + 11 集成、vdmcp-http 7、vdmcp-mcp 10、vdmcp-uia stub 6，全绿；release 二进制 `vdmcp-harness --version` / `vdmcp-mcp --version` 均为 `26.0.0-alpha.16`。

### 5.2 两阶段（实际是四个独立进程）真实 DOM E2E `monitor/scripts/prelude-task-history-e2e.js`

所有进程共享同一个 `VDMCP_MONITOR_HISTORY_FILE`，每个进程都是新的 Electron + 新的 Harness（活动任务从 0 开始）：

| 阶段（`--mode`） | 做了什么 | 关键断言 |
|---|---|---|
| `record` | 任务 A 跑 `launch + sleep 700 + scan`；任务 B 跑 `launch + expect`（不存在的文本） | A 完成 → 历史 1 条「历史 A：通过的计划 / 完成 3/3」；B 失败 → 历史 2 条，最新在前：B「失败 · 第 2 步 expect」、A「完成 3/3」；各等 0.7–0.9 s 再点「刷新状态」后仍为 2（无重复）；磁盘库 2 条，B 带 `failed_step {index:1, op:"expect"}`、A 无 |
| `verify`（浅色）/ `verify-dark`（深色） | 新进程，未创建任何任务 | 活动任务行 0；从磁盘恢复 2 条且文本与顺序一致；状态=失败 → 仅 B；状态=已完成 → 仅 A；状态=全部 + 文本「历史 A」→ 仅 A；清空文本 → 2 条；折叠 → 列表消失 → 再展开 2 条（只读，不改库） |
| `clear` | 新进程，确认 2 条仍在 → 点「清空」 | 快照历史数 0、无 `.task-history-panel`、`history.list()` 返回空；进程退出后**存储文件已从磁盘删除** |

### 5.3 跨平台结果

| 项 | VM Linux | Windows 11 真机 |
|---|---|---|
| 单测 | `npm test` 23/23；`cargo test --workspace` 全绿 | `npm test` 23/23 |
| 开发版进程链 | `linux-history-verify.*`（`xvfb-run node scripts/smoke.mjs`）`ok:true` | `state-history-record.*` → `state-history-verify.*`（浅色）→ `state-history-verify-dark.*`（深色）→ `state-history-clear.*`，4 个独立进程全部 exit 0 / `ok:true`，清空后文件不存在 |
| 打包版 | `packaged-linux-history-verify.*`（`linux-unpacked/virtualdesktopmcp`）`ok:true` | `packaged-history-record.*` → `packaged-history-verify.*` → `packaged-history-clear.*` `ok:true`，清空后文件不存在 |
| 静默安装版 | — | `setup.exe /S /D=…` → `installed-history-verify.*` `ok:true` → 卸载 exit 0、目录移除、无残留进程 |
| 环境探测 | 打包版渲染页标题栏显示 `26.0.0-alpha.16` | `packaged-win-env.*`：`appVersion 26.0.0-alpha.16`、`electron 45.8.2`、`packaged:true`、`serverPath` / `harnessPath` 指向 `win-unpacked\resources\bin` |
| 回归 | — | 9 个旧 prelude（`prelude-e2e` 起至 Alpha 15 的 `prelude-state-cap-e2e`，环境 `VDMCP_HARNESS_MAX_RUNNING=1/2` 按需）全部一次通过，`regression-summary.json` |

说明：Linux 上桌面目标程序 `vdmcp-target.exe` 是 Windows 专用，所以 Linux 侧**录制阶段**由预置的两条历史记录代替（`/tmp/a16-history.json` 与副本，格式与真实录制一致），用于在 Linux 真实 Electron 里验证 preload → IPC → 主进程存储 → 渲染器恢复 / 筛选 / 折叠全链路；「真实运行 → 自动记录 → 跨进程回看 → 清空删文件」在 Windows 真机完成。

## 6. 打包

- Windows：`VirtualDesktopMCP-26.0.0-alpha.16-win-x64-setup.exe` **122,566,482 B**；`win-unpacked` **79 文件 / 378,675,479 B**（内置 `vdmcp-harness.exe` 804,864 B、`vdmcp-mcp.exe` 2,260,480 B）。打包仍用 `npx electron-builder --win --config.electronDist=node_modules/electron/dist` 复用已安装的 Electron 45.8.2；安装包未签名。
- Linux：`VirtualDesktopMCP-26.0.0-alpha.16-linux-x86_64.AppImage` **127,331,303 B**；`linux-unpacked` **74 文件 / `du -sb` 291,140,529 B**（文件大小和 291,124,145 B；内置 `vdmcp-harness` 824,008 B、`vdmcp-mcp` 2,187,800 B）。

## 7. 兼容性 / 不变项

- `vdmcp-mcp` 13 工具、`vdmcp-harness` 9 工具全部不变；无 Rust 行为改动（仅版本号随 workspace 升到 alpha.16 并重编二进制）。
- 历史存储只在主进程，渲染进程权限不变（`contextIsolation`、`sandbox`、无 `nodeIntegration`、严格 CSP）；IPC 只接受受信任页面来源；所有进入存储的字段经过白名单清洗，不存 HTML、不存任意对象。
- 真实用户历史路径 `<userData>/task-history.json` 不会被 smoke 运行触碰（smoke 默认按截图路径隔离存储）；旧 prelude 的 DOM 钩子与断言全部保留，9 个回归 prelude 实测通过。
- 设计约束沿用：中文回复；强调色只服务选中 / 聚焦 / 进度；失败步文字用既有 danger 色；不新增卡片 / 胶囊 / 徽章 / 彩点。

## 8. 下一步（Alpha 17+ 候选）

- SSE 流式 / 服务端主动消息；代码签名与 macOS 验证。
- Harness host 桌面自定义命名 / 复用。
- 历史记录里保留失败步的 `error` 文本（需要在 `last_run` 之外补字段或记录时抓取单任务详情），以及按日期分组 / 导出。