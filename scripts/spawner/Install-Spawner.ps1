#requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Game, [switch]$VerifyOnly)
$ErrorActionPreference = 'Stop'
$Game = (Resolve-Path -LiteralPath $Game).ProviderPath
$kit = Join-Path $PSScriptRoot 'Kit'
$launcher = Join-Path $PSScriptRoot 'DirtTownLauncher.exe'
$manifest = Join-Path $PSScriptRoot 'files.tsv'
$tools = 'mods/dt_tools/dt_breaker_27366926.dll'
$installed = 'mods/.installed/dt_tools.toml'
$load = 'mods/loadorder.toml'
$original = '0d4d482c5d79a67f8fecbafef68e09468654bd272e40b8919e8bae728d0405ed'
$publicLoader = '510359e9d954c5bab084f62acf2570da1ddff52889185f23ae2d05808e41d4c1'
$utf8 = New-Object Text.UTF8Encoding($false)
function Get-StudioHash([string]$File) {
    (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Assert-StudioPath([string]$File) {
    $item = [IO.Path]::GetFullPath($File)
    while ($item) {
        if ((Test-Path -LiteralPath $item) -and ((Get-Item -Force -LiteralPath $item).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Choose a copy without linked folders or files. Found $item"
        }
        $item = [IO.Path]::GetDirectoryName($item)
    }
}
function Test-StudioInstall {
    $p = Start-Process -FilePath $launcher -ArgumentList ('setup-verify --game "' + $Game + '"') -WindowStyle Hidden -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "Setup verification failed. Run DirtTownLauncher.exe setup-verify --game ""$Game"" to see details." }
    Write-Output 'Equipment Spawner verified.'
}
Assert-StudioPath $Game
if ((Get-StudioHash (Join-Path $Game 'dirttown.exe')) -ne 'c8569b9d05f75550d7adc4ef868e2826fe792bcf194290c20979ca76e01acf35') {
    throw 'Choose a Dirt Town test copy on Steam build 27366926.'
}
if (Get-Process -Name dirttown -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $Game 'dirttown.exe') }) {
    throw 'Close this copy of Dirt Town before installing or checking it.'
}
if ((Get-StudioHash $manifest) -ne 'cd2f8194735444e5dac987c375475b02939b387a2c2f3af9d94241f7faa73298') { throw 'Restore files.tsv from the download.' }
$files = @{}
foreach ($row in (Import-Csv -LiteralPath $manifest -Delimiter ([char]9) -Header Digest,Entry)) {
    if ((Get-StudioHash (Join-Path $PSScriptRoot $row.Entry)) -ne $row.Digest) { throw "Changed kit file $($row.Entry)" }
    if ($row.Entry.StartsWith('Kit/')) { $files.Add($row.Entry.Substring(4), $row.Digest) }
}
if ($VerifyOnly) { Test-StudioInstall; return }
foreach ($rel in @($installed,$load,'Spawner backups') + @($files.Keys)) { Assert-StudioPath (Join-Path $Game $rel) }
$target = Join-Path $Game $tools
$hash = Get-StudioHash $target
if ($hash -eq $files[$tools]) { Test-StudioInstall; return }
# Upgrade only an exact, previously installed Beta 1. Keep all user presets and the load order.
if ($hash -eq 'ab381a393f10e46ea074dd3841dbb18f059dee821273a525ef2a421d6a4fac9c') {
    foreach ($rel in $files.Keys) {
        if ($rel -ne $tools -and (Get-StudioHash (Join-Path $Game $rel)) -ne $files[$rel]) {
            throw "Existing Beta 1 asset differs from the kit. Left unchanged at $rel"
        }
    }
    $recordPath = Join-Path $Game $installed
    $record = [IO.File]::ReadAllText($recordPath)
    $size = (Get-Item -LiteralPath $target).Length
    $entry = '(?m)(^path = "dt_breaker_27366926\.dll"\r?\nsize = )' + $size + '(\r?\nsha256 = ")' + $hash + '"'
    if ([regex]::Matches($record,$entry).Count -ne 1) { throw 'Unexpected Beta 1 installation record.' }
    $src = Join-Path $kit $tools
    $record = [regex]::Replace($record,$entry,('${1}'+(Get-Item -LiteralPath $src).Length+'${2}'+$files[$tools]+'"'))
    $backup = Join-Path $Game ('Spawner backups\MP-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
    New-Item -ItemType Directory -Path $backup | Out-Null
    Copy-Item -LiteralPath $target,$recordPath -Destination $backup
    try {
        [IO.File]::Copy($src,$target,$true)
        [IO.File]::WriteAllText($recordPath,$record,$utf8)
        Test-StudioInstall
    } catch {
        [IO.File]::Copy((Join-Path $backup 'dt_breaker_27366926.dll'),$target,$true)
        [IO.File]::Copy((Join-Path $backup 'dt_tools.toml'),$recordPath,$true)
        throw
    }
    Write-Output "Updated Beta 1. Your earlier plugin and record are in $backup"
    return
}
if ($hash -ne $original -or (Get-StudioHash (Join-Path $Game 'version.dll')) -ne $publicLoader) {
    throw 'Use an unmodified 1.5.48 test installation with its matching Tools and loader.'
}
$record = [IO.File]::ReadAllText((Join-Path $Game $installed))
$size = (Get-Item -LiteralPath $target).Length
if (!$record.Contains($original) -or !$record.Contains("size = $size")) { throw 'The installed Tools record does not match 1.5.48.' }
$order = [IO.File]::ReadAllText((Join-Path $Game $load))
$match = [regex]::Match($order,'(?ms)^\s*order\s*=\s*\[(?<list>[^\]]*)\]')
if (!$match.Success) { throw 'Missing load order.' }
$enabled = $match.Groups['list']
foreach ($id in 'dt_tools','machine_pbr','d8t','dozer_d8t_live_screen') {
    if (!$enabled.Value.Contains('"' + $id + '"')) { throw "Enable $id in the public launcher first." }
}
if ($enabled.Value.IndexOf('"dozer_d8t_live_screen"') -lt $enabled.Value.IndexOf('"d8t"')) {
    throw 'Load the D8T live screen after d8t to match the paint masks.'
}
$mods = @($files.Keys | Where-Object { $_ -like 'mods/dtv_*/mod.toml' } | ForEach-Object { $_.Split('/')[1] } | Sort-Object)
if ($mods.Count -ne 6) { throw 'Incomplete spawner package.' }
foreach ($id in $mods) {
    if ((Test-Path -LiteralPath (Join-Path $Game "mods/$id")) -or $order.Contains('"' + $id + '"')) {
        throw "Keep your existing $id. Choose a clean copy for this beta."
    }
}
if (Test-Path -LiteralPath (Join-Path $Game 'dt_custom')) { throw 'Choose a clean copy without an earlier dt_custom folder.' }
$extra = if ($enabled.Value.TrimEnd().EndsWith(',')) { '' } else { ',' }
foreach ($id in $mods) { $extra += [Environment]::NewLine + '  "' + $id + '",' }
$order = $order.Insert($enabled.Index + $enabled.Length, $extra + [Environment]::NewLine)
$record = $record.Replace($original,$files[$tools]).Replace("size = $size",('size = ' + (Get-Item -LiteralPath (Join-Path $kit $tools)).Length))
$backup = Join-Path $Game ('Spawner backups\' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Path $backup | Out-Null
$changed = @($installed,$load,$tools,'version.dll')
foreach ($rel in $changed) { Copy-Item -LiteralPath (Join-Path $Game $rel) -Destination $backup }
Write-Output "Original files saved in $backup"
$created = New-Object 'Collections.Generic.List[string]'
try {
    foreach ($rel in $files.Keys) {
        $dest = Join-Path $Game $rel
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
        [IO.File]::Copy((Join-Path $kit $rel),$dest,($rel -eq $tools -or $rel -eq 'version.dll'))
        if ($changed -notcontains $rel) { $created.Add($rel) }
        if ((Get-StudioHash $dest) -ne $files[$rel]) { throw "Could not verify $rel" }
    }
    [IO.File]::WriteAllText((Join-Path $Game $installed),$record,$utf8)
    [IO.File]::WriteAllText((Join-Path $Game $load),$order,$utf8)
    Test-StudioInstall
    Write-Output 'Ready. Use the included launcher for this game copy.'
} catch {
    foreach ($rel in $changed) {
        [IO.File]::Copy((Join-Path $backup ([IO.Path]::GetFileName($rel))),(Join-Path $Game $rel),$true)
    }
    foreach ($rel in $created) {
        $path = Join-Path $Game $rel
        if ((Test-Path -LiteralPath $path) -and (Get-StudioHash $path) -eq $files[$rel]) {
            $save = Join-Path $backup "incomplete/$rel"
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($save))
            [IO.File]::Move($path,$save)
        }
    }
    foreach ($root in (@('dt_custom') + @($mods | ForEach-Object { "mods/$_" }))) {
        $path = Join-Path $Game $root
        if (Test-Path -LiteralPath $path) {
            $dirs = @(Get-ChildItem -LiteralPath $path -Directory -Recurse | Sort-Object FullName -Descending | ForEach-Object { $_.FullName }) + @($path)
            foreach ($dir in $dirs) {
                if (![IO.Directory]::GetFileSystemEntries($dir).Count) { [IO.Directory]::Delete($dir,$false) }
            }
        }
    }
    throw
}
