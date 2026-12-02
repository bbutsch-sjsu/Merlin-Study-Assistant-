$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$directory = Join-Path ([IO.Path]::GetTempPath()) ('StudyAssistant-Firefox-' + [Guid]::NewGuid().ToString('N'))
$installer = Join-Path $directory 'Firefox Setup.exe'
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

    $problem = 'Firefox setup was canceled or could not finish. Try again to complete the installer.'
    $setup = Start-Process -FilePath $installer -WindowStyle Normal -PassThru
    try {
        # Wait for the installer itself. Firefox may open when setup finishes.
        $setup.WaitForExit()
        if ($setup.ExitCode -ne 0) { throw $problem }
    } finally {
        $setup.Dispose()
    }
} catch {
    [Console]::Error.WriteLine($problem)
    exit 1
} finally {
    Remove-Item -LiteralPath $directory -Recurse -Force -ErrorAction SilentlyContinue
}
