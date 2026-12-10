param([switch]$Wizard,[string]$InstallDirectory)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'windows-package.ps1')
function Resolve-StudyDestination([string]$Folder) {
    $folder=[Environment]::ExpandEnvironmentVariables($Folder.Trim())
    if($folder -notmatch '^[a-zA-Z]:[\\/]'){throw 'Choose a full folder path on a local drive.'}
    $full=[IO.Path]::GetFullPath($folder).TrimEnd('\')
    if($full.Length -le 3 -or $full -eq $PSScriptRoot -or $full.StartsWith($PSScriptRoot + '\',[StringComparison]::OrdinalIgnoreCase)){throw 'Choose a dedicated application folder.'}
    Assert-StudyPackagePath (Join-Path $full 'study-assistant.exe') $full
    return $full
}
function Install-StudyApplication([string]$Folder,[bool]$ConfigureBrowsers=$false,[bool]$Firefox=$false,[bool]$Chromium=$false) {
$release=Resolve-StudyDestination $Folder
$old=Get-StudyRegisteredDirectory
if($release -ne $old) {
    foreach ($reserved in @((Get-StudyPackageFiles))+@('gecko-host.json','chromium-host.json','browser/study-filters.xpi','Uninstall Academic Enhancement Wizard.lnk')){
        if(Test-Path -LiteralPath (Join-Path $release $reserved)){throw "Setup would overwrite an existing file. Choose a different folder."}
    }
}
if ($old -and $release -ne $old -and ($release.StartsWith($old+'\',[StringComparison]::OrdinalIgnoreCase) -or $old.StartsWith($release+'\',[StringComparison]::OrdinalIgnoreCase))){throw 'Choose a location outside the previous installation folder.'}
foreach($process in Get-Process -Name 'study-assistant','study-browser-link' -ErrorAction SilentlyContinue){
    if($process.Path -and [IO.Path]::GetDirectoryName($process.Path) -in @($old,$release)){throw 'Close the Wizard and its study browser before installing.'}
}
$files = @(Get-StudyPackageFiles)
foreach ($file in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $file) -PathType Leaf)) { throw "Incomplete Windows package. Missing $file" }
}
foreach ($file in $files) {
    $source = Join-Path $PSScriptRoot $file
    $dest = Join-Path $release $file
    Assert-StudyPackagePath $dest $release
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
    if (!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $dest).Hash) { Copy-Item -LiteralPath $source -Destination $dest -Force }
}
if($ConfigureBrowsers){
    $arguments=@('--configure-browsers')
    if($Firefox){$arguments+='firefox'}
    if($Chromium){$arguments+='chromium'}
    $psi=New-Object Diagnostics.ProcessStartInfo
    $psi.FileName=Join-Path $release 'study-browser-link.exe'
    $psi.Arguments=$arguments -join ' ';$psi.UseShellExecute=$false;$psi.CreateNoWindow=$true
    $psi.RedirectStandardError=$true
    $job=[Diagnostics.Process]::Start($psi)
    try{
        $errors=$job.StandardError.ReadToEndAsync()
        while(!$job.WaitForExit(100)){[Windows.Forms.Application]::DoEvents()}
        if($job.ExitCode -ne 0){throw ("Browser setup could not finish. "+$errors.Result.Trim())}
    }finally{$job.Dispose()}
}
$hostExe = (Get-Item -LiteralPath (Join-Path $release 'study-browser-link.exe')).FullName
$utf8 = [System.Text.UTF8Encoding]::new($false)
$manifest = @{name='study_assistant.policy';description='Local study session filters';path=$hostExe;type='stdio';allowed_extensions=@('study-filters@study-assistant.local')}
$manifestPath = Join-Path $release 'gecko-host.json'
Assert-StudyPackagePath $manifestPath $release
[IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json), $utf8)
$key = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
New-Item -Path $key -Force | Out-Null
Set-Item -LiteralPath $key -Value $manifestPath
$chromiumManifest = Join-Path $release 'chromium-host.json'
Assert-StudyPackagePath $chromiumManifest $release
[IO.File]::WriteAllText($chromiumManifest, (@{name='study_assistant.policy';description='Chromium study profile';path=$hostExe;type='stdio';allowed_origins=@('chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/')} | ConvertTo-Json), $utf8)
$key = 'HKCU:/Software/Chromium/NativeMessagingHosts/study_assistant.policy'
New-Item -Path $key -Force | Out-Null
Set-Item -LiteralPath $key -Value $chromiumManifest
# Older Academic Enhancement Wizard releases registered an unpacked Chromium extension.
# Retire only this product's exact manifest and helper pairing.
foreach ($vendor in 'Google/Chrome','Microsoft/Edge','BraveSoftware/Brave-Browser') {
    $oldKey = "HKCU:/Software/$vendor/NativeMessagingHosts/study_assistant.policy"
    if (!(Test-Path -LiteralPath $oldKey)) { continue }
    $oldPath = (Get-Item -LiteralPath $oldKey).GetValue('')
    if (!$oldPath -or [IO.Path]::GetFileName($oldPath) -ne 'chromium-host.json' -or !(Test-Path -LiteralPath $oldPath -PathType Leaf)) { continue }
    try { $legacy = Get-Content -Raw -LiteralPath $oldPath | ConvertFrom-Json } catch { continue }
    if ($legacy.name -eq 'study_assistant.policy' -and $legacy.path -eq (Join-Path ([IO.Path]::GetDirectoryName($oldPath)) 'study-browser-link.exe') -and
        $legacy.allowed_origins -contains 'chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/') { Remove-Item -LiteralPath $oldKey }
}
$key = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
New-Item -Path $key -Force | Out-Null
$values = @{DisplayName='Academic Enhancement Wizard';DisplayVersion=(Get-Content -LiteralPath (Join-Path $release 'version.txt') -Raw).Trim();DisplayIcon=(Join-Path $release "study-assistant.ico");InstallLocation=$release;UninstallString=('"{0}" --uninstall' -f (Join-Path $release 'Academic Enhancement Wizard Setup.exe'))}
foreach ($name in $values.Keys) { New-ItemProperty -LiteralPath $key -Name $name -Value $values[$name] -Force | Out-Null }

if ($old -and $old -ne $release -and (Test-Path -LiteralPath (Join-Path $old 'gecko-host.json'))) {
    $manifest=Get-Content -Raw -LiteralPath (Join-Path $old 'gecko-host.json') | ConvertFrom-Json
    if($manifest.name -eq 'study_assistant.policy' -and $manifest.path -eq (Join-Path $old 'study-browser-link.exe')){
        Set-StudyShortcuts $old $false $false $false
        foreach($file in @($files)+@('gecko-host.json','chromium-host.json')){
            $target=Join-Path $old $file
            Assert-StudyPackagePath $target $old
            if(Test-Path -LiteralPath $target -PathType Leaf){Remove-Item -LiteralPath $target -Force}
        }
    }
}
}
if (!$InstallDirectory){$InstallDirectory=Get-StudyInstallDirectory}
if ($Wizard){
    $enabled=@()
    $choices=Join-Path $env:LOCALAPPDATA 'StudyAssistantPrototype/Desktop/study-browsers.json'
    if(Test-Path -LiteralPath $choices){try{$enabled=Get-Content -LiteralPath $choices -Raw | ConvertFrom-Json}catch{}}
    Show-StudySetupWizard $InstallDirectory {param($folder,$ff,$cr) Install-StudyApplication $folder $true $ff $cr} {
        param($folder,$desktop,$menu,$remove,$launch)
        $dest=Resolve-StudyDestination $folder
        Set-StudyShortcuts $dest $desktop $menu $remove
        if($launch){Start-Process -FilePath (Join-Path $dest 'study-assistant.exe') -WorkingDirectory $dest}
    } -EnabledBrowsers $enabled
}else{
    Install-StudyApplication $InstallDirectory
    Set-StudyShortcuts (Resolve-StudyDestination $InstallDirectory) $true $true $true
}
