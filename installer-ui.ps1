function Get-StudyRegisteredDirectory {
    (Get-ItemProperty -LiteralPath 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/StudyAssistant' -ErrorAction SilentlyContinue).InstallLocation
}
function Get-StudyStartDirectory { [Environment]::GetFolderPath('Programs') }
function Get-StudyInstallDirectory {
    $registered = Get-StudyRegisteredDirectory
    if ($registered) { return $registered }
    Join-Path $env:LOCALAPPDATA 'Programs/Study Assistant'
}
function New-StudyDialog([string]$Title,[int]$Height) {
    Add-Type -AssemblyName System.Windows.Forms
    [Windows.Forms.Application]::EnableVisualStyles()
    $form = New-Object Windows.Forms.Form
    $form.Text=$Title
    $form.Font=New-Object Drawing.Font('Segoe UI',10)
    $form.AutoScaleMode='Dpi'
    $form.ClientSize=New-Object Drawing.Size(570,$Height)
    $form.StartPosition='CenterScreen'
    $form.FormBorderStyle='FixedDialog'
    $form.MaximizeBox=$false
    $form.MinimizeBox=$false
    $form.BackColor=[Drawing.Color]::White
    $icon=Join-Path $PSScriptRoot 'study-assistant.ico'
    if (Test-Path -LiteralPath $icon) { $form.Icon=New-Object Drawing.Icon($icon) }
    return $form
}
function Add-StudyControl($Parent,[string]$Type,[string]$Text,[int]$X,[int]$Y,[int]$W,[int]$H) {
    $c=New-Object "Windows.Forms.$Type"
    $c.Text=$Text
    $c.SetBounds($X,$Y,$W,$H)
    $Parent.Controls.Add($c)
    return $c
}
function Show-StudySetupWizard([string]$InitialPath,[scriptblock]$InstallAction,[scriptblock]$FinishAction,[string[]]$EnabledBrowsers=@()) {
    $f=New-StudyDialog 'Academic Enhancement Wizard Setup' 345
    try {
        $brand=Add-StudyControl $f Label 'ACADEMIC ENHANCEMENT WIZARD' 24 18 520 24
        $brand.ForeColor=[Drawing.Color]::FromArgb(42,98,79)
        $title=Add-StudyControl $f Label '' 22 53 530 48
        $title.Font=New-Object Drawing.Font('Segoe UI',17,[Drawing.FontStyle]::Bold)
        $body=Add-StudyControl $f Label '' 24 108 520 52
        $path=Add-StudyControl $f TextBox $InitialPath 24 168 411 29
        $browse=Add-StudyControl $f Button 'Browse...' 445 166 99 32
        $ff=Add-StudyControl $f CheckBox 'Firefox study browser' 24 179 510 25
        $cr=Add-StudyControl $f CheckBox 'Chromium study browser' 24 210 510 25
        $ff.Checked=$EnabledBrowsers -contains 'firefox'
        $cr.Checked=$EnabledBrowsers -contains 'chromium'
        $checks=@(
            (Add-StudyControl $f CheckBox 'Create a desktop shortcut' 24 155 510 26)
            (Add-StudyControl $f CheckBox 'Add to the Start menu' 24 184 510 26)
            (Add-StudyControl $f CheckBox 'Add an uninstall shortcut in the installation folder' 24 213 520 26)
            (Add-StudyControl $f CheckBox 'Launch Academic Enhancement Wizard' 24 242 520 26)
        )
        foreach($c in $checks){$c.Checked=$true}
        $progress=Add-StudyControl $f ProgressBar '' 24 171 520 18
        $nav=Add-StudyControl $f Panel '' 0 282 570 64
        $nav.BackColor=[Drawing.SystemColors]::Control
        $back=Add-StudyControl $nav Button '< Back' 252 15 89 33
        $next=Add-StudyControl $nav Button 'Next >' 348 15 91 33
        $cancel=Add-StudyControl $nav Button 'Cancel' 452 15 91 33
        $f.AcceptButton=$next
        $state=@{Page=0;Busy=$false;Done=$false}
        $paint={
            $page=$state.Page
            $path.Visible=$page -eq 1; $browse.Visible=$path.Visible
            $ff.Visible=$page -eq 2;$cr.Visible=$ff.Visible
            $progress.Visible=$page -eq 3
            foreach($c in $checks){$c.Visible=$page -eq 4}
            $back.Visible=$page -in 1,2; $cancel.Visible=$page -lt 3; $next.Enabled=$page -ne 3
            $next.Text=@('Next >','Next >','Install','Installing...','Finish')[$page]
            $body.Height=if($page -eq 2){68}else{52}
            $title.Text=@('Welcome to Setup','Choose an installation folder','Choose your study browsers','Installing the Wizard','Installation complete')[$page]
            $body.Text=@('This wizard will install Academic Enhancement Wizard for your Windows account. Click Next to get started.','Use the suggested folder or choose your own.','Your usual browser supports whole-site blocking. Choose either, both, or neither for feed cleanup and page exceptions. Setup downloads selected browsers only if missing.','Installing the Wizard and preparing the browsers you selected.','Choose the shortcuts you want, then click Finish. You can also uninstall the app in Control Panel.')[ $page ]
            $f.Refresh()
        }
        $browse.Add_Click({
            $dialog=New-Object Windows.Forms.FolderBrowserDialog
            try {$dialog.Description='Choose the folder for Academic Enhancement Wizard'; $dialog.SelectedPath=$path.Text
                if($dialog.ShowDialog($f) -eq 'OK'){$path.Text=$dialog.SelectedPath}
            }finally{$dialog.Dispose()}
        })
        $back.Add_Click({$state.Page--;& $paint})
        $cancel.Add_Click({$f.Close()})
        $next.Add_Click({
            try {
                switch($state.Page){
                    0 {$state.Page=1;& $paint; $path.Select();break}
                    1 {$state.Page=2;& $paint;break}
                    2 {$state.Page=3;$state.Busy=$true;& $paint
                        & $InstallAction $path.Text $ff.Checked $cr.Checked
                        $state.Busy=$false;$state.Page=4;& $paint;break}
                    4 {& $FinishAction $path.Text $checks[0].Checked $checks[1].Checked $checks[2].Checked $checks[3].Checked
                        $state.Done=$true;$f.Close();break}
                }
            }catch{
                $state.Busy=$false
                if($state.Page -eq 3){$state.Page=2}
                & $paint
                [void][Windows.Forms.MessageBox]::Show($f,$_.Exception.Message,'Setup could not finish','OK','Error')
            }
        })
        $f.Add_FormClosing({param($sender,$eventArgs)
            if($state.Busy){$eventArgs.Cancel=$true}
            elseif($state.Page -eq 4 -and !$state.Done){$eventArgs.Cancel=$true;$next.Select()}
        })
        & $paint
        [void]$f.ShowDialog()
    }finally{$f.Dispose()}
}
function Get-StudyUninstallChoice([bool]$HasProfile) {
    $f=New-StudyDialog 'Uninstall Academic Enhancement Wizard' 255
    try {
        $title=Add-StudyControl $f Label 'Uninstall Academic Enhancement Wizard?' 22 22 530 46
        $title.Font=New-Object Drawing.Font('Segoe UI',15,[Drawing.FontStyle]::Bold)
        $body=Add-StudyControl $f Label 'This removes the app and its shortcuts. Your study browsers and their saved data stay on this computer.' 24 80 515 52
        $prefs=Add-StudyControl $f CheckBox 'Also remove my Wizard preferences and saved blocking rules' 24 141 525 30
        $yes=Add-StudyControl $f Button 'Yes' 351 202 88 32
        $no=Add-StudyControl $f Button 'No' 451 202 88 32
        $yes.DialogResult='Yes';$no.DialogResult='No'
        $f.AcceptButton=$no;$f.CancelButton=$no;$f.ActiveControl=$no
        if($f.ShowDialog() -ne 'Yes'){return 'Cancel'}
        if($prefs.Checked){return 'Preferences'}
        return 'Keep'
    }finally{$f.Dispose()}
}
