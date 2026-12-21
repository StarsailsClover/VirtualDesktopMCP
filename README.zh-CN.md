# VirtualDesktopMCP

<!-- GitHub@StarsailsClover -->

**一个本地 MCP Server：给 Agent 一个独立于主桌面的私有 Windows 桌面（用户屏幕上看不见、不抢用户鼠标键盘），并内置一个在这个桌面里干活的 Harness。**

> 状态：**v26.0 Alpha 4**（桌面后端 + Rust 原生 UIA + stdio MCP Server + 内置任务 Harness + 自检 CLI）。许可：**AGPLNC-3.0**。

## Alpha 1 有什么

| crate | 作用 |
|---|---|
| `vdmcp-core` | Windows 桌面后端：建私有桌面对象（`CreateDesktopW`）、在它上面启动程序（`lpDesktop = WinSta0\<name>`）、枚举窗口、离屏截图（`PrintWindow(PW_RENDERFULLCONTENT)`）、向窗口投递输入（`PostMessageW`）、结束进程。非 Windows 目标返回 `Unsupported`。 |
| `vdmcp-uia` | UI Automation 层：Rust 原生 `IUIAutomation` 扫描（客户区裁剪）、移植自 PrimaPoint 的文本匹配（100 / 82+n / 68+n，最高分 ≥ 82 且领先 ≥ 6 才命中）、稳定性探针、语义动作（Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage 点击回退）、ValuePattern 读写、窗口签名。不使用 `FromPoint` / `WindowFromPoint`。 |
| `vdmcp-mcp` → 二进制 `vdmcp-mcp` | stdio MCP Server（换行分隔的 JSON-RPC 2.0）：`vd_status`、`vd_open`、`vd_list`、`vd_windows`、`vd_launch`、`vd_screenshot`（PNG 图像块）、`vd_scan`、`vd_find`、`vd_act`、`vd_input`、`vd_close`、`vd_close_desktop`。只接受属于受管虚拟桌面的窗口句柄；进程声明 PMv2 DPI 感知。 |
| `vdmcp-harness` → 二进制 `vdmcp-harness` | 内置任务 Harness：自己是一个 MCP Server（`vd_task_start`、`vd_task_run`、`vd_task_step`、`vd_task_status`、`vd_task_screenshot`、`vd_task_close`），同时是 `vdmcp-mcp` 的 stdio MCP 客户端。一个任务拥有一个私有桌面；`launch`、`find`、`act`、`input`、`expect` 等步骤都是通过调用 `vdmcp-mcp` 工具执行的。 |
| `vdmcpd` → 二进制 `vdmcp` | CLI：`vdmcp doctor`、`vdmcp desktop list`、`vdmcp desktop smoke`、`vdmcp desktop uia-smoke`、`vdmcp desktop mcp-smoke`、`vdmcp desktop harness-smoke`。 |
| `vdmcp-target` | 冒烟测试用的探针窗口（自绘色块 + 文字、记录点击/字符/按键、把输入同步进标题栏；另有 Button "Increment"、CheckBox "Enable me"、Static "Count: N"、Edit(id 101)）。 |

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

# MCP 冒烟：拉起 vdmcp-mcp，经 stdio 驱动一次完整会话（12 个工具），输出 mcp-report.json 与 mcp-screenshot.png
cargo run -p vdmcpd -- desktop mcp-smoke --server target\debug\vdmcp-mcp.exe --target target\debug\vdmcp-target.exe --out smoke-out

# Harness 冒烟：拉起 vdmcp-harness，开启任务，跑 17 步声明式计划，核对状态后关闭
cargo run -p vdmcpd -- desktop harness-smoke --harness target\debug\vdmcp-harness.exe --target target\debug\vdmcp-target.exe --out smoke-out
```

### 在 MCP 客户端里使用

注册一个 stdio 服务器，命令为 `vdmcp-mcp`（无参数）。典型会话：
`vd_open` → `vd_launch` → `vd_windows` / `vd_screenshot` / `vd_scan` → `vd_find` → `vd_act` → `vd_close` → `vd_close_desktop`。

### 或交给内置 Harness：`vd_task_*`

改为注册 `vdmcp-harness`（命令 `vdmcp-harness`，无参数；默认找同目录的 `vdmcp-mcp`，也可用 `$VDMCP_MCP_SERVER` 或 `--server <path>`）。它会拉起 `vdmcp-mcp` 并以 MCP 客户端身份与其通信。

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
vd_task_step  {task_id, step}               或一步一步驱动
vd_task_status / vd_task_screenshot / vd_task_close
```

步骤 op：`open`、`launch`、`windows`、`scan`、`find`、`act`、`input`、`screenshot`、`sleep`、`expect`、`close`、`close_desktop`。`expect` 种类：`text`、`toggle`、`value`、`log`（`file` + `contains`）、`last`（对上一步结果取点分 `path`，配 `equals` / `contains`）、`file_exists`。失败的步骤返回 `isError: true` 并附 JSON 观测；`vd_task_run` 遇到首个失败即停，除非 `continue_on_error: true`。

冒烟测试任一项不通过则退出码非 0。Linux/macOS 上工作区可编译、单测可跑，桌面操作返回 `unsupported`。

## 许可

**AGPLNC-3.0** — GNU AGPL-3.0 加上 Anthropic 排除条款，全文见 [LICENSE](LICENSE)。SPDX：`LicenseRef-AGPLNC-3.0`。属于 source-available 的强著佐权许可，不是 OSI 认可的开源许可。