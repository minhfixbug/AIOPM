# Removes the AIOPM native messaging host registration from Chrome and Edge.
# Your vault (%APPDATA%\AIOPM\vault.json) is NOT touched.
$HostName = "com.aiopm.host"
foreach ($browser in @("Google\Chrome", "Microsoft\Edge")) {
    Remove-Item -Path "HKCU:\Software\$browser\NativeMessagingHosts\$HostName" -Force -ErrorAction SilentlyContinue
}
Remove-Item (Join-Path $env:LOCALAPPDATA "AIOPM\$HostName.json") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $env:LOCALAPPDATA "AIOPM\aiopm-host.exe") -Force -ErrorAction SilentlyContinue
Write-Host "Unregistered."
