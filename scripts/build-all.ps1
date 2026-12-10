# Builds everything and registers the browser helper. Run from the AIOPM folder:
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Step($text) { Write-Host ""; Write-Host "==> $text" -ForegroundColor Cyan }
function Run($exe, [string[]]$arguments) {
    & $exe @arguments
    if ($LASTEXITCODE -ne 0) { throw "'$exe $($arguments -join ' ')' failed (exit code $LASTEXITCODE)" }
}

Step "Running the vault tests"
Run cargo @("test", "-p", "aiopm-core")

Step "Building the browser extension"
Push-Location extension
Run npm @("install")
Run npm @("run", "build")
Pop-Location

Step "Building the browser helper (native messaging host)"
Run cargo @("build", "--release", "-p", "aiopm-host")

Step "Closing AIOPM if it is running (Windows can't replace a running program)"
$running = Get-Process -Name "aiopm-desktop" -ErrorAction SilentlyContinue
if ($running) {
    $running | Stop-Process -Force
    Start-Sleep -Seconds 1
    Write-Host "Closed AIOPM. Start it again after the build."
}

Step "Building the desktop app and its installer (the first time takes several minutes)"
Push-Location desktop
Run npm @("install")
Run npm @("run", "tauri", "build")
Pop-Location

Step "Registering the helper with Chrome and Edge"
& (Join-Path $PSScriptRoot "register-host.ps1")

$installer = Get-ChildItem (Join-Path $root "target\release\bundle\nsis\*.exe") -ErrorAction SilentlyContinue | Select-Object -First 1
Write-Host ""
Write-Host "All done." -ForegroundColor Green
if ($installer) { Write-Host "Install the desktop app with: $($installer.FullName)" }
Write-Host "Load the extension from: $(Join-Path $root 'extension\dist')"
