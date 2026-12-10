use serde::{Deserialize, Serialize};
use std::io;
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
                if !study_window_host::macos::CATALOG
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

pub fn catalog_contains(id: &str) -> bool {
    catalog().iter().any(|app| app.id == id)
}

#[derive(Default)]
pub struct Inventory {
    pub installed: Option<Vec<String>>,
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
    executables
        .iter()
        .filter_map(|exe| study_window_host::product(exe).map(|(_, _, id)| id))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}
#[cfg(windows)]
pub fn scan() -> io::Result<Vec<String>> {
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
            .env("STUDY_APP_CATALOG", study_window_host::PRODUCT_CATALOG)
            .creation_flags(0x08000000)
            .output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            "Windows could not read the installed app records.",
        ));
    }
    Ok(classify(serde_json::from_slice(&out.stdout)?))
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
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
pub fn scan() -> io::Result<Vec<String>> {
    use study_window_host::macos::{CATALOG, app};
    Ok(CATALOG
        .iter()
        .filter_map(|(bundle, id)| app(bundle).map(|_| (*id).to_owned()))
        .collect())
}
