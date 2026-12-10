use super::{Browser, BrowserKind, atomic};
use std::{
    fs, io,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::Path,
    process::Command,
};

pub fn supported(kind: BrowserKind) -> bool {
    matches!(kind, BrowserKind::Firefox | BrowserKind::Chromium)
}
pub fn provision(kind: BrowserKind) -> io::Result<Browser> {
    match kind {
        BrowserKind::Firefox => Browser::install_firefox(),
        BrowserKind::Chromium => Browser::install_chromium(),
        _ => Err(io::Error::other("Unsupported study browser")),
    }
}
pub fn read(root: &Path) -> io::Result<Vec<BrowserKind>> {
    let bytes = fs::read(root.join("study-browsers.json"))?;
    let mut kinds: Vec<BrowserKind> = serde_json::from_slice(&bytes)?;
    kinds.retain(|k| supported(*k));
    Ok(kinds)
}
pub fn save(root: &Path, kinds: &[BrowserKind]) -> io::Result<()> {
    fs::create_dir_all(root)?;
    atomic(
        &root.join("study-browsers.json"),
        &serde_json::to_vec(kinds)?,
    )
}
pub fn delete_profile(root: &Path, kind: BrowserKind) -> io::Result<()> {
    if !supported(kind) {
        return Err(io::Error::other("Unsupported study browser"));
    }
    let profile = kind.profile_path(root);
    let tabs = kind.tabs_path(root);
    for path in [root, profile.parent().unwrap(), &profile, &tabs] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.file_attributes() & 0x400 != 0 => {
                return Err(io::Error::other("Cannot erase a redirected study profile."));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    if profile.try_exists()? {
        // Check the actual profile argument, including a window opened before this Wizard started.
        let ps = std::path::PathBuf::from(
            std::env::var_os("SystemRoot")
                .ok_or_else(|| io::Error::other("Windows unavailable"))?,
        )
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let status=Command::new(ps).creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command",
            "$ErrorActionPreference='Stop'; if(Get-CimInstance Win32_Process -Filter \"Name='chrome.exe' OR Name='firefox.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.IndexOf($env:AEW_PROFILE,[StringComparison]::OrdinalIgnoreCase) -ge 0 }){exit 2}"]).env("AEW_PROFILE",&profile).status()?;
        if !status.success() {
            return Err(io::Error::other(
                "Close the study browser before deleting its profile and try again.",
            ));
        }
        // Windows remove_dir_all does not follow junctions or symbolic links in the tree.
        fs::remove_dir_all(profile)?;
    }
    if tabs.try_exists()? {
        fs::remove_file(tabs)?
    }
    Ok(())
}
