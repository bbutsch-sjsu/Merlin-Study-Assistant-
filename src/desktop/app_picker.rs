use crate::discovery::Program;
use std::{
    io,
    path::{Path, PathBuf},
};

#[cfg(windows)]
const APP_EXTENSION: &str = "exe";
#[cfg(target_os = "macos")]
const APP_EXTENSION: &str = "app";

fn app_id(path: &str) -> String {
    #[cfg(windows)]
    return path.to_lowercase();
    #[cfg(target_os = "macos")]
    return path.into();
}

fn application_path(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(APP_EXTENSION))
}

fn registry_id(path: &str) -> Option<&'static str> {
    #[cfg(windows)]
    {
        let file = Path::new(path);
        study_window_host::steam::identify(file).or_else(|| {
            let (_,_,id) = study_window_host::product(file.file_name()?.to_str()?)?;
            Some(id)
        })
    }
    #[cfg(target_os = "macos")]
    { study_window_host::macos::installed_bundle_id(path).as_deref().and_then(study_window_host::macos::catalog_id) }
}

// Keep the saved choice if the application is temporarily uninstalled.
pub fn is_custom(program: &Program) -> bool {
    program.category == "Custom"
        && application_path(Path::new(&program.path))
        && (program.id == app_id(&program.path) || registry_id(&program.path) == Some(program.id.as_str())
            || (!Path::new(&program.path).exists() && crate::discovery::catalog_contains(&program.id)))
}

pub fn from_scanned(path: &str) -> Option<Program> {
    let file = Path::new(path);
    if !application_path(file) { return None; }
    Some(Program { name: file.file_stem()?.to_str()?.into(), id: app_id(path), path: path.into(), category: "Custom".into() })
}

pub fn pick(owner: isize) -> io::Result<Option<Program>> {
    let Some(path) = choose_path(owner)? else {
        return Ok(None);
    };
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("The application name could not be read."))?
        .to_owned();
    let path = path
        .to_str()
        .filter(|_| application_path(&path))
        .ok_or_else(|| io::Error::other("Choose an application file."))?
        .to_owned();
    Ok(Some(Program {
        name,
        id: registry_id(&path).map(str::to_owned).unwrap_or_else(||app_id(&path)),
        path,
        category: "Custom".into(),
    }))
}

#[cfg(windows)]
fn choose_path(owner: isize) -> io::Result<Option<PathBuf>> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER,
        OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let title: Vec<u16> = "Choose an app to block\0".encode_utf16().collect();
    let filter: Vec<u16> = "Applications (*.exe)\0*.exe\0\0".encode_utf16().collect();
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as _,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(None)
        } else {
            Err(io::Error::other(format!(
                "Windows could not open the application picker ({error:#x})."
            )))
        };
    }
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    windows_application(&PathBuf::from(OsString::from_wide(&buffer[..length]))).map(Some)
}

#[cfg(windows)]
fn windows_application(selected: &Path) -> io::Result<PathBuf> {
    let canonical = selected.canonicalize()?;
    if !application_path(&canonical) || !canonical.is_file() {
        return Err(io::Error::other("Choose a Windows application (.exe)."));
    }
    let current = std::env::current_exe()?;
    if same_file::is_same_file(&canonical, &current).unwrap_or(false)
        || same_file::is_same_file(&canonical, current.with_file_name("study-browser-link.exe"))
            .unwrap_or(false)
    {
        return Err(io::Error::other(
            "Choose an application outside Academic Enhancement Wizard.",
        ));
    }
    // QueryFullProcessImageName returns a Win32 path. Match its representation
    // when the picker resolved a junction, shortcut, or network share.
    let text = canonical
        .to_str()
        .ok_or_else(|| io::Error::other("The application path could not be read."))?;
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return Ok(PathBuf::from(format!(r"\\{unc}")));
    }
    Ok(PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text)))
}

#[cfg(target_os = "macos")]
fn choose_path(_: isize) -> io::Result<Option<PathBuf>> {
    study_window_host::macos::pick_application()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_rule_needs_its_own_full_platform_path() {
        let path = if cfg!(windows) {
            r"C:\Games\Custom Game.exe"
        } else {
            "/Applications/Custom Game.app"
        };
        let mut record = Program {
            name: "Custom Game".into(),
            path: path.into(),
            id: app_id(path),
            category: "Custom".into(),
        };
        assert!(is_custom(&record));
        record.id = "custom game.exe".into();
        assert!(!is_custom(&record));
    }

    #[cfg(windows)]
    #[test]
    fn normalizes_picker_path_and_rejects_own_binary() {
        let exe = std::env::current_exe().unwrap();
        assert!(windows_application(&exe).is_err());
        let dir = std::env::temp_dir().join(format!("study-custom-app-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let candidate = dir.join("Sample App.exe");
        std::fs::write(&candidate, []).unwrap();
        let chosen = windows_application(&candidate).unwrap();
        assert!(same_file::is_same_file(&chosen, &candidate).unwrap());
        assert!(!chosen.to_str().unwrap().starts_with(r"\\?\"));
        std::fs::remove_file(&candidate).unwrap();
        assert!(windows_application(&candidate).is_err());
        std::fs::remove_dir(dir).unwrap();
    }
}
