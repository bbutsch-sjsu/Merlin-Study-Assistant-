# Exercise discovery with synthetic Windows records and temporary executable paths.
$ErrorActionPreference = 'Stop'
$fixture = New-TemporaryFile
$dir = New-Item -ItemType Directory -Path ($fixture.FullName + '.apps')
try {
    $game = New-Item -Path (Join-Path $dir 'steam.exe') -ItemType File
    $camera = New-Item -Path (Join-Path $dir 'Camera') -ItemType Directory
    $discord = New-Item -Path (Join-Path $camera 'Discord.exe') -ItemType File
    $notes = New-Item -Path (Join-Path $dir 'NodeStudio.exe') -ItemType File
    $installer = New-Item -Path (Join-Path $dir 'setup.exe') -ItemType File
    $roblox = New-Item -Path (Join-Path $dir 'robloxplayerbeta.exe') -ItemType File
    $shellLinks = New-Object -ComObject WScript.Shell
    $linkPath = Join-Path $dir 'Direct Roblox.lnk'
    $link = $shellLinks.CreateShortcut($linkPath)
    $link.TargetPath = $roblox.FullName
    $link.Save()
    $shortcut = Get-Item -LiteralPath $linkPath
    $playable = New-Item -Path (Join-Path $dir 'actual-game.exe') -ItemType File
    $manifest = New-Item -Path (Join-Path $dir 'game.item') -ItemType File
    @{DisplayName='Fixture game';InstallLocation=$dir.FullName;LaunchExecutable=$playable.Name} | ConvertTo-Json | Set-Content $manifest.FullName
    function Get-ChildItem { param($LiteralPath, [switch]$Recurse, [switch]$File, $Filter)
        if ($Filter -eq '*.lnk') { $shortcut }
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
        foreach ($n in 1..100) {
            [pscustomobject]@{DisplayName='Discord'; Publisher='Discord Inc.'; DisplayIcon=('"'+$discord.FullName+'",-42')}
            [pscustomobject]@{DisplayName='Orphaned entry';DisplayIcon=(Join-Path $dir 'missing.exe')}
        }
    }
    $records = (& "$PSScriptRoot/../catalog/scan.ps1") | ConvertFrom-Json
    $paths = $records | ForEach-Object { $_.path }
    if ($notes.FullName -notin $paths -or $records.Count -ne 5 -or $playable.FullName -notin $paths -or $game.FullName -notin $paths -or $discord.FullName -notin $paths -or $roblox.FullName -notin $paths) {
        throw 'Unexpected discovery results in fixture'
    }
    if (($records | Where-Object path -EQ $discord.FullName).publisher -ne 'Discord Inc.' -or
        ($records | Where-Object path -EQ $roblox.FullName).name -ne 'Direct Roblox' -or
        ($records | Where-Object path -EQ $playable.FullName).name -ne 'Fixture game') {
        throw 'Windows discovery lost installed publisher or launchable app names'
    }
    'PASS: scan handled direct launch shortcuts and quoted icon paths, deduplicated repeated records, and excluded missing binaries and installers.'
} finally {
    foreach ($path in $game,$notes,$installer,$playable,$manifest,$discord,$camera,$shortcut,$roblox,$dir,$fixture) {
        if ($path) {Remove-Item -LiteralPath $path.FullName}
    }
}
