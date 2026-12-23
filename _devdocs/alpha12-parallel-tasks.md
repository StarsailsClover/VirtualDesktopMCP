# Alpha 12 — Harness 并行任务：一任务一子进程、后台计划与 `vd_task_wait`

> 版本：`26.0.0-alpha.12` ・ 日期：2026-12-23 ・ 许可证：AGPLNC-3.0

Alpha 11 让 Harness 支持了 Streamable HTTP，但一个 `Harness` 里所有任务仍共用同一个 `vdmcp-mcp` 子进程和同一条控制管道：一次 `vd_task_run` 同步跑完整个计划，期间其它任务只能干等，长 `sleep` 也无法取消。Alpha 12 把 Harness 改成**每个任务独占一个 `vdmcp-mcp` 子进程**，并加入 `vd_task_run {wait:false}` + `vd_task_wait`，让多个任务真正并行，同时保持同步调用完全向后兼容。`vdmcp-mcp`（13 工具）与监视台 UI 结构不变。

## 1. 数据模型（`crates/vdmcp-harness/src/lib.rs`）

- `Harness` 不再持有共享 `client`，改为 `tasks: Vec<Arc<TaskCell>>`。
- `TaskCtx { client: McpClient, task: Task }`；`TaskCell` 持有 `slot: Mutex<Slot { ctx: Option<TaskCtx>, running: bool }>`、`done: Condvar`、`cancel: AtomicBool`、`view: Mutex<TaskView>`。
- `TaskView` 是给 `vd_task_status` / 列表读的只读快照：`desktop/state/pid/window/shots/step_count/ok_count/failed_count/last_error/history/running/current_op/executed/total/last_run`。
- `RunSummary { ok, cancelled, executed, total, steps, ms }` 存进 `view.last_run`；同步与后台运行都会写。
- 工具函数统一走 `take_ctx()` / `put_ctx()` / `publish()` / `wait_idle(timeout)`，避免多把锁之间的顺序问题。
- `vd_task_start` → `spawn_inner()`：`McpClient::spawn` + `initialize`（校验 `serverInfo.name == "vdmcp-mcp"`）+ `vd_open`，桌面名 `vdmcp-<子进程 pid>-<n>`。`vd_task_status {}` 仍不触发任何子进程启动。

## 2. 工具集与语义（`TASK_TOOLS` 6 → 7）

`vd_task_start`、`vd_task_run`、**`vd_task_wait`（新）**、`vd_task_step`、`vd_task_status`、`vd_task_screenshot`、`vd_task_close`。

### `vd_task_run {task_id, plan, continue_on_error?, wait?}`

- `wait` 默认 `true`，同步响应形状不变。
- `wait:false` 立即返回 `{ok:true, accepted:true, running:true, state:"running", executed:0, total, desktop, wait_tool:"vd_task_wait"}`，计划交给 `run_plan_in_background` 在后台线程执行；每步结束后刷新 view（`state:"running"`，步骤执行中 `current_op` 非空，`executed/total` 递增）；结束时写入 `last_run`、恢复 `state`（`open`/`closed`）、把 ctx 放回 slot、`running=false`、`notify_all`。结束后 `executed/total/current_op` 归零，最终数字看 `last_run`。

### `vd_task_wait {task_id, timeout_ms?}`

- `timeout_ms` 缺省 30000，clamp 到 `MAX_WAIT_TIMEOUT_MS = 86_400_000`（24 h）；`0` 表示只查一次。轮询切片 `SLEEP_SLICE_MS = 25`。
- 超时：`isError:false, {ok:false, timed_out:true, running:true, state:"running", current_op, executed, total, desktop, timeout_ms}`。
- 完成：`{ok: run.ok, task_id, timed_out:false, running:false, ran:true, cancelled, executed, total, steps, desktop, pid, window, state, ms}`，`isError = !run.ok`。
- 空闲且从未跑过计划：`{ok:true, ran:false, timed_out:false, running:false, desktop, pid, window, state}`；空闲但有上次运行结果（含同步 run）：直接返回该摘要。
- 未知任务 / 非法 `timeout_ms`：工具错误。

### 并发保护

后台计划运行期间，`vd_task_step` / `vd_task_run` / `vd_task_screenshot` 返回工具错误 `"task <id> is running a plan in the background; wait for it with vd_task_wait or cancel it with vd_task_close"`。`vd_task_status` 只读快照，永不阻塞。

### 取消与清理

- `exec_step` 新增 `cancel: Option<&AtomicBool>`（同步调用传 `None`）；`sleep` 走 `sleep_cancellable(ms, cancel)`，25 ms 分片，返回 `(slept_ms, interrupted)`，步骤结果仍为 ok（`{slept_ms, cancelled}`）。
- worker 在每步前/后和结束时检查取消标志，传播 `cancelled:true, all_ok:false`。
- `vd_task_close`：取消运行中的计划 → `wait_idle(None)` 等在途步骤结束 → 用该任务自己的 client 调 `vd_close_desktop {kill_processes:true}` → 移除任务 → drop client（kill + wait 子进程）；返回新增 `cancelled_run: bool`。close 失败时恢复 ctx 并清除取消标志。
- `Harness::drop`（stdio EOF / HTTP `DELETE`）取消全部任务并等待，对 `state=="open"` 的任务逐个 `vd_close_desktop`，drop 各 client。

### 状态输出

- 单个任务 status 增加 `running/current_op/executed/total/last_run/history`。
- 任务列表项（`tasks[]`）增加 `running/current_op/executed/total`（`executed/total` 是真机 E2E 发现缺失后补的提交）。

## 3. 监视台（不改 UI 结构）

- `monitor/electron/main.cjs`：`TASK_OPS.run` 白名单加 `wait`；新增 `wait: { tool: "vd_task_wait", keys: ["task_id","timeout_ms"], timeoutMs: 120000 }`。
- `monitor/src/types.ts`：`TaskInfo` / `TaskStatusResult` 增加 `running/current_op/executed/total/last_run`（可选）；`TaskRunResult` 增加 `accepted?/running?`、`steps?` 变可选。

## 4. 测试与验证

- **Linux 集成测试** `crates/vdmcp-harness/tests/parallel_tasks.rs`（`#![cfg(unix)]`，即生成 python3 假内层 MCP server，记录各自 PID 并把它嵌进桌面名 `vdmcp-fake-<pid>-<n>`）：两任务并行（sleep 重叠、墙钟明显小于串行）、运行中 status 显示 `running/current_op`、busy 拒绝、wait 超时后再次等待成功、close 取消长 sleep、每任务独立子进程 PID 且关闭后退出、同步 `vd_task_run` 与 `vd_task_wait` 兼容。多测试并行时新写脚本 exec 偶发 `Text file busy`，用全局 `FORK_LOCK` 串行化脚本写入与 `vd_task_start`。
- **VM（Linux）**：`cargo test --workspace` 全绿（core 7、harness 8 + 7、vdmcp-http 7、vdmcp-mcp 10、vdmcp-uia stub 6；集成测试连跑 3 遍稳定）；`npm run build` + `npm test` 17/17；release 两个二进制均 `26.0.0-alpha.12`；双端口 HTTP 冒烟 `docs/evidence/alpha12/linux-http-smoke.json` 13/13（mcp 13 工具、harness 7 工具含 `vd_task_wait`、空 status、未知任务 wait 报错、缺会话 400、DELETE 204 + 404、无残留进程）；AppImage `VirtualDesktopMCP-26.0.0-alpha.12-linux-x86_64.AppImage`（127,315,066 B，`linux-unpacked` 74 文件 291,088,177 B）；打包二进制 HTTP 冒烟 `packaged-linux-http.json` 13/13（端口 7371/7372）；`xvfb-run` 环境探测 `packaged-linux-env.*`：`packaged:true`、`appVersion 26.0.0-alpha.12`、`serverPath/harnessPath` 指向 `linux-unpacked/resources/bin`。
- **Windows 11 真机**：MSVC debug（1 min 19 s）与 release（2 min 46 s）；`cargo test -p vdmcp-harness -p vdmcp-core -p vdmcp-http` 全过（unix 集成测试跳过）；`npm run build` + `npm test` 17/17。
  - 并行 HTTP E2E（`docs/evidence/alpha12/win-http-live/report.json`，**34/34**）：启动行、无子进程、initialize、7 工具、空 status、两任务各自子进程 PID 与桌面名对应（24072→`vdmcp-24072-0`，28800→`vdmcp-28800-0`）、idle wait `ran:false`、提交延迟 17 ms / 46 ms、status 中两任务同时 `running` 且 `current_op=="launch"`、busy 三种拒绝、`wait` 120 ms 超时带进度、两计划各自 6/6 ok（2375 ms / 2244 ms，重叠判定 `bothMs < msA+msB-250`）、两张 4321 B PNG、结束后 status `open/step_count 6/ok_count 6/failed_count 0/last_run.ok=true`、同步 `vd_task_step`（7 步）与同步 `vd_task_run` 兼容、idle wait 返回上次同步 run、`wait` 超时后再次 wait 完成、`vd_task_close` 取消 30 s sleep 任务 C（36 ms，`cancelled_run:true`，steps 1）且其子进程退出、关 B 不影响 A 的子进程、`DELETE` 时有任务 D 在跑（84 ms 返回 204，复用 404，A/D 子进程均退出，harness 仍在）、无残留进程。首跑 33/34（列表项缺 `total`），补丁后 34/34，复跑仍 34/34。
  - 打包与安装：`VirtualDesktopMCP-26.0.0-alpha.12-win-x64-setup.exe` 122,461,292 B，`win-unpacked` 76 文件 378,440,173 B（内置二进制 alpha.12）；`packaged-http/` 与静默安装副本的 `installed-http/` 均 34/34，卸载后目录删除、无残留进程；`packaged-win-env.*`：`appVersion 26.0.0-alpha.12`、`packaged:true`。

## 5. Next layers

Harness 运行在 `lpDesktop` 上并回连、SSE 流式 / 服务端主动消息、代码签名与 macOS 验证、更多并行度调优（子进程上限、超时策略）。
