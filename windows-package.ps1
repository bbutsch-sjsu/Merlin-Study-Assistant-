function Get-StudyDesktopDirectory {
    [Environment]::GetFolderPath('Desktop')
}
function Get-StudyUninstallChoice([bool]$HasProfile) {
    Add-Type -AssemblyName System.Windows.Forms
    $form = New-Object Windows.Forms.Form
    try {
        $form.Text = 'Uninstall Academic Enhancement Wizard'
        $form.StartPosition = 'CenterScreen'
        $form.FormBorderStyle = 'FixedDialog'
        $form.MaximizeBox = $false
        $form.MinimizeBox = $false
        $form.AutoSize = $true
        $panel = New-Object Windows.Forms.FlowLayoutPanel
        $panel.FlowDirection = 'TopDown'
        $panel.AutoSize = $true
        $panel.Padding = New-Object Windows.Forms.Padding(14)
        $form.Controls.Add($panel)
        $label = New-Object Windows.Forms.Label
        $label.AutoSize = $true
        $label.Text = 'Remove Academic Enhancement Wizard from this account? Firefox will stay installed.'
        $panel.Controls.Add($label)
        $box = New-Object Windows.Forms.CheckBox
        $box.Text = 'Also delete my Firefox study profile and its saved tabs'
        $box.AutoSize = $true
        $box.Enabled = $HasProfile
        $box.Checked = $false
        $panel.Controls.Add($box)
        foreach ($action in 'Cancel','Uninstall') {
            $button = New-Object Windows.Forms.Button
            $button.AutoSize = $true
            $button.Text = $action
            if ($action -eq 'Cancel') { $button.DialogResult = 'Cancel'; $form.CancelButton = $button } else { $button.DialogResult = 'OK' }
            $panel.Controls.Add($button)
        }
        if ($form.ShowDialog() -ne 'OK') { return 'Cancel' }
        if (!$box.Checked) { return 'Keep' }
        $answer = [Windows.Forms.MessageBox]::Show('Permanently delete study bookmarks, saved passwords, history and tabs? Your personal Firefox profile will stay untouched.', 'Confirm study profile deletion', 'YesNo', 'Warning', 'Button2')
        if ($answer -eq 'Yes') { return 'Delete' }
        return 'Cancel'
    } finally { $form.Dispose() }
}
function Get-StudyInstallDirectory {
    Join-Path $env:LOCALAPPDATA 'Programs/Study Assistant'
}
function Get-StudyPackageFiles {
    'study-assistant.exe','study-browser-link.exe','WebView2Loader.dll','study-assistant.ico','windows-package.ps1','uninstall.ps1','version.txt'
    'catalog/hagezi-social.txt','catalog/LICENSE-HaGeZi.txt','catalog/LICENSE-Scoop.txt','catalog/LICENSE-Ludusavi.txt','catalog/LICENSE-WinGet.txt'
    foreach ($asset in 'manifest.json','background.js','site-policy.js','content.js','study.css','blocked.html','blocked.js','blocked-wizard.png','debloat-rules.js','LICENSE','study-layout.css','study-assistant-logo.png') { "browser/gecko/$asset" }
    if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'browser/study-filters.xpi')) { 'browser/study-filters.xpi' }
}
function Assert-StudyPackagePath([string]$Path) {
    $root = [IO.Path]::GetFullPath((Get-StudyInstallDirectory))
    $full = [IO.Path]::GetFullPath($Path)
    if (!$full.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "Unexpected package path $full" }
    for ($item = $full; $item -and $item -ne $env:LOCALAPPDATA; $item = [IO.Path]::GetDirectoryName($item)) {
        if ((Test-Path -LiteralPath $item) -and ((Get-Item -Force -LiteralPath $item).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Unexpected link $item" }
    }
}
