# Builds Ateliet for Windows.
#   powershell -ExecutionPolicy Bypass -File scripts\bundle-windows.ps1
#       -> dist\ateliet-<versao>-windows-x86_64.zip
#   powershell -ExecutionPolicy Bypass -File scripts\bundle-windows.ps1 -Install
#       -> also installs in %LOCALAPPDATA%\Programs\Ateliet and adds a Start Menu shortcut
#
# Installing under LOCALAPPDATA keeps the executable writable by the person,
# which is what the built-in updater needs to replace it.
param(
    [switch]$Install
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

cargo build -p ateliet --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$version = ((Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value)
$arch = switch ($env:PROCESSOR_ARCHITECTURE) {
    "ARM64" { "aarch64" }
    "AMD64" { "x86_64" }
    default { "x86" }
}
$name = "ateliet-$version-windows-$arch"
$zip = Join-Path "dist" "$name.zip"
$dist = Join-Path "dist" $name

if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Path $dist -Force | Out-Null
Copy-Item "target\release\ateliet.exe" $dist
Copy-Item "README.md" $dist
Copy-Item "icons\icon.ico" $dist

if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $dist "*") -DestinationPath $zip
Write-Host "built: $zip"

if ($Install) {
    $running = Get-Process -Name ateliet -ErrorAction SilentlyContinue
    if ($running) { throw "Feche o Ateliet antes de instalar (o executavel em uso esta aberto)." }
    $dest = Join-Path $env:LOCALAPPDATA "Programs\Ateliet"
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    Copy-Item "target\release\ateliet.exe" (Join-Path $dest "ateliet.exe") -Force
    Copy-Item "icons\icon.ico" (Join-Path $dest "ateliet.ico") -Force

    $shortcut = Join-Path ([Environment]::GetFolderPath("Programs")) "Ateliet.lnk"
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($shortcut)
    $link.TargetPath = Join-Path $dest "ateliet.exe"
    $link.WorkingDirectory = $dest
    $link.IconLocation = (Join-Path $dest "ateliet.ico")
    $link.Description = "Ateliet"
    $link.Save()

    Write-Host "installed: $dest\ateliet.exe"
    Write-Host "shortcut: $shortcut"
}
