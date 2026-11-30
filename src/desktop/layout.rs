use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

// Seed appearance once. Each profile owns its settings after its first launch.
pub(super) fn seed(profile: &Path, browser: &str, gecko: bool) {
    if gecko {
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA").map(PathBuf::from).map(|p| {
            p.join(if browser == "LibreWolf" {
                "librewolf"
            } else {
                "Mozilla/Firefox"
            })
        });
        #[cfg(target_os = "macos")]
        let base = crate::macos::support().ok().map(|p| {
            p.join(if browser == "LibreWolf" {
                "LibreWolf"
            } else {
                "Firefox"
            })
        });
        let Some(base) = base else { return };
        let Ok(ini) = fs::read_to_string(base.join("profiles.ini")) else {
            return;
        };
        let Some(source) = gecko_source(&ini) else {
            return;
        };
        if let Ok(prefs) = fs::read_to_string(base.join(source).join("prefs.js")) {
            let _ = fs::write(profile.join("prefs.js"), appearance(&prefs));
        }
    } else {
        let vendor = match browser {
            "Edge" => {
                if cfg!(windows) {
                    "Microsoft/Edge"
                } else {
                    "Microsoft Edge"
                }
            }
            "Brave" => "BraveSoftware/Brave-Browser",
            _ => "Google/Chrome",
        };
        #[cfg(windows)]
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join(vendor).join("User Data"));
        #[cfg(target_os = "macos")]
        let base = crate::macos::support().ok().map(|p| p.join(vendor));
        let Some(base) = base else { return };
        let read = |file| {
            fs::read(file)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        };
        let state = read(base.join("Local State")).unwrap_or_default();
        let name = state
            .pointer("/profile/last_used")
            .and_then(Value::as_str)
            .unwrap_or("Default");
        if Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) {
            return;
        }
        let Some(prefs) = read(base.join(name).join("Preferences")) else {
            return;
        };
        let mut layout = json!({});
        for (group, key) in [
            ("bookmark_bar", "show_on_all_tabs"),
            ("browser", "show_home_button"),
            ("browser", "show_forward_button"),
        ] {
            if let Some(value) = prefs[group][key].as_bool() {
                layout[group][key] = json!(value);
            }
        }
        let dir = profile.join("Default");
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join("Preferences"), layout.to_string());
        }
    }
}
fn gecko_source(ini: &str) -> Option<PathBuf> {
    let mut sections: Vec<(&str, BTreeMap<&str, &str>)> = Vec::new();
    for line in ini.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            sections.push((section, BTreeMap::new()));
        } else if let (Some((_, values)), Some((key, value))) =
            (sections.last_mut(), line.split_once('='))
        {
            values.insert(key, value);
        }
    }
    sections
        .iter()
        .filter(|(s, _)| s.starts_with("Install"))
        .find_map(|(_, v)| v.get("Default").copied())
        .or_else(|| {
            sections
                .iter()
                .filter(|(s, v)| s.starts_with("Profile") && v.get("Default") == Some(&"1"))
                .find_map(|(_, v)| v.get("Path").copied())
        })
        .or_else(|| {
            sections
                .iter()
                .filter(|(s, _)| s.starts_with("Profile"))
                .find_map(|(_, v)| v.get("Path").copied())
        })
        .map(PathBuf::from)
}
fn appearance(prefs: &str) -> String {
    let mut output = String::new();
    for line in prefs.lines() {
        let Some(args) = line
            .trim()
            .strip_prefix("user_pref(")
            .and_then(|s| s.strip_suffix(");"))
        else {
            continue;
        };
        let Some((key, value)) = args.split_once(',') else {
            continue;
        };
        let Ok(key) = serde_json::from_str::<String>(key) else {
            continue;
        };
        if !matches!(
            key.as_str(),
            "browser.uiCustomization.state"
                | "browser.uidensity"
                | "browser.tabs.inTitlebar"
                | "browser.tabs.vertical"
                | "sidebar.verticalTabs"
                | "sidebar.revamp"
                | "browser.toolbars.bookmarks.visibility"
                | "browser.search.widget.inNavBar"
        ) {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(value) {
            output.push_str(&format!("user_pref({}, {});\n", json!(key), value));
        }
    }
    output
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seed_only_appearance_from_install_default() {
        assert_eq!(
            gecko_source("[Profile0]\nDefault=1\nPath=old\n[InstallA]\nDefault=current"),
            Some("current".into())
        );
        let source = "user_pref(\"browser.uidensity\", 1);\nuser_pref(\"browser.startup.homepage\", \"https://example.test/private\");";
        assert_eq!(appearance(source), "user_pref(\"browser.uidensity\", 1);\n");
    }
}
