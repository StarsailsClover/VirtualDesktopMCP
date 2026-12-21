# Alpha 6 — 监视台任务台（`vd_task_*` 接入）

<!-- GitHub@StarsailsClover -->

日期：2026-12-21 ｜ 版本：`26.0.0-alpha.6` ｜ 提交：`afc499d`（代码）+ 本文档/证据提交

## 目标

Alpha 5 的 Electron 监视台只能操作**它自己**拉起的 `vdmcp-mcp`（12 个 `vd_*` 工具）。
内置的 `vdmcp-harness`（`vd_task_start/run/step/status/screenshot/close`）已经能用 CLI 的
`harness-smoke` 驱动，但人在监视台里没法“看着它干活”。Alpha 6 的目标：在监视台里加一个
**任务台**，把六个 `vd_task_*` 工具接进来，让人在同一个窗口里开始任务、跑声明式计划、单步、
看状态、看任务截屏、关闭任务。

## 结构

```text
renderer (TaskPanel.tsx)
  → window.vdmcp.task(op, args)          [preload.cjs, 冻结桥新增 task]
  → IPC "vdmcp:task"                     [main.cjs, isTrustedSender 校验]
      TASK_OPS 白名单 6 个 op，参数键逐个过滤
  → getHarness() 懒启动                  [resolveHarnessPath + --server <vdmcp-mcp>]
  → McpStdioClient(expectedServer:"vdmcp-harness", label:"vdmcp-harness")
  → vdmcp-harness.exe                    [stdio NDJSON JSON-RPC 2.0]
      → 内嵌第二个 vdmcp-mcp.exe（MCP 客户端）→ 私有桌面 / UIA / 截屏
```

### 两个 MCP 身份

`mcp-client.cjs` 的 `McpStdioClient` 之前只校验握手成功，不关心对方是谁。Alpha 6 起：

- `expectedServer`（默认 `vdmcp-mcp`）：握手后比对 `serverInfo.name`，不一致就拒单并杀掉子进程。
- `label`：诊断文案里用的名字（`vdmcp-mcp` / `vdmcp-harness`）。
- `env`：子进程环境覆盖（本轮暂未用作覆盖，仅保留能力，测试里可用于隔离 `$VDMCP_HARNESS_SERVER`）。
- 默认 `clientVersion` 升到 `26.0.0-alpha.6`（`main.cjs` 传 `app.getVersion()`）。

`resolveHarnessPath` 与 `resolveServerPath` 同构：`$VDMCP_HARNESS_SERVER` → `target/release` →
`target/debug`。harness 启动参数 `--server <resolveServerPath()>` 保证它内嵌的 `vdmcp-mcp`
与监视台自己用的是同一份二进制（同一版本）。

### `vdmcp:task` 白名单

| op | 工具 | 允许的参数键 | 超时 |
|---|---|---|---|
| `start` | `vd_task_start` | `goal`, `desktop`, `out_dir` | 60 s |
| `run` | `vd_task_run` | `task_id`, `plan`, `continue_on_error` | 240 s |
| `step` | `vd_task_step` | `task_id`, `step` | 90 s |
| `status` | `vd_task_status` | `task_id` | 30 s |
| `screenshot` | `vd_task_screenshot` | `task_id` | 60 s |
| `close` | `vd_task_close` | `task_id` | 30 s |

未知 op 直接拒绝；参数里不在表内的键被丢弃。渲染层仍然碰不到任意 MCP 方法。

### 进程清理

- smoke 结束：先用 harness 的 `vd_task_status` 列出所有任务，对每个任务调 `vd_task_close`；
  再用监视台自己那个 client 的 `vd_status` / `vd_close_desktop` 兜底（Alpha 5 的清理路径）；
  最后 `stopClients()`（停 harness + 停 monitor client）。
- `before-quit` 也调用 `stopClients()`。
- Windows 真机实测：两次运行后 0.5 s 内进程计数一度为 2，2 s 后为 0，无 `electron` / `vdmcp*` /
  `vdmcp-target` 残留。

## 任务台交互（`TaskPanel.tsx`）

状态自持在面板内：`goal`、`planText`、`task`（`TaskStatusResult`）、`lastRun`、`lastStep`、`shot`、
`cursor`、`busy`、`error`；通过 `getTaskSnapshot()` 暴露给 `window.__VDMCP_SMOKE__.task`。

| 控件 | `data-action` | 行为 |
|---|---|---|
| 目标输入 | `#vdmcp-task-goal` | 传给 `vd_task_start.goal` |
| 计划文本 | `#vdmcp-task-plan` | JSON 步骤数组；解析失败给出行内错误 |
| 开始任务 | `task-start`（primary） | `start({goal})` → 立刻 `status({task_id})` |
| 运行计划 | `task-run` | 解析计划 → `run({task_id, plan})`；harness 以 `isError` 返回 JSON 时解析出载荷并显示“卡在第 N 步” |
| 下一步 | `task-step` | 取 `plan[cursor]` → `step({task_id, step})`，cursor 前进 |
| 刷新状态 | `task-status` | `status()`；未持有 task_id 时取列表首个并恢复 |
| 任务截屏 | `task-shot` | `screenshot({task_id})` → 面板内 PNG 缩略图 + 保存路径 |
| 关闭任务 | `task-close` | `close({task_id})` → 清空本地状态 |

展示区：状态条（任务号 / 状态 / 桌面 / 步骤·成功·失败 / 窗口句柄 / pid）、运行结论行
`.task-runline`（`is-ok` / `is-err`）、截屏 `.task-shot`、历史表 `.task-history`（序号 / op /
耗时 / 成功·失败）。所有任务动作同时 `onLog` 写入共享的活动日志。

`WindowStage` 新增第三个标签「任务」（Lucide `ListChecks`，`data-action="tab-task"`），
`App.tsx` 的 `tab` 类型改为 `TaskTab = "controls" | "activity" | "task"`。

样式追加在 `src/styles/app.css` 末尾：`textarea.input`、`.task-pane`、`.task-row`、
`.task-plan`、`.task-actions`、`.task-error`、`.task-status` / `.task-chip`、`.task-runline`
（`.is-ok` / `.is-err`）、`.task-shot`、`.task-shot-meta`、`.task-history` / `.task-hist-row`、
`.task-empty`。沿用 Sails 令牌：强调色只给主按钮（开始任务）与在场/焦点状态；圆角与既有卡片
同心；等宽数字用于耗时/计数。

## 已验证 / 未验证

已验证（Windows 11 真机，Electron 45.8.2，125% 缩放）：

- `npm run build`、`npm test`（15/15）、`cargo build --workspace` 在 Windows 与 Linux VM 通过。
- 浅色 E2E：`tab:task` → 填目标与 6 步计划 → `task-start`（`task-1` / `vdmcp-34912-0`）→
  `task-run`（6/6，`ok:true`）→ `task-shot`（480×320）。截图可见运行结论行、任务截屏（`Count: 1`）、
  历史行 `#1 launch`、`#2 windows`。
- 深色 E2E：同流程后切到活动标签，3 条任务日志：任务截屏 480×320 / 任务计划完成 6/6 步 /
  任务 task-1 已开始（私有桌面 vdmcp-25300-0）。
- 无残留进程。

未在真机 E2E 覆盖（仅代码路径）：

- 「下一步」按钮（逐条 `vd_task_step`）。
- 未持有 task_id 时「刷新状态」从列表恢复任务。
- 任务失败分支（`run` / `step` 返回 `isError` JSON 时的解析与“卡在第 N 步”提示）。

## 已知边界

`vdmcp-mcp` 的 `vd_status` / `vd_windows` / `vd_*` 只认识**本进程** `Session.desktops` 里的桌面。
任务桌面由 harness 内嵌的 `vdmcp-mcp` 创建，监视台自己的 client 看不见它（实测 `vd_status`
返回 `selected_desktop: null, windows: 0`，刷新后仍为 0 个桌面）。因此原计划“任务完成后点刷新让
主舞台切到任务桌面”行不通，已从 E2E prelude 中移除：

- 左栏 / 主舞台继续展示监视台自身会话的桌面与窗口；
- 任务台在自己的面板里展示任务状态、截屏与历史；
- 跨进程桌面附着/共享留给后续 Alpha（例如让 harness 内嵌 server 暴露桌面名、监视台通过同一
  桌面名或共享 server 连接）。

## 复现命令（Windows PowerShell，cwd `monitor/`）

```powershell
npm run build; npm test
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-light.png `
  --prelude scripts\prelude-task-e2e.js --target ..\target\debug\vdmcp-target.exe --mode light --delay 3200
node scripts/smoke.mjs --out ..\docs\evidence\alpha6\live-task-dark.png `
  --prelude scripts\prelude-task-e2e.js --target ..\target\debug\vdmcp-target.exe --mode dark --delay 3200
```