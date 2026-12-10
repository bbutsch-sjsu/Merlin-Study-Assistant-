# Return local executable paths with Windows display and identity metadata.
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$localRoots = @{}
foreach ($drive in [IO.DriveInfo]::GetDrives()) {
    if ($drive.DriveType -in 'Fixed','Removable','Ram') { $localRoots[$drive.Name] = $true }
}
function Test-LocalPath([string]$path) {
    $path -match '^[A-Za-z]:[\\/]' -and $localRoots.ContainsKey([IO.Path]::GetPathRoot($path))
}
$found = @{}
function Add-Program([string]$name, [string]$path, [string]$source, [string]$publisher, [string]$identity) {
    if ([string]::IsNullOrWhiteSpace($path)) { return }
    $path = [Environment]::ExpandEnvironmentVariables($path.Trim().Trim('"'))
    $leaf = [IO.Path]::GetFileName($path)
    if ($leaf -notlike '*.exe' -or -not (Test-LocalPath $path)) { return }
    if ($path.StartsWith($env:WINDIR + '\',[StringComparison]::OrdinalIgnoreCase)) { return }
    if ("$name $leaf" -match '(?i)visual c\+\+|redistributable|\bdrivers?\b|windowscalculator|windowscamera|\b(calculator|camera|notepad|snipping tool|paint|runtime|firmware)\b|Microsoft\.(VCLibs|UI.Xaml|NET.Native)' -or
        $path -match '(?i)\\DriverStore\\') { return }
    if ($leaf -match '^(?:unins\d*|uninstall(?:er)?|update(?:r)?|setup|install(?:er)?|crashpad_handler|maintenance(?:service)?|study-assistant|study-browser-link|pythonw?(?:\d+(?:\.\d+)*)?|node|pwsh|wscript|cscript)\.exe$' -or $name -match '(?i)uninstall') { return }
    if (-not [IO.File]::Exists($path)) { return }
    if (-not $found.ContainsKey($path)) {
        $found[$path] = @{
            path = $path; name = $name; source = $source
            installedName = ''; publisher = ''; productCode = ''; packageFamily = ''
        }
    }
    $record = $found[$path]
    if ($source -eq 'installed') {
        $record.installedName = $name
        $record.publisher = $publisher
        $record.productCode = $identity
        if ($record.source -eq 'appPath') {
            $record.name = $name
            $record.source = $source
        }
    }
    if ($source -eq 'package' -or $source -eq 'game') {
        $record.name = $name
        $record.source = $source
        if ($source -eq 'package') { $record.packageFamily = $identity }
    }
}
$shell = New-Object -ComObject WScript.Shell
$menus = @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))
$surfaces = @([Environment]::GetFolderPath('DesktopDirectory'), [Environment]::GetFolderPath('CommonDesktopDirectory'), (Join-Path $env:APPDATA 'Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar'))
foreach ($dir in ($menus + $surfaces)) {
    if (-not (Test-LocalPath $dir)) { continue }
    Get-ChildItem -LiteralPath $dir -Recurse:($dir -in $menus) -File -Filter '*.lnk' | ForEach-Object {
        $link = $shell.CreateShortcut($_.FullName)
        if (-not (Test-LocalPath $link.TargetPath)) { return }
        if ([IO.Path]::GetFileName($link.TargetPath) -ieq 'Update.exe' -and $link.Arguments -match '--processStart\s+"?([A-Z0-9._-]+\.exe)"?(?:\s|$)') {
            $appName = $Matches[1]

            $dir = Split-Path -Parent $link.TargetPath
            $version = Get-ChildItem -LiteralPath $dir -Directory -Filter 'app-*' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            if ($version) { Add-Program $_.BaseName (Join-Path $version.FullName $appName) 'shortcut' }
        } else { Add-Program $_.BaseName $link.TargetPath 'shortcut' }
    }
}
foreach ($registry in @('HKCU:\Software','HKLM:\Software','HKLM:\Software\WOW6432Node')) {
    Get-ChildItem "$registry\Microsoft\Windows\CurrentVersion\App Paths" | ForEach-Object {
        Add-Program ([IO.Path]::GetFileNameWithoutExtension($_.PSChildName)) ([string]$_.GetValue('')) 'appPath'
    }
    Get-ItemProperty "$registry\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object {$_.DisplayName -and $_.DisplayIcon -and -not $_.SystemComponent} | ForEach-Object {
        Add-Program $_.DisplayName ($_.DisplayIcon -replace ',\s*-?\d+$','') 'installed' $_.Publisher $_.PSChildName
    }
}
$packaged = @{}
Get-StartApps | Where-Object { $_.AppID -like '*!*' } | ForEach-Object { $packaged[$_.AppID] = $_.Name }
Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.NonRemovable -and $_.InstallLocation } | ForEach-Object {
    $pkg = $_
    $manifest = Get-AppxPackageManifest -Package $pkg.PackageFullName
    foreach ($app in $manifest.Package.Applications.Application) {
        $id = $pkg.PackageFamilyName + '!' + $app.Id
        if ($packaged.ContainsKey($id) -and $app.Executable) {
            Add-Program $packaged[$id] (Join-Path $pkg.InstallLocation $app.Executable) 'package' '' $pkg.PackageFamilyName
        }
    }
}
# Epic's launcher shortcut is independent of the executable that owns the game window.
$epic = Join-Path $env:ProgramData 'Epic/EpicGamesLauncher/Data/Manifests'
if (Test-LocalPath $epic) {
    Get-ChildItem -LiteralPath $epic -File -Filter '*.item' | ForEach-Object {
        try {
            $entry = Get-Content -Raw -LiteralPath $_.FullName -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            if ($entry.bIsIncompleteInstall -or !(Test-LocalPath $entry.InstallLocation) -or !$entry.LaunchExecutable -or [IO.Path]::IsPathRooted($entry.LaunchExecutable)) { return }
            $root = [IO.Path]::GetFullPath($entry.InstallLocation).TrimEnd('\') + '\'
            $file = [IO.Path]::GetFullPath((Join-Path $root $entry.LaunchExecutable))
            if ($file.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { Add-Program $entry.DisplayName $file 'game' }
        } catch { return }
    }
}
foreach ($record in $found.Values) {
    $version = [Diagnostics.FileVersionInfo]::GetVersionInfo($record.path)
    $record.description = [string]$version.FileDescription
    $record.productName = [string]$version.ProductName
    if (-not $record.publisher) { $record.publisher = [string]$version.CompanyName }
}
ConvertTo-Json -InputObject @($found.Values | Sort-Object { $_.path }) -Compress


