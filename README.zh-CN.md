# VirtualDesktopMCP

<!-- GitHub@StarsailsClover -->

**一个本地 MCP Server：给 Agent 一个独立于主桌面的私有 Windows 桌面（用户屏幕上看不见、不抢用户鼠标键盘），并内置一个在这个桌面里干活的 Harness。**

> 状态：**v26.0 Alpha 25**（Windows 私有桌面后端 + macOS 共享桌面后端（CGWindowList / CGEventPostToPid / screencapture / AXUIElement）+ Rust 原生 UIA + 支持 stdio **与 Streamable HTTP**、支持跨会话 `vd_attach` 附着 `vdmcp-<name>` 桌面的 MCP Server + 内置任务 Harness（同样支持 stdio **与 Streamable HTTP**，并支持并行任务：一任务一 `vdmcp-mcp` 子进程、`vd_task_run {wait:false}` 后台执行、`vd_task_wait`、`vd_task_rename`、可在运行时调整的并发上限（`vd_task_set_max_running`），且 Harness 进程自身在 Windows 上以 `lpDesktop` 自托管到私有桌面 `WinSta0\vdmcp-harness-<pid>` 并继承 stdio 句柄保持控制面连接；监视台并行任务台：多任务列表、文本 + 状态过滤、行内重命名、失败步行内标记、可编辑并发上限、后台运行、实时进度条、按任务取消关闭、任务历史持久化——完成 / 失败 / 取消的运行保存在 `<userData>/task-history.json`，带失败原因、按天分组与 JSON / CSV 导出，重启监视台后仍可回看；`GET /mcp` SSE 流式主动消息：Harness 在每会话单条 SSE 流上推送 `notifications/vdmcp/task` 与 `notifications/vdmcp/cap`），并由监视台任务台作为首选更新通道消费——任务运行时仅 5 秒低频对账，SSE 断开时才回退 300 毫秒轮询；Harness 自身通过随机回环端口 Streamable HTTP + 每次启动随机 Bearer token 运行；Alpha 21 加固新增硬性资源上限（64 个会话、256 槽 SSE 队列满时丢最新帧而不摘流、32 个开放任务、256 步计划、200 字符目标、每个任务保留最近 100 条步骤记录）、仅主 frame 的精确 URL/origin IPC 校验、强制 Chromium 沙箱（webview / 弹窗 / 重定向 / 权限一律拒绝），以及 stdio/HTTP/SSE 输入上限（单行/响应 16 MiB、启动行 64 KiB、SSE 缓冲 4 MiB、历史存储 2 MiB），CI 以只读权限并运行监控台测试；Alpha 22 将版本升至 26.0.0-alpha.22，新增 Windows 发布签名核验与静默安装验收脚本，复测静默安装，并在无受信任证书时如实记录 Authenticode 签名阻塞；Alpha 23 在 GitHub macOS runner 上建立 CI 验证基线，Alpha 24 实现 macOS 共享桌面后端——桌面注册表、CGWindowList 窗口枚举、`screencapture -l` 截屏、带窗口寻址的 `CGEventPostToPid` 输入、AXUIElement UI 树、由 `build.rs` 编译嵌入的 AppKit 探针，以及在已授予 Accessibility / Screen Recording 的 macOS runner 上实跑的 `vdmcp desktop macos-smoke`；Alpha 25 在 macOS 上跑通完整产品链路——`desktop mcp-smoke`（`vdmcp-mcp` 经 stdio 驱动探针）与 `desktop harness-smoke`（`vdmcp-harness` 任务计划经内嵌 `vdmcp-mcp` 执行，runner 上 18/18 与 12/12 项检查全部通过），并回收已启动的子进程避免僵尸残留） + 已打包分发、带实时刷帧的 Electron 监视台 + 自检 CLI）。许可：**AGPLNC-3.0**。

## Alpha 1 有什么

| crate | 作用 |
|---|---|
| `vdmcp-core` | 桌面后端。**Windows：**建私有桌面对象（`CreateDesktopW`）、在它上面启动程序（`lpDesktop = WinSta0\<name>`）、枚举窗口、离屏截图（`PrintWindow(PW_RENDERFULLCONTENT)`）、向窗口投递输入（`PostMessageW`）、结束进程。**macOS（Alpha 24，共享桌面会话）：**`$TMPDIR/vdmcp-desktops` 下的注册表、在当前用户桌面启动程序、`CGWindowListCopyWindowInfo` 按会话 pid 过滤、`screencapture -l` 截屏、带窗口寻址的 `CGEventPostToPid` 指针/键盘输入（需 Accessibility + Screen Recording 授权）。其他目标返回 `Unsupported`。 |
| `vdmcp-uia` | UI Automation 层：Rust 原生 `IUIAutomation` 扫描（客户区裁剪）、移植自 PrimaPoint 的文本匹配（100 / 82+n / 68+n，最高分 ≥ 82 且领先 ≥ 6 才命中）、稳定性探针、语义动作（Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage 点击回退）、ValuePattern 读写、窗口签名。不使用 `FromPoint` / `WindowFromPoint`。**macOS（Alpha 24）：**AXUIElement 树遍历映射到同一套控制类型与兼容 Windows 的 type id，`AXPress` 调用与 AXValue 读写（需 Accessibility）。 |
| `vdmcp-mcp` → 二进制 `vdmcp-mcp` | MCP Server，支持 stdio（换行分隔的 JSON-RPC 2.0）或加 `--http` 后的 Streamable HTTP（默认 `127.0.0.1:7331/mcp`、`Mcp-Session-Id`、仅本机 `Origin`、可选 Bearer token；自 Alpha 18 起 `GET /mcp` 打开仅发心跳的 SSE 流，不推业务通知），共 13 个工具：`vd_status`、`vd_open`、`vd_list`、`vd_attach`、`vd_windows`、`vd_launch`、`vd_screenshot`（PNG 图像块）、`vd_scan`、`vd_find`、`vd_act`、`vd_input`、`vd_close`、`vd_close_desktop`。`vd_attach` 可加入同一窗口站里由其他会话创建的 `vdmcp-<name>` 桌面（`vdmcp-` 前缀 + 1–48 个 `[A-Za-z0-9._-]`，包括自动生成的 `vdmcp-<pid>-<n>`；`vd_open {name}` 用同一校验规则；附着桌面不归本会话所有，`vd_close_desktop` 只解除附着）。`vd_windows` / `vd_status` 只列出可见且非空的窗口，并跳过 Windows 输入法 / 输入指示器辅助窗口（`IME`、`MSCTFIME UI`、`UAC_InputIndicatorOverlayWnd`、`UAC Input Indicator`、`Touch Tooltip Window`）。只接受属于受管（自建或附着）桌面的窗口句柄；进程声明 PMv2 DPI 感知。 |
| `vdmcp-harness` → 二进制 `vdmcp-harness` | 内置任务 Harness：自己是一个 MCP Server（`vd_task_start`、`vd_task_run`、`vd_task_wait`、`vd_task_step`、`vd_task_status`、`vd_task_rename`、`vd_task_set_max_running`、`vd_task_screenshot`、`vd_task_close`），自身支持 stdio（默认）或 `--http` Streamable HTTP（默认 `127.0.0.1:7332/mcp`，Alpha 11），同时是 `vdmcp-mcp` 的 stdio MCP 客户端。自 Alpha 12 起，每个任务在 `vd_task_start` 时懒启动并独占一个 `vdmcp-mcp` 子进程，因此多个任务可并行；`vd_task_run {wait:false}` 立即返回、计划在后台线程执行，用 `vd_task_wait {task_id, timeout_ms?}`（默认 30 秒）收集结果，或用永不阻塞的 `vd_task_status` 轮询快照。`vd_task_close` 取消运行中的计划并关闭该任务的桌面与子进程；`DELETE /mcp` / stdio EOF 清理全部任务。自 Alpha 14 起，Windows 上 Harness 进程自身自托管到私有桌面 `WinSta0\vdmcp-harness-<pid>`（继承 stdio 句柄保持控制面连接，子进程继承该桌面；`--no-private-desktop` / `VDMCP_HARNESS_NO_DESKTOP=1` 可关闭）；`vd_task_rename` 改任务名（1–200 字符，运行中也可改），列表项带 `last_run` 与 `failed_step`，`vd_task_run` 受并发上限约束（默认 4，`--max-running` / `VDMCP_HARNESS_MAX_RUNNING`，1–16），可用 `vd_task_set_max_running {max_running}` 在运行时调整（1–16，运行中也可改；降到低于当前运行数只会挡住新运行）。自 Alpha 18 起其 HTTP 传输的 `GET /mcp` SSE 流会主动推送 `notifications/vdmcp/task`（`started`、`running`、`progress` 带 `step: {index, op, ok, error, ms}`、`finished`、`renamed`、`closed`）与 `notifications/vdmcp/cap`（`max_running`、`running_count`），流打开期间 `POST /mcp` 照常工作。`launch`、`find`、`act`、`input`、`expect` 等步骤都是通过调用 `vdmcp-mcp` 工具执行的。 |
| `vdmcpd` → 二进制 `vdmcp` | CLI：`vdmcp doctor`（报告后端与 macOS TCC 权限）、`vdmcp desktop list`、`vdmcp desktop smoke`、`vdmcp desktop uia-smoke`、`vdmcp desktop mcp-smoke`、`vdmcp desktop harness-smoke`（两者 Windows 与 macOS 均可用；macOS 上期望 `key 36`，隔离检查改为 `shared_desktop_visible`）、`vdmcp desktop macos-smoke`（macOS 共享桌面后端冒烟）。 |
| `vdmcp-target` | 冒烟测试用的探针窗口（自绘色块 + 文字、记录点击/字符/按键、把输入同步进标题栏；另有 Button "Increment"、CheckBox "Enable me"、Static "Count: N"、Edit(id 101)）。macOS 上为 AppKit 探针（`src/macos/main.swift`），由 `build.rs` 调用 `xcrun swiftc` 编译并嵌入二进制。 |
| `monitor/` → Electron 应用 `VirtualDesktopMCP · 监视台` | **Alpha 22 监视台（已打包）**：PrimaFrame Quantum on Electron 风格壳（main → preload → renderer），React 19 + TypeScript + Vite + Lucide 图标，Sails 设计令牌；窄侧栏合并桌面与任务桌面列表，主舞台全幅展示窗口预览，底部单一停靠区承载控件/活动/任务，操作收进按需拉出的抽屉，`Ctrl K` 打开命令面板。它把 `vdmcp-mcp` 作为 stdio 子进程拉起，让人看着私有桌面干活：新建/关闭桌面、启动程序、看 `PrintWindow` 截图、扫描 UIA 控件、查找 / 调用 / 设值、投递原始输入、查看操作日志；「任务」标签懒加载 `vdmcp-harness` 驱动 `vd_task_*`，做成并行任务台：多任务列表（可并存多个任务并点击切换）、「运行计划」以 `vd_task_run {wait:false}` 后台提交，并通过 SSE 实时推送显示进度条（`executed/total · current_op`；仅断线时回退每 300 ms 轮询 `vd_task_status`）、单步、状态、任务截屏与「取消并关闭」（取消运行中计划并关闭任务）；Alpha 14 再加目标过滤与「只看运行中」开关、行内重命名（`vd_task_rename`，行尾铅笔按钮；空名被拒）、失败任务列表行直接标出失败步（「失败 · 第 N 步 op」），以及并发上限（状态行「运行中 x/y · 已达并发上限」，到上限时「运行计划」禁用）；Alpha 15 再加状态筛选下拉框（`#vdmcp-task-filter-state`：全部状态 / 运行中 / 已完成 / 失败 / 未运行，与文本过滤、「只看运行中」叠加），以及同一行里的并发上限编辑（`#vdmcp-max-running` 1–16 + 「应用」→ `vd_task_set_max_running`，立即生效、无需重启 Harness；非法值本地拒绝并提示「并发上限必须是 1–16 的整数」）；Alpha 16 再加持久化任务历史：每个结束的运行（完成 / 失败 / 取消）由主进程写入 JSON 存储，在活动任务列表下方以可折叠的「历史记录」区展示（目标、`任务号 · 桌面 · 时间`、`完成 x/y` / `失败 · 第 N 步 op`），同样服从文本与状态筛选，可一键「清空」；重启监视台后从磁盘恢复；Alpha 17 再把失败步的真实原因带进失败历史行（`last_run.failed_step.error`，截到 300 字符；旧记录无原因照常加载、重录时回填），历史按本地日历天分组（今天 / 昨天 / YYYY-MM-DD），文本过滤同时匹配失败原因；Alpha 18 在历史区头部加纯文字「导出 JSON / 导出 CSV」按钮，把整份持久化历史（与当前筛选无关）写到 `VDMCP_MONITOR_EXPORT_DIR` / `<userData>/exports`，并在行内提示「已导出 文件名（N 条）」；侧栏列出 Harness 任务桌面，可一键附着（`vd_attach`，由监视台自己的会话发起）并在主舞台人工接管。舞台在「实时」开关打开时每 1.2 秒自动重列窗口并重截当前窗口（默认开、可关、重启后保留）。Alpha 19 是纯 UI 改版：白色 26px 品牌标、无桌面时舞台收成一条紧凑横幅（停靠区占第 5–24 行）、任务台改为两栏（左侧「活动任务 + 历史记录」，右侧「新建任务 + 当前任务」），所有 `data-action` 钩子、文案契约与行为保持不变。Alpha 20 改为推送优先：主进程以 `--http 127.0.0.1:0` + 每次启动随机 `VDMCP_HARNESS_HTTP_TOKEN` 通过回环 Streamable HTTP 启动 `vdmcp-harness`，保持 `GET /mcp` SSE 连接（同会话重连，退避 100 ms → 2 s），把清洗后的 `task` / `cap` / `link` 事件经 `vdmcp:harness:event` 转发给渲染进程；冻结的 `window.vdmcp.harness.{subscribe,state}` 为握手后才挂载的面板补齐当前链路状态。`TaskPanel` 直接应用推送、对轮询与推送的终态结算去重，首次连接 / 重连时立即全量对账，任务运行期间每 5 秒低频对账，仅在链路断开时回退 300 毫秒轮询（空闲 1.5 秒）。快照增加 `sse_state / sse_events / reconcile_count`。Alpha 21 在不改版式的前提下加固外壳：`electron/policy.cjs` 精确校验顶层 frame 的 URL/origin，强制 `app.enableSandbox()`，拒绝 webview、弹窗、重定向与全部权限请求，并对 stdio/HTTP/SSE/历史输入设上限（单行/响应 16 MiB、SSE 帧缓冲 4 MiB、启动行 64 KiB、历史存储 2 MiB）。Alpha 22 不改界面，仅将版本升到 `26.0.0-alpha.22`，新增 `scripts/prelude-release-env.js`、`scripts/verify-win-signing.ps1` 与 `scripts/silent-install-smoke.ps1` 用于发布验收。 |

### 「虚拟桌面」是怎么实现的

- 在当前窗口站 `WinSta0` 里用 `CreateDesktopW` 建一个桌面对象；以 `lpDesktop = "WinSta0\\<name>"` 启动的程序都活在它上面，窗口永远不会出现在用户屏幕上。
- 该桌面不处于活动状态，屏幕 DC 截不到它，所以用 `PrintWindow` 让窗口把自己渲染进内存 DC。
- 输入用 `PostMessageW` **直接投递到目标窗口**，绝不用 `SendInput`（它注入的是会话输入队列，只会打到当前活动桌面，也就是用户桌面）。
- 在私有桌面上启动的进程，其子进程自动继承同一个桌面。

**边界必须说清楚**：这是**输入与可见性**边界，不是安全边界。Agent 与宿主同用户同会话，共享文件、注册表与网络；不要把它说成沙箱。

## 构建与运行（Windows）

```powershell
cargo build --workspace
cargo test --workspace

cargo run -p vdmcpd -- doctor
cargo run -p vdmcpd -- desktop list

cargo run -p vdmcpd -- desktop smoke --target target\debug\vdmcp-target.exe --out smoke-out

# UIA 冒烟：扫描 → 文本匹配 → 探针 → invoke/toggle → 设置 Edit 值 → 复验
cargo run -p vdmcpd -- desktop uia-smoke --target target\debug\vdmcp-target.exe --out smoke-out

# MCP 冒烟：拉起 vdmcp-mcp，经 stdio 驱动一次完整会话（13 个工具），输出 mcp-report.json 与 mcp-screenshot.png
cargo run -p vdmcpd -- desktop mcp-smoke --server target\debug\vdmcp-mcp.exe --target target\debug\vdmcp-target.exe --out smoke-out

# Harness 冒烟：拉起 vdmcp-harness，开启任务，跑 17 步声明式计划，核对状态后关闭
cargo run -p vdmcpd -- desktop harness-smoke --harness target\debug\vdmcp-harness.exe --target target\debug\vdmcp-target.exe --out smoke-out
```

### 在 MCP 客户端里使用

注册一个 stdio 服务器，命令为 `vdmcp-mcp`（无参数）。典型会话：
`vd_open` → `vd_launch` → `vd_windows` / `vd_screenshot` / `vd_scan` → `vd_find` → `vd_act` → `vd_close` → `vd_close_desktop`。
想观看或接管其他会话拥有的桌面（例如 Harness 的任务桌面 `vdmcp-<pid>-<n>`），调用 `vd_attach {desktop}` 后复用同一套 `vd_*` 工具；对它调用 `vd_close_desktop` 只会解除附着。

**Streamable HTTP（Alpha 9）**：用 `vdmcp-mcp --http` 启动（默认 `127.0.0.1:7331`，也支持 `--http 127.0.0.1:7331` / `--http=<addr>` / `VDMCP_HTTP_ADDR`），客户端连接 `http://127.0.0.1:7331/mcp`。`POST initialize` 返回 32 位十六进制 `Mcp-Session-Id`，之后每次 `POST` 都要带上；通知与客户端响应返回 `202` 空体；带会话头的 `DELETE` 终止会话（`204`）。自 Alpha 18 起，`GET /mcp` 携带 `Accept: text/event-stream` 会打开该会话唯一的 SSE 流（还需 `Mcp-Session-Id`：缺失 400 / 未知 404；缺 Accept 406；同一会话第二条并发 GET 409）；服务端先写 `: connected`，随后每条消息为 `event: message` + 每个负载行一条 `data:`，空闲 15 秒后写 `: keep-alive` 注释；`DELETE` 关闭流（EOF），不提供 Last-Event-ID 重放。流打开期间 `POST /mcp` 仍可用。`Origin` 只接受 `localhost` / `127.0.0.1` / `[::1]`（其他来源 `403`）。用 `--token <T>` 或 `VDMCP_HTTP_TOKEN` 要求 `Authorization: Bearer <T>`；监听非回环地址却没配 token 会拒绝启动。请求头上限 16 KB、请求体上限 4 MB。

**Alpha 11：Harness 也支持同一传输。** `vdmcp-harness --http`（默认 `127.0.0.1:7332`，也支持 `--http <addr>` / `--http=<addr>` / `VDMCP_HARNESS_HTTP_ADDR`，`--token <T>` / `VDMCP_HARNESS_HTTP_TOKEN`，回退 `VDMCP_HTTP_TOKEN`，`--stdio` 回到默认；`--server <path>` 两种传输都生效）在 `http://127.0.0.1:7332/mcp` 暴露 8 个 `vd_task_*` 工具，沿用同样的会话 / `Origin` / Bearer 规则，`WWW-Authenticate: Bearer realm="vdmcp-harness"`。每次 `initialize` 新建一个 `Harness`（独立任务表与独立、懒启动的 `vdmcp-mcp` 子进程）；`DELETE /mcp` 丢弃会话（关闭仍打开的桌面并结束子进程）。监听非回环地址却没有 token 会拒绝启动（退出码 2）。传输实现位于共享 workspace crate `vdmcp-http`，两个二进制共用。

### 或交给内置 Harness：`vd_task_*`

改为注册 `vdmcp-harness`（命令 `vdmcp-harness`，stdio 下无参数，Streamable HTTP 用 `--http [ADDR]`；默认找同目录的 `vdmcp-mcp`，也可用 `$VDMCP_MCP_SERVER` 或 `--server <path>`）。每个任务懒启动自己的 `vdmcp-mcp` 子进程，并以 MCP 客户端身份与其通信，因此多个任务可以同时运行。

```text
vd_task_start {goal, out_dir?}            → task_id、desktop（私有）
vd_task_run   {task_id, plan: [            一个声明式计划，每一步都是一次 MCP 调用
    {"op": "launch", "path": "...exe", "args": [...]},
    {"op": "act", "query": "点击 Increment 按钮", "action": "invoke"},
    {"op": "expect", "kind": "last", "path": "changed", "equals": true},
    {"op": "expect", "kind": "text", "text": "Count: 1"},
    {"op": "act", "query": "101", "action": "set_value", "text": "from harness"},
    {"op": "expect", "kind": "value", "automation_id": "101", "equals": "from harness"},
    {"op": "input", "kind": "click", "x": 60, "y": 40}
]}
vd_task_run   {task_id, plan, wait: false}  → accepted:true、running:true（计划在后台执行）
vd_task_wait  {task_id, timeout_ms?}        阻塞直到完成或超时（默认 30 秒；超时返回进度）
vd_task_step  {task_id, step}               或一步一步驱动（计划在后台运行时被拒绝）
vd_task_status / vd_task_screenshot / vd_task_close
```

步骤 op：`open`、`launch`、`windows`、`scan`、`find`、`act`、`input`、`screenshot`、`sleep`、`expect`、`close`、`close_desktop`。`expect` 种类：`text`、`toggle`、`value`、`log`（`file` + `contains`）、`last`（对上一步结果取点分 `path`，配 `equals` / `contains`）、`file_exists`。失败的步骤返回 `isError: true` 并附 JSON 观测；`vd_task_run` 遇到首个失败即停，除非 `continue_on_error: true`。后台计划运行期间，`vd_task_step` / `vd_task_run` / `vd_task_screenshot` 返回工具错误，`vd_task_status` 始终不阻塞（显示 `running`、`current_op`、`executed/total`、`last_run`）；`vd_task_close` 取消计划（分片 `sleep` 在 25 ms 内响应）并返回 `cancelled_run`。

冒烟测试任一项不通过则退出码非 0。Linux/macOS 上工作区可编译、单测可跑，桌面操作返回 `unsupported`。

### Electron 监视台（Alpha 10）

`monitor/` 是独立的 Electron 45 应用（不属于 Cargo workspace），是同一个 `vdmcp-mcp` 的**控制面**，并新增面向 `vdmcp-harness` 的任务台：

```powershell
cd monitor
npm install
npm run build          # tsc --noEmit && vite build
npm test               # node --test tests/*.test.mjs（17 个用例，假 MCP 服务器）
npm start              # electron .   加载 dist/index.html 并拉起 vdmcp-mcp
npm run dev            # vite 开发服务器 127.0.0.1:5199；再设 VDMCP_MONITOR_DEV_URL=http://127.0.0.1:5199/ 启动 electron .
npm run smoke          # 无头 Electron 截图 -> docs/evidence/alpha5/monitor-smoke.png（+.json）
npm run icon           # 重新生成 build/icon.{svg,png,ico} 与 electron/icon.png（需要 Pillow）
npm run dist:win       # electron-builder --win -> release/win-unpacked + NSIS 安装包（需先编好 release 二进制）
npm run dist:linux     # electron-builder --linux -> AppImage
```

它做什么：

- **侧栏（232px）** — 品牌与副标题 `监视台 · <版本>`；「桌面」分组（新建按钮 `＋`，桌面行悬停时出现关闭 / 解除附着按钮）；「任务桌面」分组列出尚未附着的开放任务桌面，每行一个「附着」（`vd_attach`）按钮；底部是「仅隔离输入与可见性，非安全沙箱」提示、连接状态、刷新与主题按钮。
- **主舞台** — 眉题为桌面名（附着时附加「附着」）、当前窗口标题用衬线字；窗口切换是纯文字标签（面积大的在前，隐藏无标题辅助窗口，仅多于一个时显示）；右侧是 `Ctrl K` 与「操作」按钮；下方是单个平铺的截图井（`PrintWindow(PW_RENDERFULLCONTENT)`）。空态、错误与不支持的平台直接在舞台内显示。
- **底部停靠区** — 单一面板，三个纯文字标签：控件（`vd_scan` 的 UIA 控件表：名称 / 类型 / Automation ID / 状态，状态为纯文字）、活动（每次调用的日志，只有错误带图标）、任务（内嵌 Harness 任务台）。右侧工具条放截屏 / 扫描图标按钮、纯文字「实时」开关（`data-action="toggle-live"`，`aria-pressed`，开启时用强调色）与截图信息（`宽×高 · 时间`）。
- **实时刷帧** — 默认开，持久化在 `localStorage["vdmcp-monitor-live"]`，每 1.2 秒一轮：重列选中桌面的窗口（当前 `hwnd` 消失则回退到最大窗口并清空旧的截图 / 控件 / 匹配 / 输入），重截当前窗口并推进 `shot_seq`，全程无需点击；手动调用 / 原始输入期间保持 `busy`，轮询自动让路，失败时提前释放；关掉「实时」画面即冻结。新桌面后 1.2 秒内自动出现首帧。命令面板含「关闭/开启实时刷帧」；smoke 快照新增 `live` 字段；新增 `scripts/prelude-live-e2e.js` 覆盖自动刷帧、暂停冻结、恢复、手动调用后继续刷帧。
- **操作抽屉** — 默认关闭，由舞台「操作」、`Ctrl K` 或点击控件行打开：查找与操作（`vd_find` → 得分 + 控件卡片 → `vd_act` 调用 / 设置值）、原始输入（`vd_input` 点击 / 文本 / 按键，走 `PostMessage`）、启动程序（`vd_launch` 在当前私有桌面按 exe + 参数启动）。从右侧滑入（368px），`Esc` 或关闭按钮收起。
- **命令面板（`Ctrl K` / `⌘ K`）** — 按分词过滤操作（新建私有桌面、刷新、扫描、截屏、打开抽屉各节、关闭/解除附着桌面）、面板（控件列表 / 活动日志 / 任务台 / 切换深浅色）、私有桌面与未附着任务桌面（附着）。`↑`/`↓` 选择，`Enter` 执行，`Esc` 关闭。
- **附着与人工接管** — 在任务台开始任务后，点侧栏任务桌面的「附着」：监视台自己的 `vdmcp-mcp` 会话调用 `vd_attach`（仅接受 `vdmcp-<name>`：前缀 + 1–48 个 `[A-Za-z0-9._-]`，拒绝 `Default`、`Winlogon` 或任意桌面，与 `vd_open {name}` 同一校验），选中该桌面、列出可见窗口并预览首个窗口；随后扫描 / 查找 / 调用 / 原始输入 / 启动程序都由监视台会话在任务桌面上执行。附着期间关闭任务会自动解除附着。
- **任务台** — 过滤区（第一行 `#vdmcp-task-filter` 按目标 / ID / 桌面过滤；第二行状态下拉框 `#vdmcp-task-filter-state` + 纯文字开关「只看运行中」+ 右侧「并发上限 [输入框] 应用」）+ 多任务列表（每行可点选、行尾铅笔按钮行内重命名、状态文字显示 `运行中 x/y · op` / `完成 x/y` / `已取消 x/y` / `失败 · 第 N 步 op`）+ 目标输入框 + JSON 步骤计划，按钮：开始任务 / 运行计划 / 下一步 / 刷新状态 / 任务截屏 / 取消并关闭；两行纯文本状态（任务号与状态、共 N 个任务、`运行中 x/y` 与「已达并发上限」；桌面、步骤数、成功/失败、pid、窗口）、进度条、运行结论行、内联任务截屏与步骤历史。每个按钮对应一个白名单 `vd_task_*` 工具（共 9 个；Alpha 14 加 `rename` → `vd_task_rename`，Alpha 15 加 `setmax` → `vd_task_set_max_running`），懒加载的 `vdmcp-harness` 通过 `--server` 钉住同一个 `vdmcp-mcp`。Alpha 16 新增持久化任务历史：结束的运行自动经 `window.vdmcp.history.{list,record,clear}` → 主进程 `task-history.cjs` 记录（`<userData>/task-history.json`，原子写入、上限 50 条、签名去重；smoke 运行写到截图旁的独立存储，不碰真实历史），并在可折叠的「历史记录」区列出（完成 / 失败 · 第 N 步 op / 已取消，支持文本 + 状态筛选与清空），重启监视台后仍在。Alpha 17 在失败历史行下方追加失败原因（来自 `last_run.failed_step.error`）并按本地天分组（今天 / 昨天 / YYYY-MM-DD），文本过滤同时匹配失败原因。Alpha 18 在历史区头部加「导出 JSON / 导出 CSV」（`data-action="task-history-export-json"` / `-csv`），通过 `window.vdmcp.history.export(format)` 写出 `task-history-YYYYMMDD-HHmmss-SSS.{json,csv}` 并显示行内结果提示。任务事件同时写入活动日志。
- 浅色/深色主题（记忆选择，首次跟随系统），统一暖灰中性表面 + 单一强调色（只用于在场与焦点）；衬线标题 + 无衬线正文 + 等宽数据、同心圆角、尊重 `prefers-reduced-motion`、控件可键盘聚焦。去掉了点阵底、舞台浮层徽章、计数胶囊与彩色状态点。

安全默认值（Alpha 21）：强制 `app.enableSandbox()`；`contextIsolation: true`、`sandbox: true`、`nodeIntegration: false`、`nodeIntegrationInSubFrames: false`、`webviewTag: false`、`allowRunningInsecureContent: false`、`webSecurity: true`。拒绝 webview 与全部弹窗（已移除自动 `shell.openExternal`），`will-navigate` 与 `will-redirect` 锁死在应用自身精确 URL/origin，权限请求/检查/设备权限一律拒绝，`index.html` 保持严格 CSP。渲染层只拿到冻结的 `window.vdmcp` 桥（`call(op, args)` / `task(op, args)` / `env()` / `harness.subscribe(listener)` + `harness.state()` / `history.*`）；主进程用 `policy.cjs` 校验来源（仅顶层 frame；开发模式精确同源，生产模式精确匹配 `file:` host + `index.html` 路径），把两份白名单映射到 MCP 工具——13 个 `vd_*` 操作（含 `attach` → `vd_attach`，监视台自己的 `vdmcp-mcp` 子进程）与 9 个 `vd_task_*` 操作（`vdmcp-harness` 子进程，握手时单独校验 `serverInfo.name === "vdmcp-harness"`；`run` 支持 `wait`，并有 `wait` → `vd_task_wait`、`rename` → `vd_task_rename` 与 `setmax` → `vd_task_set_max_running` 操作）。页面无法调用任意 MCP 方法。

服务端查找顺序：`vdmcp-mcp` 走 `$VDMCP_MCP_SERVER` →（打包版）`resources/bin/` → `resources/` → 仓库 `../target/release/` → `../target/debug/`；`vdmcp-harness` 走 `$VDMCP_HARNESS_SERVER`，之后同样的“打包资源优先”回退链。

**打包分发（Alpha 22）**：`electron-builder`（锁定 26.18.0）产出 Windows NSIS 安装包（`VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe`，122,525,278 B，SHA-256 `522f344580f68f4e500d4081801ed854afb2f2e46c7ba6d767b14e6fa9d803d3`，可选安装目录、创建桌面与开始菜单快捷方式）、Linux AppImage（`VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage`，127,392,864 B，SHA-256 `a098b43875051e6c7932e78995d5b628cdf2fa14e18b1ca98742778c6a207762`），并备好 macOS dmg 配置。`files` 只打 `dist/`、`electron/` 与 `package.json`；`extraResources` 把 release 版 `vdmcp-mcp` 与 `vdmcp-harness` 放进 `resources/bin/`，装完即用（`win-unpacked`：76 个文件 / 378,684,539 B；`linux-unpacked`：74 个文件 / `du -sb` 291,291,947 B）。图标是白色圆角底 + Lucide `monitor` 字形（`monitor/build/icon.{svg,png,ico}`，运行时用 `monitor/electron/icon.png`）。打包后 `window.vdmcp.env()` 会报告 `packaged: true`、`resourcesDir` 以及解析出的 `serverPath` / `harnessPath`。**Windows 构建仍未签名（4/4 `NotSigned`）：两台机器上都没有可用的受信任 Authenticode 代码签名证书；`monitor/scripts/verify-win-signing.ps1 -RequireValid` 是发布门禁，当前按预期返回 1。** 证书到位后设置 `WIN_CSC_LINK`（或 `CSC_LINK`）+ `CSC_KEY_PASSWORD`（或 `win.signtoolOptions`），重跑 `npm run dist:win`，再重跑门禁与静默安装烟测。**发布验收（Alpha 22）**：`monitor/scripts/silent-install-smoke.ps1` 静默安装 NSIS 安装包（`/S /D=<全新临时目录>`），用 `prelude-release-env.js` 运行已安装副本（断言 `appVersion: 26.0.0-alpha.22`、`packaged: true`、两个内置二进制均来自安装目录），再 `/S` 静默卸载，并断言安装目录、新增快捷方式与进程均已清除（`silent-install-summary.json`：`ok: true`，20/20 项检查）。**macOS CI 基线（Alpha 23，进行中）**：GitHub `macos-latest` job（`macos-26-arm64`，macOS 26.7.3）编译 release 二进制、运行工作区测试（50 项通过）与监视台测试（42/42）+ 构建、打出未签名的 `--dir` 应用（`monitor/release/mac-arm64/VirtualDesktopMCP.app`，`CSC_IDENTITY_AUTO_DISCOVERY=false`），并运行打包版 env 烟测（`prelude-release-env.js`：`ok: true`、`appVersion: 26.0.0-alpha.22`、`platform: darwin`、`packaged: true`，两个内置二进制均位于 `Contents/Resources/bin/`）。macOS 桌面后端**尚未实现**——macOS 编译的是 `stub.rs` 层，所有桌面工具返回 `unsupported`（监视台显示 `当前系统不支持私有桌面（仅支持 Windows）。`）；DMG、签名与公证未验证；Accessibility / CGEvent / screen capture 的真机验证仍需要一台完成 TCC 授权的 Mac。详见 `_devdocs/alpha23-macos.md`，证据在 `docs/evidence/alpha23-macos-runner/`。

归属边界（Alpha 7）：每个 `vdmcp-mcp` 进程各自维护自己的受管桌面列表，任务桌面由 Harness 内嵌的 `vdmcp-mcp` 创建并持有。监视台从不夺取所有权：它用 `vd_attach` 打开第二个句柄（`OpenDesktopW`，同用户同会话同窗口站，名称必须匹配 `vdmcp-<name>`——前缀加 1–48 个 `[A-Za-z0-9._-]`），对附着桌面调用 `vd_close_desktop` 只释放该句柄（不结束非本会话启动的进程，也不销毁桌面）。关闭任务仍然走 `vd_task_close`（结束 Harness 启动的进程并关闭 Harness 的句柄）；若监视台正附着该桌面，随后自动解除附着。

真机证据（Windows 11，Electron 45.8.2）：Alpha 5 的 `docs/evidence/alpha5/live-light.png` 与 `live-dark.png`（`scripts/prelude-e2e.js`）；Alpha 6 任务台的 `docs/evidence/alpha6/live-task-light.png` 与 `live-task-dark.png`（`scripts/prelude-task-e2e.js`：填目标 + 6 步计划 → 开始任务 → 运行计划 → `6/6 全部通过` → 任务截屏 480×320 → 深色切到活动标签），以及 `live-task-branches-light.png` / `live-task-branches-dark.png`（`scripts/prelude-task-branches-e2e.js`：失败计划 `#4/4 expect` → 计划耗尽后的「下一步」→ 窗口重载 → 「刷新状态」恢复任务 → 「下一步」×3 → 任务截屏 `Count: 1`）；Alpha 7 附着接管 `docs/evidence/alpha7/live-attach-light.png` 与 `live-attach-dark.png`（`scripts/prelude-attach-e2e.js`）；Alpha 8 监视台 `docs/evidence/alpha8/`——`main-light/dark`、`attach-light/dark`、`palette-light/dark`（新增 `scripts/prelude-palette-e2e.js`：`Ctrl K` → 新建私有桌面 → `Ctrl K` → 启动程序聚焦 `#vdmcp-launch-path` → 启动 → 扫描 → 选中 Increment → 调用 → `界面已变化` → `Esc` → `Ctrl K` 重开为空查询）以及 `task-light/dark`、`task-branches-light`；Alpha 9 分发 `docs/evidence/alpha9/`——打包版 exe 环境探测（`packaged: true`、`resources/bin` 路径）、打包版浅色主流程与深色命令面板、NSIS 静默安装后已安装副本的浅色主流程（卸载后目录与快捷方式均清除）；Alpha 10 实时刷帧 `docs/evidence/alpha10/`——`live-light/dark`（14/15 步真实 DOM 流程：无需点击自动刷帧、关闭「实时」后暂停冻结、恢复、Invoke → `界面已变化`、调用后继续刷帧；`windows: 1`）、`live-dock-light`（抽屉关闭、可见处于开启态的「实时」开关）、`packaged-win-env`、`packaged-win-live-light/dark`（打包版 exe 通过实时流程）、`installed-win-live-light`（静默 NSIS 安装后已安装副本通过实时流程；卸载后目录与快捷方式均移除）；Alpha 11 Harness HTTP `docs/evidence/alpha11/`——`linux-http-smoke.json`、`packaged-linux-http.json`、`win-http-live/`（真机 HTTP E2E，20/20 项检查：6 步任务计划落到 `Count: 1`，`DELETE` 结束内嵌 `vdmcp-mcp` 子进程）、`packaged-http/`、`installed-http/`、`packaged-win-env.*`、`packaged-linux-env.*`；Alpha 12 并行 Harness 任务 `docs/evidence/alpha12/`——`linux-http-smoke.json` 与 `packaged-linux-http.json`（各 13 项检查，7 个 Harness 工具含 `vd_task_wait`）、`win-http-live/`、`packaged-http/`、`installed-http/`（真机并行 E2E，各 34/34 项检查：两任务各持独立 `vdmcp-mcp` 子进程并行执行、`vd_task_wait` 超时/完成、busy 拒绝、`vd_task_close` 取消 30 秒 sleep、`DELETE` 清理运行中任务、无残留进程）、`packaged-win-env.*`、`packaged-linux-env.*`；Alpha 13 并行任务台 `docs/evidence/alpha13/`——`tasks-light/dark`（真机开发版）、`packaged-tasks-light` 与 `installed-tasks-light`（真实 DOM 并行 E2E：任务 A/B 同时后台运行并显示进度条，两者均 6/6 完成、各自任务截屏 480×320，`sleep 8000` 任务经「取消并关闭」取消，最终画面显示 `1/2 · sleep`）、`regression/`（6 个旧 prelude 仍全部通过）、`linux-http-smoke.json` 与 `packaged-linux-http.json`（各 13/13）、`packaged-win-env.*`、`packaged-linux-env.*`（均为 `appVersion 26.0.0-alpha.13`）；Alpha 14 私有桌面 Harness 与任务台打磨 `docs/evidence/alpha14/`——`win-http-live/`、`packaged-http/`、`installed-http/`（各 35/35：stderr `running on private desktop WinSta0\vdmcp-harness-<pid>` 且 `WinSta0` 枚举到该桌面、supervisor→child 两进程、8 工具、重命名含运行中改名、并发上限 2/2 时后台与同步 `vd_task_run` 均被拒绝、列表 `last_run.failed_step`、杀 supervisor 连带清掉子进程与桌面）、`tasks-polish-light/dark/light-bottom`（真实 DOM E2E：A/B 占满 2/2 时「运行计划」禁用并显示「运行中 2/2 · 已达并发上限」，行显「完成 6/6」与「失败 · 第 2 步 expect」，重命名与校验，文本过滤 +「只看运行中」，最终 D/E 运行在「运行中 1/2 · sleep」且 50% 进度条）、`packaged-tasks-polish-light`、`installed-tasks-polish-light`、`regression/`（7 个旧 prelude）、`linux-http-smoke.json` / `packaged-linux-http.json`（各 17/17）、`packaged-win-env.*`、`packaged-linux-env.*`（均 `26.0.0-alpha.14`）；Alpha 15 状态筛选与运行时并发上限 `docs/evidence/alpha15/`——`state-cap-light.*` / `state-cap-dark.*`（`VDMCP_HARNESS_MAX_RUNNING=1` 下的真实 DOM E2E：0/1 → A 运行 1/1 达上限、空闲 B「运行计划」禁用并显示「运行中 1/1 · 已达并发上限」；通过 `#vdmcp-max-running` 应用 2 → 1/2，B 运行 → 2/2；状态筛选 运行中 → A/B、未运行 → C、已完成 / 失败 → 空态提示、全部 → 3；A/B 结束后 已完成 →「完成 4/4」/「完成 3/3」；C 失败 → 行显「失败 · 第 2 步 expect」，失败 → 仅 C；已完成 + 只看运行中 → 空态；非法上限 0 / 17 被本地拒绝，3 生效，再改回 2；最终画面 state = 失败 → 仅 C 行）、`packaged-state-cap-light.*`、`installed-state-cap-light.*`、`win-http-live/` / `packaged-http/` / `installed-http/`（各 41/41 项：9 工具、`vd_task_set_max_running` 对 0 / 17 / "2" 校验且上限不变、2 个运行中时 2→3 → status 3 且 running_count 2、3→2 → status 2，以及 Alpha 14 全部检查）、`regression-summary.json`（8 个旧 prelude 通过）、`linux-http-smoke.json` / `packaged-linux-http.json`（各 22/22：9 工具、setmax 0 / 17 报错、4→6 反映到 status、回到 4 时 previous 为 6）、`packaged-win-env.*`、`packaged-linux-env.*`（均 `26.0.0-alpha.15`）；Alpha 16 任务历史持久化 `docs/evidence/alpha16/`——`state-history-record.*` → `state-history-verify.*`（浅色）→ `state-history-verify-dark.*`（深色）→ `state-history-clear.*`（四个独立进程共享同一存储：A `launch + sleep 700 + scan` →「历史 A：通过的计划 … 完成 3/3」，B `launch + expect` 不存在文本 →「历史 B：失败的计划 … 失败 · 第 2 步 expect」，最新在前，刷新状态不产生重复；全新进程回看：无活动任务时恢复两条，失败 → 仅 B、已完成 → 仅 A、文本「历史 A」→ 仅 A、折叠 / 展开；清空后列表消失且磁盘存储文件被删除）、`packaged-history-record/verify/clear.*`、`installed-history-verify.*`（静默安装 → 回看 → 卸载干净）、`regression-summary.json`（9 个旧 prelude 全过）、`packaged-win-env.*`、`linux-history-verify.*`、`packaged-linux-history-verify.*`（预置库，完整 verify 阶段），均为 `26.0.0-alpha.16`；Alpha 17 历史失败原因 + 按天分组 `docs/evidence/alpha17/`——`state-history-record.*` → `state-history-verify.*`（浅色）→ `state-history-verify-dark.*`（深色）→ `state-history-clear.*`（四个独立进程：A 完成 3/3；B 行显示「失败 · 第 2 步 expect」+ 真实原因「no control shows text "Alpha16-不存在的控件文本"」；`days:["今天"]`；文本过滤「no control shows text」→ 仅 B；清空删除存储文件）、`packaged-history-record/verify/clear.*`、`installed-history-verify.*`（静默安装 → 回看 → 卸载干净、0 残留进程）、`regression-summary.json`（9 个旧 prelude 全过）、`packaged-win-env.*`（`appVersion 26.0.0-alpha.17`）、`linux-history-verify.*` / `packaged-linux-history-verify.*`（预置昨天 + 今天两条 → `days:["今天","昨天"]` + 失败原因行），均为 `26.0.0-alpha.17`；Alpha 18 历史导出 + SSE `docs/evidence/alpha18/`——`state-history-record.*` → `state-history-verify.*`（浅色）→ `state-history-verify-dark.*` → `state-history-clear.*`（在筛选后仅显示 B 时导出 JSON / CSV；落盘校验 BOM / CRLF / 13 列 / 2 行 / 失败原因；清空只删存储文件、不删已导出文件）、`packaged-history-record/verify/clear.*` + `win-packaged-export.*`、`installed-history-verify.*` + `win-installed-export.*`（静默安装 → 回看 → 卸载干净、0 残留进程）、`regression-summary.json`（9 个旧 prelude 全过）、`packaged-win-env.*`（`appVersion 26.0.0-alpha.18`）、`linux-history-verify.*` / `packaged-linux-history-verify.*` + 导出文件 `linux-export.*` / `packaged-linux-export.*`（预置昨天 + 今天 → 今天/昨天 + 失败原因）、Harness SSE `linux-harness-sse.json`、`win-harness-sse.json`、`win-packaged-harness-sse.json`（cap + started/running/progress×2/finished/renamed/closed，第二条 GET 409，DELETE 后 EOF），均为 `26.0.0-alpha.18`。

Alpha 19 监视台 UI 重设计证据在 `docs/evidence/alpha19/`：Linux 预置历史在 1440×900 浅/深色与 1120×720 浅色的 verify、真实 `xdotool` 键盘走查（43 次焦点事件、24 个控件全部 `:focus-visible`，`Esc` 归还焦点）、Linux 打包版 verify，以及 Windows 11 九个旧 prelude 在真实私有桌面上全部通过、真实历史 `record → verify（浅/深）` 与 `win-unpacked` 打包版 verify（`26.0.0-alpha.19`）。设计与 ByeSlop 审查记录见 `_devdocs/alpha19-monitor-ui-redesign.md`。

Alpha 20 SSE 证据在 `docs/evidence/alpha20/`：Linux 开发版与打包版监视台连接 Harness SSE 并收到两次 `cap` 推送、期间 `reconcile_count` 不变（1440×900 浅/深色）；Windows 11 开发版与打包版运行真实 `launch + sleep 1400 + scan` 任务到「完成 3/3」并写入历史，全程 `sse_state: connected`、`reconcile_count` 不变、`delta_sse_events: 5`（浅/深色）；9 个旧 prelude 回归全过（`win-regression-summary.json`）。设计记录见 `_devdocs/alpha20-monitor-sse.md`。

Alpha 21 加固证据在 `docs/evidence/alpha21/`：Linux 开发版与打包版主界面 / SSE connect（浅、深色，版本均为 `26.0.0-alpha.21`）；Windows 11 开发版与打包版用 `verify` / `verify-dark` 运行真实 `launch + sleep 1400 + scan` 任务并收到两次 `cap` 推送，快照均为 `version: 26.0.0-alpha.21`、`sse_state: connected`、`sse_events: 8`、`reconcile_count: 1`、`max_running: 4`；9 个旧 prelude 回归全过（`win-regression-summary.json`）。Windows 开发版/打包版烟测现已保持 Chromium 沙箱开启（不再传 `--no-sandbox`；该参数与 `app.enableSandbox()` 同时使用会在 Electron 45 Windows 上崩溃）。设计记录见 `_devdocs/alpha21-hardening.md`。

Alpha 22 发布收尾证据在 `docs/evidence/alpha22/`：Linux npm 42/42、Rust 56 项测试、AppImage 与打包版 env 探测（`ok: true`、`appVersion: 26.0.0-alpha.22`）；Windows npm 42/42、Rust 44 项测试、安装包与打包版 env 探测、`win-signing-report.json`（4/4 `NotSigned`；`-RequireValid` 返回 1），以及静默安装 → 已安装副本 env 探测（`version: 26.0.0-alpha.22`、`packaged: true`、两个二进制均位于安装目录）→ 静默卸载（`silent-install-summary.json`：`ok: true`、20/20 项检查；创建并移除了 2 个快捷方式，安装目录移除，残留进程 0）。设计记录见 `_devdocs/alpha22-release.md`。

## 路线图

| 版本 | 主题 |
|---|---|
| v26.0 Alpha 1 | 桌面后端 + 冒烟 CLI |
| Alpha 2 | `vdmcp-uia`：Rust `IUIAutomation` 扫描 / 匹配 / 探针 / 语义动作 |
| Alpha 3 | `vdmcp-mcp`：stdio MCP Server，12 个 `vd_*` 工具 |
| Alpha 4 | `vdmcp-harness`：内置任务 Harness（`vd_task_*` MCP Server，作为 MCP 客户端驱动 `vdmcp-mcp`） |
| Alpha 5 | Electron 监视台（PrimaFrame Quantum on Electron + React 19 + Sails 设计系统 + Lucide） |
| Alpha 6 | 监视台任务台——内嵌 `vdmcp-harness`（`vd_task_*`）：计划运行、单步、状态、截屏、关闭 |
| Alpha 7 | 跨会话 `vd_attach`：监视台从左栏附着 Harness 任务桌面，在主舞台预览并人工接管 |
| Alpha 8 | 监视台 UI 重做：窄侧栏、全幅主舞台、底部停靠区、按需操作抽屉、`Ctrl K` 命令面板；去掉点阵底、徽章、胶囊与彩色状态点 |
| Alpha 9 | 分发与传输：electron-builder 打包（NSIS / AppImage / dmg 配置）、内置 Rust 二进制、白底 Lucide `monitor` 图标；`vdmcp-mcp --http` Streamable HTTP（会话、仅本机 `Origin`、可选 Bearer token） |
| Alpha 10 | 监视台实时刷帧（默认开、持久化、1.2 秒间隔）、自定义命名 `vdmcp-<name>` 桌面可经 `vd_attach` 跨会话附着、过滤 Windows 输入法 / 输入指示器辅助窗口 |
| Alpha 11 | 内置 Harness 支持 Streamable HTTP（`vdmcp-harness --http`，默认 `127.0.0.1:7332/mcp`，每会话独立任务表与独立 `vdmcp-mcp` 子进程），传输与 `vdmcp-mcp` 共享新 crate `vdmcp-http`（本次） |
| Alpha 12 | Harness 并行任务：一任务一 `vdmcp-mcp` 子进程、`vd_task_run {wait:false}` 后台计划、新增 `vd_task_wait`（超时 + 进度）、`vd_task_status` 进度快照、可取消的 `sleep` 与 `vd_task_close`（本次） |
| Alpha 13 | 监视台并行任务台：多任务列表、`vd_task_run {wait:false}` 后台提交 + 300 ms 轮询、实时进度条、按任务「取消并关闭」、任务截屏、失败路径同样执行烟测清理（本次） |
| Alpha 14 | Harness 自托管到私有 `lpDesktop`（Windows；`WinSta0\vdmcp-harness-<pid>`、继承 stdio 句柄回连控制面、kill-on-close Job、`--no-private-desktop`）；任务台：`vd_task_rename`（8 工具）、目标过滤 + 只看运行中、行内重命名、列表行失败步（`last_run.failed_step`）、并发上限 `max_running`；监视台 `backgroundThrottling: false`；烟测 `capturePage()` 重试（本次） |
| Alpha 15 | 任务台：状态筛选下拉框（`#vdmcp-task-filter-state`：全部状态 / 运行中 / 已完成 / 失败 / 未运行，与文本过滤、「只看运行中」叠加）与可编辑的运行时并发上限（`#vdmcp-max-running` + 应用 → 第 9 个 Harness 工具 `vd_task_set_max_running {max_running}` 1–16；本地校验「并发上限必须是 1–16 的整数」）；修复 `.input{width:100%}` 导致的溢出（`width:auto`）让并发上限控件留在视野内；并发测试时序更稳（本次） |
| Alpha 16 | 任务历史持久化：主进程 `task-history.cjs` JSON 存储（`<userData>/task-history.json`，原子写入、上限 50 条、签名去重、损坏文件可恢复、`VDMCP_MONITOR_HISTORY_FILE` 覆盖、smoke 默认写截图旁独立存储），冻结的 `window.vdmcp.history.{list,record,clear}` 桥 + 受信任来源 IPC，可折叠「历史记录」区（完成 / 失败 · 第 N 步 op / 已取消 · 文本 + 状态筛选 · 清空），结束运行自动记录、取消关闭补记；四进程 E2E `record → verify → verify-dark → clear` 覆盖 Windows 开发 / 打包 / 静默安装版，Linux 预置库 verify；单测 23/23（本次） |
| Alpha 17 | 历史失败原因 + 按天分组：Harness `last_run.failed_step.error`（同步 + 后台两条路径，截 300 字符）、存储 `sanitizeFailedStep` / `mergeFailedStep` 为 Alpha 16 旧记录回填原因（去重签名不变）、失败历史行展示 `.task-history-error`、历史按本地天分组（今天 / 昨天 / YYYY-MM-DD）、文本过滤匹配失败原因、快照增加 `error` / `day`；E2E 扩展（失败原因 + 今天分组 + 原因文本过滤），Windows 开发 / 打包 / 静默安装版，Linux 预置今天 + 昨天；单测 24/24（本次） |
| Alpha 18 | 历史导出（JSON / CSV）：历史区纯文字按钮经受信任 IPC 写出整份存储（与筛选无关，CSV 带 BOM + CRLF + RFC 4180 转义，文件名唯一，行内结果提示）；`vdmcp-http` 的 `GET /mcp` SSE（`EventHub` / `EventSink`、`: connected` / `: keep-alive`、409 / 406 / 400 / 404、DELETE 关流、无重放）；Harness 推送 `notifications/vdmcp/task`（started / running / progress 带 step / finished / renamed / closed）与 `notifications/vdmcp/cap`；`verify-harness-sse.mjs`；Windows 开发 / 打包 / 静默安装版 + Linux verify 与导出校验；npm 28/28、Rust 51 项测试（本次） |
| Alpha 20 | 监视台消费 Harness SSE（推送优先）：`HarnessHttpClient` 走随机回环端口 Streamable HTTP + 每次启动随机 Bearer token，`GET /mcp` SSE 同会话重连（100 ms → 2 s 退避），清洗后的 `task` / `cap` / `link` 事件经 `vdmcp:harness:event` 转发，冻结 `harness.subscribe` + `harness.state`（晚挂载链路补齐），`TaskPanel` 推送驱动 + 终态结算去重、运行中每 5 s 对账、仅断线时回退 300 ms 轮询；新增 7 个 Node 单测（35/35）、真实任务 + cap 推送 E2E prelude、Linux 开发/打包与 Windows 开发/打包证据、9/9 旧 prelude 回归 |
| Alpha 21 | 稳定性与安全加固：`vdmcp-http` 会话上限 64 + 256 槽 SSE 有界队列（队满丢最新帧、不摘流）；Harness 上限（32 任务、256 计划步、200 字符目标、每任务保留最近 100 条步骤记录，累计计数 + `last_error`）；Electron `policy.cjs` 精确主 frame URL/origin 校验、`app.enableSandbox()`、拒绝 webview / 弹窗 / 重定向 / 权限、移除 `shell.openExternal`；stdio 单行 16 MiB、HTTP 响应 16 MiB、SSE 缓冲 4 MiB、启动行 64 KiB、历史存储 2 MiB 上限；CI 只读权限 + 并发控制 + 两个 job 都用 Node 22 跑 `npm ci/test/build`；npm 42/42、Linux 56 / Windows 44 项 Rust 测试；修复 Windows `--no-sandbox` 烟测崩溃；Linux + Windows 开发/打包证据 |
| Alpha 22 | 发布收尾：版本 `26.0.0-alpha.22`；Windows `verify-win-signing.ps1` 报告/门禁、`silent-install-smoke.ps1` + `prelude-release-env.js`；静默安装 → 已安装副本 env 烟测 → 静默卸载全过（`ok: true`，20/20 项检查）；Linux + Windows 打包与 env 证据；Authenticode 签名仍因缺少受信任证书阻塞（4/4 `NotSigned`，门禁返回 1） |
| Alpha 23 基线 | GitHub `macos-latest`（`macos-26-arm64`，macOS 26.7.3）新增 macOS CI job：release 构建、工作区测试 50 项、监视台 42/42 + 构建、未签名 `--dir` 应用打包与打包版 env 烟测（`ok: true`、`platform: darwin`、`packaged: true`）；macOS 下命令面板提示改为 `⌘ K`；桌面后端仍仅 Windows（macOS stub 返回 `unsupported`） |
| Alpha 24 | macOS 共享桌面后端：`vdmcp-core` 注册表 + CGWindowList + `screencapture -l` + 带窗口寻址的 `CGEventPostToPid` 输入；`vdmcp-uia` AXUIElement 树（AXPress / AXValue）；`build.rs` 用 swiftc 编译嵌入 AppKit 探针；`doctor` 报告后端 + TCC，`desktop macos-smoke`（必需检查不依赖 TCC，截屏 / AX / 输入为 TCC 门控）；CI macOS job 运行二者并上传 `macos-desktop-smoke`；runner（macOS 26.7.3）上全部通过（6/6 必需项 + 截屏 579 色 + AX 5 控件 / AXPress / 设值 + 点击与键入后标题更新）；版本 `26.0.0-alpha.24` |
| Alpha 25 | macOS 端到端：`Desktop::launch` 增加回收线程（kill 后不残留僵尸）；AppKit 探针记录 `key <keyCode>` 并轮询 Edit 字段（AX 设值也记录 `edit <value>`）；`desktop mcp-smoke`（18/18 项：握手、13 个工具、open/launch/windows、截屏 PNG 图像块、scan/find、invoke → `Count: 1`、勾选框、set_value、点击/文本/回车 → `key 36`、非法窗口拒绝、关闭）与 `desktop harness-smoke`（12/12 项：任务启动、launch/windows 步骤、`shared_desktop_visible`、截图写入 out_dir、17 步计划 17/17、状态 19/19、非法步骤拒绝、关闭并杀掉目标）在 GitHub macOS runner 上全部 PASS；CI macOS job 运行二者并上传 `macos-e2e-smoke`；版本 `26.0.0-alpha.25` |
| Alpha 25+ | macOS 真机验证（面向用户应用的 TCC 授权、DMG、Developer ID 签名与公证）；macOS 上补测 `vd_attach` 跨会话附着、`--http` 方式 MCP、打包版监视台端到端驱动桌面；取得受信任 Authenticode 证书后重签 Windows 安装包并让 `verify-win-signing.ps1 -RequireValid` 通过；可选的自定义 Harness 宿主桌面名称 / 复用 |

## 许可

**AGPLNC-3.0** — GNU AGPL-3.0 加上 Anthropic 排除条款，全文见 [LICENSE](LICENSE)。SPDX：`LicenseRef-AGPLNC-3.0`。属于 source-available 的强著佐权许可，不是 OSI 认可的开源许可。