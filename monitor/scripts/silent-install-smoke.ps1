# SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
# Copyright (c) 2026 StarsailsClover
#
# Silent-install smoke for the Windows NSIS setup:
#   setup.exe /S /D=<InstallDir> -> launch installed VirtualDesktopMCP.exe with
#   the release env prelude -> assert appVersion/packaged/resources -> silent
#   uninstall -> assert install dir, new shortcuts and processes are gone.
# Permission: this script installs per-user (perMachine=false) into a fresh temp dir.
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [string]$OutDir = "",
  [string]$Version = ""
)

$ErrorActionPreference = "Stop"
$monitorDir = Split-Path -Parent $PSScriptRoot
if (-not $Version) {
  $Version = (Get-Content -LiteralPath (Join-Path $monitorDir "package.json") -Raw | ConvertFrom-Json).version
}
if (-not $OutDir) { $OutDir = Join-Path (Split-Path -Parent $monitorDir) "docs\evidence\alpha22" }
$OutDir = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$setupPath = [IO.Path]::GetFullPath($Setup)
if (-not (Test-Path -LiteralPath $setupPath -PathType Leaf)) { throw "setup not found: $setupPath" }

$InstallDir = Join-Path ([IO.Path]::GetTempPath()) ("vdmcp-silent-install-" + [guid]::NewGuid().ToString("N").Substring(0, 10))
if ($InstallDir -match '\s') { throw "NSIS /D= requires a space-free install path: $InstallDir" }
$startedAt = (Get-Date).ToUniversalTime().ToString("o")

function Wait-ProcessExit {
  param([System.Diagnostics.Process]$Process, [int]$TimeoutMs = 180000)
  if (-not $Process.WaitForExit($TimeoutMs)) {
    try { $Process.Kill($true) } catch { try { $Process.Kill() } catch {} }
    throw "process timed out: $($Process.ProcessName)"
  }
  $Process.Refresh()
  return $Process.ExitCode
}

function Get-VdmcpShortcuts {
  $dirs = @(
    [Environment]::GetFolderPath("Desktop"),
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs")
  )
  $found = @()
  foreach ($dir in $dirs) {
    if ($dir -and (Test-Path -LiteralPath $dir -PathType Container)) {
      $found += @(Get-ChildItem -LiteralPath $dir -Recurse -File -Filter "*VirtualDesktopMCP*.lnk" -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    }
  }
  return @($found | Sort-Object -Unique)
}

function Get-VdmcpProcessIds {
  $ids = @()
  $procs = Get-Process -ErrorAction SilentlyContinue
  foreach ($proc in $procs) {
    if ($proc.ProcessName -match '^(VirtualDesktopMCP|vdmcp|vdmcp-mcp|vdmcp-harness|vdmcp-target)$') {
      $ids += $proc.Id
    }
  }
  return @($ids | Sort-Object -Unique)
}

$checks = [ordered]@{}
$shortcutsBefore = @(Get-VdmcpShortcuts)
$processesBefore = @(Get-VdmcpProcessIds)
$installExit = $null
$uninstallExit = $null
$uninstaller = $null
$installedExe = Join-Path $InstallDir "VirtualDesktopMCP.exe"
$envProbe = $null
$probeError = $null
$smokeExit = $null
$uninstallRan = $false
$errorMessage = $null

$smokeOut = Join-Path $OutDir "installed-env.png"
$smokeInfo = Join-Path $OutDir "installed-env.json"
$smokeLog = Join-Path $OutDir "installed-env.out.log"
$smokeErr = Join-Path $OutDir "installed-env.err.log"
foreach ($path in @($smokeOut, $smokeInfo, $smokeLog, $smokeErr)) {
  if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}

$preludePath = Join-Path $PSScriptRoot "prelude-release-env.js"
$historyFile = Join-Path ([IO.Path]::GetTempPath()) ("vdmcp-silent-install-history-" + [guid]::NewGuid().ToString("N") + ".json")
$exportDir = Join-Path ([IO.Path]::GetTempPath()) ("vdmcp-silent-install-export-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $exportDir -Force | Out-Null

$savedEnv = @{}
$setEnv = @{
  VDMCP_MONITOR_WINDOW_SIZE = "1440x900"
  VDMCP_MONITOR_HISTORY_FILE = $historyFile
  VDMCP_MONITOR_EXPORT_DIR = $exportDir
  VDMCP_MONITOR_SMOKE_OUT = $smokeOut
  VDMCP_MONITOR_SMOKE_INFO = $smokeInfo
  VDMCP_MONITOR_SMOKE_PRELUDE = $preludePath
  VDMCP_MONITOR_SMOKE_OPTS = (@{ target = ""; mode = "release" } | ConvertTo-Json -Compress)
  VDMCP_MONITOR_SMOKE_DELAY = "2600"
  VDMCP_MONITOR_DISABLE_GPU = "1"
}
$clearEnv = @("VDMCP_MCP_SERVER", "VDMCP_HARNESS_SERVER", "VDMCP_MONITOR_DEV_URL")
foreach ($key in @($setEnv.Keys) + $clearEnv) {
  $savedEnv[$key] = [Environment]::GetEnvironmentVariable($key, "Process")
}

try {
  $installProc = Start-Process -FilePath $setupPath -ArgumentList @("/S", "/D=$InstallDir") -PassThru
  $installExit = Wait-ProcessExit $installProc 180000
  $checks.installer_exit_zero = ($installExit -eq 0)

  $installedExe = Join-Path $InstallDir "VirtualDesktopMCP.exe"
  $checks.installed_exe_exists = Test-Path -LiteralPath $installedExe -PathType Leaf
  $foundUninstaller = Get-ChildItem -LiteralPath $InstallDir -File -Filter "Uninstall*.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($foundUninstaller) { $uninstaller = $foundUninstaller.FullName }
  $checks.uninstaller_found = [bool]$uninstaller
  $shortcutsAfterInstall = @(Get-VdmcpShortcuts)
  $newShortcuts = @($shortcutsAfterInstall | Where-Object { $shortcutsBefore -notcontains $_ })
  $checks.shortcut_created = ($newShortcuts.Count -ge 1)

  if ($checks.installed_exe_exists) {
    foreach ($key in $clearEnv) { [Environment]::SetEnvironmentVariable($key, $null, "Process") }
    foreach ($key in $setEnv.Keys) { [Environment]::SetEnvironmentVariable($key, $setEnv[$key], "Process") }
    $smokeProc = Start-Process -FilePath $installedExe -WorkingDirectory $InstallDir -PassThru -RedirectStandardOutput $smokeLog -RedirectStandardError $smokeErr
    $smokeExit = Wait-ProcessExit $smokeProc 120000
  }
  $checks.smoke_exit_zero = ($smokeExit -eq 0)
  $checks.screenshot_written = Test-Path -LiteralPath $smokeOut -PathType Leaf
  $checks.snapshot_written = Test-Path -LiteralPath $smokeInfo -PathType Leaf

  $preludeLine = $null
  if (Test-Path -LiteralPath $smokeLog) {
    $line = Get-Content -LiteralPath $smokeLog | Where-Object { $_ -like "smoke prelude:*" } | Select-Object -Last 1
    if ($line) { $preludeLine = $line.Substring($line.IndexOf("smoke prelude:") + "smoke prelude:".Length).Trim() }
  }
  if ($preludeLine) {
    try { $envProbe = $preludeLine | ConvertFrom-Json } catch { $probeError = $_.Exception.Message }
  } else {
    $probeError = "no smoke prelude line in log"
  }
  $checks.probe_parsed = ($null -ne $envProbe)
  $checks.probe_ok = ($envProbe -and $envProbe.ok -eq $true)
  $checks.packaged = ($envProbe -and $envProbe.packaged -eq $true)
  $checks.app_version = ($envProbe -and [string]$envProbe.appVersion -eq $Version)
  $checks.platform_win32 = ($envProbe -and [string]$envProbe.platform -eq "win32")

  $installRoot = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\') + '\'
  $resourcesDir = if ($envProbe) { [string]$envProbe.resourcesDir } else { "" }
  $serverPath = if ($envProbe) { [string]$envProbe.serverPath } else { "" }
  $harnessPath = if ($envProbe) { [string]$envProbe.harnessPath } else { "" }
  $checks.resources_in_install_dir = [bool]($resourcesDir -and [IO.Path]::GetFullPath($resourcesDir).StartsWith($installRoot, [StringComparison]::OrdinalIgnoreCase))
  $checks.server_in_install_dir = [bool]($serverPath -and (Test-Path -LiteralPath $serverPath -PathType Leaf) -and [IO.Path]::GetFullPath($serverPath).StartsWith($installRoot, [StringComparison]::OrdinalIgnoreCase))
  $checks.harness_in_install_dir = [bool]($harnessPath -and (Test-Path -LiteralPath $harnessPath -PathType Leaf) -and [IO.Path]::GetFullPath($harnessPath).StartsWith($installRoot, [StringComparison]::OrdinalIgnoreCase))
} catch {
  $errorMessage = $_.Exception.Message
} finally {
  foreach ($key in $savedEnv.Keys) {
    [Environment]::SetEnvironmentVariable($key, $savedEnv[$key], "Process")
  }
  if ($uninstaller -and (Test-Path -LiteralPath $uninstaller -PathType Leaf)) {
    try {
      $uninstallProc = Start-Process -FilePath $uninstaller -ArgumentList "/S" -PassThru
      $uninstallExit = Wait-ProcessExit $uninstallProc 120000
      $uninstallRan = $true
    } catch {
      if (-not $errorMessage) { $errorMessage = "uninstall failed: $($_.Exception.Message)" }
    }
  }
}

$installDirRemoved = $false
for ($i = 0; $i -lt 30; $i++) {
  if (-not (Test-Path -LiteralPath $InstallDir)) { $installDirRemoved = $true; break }
  Start-Sleep -Milliseconds 500
}
$shortcutsRemaining = @()
for ($i = 0; $i -lt 20; $i++) {
  $nowShortcuts = @(Get-VdmcpShortcuts)
  $shortcutsRemaining = @($newShortcuts | Where-Object { $nowShortcuts -contains $_ })
  if ($shortcutsRemaining.Count -eq 0) { break }
  Start-Sleep -Milliseconds 500
}
Start-Sleep -Milliseconds 500
$processesAfter = @(Get-VdmcpProcessIds)
$newProcesses = @($processesAfter | Where-Object { $processesBefore -notcontains $_ })

$checks.uninstaller_ran = $uninstallRan
$checks.uninstaller_exit_zero = ($uninstallRan -and $uninstallExit -eq 0)
$checks.install_dir_removed = $installDirRemoved
$checks.new_shortcuts_removed = ($shortcutsRemaining.Count -eq 0)
$checks.no_residual_processes = ($newProcesses.Count -eq 0)

$failedChecks = @($checks.GetEnumerator() | Where-Object { -not $_.Value } | ForEach-Object { $_.Key })
$ok = [bool]($failedChecks.Count -eq 0 -and -not $errorMessage)

$summary = [pscustomobject]@{
  ok = $ok
  version = $Version
  started_at_utc = $startedAt
  finished_at_utc = (Get-Date).ToUniversalTime().ToString("o")
  setup = $setupPath
  setup_sha256 = (Get-FileHash -LiteralPath $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
  install_dir = $InstallDir
  install_exit_code = $installExit
  installed_exe = $installedExe
  uninstaller = $uninstaller
  uninstall_exit_code = $uninstallExit
  smoke_exit_code = $smokeExit
  env = $envProbe
  probe_error = $probeError
  checks = [pscustomobject]$checks
  failed_checks = $failedChecks
  new_shortcuts = $newShortcuts
  remaining_shortcuts = $shortcutsRemaining
  remaining_process_ids = $newProcesses
  error = $errorMessage
}
$summaryPath = Join-Path $OutDir "silent-install-summary.json"
$summary | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $summaryPath -Encoding UTF8
$summary | ConvertTo-Json -Depth 8
if (-not $ok) { exit 1 }
exit 0
