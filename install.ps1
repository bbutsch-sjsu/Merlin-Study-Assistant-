param([switch]$PackageOnly, [switch]$Developer)
if ($Developer -and $PackageOnly) { throw "Choose one build type." }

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
    $buildOptions = if ($Developer) { @('--features','developer-runtime') } else { @() }
    cargo build --release --locked --bin study-assistant --bin study-browser-link --bin study-setup @buildOptions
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
    foreach ($asset in 'background.js','site-policy.js','content.js','blocked.html','blocked.js','blocked-wizard.png','debloat-rules.js','LICENSE') {
        Copy-Item -LiteralPath "browser/$asset" -Destination $out
    }
    Copy-Item -LiteralPath 'desktop/study-layout.css','desktop/study-assistant-logo.png' -Destination $out
    $chromium = Join-Path $release 'browser/chromium'
    Copy-Item -LiteralPath $out.FullName -Destination $chromium -Recurse
    Copy-Item -LiteralPath 'browser/chromium.json' -Destination "$chromium/manifest.json" -Force
    if (Test-Path -LiteralPath 'browser/study-filters.xpi' -PathType Leaf) {
        Copy-Item -LiteralPath 'browser/study-filters.xpi' -Destination "$release/browser"
    }
    Copy-Item -LiteralPath 'target/release/study-setup.exe' -Destination (Join-Path $release 'Academic Enhancement Wizard Setup.exe')
    Copy-Item -LiteralPath 'setup-release.ps1','windows-package.ps1','installer-ui.ps1','uninstall.ps1' -Destination $release
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Set-Content -LiteralPath "$release/version.txt" -Value $version -Encoding ascii
    $catalog = New-Item -ItemType Directory -Force -Path "$release/catalog"
    Copy-Item -LiteralPath 'catalog/web/sources/hagezi-social.txt','catalog/web/sources/LICENSE-HaGeZi.txt' -Destination $catalog -Force
    Copy-Item -LiteralPath 'catalog/apps/LICENSE-Scoop.txt','catalog/apps/LICENSE-Ludusavi.txt','catalog/apps/LICENSE-WinGet.txt' -Destination $catalog -Force
    if ($Developer) {
        & (Join-Path $PSScriptRoot 'setup-developer.ps1') -Stage $release
        return
    }
    if ($PackageOnly) {
        $files = 'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','Academic Enhancement Wizard Setup.exe','setup-release.ps1','windows-package.ps1','installer-ui.ps1','uninstall.ps1','version.txt','browser','catalog'
        $paths = $files | ForEach-Object { Join-Path $release $_ }
        Compress-Archive -LiteralPath $paths -DestinationPath 'dist/Study-Assistant-Windows-x64.zip' -Force
        $framework = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319'
        & "$framework/csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /reference:System.IO.Compression.dll /reference:System.IO.Compression.FileSystem.dll /reference:System.Windows.Forms.dll /win32icon:desktop\study-assistant.ico /win32manifest:windows\setup.manifest /resource:dist\Study-Assistant-Windows-x64.zip,WizardPackage /out:dist\Academic-Enhancement-Wizard-Setup.exe windows\StandaloneSetup.cs
        if ($LASTEXITCODE) { throw 'Standalone installer compilation failed' }
        return
    }
    & "$release/setup-release.ps1"

} finally {
    if ($release -and [IO.Path]::GetDirectoryName($release) -eq $distRoot -and
        [IO.Path]::GetFileName($release) -eq $stageName -and $stageName -match '^package-[a-f0-9]{32}$') {
        Remove-Item -LiteralPath $release -Recurse -Force
    }
    Pop-Location
}
