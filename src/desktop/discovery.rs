use serde::{Deserialize, Serialize};
use std::{io, collections::BTreeMap};
use std::sync::OnceLock;
#[cfg(windows)]
use std::{env, os::windows::process::CommandExt, path::PathBuf, process::Command};
use study_window_host::products;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub path: String,
    pub id: String,
    pub category: String,
}
#[derive(Serialize)]
pub struct CatalogApp {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
}

pub fn catalog() -> &'static [CatalogApp] {
    static OPTIONS: OnceLock<Vec<CatalogApp>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        products()
            .filter_map(|(name, category, aliases)| {
                let id = aliases.split(',').next()?;
                #[cfg(target_os = "macos")]
                if id.ends_with(".exe") && !study_window_host::macos::CATALOG
                    .iter()
                    .any(|(_, key)| *key == id)
                {
                    return None;
                }
                Some(CatalogApp { id, name, category })
            })
            .collect()
    })
}

pub fn suggest_minimize(id: &str) -> bool {
    study_window_host::product(id).is_some_and(|(_,category,id)| id == "discord.exe" || matches!(category,"Game" | "Game launcher" | "Game platform"))
}

pub fn recommendations() -> Vec<String> {
    catalog().iter().filter(|p| p.id == "discord.exe" || matches!(p.category,"Game" | "Game launcher" | "Game platform"))
        .map(|p| p.id.to_string()).collect()
}

pub fn catalog_contains(id: &str) -> bool {
    catalog().iter().any(|app| app.id == id)
}

#[derive(Default)]
pub struct Inventory {
    pub installed: Option<Vec<String>>,
    pub console_tools: Vec<String>,
    pub scanning: bool,
    pub error: Option<String>,
    attempted: bool,
}

impl Inventory {
    pub fn begin(&mut self, refresh: bool) -> bool {
        if self.scanning || (self.attempted && !refresh) {
            return false;
        }
        self.attempted = true;
        self.scanning = true;
        self.error = None;
        true
    }

    pub fn finish(&mut self, result: Result<Vec<String>, String>) {
        self.scanning = false;
        match result {
            Ok(ids) => self.installed = Some(ids),
            Err(error) => self.error = Some(error),
        }
    }
}

#[cfg(test)]
mod inventory_tests {
    use super::*;

    #[test]
    fn first_visit_and_refresh_never_run_overlapping_scans() {
        let mut inventory = Inventory::default();
        assert!(inventory.begin(false));
        assert!(!inventory.begin(false));
        assert!(!inventory.begin(true));
        inventory.finish(Ok(vec!["steam.exe".into()]));
        assert!(!inventory.begin(false));
        assert!(inventory.begin(true));
        inventory.finish(Err("unavailable".into()));
        assert_eq!(inventory.installed.as_deref().unwrap(), ["steam.exe"]);
        assert!(inventory.begin(true));
        inventory.finish(Ok(vec![]));
        assert!(inventory.installed.unwrap().is_empty());
    }

    #[test]
    fn every_catalog_choice_is_unique_and_matches_a_minimizable_product() {
        let mut ids = std::collections::HashSet::new();
        for row in catalog() {
            assert!(ids.insert(row.id));
            assert_eq!(
                study_window_host::product(row.id),
                Some((row.name, row.category, row.id))
            );
        }
        assert!(catalog_contains("ms-teams.exe"));
        assert!(catalog_contains("slack.exe"));
        assert!(!catalog_contains("teams.exe")); // alias, not a separate checkbox
    }
}

#[cfg(windows)]
fn classify(executables: Vec<String>) -> Vec<String> {
    executables.into_iter().filter_map(|entry| {
            let leaf = std::path::Path::new(&entry).file_name()?.to_str()?;
            if let Some(id) = study_window_host::steam::identify(std::path::Path::new(&entry)) { return Some(id.into()); }
            if let Some((_, _, id)) = study_window_host::product(leaf) { return Some(id.to_owned()); }
            crate::app_picker::from_scanned(&entry).map(|_| entry)
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}
// Only inspect the executable header. Unknown or inaccessible files stay visible.
#[cfg(windows)]
pub fn console_program(path: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    fn subsystem(path: &str) -> Option<u16> {
        let mut file = std::fs::File::open(path).ok()?;
        let mut dos = [0; 64];
        file.read_exact(&mut dos).ok()?;
        if &dos[..2] != b"MZ" { return None; }
        let pe = u32::from_le_bytes(dos[60..64].try_into().ok()?);
        file.seek(SeekFrom::Start(pe.into())).ok()?;
        let mut header = [0; 94];
        file.read_exact(&mut header).ok()?;
        if &header[..4] != b"PE\0\0" || u16::from_le_bytes([header[20],header[21]]) < 70 ||
            !matches!(u16::from_le_bytes([header[24],header[25]]), 0x10b | 0x20b) { return None; }
        Some(u16::from_le_bytes([header[92],header[93]]))
    }
    subsystem(path) == Some(3)
}
#[cfg(windows)]
pub fn scan() -> io::Result<BTreeMap<String,String>> {
    let windows = env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Windows could not locate PowerShell."))?;
    let out =
        Command::new(PathBuf::from(windows).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("../../catalog/scan.ps1"),
            ])
            .env_remove("PSModulePath")
            .creation_flags(0x08000000)
            .output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            "Windows could not read the installed app records.",
        ));
    }
    let records: Vec<String> = serde_json::from_slice(&out.stdout)?;
    let mut roots: Vec<_> = records.iter().map(std::path::Path::new)
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("steam.exe")))
        .filter_map(|p| p.parent().map(|p| p.to_owned())).collect();
    if let Some(base) = env::var_os("ProgramFiles(x86)") { roots.push(PathBuf::from(base).join("Steam")); }
    let mut paths = BTreeMap::new();
    for entry in records {
        if let Some(id) = classify(vec![entry.clone()]).pop() {
            paths.entry(id).or_insert(entry);
        }
    }
    for (id,path) in study_window_host::steam::installed_paths(roots) {
        paths.insert(id,path.to_string_lossy().into_owned());
    }
    Ok(paths)
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn console_detection_distinguishes_shell_tools_from_gui_apps() {
        let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        assert!(console_program(windows.join("System32/cmd.exe").to_str().unwrap()));
        assert!(!console_program(windows.join("explorer.exe").to_str().unwrap()));
        assert!(!console_program("missing-fixture-file"));
    }
    #[test]
    fn known_games_and_unknown_programs() {
        let r = classify(
            [
                "steam.exe",
                "steamwebhelper.exe",
                "Clock.exe",
                "IntelGraphicsCommandCenter.exe",
                "GetHelp.exe",
                "unlisted-game.exe",
                "RiotClientServices.exe",
            ]
            .iter()
            .map(|exe| exe.to_string())
            .collect(),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r, ["riotclientservices.exe", "steam.exe"]);
    }

    #[test]
    fn many_duplicate_installations_and_similar_names_keep_distinct_products() {
        let mut records = Vec::new();
        for _ in 0..300 {
            for leaf in [
                "Discord.exe",
                "DiscordPTB.exe",
                "SteamWebHelper.exe",
                "STEAM.EXE",
                "LeagueClientUx.exe",
                "RiotClientServices.exe",
                "DiscordInstaller.exe",
                "mySteam.exe",
                "game.exe",
                "steam.exe.bak",
            ] {
                records.push(leaf.to_owned());
            }
        }
        let rows = classify(records);
        assert_eq!(rows, ["discord.exe", "riotclientservices.exe", "steam.exe"]);
    }
}

#[cfg(target_os = "macos")]
pub fn scan() -> io::Result<BTreeMap<String,String>> {
    use study_window_host::macos::{CATALOG, app};
    let mut paths = BTreeMap::new();
    for &(bundle,id) in CATALOG {
        if let Some(exe) = app(bundle) {
            if let Some(p) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) {
                paths.insert(id.to_owned(),p.to_string_lossy().into_owned());
            }
        }
    }
    let known: std::collections::HashSet<_> = paths.values().cloned().collect();
    let mut dirs = vec![std::path::PathBuf::from("/Applications"), "/System/Applications".into()];
    if let Some(home) = std::env::var_os("HOME") { dirs.push(std::path::PathBuf::from(home).join("Applications")); }
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) { continue; }
            if p.extension().is_some_and(|ext| ext == "app") {
                if !known.contains(p.to_string_lossy().as_ref()) && p.file_name().is_some_and(|n| n != "Study Assistant.app" && n != "Academic Enhancement Wizard.app") {
                    if let Some(s) = p.to_str() {
                        paths.insert(study_window_host::macos::installed_bundle_id(s)
                            .as_deref().and_then(study_window_host::macos::catalog_id).unwrap_or(s).into(),s.into());
                    }
                }
            } else if p.extension().is_none() { dirs.push(p); }
        }
    }
    Ok(paths)
}

/// Look up small local icon previews without launching an application.
pub fn icons(paths: &BTreeMap<String,String>) -> BTreeMap<String,String> {
    #[cfg(target_os = "macos")]
    return paths.iter().filter_map(|(id,path)| Some((id.clone(),study_window_host::macos::icon_png(path)?))).collect();
    #[cfg(windows)]
    {
        use std::{io::Write, process::Stdio};
        let Some(root) = env::var_os("SystemRoot") else { return Default::default() };
        let Ok(mut child) = Command::new(PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
            .args(["-NoProfile","-NonInteractive","-Command",include_str!("app_icons.ps1")])
            .creation_flags(0x08000000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn() else { return Default::default() };
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(&serde_json::to_vec(paths).unwrap_or_default());
        }
        child.wait_with_output().ok().filter(|out|out.status.success())
            .and_then(|out|serde_json::from_slice(&out.stdout).ok()).unwrap_or_default()
    }
}
