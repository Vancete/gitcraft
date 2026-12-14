# Builds the release exe, then copies it over the installed gitcraft.
# Usage: .\build-release.ps1   (close gitcraft first: Windows locks a running exe)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Programs\gitcraft'

cargo build --release --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Copy-Item target\release\gitcraft.exe $dest -Force
Write-Host "Copied gitcraft.exe to $dest"
