$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$directory = Join-Path ([IO.Path]::GetTempPath()) ('StudyAssistant-Firefox-' + [Guid]::NewGuid().ToString('N'))
$installer = Join-Path $directory 'Firefox Setup.exe'
$config = Join-Path $directory 'study.ini'
$destination = Join-Path $env:LOCALAPPDATA 'Mozilla Firefox'
$download = 'https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=en-US'
$problem = 'Could not prepare the Firefox installer.'

try {
    [IO.Directory]::CreateDirectory($directory) | Out-Null

    $problem = 'Could not download Firefox from Mozilla. Check your connection and try again.'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $download -OutFile $installer -TimeoutSec 300 -MaximumRedirection 8

    $problem = 'Windows could not verify Mozilla as the Firefox installer publisher.'
    $signature = Get-AuthenticodeSignature -LiteralPath $installer
    if ($signature.Status -ne 'Valid' -or
        $signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -cne 'Mozilla Corporation') {
        throw $problem
    }

    # Mozilla's full installer accepts a quoted INI path and runs silently.
    # Keeping the binaries user-writable also lets Firefox apply its own updates.
    [IO.File]::WriteAllLines($config, [string[]]@(
        '[Install]'
        "InstallDirectoryPath=$destination"
        'DesktopShortcut=false'
        'DesktopLauncher=false'
        'StartMenuShortcut=false'
        'PrivateBrowsingShortcut=false'
        'TaskbarShortcut=false'
        'MaintenanceService=false'
        'RegisterDefaultAgent=false'
    ), [Text.Encoding]::Unicode)
    $problem = 'Could not install Firefox for this account. Check available space and try again.'
    $setup = Start-Process -FilePath $installer -ArgumentList ('/S /INI="' + $config + '"') -WindowStyle Hidden -PassThru
    try {
        $setup.WaitForExit()
        if ($setup.ExitCode -ne 0 -or -not [IO.File]::Exists((Join-Path $destination 'firefox.exe'))) { throw $problem }
    } finally {
        $setup.Dispose()
    }
} catch {
    [Console]::Error.WriteLine($problem)
    exit 1
} finally {
    foreach ($file in $installer, $config) {
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
    }
    # Remove only the now-empty directory. An OS scanner may still hold a file.
    try { [IO.Directory]::Delete($directory) } catch [IO.IOException] {}
}
