# Packs the program into a zip that runs without installing:
#   cargo build --release
#   powershell -ExecutionPolicy Bypass -File installer\portable.ps1
param([string]$Exe = "$PSScriptRoot\..\target\release\flow-console.exe")
$ErrorActionPreference = 'Stop'
$version = (Get-Item $Exe).VersionInfo.ProductVersion.Trim()
$out = "$PSScriptRoot\..\target\installer"
$folder = "$out\FLOW Console"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $Exe "$folder\FLOW Console.exe"
Copy-Item "$PSScriptRoot\..\LICENSE" "$folder\LICENSE.txt"
Compress-Archive -Path $folder -DestinationPath "$out\FLOW-Console-Portable-$version.zip" -Force
Remove-Item $folder -Recurse -Force
"FLOW-Console-Portable-$version.zip"
