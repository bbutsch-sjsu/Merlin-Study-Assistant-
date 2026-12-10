pub const PRODUCT_CATALOG: &str = include_str!("../catalog/products.txt");

pub fn products() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    PRODUCT_CATALOG.lines().filter_map(|line| {
        let mut fields = line.split('|');
        Some((fields.next()?, fields.next()?, fields.next()?))
    })
}

pub fn product(exe: &str) -> Option<(&'static str, &'static str, &'static str)> {
    products().find_map(|(name, category, aliases)| {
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
