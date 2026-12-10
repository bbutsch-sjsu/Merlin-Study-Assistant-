param([Parameter(Mandatory)][string]$Package)
$ErrorActionPreference='Stop'
. (Join-Path $Package 'installer-ui.ps1')
Add-Type -AssemblyName System.Windows.Forms
$test=@{step=0;result=@();error=$null}
$timer=New-Object Windows.Forms.Timer
$timer.Interval=180
$timer.Add_Tick({
    $form=[Windows.Forms.Application]::OpenForms | Select-Object -First 1
    if(!$form){return}
    try {
        $buttons=@($form.Controls)+@(($form.Controls | Where-Object {$_ -is [Windows.Forms.Panel]}).Controls)
        $press={param($label) $b=$buttons | Where-Object {$_.Text -eq $label -and $_.Visible -and $_.Enabled} | Select-Object -First 1
          if(!$b){throw "No active button $label at stage $($test.step)"};$b.PerformClick()}
        $step=$test.step;$test.step++
        switch($step){
            0 {& $press 'Next >'}
            1 {& $press '< Back'}
            2 {& $press 'Next >'}
            3 {($form.Controls | Where-Object {$_ -is [Windows.Forms.TextBox]}).Text='C:\Demo\Study Tools'; & $press 'Next >'}
            4 {
                $b=$form.Controls | Where-Object {$_.Text -eq "Chromium study browser"}
                if($b.Checked -or ($form.Controls | Where-Object {$_.Text -eq "Firefox study browser"}).Checked){throw "Unexpected browser preselection"}
                $b.Checked=$true;& $press 'Install'
            }
            5 {($form.Controls | Where-Object {$_.Text -eq 'Add to the Start menu'}).Checked=$false; & $press 'Finish'}
            6 {& $press 'No'}
            7 {($form.Controls | Where-Object {$_ -is [Windows.Forms.CheckBox]}).Checked=$true; & $press 'Yes'}
            default {throw 'Unexpected dialog'}
        }
    } catch {$test.error=$_.Exception.Message; $timer.Stop();$form.Dispose()}
})
$timer.Start()
try{
    Show-StudySetupWizard 'C:\Demo' {param($folder,$ff,$cr) $test.result+=@($folder,$ff,$cr)} {param($folder,$desktop,$menu,$remove,$launch) $test.result+=@($folder,$desktop,$menu,$remove,$launch)}
    if($test.error){throw $test.error}
    if(($test.result -join '|') -ne 'C:\Demo\Study Tools|False|True|C:\Demo\Study Tools|True|False|True|True'){throw "Unexpected selection $($test.result)"}
    if((Get-StudyUninstallChoice $true) -ne 'Cancel'){throw 'No must cancel'}
    if((Get-StudyUninstallChoice $true) -ne 'Preferences'){throw 'Yes must honor the preferences checkbox'}
    if($test.error){throw $test.error}
    Write-Output 'PASS setup navigation, destination, finish selections, uninstall No and opt-in Yes'
}finally{$timer.Stop();$timer.Dispose()}
