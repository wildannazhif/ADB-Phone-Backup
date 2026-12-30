<#
.SYNOPSIS
  Stages the bundled ADB (platform-tools) into src-tauri/resources so the
  Tauri bundle ships a working adb.exe. The backup engine itself is native
  Rust — no Python runtime is packaged anymore.

.EXAMPLE
  .\scripts\prepare-bundle.ps1 -PlatformTools C:\platform-tools
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$PlatformTools
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $repoRoot "src-tauri\resources\platform-tools"

if (-not (Test-Path (Join-Path $PlatformTools "adb.exe"))) {
    throw "adb.exe tidak ditemukan di $PlatformTools"
}

New-Item -ItemType Directory -Force -Path $dest | Out-Null
foreach ($file in @("adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll")) {
    $src = Join-Path $PlatformTools $file
    if (Test-Path $src) {
        Copy-Item $src -Destination $dest -Force
        Write-Host "Staged $file"
    }
}
Write-Host "ADB bundle siap di $dest"
