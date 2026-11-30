use serde::{Deserialize, Serialize};
use std::io;
#[cfg(windows)]
use std::{os::windows::process::CommandExt, path::Path, process::Command};
use study_window_host::product;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub path: String,
    pub id: String,
    pub category: String,
}
#[cfg(windows)]
#[derive(Deserialize)]
struct Record {
    path: String,
}
#[cfg(windows)]
fn classify(records: Vec<Record>) -> Vec<Program> {
    let mut result = Vec::new();
    for r in records {
        let Some(exe) = Path::new(&r.path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase)
        else {
            continue;
        };
        let Some((name, category, id)) = product(&exe) else {
            continue;
        };
        if !result.iter().any(|p: &Program| p.id == id) {
            result.push(Program {
                name: name.into(),
                path: r.path,
                id: id.into(),
                category: category.into(),
            })
        }
    }
    result
}
#[cfg(windows)]
pub fn scan() -> io::Result<Vec<Program>> {
    let out = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../../catalog/scan.ps1"),
        ])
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
            .map(|exe| Record {
                path: format!(r"C:\Apps\{}", exe),
            })
            .collect(),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "steam.exe");
        assert_eq!(r[1].id, "riotclientservices.exe");
    }
}

#[cfg(target_os = "macos")]
pub fn scan() -> io::Result<Vec<Program>> {
    use study_window_host::macos::{CATALOG, app};
    Ok(CATALOG
        .iter()
        .filter_map(|(bundle, id)| {
            let path = app(bundle)?;
            let (name, category, id) = product(id)?;
            Some(Program {
                name: name.into(),
                category: category.into(),
                id: id.into(),
                path: path.to_string_lossy().into_owned(),
            })
        })
        .collect())
}
