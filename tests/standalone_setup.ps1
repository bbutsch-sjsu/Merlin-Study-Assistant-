param([Parameter(Mandatory)][string]$Exe,[Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference='Stop'
$file=Get-Item -LiteralPath $Exe
$assembly=[Reflection.Assembly]::Load([IO.File]::ReadAllBytes($file.FullName))
$stream=$assembly.GetManifestResourceStream('WizardPackage')
$sha=[Security.Cryptography.SHA256]::Create()
try {
    $hash=[BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','')
    if($hash -ne (Get-FileHash -LiteralPath $Archive).Hash){throw 'Embedded payload differs from the tested ZIP'}
} finally {$stream.Dispose();$sha.Dispose()}
$proc=Start-Process -FilePath $file.FullName -PassThru
$deadline=[DateTime]::UtcNow.AddSeconds(45)
$child=$null
try {
    do {
        if($proc.HasExited){throw 'Setup exited before displaying its welcome page'}
        $candidate=Get-CimInstance Win32_Process -Filter "ParentProcessId=$($proc.Id) AND Name='powershell.exe'" | Select-Object -First 1
        if($candidate){$child=Get-Process -Id $candidate.ProcessId -ErrorAction SilentlyContinue}
        if($child -and $child.MainWindowTitle -eq 'Academic Enhancement Wizard Setup'){break}
        Start-Sleep -Milliseconds 150
    } while([DateTime]::UtcNow -lt $deadline)
    if(!$child -or !$child.CloseMainWindow()){throw 'No standalone Setup window could be closed'}
    if(!$proc.WaitForExit(15000) -or $proc.ExitCode -ne 0){throw 'Cancel did not exit cleanly'}
    Write-Output 'PASS standalone payload, welcome window and cancellation'
} finally {
    if($child -and !$child.HasExited){$child.Kill()}
    if(!$proc.HasExited){$proc.Kill()}
}
