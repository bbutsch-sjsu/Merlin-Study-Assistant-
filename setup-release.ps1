# Run from the extracted release folder, which must stay in place.
$ErrorActionPreference = 'Stop'
$release = $PSScriptRoot
$hostExe = (Get-Item -LiteralPath (Join-Path $release 'study-browser-link.exe')).FullName
$utf8 = [System.Text.UTF8Encoding]::new($false)
foreach ($family in 'gecko','chromium') {
        $manifest = @{name='study_assistant.policy';description='Local study session filters';path=$hostExe;type='stdio'}
        if ($family -eq 'gecko') {
            $manifest.allowed_extensions = @('study-filters@study-assistant.local')
            $keys = @('Mozilla')
        } else {
            $manifest.allowed_origins = @('chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/')
            $keys = @('Google/Chrome','Microsoft/Edge','BraveSoftware/Brave-Browser')
        }
        $manifestPath = Join-Path $release "$family-host.json"
        [IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json), $utf8)
        foreach ($vendor in $keys) {
            $key = "HKCU:/Software/$vendor/NativeMessagingHosts/study_assistant.policy"
            New-Item -Path $key -Force | Out-Null
            Set-Item -LiteralPath $key -Value $manifestPath
        }
    }
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Study Assistant - Rust Prototype.lnk'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
    $shortcut.TargetPath = (Resolve-Path "$release/study-assistant.exe").Path
    $shortcut.Arguments = ''
    $shortcut.WorkingDirectory = $release
    $shortcut.IconLocation = (Resolve-Path "$release/study-assistant.ico").Path + ',0'
    $shortcut.Description = 'Study Assistant desktop timer and study browser'
    $shortcut.Save()
