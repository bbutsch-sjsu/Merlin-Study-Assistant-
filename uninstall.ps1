$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-package.ps1')
$install = [IO.Path]::GetFullPath((Get-StudyInstallDirectory))
if ($install -ne $PSScriptRoot) { throw 'Run Uninstall from Windows Installed apps.' }
$files = @(Get-StudyPackageFiles) + @('gecko-host.json')
foreach ($file in $files) { Assert-StudyPackagePath (Join-Path $install $file) }
foreach ($name in 'study-assistant','study-browser-link') {
    if (Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $install "$name.exe") }) {
        throw 'Close Academic Enhancement Wizard and the Firefox study window, then run Uninstall again.'
    }
}
$account = [IO.Path]::GetFullPath($env:LOCALAPPDATA)
$profile = [IO.Path]::GetFullPath((Join-Path $account 'StudyAssistantPrototype/Desktop/Profiles/Firefox'))
$tabs = Join-Path $account 'StudyAssistantPrototype/Desktop/study-tabs-firefox.json'
$choice = Get-StudyUninstallChoice ((Test-Path -LiteralPath $profile) -or (Test-Path -LiteralPath $tabs))
if ($choice -notin 'Keep','Delete') { return }
if ($choice -eq 'Delete') {
    $sessionLock = Join-Path $account 'StudyAssistantPrototype/Desktop/study-profile-session.lock'
    if (Test-Path -LiteralPath $sessionLock) {
        try { [IO.File]::Open($sessionLock,'Open','Read','None').Dispose() } catch { throw 'Close all copies of Academic Enhancement Wizard before deleting the study profile.' }
    }
    foreach ($target in $profile,$tabs) {
        for ($p = $target; $p -ne $account; $p = [IO.Path]::GetDirectoryName($p)) {
            if (!$p.StartsWith($account + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected profile location.' }
            if ((Test-Path -LiteralPath $p) -and ((Get-Item -LiteralPath $p -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Profile contains a redirected path. Nothing was removed.' }
        }
    }
    if (Test-Path -LiteralPath $profile) {
        if ((Resolve-Path -LiteralPath $profile).ProviderPath -ne $profile) { throw 'Unexpected profile location.' }
        $lock = Join-Path $profile 'parent.lock'
        if (Test-Path -LiteralPath $lock) {
            try { [IO.File]::Open($lock,'Open','ReadWrite','None').Dispose() } catch { throw 'Close the Firefox study window and retry.' }
        }
        $pending = New-Object 'System.Collections.Generic.Stack[string]'
        $pending.Push($profile)
        while ($pending.Count) {
            foreach ($item in Get-ChildItem -Force -LiteralPath $pending.Pop()) {
                if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'A linked file was found in the study profile. Nothing was removed.' }
                if ($item.PSIsContainer) { $pending.Push($item.FullName) }
            }
        }
        Remove-Item -LiteralPath $profile -Recurse -Force
    }
    if (Test-Path -LiteralPath $tabs -PathType Leaf) { Remove-Item -LiteralPath $tabs -Force }
}
$shortcut = Join-Path (Get-StudyDesktopDirectory) 'Academic Enhancement Wizard.lnk'
if ((Test-Path -LiteralPath $shortcut) -and (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath -eq (Join-Path $install 'study-assistant.exe')) { Remove-Item -LiteralPath $shortcut }
$key = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
if ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -eq (Join-Path $install 'gecko-host.json')) { Remove-Item -LiteralPath $key }
foreach ($file in $files) {
    $path = Join-Path $install $file
    if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
}
foreach ($dir in 'browser/gecko','browser','catalog','.') {
    $path = [IO.Path]::GetFullPath((Join-Path $install $dir))
    if ((Test-Path -LiteralPath $path) -and !(Get-ChildItem -LiteralPath $path -Force)) { [IO.Directory]::Delete($path) }
}
Remove-Item -LiteralPath 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
