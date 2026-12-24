# Alpha 18 — task history export (JSON / CSV) + SSE server-initiated messages

Version `26.0.0-alpha.18`, branch `v26.0`, license AGPLNC-3.0. This record
covers the two Alpha 18 deliverables: exporting the persisted task history, and
turning `GET /mcp` into an SSE stream for server-initiated MCP messages
(`notifications/vdmcp/*`) on the shared Streamable HTTP transport.

## 1. History export (monitor main process + task console)

### Store contract (`monitor/electron/task-history.cjs`)

- `EXPORT_FORMATS = ["json", "csv"]`; `exportHistory(file, format, { exportDir, now })`
  accepts only those two (case-insensitive, trimmed); anything else returns
  `{ ok: false, error: "不支持的导出格式：…" }`.
- Exports the **whole persisted store** (`loadHistory`), newest first, in the
  same order as the UI. The active text / state filter is irrelevant.
- No `exportDir` → `{ ok: false, error: "未配置导出目录" }`; an empty / missing
  store exports `count: 0` with an empty `entries` array (CSV still has the
  header row).
- File name `task-history-YYYYMMDD-HHmmss-SSS.<ext>` in local time
  (`exportStamp(now)`); an existing file is never overwritten — collisions get
  `-2`, `-3`, … before the extension. The directory is created recursively.
- Returns `{ ok: true, format, path, filename, count }` (`path` is absolute).
- Clearing the history deletes only the store file, never previously exported
  files.

JSON (`version: 1`, 2-space pretty print + trailing `\n`):

```json
{ "version": 1, "exported_at": "<ISO>", "count": 2, "entries": [ … ] }
```

Entries are the sanitised stored shape (`id`, `task_id`, `goal`, `desktop`,
`ok`, `cancelled`, `executed`, `total`, `ms`, `failed_step`, `recorded_at`).
Legacy entries without `failed_step.error` export `failed_step: null` / `error:
null` as they load.

CSV (`CSV_COLUMNS`): UTF-8 with BOM (`0xFEFF`), CRLF line endings, RFC 4180
quoting (a cell is quoted only when it contains `"`, `,`, `\r` or `\n`; a quote
inside is doubled), trailing CRLF. Header:

```text
recorded_at,recorded_at_ms,day,state,task_id,goal,desktop,executed,total,ms,failed_index,failed_op,failed_error
```

`recorded_at` is ISO-8601, `day` is the local `YYYY-MM-DD` of
`recorded_at_ms`, `state` is `completed` / `cancelled` / `failed`;
`failed_index` / `failed_op` / `failed_error` are empty when there is no
failed step.

### Main process, preload, renderer

- `main.cjs`: `historyExportDir()` → `VDMCP_MONITOR_EXPORT_DIR`, else (smoke
  mode) `<screenshot dir>/exports`, else `<userData>/exports`. New IPC
  `vdmcp:history:export` (trusted sender checked, format passed to the store).
- `preload.cjs`: `window.vdmcp.history.export(format)`.
- `TaskPanel.tsx`: plain-text hairline buttons `导出 JSON` / `导出 CSV`
  (`data-action="task-history-export-json"` / `-csv`, disabled while a write is
  in flight) in the history header next to 清空, plus one inline note
  `.task-history-export-note` (`已导出 <filename>（N 条）`, `title` = full path)
  after a successful export. Snapshot adds `history_export` (`format`,
  `filename`, `path`, `count` or `null`); clearing history resets it. No card,
  pill, badge or toast.

## 2. SSE stream on `GET /mcp` (`crates/vdmcp-http/src/lib.rs`)

- `LineHandler::event_hub(&self) -> Option<EventHub>` (default `None`): the
  transport asks once right after `initialize` creates the session handler.
- `EventHub` is a cloneable session outlet holding at most one attached
  `EventSink` (backed by an `mpsc::Sender<String>`). Server code pushes with
  `send` / `send_json` / `send_notification(method, params)` /
  `send_request(id, method, params)`. With no stream attached — or after the
  client went away — pushes return `false` and are dropped (best-effort, no
  replay buffer).
- `GET /mcp` requires `Mcp-Session-Id` (missing → 400, unknown → 404) and
  `Accept` containing `text/event-stream` as a media type (parameters ignored,
  comma-separated list allowed; missing → 406). A session supports one stream:
  a concurrent second GET → 409 Conflict.
- Success: `200 OK`, `Content-Type: text/event-stream; charset=utf-8`,
  `Cache-Control: no-cache`, `Connection: close`, `X-Accel-Buffering: no`,
  immediately followed by the comment `: connected`.
- Messages are sent as SSE `event: message` frames with `data: <json-rpc>`; a
  payload containing newlines gets one `data:` line per line. A `: keep-alive`
  comment is emitted when nothing was written for the heartbeat interval
  (default 15 s, `HttpServer::with_heartbeat` for tests). No `id:` / `retry:`
  fields and no `Last-Event-ID` replay.
- While a stream is open, `POST /mcp` keeps working on the same session (the
  handler mutex is not held by the stream thread).
- `DELETE /mcp` drops the session handler immediately (the stream holds only
  the hub / flags), detaches the sink and closes the SSE socket; further hub
  pushes return `false`. A client disconnect is noticed by a small peek +
  timeout loop, which detaches the sink and resets the single-stream flag so a
  later GET can re-attach. `vdmcp-mcp` exposes no hub: its stream is valid and
  answers heartbeats only.

## 3. Harness notifications (`crates/vdmcp-harness/src/lib.rs`)

- `Server` owns the hub it returns from `event_hub()` and hands a clone to its
  `Harness` (`set_event_hub`); every `TaskCell` keeps a hub clone so the
  background worker can emit without borrowing the harness.
- Method `notifications/vdmcp/task`, params:
  `{ event, task_id, task, step? }` where `task` is the same row shape as a
  `vd_task_status {}` list entry (`task_id, goal, desktop, state, running,
  current_op, executed, total, pid, window, step_count, ok_count, failed_count,
  last_run`). Events:
  - `started` — `vd_task_start` succeeded (`task` row at state `open`);
  - `running` — `vd_task_run` accepted (sync and `wait:false`), with the live
    row (`running: true`, `total` set);
  - `progress` — after each executed step (sync run, background worker, and
    `vd_task_step`), carrying `step: { index, op, ok, error, ms }`;
  - `finished` — run ended (success, failure, or cancelled); `task.last_run`
    carries the summary, including `failed_step.error`;
  - `renamed` — `vd_task_rename` succeeded, `task.goal` holds the new label;
  - `closed` — `vd_task_close` removed the task (`task` omitted).
  Ordering: the background worker emits `finished` before waking waiters, so a
  concurrent `vd_task_close` cannot deliver `closed` before `finished`.
- Method `notifications/vdmcp/cap`, params `{ max_running, running_count }`,
  emitted after `vd_task_set_max_running` succeeds (not emitted for invalid
  values).
- Stdio mode keeps working with a detached hub (pushes are no-ops). HTTP
  sessions receive these notifications only on their `GET /mcp` stream.

## 4. Verification

- Unit: `npm test` **28/28** (`task-history.test.mjs` +4: JSON structure,
  CSV BOM/CRLF/RFC-4180 round-trip, format rejection + collision suffixes +
  empty store, legacy entry nulls). `cargo test --workspace` **51** tests
  green: core 7, harness lib 9 (+1 cap-SSE HTTP test), harness parallel 11,
  vdmcp-http 8 (+1 hub push / heartbeat / 409 / multi-line / DELETE test),
  vdmcp-mcp 10, vdmcp-uia stub 6.
- Linux VM: release binaries `26.0.0-alpha.18`; `verify-harness-sse.mjs`
  against the real release harness (`linux-harness-sse.json`): connected, cap
  notification, 409 on second GET, SSE EOF after DELETE. Seeded two-entry store
  (B today + error, A yesterday) → dev `linux-history-verify.*` and
  `packaged-linux-history-verify.*` pass the full `verify` phase including
  JSON/CSV export; exported files (`linux-export.*`,
  `packaged-linux-export.*`) validated for BOM, CRLF, 13 columns, 2 rows,
  error in `failed_error`, empty failed columns for the ok row.
- Windows 11 real machine: dev `state-history-record/verify/verify-dark/clear.*`
  all exit 0 / `ok:true`, store deleted by clear, exported JSON/CSV validated
  (`win-dev-export.*`); packaged `packaged-history-record/verify/clear.*` and
  exports (`win-packaged-export.*`) `ok:true`; silent install →
  `installed-history-verify.*` + exports (`win-installed-export.*`) `ok:true`,
  then silent uninstall exit 0, install dir removed, 0 residual processes;
  9/9 older preludes pass (`regression-summary.json`); `packaged-win-env.*`
  reports `appVersion 26.0.0-alpha.18`, `packaged:true`, bundled paths.
- Real harness SSE on Windows (`win-harness-sse.json` release build,
  `win-packaged-harness-sse.json` bundled binary): `ok:true`, 9 SSE frames:
  cap `max_running=1`, then for one real background task `started → running →
  progress(step 0, 1) → finished(2/2 ok) → renamed → closed`, cap
  `max_running=2` afterwards, 409 on a second GET, EOF after DELETE.
- Packages: Windows setup 122,602,606 B; `win-unpacked` 79 files /
  378,817,197 B (`vdmcp-harness.exe` 882,688 B, `vdmcp-mcp.exe` 2,298,368 B).
  Linux AppImage 127,384,743 B; `linux-unpacked` 74 files / `du -sb`
  291,257,219 B (file-size sum 291,240,835 B; `vdmcp-harness` 892,256 B,
  `vdmcp-mcp` 2,226,304 B).

## 5. Deliberate limits

- Notifications are best-effort live events: no queueing while detached, no
  `Last-Event-ID` replay, and no automatic reconnection policy in the
  transport (clients reconnect with a fresh `GET /mcp`).
- The monitor task console still polls `vd_task_status`; SSE notifications are
  consumed by external MCP Streamable HTTP clients. Wiring the monitor to the
  harness SSE stream is left for a later alpha.
- Exports contain whatever is in the store (up to 50 entries); there is no
  date-range or per-task export filter.