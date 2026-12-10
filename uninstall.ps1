param([switch]$ShowErrors,[int]$LauncherPid)
$ErrorActionPreference = 'Stop'
trap {
    if ($ShowErrors){Add-Type -AssemblyName System.Windows.Forms;[void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'Uninstall could not finish','OK','Error');return}
    throw $_
}
. (Join-Path $PSScriptRoot 'windows-package.ps1')
$install = [IO.Path]::GetFullPath((Get-StudyInstallDirectory))
if ($install -ne $PSScriptRoot) { throw 'Run Uninstall from Windows Installed apps.' }
$files = @(Get-StudyPackageFiles) + @('gecko-host.json','chromium-host.json')
foreach ($file in $files) { Assert-StudyPackagePath (Join-Path $install $file) }
foreach ($name in 'study-assistant','study-browser-link') {
    if (Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $install "$name.exe") }) {
        throw 'Close Academic Enhancement Wizard and its study browser, then run Uninstall again.'
    }
}
$account = [IO.Path]::GetFullPath($env:LOCALAPPDATA)
$profile = [IO.Path]::GetFullPath((Join-Path $account 'StudyAssistantPrototype/Desktop/Profiles/Firefox'))
$tabs = Join-Path $account 'StudyAssistantPrototype/Desktop/study-tabs-firefox.json'
if ($LauncherPid -gt 0) {
    # The short-lived GUI launcher must release the executable before removal.
    $launcher = Get-Process -Id $LauncherPid -ErrorAction SilentlyContinue
    if ($launcher -and $launcher.Path -eq (Join-Path $install 'Academic Enhancement Wizard Setup.exe') -and !$launcher.WaitForExit(5000)) {
        throw 'Close the Setup launcher and try uninstalling again.'
    }
}
$choice = Get-StudyUninstallChoice ((Test-Path -LiteralPath $profile) -or (Test-Path -LiteralPath $tabs))
if ($choice -notin 'Keep','Preferences') { return }
if ($choice -eq 'Preferences') {
    $data=Join-Path $account 'StudyAssistantPrototype/Desktop'
    foreach($name in 'settings.json','study-profile-policy.json','study-browsers.json'){
        $preferences=Join-Path $data $name
        Assert-StudyPackagePath $preferences $data
        if(Test-Path -LiteralPath $preferences -PathType Leaf){Remove-Item -LiteralPath $preferences -Force}
    }
}
Set-StudyShortcuts $install $false $false $false
$key = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
if ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -eq (Join-Path $install 'gecko-host.json')) { Remove-Item -LiteralPath $key }
$chromiumKey='HKCU:/Software/Chromium/NativeMessagingHosts/study_assistant.policy'
if ((Test-Path -LiteralPath $chromiumKey) -and (Get-Item -LiteralPath $chromiumKey).GetValue('') -eq (Join-Path $install 'chromium-host.json')) { Remove-Item -LiteralPath $chromiumKey }
foreach ($file in $files) {
    $path = Join-Path $install $file
    if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
}
foreach ($dir in 'browser/gecko','browser/chromium','browser','catalog','.') {
    $path = [IO.Path]::GetFullPath((Join-Path $install $dir))
    if ((Test-Path -LiteralPath $path) -and !(Get-ChildItem -LiteralPath $path -Force)) { [IO.Directory]::Delete($path) }
}
Remove-Item -LiteralPath 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
