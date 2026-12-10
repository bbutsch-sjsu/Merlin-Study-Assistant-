using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;

internal static class StandaloneSetup {
    [STAThread]
    static int Main() {
        string temp = Path.Combine(Path.GetTempPath(), "AEW-Setup-" + Guid.NewGuid().ToString("N"));
        try {
            Directory.CreateDirectory(temp);
            using (var payload = Assembly.GetExecutingAssembly().GetManifestResourceStream("WizardPackage"))
            using (var archive = new ZipArchive(payload, ZipArchiveMode.Read))
                archive.ExtractToDirectory(temp);
            var start = new ProcessStartInfo {
                FileName = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
                Arguments = "-NoProfile -STA -ExecutionPolicy Bypass -File \"" + Path.Combine(temp, "setup-release.ps1") + "\" -Wizard",
                WorkingDirectory = temp, UseShellExecute = false, CreateNoWindow = true
            };
            using (var wizard = Process.Start(start)) { wizard.WaitForExit(); return wizard.ExitCode; }
        } catch (Exception e) {
            MessageBox.Show(e.Message, "Academic Enhancement Wizard Setup", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        } finally {
            try { Directory.Delete(temp, true); } catch (IOException) {} catch (UnauthorizedAccessException) {}
        }
    }
}
