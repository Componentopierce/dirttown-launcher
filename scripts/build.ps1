# Builds the sideloader (loader/) and the launcher (launcher/, which carries that version.dll) and puts
# DirtTownLauncher.exe in dist/. Local folder names are stripped from the binaries (panic messages carry the paths
# a crate was built from).
#   .\scripts\build.ps1
# Not 'Stop': cargo writes its progress to stderr, which Windows PowerShell 5.1 turns into errors when output is
# redirected. Each step checks cargo's exit code instead.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$remap = "--remap-path-prefix=$env:USERPROFILE=~ --remap-path-prefix=$root=dirttown-launcher"

Push-Location "$root\loader"
try {
    $env:RUSTFLAGS = "-C target-feature=+crt-static $remap"
    cargo build --release --target-dir target_sideload
    if ($LASTEXITCODE -ne 0) { throw 'the sideloader did not build' }
} finally { Pop-Location }

Push-Location "$root\launcher"
try {
    $env:RUSTFLAGS = $remap
    $env:DT_SIDELOADER_DLL = "$root\loader\target_sideload\release\version.dll"
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'the launcher did not build' }
} finally {
    Pop-Location
    Remove-Item Env:RUSTFLAGS, Env:DT_SIDELOADER_DLL -ErrorAction SilentlyContinue
}

New-Item -ItemType Directory -Force "$root\dist" | Out-Null
Copy-Item "$root\launcher\target\release\DirtTownLauncher.exe" "$root\dist\" -Force
Write-Host "dist\DirtTownLauncher.exe is ready. Put the .dtpack next to it to ship a release."
