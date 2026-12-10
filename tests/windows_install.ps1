# Run in a new PowerShell process. Exercise the archive without touching real app registrations.
param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$fixture = Join-Path $temp ('study-install-test-' + [guid]::NewGuid().ToString('N'))
$hive = 'HKCU:\Software\StudyAssistantTest-' + [guid]::NewGuid().ToString('N')
$realHive = (New-Item -Path $hive).Name
try {
    New-Item -ItemType Directory -Path $fixture | Out-Null
    Expand-Archive -LiteralPath $Archive -DestinationPath "$fixture/source"
    $env:LOCALAPPDATA = "$fixture/account"
    New-Item -ItemType Directory -Path "$fixture/desktop" | Out-Null
    # Override only desktop discovery inside the fixture copy.
    Add-Content -LiteralPath "$fixture/source/windows-package.ps1" -Value ([Environment]::NewLine + 'function Get-StudyDesktopDirectory { Join-Path $env:LOCALAPPDATA "../desktop" }')
    Add-Content -LiteralPath "$fixture/source/windows-package.ps1" -Value ([Environment]::NewLine + 'function Get-StudyUninstallChoice([bool]$HasProfile) { $env:STUDY_FIXTURE_CHOICE }')
    Remove-PSDrive -Name HKCU -Force
    New-PSDrive -Name HKCU -PSProvider Registry -Root $realHive | Out-Null
    $reg = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
    $hostKey = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
    $profile = "$env:LOCALAPPDATA/StudyAssistantPrototype/Desktop/Profiles/Firefox"
    New-Item -ItemType Directory -Path $profile -Force | Out-Null
    Set-Content -LiteralPath "$profile/keep.txt" -Value 'keep'
    $oldKey = 'HKCU:/Software/Microsoft/Edge/NativeMessagingHosts/study_assistant.policy'
    New-Item -Path $oldKey -Force | Out-Null
    $oldManifest = Join-Path $fixture 'chromium-host.json'
    @{name='study_assistant.policy';path=(Join-Path $fixture 'study-browser-link.exe');allowed_origins=@('chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/')} | ConvertTo-Json | Set-Content -LiteralPath $oldManifest
    Set-Item -LiteralPath $oldKey -Value $oldManifest
    $personal = "$env:LOCALAPPDATA/OtherFirefoxProfile"
    New-Item -ItemType Directory -Path $personal | Out-Null
    Set-Content -LiteralPath "$personal/keep.txt" -Value 'keep'
    $tabs = "$env:LOCALAPPDATA/StudyAssistantPrototype/Desktop/study-tabs-firefox.json"
    Set-Content -LiteralPath $tabs -Value '[]'
    foreach ($pass in 1,2) {
        & "$fixture/source/setup-release.ps1"
        if (Test-Path -LiteralPath $oldKey) { throw 'Legacy Edge registration still present' }
        $entry = Get-ItemProperty -LiteralPath $reg
        $installed = $entry.InstallLocation
        if ($entry.DisplayName -ne 'Academic Enhancement Wizard' -or !$entry.DisplayVersion -or !$entry.UninstallString.EndsWith(('"{0}"' -f (Join-Path $installed 'uninstall.ps1')))) { throw 'Missing Windows uninstall entry' }
        if (!(Test-Path -LiteralPath (Get-Item -LiteralPath $hostKey).GetValue(''))) { throw 'Missing Firefox manifest' }
        $link = Get-ChildItem -LiteralPath "$fixture/desktop" -Filter '*.lnk'
        if ((New-Object -ComObject WScript.Shell).CreateShortcut($link.FullName).TargetPath -ne (Join-Path $installed 'study-assistant.exe')) { throw 'Wrong shortcut target' }
        Set-Content -LiteralPath "$installed/unrelated.txt" -Value 'keep'
        $env:STUDY_FIXTURE_CHOICE = 'Cancel'
        & "$installed/uninstall.ps1"
        if (!(Test-Path -LiteralPath $reg) -or !(Test-Path "$profile/keep.txt")) { throw 'Cancel changed the installation' }
        $env:STUDY_FIXTURE_CHOICE = if ($pass -eq 1) { 'Keep' } else { 'Delete' }
        & "$installed/uninstall.ps1"
        if ((Test-Path -LiteralPath $reg) -or (Test-Path -LiteralPath $hostKey) -or (Test-Path -LiteralPath $link.FullName) -or (Test-Path -LiteralPath "$installed/study-assistant.exe")) { throw 'Incomplete uninstall' }
        if (!(Test-Path "$installed/unrelated.txt") -or !(Test-Path "$personal/keep.txt")) { throw 'User data was removed' }
        if ((Test-Path "$profile/keep.txt") -ne ($pass -eq 1) -or (Test-Path $tabs) -ne ($pass -eq 1)) { throw 'Incorrect profile removal behavior' }
    }
    Write-Output 'PASS Windows release install, uninstall, reinstall and data preservation'
} finally {
    if ($realHive -match '^HKEY_CURRENT_USER\\Software\\StudyAssistantTest-[0-9a-f]{32}$') { Remove-Item -LiteralPath "Registry::$realHive" -Recurse -Force }
    if ([IO.Path]::GetDirectoryName($fixture) -eq $temp.TrimEnd('\') -and [IO.Path]::GetFileName($fixture) -match '^study-install-test-[0-9a-f]{32}$') { Remove-Item -LiteralPath $fixture -Recurse -Force }
}
