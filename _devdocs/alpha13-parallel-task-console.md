# Alpha 13 — 监视台并行任务台：多任务列表、后台运行、实时进度与取消

> 版本：`26.0.0-alpha.13` ・ 日期：2026-12-23 ・ 许可证：AGPLNC-3.0

Alpha 12 给 Harness 做了并行后端（一任务一 `vdmcp-mcp` 子进程、`vd_task_run {wait:false}`、`vd_task_wait`、可取消），但监视台「任务」标签仍然只认一个任务：开始新任务会禁用「开始任务」，运行计划用 `wait:true` 同步阻塞，看不到进度也取消不了。Alpha 13 把这套能力接到 Electron 监视台上：任务标签变成**任务台**——列表里的多个任务并存、选中哪个就操作哪个、后台运行、300 ms 轮询进度、按任务取消并关闭。Rust 侧只改了版本号（`Cargo.toml` / `Cargo.lock`），`vdmcp-mcp`（13 工具）与 `vdmcp-harness`（7 工具）行为与 Alpha 12 完全一致。

## 1. 任务台行为（`monitor/src/components/TaskPanel.tsx`）

- **多任务列表**：`.task-list` 每任务一行（`data-action="task-select"`、`data-task-id`），显示目标、`task_id · desktop · step_count 步` 与状态；选中态只有左侧 2px accent 边 + 浅背景，运行中只显示「运行中 executed/total · current_op」，不新增徽章/胶囊/彩点。`开始任务` 不再在已有任务时禁用：点击后创建新任务并选中它，原任务保留。
- **后台运行**：`运行计划` 走 `vd_task_run {wait:false}`；返回 `accepted:true` 后清空上一次的 `lastRun / lastStep / shot / cursor`，乐观把该任务标成 `running:true, state:"running", executed:0, total:plan.length`，日志写「已提交后台运行」。
- **进度轮询**：存在运行中任务时每 `POLL_INTERVAL_MS = 300` 调 `vd_task_status {}` 合并列表；任务从运行→空闲的瞬间再取一次单任务 `status {task_id}` 拿 `last_run` + `history` 尾部，选中它则回填 `lastRun/cursor`，失败且非取消就显示错误 `计划在第 N 步（op）失败…`；日志区分完成 / 取消 / 失败。轮询只读快照，永不阻塞，也不会启动任何子进程。
- **进度条**：选中任务运行中时显示 `role="progressbar"`（`aria-valuemin/max/now`）与 4px 线性进度条，文案 `executed/total · current_op`；accent 只用于进度和选中。
- **运行中互斥**：`running` 时禁用 `下一步`、`任务截屏`、`运行计划`；`取消并关闭` 仍可用（调 `vd_task_close`），返回后按 `cancelled_run` 在日志区分「已取消运行并关闭」/「已关闭」。
- **切换 / 恢复**：`selectTask` 切换选中时清空 `lastRun/lastStep/shot/cursor/error` 并用单任务 `status` 的 `last_run + history` 水合；标签切换后重新挂载也可恢复已完成任务的上次结论。
- **旧钩子兼容**：`#vdmcp-task-goal`、`#vdmcp-task-plan`、`[data-action=task-start|task-run|task-step|task-status|task-shot|task-close]`、`.task-runline(.is-ok/.is-err)`、`.task-error`、`.task-shot`、`.task-history/.task-hist-row` 全部保留；`window.__VDMCP_SMOKE__()` 的 `task` 快照保留原字段，新增 `running/current_op/executed/total/running_count/tasks[]`（`App.tsx` 只改了 `tasks` 映射加这四个字段）。
- **样式**（`monitor/src/styles/app.css`）：`.task-list` / `.task-item`（goal/state/meta 三区 grid、hairline 分隔、`:focus-visible` accent 轮廓）、`.task-progress-track/fill/text`，沿用 Sails 令牌。

## 2. 烟测清理补丁（`monitor/electron/main.cjs`）

把烟测收尾的「先关 Harness 任务、再关本会话桌面、停客户端」抽成 `smokeCleanup()`，成功和失败路径都调用。之前 prelude 抛错时直接 `app.exit(1)` 跳过清理，Windows 真机上曾留下一个跑在任务桌面里的 `vdmcp-target.exe`（已按 PID 精确结束）；修复后 E2E 中途失败也不会留进程。

## 3. 真机 E2E（`monitor/scripts/prelude-tasks-parallel-e2e.js`，入库）

全部通过真实 DOM 点击（`smoke.mjs --prelude ... --target ...\vdmcp-target.exe --mode light|dark`），流程：

1. 建任务 A、B（两行，桌面不同、`task_id` 不同）。
2. 选中 A 点「运行计划」→ `wait:false` 返回后仍 `running`；选中 B 再点「运行计划」→ `running_count == 2`，两行都是「运行中 0/6 · launch」，进度条在，`下一步`/`任务截屏` 已禁用、`取消并关闭` 可用。
3. 等两个后台计划都结束：各 6/6（launch → sleep 700 → scan → find → act invoke → expect "Count: 1"），`step_count 6 / failed_count 0`。
4. 分别选中 A、B：结论行「6/6 步 · 全部通过」，各点「任务截屏」拿到 480×320 PNG。
5. 建任务 D（`sleep 8000`）并后台运行 → 点「取消并关闭」→ 列表回到 2 行、日志出现「已取消运行并关闭」。
6. 最终画面：建任务 C（`launch` + `sleep 6000`），后台运行到 `1/2 · sleep`（进度条 50%）后返回，由 smoke 截图并清理。

## 4. 测试与验证

- **VM（Linux）**：`npm run build`、`npm test` 17/17；`cargo test --workspace` 全绿（core 7、harness 8 + 7、vdmcp-http 7、vdmcp-mcp 10、vdmcp-uia stub 6；Rust 无逻辑改动，仅版本号）；Linux release 构建后 `vdmcp-mcp` / `vdmcp-harness --version` 均 `26.0.0-alpha.13`；重打 AppImage `VirtualDesktopMCP-26.0.0-alpha.13-linux-x86_64.AppImage`（127,315,100 B；`linux-unpacked` 74 文件，`du -sb` 291,095,030 B，内置 `vdmcp-mcp` 2,187,800 B / `vdmcp-harness` 802,808 B，均报 alpha.13）。
  - 注意：`electron-builder` 只是打包 `target/release` 现成二进制，不会替你重编 Rust；首次打包前必须先 `cargo build --release`，否则包里仍是旧版二进制（本轮靠版本校验抓到过一次）。
  - HTTP 冒烟（release 双端口 7361/7362）：`docs/evidence/alpha13/linux-http-smoke.json` 13/13；打包版（7371/7372）：`packaged-linux-http.json` 13/13（mcp 13 工具、harness 7 工具含 `vd_task_wait`、空 status、未知任务 wait 报错、缺会话 400、DELETE 204 + 复用 404、无残留进程，且 `serverInfo.version` 均为 `26.0.0-alpha.13`）。
  - `xvfb-run` 环境探测 `packaged-linux-env.*`：`packaged:true`、`appVersion 26.0.0-alpha.13`、`serverPath/harnessPath` 指向 `linux-unpacked/resources/bin`。
- **Windows 11 真机**：`cargo +stable-x86_64-pc-windows-msvc build --workspace`（46 s）与 `--release`（3 min 59 s）。`npm run build` 后真机开发版 E2E：
  - 浅色 / 深色各一遍均 `ok:true`：两任务并行 `running_count 2`（`0/6@launch` ×2）、`6/6+6/6`、A/B 截图 480×320、取消 D（93 ms / 98 ms）后列表 2 行且日志有「已取消运行并关闭」、最终 C 为 `1/2 · sleep`（3 行、1 个运行中）；快照 `version 26.0.0-alpha.13`。
  - 旧 prelude 回归 6/6：`prelude-live-e2e`、`prelude-attach-e2e`、`prelude-palette-e2e`、`prelude-task-e2e`、`prelude-task-branches-e2e`、`prelude-e2e`（首跑在「窗口出现且已截屏」偶发超时，重跑通过；其余一次通过），日志与截图在 `docs/evidence/alpha13/regression/`。
  - 打包：`VirtualDesktopMCP-26.0.0-alpha.13-win-x64-setup.exe` 122,462,958 B；`win-unpacked` 76 文件 / 378,447,014 B（`resources/bin/vdmcp-mcp.exe` 2,260,480 B、`vdmcp-harness.exe` 754,176 B）。打包版 exe 跑并行任务台 E2E `ok:true`（取消 D 85 ms，最终 3 任务 / 1 运行中，`version 26.0.0-alpha.13`）；`packaged-win-env.*`：`packaged:true`、`appVersion 26.0.0-alpha.13`。静默安装 `/S /D=%TEMP%\vdmcp-a13-install` 后已安装副本跑同一 E2E `ok:true`（3 任务 / 1 运行中，alpha.13）；静默卸载退出 0、目录移除、无残留 `vdmcp-*` 进程。

## 5. 证据

`docs/evidence/alpha13/README.md` 列出全部文件（浅色/深色真机、打包版、安装版、6 个回归、Linux HTTP 与 env 探测）。

## 6. Next layers

Harness 运行在 `lpDesktop` 上并回连、SSE 流式 / 服务端主动消息、代码签名与 macOS 验证、任务台后续可做的：任务重命名/过滤、错误计划在列表行直接标出失败步、并发上限与取消单步超时。