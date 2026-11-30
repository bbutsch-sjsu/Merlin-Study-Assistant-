pub const APPS: &[&str] = &[
    "firefox.exe",
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "opera.exe",
    "discord.exe",
    "spotify.exe",
    "steam.exe",
];

pub fn product(exe: &str) -> Option<(&'static str, &'static str, &'static str)> {
    include_str!("../catalog/products.txt")
        .lines()
        .find_map(|line| {
            let mut fields = line.split('|');
            let name = fields.next()?;
            let category = fields.next()?;
            let aliases = fields.next()?;
            if aliases.split(',').any(|a| a.eq_ignore_ascii_case(exe)) {
                Some((name, category, aliases.split(',').next()?))
            } else {
                None
            }
        })
}

#[cfg(windows)]
#[path = "desktop/windows_guard.rs"]
mod windows_guard;
#[cfg(windows)]
pub use windows_guard::ForegroundGuard;
#[cfg(target_os = "macos")]
#[path = "desktop/macos.rs"]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::ForegroundGuard;
#[path = "desktop/browser.rs"]
pub mod study_browser;
