param([string]$Game)
# Builds an importable folder next to this script. The installed game is read-only.
$ErrorActionPreference = 'Stop'
if (-not $Game) {
    $Game = (Read-Host 'Paste the Dirt Town folder containing dirttown.exe').Trim().Trim('"')
}
if (-not (Test-Path -LiteralPath (Join-Path $Game 'dirttown.exe') -PathType Leaf)) {
    throw 'Select the Dirt Town installation folder.'
}
$mods = Join-Path $Game 'mods'
$target = Join-Path $PSScriptRoot 'dozer_boneyardxl'
if (Test-Path -LiteralPath $target) { throw 'An output folder already exists. Extract the download to a fresh folder.' }
function Read-XLInput([string]$Path, [string]$SHA) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf) -or (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $SHA) {
        throw "Missing or incompatible file $Path. Check the download and run Set Up Mods with the official Dozer XL and Six Speed enabled."
    }
    return ,([System.IO.File]::ReadAllBytes($Path))
}
$base = Read-XLInput (Join-Path $mods 'dozer_xl/machines/dozer_xl.mesh') '699521b1dbca96c051c42d328341198a5bd2c3590e3ccbaaecd7420676c35f3a'
$rig = Read-XLInput (Join-Path $mods 'dozer_xl/machines/dozer_xl_rig.toml') '9e0366f6ab450c53cfb0f316ff7a824ca93b19d5fb614e5d522e0e3154b81278'
$tune = Read-XLInput (Join-Path $mods 'xl_traction/machines/dozer_xl.toml') 'a4eb849e31d2679a40001e31af5433c0f9eb05903fe0f35efe5dcde5f6f1f43c'
$mesh = Read-XLInput (Join-Path $PSScriptRoot 'XL.geometry') '44e615c6f8cdc2c0335e2877f0ce65501da0de8a319c6c28df3bf681454c23e4'
# Only the compatible node table comes from the player's XL.
[Array]::Copy($base,24,$mesh,24,336*64)
$text = [Text.Encoding]::UTF8.GetString($tune)
$text = $text.Replace('dozer_xl','dozer_boneyardxl').Replace('# Dozer XL six-speed tuning. Only the XL configuration is overridden.','# Boneyard XL | local six-speed configuration')
foreach ($sign in @('','-')) {
    $text = $text.Replace("-2.031, ${sign}0.615, 4.5525","-2.009, ${sign}0.719, 4.611")
    $text = $text.Replace("-5.6115, ${sign}0.855, 4.44","-5.389, ${sign}0.931, 4.58")
    $text = $text.Replace("-5.3055, ${sign}1.245, 2.67","-5.449, ${sign}0.754, 2.422")
}
$text = $text.Replace('[-1.35, -0.405, 4.545]','[-1.24, -0.403, 4.456]')
$files = @{
    'machines/dozer_boneyardxl.mesh' = $mesh
    'machines/dozer_boneyardxl.toml' = [Text.Encoding]::UTF8.GetBytes($text)
    'machines/dozer_boneyardxl_rig.toml' = $rig
    'machines/dozer_boneyardxl.walk.toml' = Read-XLInput (Join-Path $PSScriptRoot 'XL.walk.toml') 'cb746705cca12e69659d930d99cecc53f159dbbec343ecc01aee9eece8d38dcf'
    'ui/spawner/dozer_boneyardxl.jpg' = Read-XLInput (Join-Path $PSScriptRoot 'XL.jpg') '486688e887602dca30f0af8867cb2e2e6b479c99d1f1f0c07f6c119aa86694f3'
    'mod.toml' = Read-XLInput (Join-Path $PSScriptRoot 'XL.toml') '6026b2101175a2f5a4de137af82946c9ac0c24ac1a7c898858e91f73c47fc584'
}
$sha256 = [Security.Cryptography.SHA256]::Create()
function Get-XLHash([byte[]]$Data) { [BitConverter]::ToString($sha256.ComputeHash($Data)).Replace('-','') }
if ((Get-XLHash $mesh) -ne '0a230ffbf157e95df77f525e066ccd076dc5343ec8c2f829e536a525257d6907' -or
    (Get-XLHash $files['machines/dozer_boneyardxl.toml']) -ne 'c84cb38d9b385949842e09dbf9788d4ba28d6531135816e8cdbf09aefa1f10cf') {
    throw 'Unexpected generated model. No files were installed.'
}
$stage = Join-Path $PSScriptRoot ([Guid]::NewGuid().ToString('N'))
foreach ($rel in $files.Keys) {
    $file = Join-Path $stage $rel
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
    [IO.File]::WriteAllBytes($file,$files[$rel])
}
[IO.Directory]::Move($stage,$target)
Write-Output "Ready. Use Add a mod folder in Dirt Town Launcher and select $target."
