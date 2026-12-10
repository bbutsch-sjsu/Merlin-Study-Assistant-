use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs, io,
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
            let _ = fs::write(
                profile.join("prefs.js"),
                appearance(&prefs, browser == "Firefox"),
            );
        }
    } else {
        let vendor = match browser {
            "Chromium" => "Chromium",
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
const FIREFOX_DEFAULTS: &str = r#"// Study Assistant: home and new tabs
user_pref("browser.startup.homepage", "about:blank");
user_pref("browser.startup.page", 0);
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.newtabpage.activity-stream.feeds.section.topstories", false);
user_pref("browser.newtabpage.activity-stream.feeds.topsites", false);
user_pref("browser.newtabpage.activity-stream.showSponsored", false);
user_pref("browser.newtabpage.activity-stream.showSponsoredTopSites", false);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
"#;

pub(super) fn firefox_study_defaults(profile: &Path) -> io::Result<()> {
    // Firefox imports a new profile's bookmarks.html before its factory bookmarks.
    // Never replace bookmarks or touch the Places database of an existing profile.
    if !profile.join("places.sqlite").exists() && !profile.join("bookmarks.html").exists() {
        fs::write(
            profile.join("bookmarks.html"),
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n</DL><p>\n",
        )?;
    }
    let path = profile.join("user.js");
    let mut prefs = match fs::read_to_string(&path) {
        Ok(prefs) => prefs,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let original = prefs.len();
    for block in [FIREFOX_DEFAULTS, "user_pref(\"datareporting.healthreport.uploadEnabled\", false);\nuser_pref(\"app.shield.optoutstudies.enabled\", false);\n"] {
        if prefs.contains(block) { continue; }
        if !prefs.is_empty() && !prefs.ends_with('\n') {
            prefs.push('\n');
        }
        prefs.push_str(block);
    }
    if prefs.len() != original {
        super::atomic(&path, prefs.as_bytes())?;
    }
    Ok(())
}

fn appearance(prefs: &str, firefox: bool) -> String {
    let mut output = String::new();
    let mut builtin_dark_mode = None;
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
        let Ok(value) = serde_json::from_str::<Value>(value) else {
            continue;
        };
        if firefox && key == "extensions.activeThemeID" {
            builtin_dark_mode = match value.as_str() {
                Some("firefox-compact-dark@mozilla.org") => Some(1),
                Some("firefox-compact-light@mozilla.org") => Some(0),
                _ => None,
            };
        }
        // A toolbar placement blob can contain personal extension IDs and widgets.
        // Firefox only imports the individually named visual settings.
        let extra = if firefox {
            matches!(
                key.as_str(),
                "ui.systemUsesDarkTheme" | "layout.css.prefers-color-scheme.content-override"
            ) && value.as_i64().is_some_and(|n| (0..=3).contains(&n))
        } else {
            key == "browser.uiCustomization.state"
        };
        if !extra
            && !matches!(
                key.as_str(),
                "browser.uidensity"
                    | "browser.tabs.inTitlebar"
                    | "browser.tabs.vertical"
                    | "sidebar.verticalTabs"
                    | "sidebar.revamp"
                    | "browser.toolbars.bookmarks.visibility"
                    | "browser.search.widget.inNavBar"
            )
        {
            continue;
        }
        output.push_str(&format!("user_pref({}, {});\n", json!(key), value));
    }
    if let Some(dark_mode) = builtin_dark_mode {
        // Mirror light/dark appearance with the built-in system theme.
        output.push_str(&format!(
            "user_pref(\"ui.systemUsesDarkTheme\", {dark_mode});\n"
        ));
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
        assert_eq!(
            appearance(source, true),
            "user_pref(\"browser.uidensity\", 1);\n"
        );
        let theme = r#"user_pref("extensions.activeThemeID", "firefox-compact-dark@mozilla.org");
user_pref("browser.uiCustomization.state", "personal-site-widget");
user_pref("browser.newtabpage.activity-stream.showSponsored", true);"#;
        assert_eq!(
            appearance(theme, true),
            "user_pref(\"ui.systemUsesDarkTheme\", 1);\n"
        );
    }

    #[test]
    fn study_defaults_preserve_existing_bookmarks_and_preferences() {
        let profile = std::env::temp_dir().join(format!("study-defaults-{}", std::process::id()));
        fs::create_dir(&profile).unwrap();
        fs::write(
            profile.join("user.js"),
            "user_pref(\"browser.uidensity\", 1);",
        )
        .unwrap();
        firefox_study_defaults(&profile).unwrap();
        let prefs = fs::read_to_string(profile.join("user.js")).unwrap();
        assert!(prefs.contains("browser.uidensity") && prefs.contains(FIREFOX_DEFAULTS));
        assert!(
            !fs::read_to_string(profile.join("bookmarks.html"))
                .unwrap()
                .contains("HREF=")
        );
        fs::write(profile.join("places.sqlite"), b"study bookmarks").unwrap();
        fs::remove_file(profile.join("bookmarks.html")).unwrap();
        firefox_study_defaults(&profile).unwrap();
        assert_eq!(fs::read_to_string(profile.join("user.js")).unwrap(), prefs);
        assert_eq!(
            fs::read(profile.join("places.sqlite")).unwrap(),
            b"study bookmarks"
        );
        assert!(!profile.join("bookmarks.html").exists());
        fs::remove_dir_all(profile).unwrap();
    }
}
