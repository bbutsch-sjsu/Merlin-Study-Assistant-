# Exercise discovery with synthetic Windows records and temporary executable paths.
$ErrorActionPreference = 'Stop'
$fixture = New-TemporaryFile
$dir = New-Item -ItemType Directory -Path ($fixture.FullName + '.apps')
try {
    $game = New-Item -Path (Join-Path $dir 'steam.exe') -ItemType File
    $notes = New-Item -Path (Join-Path $dir 'notes.exe') -ItemType File
    $installer = New-Item -Path (Join-Path $dir 'setup.exe') -ItemType File
    $playable = New-Item -Path (Join-Path $dir 'actual-game.exe') -ItemType File
    $manifest = New-Item -Path (Join-Path $dir 'game.item') -ItemType File
    @{DisplayName='Fixture game';InstallLocation=$dir.FullName;LaunchExecutable=$playable.Name} | ConvertTo-Json | Set-Content $manifest.FullName
    function Get-ChildItem { param($LiteralPath, [switch]$Recurse, [switch]$File, $Filter)
        if ($Filter -eq '*.item') { $manifest }
    }
    function Get-StartApps {}
    function Get-AppxPackage {}
    function Get-ItemProperty {
        if ($args[0] -like '*Valve/Steam') {return}
        foreach ($label in 'Visual C++ Redistributable','Camera','Calculator','Display driver') {
            [pscustomobject]@{DisplayName=$label;DisplayIcon=$installer.FullName.Replace('setup.exe','actual-game.exe')}
        }
        foreach ($file in $game,$notes,$installer) {
            [pscustomobject]@{DisplayName=$file.BaseName; DisplayIcon=('"'+$file.FullName+'",0')}
        }
    }
    $records = (& "$PSScriptRoot/../catalog/scan.ps1") | ConvertFrom-Json
    if ($records.Count -ne 2 -or $game.FullName -notin $records.path -or $notes.FullName -notin $records.path) {
        throw 'Unexpected discovery results in fixture'
    }
    'PASS: scan identified eligible records, excluded setup and deduplicated entries.'
} finally {
    foreach ($path in $game,$notes,$installer,$playable,$manifest,$dir,$fixture) {
        if ($path) {Remove-Item -LiteralPath $path.FullName}
    }
}
