# Alpha 15 — 任务台状态筛选 + 运行时并发上限（`vd_task_set_max_running`）

- 日期：2026-12-24
- 版本：`26.0.0-alpha.15`（分支 `v26.0`）
- 范围：`vdmcp-harness` 第 9 个工具 `vd_task_set_max_running`；监视台任务台状态下拉筛选 + 可编辑并发上限；CSS 溢出修复；真实 DOM E2E 与真机 HTTP E2E。
- 相关提交：`1cdf697`（核心 + 监视台 + 版本）、`4246a13`（CSS 溢出修复）。

## 1. 目标

Alpha 14 已把任务台做成并行控制台（多任务、后台运行、进度条、目标过滤、行内重命名、失败步标记），但并发上限 `max_running` 只能在启动 Harness 时用 `--max-running` / `VDMCP_HARNESS_MAX_RUNNING` 指定；任务多了以后列表变长，也只能靠文本过滤和「只看运行中」查找。Alpha 15 补上两点：

1. **运行时调并发**：不重启 Harness、不打断在跑任务，直接把上限改掉（1–16）。
2. **状态筛选**：任务台按 运行中 / 已完成 / 失败 / 未运行 过滤，与文本过滤、「只看运行中」叠加，并把上限编辑放进同一行。

## 2. Harness：`vd_task_set_max_running`

- `TASK_TOOLS` 8 → 9：`vd_task_rename` 之后、`vd_task_screenshot` 之前加入 `vd_task_set_max_running`。
- 参数 `max_running`：必须是整数且 `1..=16`（`DEFAULT_MAX_RUNNING = 4`、`MAX_RUNNING_LIMIT = 16`）。
  - 缺失 → 工具错误 `missing argument \`max_running\``
  - 非整数（`"2"`、`2.5`、`null`）→ `argument \`max_running\` must be an integer`
  - 越界（`0`、`-3`、`17`）→ `argument \`max_running\` must be between 1 and 16`
  - 任何错误都不修改上限。
- 成功返回 `{ok: true, previous, max_running, running_count}`，只修改 `Harness::max_running`。
- 语义：上限在 `vd_task_run` 准入时检查（同步与后台一致）。
  - 运行中调高：立即允许空闲任务提交（测试：1/1 时 B 被拒 → 调 2 → B 立即被接受，2/2）。
  - 运行中调低到 ≤ 当前运行数：允许，不杀在跑任务；新 `vd_task_run` 返回既有错误 `concurrency limit reached: N plan(s) already running (max_running M)…`，直到有任务结束。
  - `vd_task_status {}` 形状不变，始终反映实时 `max_running` 与 `running_count`；单任务 `status` 也带这两个字段。
- `vd_task_run` 的工具描述追加 “default 4, 1–16; change at runtime with vd_task_set_max_running”。

## 3. 监视台

### 3.1 状态筛选

- `TaskStateFilter = "all" | "running" | "completed" | "failed" | "idle"`；`taskStateBucket(t)`：`t.running` → running；无 `last_run` → idle；`last_run.ok` → completed；否则 failed。列表行的状态文字与失败步标记逻辑不变，筛选只是按同一 `last_run` 分桶。
- 控件：`.task-filter-row-sub` 里的原生 `<select id="vdmcp-task-filter-state" data-action="task-filter-state" aria-label="按状态过滤任务">`，选项：全部状态 / 运行中 / 已完成 / 失败 / 未运行。
- 叠加顺序：`onlyRunning` → `stateFilter` → 文本查询；空结果沿用 `.task-filter-empty`「没有匹配的任务」。`TaskSnapshot` 增加 `filter_state` 供 E2E 断言。
- 说明：`vd_task_close` 会把任务从列表移除，所以没有「已取消」选项。

### 3.2 并发上限控件

- 同一子行右侧 `.task-cap-group`：`并发上限` 标签 + `<input id="vdmcp-max-running" type="number" min="1" max="16" step="1" inputMode="numeric" class="input task-cap-input num">` + 「应用」（`data-action="task-apply-max"`）；输入框内回车也触发。
- `applyMaxRunning()`：`/^\d+$/` 且 1–16，否则本地报错「并发上限必须是 1–16 的整数」并写活动日志「设置并发上限失败：…」，不发 RPC；合法时 `callTask("setmax", {max_running:n})` → `TASK_OPS.setmax` → `vd_task_set_max_running`（15 s 超时），成功后更新 `maxRunning` / `maxDraft`，日志「并发上限已设为 N（当前运行中 K）」，并触发任务刷新。
- 输入框与权威值同步：`max_running` 变化且焦点不在 `#vdmcp-max-running` 时写入 `maxDraft`；`max_draft` 保存在 `TaskSnapshot`。
- 到上限时单个任务的「运行计划」禁用并显示 title「运行中 x/y · 已达并发上限」，调高上限后立即恢复可用。

### 3.3 CSS 与真实设备上发现的溢出

第一版只加了控件，Windows 真机浅色截图显示：下拉框撑满整行，「只看运行中」和并发上限控件被挤出可视区并出现横向滚动条。根因是全局 `.input { width: 100% }` 与 `select.input` 叠加。修复（`4246a13`）：

- `.task-filter-row-sub { flex-wrap: wrap; gap: 6px; margin-top: -2px }`
- `.task-filter-select { flex: 0 1 auto; width: auto; max-width: 116px; height: 28px; padding: 0 4px 0 8px; font-size: 11.5px; color: var(--ink-2); cursor: pointer }`
- `.task-cap-group { margin-left: auto; flex: none; display: inline-flex; align-items: center; gap: 4px; min-width: 0 }`
- `.task-cap-input { width: 46px; height: 28px; padding: 0 4px; font-size: 12px; text-align: center }`（WebKit 原生步进按钮压到 0.55 透明度）
- `.task-cap-apply`：hairline 按钮，hover / disabled / focus-visible 态。

修复后浅色与深色截图同一行内：左侧状态下拉框 + 「只看运行中」，右侧「并发上限 [2] 应用」，无横向滚动。

## 4. 测试

### 4.1 Linux 单元与集成

`cargo test --workspace` 全绿，且 harness 测试连跑 3 次稳定：

| 包 | 结果 |
|---|---|
| vdmcp-core | 7 |
| vdmcp-harness | 8 单元 + 11 集成 |
| vdmcp-http | 7 |
| vdmcp-mcp | 10 |
| vdmcp-uia（stub） | 6 |

- 新集成测试 `set_max_running_changes_the_cap_at_runtime`（Linux，假内层 MCP）：非法值 0 / 17 / -3 / "2" / 2.5 / null / 缺参均报错且上限不变；cap 1 时运行 A、B 被拒（`max_running 1`）；运行中升 2 → `previous 1 / max 2 / running_count 1` → `status` 反映 → B 被接受并运行在 2/2；降 1 时允许（两个仍在跑），新任务 d 被拒（`max_running 1`）；A/B 结束后 cap 1 生效；16 被接受。
- 稳定化 Alpha 14 的 `concurrency_cap_rejects_runs_beyond_max_running_and_recovers`：t0 用 `sleep 1200`、t1 用 `sleep 6000`（旧 350 ms 在并行测试线程下偶发提前结束，导致 `running_count` 断言不稳）。

### 4.2 真实 DOM E2E `monitor/scripts/prelude-state-cap-e2e.js`

环境 `VDMCP_HARNESS_MAX_RUNNING=1`。流程与断言：

1. 启动 A / B / C（C 空闲），初始「运行中 0/1」，`max_draft === "1"`。
2. A 运行 `launch + sleep 3500 + scan + find Increment` → 1/1；选中空闲 B：「运行计划」disabled、title 含并发上限、状态行「运行中 1/1 · 已达并发上限」。
3. 通过 `#vdmcp-max-running` 改 2 点「应用」→ `max_running 2`、`max_draft "2"`、状态行「运行中 1/2」，B 可运行。
4. B 运行 `launch + sleep 6000 + scan` → 2/2。
5. 运行中状态筛选：运行中 → A/B（2）；未运行 → C（1）；已完成 → 空态「没有匹配的任务」；失败 → 空态；全部 → 3。
6. A/B 结束后：A 行「完成 4/4」、B 行「完成 3/3」；已完成 → A/B；未运行 → C。
7. C 运行失败计划（`launch` → 不存在的 `expect`）→ C 行「失败 · 第 2 步 expect」并带 `.is-failed`；失败 → 仅 C；已完成 → A/B；已完成 + 只看运行中 → 空态；取消后恢复 2 行。
8. 上限校验：输入 0 应用 → `.task-error` 含「并发上限必须是 1–16 的整数」，上限仍 2；17 同；3 应用 → `max_running 3` / 状态行「运行中 0/3」；改回 2。
9. 最终画面：状态筛选 = 失败 → 仅 C 行、输入框值 2、快照 `filter_state === "failed"`，截图。

返回 `{ok:true, steps, A, B, C, capInitial, blockedB, raised, atTwo, filterWhileRunning, invalidZero, setThree, final}`。

### 4.3 跨平台结果

| 项 | VM Linux | Windows 11 |
|---|---|---|
| `cargo test --workspace` | 全绿（见上表） | — |
| 开发版 UI E2E | — | light `state-cap-light.*` / dark `state-cap-dark.*`，均 exit 0 且 `ok:true` |
| 打包版 UI E2E | — | `packaged-state-cap-light.*` exit 0 |
| 静默安装版 UI E2E | — | `installed-state-cap-light.*` exit 0 |
| 回归（旧 prelude） | — | 8/8 一次通过（`regression-summary.json`） |
| HTTP E2E（9 个 harness 工具、setmax 校验/升降/status） | `linux-http-smoke.json` 22/22、`packaged-linux-http.json` 22/22 | live / packaged / installed 各 41/41 |
| 打包环境探测 | `packaged-linux-env.*`：`packaged:true`, `appVersion 26.0.0-alpha.15`, `electron 45.8.2` | `packaged-win-env.*`：同版本，`packaged:true`，内置 `resources\bin` 路径 |

## 5. 打包

- Windows：`VirtualDesktopMCP-26.0.0-alpha.15-win-x64-setup.exe` 122,563,314 B；`win-unpacked` 79 文件 / 378,659,890 B（内置 `vdmcp-harness.exe` 804,864 B、`vdmcp-mcp.exe` 2,260,480 B）。
  - 踩坑：`npm run dist:win` 卡在下载 `electron=45.8.2`（TLS socket disconnected / 超时，npmmirror 镜像也超时）；改用 `npx electron-builder --win --config.electronDist=node_modules/electron/dist` 复用已安装的 Electron 45.8.2 一次成功（长格式 `--config.electronDist=...`；`-c.electronDist=...` 会被当成配置文件路径）。
- Linux：`VirtualDesktopMCP-26.0.0-alpha.15-linux-x86_64.AppImage` 127,327,360 B；`linux-unpacked` 74 文件 / `du -sb` 291,126,930 B（文件大小和 291,110,546 B；内置 `vdmcp-harness` 824,024 B、`vdmcp-mcp` 2,187,800 B）。含 `4246a13` 的 CSS 修复。

## 6. 兼容性与不变项

- `vdmcp-mcp` 仍是 13 个工具；Harness 仍是 9 个（`start / run / wait / step / status / rename / set_max_running / screenshot / close`）。
- `vd_task_status` / `vd_task_rename` / `vd_task_run` 的既有返回形状不变；`vd_task_set_max_running` 为纯增量。
- 监视台旧 DOM 钩子（`task-select / task-start / task-run / task-step / task-status / task-shot / task-close / task-rename* / task-filter-running / task-filter-empty / .task-item-wrap / .task-item-state.is-failed / .task-runline / .task-error`）全部保留；新增 `task-filter-state`、`task-apply-max`、`#vdmcp-max-running`。
- 设计约束：中文回复；强调色只服务选中 / 聚焦 / 进度；无胶囊/徽章/彩色圆点/装饰渐变；新控件是原生 select 与 hairline 按钮，与现有任务台风格一致。

## 7. 下一步（Alpha 16+ 候选）

- 持久化任务历史（重启监视台后仍可查）。
- Harness host 桌面的自定义命名 / 复用。
- SSE 流式 / 服务端主动消息；代码签名与 macOS 验证。
