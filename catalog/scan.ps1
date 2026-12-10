# Only known executable names leave this helper, via the desktop app's local pipe.
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$catalog = $env:STUDY_APP_CATALOG
if (-not $catalog) { $catalog = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'products.txt') -Raw }
$known = @{}
foreach ($row in $catalog.Split([char]10)) {
    $aliases = ($row.Trim() -split '\|')[2]
    foreach ($exe in ($aliases -split ',')) { if ($exe) { $known[$exe] = $true } }
}
$localRoots = @{}
foreach ($drive in [IO.DriveInfo]::GetDrives()) {
    if ($drive.DriveType -in 'Fixed','Removable','Ram') { $localRoots[$drive.Name] = $true }
}
function Test-LocalPath([string]$path) {
    $path -match '^[A-Za-z]:[\\/]' -and $localRoots.ContainsKey([IO.Path]::GetPathRoot($path))
}
$found = @{}
function Add-Program([string]$name, [string]$path) {
    if ([string]::IsNullOrWhiteSpace($path)) { return }
    $path = [Environment]::ExpandEnvironmentVariables($path.Trim().Trim('"'))
    $leaf = [IO.Path]::GetFileName($path)
    if (-not $known.ContainsKey($leaf) -or -not (Test-LocalPath $path)) { return }
    if ($path.StartsWith($env:WINDIR + '\',[StringComparison]::OrdinalIgnoreCase)) { return }
    if ("$name $leaf" -match '(?i)visual c\+\+|redistributable|\bdrivers?\b|windowscalculator|windowscamera|\b(calculator|camera|notepad|snipping tool|paint|runtime|firmware)\b|Microsoft\.(VCLibs|UI.Xaml|NET.Native)' -or
        $path -match '(?i)\\DriverStore\\') { return }
    if ($leaf -match '^(unins|uninstall|update|setup|install|crash|maintenance|study-assistant|pythonw?|node|pwsh|wscript|cscript)' -or $name -match '(?i)uninstall') { return }
    if (-not [IO.File]::Exists($path)) { return }
    $found[$leaf] = $true
}
$shell = New-Object -ComObject WScript.Shell
foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))) {
    if (-not (Test-LocalPath $dir)) { continue }
    Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.lnk' | ForEach-Object {
        $link = $shell.CreateShortcut($_.FullName)
        if (-not (Test-LocalPath $link.TargetPath)) { return }
        if ([IO.Path]::GetFileName($link.TargetPath) -ieq 'Update.exe' -and $link.Arguments -match '--processStart\s+"?([A-Z0-9._-]+\.exe)"?(?:\s|$)') {
            $appName = $Matches[1]
            if (-not $known.ContainsKey($appName)) { return }
            $dir = Split-Path -Parent $link.TargetPath
            $version = Get-ChildItem -LiteralPath $dir -Directory -Filter 'app-*' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            if ($version) { Add-Program $_.BaseName (Join-Path $version.FullName $appName) }
        } else { Add-Program $_.BaseName $link.TargetPath }
    }
}
foreach ($registry in @('HKCU:\Software','HKLM:\Software','HKLM:\Software\WOW6432Node')) {
    Get-ChildItem "$registry\Microsoft\Windows\CurrentVersion\App Paths" | ForEach-Object {
        Add-Program ([IO.Path]::GetFileNameWithoutExtension($_.PSChildName)) ([string]$_.GetValue(''))
    }
    Get-ItemProperty "$registry\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object {$_.DisplayName -and $_.DisplayIcon -and -not $_.SystemComponent} | ForEach-Object {
        Add-Program $_.DisplayName ($_.DisplayIcon -replace ',\s*-?\d+$','')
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
            Add-Program $packaged[$id] (Join-Path $pkg.InstallLocation $app.Executable)
        }
    }
}
ConvertTo-Json -InputObject @($found.Keys | Sort-Object) -Compress


