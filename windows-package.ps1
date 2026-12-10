function Get-StudyDesktopDirectory {
    [Environment]::GetFolderPath('Desktop')
}
. (Join-Path $PSScriptRoot 'installer-ui.ps1')
function Get-StudyPackageFiles {
    'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','Academic Enhancement Wizard Setup.exe','windows-package.ps1','installer-ui.ps1','uninstall.ps1','version.txt'
    'catalog/hagezi-social.txt','catalog/LICENSE-HaGeZi.txt','catalog/LICENSE-Scoop.txt','catalog/LICENSE-Ludusavi.txt','catalog/LICENSE-WinGet.txt'
    foreach ($asset in 'manifest.json','background.js','site-policy.js','content.js','blocked.html','blocked.js','blocked-wizard.png','debloat-rules.js','LICENSE','study-layout.css','study-assistant-logo.png') { "browser/gecko/$asset"; "browser/chromium/$asset" }
    if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'browser/study-filters.xpi')) { 'browser/study-filters.xpi' }
}
function Assert-StudyPackagePath([string]$Path,[string]$Base = (Get-StudyInstallDirectory)) {
    $root = [IO.Path]::GetFullPath($Base)
    $full = [IO.Path]::GetFullPath($Path)
    if (!$full.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "Unexpected package path $full" }
    for ($item = $full; $item -and $item -ne $env:LOCALAPPDATA; $item = [IO.Path]::GetDirectoryName($item)) {
        if ((Test-Path -LiteralPath $item) -and ((Get-Item -Force -LiteralPath $item).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Unexpected link $item" }
    }
}
function Set-StudyShortcuts([string]$Folder,[bool]$Desktop,[bool]$Menu,[bool]$RemoveLink) {
    $shell=New-Object -ComObject WScript.Shell
    $exe=Join-Path $Folder 'study-assistant.exe'
    $ps=Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
    $setup=Join-Path $Folder 'Academic Enhancement Wizard Setup.exe'
    $legacyArgs='-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "{0}" -ShowErrors' -f (Join-Path $Folder 'uninstall.ps1')
    $removePath=Join-Path $Folder 'Uninstall Academic Enhancement Wizard.lnk'
    $entries=@(
        @{path=(Join-Path (Get-StudyDesktopDirectory) 'Academic Enhancement Wizard.lnk'); enabled=$Desktop; target=$exe; arguments=''}
        @{path=(Join-Path (Get-StudyStartDirectory) 'Academic Enhancement Wizard.lnk'); enabled=$Menu; target=$exe; arguments=''}
        @{path=$removePath; enabled=$RemoveLink; target=$setup; arguments='--uninstall'}
    )
    foreach($entry in $entries){
        $exists=Test-Path -LiteralPath $entry.path
        if(!$exists -and !$entry.enabled){continue}
        $link=$shell.CreateShortcut($entry.path)
        $ownedLegacyLink=$entry.path -eq $removePath -and $link.TargetPath -eq $ps -and $link.Arguments -ceq $legacyArgs
        if($exists -and !$ownedLegacyLink -and ($link.TargetPath -ne $entry.target -or $link.Arguments -ne $entry.arguments)){
            if($entry.enabled){throw "A different shortcut already uses $($entry.path)."}
            continue
        }
        if(!$entry.enabled){Remove-Item -LiteralPath $entry.path;continue}
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($entry.path)) | Out-Null
        $link.TargetPath=$entry.target;$link.Arguments=$entry.arguments
        $link.WorkingDirectory=$Folder;$link.IconLocation=(Join-Path $Folder 'study-assistant.ico')+',0'
        $link.Save()
    }
}
