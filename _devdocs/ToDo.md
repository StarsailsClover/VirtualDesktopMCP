# VirtualDesktopMCP ToDo

<!-- GitHub@StarsailsClover -->

> 开始：2026-12-21（Asia/Shanghai）｜ 目标：v26.0 Alpha 1 桌面后端 + 冒烟 CLI
> 主开发在云主机 Linux；Windows（ZC的STRIKE6）用于实机验证。

## v26.0 Alpha 1

- [x] 仓库骨架：workspace、LICENSE（AGPLNC-3.0）、README（EN/ZH）、CHANGELOG、CONTRIBUTING、CI
- [x] `vdmcp-core`：Desktop 对象（create / verify / close / unique_name）
- [x] `vdmcp-core`：launch（CreateProcessW + lpDesktop）、windows / windows_of / wait_for_window、kill
- [x] `vdmcp-core`：capture（PrintWindow → GetDIBits → RGBA → PNG）
- [x] `vdmcp-core`：input（move / click / type_text / press_key / release_key，全部 PostMessage）
- [x] `vdmcp-target`：冒烟探针窗口
- [x] `vdmcp`：doctor / desktop list / desktop smoke（JSON 报告）
- [x] Linux `cargo check` + `cargo test` 通过；`cargo check --target x86_64-pc-windows-msvc` 通过
- [x] Windows 实机（ZC的STRIKE6，Win11 10.0.28020，125% 缩放，非管理员）：`cargo build` + `cargo test` + `desktop smoke` 通过（证据 `docs/evidence/alpha1/`）
- [x] 推送到 GitHub `StarsailsClover/VirtualDesktopMCP`（默认分支 `v26.0`）


## v26.0 Alpha 2

- [x] `vdmcp-uia` crate: pure rules (normalise / candidates / score / decisive threshold / Pane mapping / automation id)
- [x] `vdmcp-uia`: Rust IUIAutomation client (MTA COM, ElementFromHandle, descendants, client-rect clipping, capabilities, value)
- [x] `vdmcp-uia`: stability probe (120 ms, 160/90 px search, 4 px threshold)
- [x] `vdmcp-uia`: semantic invoke chain Invoke → Toggle → SelectionItem → LegacyIAccessible → PostMessage click
- [x] `vdmcp-uia`: ValuePattern get/set, window signature
- [x] `vdmcp-target`: Button / CheckBox / Static / Edit child controls
- [x] `vdmcp desktop uia-smoke` + 6 unit tests (Linux) + Windows cross-check
- [x] Windows 实机：`uia-smoke` 18 项检查全部通过（证据 `docs/evidence/alpha2/`）；Alpha 1 `desktop smoke` 回归通过

## v26.0 Alpha 3

- [x] `vdmcp-mcp` crate: stdio JSON-RPC 2.0 server (initialize / ping / tools/list / tools/call; notifications ignored; protocol errors -32700/-32601/-32602)
- [x] 12 tools: vd_status, vd_open, vd_list, vd_windows, vd_launch, vd_screenshot (PNG image block), vd_scan, vd_find, vd_act (invoke / set_value + probe + after-check), vd_input, vd_close, vd_close_desktop
- [x] Window handles restricted to windows on managed virtual desktops
- [x] `vdmcp-uia`: Control.toggle_state in scan + signature (checkbox change visible)
- [x] `vdmcp-mcp`: PMv2 DPI awareness (fixes posted click coords scaled 1.25x at 125% scaling)
- [x] `vdmcp desktop mcp-smoke` end-to-end client (6 unit tests in vdmcp-mcp, Linux stdio pipe test, Windows cross-check)
- [x] Windows 实机：`mcp-smoke` 18/18 通过（证据 `docs/evidence/alpha3/`）；`uia-smoke` / `desktop smoke` 回归通过

## v26.0 Alpha 4

- [x] `vdmcp-harness` crate (lib + bin): stdio MCP server exposing 6 `vd_task_*` tools; spawns `vdmcp-mcp` as a child and calls its tools as an MCP client (stdio JSON-RPC 2.0, initialize once)
- [x] Tools: vd_task_start / vd_task_run / vd_task_step / vd_task_status / vd_task_screenshot / vd_task_close
- [x] Step language: open, launch, windows, scan, find, act, input, screenshot, sleep, expect (text / toggle / value / log / last / file_exists), close, close_desktop
- [x] Task state: desktop, pid, current window, out_dir screenshots, step counters, history, last result; Drop closes open desktops
- [x] Large inner results trimmed (controls_count, top 3 candidates)
- [x] 7 unit tests (Linux) + `cargo check --target x86_64-pc-windows-msvc`
- [x] `vdmcp desktop harness-smoke` end-to-end (17-step plan, 12 checks)
- [x] Windows 实机：`harness-smoke` 12/12 通过（证据 `docs/evidence/alpha4/`）；`mcp-smoke` / `uia-smoke` / `desktop smoke` 回归通过；无残留进程

## 后续

- [ ] Alpha 5：Electron 监视台（PFQE 壳 + React 19 + Sails + Lucide）
- [ ] Alpha 6+：Streamable HTTP transport、多桌面并行、打包、Harness 自身以 lpDesktop 运行并回连
