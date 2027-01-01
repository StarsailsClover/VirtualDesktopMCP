# Alpha 22 — release finish (silent-install smoke, signing verification, final release notes)

Version `26.0.0-alpha.22`, branch `v26.0`, license AGPLNC-3.0. No UI layout,
Rust protocol or MCP behaviour change: this is the release-finish pass.

## 0. Goal

Close out the desktop release before starting macOS verification:

1. Bump the version to `26.0.0-alpha.22` consistently.
2. Make the Windows Authenticode status and silent-install smoke repeatable
   with checked-in scripts instead of ad-hoc commands.
3. Run the full build/test matrix and the silent install → installed-copy smoke
   → silent uninstall loop on Windows, plus Linux packaging.
4. Write final release notes without claiming a signature that does not exist.

**Outcome:** all of items 1–4 are complete except a real trusted Authenticode
signature. No code-signing certificate exists on either the Windows machine or
the VM, so the four Windows release artifacts are unsigned (`NotSigned` 4/4)
and the `-RequireValid` signing gate intentionally exits 1. The signing path
itself is documented and ready for a certificate.

## 1. Implementation

### 1.1 Version bump only

`26.0.0-alpha.21` → `26.0.0-alpha.22` in:

- `Cargo.toml` (workspace package version)
- `Cargo.lock` (7 `vdmcp-*` package entries)
- `monitor/package.json`
- `monitor/package-lock.json` (root + `packages[""]`)
- `monitor/electron/mcp-client.cjs` default `clientVersion`
- `monitor/electron/harness-http.cjs` default `clientVersion`

No Rust source, renderer source, preload, CSS or `electron-builder` config was
changed; `monitor/package.json` `build.win` / `nsis` stay as in Alpha 21
(assisted NSIS, per-user install, choosable directory, desktop + Start Menu
shortcut).

### 1.2 `monitor/scripts/prelude-release-env.js`

New renderer smoke prelude:

```js
(async () => {
  const env = await window.vdmcp.env();
  return { ok: env.packaged === true, ...env };
})()
```

It returns `appVersion`, `electron` / `chrome` / `node`, `platform`,
`serverPath`, `harnessPath`, `packaged` and `resourcesDir` from the packaged
app so the silent-install smoke can assert the installed copy is really
packaged and resolves its bundled Rust binaries from its own install tree.

### 1.3 `monitor/scripts/verify-win-signing.ps1`

Report / gate script for Windows Authenticode:

- Defaults `ReleaseDir` to `monitor/release` and `Version` to
  `monitor/package.json`.
- Checks four artifacts with `Get-AuthenticodeSignature`: the NSIS setup
  installer, `win-unpacked\VirtualDesktopMCP.exe`,
  `win-unpacked\resources\bin\vdmcp-mcp.exe` and
  `win-unpacked\resources\bin\vdmcp-harness.exe`.
- Per-file JSON: `role`, `path`, `exists`, `status`, `status_message`,
  `sha256`, `size`, `signer_subject`, `signer_thumbprint`,
  `time_stamper_subject`. Top-level: `ok`, `version`, `release_dir`,
  `require_valid`, `all_valid`, `valid_count`, `total_count`.
- Report mode (`-OutFile` optional, stdout JSON, exit 0) works even when
  unsigned. `-RequireValid` exits 1 unless **every** artifact is `Valid`.
- The script was syntax-checked with PowerShell's parser on Windows and run on
  the Alpha 22 build (report exit 0, `-RequireValid` exit 1).

### 1.4 `monitor/scripts/silent-install-smoke.ps1`

New repeatable Windows release smoke (per-user install, no admin required):

1. Install silently to a fresh space-free temp directory:
   `setup.exe /S /D=%TEMP%\vdmcp-silent-install-<random>`; wait with a
   180 s timeout; assert exit 0 and `VirtualDesktopMCP.exe` exists.
2. Find the generated `Uninstall*.exe`, snapshot Desktop + Start Menu
   `*VirtualDesktopMCP*.lnk` before/after install, assert at least one new
   shortcut.
3. Launch the **installed** `VirtualDesktopMCP.exe` with the smoke env:
   `VDMCP_MONITOR_SMOKE_PRELUDE=scripts/prelude-release-env.js`, mode
   `{target:"",mode:"release"}`, delay 2600 ms, isolated history/export paths,
   1440×900, GPU disabled. It clears `VDMCP_MCP_SERVER`,
   `VDMCP_HARNESS_SERVER`, `VDMCP_MONITOR_DEV_URL` in the child so the bundled
   binaries must be used, and passes **no `--no-sandbox`** on Windows (Alpha 21
   quirk: that flag + `app.enableSandbox()` crashes Electron 45). All changed
   process env vars are restored in `finally`.
4. Parse the `smoke prelude:` line and assert `ok: true`, `packaged: true`,
   `appVersion == Version`, `platform == win32`, and that `resourcesDir`,
   `serverPath`, `harnessPath` are under the install dir and the two binary
   paths exist.
5. Run the raw uninstaller with `/S` (120 s timeout), assert exit 0, poll up to
   15 s for the install dir to disappear, poll up to 10 s for the new
   shortcuts to disappear, and assert no new `VirtualDesktopMCP` / `vdmcp*`
   process IDs remain.
6. Write `silent-install-summary.json` in `-OutDir` (default
   `docs/evidence/alpha22`) and print it; exit 1 if any check failed or an
   exception was caught. Uninstall still runs in `finally` if the smoke fails.

### 1.5 Windows release environment notes

- Windows `cargo build --release` first failed with `os error 5` while removing
  `target\release\vdmcp-target.exe`: a stale project test process
  `vdmcp-target.exe --version` (PID 29428, started 2027-02-01) was still alive
  and held the binary. Stopped that project process and reran the build; clean
  success. No source change.
- No certificate files were found in the VM home / secrets, and the Windows
  certificate stores + environment had no code-signing identity (details in
  §2).

## 2. Authenticode certificate status and how to finish signing

Certificate inventory (2027-01-02, values not printed):

- Windows `Cert:\CurrentUser\My` code-signing certs: **0**.
- Windows `Cert:\LocalMachine\My` code-signing certs: **0**.
- `CSC_LINK` / `WIN_CSC_LINK` unset; `signtool.exe` not on PATH.
- VM `~/.codex/private/AGENTS-secrets.md` has no signing/certificate section
  (keyword scan `authenticode|codesign|certificate|\.pfx|\.p12|signtool` = 0);
  no `.pfx` / `.p12` in VM home.
- `electron-builder` 26.18.0 log on `npm run dist:win`:
  `no code signing certificate configured, signing is skipped` for
  `vdmcp-harness.exe`, `vdmcp-mcp.exe`, `VirtualDesktopMCP.exe`, the staging
  `elevate.exe`, the generated uninstaller and the setup.
- `win-signing-report.json`: `ok: false`, `all_valid: false`,
  `valid_count: 0`, `total_count: 4`, all `status: "NotSigned"`.
- `verify-win-signing.ps1 -RequireValid`: exit **1** on this build (expected).

No self-signed certificate or fake signature was used. electron-builder's
Windows signer (`app-builder-lib/out/codeSign/windowsSignToolManager.js`)
reads (in order) `win.signtoolOptions.certificateSubjectName` /
`certificateSha1` (Windows certificate store), `certificateFile`, then
`getCscLink("WIN_CSC_LINK")`, which prefers `WIN_CSC_LINK` and falls back to
`CSC_LINK`; the password comes from `CSC_KEY_PASSWORD` (or config
`cscKeyPassword`). Once a trusted certificate is available:

```powershell
$env:WIN_CSC_LINK = "C:\secure\certificate.pfx"   # or CSC_LINK
$env:CSC_KEY_PASSWORD = "<from secret store>"     # never commit
cd monitor
npm run dist:win
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\verify-win-signing.ps1 -RequireValid -OutFile ..\docs\evidence\alpha22\win-signing-report.json
```

Repeat `silent-install-smoke.ps1` against the signed setup. Only when the
report shows 4/4 `Valid` with the expected signer subject + timestamp may the
release be described as Authenticode-signed. Until then README / CHANGELOG
must keep saying Windows builds are unsigned.

## 3. Verification

### 3.1 Linux VM

- `npm test` **42/42**; `cargo test --workspace` **56 passed** (core 7,
  harness lib 12, parallel 11, http 10, mcp 10, uia 6).
- `cargo build --release` and `npm run build` clean; release binaries report
  `26.0.0-alpha.22`.
- `npm run dist:linux` → AppImage `VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage`
  **127,392,864 B**, SHA-256 `a098b43875051e6c7932e78995d5b628cdf2fa14e18b1ca98742778c6a207762`;
  `linux-unpacked` 74 files / `du -sb` **291,291,947 B**.
- Packaged env smoke (`xvfb-run`, Linux adds `--no-sandbox` as before) exit 0:
  `ok: true`, `appVersion: 26.0.0-alpha.22`, `packaged: true`,
  `platform: linux`, resolved paths inside the packaged tree. Snapshot
  `version: 26.0.0-alpha.22`, `theme: dark`.

### 3.2 Windows 11 real machine

- `npm test` **42/42**; `cargo test --workspace` **44 passed** (core 7,
  harness 12, http 10, mcp 9, uia 6).
- `cargo build --release` and `npm run build` clean; `npm run dist:win` clean
  (electron-builder 26.18.0, unsigned):
  setup `VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe` **122,525,278 B**
  (SHA-256 `522f344580f68f4e500d4081801ed854afb2f2e46c7ba6d767b14e6fa9d803d3`);
  `win-unpacked` 76 files / **378,684,539 B**.
- Signing report 0/4 Valid, 4/4 NotSigned; hashes per file in
  `docs/evidence/alpha22/win-signing-report.json`; gate exit 1.
- `silent-install-smoke.ps1` exit 0, `silent-install-summary.json`:
  **`ok: true`, 20/20 checks true**, failed checks empty, error null:
  installer exit 0; exe/uninstaller present; 2 new shortcuts; smoke exit 0;
  screenshot + snapshot written; probe parsed/ok/packaged; version
  `26.0.0-alpha.22`; platform win32; `resourcesDir` / `serverPath` /
  `harnessPath` under install dir; uninstaller ran, exit 0; install dir
  removed; new shortcuts removed; 0 new processes. Installed-copy screenshot
  (`installed-env.png`, 1440×900 dark) shows `监视台 · 26.0.0-alpha.22`.

### 3.3 Packaging summary

| Artifact | Size |
|---|---|
| Windows setup `VirtualDesktopMCP-26.0.0-alpha.22-win-x64-setup.exe` | 122,525,278 B |
| `win-unpacked/` | 76 files / 378,684,539 B |
| Linux AppImage `VirtualDesktopMCP-26.0.0-alpha.22-linux-x86_64.AppImage` | 127,392,864 B |
| `linux-unpacked/` | 74 files / `du -sb` 291,291,947 B |

## 4. Limits and follow-ups

- **Authenticode signing blocked** on a trusted certificate (see §2); the
  release artifacts are unsigned and the gate exits 1. This is the only
  unfinished Alpha 22 roadmap item.
- macOS verification not started (next roadmap layer).
- CI YAML untouched in Alpha 22; still locally validated only, not observed on
  GitHub-hosted runners.
- `cargo fmt --check` remains out of CI due to the pre-existing non-clean
  baseline.
- The silent-install script requires a space-free `-InstallDir` (NSIS `/D=`
  constraint); it uses a fresh temp path and refuses paths containing
  whitespace.
