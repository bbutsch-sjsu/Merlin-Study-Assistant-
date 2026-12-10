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

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppGroup {
    #[default]
    Suggested,
    Messaging,
    Streaming,
}

impl AppGroup {
    pub fn includes(self, id: &str) -> bool {
        let group = match self {
            Self::Suggested => "suggested",
            Self::Messaging => "messaging",
            Self::Streaming => "streaming",
        };
        include_str!("../../catalog/apps/curated-policy.tsv").lines().skip(1)
            .filter_map(|line| line.split_once('\t'))
            .any(|(name, target)| name == group &&
                (target == id || target == "steam:*" && id.starts_with("steam:")))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Scan {
    pub paths: BTreeMap<String, String>,
    pub details: BTreeMap<String, AppDetails>,
}

#[derive(Serialize, Deserialize)]
pub struct AppDetails {
    pub name: String,
    pub category: String,
    pub advanced: bool,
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

pub fn recommendations() -> Vec<String> {
    catalog().iter().filter(|p| AppGroup::Suggested.includes(p.id))
        .map(|p| p.id.to_string()).collect()
}

pub fn catalog_contains(id: &str) -> bool {
    catalog().iter().any(|app| app.id == id)
}

#[derive(Default)]
pub struct Inventory {
    pub scan: Option<Scan>,
    pub scanning: bool,
    pub error: Option<String>,
    attempted: bool,
}

impl Inventory {
    pub fn restore(file: &std::path::Path) -> Self {
        let scan = std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self { scan, ..Self::default() }
    }

    pub fn installed(&self) -> impl Iterator<Item = &String> {
        self.scan.iter().flat_map(|scan| scan.paths.keys())
    }

    pub fn program(&self, id: &str) -> Option<Program> {
        let scan = self.scan.as_ref()?;
        let mut program = crate::app_picker::from_scanned(scan.paths.get(id)?)?;
        if program.id != id { return None; }
        if let Some(details) = scan.details.get(id) { program.name.clone_from(&details.name); }
        Some(program)
    }

    pub fn begin(&mut self, refresh: bool) -> bool {
        if self.scanning || (self.attempted && !refresh) {
            return false;
        }
        self.attempted = true;
        self.scanning = true;
        self.error = None;
        true
    }

    pub fn finish(&mut self, result: Result<Scan, String>) {
        self.scanning = false;
        match result {
            Ok(scan) => self.scan = Some(scan),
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
        inventory.finish(Ok(Scan {
            paths: BTreeMap::from([("steam.exe".into(), "steam.exe".into())]),
            ..Scan::default()
        }));
        assert!(!inventory.begin(false));
        assert!(inventory.begin(true));
        inventory.finish(Err("unavailable".into()));
        assert_eq!(inventory.installed().cloned().collect::<Vec<_>>(), ["steam.exe"]);
        assert!(inventory.begin(true));
        inventory.finish(Ok(Scan::default()));
        assert_eq!(inventory.installed().count(), 0);
    }

    #[test]
    fn restored_inventory_is_available_during_the_first_refresh() {
        let path = std::env::temp_dir().join(format!("study-cache-test-{}.json", std::process::id()));
        let scan = Scan {
            paths: BTreeMap::from([("lesson".into(), "lesson".into())]),
            details: BTreeMap::new(),
        };
        std::fs::write(&path, serde_json::to_vec(&scan).unwrap()).unwrap();
        let mut inventory = Inventory::restore(&path);
        assert!(inventory.begin(false));
        assert!(inventory.installed().any(|id| id == "lesson"));
        inventory.finish(Err("scan unavailable".into()));
        assert!(inventory.installed().any(|id| id == "lesson"));
        std::fs::write(&path, b"invalid").unwrap();
        let mut empty = Inventory::restore(&path);
        assert!(empty.scan.is_none() && empty.begin(false));
        std::fs::remove_file(path).unwrap();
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
fn catalog_match(path: &std::path::Path) -> Option<&'static str> {
    study_window_host::steam::identify(path)
        .or_else(|| study_window_host::product(path.file_name()?.to_str()?).map(|(_, _, id)| id))
}

#[cfg(windows)]
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WindowsApp {
    path: String,
    name: String,
    source: String,
    installed_name: String,
    publisher: String,
    product_code: String,
    package_family: String,
    description: String,
    product_name: String,
}

#[cfg(windows)]
fn normalized(value: &str) -> String {
    value.chars().flat_map(char::to_lowercase).filter(|ch| ch.is_alphanumeric()).collect()
}

#[cfg(windows)]
type WingetApp = (&'static str, &'static str);

#[cfg(windows)]
impl WindowsApp {
    fn winget(&self) -> Option<WingetApp> {
        use std::collections::HashMap;
        static INDEX: OnceLock<HashMap<&str, WingetApp>> = OnceLock::new();
        let index = INDEX.get_or_init(|| {
            include_str!("../../catalog/apps/winget.tsv").lines().filter_map(|line| {
                let mut fields = line.split('\t');
                let key = fields.next()?;
                let _package = fields.next()?;
                Some((key, (fields.next()?, fields.next()?)))
            }).collect()
        });
        for (kind, raw) in [("family", &self.package_family), ("product", &self.product_code)] {
            if raw.is_empty() { continue; }
            if let Some(entry) = index.get(format!("{kind}:{}", normalized(raw)).as_str()) {
                return Some(*entry);
            }
        }
        let publisher = normalized(&self.publisher);
        if publisher.is_empty() { return None; }
        // WinGet's index may omit a legal suffix from the installed publisher name.
        let publisher_words = self.publisher.trim_end_matches(|ch: char| !ch.is_alphanumeric());
        let short_publisher = publisher_words.rsplit_once(char::is_whitespace)
            .filter(|(_, suffix)| matches!(suffix.to_ascii_lowercase().as_str(),
                "inc" | "llc" | "ltd" | "limited" | "corp" | "corporation" | "gmbh"))
            .map(|(name, _)| normalized(name));
        for name in [&self.installed_name, &self.product_name, &self.name, &self.description] {
            if name.is_empty() { continue; }
            let name = normalized(name);
            for publisher in std::iter::once(publisher.as_str()).chain(short_publisher.as_deref()) {
                if let Some(entry) = index.get(format!("name:{name}|{publisher}").as_str()) {
                    return Some(*entry);
                }
            }
        }
        None
    }

    fn background(&self, stem: &str) -> bool {
        let leaf = normalized(stem);
        let label = normalized(&self.name);
        let description = normalized(&self.description);
        let path = self.path.to_ascii_lowercase().replace('\\', "/");
        let helper = |value: &str| {
            matches!(value, "7zg" | "phoneexperiencehost" | "winupdater" | "githelp" |
                "whatsnewstore" | "whatsnew" | "windowspackagemanagerservice" |
                "windowspackagemanagerserver") ||
            ["sshaskpass", "sshproxy", "makedatafolder", "crashpadhandler", "crashreporter",
                "nativemessaginghost", "elevationservice", "updateservice", "notificationhelper",
                "rendererhelper", "updater"].iter().any(|&suffix| value.ends_with(suffix))
        };
        helper(&leaf) || helper(&label) || helper(&description) ||
            path.contains("/crashpad/") || path.contains("/node_modules/") || console_program(&self.path)
    }

    fn details(&self, stem: &str, known: Option<&str>) -> AppDetails {
        // These Store apps have a verified Start entry, despite their executable names.
        let packaged = match (self.package_family.to_ascii_lowercase().as_str(), stem.to_ascii_lowercase().as_str()) {
            ("microsoft.yourphone_8wekyb3d8bbwe", "phoneexperiencehost") => Some(("Phone Link", "Connectivity")),
            ("appup.intelgraphicsexperience_8j3eq9eme6ctt", "igcc") => Some(("Intel Graphics Command Center", "System tools")),
            _ => None,
        };
        if let Some((name, category)) = packaged {
            return AppDetails { name: name.into(), category: category.into(), advanced: false };
        }
        let catalog = known.and_then(study_window_host::product);
        let winget = self.winget();
        let label = [&self.name, &self.description].into_iter()
            .find(|label| !label.trim().is_empty() && !label.eq_ignore_ascii_case(stem))
            .map_or(stem, String::as_str);
        if let Some((name, category, _)) = catalog {
            let category = winget.filter(|_| category == "Other desktop apps")
                .map_or(category, |(_, category)| category);
            return AppDetails { name: name.into(), category: category.into(), advanced: false };
        }
        let (name, category, advanced) = if self.source == "game" {
            (label, "Game", false)
        } else if self.background(stem) {
            (label, "Background tools and helpers", true)
        } else if let Some((name, category)) = winget {
            (name, category, false)
        } else {
            (label, "Unrecognized executable", true)
        };
        AppDetails { name: name.into(), category: category.into(), advanced }
    }
}
// Only inspect the executable header. Unknown or inaccessible files stay visible.
#[cfg(windows)]
fn console_program(path: &str) -> bool {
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
pub fn scan() -> io::Result<Scan> {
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
    let records: Vec<WindowsApp> = serde_json::from_slice(&out.stdout)?;
    let mut roots: Vec<_> = records.iter().map(|app| std::path::Path::new(&app.path))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("steam.exe")))
        .filter_map(|p| p.parent().map(|p| p.to_owned())).collect();
    if let Some(base) = env::var_os("ProgramFiles(x86)") { roots.push(PathBuf::from(base).join("Steam")); }
    let mut scan = Scan::default();
    for record in records {
        let Some(program) = crate::app_picker::from_scanned(&record.path) else { continue };
        let known = catalog_match(std::path::Path::new(&record.path));
        let id = known.map(str::to_owned).unwrap_or(program.id);
        if scan.paths.contains_key(&id) { continue; }
        scan.details.insert(id.clone(), record.details(&program.name, known));
        scan.paths.insert(id, record.path);
    }
    for (id,path) in study_window_host::steam::installed_paths(roots) {
        scan.paths.insert(id,path.to_string_lossy().into_owned());
    }
    Ok(scan)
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
        let r: std::collections::BTreeSet<_> =
            [
                "steam.exe",
                "steamwebhelper.exe",
                "Clock.exe",
                "IntelGraphicsCommandCenter.exe",
                "GetHelp.exe",
                "unlisted-game.exe",
                "RiotClientServices.exe",
            ]
            .iter().filter_map(|exe| catalog_match(std::path::Path::new(exe))).collect();
        assert_eq!(r, ["riotclientservices.exe", "steam.exe"].into_iter().collect());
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
        let rows: std::collections::BTreeSet<_> = records.iter()
            .filter_map(|exe| catalog_match(std::path::Path::new(exe))).collect();
        assert_eq!(rows, ["discord.exe", "riotclientservices.exe", "steam.exe"].into_iter().collect());
    }

    #[test]
    fn win_get_classifies_a_known_publisher_but_keeps_helpers_and_unknown_files_advanced() {
        let mut record = WindowsApp {
            path: r"C:\Fixture\KeePass.exe".into(),
            name: "KeePass".into(),
            product_name: "KeePass Password Safe".into(),
            publisher: "Dominik Reichl".into(),
            ..WindowsApp::default()
        };
        let details = record.details("KeePass", None);
        assert_eq!(details.name, "KeePass");
        assert_eq!(details.category, "Security & privacy");
        assert!(!details.advanced);
        assert!(record.details("WinUpdater", None).advanced);
        record.publisher = "Unrelated publisher".into();
        assert_eq!(record.details("Fixture", None).category, "Unrecognized executable");
        assert!(record.details("PhoneExperienceHost", None).advanced);
        record.package_family = "Microsoft.YourPhone_8wekyb3d8bbwe".into();
        let phone = record.details("PhoneExperienceHost", None);
        assert_eq!(phone.name, "Phone Link");
        assert!(!phone.advanced);
        record.source = "game".into();
        record.name = "Fixture game".into();
        assert_eq!(record.details("actual-game", None).category, "Game");
    }
}

#[cfg(target_os = "macos")]
pub fn scan() -> io::Result<Scan> {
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
    Ok(Scan { paths, ..Scan::default() })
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
