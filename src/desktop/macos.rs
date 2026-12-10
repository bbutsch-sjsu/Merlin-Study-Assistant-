use std::{
    ffi::{CStr, CString, c_char},
    fs, io,
    path::{Path, PathBuf},
};

unsafe extern "C" {
    fn studyGuardMenuQuit();
    fn studyAppPath(bundle: *const c_char, out: *mut c_char, size: usize) -> i32;
    fn studyAppIcon(path: *const c_char, out: *mut c_char, size: usize) -> i32;
    fn studyInstalledBundleId(path: *const c_char, out: *mut c_char, size: usize) -> i32;
    fn studyDefault(out: *mut c_char, size: usize) -> i32;
    fn studyIdentity(pid: i32, out: *mut c_char, size: usize) -> i32;
    fn studyRunningAppLocation(pid: i32, out: *mut c_char, size: usize) -> i32;
    fn studyPickApplication(out: *mut c_char, size: usize) -> i32;
    fn studyProfilePid(bundle: *const c_char, profile_argument: *const c_char) -> i32;
    fn studyFront() -> i32;
    fn studyAccessibilityAllowed() -> i32;
    fn studyOpenAccessibilitySettings() -> i32;
    fn studyActivate(pid: i32) -> i32;
    fn studyMinimize(pid: i32) -> i32;
    fn studyMinimizeOpen(bundle: *const c_char, exempt: i32) -> i32;
}
fn read(f: impl FnOnce(*mut c_char, usize) -> i32) -> Option<String> {
    let mut bytes = [0 as c_char; 4096];
    (f(bytes.as_mut_ptr(), bytes.len()) != 0).then(|| {
        unsafe { CStr::from_ptr(bytes.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    })
}
pub fn guard_menu_quit() { unsafe { studyGuardMenuQuit() } }
pub fn support() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(|p| PathBuf::from(p).join("Library/Application Support"))
        .ok_or_else(|| io::Error::other("Home directory unavailable"))
}

pub fn install_desktop_shortcut(root: &Path) {
    let (Ok(executable), Some(home)) = (std::env::current_exe(), std::env::var_os("HOME")) else {
        return;
    };
    create_desktop_shortcut(root, &executable, Path::new(&home));
}

fn create_desktop_shortcut(root: &Path, executable: &Path, home: &Path) {
    if !executable.ends_with("Contents/MacOS/study-assistant") {
        return;
    }
    let Some(bundle) = executable.ancestors().nth(3) else {
        return;
    };
    if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return;
    }
    let Some(location) = bundle.parent() else {
        return;
    };
    if location != Path::new("/Applications") && location != home.join("Applications") {
        return;
    }
    // Attempt only once, including when Desktop access is denied or the user later removes it.
    if fs::File::create_new(root.join("desktop-shortcut-attempted")).is_err() {
        return;
    }
    let desktop = home.join("Desktop");
    if desktop
        .join("Study Assistant")
        .symlink_metadata()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        // symlink fails atomically if a file, application or alias already owns this name.
        let _ = std::os::unix::fs::symlink(bundle, desktop.join("Academic Enhancement Wizard.app"));
    }
}
pub fn app(bundle: &str) -> Option<PathBuf> {
    let id = CString::new(bundle).ok()?;
    read(|p, n| unsafe { studyAppPath(id.as_ptr(), p, n) }).map(PathBuf::from)
}
pub fn icon_png(path: &str) -> Option<String> {
    let path = CString::new(path).ok()?;
    let mut bytes = [0 as c_char; 16384];
    (unsafe { studyAppIcon(path.as_ptr(),bytes.as_mut_ptr(),bytes.len()) } != 0)
        .then(|| unsafe { CStr::from_ptr(bytes.as_ptr()) }.to_string_lossy().into_owned())
}
pub fn installed_bundle_id(path: &str) -> Option<String> {
    let path = CString::new(path).ok()?;
    read(|p,n| unsafe { studyInstalledBundleId(path.as_ptr(),p,n) })
}
pub fn default_browser() -> Option<String> {
    read(|p, n| unsafe { studyDefault(p, n) })
}
pub fn identity(pid: u32) -> Option<String> {
    read(|p, n| unsafe { studyIdentity(pid as i32, p, n) })
}
pub fn pick_application() -> io::Result<Option<PathBuf>> {
    let mut bytes = [0 as c_char; 4096];
    match unsafe { studyPickApplication(bytes.as_mut_ptr(), bytes.len()) } {
        0 => Ok(None),
        1 => {
            let value = unsafe { CStr::from_ptr(bytes.as_ptr()) }.to_str()
                .map_err(|_| io::Error::other("The application path could not be read."))?;
            Ok(Some(PathBuf::from(value)))
        }
        _ => Err(io::Error::other("Choose a runnable application other than Academic Enhancement Wizard.")),
    }
}
pub fn profile_pid(bundle: &str, profile_argument: &std::ffi::OsStr) -> Option<u32> {
    let bundle = CString::new(bundle).ok()?;
    let argument = CString::new(profile_argument.as_encoded_bytes()).ok()?;
    let pid = unsafe { studyProfilePid(bundle.as_ptr(), argument.as_ptr()) };
    (pid > 0).then_some(pid as u32)
}
pub fn activate(pid: u32) -> bool {
    pid != 0 && unsafe { studyActivate(pid as i32) } != 0
}
pub fn accessibility_allowed() -> bool {
    unsafe { studyAccessibilityAllowed() != 0 }
}
pub fn open_accessibility_settings() -> bool {
    unsafe { studyOpenAccessibilitySettings() != 0 }
}
pub const CATALOG: &[(&str, &str)] = &[
    ("com.google.Chrome", "chrome.exe"),
    ("org.mozilla.firefox", "firefox.exe"),
    ("io.gitlab.librewolf-community", "librewolf.exe"),
    ("com.microsoft.edgemac", "msedge.exe"),
    ("com.brave.Browser", "brave.exe"),
    ("com.operasoftware.Opera", "opera.exe"),
    ("com.vivaldi.Vivaldi", "vivaldi.exe"),
    ("com.valvesoftware.steam", "steam.exe"),
    ("com.epicgames.EpicGamesLauncher", "epicgameslauncher.exe"),
    ("net.battle.app", "battle.net.exe"),
    ("com.mojang.minecraftlauncher", "minecraftlauncher.exe"),
    ("com.roblox.RobloxPlayer", "robloxplayerbeta.exe"),
    ("com.hnc.Discord", "discord.exe"),
    ("ru.keepcoder.Telegram", "telegram.exe"),
    ("org.whispersystems.signal-desktop", "signal.exe"),
    ("net.whatsapp.WhatsApp", "whatsapp.exe"),
    ("com.spotify.client", "spotify.exe"),
    ("com.anthropic.claudefordesktop", "claude.exe"),
    ("com.openai.chat", "chatgpt.exe"),
    ("com.tinyspeck.slackmacgap", "slack.exe"),
    ("com.microsoft.teams2", "ms-teams.exe"),
    ("us.zoom.xos", "zoom.exe"),
    ("org.videolan.vlc", "vlc.exe"),
    ("com.microsoft.Outlook", "outlook.exe"),
    ("com.microsoft.Word", "winword.exe"),
    ("com.microsoft.Excel", "excel.exe"),
    ("com.microsoft.Powerpoint", "powerpnt.exe"),
];
pub fn catalog_id(bundle: &str) -> Option<&'static str> {
    CATALOG
        .iter()
        .find(|(b, _)| b.eq_ignore_ascii_case(bundle))
        .map(|(_, id)| *id)
        .or_else(|| crate::product(bundle).filter(|(_,_,id)| !id.ends_with(".exe")).map(|(_,_,id)| id))
}
#[derive(Default)]
pub struct ForegroundGuard {
    failed: Option<u32>,
}
impl ForegroundGuard {
    pub fn minimize_open(
        &mut self,
        apps: &[String],
        exempt: u32,
        active: impl Fn() -> bool,
    ) -> Option<String> {
        self.failed = None;
        let mut failure = None;
        let products = CATALOG.iter().copied().filter(|(_, id)| apps.iter().any(|app| app == id));
        let files = apps.iter().filter(|app| Path::new(app).is_absolute())
            .map(|app| (app.as_str(), app.as_str()));
        let bundles = apps.iter().filter(|id| !Path::new(id).is_absolute() && !id.ends_with(".exe") && catalog_id(id).is_some())
            .map(|id| (id.as_str(), id.as_str()));
        for (target, id) in products.chain(files).chain(bundles) {
            if !active() {
                break;
            }
            let Ok(target) = CString::new(target) else { continue };
            if unsafe { studyMinimizeOpen(target.as_ptr(), exempt as i32) } == 0 {
                failure.get_or_insert_with(|| id.to_owned());
            }
        }
        failure
    }
    pub fn sample_except(
        &mut self,
        apps: &[String],
        exempt: u32,
        active: impl FnOnce() -> bool,
    ) -> Option<(String, bool)> {
        let pid = unsafe { studyFront() } as u32;
        if self.failed != Some(pid) {
            self.failed = None;
        }
        if pid == 0 || pid == exempt || self.failed == Some(pid) {
            return None;
        }
        let catalog = identity(pid).as_deref().and_then(catalog_id);
        let selected = if let Some(id) = catalog.filter(|id| apps.iter().any(|a| a == id)) {
            id.to_owned()
        } else if apps.iter().any(|id| Path::new(id).is_absolute()) {
            let path = read(|p, n| unsafe { studyRunningAppLocation(pid as i32, p, n) })?;
            apps.iter().find(|id| **id == path)?.clone()
        } else {
            return None;
        };
        if !active() {
            return None;
        }
        let ok = unsafe { studyMinimize(pid as i32) } != 0;
        if !ok {
            self.failed = Some(pid);
        }
        Some((selected, ok))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_app_creates_shortcut_once_and_preserves_existing_desktop_items() {
        let dir = std::env::temp_dir().join(format!("study-shortcut-{}", std::process::id()));
        let root = dir.join("Support");
        let desktop = dir.join("Desktop");
        fs::create_dir(&dir).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&desktop).unwrap();
        let link = desktop.join("Academic Enhancement Wizard.app");
        let bundle = dir.join("Applications/Academic Enhancement Wizard.app");
        let executable = bundle.join("Contents/MacOS/study-assistant");
        let marker = root.join("desktop-shortcut-attempted");
        create_desktop_shortcut(
            &root,
            &dir.join("Downloads/Academic Enhancement Wizard.app/Contents/MacOS/study-assistant"),
            &dir,
        );
        assert!(!marker.exists());
        create_desktop_shortcut(&root, &executable, &dir);
        assert_eq!(fs::read_link(&link).unwrap(), bundle);
        fs::remove_file(&link).unwrap();
        create_desktop_shortcut(&root, &executable, &dir);
        assert!(link.symlink_metadata().is_err());
        fs::remove_file(marker).unwrap();
        fs::write(&link, "existing shortcut").unwrap();
        create_desktop_shortcut(&root, &executable, &dir);
        assert_eq!(fs::read_to_string(link).unwrap(), "existing shortcut");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn mac_bundle_ids_map_only_to_known_products() {
        let mut bundles = std::collections::HashSet::new();
        for (bundle, key) in CATALOG {
            assert!(bundles.insert(bundle.to_lowercase()));
            assert!(crate::product(key).is_some());
            assert_eq!(catalog_id(&bundle.to_uppercase()), Some(*key));
        }
        assert_eq!(catalog_id("com.apple.systempreferences"), None);
    }
}
