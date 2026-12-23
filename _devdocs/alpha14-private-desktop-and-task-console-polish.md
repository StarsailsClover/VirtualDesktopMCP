# Alpha 14 — Harness 私有桌面自托管（`lpDesktop` + 控制面继承）+ 任务台打磨

> 版本：`26.0.0-alpha.14` ・ 日期：2026-12-23 ・ 许可证：AGPLNC-3.0

Alpha 13 之后 Harness 已能并行跑多个任务，但 `vdmcp-harness.exe` 进程自己仍跑在用户当前桌面上（它拉起的 `vdmcp-mcp` 子进程与可能的控制台窗口会短暂出现在用户桌面），任务台也缺少重命名、过滤、失败行内提示与并发上限。Alpha 14 同时解决两件事：

1. **Windows 上 Harness 自托管到私有桌面并回连控制面**（新 `crates/vdmcp-harness/src/host.rs`）。
2. **任务台打磨**：`vd_task_rename`、过滤 + 只看运行中、列表行直接标出失败步、`max_running` 并发上限、后台节流修复、烟测稳定性。

## 1. Harness 私有桌面自托管（Windows only；Linux 为 no-op）

### 1.1 生命周期

```text
调用方（monitor stdio / CLI / HTTP 客户端）
   │  spawn vdmcp-harness.exe（原 PID = supervisor）
   ▼
supervisor（留在原桌面，只做宿主）
   ├─ vdmcp_core::Desktop::create("vdmcp-harness-<supervisor pid>")   → WinSta0\vdmcp-harness-<pid>
   ├─ 把 stdin/stdout/stderr 三个 handle 标为 inheritable（SetHandleInformation）
   ├─ 设置环境变量 VDMCP_HARNESS_HOSTED=<desktop 名>
   ├─ CreateProcessW(同一 exe，原参数, lpDesktop="WinSta0\vdmcp-harness-<pid>",
   │                 STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW, SW_HIDE,
   │                 bInheritHandles=TRUE, CREATE_NO_WINDOW)
   ├─ CreateJobObjectW + JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE + AssignProcessToJobObject(child)
   └─ WaitForSingleObject(child) → 透传退出码；关闭 job / 进程句柄 / 桌面
```

- **回连控制面**：hosted 子进程直接继承 supervisor 的 stdio 句柄，所以 stdio MCP 客户端、监视台的 `McpStdioClient`、HTTP 模式的 stderr 启动行都照常工作；反过来，supervisor 死亡时 kill-on-close job 连带结束子进程及其已派生的所有进程（实测 `Stop-Process -Force` supervisor 后 harness 子进程与桌面均消失）。
- **子进程继承私有桌面**：`vd_task_start` 时懒启动的 `vdmcp-mcp` 子进程、其控制台窗口、以及任何没显式传 `lpDesktop` 的进程都继承 `vdmcp-harness-<pid>` 桌面，不会出现在用户桌面上；`vdmcp-mcp` 的 `vd_open` 仍在 `WinSta0` 里创建任务私有桌面（`vdmcp-<childpid>-<n>`），任务行为不变。
- **子进程自检**：hosted 子进程启动后用 `GetThreadDesktop(GetCurrentThreadId)` + `GetUserObjectInformationW(UOI_NAME)` 读回当前桌面名，若是 `vdmcp-harness-*` 则向 stderr 打印 `vdmcp-harness <ver> — running on private desktop WinSta0\<name>`（在 HTTP 启动行之前）。stdio 模式下 stdout 保持干净，只有 MCP 报文。
- **开关**：`--no-private-desktop` 或环境变量 `VDMCP_HARNESS_NO_DESKTOP=1` 跳过自托管；若 `CreateDesktopW`/`CreateProcessW` 失败则打印一行警告并退回当前桌面继续服务（不阻塞）。`--version` / `--help` 不触发自托管。非 Windows 平台 `host.rs` 为 no-op（不打印 hosted 行、不创建子进程）。
- 依赖：`vdmcp-harness` 在 `cfg(windows)` 下新增 `vdmcp-core` 与 `windows` crate 特性（Foundation / Security / Console / JobObjects / StationsAndDesktops / Threading / WindowsAndMessaging）。
- `vdmcp-harness --help` 新增 `--max-running <N>`、`--no-private-desktop`、`VDMCP_HARNESS_MAX_RUNNING`、`VDMCP_HARNESS_NO_DESKTOP`。

### 1.2 实测（Windows 11 真机）

- release 版 `vdmcp-harness.exe --http 127.0.0.1:7352 --server …vdmcp-mcp.exe` 启动后 stderr：
  `vdmcp-harness 26.0.0-alpha.14 — running on private desktop WinSta0\vdmcp-harness-32444`
  `vdmcp-harness 26.0.0-alpha.14 — Streamable HTTP listening on http://127.0.0.1:7352/mcp …`
- `EnumDesktopsW(WinSta0)` 枚举到 `vdmcp-harness-32444`；进程表里两个 `vdmcp-harness.exe`：supervisor 32444 与 child 13252（ParentProcessId=32444）。打包版（34732→11156）与静默安装版（41856→36120）同样。
- 杀掉 supervisor 后子进程与桌面立即消失；`--no-private-desktop --max-running 3` 探针：单一进程、无 hosted 行、`vd_task_status {}` 返回 `max_running: 3`。

## 2. 任务台打磨（monitor）

### 2.1 界面（`monitor/src/components/TaskPanel.tsx` + `app.css`）

- **过滤**：任务列表上方一行：`#vdmcp-task-filter` 文本过滤（大小写不敏感匹配 goal / task_id / desktop）+ 纯文字开关「只看运行中」（`data-action="task-filter-running"`、`aria-pressed`、开启时 accent 文字 + accent-soft 背景）；无匹配时显示 `.task-filter-empty`「没有匹配的任务」。过滤只影响列表显示，不改选中任务。
- **行内重命名**：每行 `.task-item-wrap` 右侧有铅笔 `Pencil` 图标按钮（`data-action="task-rename"`，默认 `opacity:0`，hover / 选中 / 键盘聚焦时显示）。点击后该行变为 `data-action="task-rename-input"` 输入框 + 保存 (`task-rename-save`) / 取消 (`task-rename-cancel`)；Enter 保存、Esc 取消；空名在本地拒绝并提示「任务名不能为空」，成功后调 `vd_task_rename`、更新本地 `goal`、写活动日志。选中行仍带左侧 2px accent 边与 tint；`.task-item` 仍是 `data-action="task-select"` 按钮，旧 E2E 钩子全部保留。
- **失败步显示在列表行**：行右侧状态文本由 `taskRowState(t)` 计算：运行中 → `运行中 executed/total · current_op`；有 `last_run` 时 → 成功 `完成 x/y`；取消 `已取消 x/y`；失败且有 `failed_step` → `失败 · 第 N 步 op`（`is-failed` 用 `--danger` 色，非胶囊/徽章）；否则回退到原始 `state`。数据来自 `vd_task_status {}` 列表项新增的 `last_run`（不再需要逐个拉详情）。
- **并发上限**：状态行追加 `· 运行中 x/y`，到上限时显示 `· 已达并发上限`（`--danger`）；`max_running` 来自 `status {}`。达到上限时 `运行计划` 按钮禁用并带说明 title；轮询期间的竞态仍由 Harness 拒绝并显示 `运行计划失败：concurrency limit reached…`。
- **快照**：`TaskSnapshot` 新增 `max_running / filter / only_running / renaming`，`tasks[]` 项加 `last_run`（含 `failed_step`）。

### 2.2 后台节流与烟测稳定性（`monitor/electron/main.cjs`）

- BrowserWindow `webPreferences.backgroundThrottling: false`：窗口被其它窗口遮挡时 Chromium 会把定时器钳到 1 秒——实测 prelude 里 `sleep(120)` 变成 ~1 秒、300 ms 轮询失去节奏、8 秒演示任务在截图前就跑完。实时舞台（1.2 s）与任务台轮询（300 ms）都需要稳定节奏，因此显式关闭节流。
- 烟测 `capturePage()` 偶发 `UnknownVizError`（真机上窗口刚被遮挡/切换后），改为最多重试 5 次 × 350 ms 再失败。

## 3. Harness 新能力（`crates/vdmcp-harness/src/lib.rs`）

- **`vd_task_rename {task_id, goal}`**（`TASK_TOOLS` 7 → 8）：`goal` trim 后要求 1–200 字符；只改 `TaskCell.goal`（改为 `Mutex<String>`），运行中也可改名；返回 `{ok, task_id, goal}`；未知任务/空/过长/缺参数均为工具错误。
- **`RunSummary.failed_step`**：`{index, op}`（index 为计划内 0 基下标），同步与后台运行都记录首个失败步；`vd_task_status` 单任务与列表项的 `last_run` 统一输出 `{ok, cancelled, executed, total, ms, failed_step}`；成功/取消且无失败时 `failed_step: null`。
- **并发上限**：`DEFAULT_MAX_RUNNING = 4`、`MAX_RUNNING_LIMIT = 16`；`Harness::with_max_running` / `--max-running` / `VDMCP_HARNESS_MAX_RUNNING`。`vd_task_run`（后台与同步）在 `running_plans() >= max_running` 时返回工具错误：`concurrency limit reached: N plan(s) already running (max_running M); wait with vd_task_wait or cancel one with vd_task_close before starting another`，被拒任务保持空闲、无 `last_run`。`status {}` 额外返回 `max_running` 与 `running_count`。
- 单测：`tools_list_and_initialize` 等按 `TASK_TOOLS.len()` 动态断言（8）；`parallel_tasks.rs` 新增 3 个集成测试：`concurrency_cap_rejects_runs_beyond_max_running_and_recovers`、`rename_updates_the_label_even_while_a_plan_is_running`、`status_list_exposes_last_run_and_failed_step`。

## 4. 验证

- **VM Linux**：`cargo test --workspace` 全绿（core 7、harness 8 + 10、vdmcp-http 7、vdmcp-mcp 10、vdmcp-uia stub 6）；`npm run build`、`npm test` 17/17；`cargo build --workspace --release` 后 `vdmcp-harness` / `vdmcp-mcp --version` 均 `26.0.0-alpha.14`。
  - Linux AppImage `VirtualDesktopMCP-26.0.0-alpha.14-linux-x86_64.AppImage` = 127,327,328 B；`linux-unpacked` 74 文件，`du -sb` 291,118,823 B（文件大小和 291,102,439 B；内置 `vdmcp-harness` 819,400 B、`vdmcp-mcp` 2,187,800 B，均 alpha.14）。
  - `docs/evidence/alpha14/linux-http-smoke.json` 与 `packaged-linux-http.json` 各 17/17（13 工具 mcp / 8 工具 harness、空 status 带 `max_running:4, running_count:0`、未知任务 wait 与 rename 报错、缺会话 400、DELETE 204+404、无 hosted 行、`--version` 与 `--help` 新开关、无残留进程）。
  - `xvfb-run` 环境探测 `packaged-linux-env.*`：`packaged:true`、`appVersion 26.0.0-alpha.14`。
- **Windows 11 真机 — HTTP E2E**（`%TEMP%\vdmcp-a14-e2e.mjs`，真实 socket + 真任务；`docs/evidence/alpha14/{win-http-live,packaged-http,installed-http}/report.json`）：三处各 **35/35**。
  - 覆盖：startup/hosted 行、`EnumDesktopsW` 桌面存在、supervisor+child 进程、`--version`；initialize/tools(8 含 `vd_task_rename`)/空 status(`max_running:2, running_count:0`)；rename（trim、运行中改名、空/超长/未知任务校验）；3 个真实任务，A/B 以 `sleep 1600` 后台并行到 2/2 上限、C 被后台与同步 `vd_task_run` 均以 `concurrency limit reached… max_running 2` 拒绝且保持空闲；A/B wait 1/1；C 跑 `launch → expect 不存在文本` 失败，列表行 `last_run.failed_step={index:1,op:"expect"}`（详情一致）；close 三个任务后 `tasks:[]`；DELETE 204 后 404；杀 supervisor 后子进程与桌面消失；`--no-private-desktop --max-running 3` 探针（单进程、无 hosted 行、`max_running:3`）；无残留 `vdmcp-*` 进程。
- **Windows 11 真机 — 任务台打磨 E2E**（新 `monitor/scripts/prelude-tasks-polish-e2e.js`，运行监视台时带 `VDMCP_HARNESS_MAX_RUNNING=2`）：
  - 开发版浅色 `tasks-polish-light.*`、深色 `tasks-polish-dark.*`、滚动到底部版 `tasks-polish-light-bottom.*` 均 `ok:true`：A/B/C 三任务 → A/B 并行占满 2/2，C 空闲时「运行计划」禁用（title 含并发上限）且状态行「运行中 2/2 · 已达并发上限」→ A/B 各 6/6 行显「完成 6/6」→ C 失败计划行显「失败 · 第 2 步 expect」+ `is-failed`、`.task-error` 第 2 步提示 → A 改名成功、B 空名被拒后再改名并关闭（剩 2 行）→ 文本过滤命中 C / 空态 / 清空、「只看运行中」空态与恢复 → D/E 各 `launch + sleep 8000` 并行 2/2，选 D 显示 `1/2 · sleep` 50% 进度条；「只看运行中」→ 2 行，关闭后 4 行。最终快照 `tasks=4, running_count=2, max_running=2, version=26.0.0-alpha.14`。
  - 打包版 `packaged-tasks-polish-light.*` 与静默安装版 `installed-tasks-polish-light.*` 均 `ok:true`（4 任务 / 2 运行 / 上限 2 / alpha.14）；静默卸载退出 0、目录移除。
  - **回归**：7 个旧 prelude（`prelude-e2e`、`prelude-live-e2e`、`prelude-attach-e2e`、`prelude-palette-e2e`、`prelude-task-e2e`、`prelude-task-branches-e2e`、`prelude-tasks-parallel-e2e`）全部通过（`regression/`）；其中 `prelude-task-branches-e2e` 首跑在 prelude 已 `ok:true` 后遇 `capturePage` 的 `UnknownVizError`，随后加入重试并重跑通过。
- **Windows 打包**：`VirtualDesktopMCP-26.0.0-alpha.14-win-x64-setup.exe` 122,477,102 B；`win-unpacked` 76 文件 / 378,497,753 B（内置 `vdmcp-harness.exe` 797,696 B、`vdmcp-mcp.exe` 2,260,480 B，均 alpha.14）；`packaged-win-env.*`：`packaged:true`、`appVersion 26.0.0-alpha.14`。

## 5. 证据与提交

证据清单：`docs/evidence/alpha14/README.md`。提交链：`4e0d5ae`（核心 + 监视台 + 版本）、`bca42e3`（backgroundThrottling + prelude/host 修复）、`8cdcc9b`（capturePage 重试）、`51757b9`（Windows 证据），随后 Linux 证据与文档提交。

## 6. Next layers

SSE 流式 / 服务端主动消息（替代轮询）、代码签名与 macOS 验证、任务台后续可做：按状态筛选（失败/已完成）、并发上限可配置 UI、任务历史持久化；Harness 私有桌面可选自定义名字或复用（目前每进程一个 `vdmcp-harness-<pid>`）。