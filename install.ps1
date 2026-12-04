param([switch]$PackageOnly)

$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $toolsDir = Join-Path $env:LOCALAPPDATA 'StudyAssistantBuild'
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:CARGO_HOME = Join-Path $toolsDir 'cargo'
        $env:RUSTUP_HOME = Join-Path $toolsDir 'rustup'
        $env:Path = "$env:CARGO_HOME\bin;$env:Path"
    }
    if (Test-Path "$toolsDir\ucrt64\bin\as.exe") {
        $env:Path = "$toolsDir\ucrt64\bin;$env:ProgramFiles\Git\ucrt64\bin;$env:Path"
    }
    cargo build --release --locked --bin study-assistant --bin study-browser-link
    if ($LASTEXITCODE) { throw 'Rust desktop build failed' }
    $inputs = @('target/release/study-assistant.exe','target/release/study-browser-link.exe') + @(Get-ChildItem browser -File | Sort-Object Name | ForEach-Object FullName)
    $hashes = ($inputs | ForEach-Object { (Get-FileHash -LiteralPath $_).Hash }) -join ''
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $releaseHash = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::ASCII.GetBytes($hashes))).Replace('-','').Substring(0,12)
    } finally { $sha.Dispose() }
    $release = Join-Path 'dist' "focus-$releaseHash"
    New-Item -ItemType Directory -Path $release -Force | Out-Null
    function Install-File($source, $destination) {
        if ((Test-Path -LiteralPath $destination) -and
            (Get-FileHash -LiteralPath $source).Hash -eq (Get-FileHash -LiteralPath $destination).Hash) { return }
        Copy-Item -LiteralPath $source -Destination $destination -Force
    }
    $loader = Get-ChildItem target\release\build -Recurse -Filter WebView2Loader.dll |
        Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1
    if (-not $loader) { throw 'WebView2 x64 loader is missing from the build' }
    Install-File $loader.FullName "$release/WebView2Loader.dll"
    Install-File 'target/release/study-assistant.exe' "$release/study-assistant.exe"
    Install-File 'desktop/study-assistant.ico' "$release/study-assistant.ico"
    Install-File 'target/release/study-browser-link.exe' "$release/study-browser-link.exe"
    foreach ($family in 'gecko','chromium') {
        $out = New-Item -ItemType Directory -Force -Path "$release/browser/$family"
        Copy-Item -LiteralPath "browser/$family.json" -Destination "$out/manifest.json" -Force
        foreach ($asset in 'background.js','site-policy.js','content.js','study.css','blocked.html','blocked.js','blocked-wizard.png','debloat-rules.js','LICENSE') {
            Copy-Item -LiteralPath "browser/$asset" -Destination $out -Force
        }
        foreach ($asset in 'study-layout.css','study-assistant-logo.png') {
            Copy-Item -LiteralPath "desktop/$asset" -Destination $out -Force
        }
    }
    if (Test-Path -LiteralPath 'browser/study-filters.xpi' -PathType Leaf) {
        Install-File 'browser/study-filters.xpi' "$release/browser/study-filters.xpi"
    }
    Copy-Item -LiteralPath 'setup-release.ps1' -Destination "$release/setup-release.ps1" -Force
    $catalog = New-Item -ItemType Directory -Force -Path "$release/catalog"
    Copy-Item -LiteralPath 'catalog/web/sources/hagezi-social.txt','catalog/web/sources/LICENSE-HaGeZi.txt' -Destination $catalog -Force
    if ($PackageOnly) {
        $files = 'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','setup-release.ps1','browser','catalog'
        $paths = $files | ForEach-Object { Join-Path $release $_ }
        Compress-Archive -LiteralPath $paths -DestinationPath 'dist/Study-Assistant-Windows-x64.zip' -Force
        return
    }
    & "$release/setup-release.ps1"
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Study Assistant - Rust Prototype.lnk'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
    # Windows keeps a separate copy of a shortcut when the user pins it.
    $pinPath = Join-Path $env:APPDATA 'Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar/Study Assistant - Rust Prototype.lnk'
    if (Test-Path -LiteralPath $pinPath) {
        $pin = (New-Object -ComObject WScript.Shell).CreateShortcut($pinPath)
        $dist = (Resolve-Path 'dist').Path + '\'
        if ($pin.TargetPath.StartsWith($dist, [StringComparison]::OrdinalIgnoreCase) -and
            [IO.Path]::GetFileName($pin.TargetPath) -ieq 'study-assistant.exe') {
            $pin.TargetPath = $shortcut.TargetPath
            $pin.WorkingDirectory = $shortcut.WorkingDirectory
            $pin.IconLocation = $shortcut.IconLocation
            $pin.Save()
        }
    }
} finally {
    Pop-Location
}
