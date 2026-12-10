# Run from an extracted release folder. Install only the known runtime files.
param([switch]$Wizard)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-package.ps1')
$release = Get-StudyInstallDirectory
trap {
    if ($Wizard) { [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, 'Setup could not finish', 'OK', 'Error') }
    break
}
if ($Wizard) {
    Add-Type -AssemblyName System.Windows.Forms
    $answer = [Windows.Forms.MessageBox]::Show("Install Academic Enhancement Wizard for your account in $release and add a desktop shortcut? You can remove it later in Windows Installed apps.", 'Academic Enhancement Wizard setup', 'OKCancel', 'Information')
    if ($answer -ne 'OK') { return }
}
$files = @(Get-StudyPackageFiles)
foreach ($file in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $file) -PathType Leaf)) { throw "Incomplete Windows package. Missing $file" }
}
foreach ($file in $files) {
    $source = Join-Path $PSScriptRoot $file
    $dest = Join-Path $release $file
    Assert-StudyPackagePath $dest
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
    if (!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $dest).Hash) { Copy-Item -LiteralPath $source -Destination $dest -Force }
}
$hostExe = (Get-Item -LiteralPath (Join-Path $release 'study-browser-link.exe')).FullName
$utf8 = [System.Text.UTF8Encoding]::new($false)
$manifest = @{name='study_assistant.policy';description='Local study session filters';path=$hostExe;type='stdio';allowed_extensions=@('study-filters@study-assistant.local')}
$manifestPath = Join-Path $release 'gecko-host.json'
Assert-StudyPackagePath $manifestPath
[IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json), $utf8)
$key = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
New-Item -Path $key -Force | Out-Null
Set-Item -LiteralPath $key -Value $manifestPath
# Older Academic Enhancement Wizard releases registered an unpacked Chromium extension.
# Retire only this product's exact manifest and helper pairing.
foreach ($vendor in 'Google/Chrome','Microsoft/Edge','BraveSoftware/Brave-Browser') {
    $oldKey = "HKCU:/Software/$vendor/NativeMessagingHosts/study_assistant.policy"
    if (!(Test-Path -LiteralPath $oldKey)) { continue }
    $oldPath = (Get-Item -LiteralPath $oldKey).GetValue('')
    if (!$oldPath -or [IO.Path]::GetFileName($oldPath) -ne 'chromium-host.json' -or !(Test-Path -LiteralPath $oldPath -PathType Leaf)) { continue }
    try { $old = Get-Content -Raw -LiteralPath $oldPath | ConvertFrom-Json } catch { continue }
    if ($old.name -eq 'study_assistant.policy' -and $old.path -eq (Join-Path ([IO.Path]::GetDirectoryName($oldPath)) 'study-browser-link.exe') -and
        $old.allowed_origins -contains 'chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/') { Remove-Item -LiteralPath $oldKey }
}
$shortcutPath = Join-Path (Get-StudyDesktopDirectory) 'Academic Enhancement Wizard.lnk'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
$shortcut.TargetPath = (Resolve-Path "$release/study-assistant.exe").Path
$shortcut.Arguments = ''
$shortcut.WorkingDirectory = $release
$shortcut.IconLocation = (Resolve-Path "$release/study-assistant.ico").Path + ',0'
$shortcut.Description = 'Academic Enhancement Wizard desktop timer and study browser'
$shortcut.Save()
# Existing pins keep a separate shortcut. Update only pins for this exact executable.
$pinFolder = Join-Path $env:APPDATA 'Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar'
if (Test-Path -LiteralPath $pinFolder -PathType Container) {
    $pinShell = New-Object -ComObject WScript.Shell
    foreach ($file in Get-ChildItem -LiteralPath $pinFolder -Filter '*.lnk' -File) {
        try {
            $pin = $pinShell.CreateShortcut($file.FullName)
            if ($pin.TargetPath -eq $shortcut.TargetPath) {
                $pin.IconLocation = $shortcut.IconLocation
                $pin.Save()
            }
        } catch { Write-Verbose "Windows could not refresh this pinned shortcut." }
    }
}
$oldShortcut = Join-Path (Get-StudyDesktopDirectory) 'Study Assistant - Rust Prototype.lnk'
if (Test-Path -LiteralPath $oldShortcut) {
    $oldTarget = (New-Object -ComObject WScript.Shell).CreateShortcut($oldShortcut).TargetPath
    if ($oldTarget -eq $shortcut.TargetPath) { Remove-Item -LiteralPath $oldShortcut }
}
$key = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
New-Item -Path $key -Force | Out-Null
$values = @{DisplayName='Academic Enhancement Wizard';DisplayVersion=(Get-Content -LiteralPath (Join-Path $release 'version.txt') -Raw).Trim();DisplayIcon=$shortcut.IconLocation;InstallLocation=$release;UninstallString=('"{0}" -NoProfile -ExecutionPolicy Bypass -File "{1}"' -f "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe",(Join-Path $release 'uninstall.ps1'))}
foreach ($name in $values.Keys) { New-ItemProperty -LiteralPath $key -Name $name -Value $values[$name] -Force | Out-Null }
if ($Wizard -and [Windows.Forms.MessageBox]::Show('Installation complete. Open Academic Enhancement Wizard to set up your Firefox study profile?', 'Academic Enhancement Wizard setup', 'YesNo', 'Information') -eq 'Yes') {
    Start-Process -FilePath $shortcut.TargetPath -WorkingDirectory $release
}
