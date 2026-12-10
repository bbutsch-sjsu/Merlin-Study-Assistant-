param([switch]$PackageOnly)

$ErrorActionPreference = 'Stop'
$release = $null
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
    $distRoot = (New-Item -ItemType Directory -Path 'dist' -Force).FullName
    $stageName = 'package-' + [guid]::NewGuid().ToString('N')
    $release = (New-Item -ItemType Directory -Path (Join-Path $distRoot $stageName)).FullName
    $loader = Get-ChildItem target\release\build -Recurse -Filter WebView2Loader.dll |
        Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1
    if (-not $loader) { throw 'WebView2 x64 loader is missing from the build' }
    Copy-Item -LiteralPath $loader.FullName -Destination $release
    Copy-Item -LiteralPath 'target/release/study-assistant.exe','desktop/study-assistant.ico','target/release/study-browser-link.exe' -Destination $release
    $out = New-Item -ItemType Directory -Path "$release/browser/gecko" -Force
    Copy-Item -LiteralPath 'browser/gecko.json' -Destination "$out/manifest.json"
    foreach ($asset in 'background.js','site-policy.js','content.js','study.css','blocked.html','blocked.js','blocked-wizard.png','debloat-rules.js','LICENSE') {
        Copy-Item -LiteralPath "browser/$asset" -Destination $out
    }
    Copy-Item -LiteralPath 'desktop/study-layout.css','desktop/study-assistant-logo.png' -Destination $out
    if (Test-Path -LiteralPath 'browser/study-filters.xpi' -PathType Leaf) {
        Copy-Item -LiteralPath 'browser/study-filters.xpi' -Destination "$release/browser"
    }
    Copy-Item -LiteralPath 'Install Academic Enhancement Wizard.cmd','setup-release.ps1','windows-package.ps1','uninstall.ps1' -Destination $release
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Set-Content -LiteralPath "$release/version.txt" -Value $version -Encoding ascii
    $catalog = New-Item -ItemType Directory -Force -Path "$release/catalog"
    Copy-Item -LiteralPath 'catalog/web/sources/hagezi-social.txt','catalog/web/sources/LICENSE-HaGeZi.txt' -Destination $catalog -Force
    Copy-Item -LiteralPath 'catalog/apps/LICENSE-Scoop.txt','catalog/apps/LICENSE-Ludusavi.txt','catalog/apps/LICENSE-WinGet.txt' -Destination $catalog -Force
    if ($PackageOnly) {
        $files = 'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','Install Academic Enhancement Wizard.cmd','setup-release.ps1','windows-package.ps1','uninstall.ps1','version.txt','browser','catalog'
        $paths = $files | ForEach-Object { Join-Path $release $_ }
        Compress-Archive -LiteralPath $paths -DestinationPath 'dist/Study-Assistant-Windows-x64.zip' -Force
        return
    }
    & "$release/setup-release.ps1"
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Academic Enhancement Wizard.lnk'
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
    if ($release -and [IO.Path]::GetDirectoryName($release) -eq $distRoot -and
        [IO.Path]::GetFileName($release) -eq $stageName -and $stageName -match '^package-[a-f0-9]{32}$') {
        Remove-Item -LiteralPath $release -Recurse -Force
    }
    Pop-Location
}
