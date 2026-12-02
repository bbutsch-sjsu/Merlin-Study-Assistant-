use std::{
    ffi::{CStr, CString, c_char},
    io,
    path::PathBuf,
};

unsafe extern "C" {
    fn studyAppPath(bundle: *const c_char, out: *mut c_char, size: usize) -> i32;
    fn studyDefault(out: *mut c_char, size: usize) -> i32;
    fn studyIdentity(pid: i32, out: *mut c_char, size: usize) -> i32;
    fn studyProfilePid(bundle: *const c_char, profile_argument: *const c_char) -> i32;
    fn studyFront() -> i32;
    fn studyAccessibilityAllowed() -> i32;
    fn studyOpenAccessibilitySettings() -> i32;
    fn studyActivate(pid: i32) -> i32;
    fn studyMinimize(pid: i32) -> i32;
}
fn read(f: impl FnOnce(*mut c_char, usize) -> i32) -> Option<String> {
    let mut bytes = [0 as c_char; 4096];
    (f(bytes.as_mut_ptr(), bytes.len()) != 0).then(|| {
        unsafe { CStr::from_ptr(bytes.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    })
}
pub fn support() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(|p| PathBuf::from(p).join("Library/Application Support"))
        .ok_or_else(|| io::Error::other("Home directory unavailable"))
}
pub fn app(bundle: &str) -> Option<PathBuf> {
    let id = CString::new(bundle).ok()?;
    read(|p, n| unsafe { studyAppPath(id.as_ptr(), p, n) }).map(PathBuf::from)
}
pub fn default_browser() -> Option<String> {
    read(|p, n| unsafe { studyDefault(p, n) })
}
pub fn identity(pid: u32) -> Option<String> {
    read(|p, n| unsafe { studyIdentity(pid as i32, p, n) })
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
];
pub fn catalog_id(bundle: &str) -> Option<&'static str> {
    CATALOG
        .iter()
        .find(|(b, _)| b.eq_ignore_ascii_case(bundle))
        .map(|(_, id)| *id)
}
#[derive(Default)]
pub struct ForegroundGuard {
    failed: Option<u32>,
}
impl ForegroundGuard {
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
        let id = catalog_id(&identity(pid)?)?;
        if !apps.iter().any(|a| a == id) || !active() {
            return None;
        }
        let ok = unsafe { studyMinimize(pid as i32) } != 0;
        if !ok {
            self.failed = Some(pid);
        }
        Some((id.into(), ok))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
