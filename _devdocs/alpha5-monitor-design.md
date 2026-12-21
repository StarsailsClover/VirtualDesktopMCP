# Alpha 5 设计记录 — Electron 监视台（`monitor/`）

> 日期：2026-12-21 ｜ 依据：`sails-designs`（SD-01 / SD-11 / SD-13 / SD-18 / SD-23 / SD-24 / SD-36）、
> `bc-developmentndebugging/references/design-system-pipeline.md`（参考 → 令牌 → 组件 → 12×24 栅格与响应式 → 独立审查）。
> 参考实现：PrimaFrame Quantum on Electron 的壳层约定（main → preload → renderer、安全默认值），
> 代码全部自写（PFQE 为 `LicenseRef-Proprietary`，只参考约定不复制代码）。

## 1. 参考与取舍

- **壳层**：`electron/main.cjs`（窗口、权限、IPC 白名单）→ `electron/preload.cjs`（冻结的 `window.vdmcp = { call, env }`）→ React 19 渲染层（Vite 8 打包到 `dist/`，`base: "./"`，生产态从磁盘 `file://` 加载）。
- **视觉参考**：PrimaFrame Quantum 的分栏工作台骨架；信息架构按"对象（桌面）→ 画布（窗口 + 控件）→ 操作（右侧）"组织，像一台安静的监视器而不是营销页。
- **组件库**：不引入 Astryx / AntD 等组件库——本应用只有按钮、输入框、标签、三个自定义面板，自写令牌 + 原生元素 + Lucide 图标，避免混用组件体系；若后续接入完整 PrimaFrame 设计系统再整体迁移。
- **刻意不做**：毛玻璃（无 WebGPU 引擎时不用零散 `backdrop-filter` 冒充 Liquid Glass）、渐变强调、大圆角卡片堆叠。

## 2. 令牌（`monitor/src/styles/tokens.css`）

| 组 | 令牌 | 值 |
|---|---|---|
| 字体 | `--font-display` | Iowan Old Style / Palatino / Georgia / Times New Roman → Songti SC → Source Han Serif SC → SimSun → DejaVu Serif → serif |
| | `--font-body` | Inter / SF Pro Text / Segoe UI / PingFang SC / Microsoft YaHei / Noto Sans SC / system-ui |
| | `--font-mono` | JetBrains Mono / SF Mono / Cascadia Code / Consolas / Liberation Mono |
| 浅色表面 | `--bg` `--surface-1/2/3` `--well` | `#f2f0ea` 暖纸 / `#fbfaf7` / `#f2efe8` / `#e9e5dc` / `#e7e3da` |
| 浅色文字 | `--ink` `--ink-2` `--ink-3` | `#1c1a16` / `#4e4a41` / `#837d71` |
| 深色表面 | `--bg` `--surface-1/2/3` `--well` | `#101216` / `#171a20` / `#1e222a` / `#262b35` / `#0c0e12` |
| 深色文字 | `--ink` `--ink-2` `--ink-3` | `#eef0f4` / `#b4bac6` / `#7f8796` |
| 强调（SD-11） | `--accent` / `--accent-soft` / `--accent-line` | `#3d5ad6`（暗 `#93a7ff`），只用于：选中桌面左侧 2px 竖线、聚焦环、被选中的控件行底色、匹配分 hover 等"在场/焦点"信号 |
| 状态色 | `--ok` `--warn` `--danger` | `#1d7f55` / `#9a6410` / `#b3362a`（暗 `#56c690` / `#e0b055` / `#ff8378`），与强调色完全分离 |
| 圆角（SD-01） | `--r-xl` → `--r-xs` | 18 / 14 / 10 / 7 / 5：面板 18 − 面板内边距 4 → 内层卡片 14；卡片 14 − 4 → 控件 10；按钮/输入 7；小按钮/标签 5 |
| 阴影 | `--shadow-1` / `--shadow-pop` | 浅色低对比暖灰投影；深色靠边框 + 背景层级 |
| 动效（SD-13） | `--dur-1/2/3`、`--ease-out`、`--ease-in-out` | 120 / 200 / 320ms；入场 `cubic-bezier(.22,.61,.36,1)`；位移 `cubic-bezier(.65,0,.35,1)`；`prefers-reduced-motion` 全部压到 0.001ms |
| 间距 | `--gap` | 12px 面板间距 |

## 3. 栅格（12 列 × 24 行）与响应式

- `.app`：`grid-template-columns: repeat(12, minmax(0,1fr))`；`grid-template-rows: repeat(24, minmax(0,1fr))`；`column-gap/row-gap: 12px`；`padding: 0 14px 14px`。
- 顶栏 rows 1–2（全宽）；三面板 rows 3–24（22 行）。
- 列分配：默认（≥1361px）`rail 2 / stage 7 / inspector 3`；≤1360px 改为 `rail 2 / stage 6 / inspector 4`（把更多宽度让给操作表单）；≤1000px 堆叠为单列并把视口最小高度 300px、dock 最大高度 280px。
- 窗口尺寸：`BrowserWindow` 1440×900，最小 1120×720，避免小窗口挤成噪点。
- 实测（Windows 125% 缩放，1440×900 DIP）：`capturePage` 输出 1783×1082 物理像素，三栏无裁切、无横向滚动；1280×800 与 1100×720 下同样无溢出（靠面板内滚动区：桌面列表 / dock / inspector body）。

## 4. 组件构成

| 区域 | 组件 | 构成与交互 |
|---|---|---|
| 顶栏 `TopBar` | 品牌（30px 墨色圆角方块 + 显示器图标 + 衬线字标 19px + 无衬线副标题）· 连接状态 pill（圆点 + "已连接 vdmcp-mcp"）· 版本 mono 标签 · 刷新图标按钮 · 主题切换图标按钮 | 状态 pill 用 `role="status" aria-live="polite"`；错误时变红并在 tooltip 给出原因；刷新按钮旋转 LoaderCircle |
| 左栏 `DesktopRail` | 面板头（`N 个桌面` 微标签 + "私有桌面" 衬线标题 + 「新建」小按钮）、桌面列表项（名称 mono 截断、窗口数 + 进程数、hover/选中才出现 Trash2）、底部边界提示条 | 列表项 `role="option" aria-selected`、可 Enter/Space 选中；关闭按钮 `stopPropagation` 防误触；提示条明确"只隔离输入与可见性，不是安全沙箱" |
| 舞台 `WindowStage` | 标题区（微标签"私有桌面 · 名称" + 衬线窗口标题 19px；右侧窗口切换胶囊 chips）、视口（14px 点阵底 + 截图居中 + 左上角等宽徽标"480×320 · 186 色 · 16:53:43" + 右上角悬浮的截屏/扫描图标按钮）、dock（标签页「控件 n」「活动 n」+ 右侧「扫描」幽灵按钮；控件表四列：类型 / 名称 / Automation ID / 状态；活动日志三列：时间 / 图标 / 文本） | 空态三段：无桌面（新建按钮）→ 无窗口（去启动程序，聚焦右侧路径输入框）→ 无画面（截屏按钮）；截图新图淡入 + 0.985→1 缩放（ease-out 200ms）；控件行点击即把名称填入查找框并高亮；状态点：绿=可调用/开启，蓝=有内容，灰=禁用/关闭；活动日志最多 120 条 |
| 右栏 `Inspector` | 三段：查找与操作（查找输入 + 按钮 → 结果卡：名称/得分 100/类型/automation id/class/坐标尺寸/当前值 → 主按钮「调用 Invoke」+ 「要写入的值」输入 + 「设置值」→ 结果行「invoke · 界面已变化 · 现值」）；原始输入（x/y 数字输入 + 左键点击、文本 + 发送、按键下拉 + 按键）；启动程序（路径 mono 输入 + 参数输入 + 全宽提交按钮）；底部脚注 `UIA 就绪` / `win32 · Electron 45.8.2` | 结果卡在 `find` 后淡入（200ms ease-out），`lastAct` 结果行用 ok 色；未就绪时按钮降透明度 + 禁用；连接错误用红色 banner，平台不支持用琥珀色 banner（`role="alert"` / `status`） |
| 全局 | 按钮：默认 / hover 换底色 / active `scale(.98)` / focus-visible 2px 强调色环 / disabled 0.45 透明度 / loading 转圈（SD-18 六态）；输入：边框 + 3px 柔光聚焦环；滚动条：细、浅、hover 才显 | 全部控件为真实 `<button>/<input>/<select>`，图标装饰用 `aria-hidden`；图标按钮均带 `title` + `aria-label` |

联动遵循 SD-36：一次动作（调用 Invoke / 原始输入）之后，同一数据源的四处同时更新——桌面栏计数、窗口截图、控件表状态、活动日志；测试 `Increment` 后 Count: 0 → 1、活动日志新增 "invoke「Increment」· 界面已变化"。

## 5. 排版（SD-24）

- 大标题与品牌用衬线（Latin：Iowan/Palatino/Georgia；中文：Songti SC / Source Han Serif / SimSun），正文与表单用无衬线，数字与 ID 用等宽。
- 所有数字区域（计数、坐标、耗时、尺寸、徽标）加 `.num { font-variant-numeric: tabular-nums }`，避免数值变化时抖动（SD-23 数字等宽）。
- 截断：桌面名 `ellipsis`、长文案 `min-width: 0` + `ellipsis` + 完整 `title`（SD-41 精神的子集：悬停出完整名）。
- 中文微标签不加 `text-transform` 影响（`uppercase` 只对英文 Automation ID 列生效）。

## 6. 布局稳定性（SD-23）

- 结果卡、活动行都有稳定高度与位置：结果出现只在本段内插入，不挤动其他段；右侧三段位置固定。
- 截屏徽标绝对定位在视口内，不因文字长短改变视口高度。
- 数值列等宽，计数从 `—` → `4` 不产生横向跳动（标签有 `min-width`）。
- 切换主题只改 CSS 变量，不重排布局。

## 7. 安全审查（自审结果）

- `webPreferences`：`contextIsolation: true, sandbox: true, nodeIntegration: false, webviewTag: false, spellcheck: false`。
- `setWindowOpenHandler` 一律 `deny`（http/https 仅交给系统浏览器，不创建子窗口）；`will-navigate` 非应用 URL 直接 `preventDefault`。
- `session.defaultSession.setPermissionRequestHandler` 全部拒绝。
- `index.html` CSP：`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self' ws://127.0.0.1:5199 http://127.0.0.1:5199`（`style-src` 因 React 内联 style 保留 `unsafe-inline`；开发态由 vite 插件移除 CSP meta 以便 react-refresh 注入）。
- IPC：`vdmcp:call` 校验 `senderFrame.url`（仅 `file://…/dist/index.html` 或 `VDMCP_MONITOR_DEV_URL` 前缀），只接受 12 个白名单 op，逐 op 过滤参数键；未知 op 直接拒绝。
- 渲染层截图以 `data:image/png;base64,…` 传入 `<img>`，不写 HTML。
- 渲染层不使用 `dangerouslySetInnerHTML`；所有用户可见字符串来自受管的 `vdmcp-mcp` 输出并作为文本节点渲染。

## 8. 验证记录

| 项 | 结果 |
|---|---|
| `tsc --noEmit` + `vite build`（Linux VM / Windows） | 通过（dist JS ≈253 KB / gzip ≈80 KB，CSS ≈18 KB / gzip ≈4.3 KB） |
| `node --test tests/*.test.mjs` | 13/13 通过（Linux VM 与 Windows 本机） |
| 无头 Electron smoke（VM，xvfb，Linux stub `vdmcp-mcp 26.0.0-alpha.5`） | 通过：1440×900，`bridge:true`，3 面板，连接成功、无桌面空态、不支持平台横幅 |
| Windows 11 真机 E2E（浅色） | 通过：新建桌面 `vdmcp-18232-0` → 启动 `vdmcp-target.exe` → 截屏 480×320 → 扫描 4 控件 → 查找 Increment（100）→ Invoke → Count: 1，`invoke · 界面已变化` |
| Windows 11 真机 E2E（深色 + 活动页） | 通过：同一流程，活动日志 6 条 |
| 退出后进程检查 | 无残留 `vdmcp*` / `electron*` 进程（`main.cjs` smoke 清理关闭桌面并杀子进程） |
| 首次截图审查发现并修复 | ① CSS 多余 `};` 导致 lightningcss 报错 → 去掉；② 字体栈缺 CJK 衬线回退（Linux 中文标题落到黑体）→ 补 Songti/SimSun/Noto Serif 到显示栈；③ 开发态 CSP 会拦 react-refresh 内联脚本 → vite serve 插件剔除 CSP meta（保持生产严格）；④ 系统深色偏好导致"light"截图实际为深色 → prelude 第 0 步显式切换主题；⑤ 无头模式下 Electron 二进制未随 `npm install` 下载 → 文档记录需 `node node_modules/electron/install.js`（国内可加 `ELECTRON_MIRROR=https://npmmirror.com/mirrors/electron/`） |

## 9. 已知边界 / 后续

- 监视台当前只连 `vdmcp-mcp` 的 12 个 `vd_*` 工具，尚未接入 `vdmcp-harness` 的 `vd_task_*`（任务列表 / 计划回放 / 截图归档）。
- 未打包成安装包（electron-builder、图标、自动更新留给 Alpha 6+）；目前用 `npm start` / `npm run build` + `electron .`。
- Linux VM 无 CJK 衬线字体，中文大标题在该环境回退到系统黑体；Windows 上按字体栈走宋体/衬线。
- `vd_status` 的桌面窗口计数（如 9）与 `vd_windows` 返回的顶层窗口列表（如 3）由后端定义不同（后者含 IME 辅助窗口），UI 如实展示两者，不私自过滤。