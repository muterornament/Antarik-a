$ErrorActionPreference = "Stop"

$installDir = Join-Path $env:LOCALAPPDATA "Programs\Antariksa Blood Preview"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$shortcutPath = Join-Path $startMenu "Antariksa Blood Preview.lnk"
$sourceExe = Join-Path $PSScriptRoot "Antariksa.exe"

if (-not (Test-Path $sourceExe)) {
    throw "Antariksa.exe was not found beside install.ps1. Extract the complete ZIP first."
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item -LiteralPath $sourceExe -Destination (Join-Path $installDir "Antariksa.exe") -Force

$wsh = New-Object -ComObject WScript.Shell
$shortcut = $wsh.CreateShortcut($shortcutPath)
$shortcut.TargetPath = Join-Path $installDir "Antariksa.exe"
$shortcut.WorkingDirectory = $installDir
$shortcut.Description = "Antariksa Blood Browser UI Preview"
$shortcut.Save()

Write-Host "Installed Antariksa Blood Preview to $installDir"
Write-Host "Start it from the Start Menu: Antariksa Blood Preview"
