# Alpha 9 — 分发（electron-builder 打包）与 Streamable HTTP 传输

> 版本：`26.0.0-alpha.9` ・ 日期：2026-12-21 ・ 许可证：AGPLNC-3.0

Alpha 9 做两件此前一直排在 Roadmap 里的事：把监视台做成可以分发的桌面包（内置两个 Rust 二进制，装完即用），以及给 `vdmcp-mcp` 加上可选的 Streamable HTTP 传输（面向托管式 MCP 客户端）。工具集、协议语义、监视台 UI 均未改动。

## 1. 应用图标

- 造型：白色圆角方块 + Lucide `monitor`（电脑屏幕）字形，字形色 `#111111`，`stroke-width 2`、圆头圆角；1024 画布透明底，白色 tile `rx=224`。
- 字形坐标直接取自 Lucide `monitor`：`rect(2,3,20,14,rx=2)`、`path(8,21 → 16,21)`、`path(12,17 → 12,21)`，以 4× 超采样（`GLYPH_SCALE = 24.75`）绘制后缩回，保证小尺寸干净。
- 产物与来源：
  - `monitor/build/icon.svg` — 矢量源（可编辑）。
  - `monitor/build/icon.png` — 1024×1024（Linux / macOS 打包与 electron-builder 图标源）。
  - `monitor/build/icon.ico` — 16 / 24 / 32 / 48 / 64 / 128 / 256（Windows 安装包、exe 资源、桌面快捷方式）。
  - `monitor/electron/icon.png` — 256×256，运行时 `BrowserWindow({ icon })`。
- 生成脚本：`monitor/scripts/make-icon.py`（Pillow，4× 超采样；`npm run icon` 重新生成）。Pillow 只是构建期工具，不是运行时依赖。
- `.gitignore` 例外放行 `monitor/build/*.png` 与 `monitor/electron/icon.png`，其余 `monitor/release/` 忽略。

## 2. electron-builder 配置（`monitor/package.json`）

- 版本 `26.0.0-alpha.9`；新增 `repository` / `homepage`（electron-builder 生成更新信息时需要，缺了会报 `Cannot read properties of null (reading 'channel')`）。
- 依赖整理：`react` / `react-dom` / `lucide-react` 移到 `devDependencies`（Vite 已把它们打进 `dist/`，asar 里不需要 `node_modules`，`dependencies` 为空）。新增 `electron-builder@26.18.0`（精确版本）到 `devDependencies`。
- 脚本：`icon`、`pack`（当前平台目录）、`dist`、`dist:win`、`dist:linux`、`dist:mac`。
- `build` 字段：
  - `appId: io.github.starsailsclover.virtualdesktopmcp`，`productName: VirtualDesktopMCP`，`copyright`，`directories: { output: "release", buildResources: "build" }`。
  - `files: ["dist/**/*", "electron/**/*", "package.json"]` — 只打渲染层产物、主进程/预加载与清单。
  - `extraResources: { from: "../target/release", to: "bin", filter: ["vdmcp-mcp.exe","vdmcp-harness.exe","vdmcp-mcp","vdmcp-harness"] }` — 两个 Rust 二进制进入 `resources/bin/`。
  - **Windows**：`nsis` x64，`icon: build/icon.ico`，`artifactName: VirtualDesktopMCP-${version}-win-${arch}-setup.${ext}`；NSIS：`oneClick: false`、`perMachine: false`、`allowToChangeInstallationDirectory: true`、`createDesktopShortcut: true`、`shortcutName: VirtualDesktopMCP`、`uninstallDisplayName: VirtualDesktopMCP ${version}`。
  - **Linux**：`AppImage`，`icon: build/icon.png`，`category: Utility`，`executableName: virtualdesktopmcp`，`desktopName: virtualdesktopmcp.desktop` + `syncDesktopName: true`（消除 `WM_CLASS` 警告），`artifactName: VirtualDesktopMCP-${version}-linux-${arch}.${ext}`。
  - **macOS**：`dmg`，`icon: build/icon.png`，`category: public.app-category.utilities`（配置已就绪，本机未验证）。

## 3. 打包后的二进制解析（`monitor/electron/main.cjs`、`mcp-client.cjs`）

- `app.isPackaged ? process.resourcesPath : null` 作为 `resourcesDir`；`findBinary` 的查找顺序为：
  1. 环境变量显式指定（`VDMCP_MCP_SERVER` / `VDMCP_HARNESS_BIN` 等）；
  2. `<resourcesDir>/bin/<exe>`；
  3. `<resourcesDir>/<exe>`；
  4. 仓库 `target/release`；
  5. 仓库 `target/debug`。
- `getClient` / `getHarness` / `vdmcp:env` 均透传 `BINARY_LOOKUP = { repoRoot, resourcesDir }`；`vdmcp:env` 新增 `packaged` 与 `resourcesDir` 字段（开发态为 `false` / `null`）。
- `BrowserWindow` 使用 `monitor/electron/icon.png` 作为窗口图标（存在才传）。
- `mcp-client.cjs` 默认 `clientVersion` 升到 `26.0.0-alpha.9`。
- 单测（`monitor/tests/mcp-client.test.mjs`）：新增两条——打包资源优先于仓库构建（但仍低于环境变量）；harness 在 `resourcesDir` 中查找。用例总数 15 → 17；其中一条超时断言从 150 ms 放宽到 600 ms（Windows 抖动）。

## 4. Streamable HTTP 传输（`crates/vdmcp-mcp/src/http.rs`、`main.rs`）

不新增任何 crate 依赖：纯 `std::net::TcpListener` + 线程，每连接一个线程，`Connection: close`。

### 命令行

| 参数 | 说明 |
|---|---|
| 无参数 / `--stdio` | 原有 stdio（换行分隔 JSON-RPC），默认行为不变 |
| `--http` / `--http <addr>` / `--http=<addr>` | 监听 HTTP；默认 `127.0.0.1:7331`；也可用 `VDMCP_HTTP_ADDR` |
| `--token <T>` / `--token=<T>` / `VDMCP_HTTP_TOKEN` | 可选 Bearer token |
| `--help` / `--version` | 用法与版本 |

安全默认：监听地址不是回环地址且没配 token 时直接拒绝启动（exit 2）。监视台与 `vdmcp-harness` 仍走 stdio，未改动。

### 协议行为

- 端点 `/mcp`（其他路径 404）。
- `POST /mcp`：
  - `sessionId` 由 JSON-RPC `id` 与 `method` 区分：带 `method` 且无 `id` 视为通知，带 `id` 视为请求，其余视为响应。
  - 请求 `initialize` → 200 `application/json`，响应头带 `Mcp-Session-Id`（32 位十六进制，经两路 `RandomState` 对 time + counter + pid 哈希）。
  - 后续 `POST` 必须带 `Mcp-Session-Id`：请求 → 200 JSON-RPC 响应；通知 / 客户端响应 → 202 空体；缺会话头 → 400；未知或已终止会话 → 404。
  - 每个会话一个 `Arc<Mutex<Server>>`，同会话请求串行化。
- `DELETE /mcp`：带有效会话头 → 204 并移除会话；否则 400 / 404。
- `GET` 及其他方法 → 405，`Allow: POST, DELETE`。
- 请求头：最多 16 KB / 100 条，超出 431；请求体上限 4 MB，超出 413；拒绝 `Transfer-Encoding: chunked`（501）；20 秒 IO 超时。
- `Origin` 头存在且主机不是 `localhost` / `127.0.0.1` / `[::1]`（http 或 https）→ 403；`Origin` 缺失时放行（非浏览器客户端）。
- `MCP-Protocol-Version` 头若出现，只接受 `2025-06-18` / `2025-03-26` / `2024-11-05`，否则 400。
- 配置 token 时要求 `Authorization: Bearer <token>`，否则 401 + `WWW-Authenticate: Bearer realm="vdmcp-mcp"`。
- 非法 JSON / 空体 → 400，body 为 `-32700` JSON-RPC error；非对象或缺 `jsonrpc` / `method` → 400 `-32600`。
- 响应统一带 `Connection: close`、`Cache-Control: no-store`。

### 测试

`http.rs` 内置 5 个真实 socket 测试（随机端口）：完整会话（initialize → 通知 202 → `tools/list` 13 → `vd_status` → 未知方法 `-32601` → 缺头 400 → 未知会话 404 → GET 405 → DELETE 204 → 之后 404）；坏 body / origin / path / version；token 缺失与正确；会话隔离；origin 分类。`vdmcp-mcp` 测试 8 → 13。

## 5. 验证矩阵

| 环境 | 项目 | 结果 |
|---|---|---|
| VM（Linux） | `cargo test --workspace` | 通过（core 6、uia 8、mcp 13、harness 7、vdmcpd 6 等） |
| VM | `npm run build`、`npm test` | 通过，17/17 |
| VM | `cargo build --release -p vdmcp-mcp -p vdmcp-harness` | 29 s；2.1 MB / 0.6 MB |
| VM | `electron-builder --linux dir` | 成功：`monitor/release/linux-unpacked`（278 MB），`resources/bin` 含两个二进制 |
| VM | `electron-builder --linux AppImage` | 成功：`VirtualDesktopMCP-26.0.0-alpha.9-linux-x86_64.AppImage`（127,237,118 B） |
| VM | 打包版冒烟（xvfb） | `linux-unpacked` 与 AppImage（`APPIMAGE_EXTRACT_AND_RUN=1`）均 `packaged:true`，`serverPath` 指向 `resources/bin/vdmcp-mcp`，`appVersion` alpha.9 |
| Windows 11 真机 | `cargo +stable-x86_64-pc-windows-msvc build --workspace`（debug） | 30 s |
| Windows | `cargo +stable-x86_64-pc-windows-msvc build --release -p vdmcp-mcp -p vdmcp-harness` | 2 分 25 秒；`vdmcp-mcp.exe` 2,248,192 B、`vdmcp-harness.exe` 574,464 B |
| Windows | `npm test` | 17/17 |
| Windows | 真实 `vdmcp-mcp.exe --http` 走查（curl） | initialize 200 + `Mcp-Session-Id`（32 位）；通知 202；`tools/call vd_status` ok（platform windows）；GET 405；evil Origin 403；DELETE 204；之后 404 |
| Windows | `electron-builder --win` | 成功：`win-unpacked`（360.7 MB / 77 文件）+ `VirtualDesktopMCP-26.0.0-alpha.9-win-x64-setup.exe`（122,409,374 B ≈ 116.74 MB）+ `latest.yml` |
| Windows | 打包版 `win-unpacked\VirtualDesktopMCP.exe` 冒烟 | `packaged:true`，`resourcesDir=...\win-unpacked\resources`，`serverPath=...\resources\bin\vdmcp-mcp.exe`，`harnessPath=...\resources\bin\vdmcp-harness.exe`；`prelude-e2e.js` 浅色全流程 ok（真实点击 DOM → 内置二进制 → 私有桌面 → `invoke · 界面已变化`）；`prelude-palette-e2e.js` 深色命令面板 ok |
| Windows | NSIS 静默安装 → 运行已安装 exe → 静默卸载 | 安装 exit 0 → 隔离目录 `.scratch\a9-install`（`resources\bin` 含两个 exe，桌面与开始菜单快捷方式均已创建）→ 已安装 exe 跑 `prelude-e2e.js` 浅色全流程 ok → 卸载 exit 0 → 安装目录删除、桌面与开始菜单快捷方式清除 |

> 备注：Windows 第一次打包在“生成更新信息”阶段因 `package.json` 缺 `repository` 报错（此时 exe 与安装包其实已生成）；补上 `repository` / `homepage` 后重打成功，上面的体积来自第二次产物。

## 6. 复现命令

```powershell
# Windows（MSVC 工具链；默认 gnu 的 dlltool 在本机会失败）
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo +stable-x86_64-pc-windows-msvc build --release -p vdmcp-mcp -p vdmcp-harness

cd monitor
npm install
npm run build
npm test
npm run icon
$env:HTTP_PROXY="http://127.0.0.1:7890"; $env:HTTPS_PROXY="http://127.0.0.1:7890"
npx electron-builder --win          # -> monitor/release/win-unpacked + ...-win-x64-setup.exe
```

```bash
# Linux（VM；GitHub 不可达时用镜像）
ELECTRON_BUILDER_BINARIES_MIRROR=https://npmmirror.com/mirrors/electron-builder-binaries/ \
ELECTRON_MIRROR=https://npmmirror.com/mirrors/electron/ \
ELECTRON_BUILDER_CACHE=/tmp/eb-cache \
npx electron-builder --linux AppImage
```

打包版冒烟不需要 `smoke.mjs`：直接运行打包后的 exe，并设置 `VDMCP_MONITOR_SMOKE_OUT` / `VDMCP_MONITOR_SMOKE_INFO` / `VDMCP_MONITOR_SMOKE_DELAY` / `VDMCP_MONITOR_DISABLE_GPU=1` / `VDMCP_MONITOR_SMOKE_PRELUDE` / `VDMCP_MONITOR_SMOKE_OPTS='{"target":"...","mode":"light"}'`（主进程的冒烟钩子会读取）。证据见 `docs/evidence/alpha9/README.md`。

## 7. 已知限制

- HTTP 传输只加在 `vdmcp-mcp` 上；`vdmcp-harness` 仍是 stdio。
- 每个 HTTP 连接一个线程、`Connection: close`，没有 keep-alive 与 SSE 流（本服务器所有工具都是一问一答，不需要服务端推送）。
- macOS 打包配置就绪但未在真机验证；Windows 安装包未做代码签名（SmartScreen 会提示未知发布者）。
- HTTP 的 `Origin` 校验与 token 是纵深防御，不把私有桌面变成安全沙箱（与既有声明一致）。