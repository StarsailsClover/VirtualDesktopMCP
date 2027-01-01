# SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
# Copyright (c) 2026 StarsailsClover
#
# Reports Authenticode status for the Windows release artifacts.
# Without -RequireValid it is a report-only probe; with -RequireValid it is a
# release gate: every expected artifact must have a Valid signature.
[CmdletBinding()]
param(
  [string]$ReleaseDir = "",
  [string]$Version = "",
  [switch]$RequireValid,
  [string]$OutFile = ""
)

$ErrorActionPreference = "Stop"
$monitorDir = Split-Path -Parent $PSScriptRoot
if (-not $ReleaseDir) { $ReleaseDir = Join-Path $monitorDir "release" }
$ReleaseDir = [IO.Path]::GetFullPath($ReleaseDir)
if (-not $Version) {
  $Version = (Get-Content -LiteralPath (Join-Path $monitorDir "package.json") -Raw | ConvertFrom-Json).version
}

$unpacked = Join-Path $ReleaseDir "win-unpacked"
$targets = @(
  @{ role = "installer"; path = (Join-Path $ReleaseDir "VirtualDesktopMCP-$Version-win-x64-setup.exe") },
  @{ role = "app"; path = (Join-Path $unpacked "VirtualDesktopMCP.exe") },
  @{ role = "mcp-server"; path = (Join-Path $unpacked "resources\bin\vdmcp-mcp.exe") },
  @{ role = "harness"; path = (Join-Path $unpacked "resources\bin\vdmcp-harness.exe") }
)

$files = @()
foreach ($target in $targets) {
  $path = $target.path
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
    $files += [pscustomobject]@{
      role = $target.role
      path = $path
      exists = $false
      status = "Missing"
      status_message = "file not found"
      sha256 = $null
      size = $null
      signer_subject = $null
      signer_thumbprint = $null
      time_stamper_subject = $null
    }
    continue
  }
  $sig = Get-AuthenticodeSignature -LiteralPath $path
  $cert = $sig.SignerCertificate
  $files += [pscustomobject]@{
    role = $target.role
    path = $path
    exists = $true
    status = [string]$sig.Status
    status_message = [string]$sig.StatusMessage
    sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    size = (Get-Item -LiteralPath $path).Length
    signer_subject = if ($cert) { $cert.Subject } else { $null }
    signer_thumbprint = if ($cert) { $cert.Thumbprint } else { $null }
    time_stamper_subject = if ($sig.TimeStamperCertificate) { $sig.TimeStamperCertificate.Subject } else { $null }
  }
}

$validCount = @($files | Where-Object { $_.status -eq "Valid" }).Count
$allValid = ($validCount -eq $files.Count)
$report = [pscustomobject]@{
  ok = $allValid
  version = $Version
  release_dir = $ReleaseDir
  require_valid = [bool]$RequireValid
  all_valid = $allValid
  valid_count = $validCount
  total_count = $files.Count
  files = $files
}
$json = $report | ConvertTo-Json -Depth 6
if ($OutFile) {
  $outPath = [IO.Path]::GetFullPath($OutFile)
  $outParent = Split-Path -Parent $outPath
  if ($outParent -and -not (Test-Path -LiteralPath $outParent)) {
    New-Item -ItemType Directory -Path $outParent -Force | Out-Null
  }
  Set-Content -LiteralPath $outPath -Value $json -Encoding UTF8
}
$json
if ($RequireValid -and -not $allValid) { exit 1 }
exit 0
