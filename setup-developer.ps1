# Developer builds never call the installer or use its registration or data directory.
param([Parameter(Mandatory)][string]$Stage)
$ErrorActionPreference = 'Stop'
$runtime = Join-Path $PSScriptRoot 'dist/developer'
# Keep the open developer window running while staging the next launch.
$locked=@(Get-Process -Name 'study-assistant','study-browser-link' -ErrorAction SilentlyContinue | ForEach-Object {if($_.Path){[IO.Path]::GetDirectoryName($_.Path)}})
if($runtime -in $locked){$runtime=Join-Path $runtime 'next'}
if($runtime -in $locked){throw 'Close the older developer window before refreshing both runtime folders.'}
$installed = (Get-ItemProperty -LiteralPath 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant' -ErrorAction SilentlyContinue).InstallLocation
if ($installed -and [IO.Path]::GetFullPath($installed) -eq [IO.Path]::GetFullPath($runtime)) { throw 'The developer directory is registered as an installed app.' }
[IO.Directory]::CreateDirectory($runtime) | Out-Null
foreach ($name in 'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','version.txt','catalog','browser') {
    Copy-Item -LiteralPath (Join-Path $Stage $name) -Destination $runtime -Recurse -Force
}
# Use unpacked dev assets so the store-signed release add-on remains unchanged.
$xpi=Join-Path $runtime 'browser/study-filters.xpi'
if(Test-Path -LiteralPath $xpi){Remove-Item -LiteralPath $xpi}
$utf8=[Text.UTF8Encoding]::new($false)
foreach ($browser in 'gecko','chromium') {
    $background=Join-Path $runtime "browser/$browser/background.js"
    $js=[IO.File]::ReadAllText($background)
    if(!$js.Contains('"study_assistant.policy"')){throw 'Expected native messaging host not found in extension'}
    [IO.File]::WriteAllText($background,$js.Replace('"study_assistant.policy"','"study_assistant.developer"'),$utf8)
    $manifest=@{name='study_assistant.developer';description='Wizard developer build';path=(Join-Path $runtime 'study-browser-link.exe');type='stdio'}
    if($browser -eq 'gecko'){$vendor='Mozilla';$manifest.allowed_extensions=@('study-filters@study-assistant.local')}
    else{$vendor='Chromium';$manifest.allowed_origins=@('chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/')}
    $file=Join-Path $runtime "$browser-developer-host.json"
    [IO.File]::WriteAllText($file,($manifest|ConvertTo-Json),$utf8)
    $key="HKCU:/Software/$vendor/NativeMessagingHosts/study_assistant.developer"
    New-Item -Path $key -Force | Out-Null
    Set-Item -LiteralPath $key -Value $file
}
$shell=New-Object -ComObject WScript.Shell
$desktop=Join-Path ([Environment]::GetFolderPath('Desktop')) 'Academic Enhancement Wizard (Dev).lnk'
$pin=Join-Path $env:APPDATA 'Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar/Study Assistant - Rust Prototype.lnk'
foreach($link in @($desktop,$pin)){
    if($link -eq $pin -and !(Test-Path -LiteralPath $pin)){continue}
    $shortcut=$shell.CreateShortcut($link)
    $shortcut.TargetPath=Join-Path $runtime 'study-assistant.exe'
    $shortcut.WorkingDirectory=$runtime
    $shortcut.IconLocation=(Join-Path $runtime 'study-assistant.ico')+',0'
    $shortcut.Arguments=''
    $shortcut.Description='Academic Enhancement Wizard development build'
    $shortcut.Save()
}
Write-Output "Developer launcher ready at $desktop"
