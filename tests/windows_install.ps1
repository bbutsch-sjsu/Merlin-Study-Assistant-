# Run in a new PowerShell process. Exercise the archive without touching real app registrations.
param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$fixture = Join-Path $temp ('study-install-test-' + [guid]::NewGuid().ToString('N'))
$hive = 'HKCU:\Software\StudyAssistantTest-' + [guid]::NewGuid().ToString('N')
$realHive = (New-Item -Path $hive).Name
try {
    New-Item -ItemType Directory -Path $fixture | Out-Null
    Expand-Archive -LiteralPath $Archive -DestinationPath "$fixture/source"
    $probe = New-Item -ItemType Directory -Path "$fixture/Launcher with spaces"
    $launcher = Join-Path $probe.FullName 'Academic Enhancement Wizard Setup.exe'
    Copy-Item -LiteralPath "$fixture/source/Academic Enhancement Wizard Setup.exe" -Destination $launcher
    $checkConsole = @'
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class ConsoleProbe { [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow(); }'
if ([ConsoleProbe]::GetConsoleWindow() -ne [IntPtr]::Zero) { throw 'The setup script was attached to a console' }
'@
    Set-Content -LiteralPath (Join-Path $probe.FullName 'setup-release.ps1') -Value @(
        'param([switch]$Wizard)'
        $checkConsole
        'if ($Wizard) { Set-Content -LiteralPath "$PSScriptRoot/setup.ok" -Value "yes" }'
    )
    Set-Content -LiteralPath (Join-Path $probe.FullName 'uninstall.ps1') -Value @(
        'param([switch]$ShowErrors,[int]$LauncherPid)'
        $checkConsole
        'if ($ShowErrors -and $LauncherPid -gt 0) { Set-Content -LiteralPath "$PSScriptRoot/uninstall.ok" -Value "yes" }'
    )
    foreach ($mode in 'setup','uninstall') {
        if ($mode -eq 'setup') { $child = Start-Process -FilePath $launcher -PassThru }
        else { $child = Start-Process -FilePath $launcher -ArgumentList '--uninstall' -PassThru }
        if (!$child.WaitForExit(8000) -or $child.ExitCode -ne 0) { throw "GUI launcher failed for $mode" }
        $marker = Join-Path $probe.FullName "$mode.ok"
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        while (!(Test-Path -LiteralPath $marker) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 100 }
        if (!(Test-Path -LiteralPath $marker)) { throw "$mode did not reach the expected script without a console" }
    }
    Write-Output 'PASS setup and uninstall launch without an attached console'
    $env:LOCALAPPDATA = "$fixture/account"
    New-Item -ItemType Directory -Path "$fixture/desktop" | Out-Null
    # Override only desktop discovery inside the fixture copy.
    Add-Content -LiteralPath "$fixture/source/windows-package.ps1" -Value ([Environment]::NewLine + 'function Get-StudyDesktopDirectory { Join-Path $env:LOCALAPPDATA "../desktop" }')
    Add-Content -LiteralPath "$fixture/source/windows-package.ps1" -Value ([Environment]::NewLine + 'function Get-StudyUninstallChoice([bool]$HasProfile) { $env:STUDY_FIXTURE_CHOICE }')
    Add-Content -LiteralPath "$fixture/source/windows-package.ps1" -Value ([Environment]::NewLine + 'function Get-StudyStartDirectory { Join-Path $env:LOCALAPPDATA "../start" }')
    Remove-PSDrive -Name HKCU -Force
    New-PSDrive -Name HKCU -PSProvider Registry -Root $realHive | Out-Null
    $reg = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant'
    $chromiumKey = 'HKCU:/Software/Chromium/NativeMessagingHosts/study_assistant.policy'
    $hostKey = 'HKCU:/Software/Mozilla/NativeMessagingHosts/study_assistant.policy'
    $profile = "$env:LOCALAPPDATA/StudyAssistantPrototype/Desktop/Profiles/Firefox"
    New-Item -ItemType Directory -Path $profile -Force | Out-Null
    Set-Content -LiteralPath "$profile/keep.txt" -Value 'keep'
    $oldKey = 'HKCU:/Software/Microsoft/Edge/NativeMessagingHosts/study_assistant.policy'
    New-Item -Path $oldKey -Force | Out-Null
    $oldManifest = Join-Path $fixture 'chromium-host.json'
    @{name='study_assistant.policy';path=(Join-Path $fixture 'study-browser-link.exe');allowed_origins=@('chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/')} | ConvertTo-Json | Set-Content -LiteralPath $oldManifest
    Set-Item -LiteralPath $oldKey -Value $oldManifest
    $personal = "$env:LOCALAPPDATA/OtherFirefoxProfile"
    New-Item -ItemType Directory -Path $personal | Out-Null
    Set-Content -LiteralPath "$personal/keep.txt" -Value 'keep'
    $tabs = "$env:LOCALAPPDATA/StudyAssistantPrototype/Desktop/study-tabs-firefox.json"
    Set-Content -LiteralPath $tabs -Value '[]'
    foreach ($pass in 1,2) {
        $settings=Join-Path ([IO.Path]::GetDirectoryName($tabs)) 'settings.json'
        Set-Content -LiteralPath $settings -Value '{"minutes":42}'
        $custom=Join-Path $fixture 'Custom Apps/Wizard'
        if($pass -eq 1){
            # Drive the real first-install pages without authorizing either browser.
            Add-Type -AssemblyName System.Windows.Forms
            $driver=New-Object Windows.Forms.Timer
            $driver.Interval=170
            $driver.Add_Tick({
                $form=[Windows.Forms.Application]::OpenForms | Select-Object -First 1
                if(!$form){return}
                $panel=$form.Controls | Where-Object {$_ -is [Windows.Forms.Panel]}
                $button=$panel.Controls | Where-Object {$_.Visible -and $_.Enabled -and $_.Text -in 'Next >','Install','Finish'} | Select-Object -First 1
                if($button){$button.PerformClick()}
            })
            $driver.Start()
            try {& "$fixture/source/setup-release.ps1" -Wizard} finally {$driver.Stop();$driver.Dispose()}
            $choices=Join-Path $env:LOCALAPPDATA 'StudyAssistantPrototype/Desktop/study-browsers.json'
            if((Get-Content -LiteralPath $choices -Raw).Trim() -ne '[]'){throw 'Fresh setup unexpectedly enabled a browser'}
            $previous=(Get-ItemProperty -LiteralPath $reg).InstallLocation
            # Finish launches the installed app. Close only this fixture's copy
            # before exercising upgrade and relocation, which replace its files.
            $expectedExe=Join-Path $previous 'study-assistant.exe'
            if([IO.Path]::GetFullPath($previous) -ne [IO.Path]::GetFullPath((Join-Path $fixture 'account/Programs/Study Assistant'))){throw 'Unexpected launch destination'}
            $until=[DateTime]::UtcNow.AddSeconds(15)
            do {
                $launched=Get-Process -Name study-assistant -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $expectedExe} | Select-Object -First 1
                if($launched -and $launched.MainWindowHandle -ne 0){break}
                Start-Sleep -Milliseconds 150
            } while([DateTime]::UtcNow -lt $until)
            if(!$launched){throw 'Finish did not launch the installed Wizard'}
            # Headless CI does not reliably deliver a window-manager close message.
            # Shut down the process started by this fixture before relocating its files.
            if(!$launched.CloseMainWindow() -or !$launched.WaitForExit(3000)){
                if(!$launched.HasExited){$launched.Kill();$launched.WaitForExit()}
            }
            $fixtureHelper=Join-Path $previous 'study-browser-link.exe'
            Get-Process -Name study-browser-link -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $fixtureHelper} | ForEach-Object {
                if(!$_.WaitForExit(3000)){$_.Kill();$_.WaitForExit()}
            }
            $legacyRemove = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $previous 'Uninstall Academic Enhancement Wizard.lnk'))
            $legacyRemove.TargetPath = Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
            $legacyRemove.Arguments = '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "{0}" -ShowErrors' -f (Join-Path $previous 'uninstall.ps1')
            $legacyRemove.Save()
            & "$fixture/source/setup-release.ps1" -InstallDirectory $previous
            $upgradedRemove = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $previous 'Uninstall Academic Enhancement Wizard.lnk'))
            if ($upgradedRemove.Arguments -ne '--uninstall') { throw 'Legacy PowerShell uninstall shortcut was not upgraded' }
            Set-Content -LiteralPath "$previous/preserve.txt" -Value 'user file'
        }
        & "$fixture/source/setup-release.ps1" -InstallDirectory $custom
        if($pass -eq 1 -and ((Test-Path "$previous/study-assistant.exe") -or !(Test-Path "$previous/preserve.txt"))){throw 'Relocation did not preserve unrelated files or clean the old executable'}
        if (Test-Path -LiteralPath $oldKey) { throw 'Legacy Edge registration still present' }
        $entry = Get-ItemProperty -LiteralPath $reg
        $installed = $entry.InstallLocation
        if ($installed -ne $custom -or !(Test-Path "$fixture/start/Academic Enhancement Wizard.lnk") -or !(Test-Path "$installed/Uninstall Academic Enhancement Wizard.lnk")) { throw 'Missing custom install or shortcuts' }
        if ($entry.DisplayName -ne 'Academic Enhancement Wizard' -or !$entry.DisplayVersion -or $entry.UninstallString -ne ('"{0}" --uninstall' -f (Join-Path $installed 'Academic Enhancement Wizard Setup.exe'))) { throw 'Missing Windows uninstall entry' }
        $removeLink = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $installed 'Uninstall Academic Enhancement Wizard.lnk'))
        if ($removeLink.TargetPath -ne (Join-Path $installed 'Academic Enhancement Wizard Setup.exe') -or $removeLink.Arguments -ne '--uninstall') { throw 'Wrong uninstall shortcut target' }
        if (!(Test-Path -LiteralPath (Get-Item -LiteralPath $hostKey).GetValue(''))) { throw 'Missing Firefox manifest' }
        $registration = Get-Content -Raw -LiteralPath ((Get-Item -LiteralPath $chromiumKey).GetValue('')) | ConvertFrom-Json
        if ($registration.path -ne (Join-Path $installed 'study-browser-link.exe') -or $registration.allowed_origins -notcontains 'chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/' -or !(Test-Path "$installed/browser/chromium/manifest.json")) { throw 'Missing Chromium study extension or native registration' }
        $link = Get-ChildItem -LiteralPath "$fixture/desktop" -Filter '*.lnk'
        if ((New-Object -ComObject WScript.Shell).CreateShortcut($link.FullName).TargetPath -ne (Join-Path $installed 'study-assistant.exe')) { throw 'Wrong shortcut target' }
        Set-Content -LiteralPath "$installed/unrelated.txt" -Value 'keep'
        $env:STUDY_FIXTURE_CHOICE = 'Cancel'
        & "$installed/uninstall.ps1"
        if (!(Test-Path -LiteralPath $reg) -or !(Test-Path "$profile/keep.txt")) { throw 'Cancel changed the installation' }
        $env:STUDY_FIXTURE_CHOICE = if ($pass -eq 1) { 'Keep' } else { 'Preferences' }
        & "$installed/uninstall.ps1"
        if ((Test-Path -LiteralPath $reg) -or (Test-Path -LiteralPath $chromiumKey) -or (Test-Path -LiteralPath $hostKey) -or (Test-Path -LiteralPath $link.FullName) -or (Test-Path -LiteralPath "$installed/study-assistant.exe")) { throw 'Incomplete uninstall' }
        if (!(Test-Path "$installed/unrelated.txt") -or !(Test-Path "$personal/keep.txt")) { throw 'User data was removed' }
        if (!(Test-Path "$profile/keep.txt") -or !(Test-Path $tabs) -or (Test-Path $settings) -ne ($pass -eq 1) -or (Test-Path "$fixture/start/Academic Enhancement Wizard.lnk")) { throw 'Incorrect profile removal behavior' }
    }
    Write-Output 'PASS Windows release install, uninstall, reinstall and data preservation'
} finally {
    if ($realHive -match '^HKEY_CURRENT_USER\\Software\\StudyAssistantTest-[0-9a-f]{32}$') { Remove-Item -LiteralPath "Registry::$realHive" -Recurse -Force }
    if ([IO.Path]::GetDirectoryName($fixture) -eq $temp.TrimEnd('\') -and [IO.Path]::GetFileName($fixture) -match '^study-install-test-[0-9a-f]{32}$') { Remove-Item -LiteralPath $fixture -Recurse -Force }
}
