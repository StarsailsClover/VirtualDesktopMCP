# Alpha 19 — monitor UI redesign (ByeSlop + Sails design)

Version `26.0.0-alpha.19`, branch `v26.0`, license AGPLNC-3.0. UI-only
release: every Alpha 1–18 feature, `data-action` hook, id and historical class
name used by E2E is preserved. The goal was to remove template noise from the
Electron monitor and rebuild the task console around the real working order of
the screen.

## 0. Baseline diagnosis

Before (`docs/evidence/alpha19/linux-before-task-1440.png`, 1440×900, no private
desktop): the stage occupied grid rows 1–9 (~425px) for a giant rounded empty
card — white icon tile, large title, two lines of copy and a black button —
pushing the task console below the fold so that the goal field and action
buttons scrolled out of the first screen. `TaskPanel` was a single stacked
column: two filter rows → history (above compose when it existed) → goal →
plan textarea → five action buttons → status. A full-screen design where the
most-used input sits below a past-runs archive is backwards. The brand mark
was a dark tile in light mode and light tile in dark mode, contrary to the
agreed white tile + dark Lucide `monitor` rule.

## 1. What changed

### 1.1 Tokens (`monitor/src/styles/tokens.css`)

- Radii `--r-xl:14px`, `--r-lg:10px`, `--r-md:8px`, `--r-sm:6px`, `--r-xs:4px`.
- Light: `--bg:#f3f2ee`, `--side:#eceae4`, `--surface-1:#fcfbf9`,
  `--surface-2:#e7e4dd`, `--surface-3:#dbd8d0`, `--well:#eae8e2`,
  `--tint-hover:rgba(24,23,20,.045)`, `--line:rgba(24,23,20,.09)`,
  `--line-strong:rgba(24,23,20,.16)`, `--ink:#181714`, `--ink-3:#8b867c`.
- Dark: `--bg:#0e1013`, `--side:#121518`, `--surface-1:#15181c`,
  `--surface-2:#1d2127`, `--well:#0a0c0e`.
- Brand: `--brand-bg:#ffffff`, `--brand-ink:#1a1917`,
  `--brand-line:rgba(24,23,20,0.14)` — the same white tile in both themes.

### 1.2 Shell, stage and empty states

- `App.tsx` adds `is-tasks` / `no-desktop` to `.workbench` so CSS can react to
  the absence of a private desktop instead of special-casing layout in JS.
- `WindowStage.tsx` empty copy is reduced to one actionable sentence per state:
  `供 Agent 启动程序并操作窗口，不占用你的主桌面。`,
  `在「操作」中启动程序，窗口只会出现在这个私有桌面里。`,
  `打开实时刷新，或手动截取当前窗口。` The icon tile is removed from the
  regular `.empty`; for the no-desktop banner `.empty-icon` is hidden entirely,
  the title is 15px single-line, `.empty-text` is one line with ellipsis
  (hidden ≤1180px) and the primary action is right-aligned.
- `app.css`: `.workbench.no-desktop .stage` /
  `.workbench.is-tasks.no-desktop .stage` span rows 1–4 and
  `.workbench.no-desktop .dock` / `.workbench.is-tasks.no-desktop .dock` span
  rows 5–24. The dock override is placed **after** `.workbench.is-tasks .dock`
  so the equal-specificity later rule wins (see ARCHITECTURE measured quirks).
- Stage and task screenshots pass `width`/`height` from `ShotMeta` to `<img>`
  so arriving frames reserve their aspect box instead of shifting the layout.
- Sidebar: 224px, brand mark 26×26 with 7px radius, 1.8-stroke Lucide
  `monitor`, hairline border and `--shadow-1`; desktop rows 32px with a 2px
  accent selection bar and no extra shadow; footnote reduced to
  `隔离输入与可见性，非安全沙箱` with the full explanation preserved in
  `title`. `.btn` is 30px high, `.btn-sm` 27px, `.icon-btn` 28px, `.input`
  30px; the top-right `Ctrl K` control is a borderless ghost button wrapping
  a hairline `<kbd>` chip instead of a bordered pill-like button.

### 1.3 Task console (`monitor/src/components/TaskPanel.tsx`)

New structure:

```
.task-pane
├─ .task-toolbar   (#vdmcp-task-filter, #vdmcp-task-filter-state,
│                   task-filter-running, #vdmcp-max-running + task-apply-max)
└─ .task-grid      (is-bare → single composer column)
   ├─ .task-side
   │  ├─ section.task-list-section    活动任务 + 计数 + .task-item-wrap rows
   │  └─ section.task-history-panel   (only when past.length > 0)
   │     └─ .task-history-head / export-note / day groups / .task-history-row
   └─ .task-main
      ├─ section.task-composer        新建任务: 任务目标 + 开始任务, 计划
      ├─ .task-error                  (when error)
      └─ section.task-detail          (only when a task is selected)
         ├─ .task-status (+ .task-progress)
         ├─ .task-actions             run / step / status / shot / close
         └─ .task-runline / .task-shot / .task-history
```

- Toolbar renders only when `tasks.length > 0 || past.length > 0`, keeping a
  blank first run quiet.
- Task rows are whole-row buttons (`button.task-item`) laid out as a 2×2 grid:
  `goal goal / meta state` — the goal gets the full first line and state is
  right-aligned on the metadata line. Active row gets `--tint-hover` and a
  2px accent bar on the left; inline rename trigger is revealed on
  hover/focus and keeps its `.task-rename-btn` hook.
- History rows are a CSS grid with `goal` (col 1) + `state` (col 2, right,
  nowrap) on row 1, `meta` spanning both columns on row 2, and the failed
  `.task-history-error` spanning both columns on row 3 (two-line clamp).
  DOM order is unchanged so the existing E2E selectors keep working.
- The composer is always present; `当前任务` appears only when a task exists.
  The old `.task-empty` block and its redundant copy are removed.
- `.task-grid` is `minmax(256px,316px) minmax(0,1fr)` with 24px column gap
  and 22px right padding/hairline on `.task-side`; `.task-main` is a 16px-gap
  column capped at 920px. ≤1024px the grid is one column and the side divider
  disappears; ≤1180px the sidebar column narrows to 220–250px. `.dock-body`
  stays the only scroll container.
- Every existing `data-action` (`task-start`, `task-run`, `task-step`,
  `task-status`, `task-shot`, `task-close`, `task-select`, `task-rename*`,
  `task-filter-running`, `task-apply-max`, `task-history-*`, …), id
  (`#vdmcp-task-filter`, `#vdmcp-task-filter-state`, `#vdmcp-max-running`,
  `#vdmcp-task-goal`, `#vdmcp-task-plan`) and class (`.task-item-wrap`,
  `.task-filter-empty`, `.task-history-panel/head/row/day/error/export-note`,
  `.task-runline`, `.task-status-main`, `.task-progress-fill`, `.task-shot img`,
  `.task-hist-row`, …) is preserved.

### 1.4 Palette, Inspector and focus behaviour

- `App.tsx`: `openPalette` remembers the active element before opening;
  `closePalette` closes and restores focus on the next animation frame (skipped
  if the node is disconnected). Both the global `Ctrl K` toggle and `Esc`
  handler use these helpers, and `CommandPalette` receives `closePalette` for
  its close button / command execution.
- `.palette-input:focus-within` draws an accent underline; palette items keep
  their 2px accent `:focus-visible` outline.
- `.drawer.inspector` is 356px wide, inset `top:8 right:14 bottom:14`, with a
  17px serif title, 16px body padding and a `.result-card` that no longer has
  the decorative left grey border; separation comes from spacing and hairline
  rules. `.insp-foot` is 9px/16px.
- Progress uses a 3px `.task-progress-track` with the accent fill and
  `tabular-nums` mono numbers; no colour is used for decoration.

## 2. ByeSlop review (post-change)

**Conclusion**: AI-template feel is **low**. The two biggest fixes are the
removal of the oversized empty-card hero that pushed work below the fold, and
the task console moving from a single stacked column to a toolbar +
master-detail two-pane layout. Remaining colour is semantic (accent for
selection/focus/progress, danger for real failures).

| # | 规则 | 判定 | 证据（改后） | 处理 |
|---|---|---|---|---|
| 1 | 去掉纯装饰彩色左边框/色条 | ✓ | `.result-card` 去掉灰左条；`.task-item.is-active` 的 2px accent 条编码“当前选中”，其余行无条 | 保留语义选中条，不用于普通提示 |
| 2 | 删掉复述按钮/字段的说明 | ✓ | `WindowStage.tsx:167/184/196` 三句空态各只留一条可操作信息；计划占位精简为单行示例；`task-empty` 移除 | 保留安全说明（`Sidebar.tsx:165`，完整说明仍在 `title`）、JSON 格式提示、导出提示 |
| 3 | 不在弹窗里叠弹窗 | ✓ | 命令面板与操作抽屉各自只有一层；没有新增任何模态或二次确认 | — |
| 4 | 文案说人话，按钮写清动作 | ✓ | 按钮均为动词 + 对象（开始任务 / 运行计划 / 下一步 / 任务截屏 / 取消并关闭 / 导出 JSON / 清空）；空态无口号 | 未新增营销式文案 |
| 5 | 删掉与当前操作无关的模块 | ✓ | 无桌面时舞台收为 4 行横幅、停靠区占第 5–24 行（`app.css:584–595`）；`TaskPanel.tsx:1064` 空历史时不渲染工具栏，`:1325` 当前任务只在有选中任务时渲染 | 历史、筛选、并发上限都直接服务当前任务，保留 |
| 6 | 徽章只留给异常 | ✓ | 无卡片/胶囊/徽章/彩点；完成态为次级墨色文字，失败态红字（`.is-failed` / `.is-cap`）；计数为普通 mono | 失败原因、上限提示保留语义红 |
| 7 | 图片预留尺寸避免跳动 | ✓ | `WindowStage.tsx` `.shot-img` 与 `TaskPanel.tsx` `.task-shot img` 均传 `width`/`height`（来自 `ShotMeta`） | 空态去掉图标方块后不再有图片占位跳动 |
| 8 | 整行只有一个操作时整行可点 | ✓ | 任务行是整行 `<button className="task-item">`；控件行 `.ctl-row` 也是整行 `<button>`（`Dock.tsx:159`）；桌面行 `role="option"` 有键盘处理且“关闭”是独立按钮；历史行只读无操作 | — |
| 9 | 对照成熟应用的同类布局 | ✓ | 顶部单行筛选/工具条；左侧列表 + 右侧编辑/详情的 master-detail；抽屉作为检查器（Inspector）而非整页跳转；命令面板 ⌘/Ctrl K | 沿用既有的侧栏/舞台/停靠区骨架，不引入新范式 |
| 10 | 唯一且同构的骨架屏 | N/A | 监视台没有骨架屏流程；加载用按钮内 `spin` 与纯文字状态表达，任务进度用同构进度条 | — |

### 收尾三查

1. **双宽度走查**：1440×900 浅/深色与 1120×720 浅色真实 Electron 截图（Linux
   预置历史 `linux-history-verify*.png`；Windows 真机 `win-history-verify-real.png`、
   `win-history-verify-dark.png`、`win-tasks-parallel.png`、`win-tasks-polish.png`），
   无横向溢出，工具栏与任务操作在首屏内；1120×720 保持两栏，≤1024px 才收成单列。
   Linux 下无真实 Windows 私有桌面，活动任务/多任务截图以 Windows 真机为准。
2. **信息完整性清单**：见 §3；删掉的仅为重复的 `.task-empty` 提示、空态图标方块、
   空态冗余说明和执行按钮的占位边框，业务字段与操作全部保留。
3. **键盘走查**：Linux VM 上 `xvfb-run` + 真实 `xdotool` 发送 36×Tab、2×Shift+Tab、
   Ctrl+K、3×Tab、Esc，共记录 43 次 `focusin`、24 个不同控件，全部命中
   `:focus-visible`；输入框/下拉有 3px 焦点环，按钮为 2px accent 外框；
   Esc 关闭命令面板后焦点回到打开前的任务状态下拉框
   （`docs/evidence/alpha19/linux-keyboard-walkthrough.log`，截图
   `linux-keyboard-focus.png`）。

### 六层重设计对照

1. **字标**：沿用既有名称 `VirtualDesktopMCP` 与副标题 `监视台 · 版本号`；改为
   26px 白色圆角方块 + 深色 Lucide `monitor`（两套主题一致），不再随主题反转。
2. **字体层级**：产品名/标题用 serif（`VirtualDesktopMCP`、`操作`、窗口标题、
   抽屉标题），正文与控件 sans，任务号/桌面/时间/步骤数用 mono +
   `tabular-nums`；`--ink-3` 辅助墨色收小到 10–11.5px。
3. **图标体系**：全部取自 Lucide 线框，主操作与导航统一线宽；品牌标
   `strokeWidth={1.8}`；无 emoji；图标不是装饰性彩色块。
4. **颜色语义**：中性纸面/墨色打底，accent 只用于选中、焦点、进度；危险
   （失败状态、已达并发上限）用 `--danger`；成功态是中性文字。
5. **计数与分组**：任务计数、历史计数、并发上限 `x/y` 为右对齐 mono 数字，
   不再套胶囊；历史按「今天 / 昨天 / 日期」分组，行内 goal 与 state 左右对齐。
6. **数据与对齐**：任务进度用 3px 细条表达 `executed/total`，右侧标注
   `x/y · current_op`；12×24 栅格保持（舞台/停靠区行跨度由桌面状态决定），
   任务两栏列宽与 8px 基准间距对齐。

## 3. Kept business information

- 所有操作：新建/关闭桌面、附着、扫描、查找、调用、设值、原始输入、启动程序、
  截屏、实时开关；任务的开始、运行、单步、刷新、截屏、取消并关闭、重命名、
  状态筛选、文本筛选、只看运行中、并发上限输入 + 应用、历史折叠、导出 JSON/CSV、
  清空。
- 所有数据字段：任务目标、任务号、桌面、状态、`executed/total`、`current_op`、
  各步骤耗时与结果、`last_run` 失败步与原因、桌面/步骤/成功/失败计数、pid、
  窗口句柄、截图与尺寸/时间、历史条目时间与按天分组、导出文件名/路径/条数、
  并发上限与「已达并发上限」提示、安全边界说明、JSON 步骤格式。
- 所有 E2E 钩子与文案契约（见 §1.3）。

## 4. Removed / merged / replaced

- **删除** `.task-empty` 空态块（原因：任务台无选中任务时右侧只剩新建输入，
  不需要再重复“选择或新建任务”）。
- **删除** 空态图标方块与 `.empty-icon` 在白底无桌面横幅中的展示（原因：纯装饰，
  浪费首屏高度；DOM 保留供状态样式使用）。
- **精简** 三处空态文案与计划占位符（原因：首句已足以说明下一步；格式示例保留）。
- **合并** 两行过滤/并发控件为一行 `.task-toolbar`（原因：同一组筛选与上限控制，
  减少垂直占位；窄屏仍自动换行）。
- **替换** 单列堆叠为「左侧列表/历史 + 右侧新建/当前任务」两栏（原因：恢复
  信息架构优先级——当前要输入和要操作的内容离视线最近）。
- **替换** Ctrl K 带边框按钮为 ghost 按钮 + `<kbd>` chip；Inspector 结果卡去左灰条；
  截图形图补充 intrinsic 宽高；命令面板关闭归还焦点。

## 5. Changed files

- `monitor/src/styles/tokens.css` — radii, light/dark palette, brand tokens.
- `monitor/src/styles/app.css` — shell/stage/task-grid/history/palette styles,
  responsive breakpoints (1024 / 1180 / 920), focus-within underline.
- `monitor/src/App.tsx` — `.workbench` state classes; palette focus memory
  (`openPalette` / `closePalette`); palette wired to both helpers.
- `monitor/src/components/WindowStage.tsx` — trimmed empty copy; screenshot
  intrinsic dimensions.
- `monitor/src/components/Sidebar.tsx` — thinner brand icon stroke; concise
  footnote with full explanation in `title`.
- `monitor/src/components/TaskPanel.tsx` — two-pane task console rewrite
  (toolbar, task grid, history grid rows, composer, conditional detail,
  hint/placeholder copy); screenshot dimensions.
- `monitor/tests/task-history.test.mjs` — CSV day assertion uses
  `store.localDay(Number(recorded_at))` instead of the authoring day.
- Version files: `Cargo.toml`, `Cargo.lock`, `monitor/package.json`,
  `monitor/package-lock.json`, `monitor/electron/mcp-client.cjs` (alpha.19).

## 6. Verification summary

- `npm run build`, `npm test` 28/28; `cargo test --workspace` 51 passed;
  `cargo build --workspace --release`.
- Linux VM: dev light/dark/1120 seeded history verify `ok:true`; packaged
  `linux-unpacked` verify `ok:true`; `xdotool` keyboard walkthrough all
  `:focus-visible` + Esc focus return.
- Windows 11: 9/9 existing preludes `ok:true` on real private desktop and
  `vdmcp-target.exe`; real history record → fresh-process verify (light) →
  verify-dark `ok:true`; packaged `win-unpacked` verify `ok:true`; all
  snapshots report `version: 26.0.0-alpha.19`.
- Not repeated in Alpha 19: NSIS silent-install run (the installer recipe is
  unchanged from Alpha 18; Alpha 19 verifies the unpacked package). Evidence
  index: `docs/evidence/alpha19/README.md`.

<!-- GitHub@StarsailsClover -->
