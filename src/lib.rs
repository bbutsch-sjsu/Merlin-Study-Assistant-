pub const PRODUCT_CATALOG: &str = include_str!("../catalog/products.txt");

pub fn products() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    PRODUCT_CATALOG.lines().filter_map(|line| {
        let mut fields = line.split('|');
        Some((fields.next()?, fields.next()?, fields.next()?))
    }).chain(platform_products()).chain(game_products())
}

pub fn platform_products() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    #[cfg(target_os = "macos")]
    let data = include_str!("../catalog/apps/macos.tsv");
    #[cfg(not(target_os = "macos"))]
    let data = include_str!("../catalog/apps/windows.tsv");
    data.lines().filter_map(|line| {
        let mut f = line.split('\t');
        Some((f.next()?, f.next()?, f.next()?))
    })
}

pub fn product(exe: &str) -> Option<(&'static str, &'static str, &'static str)> {
    type Row = (&'static str, &'static str, &'static str);
    static INDEX: std::sync::OnceLock<std::collections::HashMap<String, Row>> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = std::collections::HashMap::new();
        for (name, category, aliases) in products() {
            let id = aliases.split(',').next().unwrap();
            for alias in aliases.split(',') {
                index.entry(alias.to_ascii_lowercase()).or_insert((name, category, id));
            }
        }
        index
    }).get(&exe.to_ascii_lowercase()).copied()
}
#[cfg(windows)]
#[path = "desktop/windows_guard.rs"]
mod windows_guard;
#[cfg(windows)]
pub use windows_guard::{ForegroundGuard, AnimalCrossingGuard};
#[cfg(target_os = "macos")]
#[path = "desktop/macos.rs"]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::ForegroundGuard;
#[path = "desktop/browser.rs"]
pub mod study_browser;

#[cfg(windows)]
#[path = "desktop/steam.rs"]
pub mod steam;
fn game_products() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    #[cfg(windows)]
    return steam::data().titles.iter().map(|(&id,&name)| (name, "Game", id));
    #[cfg(not(windows))]
    std::iter::empty()
}
