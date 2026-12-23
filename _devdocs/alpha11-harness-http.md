# Alpha 11 — Harness 的 Streamable HTTP 传输与共享 `vdmcp-http`

> 版本：`26.0.0-alpha.11` ・ 日期：2026-12-23 ・ 许可证：AGPLNC-3.0

Alpha 9 给 `vdmcp-mcp` 开了 `--http`，但内置 Harness（`vdmcp-harness`）仍然只会说 stdio：远程 / 常驻的 Agent 想走 HTTP，只能先连 `vdmcp-mcp`，拿不到 `vd_task_*` 那套任务模型。Alpha 11 把 Streamable HTTP 传输从 `vdmcp-mcp` 抽出来做成共享 crate `vdmcp-http`，让 **Harness 与 MCP 控制面各自监听一个端口**（`7332/mcp` 与 `7331/mcp`），同一套会话、Origin、Bearer token 规则，协议与工具语义不变。

## 1. 共享传输 crate `vdmcp-http`（`crates/vdmcp-http`）

- 不引入任何新的外部依赖（仅 `serde_json`），沿用原 `vdmcp-mcp/src/http.rs` 的 HTTP/1.1 解析、路由与校验逻辑，逐条迁移。
- 公开 API：
  - `trait LineHandler: Send + 'static { fn rpc_line(&mut self, line: &str) -> Option<String>; }` — 一个换行分隔的 JSON-RPC 服务实例（请求行 → 响应行；通知返回 `None`）。方法名用 `rpc_line` 是为了不与各 crate 既有的固有 `handle_line` 冲突。
  - `HttpServer<F, T>` — `bind(addr, token, realm, factory) -> io::Result<Self>`、`local_addr()`、`run()`；`F: Fn() -> T + Send + Sync + 'static`，**每个 `initialize` 调一次 `factory`**，得到该会话独占的 handler（`Arc<Mutex<T>>`），后续 `POST` / `DELETE` 只操作该实例。
  - `serve(name, version, addr, token, factory)` — 绑定并打印一行启动信息到 stderr：`"{name} {version} — Streamable HTTP listening on http://{addr}/mcp (POST JSON-RPC 2.0; Ctrl-C to stop)"`。
  - 常量：`MCP_PATH = "/mcp"`、`SUPPORTED_PROTOCOL_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"]`。
  - 工具函数：`is_local_origin(origin)`（`localhost` / `127.0.0.1` / `[::1]`，http 或 https）、`is_loopback(addr) -> Option<bool>`（可解析且解析结果全为回环 → `Some(true)`）。
- 路由行为与原实现一致：仅 `/mcp`（查询串忽略）；`POST initialize` → `200` + JSON-RPC 响应 + 32 位十六进制 `Mcp-Session-Id`；其余 `POST` 必须带 `Mcp-Session-Id`（缺失 `400`、未知 `404`）；通知/客户端响应 → `202` 空体；`DELETE` + 会话头 → `204`（会话不存在 `404`，缺失 `400`）；`GET` → `405` + `Allow: POST, DELETE`；外来 `Origin` → `403`；Bearer token 只认 `Authorization: Bearer <T>`，失败 `401` + `WWW-Authenticate: Bearer realm="<realm>"`（每个服务用各自的名字作 realm：`vdmcp-mcp` / `vdmcp-harness`）；空体/坏 JSON → `400` + `-32700`；非对象/批量/非 `2.0`/缺 `method` → `400` + `-32600`；不支持的 `MCP-Protocol-Version` → `400`；请求头上限 16 KB / 100 条、请求体上限 4 MB、20 s IO 超时。
- 会话 ID 仍由 `RandomState`（OS 随机盐）双哈希拼出 128 位十六进制，不用额外随机库。

## 2. `vdmcp-mcp` 改为薄适配层（`crates/vdmcp-mcp/src/http.rs`）

- 原 716 行实现缩为适配层：`impl LineHandler for Server { fn rpc_line(..) { self.handle_line(line) } }`、`DEFAULT_HTTP_ADDR = "127.0.0.1:7331"`、`serve(addr, token)` 调 `vdmcp_http::serve(SERVER_NAME, VERSION, addr, token, Server::new)`，并重导出 `HttpServer`、`LineHandler`、`MCP_PATH`、`SUPPORTED_PROTOCOL_VERSIONS`、`is_local_origin`、`is_loopback`，保持 `vdmcp_mcp::http::*` 与 `main.rs` 的用法不变。
- 原 5 个基于真实 socket 的传输测试迁到 `vdmcp-http`（改用固定应答的 `Stub` handler），并补充 `session_handler_is_dropped_on_delete`（`DELETE` 后 handler 立即 `Drop`，计数器归零）与 `loopback_addr_classification`；`vdmcp-mcp` 自身保留一条真实 `Server` 的 socket 集成测试 `real_server_speaks_streamable_http_end_to_end`：`initialize` → `notifications/initialized`（202）→ `tools/list` 13 个 `vd_*` → `tools/call vd_status` 成功 → `DELETE`（204）→ 复用会话 `404`。

## 3. `vdmcp-harness` 新增 `--http`（`crates/vdmcp-harness`）

- CLI（`src/main.rs`）：`--http [ADDR]`（地址可选，缺省取 `VDMCP_HARNESS_HTTP_ADDR`，再缺省 `127.0.0.1:7332`）、`--http=<addr>`、`--token <T>` / `--token=<T>`、`--stdio`（回到默认）、`--server <path>`（两种传输都生效）。token 取值顺序：`--token` → `VDMCP_HARNESS_HTTP_TOKEN` → `VDMCP_HTTP_TOKEN`。
- 安全门：`is_loopback(addr) == Some(false)` 且没有 token → 打印拒绝信息并 `exit 2`；stdio 模式与 `--version` / `--help` 不变。`--help` 文案列出上述用法、环境变量与两传输的差异。
- 库侧（`src/lib.rs`）：`impl LineHandler for Server`、`DEFAULT_HTTP_ADDR = "127.0.0.1:7332"`、`serve_http(addr, token, server_path)`。每个 HTTP 会话由 `serve_http` 的工厂新建一个 `Server::new(Harness::new(server_path.clone()))`：**独立的 `tasks` 表与 `next_task`，独立且懒启动的内嵌 `vdmcp-mcp` 子进程**；`vd_task_status {}` 不触发子进程启动。
- 会话清理：`DELETE /mcp` 从会话表移除并 `drop` 该 handler（在锁外 drop，不阻塞其他会话）；`Harness::drop` 先对仍 open 的任务调用 `vd_close_desktop`，随后 `McpClient::drop` kill + wait 内嵌 `vdmcp-mcp` 子进程。stdio 模式退出（stdin EOF）走同一条 Drop 路径，行为不变。
- 新增测试 `http_transport_serves_task_tools_and_ends_sessions`（真实 socket）：`initialize` 的 `serverInfo` 为 `vdmcp-harness` / 当前版本、协议 `2025-06-18`；`notifications/initialized` → 202；`tools/list` 恰为 6 个 `vd_task_*`；`vd_task_status {}` → `{ok:true, tasks:[]}`；缺会话头 → 400；`DELETE` → 204，再复用 → 404。

## 4. 版本与验证

- 版本统一 `26.0.0-alpha.11`：workspace `Cargo.toml`、`Cargo.lock`、`monitor/package.json`、`monitor/package-lock.json`、`monitor/electron/mcp-client.cjs` 默认 `clientVersion`。
- VM（Linux）：
  - `cargo test --workspace` 全过：core 7、harness 8（原 7 + HTTP 1）、vdmcp-http 7、mcp 10（原 9 + HTTP 1）、uia stub 6。
  - `npm run build` 成功，`npm test` 17/17。
  - release 构建 `vdmcp-mcp` / `vdmcp-harness`（10.8 s），两者 `--version` 均为 `26.0.0-alpha.11`；`vdmcp-harness --http 0.0.0.0:7399` 无 token 拒绝启动，退出码 2。
  - 双进程真 socket 冒烟（`docs/evidence/alpha11/linux-http-smoke.json`）：`vdmcp-mcp --http 127.0.0.1:7331` 与 `vdmcp-harness --http 127.0.0.1:7332 --server .../vdmcp-mcp` 并存；mcp `initialize` → `serverInfo.name=vdmcp-mcp`、13 工具、通知 202、`DELETE` 204、复用 404；harness `initialize` → `serverInfo.name=vdmcp-harness`、6 个 `vd_task_*`、通知 202、`vd_task_status {}` → `{ok:true,tasks:[]}`、缺会话头 400、`DELETE` 204、复用 404。
- Windows 11（10.0.28020，125% 缩放）：
  - MSVC debug（11.98 s）与 release workspace（1 min 53 s）均通过；`target/release` 两个二进制 `--version` 均为 `26.0.0-alpha.11`。
  - `cargo test -p vdmcp-http -p vdmcp-harness -p vdmcp-core`：vdmcp-http 7、harness 8、core 7 全过。
  - 真机 HTTP E2E（`docs/evidence/alpha11/win-http-live/`，`e2e-report.json` 20 项检查全过）：`vdmcp-harness.exe --http 127.0.0.1:7332 --server target\debug\vdmcp-mcp.exe` 与 `vdmcp-mcp.exe --http 127.0.0.1:7331` 并存；harness 握手（`serverInfo` = `vdmcp-harness` / `26.0.0-alpha.11`、32 位会话 ID）→ 6 个 `vd_task_*` → `vd_task_status {}` 空列表 → `vd_task_start`（懒启动内嵌 `vdmcp-mcp` 子进程，私有桌面 `vdmcp-<pid>-0`）→ `vd_task_run` 6 步计划（`launch` target、`windows`、`find Increment`、`act invoke`、`expect text "Count: 1"`、`screenshot`）6/6 成功、总耗时约 1 s → `vd_task_status` 显示 `state=open`、`step_count=6`、`failed_count=0` → `vd_task_close` 成功 → 缺会话头 400 / 未知会话 404 → `DELETE` 204、复用 404，且内嵌 `vdmcp-mcp.exe` 子进程在 `DELETE` 后退出 → 第二实例 `--token` 强制 Bearer（无 token 401 + `realm="vdmcp-harness"`、错 token 401、对 token 200、带 token 但缺会话头 400、带 token 列表 200、`DELETE` 204）→ 外来 `Origin` 403 → 结束后无残留 `vdmcp-*` 进程。任务截图 `task-1-1.png`（4321 B，480×320）显示 target 窗口 `Count: 1`。
  - 打包（Windows `npm run dist:win`）：`VirtualDesktopMCP-26.0.0-alpha.11-win-x64-setup.exe`（122,443,449 B）；`win-unpacked` 360.8 MB / 76 文件，`resources\bin\vdmcp-{mcp,harness}.exe` 均为 `26.0.0-alpha.11`；打包版环境探测（`docs/evidence/alpha11/packaged-win-env.*`）`packaged: true`、`appVersion: 26.0.0-alpha.11`、`serverPath` / `harnessPath` 指向 `win-unpacked\resources\bin`。打包版内置二进制直连真 HTTP E2E（`packaged-http/`，端口 7334）：启动行、握手、6 工具、`vd_task_start`、`vd_task_run` 5 步（launch target → find Increment → act invoke → expect `Count: 1` → screenshot）、`vd_task_close`、`DELETE` 204 后再用 404，8/8 检查通过，截图 4321 B。静默安装 `setup.exe /S /D=%TEMP%\vdmcp-a11-install` 退出码 0，安装目录含 `VirtualDesktopMCP.exe`、`Uninstall VirtualDesktopMCP.exe`、`resources\bin\vdmcp-{mcp,harness}.exe`（`--version` 均 alpha.11）；已安装副本直连真 HTTP E2E（`installed-http/`，端口 7335）同样 8/8 通过；`Uninstall VirtualDesktopMCP.exe /S` 退出码 0，目录已移除，无残留进程。
  - 打包（Linux `npm run dist:linux`）：`VirtualDesktopMCP-26.0.0-alpha.11-linux-x86_64.AppImage`（127,290,260 B）与 `linux-unpacked`（278 MB），内置 `resources/bin/vdmcp-{mcp,harness}` 均 alpha.11；`xvfb-run` 冒烟环境探测（`packaged-linux-env.*`）退出码 0、`packaged: true`、`appVersion: 26.0.0-alpha.11`、`serverPath` / `harnessPath` 指向 `resources/bin/`；打包二进制双端口 HTTP 冒烟（`packaged-linux-http.json`，7341/7342）：mcp 13 工具、harness 6 工具，`DELETE` 204、复用 404，全过。
- 证据：`docs/evidence/alpha11/`（README 说明每个文件的运行方式与断言）。