# Alpha 29 — diagnostics bundle (one-click export, verified on the macOS runner)

Version `26.0.0-alpha.29`. Branch `v26.0`, 2027-01-02. Runner: GitHub
`macos-26-arm64` (macOS 26.7.3 25G342).

## 1. Goal and scope

Alpha 28 finished the platform copy. The remaining optional items in
`ARCHITECTURE` → "Next layers" are custom harness host desktop naming (Windows
`lpDesktop` only, not verifiable on the Linux VM), per-step history replay
(needs a history schema change) and EN/ZH switching (large i18n sweep that
would destabilise every prelude/DOM text assertion). Alpha 29 takes the
**diagnostics bundle**: a single support artifact an end user (or an agent on
their behalf) can attach to a bug report, fully testable on the Linux VM and
on the packaged macOS runner.

| File | Change |
| --- | --- |
| `monitor/electron/diagnostics.cjs` | new, pure Node (no Electron imports): `createLogRing`, `sanitizeSnapshot`, `crc32`, `zipStore`, `parseStoreZip`, `bundleStamp`, `buildBundle`, `exportDiagnostics` |
| `monitor/electron/main.cjs` | wraps `console.log/info/warn/error` into a 2000-line / 512 KiB log ring (stdout untouched); new `vdmcp:diagnostics:export` IPC handler (trusted-sender check, fixed export dir + filename, env block, task-history entries, log lines) |
| `monitor/electron/preload.cjs` | frozen `diagnostics.export(snapshot)` bridge entry |
| `monitor/src/api.ts`, `src/types.ts` | `exportDiagnostics()` wrapper + `DiagnosticsExportReply` / `VdmcpBridge.diagnostics` types |
| `monitor/src/App.tsx` | `handleExportDiagnostics()` (UI snapshot → IPC → `pushLog("ok", "诊断包已导出：<path>")`), palette command `导出诊断包`, `__VDMCP_SMOKE__().diagnostics` = last exported path |
| `monitor/src/components/Sidebar.tsx` | footer icon button `data-action="export-diagnostics"` (spinner while exporting) |
| `monitor/src/components/CommandPalette.tsx` | new `download` icon |
| `monitor/scripts/prelude-diagnostics-e2e.js` | new real-DOM prelude: new desktop → activity tab → sidebar export button → wait for `snapshot().diagnostics` → confirm log line visible; returns `{ok, steps, path, logSeen, state}` |
| `monitor/scripts/verify-packaged-e2e.mjs` | new run kind `diag`: opens the exported zip with `parseStoreZip` and checks entries/manifest/env/snapshot/history/log/redaction/export dir |
| `monitor/tests/diagnostics.test.mjs` | new: 9 unit tests |
| `monitor/tests/verify-packaged-e2e.test.mjs` | +3 diag tests (valid bundle, missing/corrupt/misplaced/mismatched, unredacted secret), `VERSION` → alpha.29 |
| `.github/workflows/ci.yml` (macos job) | output dir → `docs/evidence/alpha29-macos/`; adds `run_smoke diag-light prelude-diagnostics-e2e.js light`; verify step adds `--run "diag-light:diag:light:$OUT_DIR/diag-light"`; artifact path updated |
| version | `26.0.0-alpha.29` everywhere |

### Bundle format

One stored (uncompressed, method 0) ZIP written by `zipStore` (no external
deps; fixed DOS timestamp, UTF-8 names) with five fixed entries:

| Entry | Content |
| --- | --- |
| `manifest.json` | `{schema: 1, tool: "vdmcp-monitor", version, generated_at, platform, files: [{name, bytes} × 4]}` |
| `env.json` | main-process env: `appVersion`, `electron`, `chrome`, `node`, `v8`, `platform`, `arch`, `packaged`, `serverPath`, `harnessPath`, `resourcesDir`, `userData`, `exportDir`, `historyFile`, `smoke`, `pid`, `logLines`, `logDropped` |
| `snapshot.json` | renderer UI snapshot: `selected_desktop`, `app {version, theme, live, tab, actions_open, palette_open}`, `env`, `status`, `windows`, `tasks`, `activity` (last 60) |
| `task-history.json` | `{schema: 1, exported_at, count, entries}` from the persisted task-history store (`loadHistory`) |
| `main.log` | last main-process console lines from the ring, `<ISO time> [<level>] <text>` |

Bounds and redaction: snapshot serialized ≤ 256 KiB; strings ≤ 2000 chars;
arrays/objects ≤ 100 items; depth ≤ 6; cycles → `[circular]`; keys matching
`token|secret|password|passwd|authorization|cookie|api_key|credential` →
`[redacted]`; log ring ≤ 2000 lines / 512 KiB, per-line ≤ 2000 chars, ANSI
stripped. Filename `vdmcp-diagnostics-<YYYYMMDD-HHmmss-SSS>.zip` in the
exports directory (`<userData>/exports`, smoke mode `<out>/exports`,
`VDMCP_MONITOR_EXPORT_DIR` override), collision suffix `-2`, `-3`; temp file
then rename. The renderer only supplies the snapshot — never a path.

## 2. Check matrix (`diag` run, 25 checks with `--macos-copy`, 24 without)

| Group | Checks |
| --- | --- |
| common (8) | `log_has_prelude_line`, `prelude_ok`, `state_json`, `state_bridge`, `state_version`, `png_signature`, `png_dimensions` (≥1000×600), `theme_matches_mode` |
| steps (4) | `step:click:new-desktop`, `step:tab:activity`, `step:click:export-diagnostics`, `step:diagnostics-exported` |
| prelude (2) | `prelude_log_seen` (activity log shows `诊断包已导出` + path), `prelude_path` (basename matches `vdmcp-diagnostics-YYYYMMDD-HHmmss-SSS(-N)?.zip`) |
| zip (5) | `diag_export_dir` (zip lives in `<base dir>/exports`), `diag_zip_exists`, `diag_zip_valid` (parse + CRC), `diag_entries` (5 fixed names), `diag_manifest` (schema/tool/version + 4 file sizes match) |
| contents (5) | `diag_env` (version, `packaged: true`, platform string; `--macos-copy` adds `diag_env_platform_macos` = `darwin`), `diag_snapshot` (`app.version`, `selected_desktop` starts with `vdmcp-` and equals the final state snapshot), `diag_history` (schema 1, `count === entries.length`), `diag_main_log` (non-empty), `diag_no_secrets` (no secret-looking key carries an unredacted value) |

`report.json` echoes `details[].diag = {path (basename), bytes, entries[5]}`.

## 3. Risks / notes

- `main.cjs` wraps console methods at the top; the original methods still run
  so the `smoke prelude:` stdout protocol is unchanged. A throwing ring push is
  swallowed.
- The renderer snapshot is untrusted from the IPC handler's point of view:
  `sanitizeSnapshot` rejects non-objects and payloads over 256 KiB; output path
  and filename are chosen by the main process only.
- `diagnostics.cjs` must stay Electron-free so `node --test` and
  `scripts/verify-packaged-e2e.mjs` can require it.
- Smoke mode writes exports under `<dirname SMOKE_OUT>/exports`, so the zip is
  captured by the existing `docs/evidence/alpha29-macos/` artifact upload.
- The diagnostics run adds one more packaged-app launch on the macOS runner
  (~8 s based on Alpha 28 timings).

## 4. Local verification

Linux VM (Node v22.24.0, Rust workspace), version `26.0.0-alpha.29`:

- `npm test`: **69/69** (57 previous + 9 `diagnostics.test.mjs` + 3 diag tests
  in `verify-packaged-e2e.test.mjs`).
- `npm run build` (`tsc` + `vite`): clean.
- `cargo check --workspace`: clean at `26.0.0-alpha.29`.
- `node --check` on `main.cjs`, `preload.cjs`, `diagnostics.cjs`,
  `prelude-diagnostics-e2e.js`, `verify-packaged-e2e.mjs`: clean; workflow
  parsed with PyYAML.

## 5. CI run

First run `53303329078` (commit `5a53c66`): linux green (53 s), windows green
(1 m 53 s), macOS red — packaged e2e `112/113`, only `diag_main_log` failed
(ring had no lines at export time). Fix commit `4e6aba0`: seed the ring with a
boot line, log `diagnostics export requested` before building, and log the
written bundle / failure after. Second run `53303798695` (commit `4e6aba0`):
all three jobs green — linux 53 s, windows 1 m 55 s, macOS 3 m 08 s
(`macos-26-arm64`, macOS 26.7.3 25G342, Electron 45.8.2); release 1 m 00 s,
workspace tests 56, monitor 69/69; **`packaged e2e: PASS 113/113`** —
`main-light` 32/32, `main-dark` 33/33, `task-light` 23/23, `diag-light` 25/25
(desktop `vdmcp-4440-0`, zip `vdmcp-diagnostics-20270102-133527-531.zip`,
3653 B: manifest 411 / env 1060 / snapshot 1399 / task-history 94 / main.log
169; `python3 zipfile.testzip()` → `None`). Evidence:
`docs/evidence/alpha29-macos/` (20 files incl. the zip under `exports/`).
Docs commit `1ac3f43` (run `53304979006`): linux/windows green; macos attempt 1
was cancelled with no runner assigned (empty steps), attempt 2 green
(13:58:57 → 14:01:58Z).
