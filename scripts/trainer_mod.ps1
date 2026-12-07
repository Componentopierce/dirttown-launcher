# Puts veilednet's Dirt Town Trainer (MIT, https://github.com/veilednet/DirtTownTrainer) into a mods folder as the
# mod `trainer`, switched off, for a release pack: its release zip as it is, our mod.toml (sideloader 2.2.0 loads
# dt_trainer.dll and serves override\ as game files), its MIT licence, its picture, and without
# override\machines\tractor_terror.toml (the roller mod's file; the trainer does not use it).
#   .\scripts\trainer_mod.ps1 -Mods D:\dt_stage142\mods [-Zip DirtTownTrainer_1.4.1.zip]
# Then export with it carried but off:  DirtTownLauncher.exe export <pack> --game <stage> --mods <on mods> --off trainer
param(
    [Parameter(Mandatory = $true)][string]$Mods,
    [string]$Zip
)
$ErrorActionPreference = 'Stop'
$version = '1.4.1'
$sha = '8D46DB9F56DA7F3CB838B28B2AD02E694B24493B7C92315FE3DAB9A1257A1930'   # DirtTownTrainer_1.4.1.zip, 2026-12-07
$url = "https://github.com/veilednet/DirtTownTrainer/releases/download/v$version/DirtTownTrainer_$version.zip"
$here = Join-Path $PSScriptRoot 'trainer'

if (-not $Zip) {
    $Zip = Join-Path $env:TEMP "DirtTownTrainer_$version.zip"
    if (-not (Test-Path $Zip)) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -Uri $url -OutFile $Zip -UseBasicParsing
    }
}
$got = (Get-FileHash -Algorithm SHA256 $Zip).Hash
if ($got -ne $sha) { throw "$Zip is not the trainer $version release zip (SHA-256 $got)" }

$tmp = Join-Path $env:TEMP "dt_trainer_unpack_$PID"
if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
Expand-Archive -Path $Zip -DestinationPath $tmp
$src = Join-Path $tmp 'mods\trainer'
if (-not (Test-Path (Join-Path $src 'dt_trainer.dll'))) { throw "the zip has no mods\trainer\dt_trainer.dll" }

$dst = Join-Path $Mods 'trainer'
if (Test-Path $dst) { Remove-Item -Recurse -Force $dst }
New-Item -ItemType Directory -Force $Mods | Out-Null
Move-Item $src $dst
Remove-Item -Recurse -Force $tmp
Remove-Item -Force (Join-Path $dst 'override\machines\tractor_terror.toml')
Copy-Item (Join-Path $here 'mod.toml') $dst -Force
Copy-Item (Join-Path $here 'LICENSE.txt') $dst -Force
Copy-Item (Join-Path $here 'preview.png') $dst -Force

$lo = Join-Path $Mods 'loadorder.toml'
if (Test-Path $lo) {
    $text = Get-Content -Raw $lo
    $inOrder = $text -match '(?s)order\s*=\s*\[[^\]]*"trainer"'
    if ($inOrder) { Write-Warning "trainer is in the order of $lo (switched on): switch it off before the export, or pass --off trainer" }
} else {
    Write-Warning "$lo does not exist: without one the sideloader loads every folder, the trainer too"
}
$n = (Get-ChildItem -Recurse -File $dst | Measure-Object).Count
Write-Host "mods\trainer: $n files from DirtTownTrainer_$version.zip; it loads only when ticked in the Library."
