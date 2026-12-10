# Registers the AIOPM native messaging host with Chrome and Edge for your
# Windows account (no admin rights needed). Run it again after every rebuild.
#
#   powershell -ExecutionPolicy Bypass -File scripts\register-host.ps1

param([string]$HostExe)
$ErrorActionPreference = "Stop"

# The extension ID is fixed by the "key" in extension/static/manifest.json,
# so it is the same in Chrome and Edge and on every PC.
$ExtensionId = "ocbchbpnlbcnlenmmmclbikfjejanldi"
$HostName = "com.aiopm.host"

$root = Split-Path -Parent $PSScriptRoot
if (-not $HostExe) { $HostExe = Join-Path $root "target\release\aiopm-host.exe" }
if (-not (Test-Path $HostExe)) {
    throw "Can't find $HostExe. Build it first: cargo build --release -p aiopm-host"
}

# Copy the host next to its manifest, so rebuilding never hits a locked file.
$installDir = Join-Path $env:LOCALAPPDATA "AIOPM"
New-Item -ItemType Directory -Force $installDir | Out-Null
$installedExe = Join-Path $installDir "aiopm-host.exe"
Copy-Item $HostExe $installedExe -Force

$manifestPath = Join-Path $installDir "$HostName.json"
$manifest = [ordered]@{
    name            = $HostName
    description     = "AIOPM password manager helper"
    path            = $installedExe
    type            = "stdio"
    allowed_origins = @("chrome-extension://$ExtensionId/")
} | ConvertTo-Json
[IO.File]::WriteAllText($manifestPath, $manifest, (New-Object System.Text.UTF8Encoding $false))

foreach ($browser in @("Google\Chrome", "Microsoft\Edge")) {
    $key = "HKCU:\Software\$browser\NativeMessagingHosts\$HostName"
    New-Item -Path $key -Force | Out-Null
    Set-Item -Path $key -Value $manifestPath
    Write-Host "Registered for $($browser.Split('\')[1])"
}
Write-Host "Done. Helper: $installedExe"
Write-Host "Restart Chrome/Edge if they were open."
