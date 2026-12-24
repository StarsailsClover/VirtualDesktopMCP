# Alpha 17 — 任务历史：失败原因与按天分组

- 日期：2026-12-24
- 版本：`26.0.0-alpha.17`（分支 `v26.0`）
- 范围：Harness `last_run.failed_step.error`、历史存储的失败原因清洗 / 回填、任务台历史行展示失败原因并按本地日历天分组（今天 / 昨天 / YYYY-MM-DD）、筛选匹配失败原因、跨进程 E2E 与打包验证。
- 相关提交：`9bf2146`（代码 + 单测 + Linux 预置库验证证据）；Windows 真机 / 打包 / 安装证据与文档在其后一次提交。

## 1. 目标与取舍

Alpha 16 的历史行只显示「失败 · 第 N 步 op」，看得出是哪一步，却看不出**为什么**失败：用户仍要回到活动任务或日志里找 `no control shows text …` / `unknown step op …`。同时所有历史行平铺在一起，跨天后滚下去只剩 `MM-DD HH:mm`，扫读成本高。

Alpha 17 是历史区的一次小步打磨：

- **失败原因来自 Harness 的真实错误**，不是前端二次猜测：`FailedStep` 在构造时同时记录 `error`（同步与后台两条路径都记录第一个失败步），随 `last_run.failed_step.error` 经 `vd_task_status` / `vd_task_wait` 返回；摘要中 trim 并截到 300 字符，避免把超长 MCP 错误塞进列表快照。
- **兼容 Alpha 16 的旧记录**：旧历史文件里 `failed_step` 只有 `{index, op}`；加载时补 `error: null`，该行退化为只显示失败步（与 Alpha 16 完全一致），重复看到同一运行时回填新到的 `error`，不新增条目。
- **按本地日历天分组**（今天 / 昨天 / `YYYY-MM-DD`），不引入第三方日期库；分组只影响展示，数据仍按 `recorded_at` 最新在前。
- 继续遵循 Sails 设计语言：纯文字、hairline、无卡片 / 胶囊 / 徽章 / 彩点；危险色仍只用于「失败 · 第 N 步 op」这一行，失败原因用三级墨色、最多两行截断（`title` 保留全文）。

## 2. Harness：`last_run.failed_step.error`

- `crates/vdmcp-harness/src/lib.rs`
  - `FailedStep` 增加 `error: String`；`to_json()` 输出 `{ index, op, error }`。
  - 新增 `summarize_failed_error(Option<&str>) -> String`：trim 后按字符（非字节，中文安全）截到 `MAX_FAILED_ERROR_CHARS = 300`；`None` 得空串。
  - 同步 `vd_task_run` 与后台 worker `run_plan_in_background` 两处构造失败步时都传入 `outcome.error`；`summary_json()` 自然带出 `error`（`vd_task_status` 单任务 / 列表、`vd_task_wait`）。
  - 其余行为不变：只有第一个失败步被记录；取消运行不会伪造失败步；后续成功运行把 `failed_step` 清空。
- 集成测试 `crates/vdmcp-harness/tests/parallel_tasks.rs::status_list_exposes_last_run_and_failed_step`：列表行与同步失败断言 `failed_step.error` 含 `unknown step op`。

## 3. 历史存储 `monitor/electron/task-history.cjs`

- `sanitizeFailedStep(raw)`：`{ index, op, error }`；`error` 经 `cleanText(..., MAX_ERROR = 300)`，缺失 / 非字符串 / 空串 → `null`。旧 Alpha 16 记录因此可无损加载。
- `entryKey()` **保持不含 error**（仍是 `desktop|task_id|ms|executed|total|ok|cancelled|index:op`），保证 Alpha 16 记录在重录时能被识别为同一次运行而不是新增一条。
- 新增并导出 `mergeFailedStep(prev, next)`：同 `index` + `op` 时取新 `error`（为空则保留旧 `error`）；重复记录同一运行时 `failed_step = mergeFailedStep(prev.failed_step, entry.failed_step)`，实现旧记录回填；`ok` / `cancelled` 运行一律强制 `null`。
- 单条记录字段变为 `{ id, task_id, goal, desktop, ok, cancelled, executed, total, ms, failed_step: {index, op, error} | null, recorded_at }`；文件形状仍是 `{version:1, entries}`，无需迁移版本号。

## 4. 渲染层（`TaskPanel.tsx` / `types.ts` / `app.css`）

- `TaskFailedStep` 增加可选 `error?: string | null`。
- `pastRowState()` 文案不变（`完成 x/y` / `失败 · 第 N 步 op` / `已取消 x/y`）。
- 历史行在有失败原因时追加一行 `.task-history-error[data-history-error]`（`title` 为全文，两行截断）。
- 新增 `pad2 / dayKeyOf / dayLabel / groupPastByDay`：
  - `dayLabel(ts, now)` 以本地零点差计算，`0 → 今天`、`1 → 昨天`、其余 `YYYY-MM-DD`；
  - `groupPastByDay(entries)` 按 `recorded_at` 的本地日分组，保持最新在前的顺序；
  - 渲染结构：`.task-history-list[role=list]` → `.task-history-group[role=presentation]` → `.task-history-day[role=presentation][data-history-day]` + 行；
  - 样式 `.task-history-day`（10.5px 三级墨色、细字距）与 `.task-history-error`（11px 三级墨色、两行截断）；行内边距微调，不加任何装饰。
- 文本过滤（`visiblePast`）同时匹配 `goal / task_id / desktop / failed_step.error`：输入 `no control shows text` 可筛出对应失败记录；`已完成` / `失败` 状态桶逻辑不变（取消仍归失败桶）。
- `TaskSnapshotHistoryItem` 增加 `error` 与 `day`；快照 `task.history[]` 带出 `error`、`day` 供 E2E 断言。
- 活动任务列表行（`.task-item-state`）保持 Alpha 14 的紧凑文案不变。

## 5. 测试

- `monitor/tests/task-history.test.mjs` 新增 1 个用例（共 7 个，`npm test` 24/24）：
  - `failed_step.error` 去空白并截到 300 字符；
  - 手写 Alpha 16 旧记录（无 `error`）加载得 `error: null`；
  - 重复记录同一运行回填 `error`，保留原 `id` 与 `recorded_at`，`added:false`；
  - 非字符串 `error` 清成 `null`。
- `prelude-task-history-e2e.js`（`record / verify / verify-dark / clear`）：
  - `record`：B 行必须包含 `no control shows text`，`errorTexts().length === 1`，存在 `今天` 分组；
  - `verify*`：从磁盘恢复后同样断言失败原因、`今天` 分组与唯一 error 行；新增「文本过滤 = `no control shows text` → 仅历史 B」步骤；返回 `days` / `errors`；
  - `clear`：不变（清空后行、面板、`history.list()` 与磁盘文件都没了）。
- Rust：`cargo test --workspace` 全绿（core 7、harness 8 + 11、vdmcp-http 7、vdmcp-mcp 10、vdmcp-uia stub 6）。

## 6. 验证证据（`docs/evidence/alpha17/`）

### 6.1 Linux VM（xvfb，Electron 45.8.2）

- 开发版：`xdg` 预置两条历史（B 为今天且带 `error: no control shows text "Alpha16-不存在的控件文本"`；A 为昨天），`xvfb-run -a node scripts/smoke.mjs --prelude scripts/prelude-task-history-e2e.js --target linux-verify --mode verify --out docs/evidence/alpha17/linux-history-verify.png`，`ok:true`：
  - `restored.days = ["今天","昨天"]`，`restored.errors = ["no control shows text \"Alpha16-不存在的控件文本\""]`；
  - 失败 / 已完成 / 历史 A / 失败原因文本四种筛选、折叠展开均通过。
- 打包版：`monitor/release/linux-unpacked/virtualdesktopmcp --no-sandbox` + 同一 prelude（`packaged-linux-history-verify.*`），`ok:true`，恢复同样两行两组。
- 版本与体积：`cargo build --workspace --release` 产出 `26.0.0-alpha.17`；`npm run dist:linux` 产出 AppImage `127,335,445 B`；`linux-unpacked` 74 文件、`du -sb` `291,144,794 B`、文件大小和 `291,128,410 B`（内置 `vdmcp-harness` `826,136 B`、`vdmcp-mcp` `2,187,800 B`，`--version` 均为 alpha.17）。
- Linux 目标程序 `vdmcp-target.exe` 仅 Windows，故录制阶段以预置库代替；真实带 error 的录制在 Windows 完成。

### 6.2 Windows 11 真机（Windows 当前仓库）

- 构建：`cargo build --workspace --release`（默认 Rust stable MSVC 1.95）成功，`vdmcp-harness.exe` / `vdmcp-mcp.exe` 报 `26.0.0-alpha.17`；`monitor` 下 `npm test` 24/24、`npm run build` 成功。
- 开发版四进程 E2E（`VDMCP_MONITOR_HISTORY_FILE=%TEMP%\vdmcp-a17-history.json`，`VDMCP_HARNESS_SERVER` / `VDMCP_MCP_SERVER` 指 release 二进制），每阶段独立 Electron + 独立 Harness：
  - `state-history-record.*`：`ok:true`；A 完成 3/3；B `失败 · 第 2 步 expect` + 真实错误 `no control shows text "Alpha16-不存在的控件文本"`；`days:["今天"]`、`errors` 一条。
  - `state-history-verify.*`（浅色）与 `state-history-verify-dark.*`（深色）：全新进程零活任务，恢复 2 行 + 今天分组 + 失败原因；失败 / 已完成 / 历史 A / 失败原因文本筛选、折叠展开全过。
  - `state-history-clear.*`：清空后 `count:0`、`listed:0`、磁盘文件已删除。
- 回归：9 个旧 prelude 全部 exit 0 且 `ok:true`（`regression-summary.json`）。
- Windows 打包：`npx electron-builder --win --config.electronDist=node_modules/electron/dist`（`CSC_IDENTITY_AUTO_DISCOVERY=false`）exit 0；setup `122,568,017 B`；`win-unpacked` 79 文件 / `378,690,405 B`（内置 `vdmcp-harness.exe` 807,936 B、`vdmcp-mcp.exe` 2,260,480 B，`--version` 均为 alpha.17）；`packaged-win-env.*` 报 `appVersion 26.0.0-alpha.17`、`electron 45.8.2`、`packaged:true`。
- 打包版：`packaged-history-record/verify/clear.*` 各自 exit 0 / `ok:true`（独立存储 `%TEMP%\vdmcp-a17-history-packaged.json`；清空后文件不存在）。
- 静默安装版：`setup.exe /S /D=%TEMP%\vdmcp-a17-install` exit 0；`installed-history-verify.*` 读取打包录制得到的真实两历史（B 今天 + error、A 今天）`ok:true`；`Uninstall VirtualDesktopMCP.exe /S` exit 0，安装目录移除、残留进程 0。
- 详见 `docs/evidence/alpha17/README.md`。

## 7. 未做 / 下一步

- 历史导出（JSON / CSV）尚未提供；如需要可作为后续小版本。
- SSE 流式 / 服务端主动消息、代码签名与 macOS 验证仍留待后续。