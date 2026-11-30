# Invoked only after the user confirms the local scan.
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$found = @{}
function Add-Program([string]$name, [string]$path) {
    if ("$name $path" -match '(?i)visual c\+\+|redistributable|\bdrivers?\b|driverstore|windowscalculator|windowscamera|\b(calculator|camera|notepad|snipping tool|paint|runtime|firmware)\b|Microsoft\.(VCLibs|UI.Xaml|NET.Native)') {return}
    $path = [Environment]::ExpandEnvironmentVariables($path.Trim('"'))
    if ([IO.Path]::GetExtension($path) -ine '.exe' -or -not [IO.Path]::IsPathRooted($path)) { return }
    if ($path.StartsWith('\\') -or $path.StartsWith($env:WINDIR + '\',[StringComparison]::OrdinalIgnoreCase)) { return }
    $leaf = [IO.Path]::GetFileName($path)
    if ($leaf -match '^(unins|uninstall|update|setup|install|crash|maintenance|study-assistant|pythonw?|node|pwsh|wscript|cscript)' -or $name -match '(?i)uninstall') { return }
    if (-not [IO.File]::Exists($path)) { return }
    if (-not $found.ContainsKey($path)) { $found[$path] = [pscustomobject]@{name=$name;path=$path} }
}
$shell = New-Object -ComObject WScript.Shell
foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))) {
    Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.lnk' | ForEach-Object {
        $link = $shell.CreateShortcut($_.FullName)
        if ([IO.Path]::GetFileName($link.TargetPath) -ieq 'Update.exe' -and $link.Arguments -match '--processStart\s+"?((?:Discord(?:PTB|Canary)?|Claude|ChatGPT)\.exe)"?') {
            $appName = $Matches[1]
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
ConvertTo-Json -InputObject @($found.Values | Sort-Object name) -Depth 3 -Compress


