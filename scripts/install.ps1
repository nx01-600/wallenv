# Installs the latest wallenv release for the current user:
#   irm https://raw.githubusercontent.com/nx01-600/wallenv/main/scripts/install.ps1 | iex
# 1. Runs the desktop app installer silently (into %LOCALAPPDATA%\wallenv).
# 2. Puts wallenv.exe (the command line) next to the app and adds that folder to the user PATH.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$release = Invoke-RestMethod 'https://api.github.com/repos/nx01-600/wallenv/releases/latest'
$setup = $release.assets | Where-Object { $_.name -like '*-setup.exe' } | Select-Object -First 1
$cli = $release.assets | Where-Object { $_.name -eq 'wallenv.exe' } | Select-Object -First 1
if (-not $setup -or -not $cli) { throw "The latest release is missing its files. Download them by hand from https://github.com/nx01-600/wallenv/releases/latest" }

$tmp = Join-Path $env:TEMP "wallenv-install"
New-Item -ItemType Directory -Force $tmp | Out-Null
$setupPath = Join-Path $tmp $setup.name
Write-Host "Downloading wallenv $($release.tag_name)..."
Invoke-WebRequest $setup.browser_download_url -OutFile $setupPath

Write-Host "Installing the desktop app..."
Start-Process $setupPath -ArgumentList '/S' -Wait

$dir = Join-Path $env:LOCALAPPDATA 'wallenv'
New-Item -ItemType Directory -Force $dir | Out-Null
Invoke-WebRequest $cli.browser_download_url -OutFile (Join-Path $dir 'wallenv.exe')

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', ($userPath.TrimEnd(';') + ";$dir"), 'User')
    Write-Host "Added $dir to your PATH."
}
Remove-Item -Recurse -Force $tmp

Write-Host ""
Write-Host "wallenv is installed. Open a new terminal and run: wallenv ls"
Write-Host "Using Claude Code? Run: wallenv setup-claude"
