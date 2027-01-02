# Alpha 26 — macOS real transport paths: cross-session `vd_attach`, Streamable HTTP, harness task attach

<!-- GitHub@StarsailsClover -->

Version `26.0.0-alpha.26`. Branch `v26.0`, 2027-01-02.

## 0. Goal

Alpha 24/25 proved the macOS backend and the stdio MCP / harness path. Three
product paths that monitors and remote agents actually use were still only
tested on Windows or in-process on Linux:

1. **`vd_attach` across processes/sessions** — a second MCP session joins a
   desktop opened by another session, drives it, and detaching leaves the
   owner's desktop alive. On macOS this rides on the registry-file `Desktop::open`
   + live pid-list re-read (`pids()`), never exercised through the real server.
2. **MCP over Streamable HTTP (`--http`)** — the macOS job only ran stdio
   smokes; token / Origin / session guards and session lifecycle over real
   sockets were covered by `vdmcp-http` unit tests on Linux only, never with
   the real `vdmcp-mcp` binary driving a desktop on macOS.
3. **Harness over `--http` + attaching to a harness task desktop** — the flow
   the Electron monitor uses (list harness tasks → attach → stage the window)
   was never run end-to-end on macOS, and the task desktop is created by a
   *different process* (the harness's embedded `vdmcp-mcp` child).

## 1. What changed

| File | Change |
| --- | --- |
| `crates/vdmcpd/src/main.rs` | new subcommand `vdmcp desktop http-smoke --server <vdmcp-mcp> --harness <vdmcp-harness> --target <vdmcp-target> --out <dir> [--timeout 15]`. A tiny blocking HTTP/1.1 client (`http_request` + `HttpMcp` session helper) drives two spawned services (`vdmcp-mcp --http 127.0.0.1:<p1>`, `vdmcp-harness --http 127.0.0.1:<p2> --server <vdmcp-mcp>`) with bearer tokens passed through `VDMCP_HTTP_TOKEN` / `VDMCP_HARNESS_HTTP_TOKEN` (not argv). |
| `.github/workflows/ci.yml` | macOS job runs `desktop http-smoke` into `docs/evidence/alpha26-macos/http/` (log `http-smoke.log`) and uploads artifact `macos-http-smoke`. |
| version | `26.0.0-alpha.26` everywhere. |

No production code changes: this pass is verification-only. If the smoke finds
a macOS defect in the backend/servers the fix lands here as well.

## 2. What `desktop http-smoke` covers

### Phase A — `vdmcp-mcp --http` (one process, real sockets, bearer token)

Guards: `initialize` without `Authorization` → 401 + `WWW-Authenticate: Bearer
realm="vdmcp-mcp"`; wrong token → 401; foreign `Origin: http://evil.example` →
403; `tools/list` without `Mcp-Session-Id` → 400; unknown session → 404.

Session A (server process 1): `initialize` (serverInfo `vdmcp-mcp`, 32-hex
session id, `notifications/initialized` → 202) → `tools/list` (13 tools incl.
`vd_attach`) → `vd_open {}` → desktop `vdmcp-<pid>-0` → `vd_launch` probe
(`--log http-attach-target.log`, `wait:true`) → `vd_windows` shows the hwnd →
`vd_screenshot` PNG image block, ≥ 2 colours, saved as `http-mcp-screenshot.png`.

Session B (same server, second `initialize` → different session id):
`vd_attach {desktop}` → `attached: true`, `verified`, `qualified_name`, windows
count ≥ 1; `vd_list` in B shows the desktop `attached: true`; `vd_windows`
includes the hwnd; `vd_find "点击 Increment 按钮"` → `Increment` score 100;
`vd_act` invoke → `changed: true`. Then **session A** scans and sees
`Count: 1` — the two sessions act on the same desktop. Negatives from B:
`Default` → "cannot be attached"; `vdmcp-999999-9` → "cannot open desktop";
re-attaching the same desktop → "already managed".

Detach: B `vd_close_desktop` → `attached: true, detached: true, killed: []`;
B's `vd_list` empty. Owner survives: A still lists the desktop as not attached,
`vd_windows` still shows the hwnd, `vd_scan` still reads `Count: 1`; A invokes
Increment again and reads `Count: 2`. B `DELETE /mcp` → 204, reusing B's
session → 404. Cleanup: A `vd_close {pid}`, `vd_close_desktop` (`attached:
false`), `vd_list` empty, `DELETE` → 204, and after the reaper thread runs
`kill(pid, 0)`/`Desktop::kill` reports the probe gone.

### Phase B — `vdmcp-harness --http` + attaching to a task desktop

Guard: no token on harness → 401 + `WWW-Authenticate: Bearer
realm="vdmcp-harness"`. Session H: `initialize` (serverInfo `vdmcp-harness`,
notification 202), `tools/list` (6 `vd_task_*` tools), missing / unknown
session → 400 / 404.

`vd_task_start {}` (no desktop name) → harness spawns its own `vdmcp-mcp`
child, opens desktop `vdmcp-<inner pid>-0` (must pass the attach scheme), task
`task-1`, `verified: true`. Session C on the **`vdmcp-mcp --http` process**
(a third process from the task desktop's owner) attaches *before* any window
exists → `attached: true`, `windows: 0`.

H runs a 6-step plan: `launch` probe on the task desktop → `windows` → `find` →
`act invoke` → `expect text "Count: 1"` → `screenshot`; 6/6 executed.
C's `vd_windows` on the task desktop now shows the probe hwnd/pid (the macOS
registry pid list is shared through the registry file, re-read on each call);
C scans → `Count: 1` + `Increment`; C invokes Increment → `changed: true`.
H runs a 2-step plan: `expect text "Count: 2"` → `screenshot`; 2/2 — the
action posted by the attached session landed on the task desktop.

C `vd_close_desktop` → `attached: true, detached: true, killed: []`, C list
empty; H `vd_task_status` still `state: open`, same pid/window,
`failed_count: 0`. C `DELETE` → 204, reuse → 404. H `vd_task_close` → `killed`
contains the probe pid, `vd_task_status` errors (forgotten), probe gone; H
`DELETE` → 204, reuse → 404.

## 3. Local verification

_Pending._

## 4. CI run

_Pending._

## 5. Known limits / next candidates

- Still no personal Mac hardware run; no DMG / Developer ID signing.
- Not covered on macOS yet: the packaged Electron monitor driving a desktop
  end-to-end (its env smoke only proves the app launches and reports version /
  server paths); Windows Authenticode signing remains blocked on a certificate.
