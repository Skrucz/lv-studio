# Builds the portable Windows download: a zip with the program, its icon, the licence and the examples.
# Unzip it anywhere and run lv-studio.exe: nothing is installed and no registry keys are written.
# Usage: pwsh packaging/windows/build-portable.ps1 -Version 0.4.0 -Binary target\release\lv-studio.exe -Out dist\LV-Studio-Windows-x64-portable.zip
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("lvs-portable-" + [System.Guid]::NewGuid().ToString("N"))
$dir = Join-Path $stage "LV-Studio"
New-Item -ItemType Directory -Force (Join-Path $dir "examples") | Out-Null

Copy-Item $Binary (Join-Path $dir "lv-studio.exe")
Copy-Item (Join-Path $root "packaging\icons\lv-studio.ico") $dir
Copy-Item (Join-Path $root "LICENSE") (Join-Path $dir "LICENSE.txt")
foreach ($e in "printer", "thermostat", "widget-gallery") {
    Copy-Item (Join-Path $root "examples\$e.lvstudio") (Join-Path $dir "examples")
}
@"
LV Studio $Version (portable)

Run lv-studio.exe. Nothing is installed: delete this folder to remove the program.
Settings (theme, recent files) are kept in your user profile, in %APPDATA%\lv-studio.

The program is not code-signed, so Windows SmartScreen may say "Windows protected your PC":
click More info, then Run anyway.

The same program is the command line tool: lv-studio.exe export project.lvstudio -o out
Documentation: https://github.com/georgewoodall82/lv-studio
"@ | Set-Content -Encoding UTF8 (Join-Path $dir "README.txt")

$outDir = Split-Path -Parent $Out
if ($outDir) { New-Item -ItemType Directory -Force $outDir | Out-Null }
if (Test-Path $Out) { Remove-Item $Out }
$outFull = Join-Path (Resolve-Path $outDir) (Split-Path -Leaf $Out)
Compress-Archive -Path $dir -DestinationPath $outFull -CompressionLevel Optimal
Remove-Item -Recurse -Force $stage
Write-Host "wrote $outFull"
