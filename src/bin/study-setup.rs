#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    if let Err(error) = launch_setup() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let title: Vec<u16> = "Academic Enhancement Wizard Setup\0".encode_utf16().collect();
        let message: Vec<u16> = format!("Could not open Setup. {error}\0").encode_utf16().collect();
        unsafe {
            MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_ICONERROR);
        }
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn launch_setup() -> std::io::Result<()> {
    use std::{env, io, os::windows::process::CommandExt, path::PathBuf, process::Command};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let mut args = env::args_os().skip(1);
    let uninstall = match (args.next(), args.next()) {
        (None, None) => false,
        (Some(flag), None) if flag == "--uninstall" => true,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "Unknown setup action.")),
    };
    let exe = env::current_exe()?;
    let folder = exe.parent().ok_or_else(|| io::Error::other("Setup folder is missing."))?;
    let script = folder.join(if uninstall { "uninstall.ps1" } else { "setup-release.ps1" });
    if !script.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "Extract the entire setup ZIP before opening Setup."));
    }
    let windows = env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Windows folder is missing."))?;
    let powershell = PathBuf::from(windows).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = Command::new(powershell);
    command.current_dir(folder)
        .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .creation_flags(CREATE_NO_WINDOW);
    if uninstall {
        command.args(["-ShowErrors", "-LauncherPid"]).arg(std::process::id().to_string());
    } else {
        command.arg("-Wizard");
    }
    command.spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
