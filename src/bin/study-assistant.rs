#![windows_subsystem = "windows"]
#[path = "../desktop/app_picker.rs"]
mod app_picker;
#[path = "../desktop/discovery.rs"]
mod discovery;
#[path = "../desktop/site_catalog.rs"]
mod site_catalog;
use std::collections::BTreeMap;
use discovery::Program;
use serde::{Deserialize, Serialize};
use serde_json::json;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    cell::RefCell,
    env,
    error::Error,
    fs,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
use study_window_host::study_browser::{self, Browser, BrowserKind, Policy};
use study_window_host::ForegroundGuard;
use tao::event_loop::EventLoopProxy;
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::Theme;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, Window, WindowBuilder},
};
use url::Url;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, MB_ICONERROR, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    minutes: u16,
    developer_mode: bool,
    apps: Vec<String>,
    app_allowed: Vec<String>,

    #[serde(rename = "sites", skip_serializing)]
    legacy_sites: Option<Vec<String>>,
    domain_rules: BTreeMap<String, bool>,
    page_rules: BTreeMap<String, bool>,
    youtube_cleanup: bool,
    reddit_cleanup: bool,
    x_cleanup: bool,
    discord_cleanup: bool,
    theme: String,
    browser: Option<BrowserKind>,
    debloat: bool,
    remember_tabs: bool,
    blur_timer: bool,
    brown_noise: bool,
    noise_volume: u8,
    programs: Vec<Program>,

}
impl Default for Settings {
    fn default() -> Self {
        Self {
            minutes: 25,
            developer_mode: true,
            apps: vec![],
            app_allowed: vec![],

            legacy_sites: None,
            domain_rules: BTreeMap::new(),
            page_rules: BTreeMap::new(),
            youtube_cleanup: true,
            reddit_cleanup: true,
            x_cleanup: true,
            discord_cleanup: true,
            theme: "system".into(),
            browser: Some(BrowserKind::Firefox),
            debloat: true,
            remember_tabs: false,
            blur_timer: true,
            brown_noise: false,
            noise_volume: 25,
            programs: vec![],

        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Action {
    Ready,
    Drag,
    Minimize,
    Maximize,
    Close,
    BeginQuitHold,
    CancelQuitHold,
    DismissQuit,
    ConfirmQuit,
    DeveloperQuit,
    DeveloperMode { enabled: bool },
    Start { minutes: u16 },
    Pause,
    #[cfg(target_os = "macos")]
    AccessibilitySettings,
    End,
    DismissCompletion,
    SelectApp { id: String, enabled: bool, revision: u64 },
    PickApp,
    RemoveCustomApp { id: String },
    OpenCatalog,
    SiteRule { address: String, scope: String, blocked: Option<bool> },
    SiteCleanup { site: String, enabled: bool },
    AddLinks { urls: Vec<String> },
    RemoveLink { url: String },
    Open,
    Theme { theme: String },
    ImportPasswords,
    ResetProfile,
    InstallFirefox,
    Debloat { enabled: bool },
    RememberTabs { enabled: bool },
    BlurTimer { enabled: bool },
    BrownNoise { enabled: bool, volume: u8 },
    AppsOpened,
    RecommendApps,
    Scan,

}
enum UiEvent {
    Command(Action),
    Scanned(Result<BTreeMap<String,String>, String>, Vec<String>),
    AppIcons(BTreeMap<String,String>),
    FirefoxInstalled(std::io::Result<Browser>),
    AppPicked(std::io::Result<Option<Program>>),
}

struct Session {
    settings: Settings,
    id: u64,
    temporary_links: Vec<String>,
    deadline: Option<Instant>,
    paused: bool,
    done: bool,
}
impl Session {
    fn finish_if_due(&mut self) -> bool {
        if self.deadline.is_none() || self.left() > 0 {
            return false;
        }
        self.deadline = None;
        self.temporary_links.clear();
        self.done = true;
        self.paused = false;
        true
    }
    fn left(&self) -> u64 {
        self.deadline.map_or(0, |d| {
            d.saturating_duration_since(Instant::now())
                .as_millis()
                .div_ceil(1000) as u64
        })
    }
}
fn apply_detected_defaults(settings: &mut Settings, installed: &[String], restore: bool) -> bool {
    let mut changed = false;
    for id in installed.iter().filter(|id| discovery::suggest_minimize(id)).cloned() {
        if restore { settings.app_allowed.retain(|v| v != &id); }
        if !settings.app_allowed.contains(&id) && !settings.apps.contains(&id) {
            settings.apps.push(id);
            changed = true;
        }
    }
    changed
}

fn migrate_app_choices(settings: &mut Settings) {
    let mut selected = Vec::new();
    for id in &settings.apps {
        if let Some(custom) = settings.programs.iter().find(|p| p.category == "Custom" && p.id == *id) {
            if app_picker::is_custom(custom) { selected.push(custom.id.clone()); }
            continue;
        }
        if discovery::catalog_contains(id) { selected.push(id.clone()); continue; }
        // Older builds stored executable names, aliases, or installed paths.
        if let Some((_, _, canonical)) = std::path::Path::new(id).file_name()
            .and_then(|name| name.to_str()).and_then(study_window_host::product)
        {
            selected.push(canonical.to_owned());
        }
    }
    selected.sort();
    selected.dedup();
    settings.apps = selected;
    settings.programs.retain(app_picker::is_custom);
    settings.programs.sort_by(|a, b| a.id.cmp(&b.id));
    settings.programs.dedup_by(|a, b| a.id == b.id);
}

fn suggested_break(minutes: u16) -> u16 {
    ((minutes + 1) / 3).clamp(1, 30)
}
fn migrate_site_rules(settings: &mut Settings) {
    let Some(old) = settings.legacy_sites.take() else { return };
    // A previous install serialized its four shipping defaults just like personal choices.
    let previous = ["tiktok.com", "instagram.com", "x.com", "twitch.tv"];
    if old.len() == previous.len() && previous.iter().all(|d| old.iter().any(|s| s == d)) {
        return;
    }
    for host in previous {
        if !old.iter().any(|s| s == host) {
            settings.domain_rules.entry(host.into()).or_insert(false);
        }
    }
    for host in old.iter().filter_map(|s| site_catalog::domain(s)) {
        settings.domain_rules.entry(host).or_insert(true);
    }
}
fn temporary_page(text: &str) -> Option<String> {
    let text = text.trim();
    if !text.contains("://") || text.contains(char::is_whitespace) || text.contains('\\') {
        return None;
    }
    let mut url = Url::parse(text).ok()?;
    if !matches!(url.scheme(), "https" | "http") || url.host_str()?.contains('*')
        || !url.username().is_empty() || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    Some(url.into())
}
const MAX_SESSION_MINUTES: u16 = 30 * 24 * 60;
const QUIT_DELAY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct QuitGuard { open: bool, since: Option<Instant> }
impl QuitGuard {
    fn allowed(&self, now: Instant, bypass: bool) -> bool {
        self.open && (bypass || self.since.is_some_and(|t| now.saturating_duration_since(t) >= QUIT_DELAY))
    }
}
struct App {
    quit: QuitGuard,
    _instance_lock: fs::File,
    window: Window,
    ui: WebView,
    browsers: Vec<Browser>,
    installing_firefox: bool,
    picking_app: bool,

    proxy: EventLoopProxy<UiEvent>,
    inventory: discovery::Inventory,
    policy: Option<Policy>,
    effective_domains: (Vec<String>, Vec<String>),
    browser_pid: u32,
    next_presence: Instant,
    launched_pid: u32,
    firefox_launch: Option<Instant>,
    session: Rc<RefCell<Session>>,
    path: PathBuf,
    guard: ForegroundGuard,
    app_controls_available: bool,
    minimize_open_pending: bool,
    last_second: Option<u64>,
}
impl App {
    fn render(&mut self) {
        let session = self.session.borrow();
        let left = session.left();
        let label = if left == 0 {
            if session.done {
                "Session complete."
            } else {
                ""
            }
        } else if session.paused {
            "App controls paused. Your study timer is running."
        } else {
            "Study session in progress."
        };
        let completed = session.done.then(|| {
            let minutes = session.settings.minutes;
            json!({"minutes": minutes, "breakMinutes": suggested_break(minutes)})
        });
        let _ = self.ui.evaluate_script(&format!(
            "window.sessionState?.({left},{},{},{})",
            session.paused,
            json!(label),
            json!(completed)
        ));
        self.last_second = Some(left);
    }
    fn notice(&self, text: &str) {
        let _ = self
            .ui
            .evaluate_script(&format!("window.notice?.({})", json!(text)));
    }
    fn links_ui(&self, message: &str, clear_input: bool) {
        let _ = self.ui.evaluate_script(&format!(
            "window.showTemporaryLinks?.({}, {}, {})",
            json!(self.session.borrow().temporary_links), json!(message), clear_input
        ));
    }
    fn persist(&self) -> bool {
        let result = (|| -> std::io::Result<()> {
            study_browser::atomic(&self.path, &serde_json::to_vec(&self.session.borrow().settings)?)
        })();
        if result.is_err() {
            self.notice("Your settings could not be saved.")
        }
        result.is_ok()
    }
    fn write_policy(&mut self) {
        let session = self.session.borrow();
        let end = if session.left() == 0 {
            0
        } else {
            self.policy
                .as_ref()
                .filter(|p| p.end > 0)
                .map_or_else(|| study_browser::epoch() + session.left(), |p| p.end)
        };
        let mut policy = Policy {
            policy_revision: self.policy.as_ref().map_or(0, |p| p.policy_revision),
            end,
            session_id: if end > 0 { session.id } else { 0 },
            sites: if end > 0 { self.effective_domains.0.clone() } else { Vec::new() },
            allowed_domains: if end > 0 { self.effective_domains.1.clone() } else { Vec::new() },
            allowed_pages: session.settings.page_rules.iter().filter(|(_, b)| !**b).map(|(p, _)| p.clone()).collect(),
            blocked_pages: session.settings.page_rules.iter().filter(|(_, b)| **b).map(|(p, _)| p.clone()).collect(),
            youtube_cleanup: session.settings.youtube_cleanup,
            reddit_cleanup: session.settings.reddit_cleanup,
            x_cleanup: session.settings.x_cleanup,
            discord_cleanup: session.settings.discord_cleanup,
            debloat: session.settings.debloat,
            temporary_links: if end > 0 { session.temporary_links.clone() } else { Vec::new() },
        };
        if self.policy.as_ref() != Some(&policy) {
            policy.policy_revision = if end > 0 { policy.policy_revision + 1 } else { 0 };
            if study_browser::atomic(
                &self.path.with_file_name("study-profile-policy.json"),
                &serde_json::to_vec(&policy).unwrap(),
            )
            .is_ok()
            {
                self.policy = Some(policy)
            } else {
                self.notice("Could not sync browser rules.")
            }
        }
    }
    fn launch(&mut self) {
        // Let the in-flight Firefox process acquire the profile lock before another open request.
        if self.firefox_launch.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            return;
        }
        match self.browser() {
            // On macOS a Chromium launch can hand off to an existing profile and exit.
            // Resolve that profile in Browser::launch instead of activating the cached PID.
            Some(b) if b.kind != BrowserKind::Firefox && (!cfg!(target_os = "macos") || b.kind.gecko())
                && study_browser::show(self.launched_pid) => return,
            Some(b) => match b.launch(self.path.parent().unwrap()) {
                Ok(pid) => {
                    let now = Instant::now();
                    self.firefox_launch = (b.kind == BrowserKind::Firefox).then_some(now);
                    self.launched_pid = pid;
                    self.next_presence = now;
                    self.browser_ui();
                }
                Err(e) => self.notice(&e.to_string()),
            },
            None if self.session.borrow().settings.browser == Some(BrowserKind::Firefox) =>
                self.notice("Choose Set up Firefox to open your study profile."),
            None => self.notice("Choose a supported study browser in Settings.")
        }
    }
    fn browser(&self) -> Option<&Browser> {
        self.browsers.iter().find(|b| b.kind == BrowserKind::Firefox)
    }
    fn browser_ui(&self) {
        let browser = self.browser();
        let filters_path = browser.and_then(|b| {
            study_browser::assets()
                .ok()
                .map(|assets| b.kind.filters_setup_path(&assets))
        });
        let _ = self.ui.evaluate_script(&format!(
            "window.restoreBrowserSettings({}, {}, {}, {}, {})",
            json!(browser.map(|b| b.kind.name())), json!(filters_path), self.installing_firefox,
            self.path.parent().unwrap().join("Profiles/Firefox").is_dir(),
            json!(self.path.parent().unwrap().join("Profiles/Firefox"))
        ));
    }
    fn install_firefox(&mut self) {
        if self.installing_firefox || (self.session.borrow().left() > 0
            && self.session.borrow().settings.browser != Some(BrowserKind::Firefox)) {
            return;
        }
        self.installing_firefox = true;
        self.browser_ui();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(UiEvent::FirefoxInstalled(Browser::install_firefox()));
        });
    }
    fn settings_ui(&self) {
        let _ = self.ui.evaluate_script(&format!(
            "window.restoreSettings({})",
            json!(self.session.borrow().settings)
        ));
        self.inventory_ui();
        self.browser_ui();
    }
    fn inventory_ui(&self) {
        let pinned = self.session.borrow().settings.programs.iter().map(|p|p.id.clone()).collect::<std::collections::HashSet<_>>();
        let installed: std::collections::HashSet<_> = self.inventory.installed.iter().flatten().collect();
        let _ = self.ui.evaluate_script(&format!(
            "window.appInventory({}, {}, {}, {}, {}, {}, {})",
            json!(discovery::catalog().iter().filter(|p| pinned.contains(p.id) || installed.iter().any(|id| id.as_str()==p.id)).collect::<Vec<_>>()),
            json!(self.inventory.installed),
            self.inventory.scanning,
            json!(self.inventory.error),
            json!(self.inventory.installed.as_deref().unwrap_or_default().iter().filter(|id| discovery::suggest_minimize(id)).collect::<Vec<_>>()),
            json!(self.inventory.installed.iter().flatten().filter_map(|s| app_picker::from_scanned(s)).collect::<Vec<_>>()),
            json!(self.inventory.console_tools),
        ));
    }
    fn scan_apps(&mut self, refresh: bool) {
        if !self.inventory.begin(refresh) {
            return;
        }
        self.inventory_ui();
        let proxy = self.proxy.clone();
        let custom = self.session.borrow().settings.programs.clone();
        std::thread::spawn(move || {
            let result = discovery::scan().map(|mut paths| {
                // Older manual picks used exact paths. Keep their rule authoritative for that installation.
                for p in &custom {
                    if !std::path::Path::new(&p.id).is_absolute() { continue; }
                    let registered = paths.iter().find(|(id,path)| discovery::catalog_contains(id) && app_picker::from_scanned(path).is_some_and(|v|v.id == p.id)).map(|(id,_)|id.clone());
                    if let Some(id) = registered { paths.remove(&id); paths.insert(p.path.clone(),p.path.clone()); }
                }
                paths
            }).map_err(|_| "Could not read the local app inventory. Try scanning again.".to_owned());
            let mut paths = result.as_ref().cloned().unwrap_or_default();
            #[cfg(windows)]
            let tools = paths.iter().filter(|(id,path)| !discovery::catalog_contains(id) && discovery::console_program(path))
                .map(|(id,_)| id.to_lowercase()).collect();
            #[cfg(not(windows))]
            let tools = Vec::new();
            let _ = proxy.send_event(UiEvent::Scanned(result, tools));
            paths.extend(custom.into_iter().map(|p| (p.id,p.path)));
            if !paths.is_empty() { let _ = proxy.send_event(UiEvent::AppIcons(discovery::icons(&paths))); }
        });
    }
    fn pick_app(&mut self) {
        if self.picking_app { return; }
        self.picking_app = true;
        let _ = self.ui.evaluate_script("window.appPickerBusy(true)");
        let proxy = self.proxy.clone();
        #[cfg(windows)]
        let owner = self.window.hwnd();
        #[cfg(target_os = "macos")]
        let owner = 0;
        std::thread::spawn(move || {
            let result = app_picker::pick(owner);
            let paths = result.as_ref().ok().and_then(|p|p.as_ref()).map(|p| BTreeMap::from([(p.id.clone(),p.path.clone())]));
            let _ = proxy.send_event(UiEvent::AppPicked(result));
            if let Some(paths) = paths { let _ = proxy.send_event(UiEvent::AppIcons(discovery::icons(&paths))); }
        });
    }
    fn update_custom_app(&mut self, id: String, program: Option<Program>) {
        let adding = program.is_some();
        let mut session = self.session.borrow_mut();
        let settings = &mut session.settings;
        if !adding && !settings.programs.iter().any(|p| p.id == id) { return; }
        settings.programs.retain(|p| p.id != id);
        settings.apps.retain(|a| *a != id);
        settings.app_allowed.retain(|v| v != &id);
        if !adding && discovery::suggest_minimize(&id) { settings.app_allowed.push(id.clone()); }
        if let Some(program) = program {
            settings.programs.push(program);
            settings.apps.push(id);
        }
        let _ = self.ui.evaluate_script(&format!(
            "window.customAppsChanged({}, {}, {})",
            json!(settings.programs), json!(settings.apps), adding
        ));
        drop(session);
        self.inventory_ui();
        self.guard = Default::default();
        self.minimize_open_pending = true;
        self.persist();
    }
    fn choose_browser(&mut self, browser: Option<BrowserKind>) {
        if self.session.borrow().left() > 0 {
            self.notice("End the study session before changing browsers.");
        } else if browser.is_some_and(|kind| !self.browsers.iter().any(|b| b.kind == kind)) {
            self.notice("That study browser is unavailable.");
        } else {
            let previous = self.browser().map(|b| b.kind);
            self.session.borrow_mut().settings.browser = browser;
            if self.browser().map(|b| b.kind) != previous {
                self.launched_pid = 0;
                self.firefox_launch = None;
                self.browser_pid = 0;
                self.next_presence = Instant::now();
            }
            self.persist();
        }
        self.browser_ui();
    }
    fn set_site_rule(&mut self, address: &str, scope: &str, blocked: Option<bool>) {
        let key = match scope {
            "domain" => site_catalog::domain(address),
            "page" if site_catalog::domain(address).is_some() && !address.contains("://") =>
                temporary_page(&format!("https://{}", address.trim())),
            "page" => temporary_page(address),
            _ => None,
        };
        let Some(key) = key else {
            let _ = self.ui.evaluate_script("window.studySites.message('Enter a valid HTTP or HTTPS address without sign-in credentials.')");
            return;
        };
        let mut session = self.session.borrow_mut();
        let settings = &mut session.settings;
        let rules = if scope == "domain" { &mut settings.domain_rules } else { &mut settings.page_rules };
        if let Some(blocked) = blocked {
            rules.insert(key.clone(), blocked);
        } else {
            rules.remove(&key);
        }
        if scope == "domain" {
            self.effective_domains = site_catalog::effective_domains(&settings.domain_rules);
        }
        drop(session);
        let saved = self.persist();
        let _ = self.ui.evaluate_script(&format!(
            "window.studySites.changed({}, {}, {}, {})", json!(key), json!(scope), json!(blocked), saved
        ));
    }
    fn command(&mut self, action: Action) {
        if self.session.borrow_mut().finish_if_due() {
            self.links_ui("", false);
            self.write_policy();
        }
        match action {
            Action::DeveloperMode { enabled } => {
                self.session.borrow_mut().settings.developer_mode = enabled;
                self.persist();
            }
            Action::Ready => {
                self.settings_ui();
                self.links_ui("", false);
                self.next_presence = Instant::now();
            }
            Action::Start { minutes }
                if (1..=MAX_SESSION_MINUTES).contains(&minutes) && self.session.borrow().left() == 0 =>
            {
                {
                    let mut s = self.session.borrow_mut();
                    s.settings.minutes = minutes;
                    s.id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default().as_millis() as u64;
                    s.deadline = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
                    s.done = false;
                    s.paused = false;
                }
                self.guard = Default::default();
                self.minimize_open_pending = true;
                self.persist();
                self.write_policy();
                self.scan_apps(false);
                self.launch();
            }
            Action::End => {
                let mut s = self.session.borrow_mut();
                if s.deadline.take().is_some() {
                    s.paused = false;
                    s.temporary_links.clear();
                }
                drop(s);
                self.links_ui("", true);
            }
            Action::AddLinks { urls } => {
                let pages: Option<Vec<_>> = urls.iter().map(|url| temporary_page(url)).collect();
                if let Some(pages) = pages.filter(|pages| !pages.is_empty()) {
                    let mut session = self.session.borrow_mut();
                    let before = session.temporary_links.len();
                    for page in pages {
                        if !session.temporary_links.contains(&page) {
                            session.temporary_links.push(page);
                        }
                    }
                    let count = session.temporary_links.len() - before;
                    drop(session);
                    let message = match count {
                        0 => "Already on the list.".to_owned(),
                        1 => "Added one page.".to_owned(),
                        n => format!("Added {n} pages."),
                    };
                    self.links_ui(&message, true);
                } else {
                    self.links_ui("Enter a full http:// or https:// page link without login credentials.", false);
                }
            }
            Action::RemoveLink { url } => {
                self.session.borrow_mut().temporary_links.retain(|page| page != &url);
                self.links_ui("Removed from temporary links.", false);
            }
            Action::DismissCompletion => self.session.borrow_mut().done = false,
            Action::Pause => {
                let mut s = self.session.borrow_mut();
                if s.left() > 0 {
                    s.paused = !s.paused;
                    self.minimize_open_pending = !s.paused;
                }
                self.guard = Default::default();
            }
            #[cfg(target_os = "macos")]
            Action::AccessibilitySettings => {
                if !study_window_host::macos::open_accessibility_settings() {
                    self.notice(
                        "Open System Settings and find Accessibility under Privacy & Security.",
                    );
                }
            }
            Action::SelectApp { id, enabled, revision } => {
                let mut s = self.session.borrow_mut();
                if enabled && !s.settings.programs.iter().any(|p| p.id == id) {
                    if let Some(program) = self.inventory.installed.iter().flatten().filter_map(|s| app_picker::from_scanned(s)).find(|p| p.id == id) {
                        s.settings.programs.push(program);
                    }
                }
                let known = discovery::catalog_contains(&id)
                    || s.settings.programs.iter().any(|p| p.id == id);
                if known {
                    s.settings.apps.retain(|a| a != &id);
                    s.settings.app_allowed.retain(|v| v != &id);
                    if enabled { s.settings.apps.push(id.clone()); }
                    else if discovery::suggest_minimize(&id) { s.settings.app_allowed.push(id.clone()); }
                }
                let programs = json!(s.settings.programs);
                drop(s);
                let saved = if known {
                    self.guard = Default::default();
                    self.minimize_open_pending = true;
                    self.persist()
                } else { false };
                let _ = self.ui.evaluate_script(&format!(
                    "window.appChoiceChanged({}, {}, {}, {}, {})", json!(id), known && enabled, revision, saved, programs
                ));
            }
            Action::OpenCatalog => {
                let _ = self.ui.evaluate_script(&format!(
                    "window.studySites.load({})", json!(site_catalog::entries())
                ));
            }
            Action::SiteRule { address, scope, blocked } => {
                self.set_site_rule(&address, &scope, blocked);
            }
            Action::SiteCleanup { site, enabled } => {
                let mut session = self.session.borrow_mut();
                match site.as_str() {
                    "youtube" => session.settings.youtube_cleanup = enabled,
                    "reddit" => session.settings.reddit_cleanup = enabled,
                    "x" => session.settings.x_cleanup = enabled,
                    "discord" => session.settings.discord_cleanup = enabled,
                    _ => return,
                }
                drop(session);
                self.persist();
            }
            Action::PickApp => self.pick_app(),
            Action::RemoveCustomApp { id } => self.update_custom_app(id, None),
            Action::Open if self.browser().is_none()
                && self.session.borrow().settings.browser == Some(BrowserKind::Firefox) => self.install_firefox(),
            Action::Open => self.launch(),
            Action::Theme { theme } if ["dark", "light", "system"].contains(&theme.as_str()) => {
                self.window.set_theme(theme_value(&theme));
                self.session.borrow_mut().settings.theme = theme;
                self.persist();
            }
            Action::ResetProfile => {
                let root = self.path.parent().unwrap();
                let status = if self.session.borrow().left() > 0 {
                    "End your study session before resetting the profile.".to_string()
                } else if self.installing_firefox || self.firefox_launch.is_some() ||
                    self.browser().is_some_and(|b| b.has_live_pid(self.launched_pid)) {
                    "Close your study browser and try again.".to_string()
                } else {
                    match study_browser::reset_firefox_profile(root) {
                        Ok(()) => "Your new study profile is ready.".to_string(),
                        Err(e) => format!("Could not reset the study profile. {e}"),
                    }
                };
                self.browser_ui();
                let _ = self.ui.evaluate_script(&format!("window.profileResetStatus({})", json!(status)));
            }
            Action::ImportPasswords => {
                if let Some(b) = self.browser() {
                    match b.launch_page(self.path.parent().unwrap(), "about:logins") {
                        Ok(pid) => { self.launched_pid = pid; self.next_presence = Instant::now(); self.browser_ui(); }
                        Err(e) => self.notice(&e.to_string()),
                    }
                }
            }
            Action::InstallFirefox => self.install_firefox(),
            Action::BrownNoise { enabled, volume } if volume <= 100 => {
                let mut session = self.session.borrow_mut();
                session.settings.brown_noise = enabled;
                session.settings.noise_volume = volume;
                drop(session);
                self.persist();
            }
            Action::BlurTimer { enabled } => {
                self.session.borrow_mut().settings.blur_timer = enabled;
                self.persist();
            }
            Action::RememberTabs { enabled } => {
                self.session.borrow_mut().settings.remember_tabs = enabled;
                self.persist();
                if !enabled {
                    for kind in BrowserKind::ALL {
                        let path = kind.tabs_path(self.path.parent().unwrap());
                        if let Err(e) = fs::remove_file(path) {
                            if e.kind() != std::io::ErrorKind::NotFound {
                                self.notice("Could not clear saved study tabs.");
                            }
                        }
                    }
                }
            }
            Action::Debloat { enabled } => {
                self.session.borrow_mut().settings.debloat = enabled;
                self.persist();
            }
            Action::RecommendApps => {
                let mut session = self.session.borrow_mut();
                apply_detected_defaults(&mut session.settings, self.inventory.installed.as_deref().unwrap_or_default(), true);
                drop(session);
                self.guard = Default::default();
                self.minimize_open_pending = true;
                self.persist();
                self.settings_ui();
            }
            Action::AppsOpened => self.scan_apps(false),
            Action::Scan => self.scan_apps(true),
            _ => {}
        }
        self.write_policy();
        self.render();
    }
    fn tick(&mut self) {
        if Instant::now() >= self.next_presence {
            #[cfg(target_os = "macos")]
            {
                self.app_controls_available = self.session.borrow().settings.apps.is_empty()
                    || study_window_host::macos::accessibility_allowed();
                let _ = self.ui.evaluate_script(&format!(
                    "window.appControlsPermission?.({})",
                    self.app_controls_available
                ));
            }
            let root = self.path.parent().unwrap();
            let browser = self.browser();
            let missing_profile = browser.is_some_and(|b| b.kind == BrowserKind::Firefox)
                && !root.join("Profiles/Firefox").is_dir();
            let presence = browser.filter(|_| !missing_profile).and_then(|b| study_browser::presence(root, b.kind));
            let browser_pid = presence.as_ref().map_or(0, |p| p.pid);
            #[cfg(target_os = "macos")]
            let (presence, browser_pid) =
                if let Some(chromium) = browser.filter(|b| !b.kind.gecko()) {
                    // The study window must stay usable, including during first-time filter setup.
                    let browser_pid = chromium.running_chromium_pid(root).unwrap_or(0);
                    (presence.filter(|p| p.pid == browser_pid), browser_pid)
                } else {
                    (presence, browser_pid)
                };
            // The Firefox launcher can exit before the profile connects its filters.
            // Resolve the owner of the study profile before applying any window controls.
            #[cfg(target_os = "macos")]
            let chromium_closed = browser.is_some_and(|b| !b.kind.gecko()) && browser_pid == 0 && self.browser_pid != 0;
            let firefox = browser.filter(|b| b.kind == BrowserKind::Firefox);
            let browser_pid = if missing_profile { 0 } else if let Some(b) = firefox.filter(|_| browser_pid == 0 && self.launched_pid != 0) {
                if self.browser_pid != 0 && b.has_live_pid(self.browser_pid) {
                    self.browser_pid
                } else {
                    b.running_firefox_pid(root).unwrap_or(0)
                }
            } else {
                browser_pid
            };
            let is_firefox = firefox.is_some();
            #[cfg(target_os = "macos")]
            if chromium_closed { self.launched_pid = 0; }
            if is_firefox && (missing_profile || browser_pid != 0 || self.firefox_launch.is_some_and(|t| t.elapsed() > Duration::from_secs(10))) {
                self.firefox_launch = None;
            }
            if is_firefox && browser_pid == 0 && self.firefox_launch.is_none() {
                self.launched_pid = 0;
            }
            self.browser_pid = browser_pid;
            let expected = self.policy.as_ref().filter(|p| p.end > study_browser::epoch())
                .map_or((0, 0), |p| (p.session_id, p.policy_revision));
            let connected = presence.is_some_and(|p| (p.session_id, p.policy_revision) == expected);
            if self.browser_pid != 0 {
                self.launched_pid = self.browser_pid;
            }
            let _ = self.ui.evaluate_script(&format!(
                "window.browserStatus?.({}, {})",
                connected,
                self.launched_pid != 0
            ));
            self.next_presence = Instant::now() + Duration::from_secs(1);
        }
        let finished = {
            let mut s = self.session.borrow_mut();
            let finished = s.finish_if_due();
            if s.left() > 0
                && !s.paused
                && !s.settings.apps.is_empty()
                && self.app_controls_available
                && self.firefox_launch.is_none()
            {
                if self.minimize_open_pending {
                    self.minimize_open_pending = false;
                    let exempt = if self.browser_pid != 0 { self.browser_pid } else { self.launched_pid };
                    if let Some(app) = self.guard.minimize_open(&s.settings.apps, exempt, || s.left() > 0) {
                        self.notice(&format!("Could not block the {app} window."));
                    }
                }
                if let Some((app, false)) = self.guard.sample_except(
                    &s.settings.apps,
                    if self.browser_pid != 0 {
                        self.browser_pid
                    } else {
                        self.launched_pid
                    },
                    || s.left() > 0,
                ) {
                    let name =
                        study_window_host::product(&app).map_or(app.as_str(), |(name, _, _)| name);
                    self.notice(&format!("Could not block the {name} window."));
                }
            }
            finished
        };
        let left = self.session.borrow().left();
        if finished {
            self.links_ui("", true);
            self.window.request_user_attention(Some(tao::window::UserAttentionType::Informational));
        }
        if finished { self.write_policy(); }
        if finished || self.last_second != Some(left) {
            self.render()
        }
    }
}

fn theme_value(theme: &str) -> Option<Theme> {
    match theme {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}
fn run() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "macos")]
    let smoke_test = env::args_os().any(|arg| arg == "--smoke-test");
    #[cfg(target_os = "macos")]
    let root = if smoke_test {
        env::temp_dir().join(format!("study-smoke-{}", std::process::id()))
    } else {
        study_window_host::macos::support()?.join("Study Assistant")
    };
    #[cfg(windows)]
    let root =
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Windows user directory unavailable")?)
            .join("StudyAssistantPrototype/Desktop");
    fs::create_dir_all(&root)?;
    #[cfg(target_os = "macos")]
    let instance_lock = {
        let f = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("study-profile-session.lock"))?;
        match f.try_lock() {
            Ok(()) => f,
            Err(fs::TryLockError::WouldBlock) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    };
    #[cfg(windows)]
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(root.join("study-profile-session.lock"));
    #[cfg(windows)]
    let instance_lock = match lock {
        Ok(file) => file,
        Err(error) if error.raw_os_error() == Some(32) => {
            let title: Vec<u16> = "Academic Enhancement Wizard — Focus timer\0".encode_utf16().collect();
            unsafe {
                let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
                if !hwnd.is_null() {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd);
                }
            }
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    #[cfg(target_os = "macos")]
    if !smoke_test {
        study_window_host::macos::install_desktop_shortcut(&root);
    }
    let path = root.join("settings.json");
    let mut settings: Settings = fs::read(&path).ok().and_then(|bytes| {
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let legacy = value.get("apps").is_some() && value.get("app_allowed").is_none();
        let mut settings: Settings = serde_json::from_value(value).ok()?;
        if legacy {
            // Old checkboxes had no distinction between an explicit Allow and an untouched row.
            settings.app_allowed = discovery::recommendations().into_iter().filter(|id| !settings.apps.contains(id)).collect();
        }
        Some(settings)
    }).unwrap_or_default();
    // Preserve the effective choices from versions with a global cleanup switch.
    if !settings.debloat {
        settings.youtube_cleanup = false;
        settings.reddit_cleanup = false;
        settings.x_cleanup = false;
        settings.discord_cleanup = false;
        settings.debloat = true;
    }
    settings.minutes = settings.minutes.clamp(1, MAX_SESSION_MINUTES);
    settings.browser = Some(BrowserKind::Firefox);
    migrate_site_rules(&mut settings);
    let effective_domains = site_catalog::effective_domains(&settings.domain_rules);
    settings.noise_volume = settings.noise_volume.min(100);
    migrate_app_choices(&mut settings);
    let theme = theme_value(&settings.theme);
    let session = Rc::new(RefCell::new(Session {
        settings,
        id: 0,
        temporary_links: Vec::new(),
        deadline: None,
        paused: false,
        done: false,
    }));
    let events = EventLoopBuilder::<UiEvent>::with_user_event().build();
    let icon = Icon::from_rgba(
        include_bytes!("../../desktop/window-icon.rgba").to_vec(),
        48,
        48,
    )?;
    let window = WindowBuilder::new()
        .with_title("Academic Enhancement Wizard — Focus timer")
        .with_theme(theme)
        .with_window_icon(Some(icon.clone()));
    #[cfg(windows)]
    let window = window.with_taskbar_icon(Some(icon));
    let window = window
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(448, 480))
        .with_min_inner_size(LogicalSize::new(340, 290))
        .build(&events)?;
    let mut ctx = WebContext::new(Some(root.join("WebView2")));
    let bridge = events.create_proxy();
    let dashboard = if cfg!(windows) {
        "http://study.localhost/"
    } else {
        "study://localhost/"
    };
    let personal_noise = root.join("brown-noise.mp3");
    let ui = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_autoplay(true)
        .with_custom_protocol("study".into(), move |_, request| {
            let response = wry::http::Response::builder();
            if request.uri().path() == "/" {
                let html = include_str!("../../desktop/session.html")
                    .replace(
                        "{{ABOUT_WORDMARK}}",
                        include_str!("../../desktop/about-wordmark.html"),
                    )
                    .replace("{{APP_VERSION}}", env!("CARGO_PKG_VERSION"));
                return response
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::Owned(html.into_bytes()))
                    .unwrap();
            }
            if request.uri().path() == "/brown-noise.mp3" {
                let audio = match fs::read(&personal_noise) {
                    Ok(bytes) => std::borrow::Cow::Owned(bytes),
                    Err(_) => std::borrow::Cow::Borrowed(include_bytes!("../../desktop/brown-noise.mp3").as_slice()),
                };
                return response.header("Content-Type", "audio/mpeg").body(audio).unwrap();
            }
            let (response, body): (_, &[u8]) = match request.uri().path() {
                "/study-layout.css" => (
                    response.header("Content-Type", "text/css; charset=utf-8"),
                    include_bytes!("../../desktop/study-layout.css"),
                ),
                "/app-controls.js" => (
                    response.header("Content-Type", "application/javascript"),
                    include_bytes!("../../desktop/app-controls.js"),
                ),
                "/site-settings.js" => (
                    response.header("Content-Type", "application/javascript"),
                    include_bytes!("../../desktop/site-settings.js"),
                ),
                "/brown-noise.js" => (
                    response.header("Content-Type", "application/javascript"),
                    include_bytes!("../../desktop/brown-noise.js"),
                ),
                "/study-assistant-logo.png" => (
                    response.header("Content-Type", "image/png"),
                    include_bytes!("../../desktop/study-assistant-logo.png"),
                ),
                "/about-wizard.png" => (
                    response.header("Content-Type", "image/png"),
                    include_bytes!("../../desktop/about-wizard.png"),
                ),
                "/study-break.png" => (
                    response.header("Content-Type", "image/png"),
                    include_bytes!("../../desktop/study-break.png"),
                ),
                _ => (response.status(404), &[]),
            };
            response.body(std::borrow::Cow::Borrowed(body)).unwrap()
        })
        .with_url(dashboard)
        .with_navigation_handler(move |url| url == dashboard)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |r| {
            if let Ok(cmd) = serde_json::from_str(r.body()) {
                let _ = bridge.send_event(UiEvent::Command(cmd));
            }
        })
        .build(&window)?;
    let default = Browser::system_default();

    let mut app = App {
        quit: QuitGuard::default(),
        _instance_lock: instance_lock,
        window,
        ui,
        browsers: Browser::installed(default),
        installing_firefox: false,
        picking_app: false,

        proxy: events.create_proxy(),
        inventory: Default::default(),
        policy: None,
        effective_domains,
        browser_pid: 0,
        next_presence: Instant::now(),
        launched_pid: 0,
        firefox_launch: None,
        session,
        path,
        guard: Default::default(),
        app_controls_available: !cfg!(target_os = "macos"),
        minimize_open_pending: false,
        last_second: None,
    };
    #[cfg(target_os = "macos")]
    study_window_host::macos::guard_menu_quit();
    let mut next = Instant::now();
    events.run(move |event, _, flow| {
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UiEvent::Command(Action::Close)) => {
                if !app.quit.open {
                    app.quit.open = true;
                    let _ = app.ui.evaluate_script(&format!("window.promptQuit({})",app.session.borrow().settings.developer_mode));
                }
            }
            Event::UserEvent(UiEvent::Command(Action::BeginQuitHold)) if app.quit.open => {
                app.quit.since.get_or_insert_with(Instant::now);
            }
            Event::UserEvent(UiEvent::Command(Action::CancelQuitHold)) => { app.quit.since = None; }
            Event::WindowEvent {event:WindowEvent::Focused(false),..} => {
                app.quit.since = None;
                if app.quit.open { let _ = app.ui.evaluate_script("window.stopQuitHold()"); }
            }
            Event::UserEvent(UiEvent::Command(Action::DismissQuit)) => { app.quit = QuitGuard::default(); }
            Event::UserEvent(UiEvent::Command(action @ (Action::ConfirmQuit | Action::DeveloperQuit))) => {
                let bypass = matches!(action,Action::DeveloperQuit) && app.session.borrow().settings.developer_mode;
                if !app.quit.allowed(Instant::now(), bypass) { return; }
                app.session.borrow_mut().deadline = None;
                app.write_policy();
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(UiEvent::Command(Action::Drag)) => {
                let _ = app.window.drag_window();
            }
            Event::UserEvent(UiEvent::Command(Action::Minimize)) => {
                app.window.set_minimized(true);
            }
            Event::UserEvent(UiEvent::Command(Action::Maximize)) => {
                app.window.set_maximized(!app.window.is_maximized());
            }
            #[cfg(target_os = "macos")]
            Event::UserEvent(UiEvent::Command(Action::Ready)) if smoke_test => {
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(UiEvent::Command(cmd)) => app.command(cmd),
            Event::UserEvent(UiEvent::AppPicked(result)) => {
                app.picking_app = false;
                let _ = app.ui.evaluate_script("window.appPickerBusy(false)");
                match result {
                    Ok(Some(program)) => app.update_custom_app(program.id.clone(), Some(program)),
                    Ok(None) => {}
                    Err(error) => app.notice(&error.to_string()),
                }
            }
            Event::UserEvent(UiEvent::FirefoxInstalled(result)) => {
                app.installing_firefox = false;
                match result {
                    Ok(browser) => {
                        if !app.browsers.iter().any(|b| b.kind == browser.kind) {
                            app.browsers.push(browser);
                        }
                        if app.session.borrow().left() == 0 {
                            app.choose_browser(Some(BrowserKind::Firefox));
                            app.launch();
                        } else if app.session.borrow().settings.browser == Some(BrowserKind::Firefox) {
                            app.launch();
                        } else {
                            app.notice("Firefox is ready to select after this session.");
                        }
                    }
                    Err(error) => app.notice(&error.to_string()),
                }
                app.browser_ui();
            }
            Event::UserEvent(UiEvent::Scanned(result, tools)) => {
                if result.is_ok() { app.inventory.console_tools = tools; }
                app.inventory.finish(result.map(|paths|paths.into_keys().collect()));
                app.inventory_ui();
            }
            Event::UserEvent(UiEvent::AppIcons(icons)) => {
                let _ = app.ui.evaluate_script(&format!("window.appIcons({})",json!(icons)));
            }
            _ => {}
        }
        if Instant::now() >= next {
            app.tick();
            next = Instant::now()
                + Duration::from_millis(if app.session.borrow().deadline.is_some() {
                    160
                } else {
                    1000
                });
        }
        *flow = ControlFlow::WaitUntil(next);
    })
}
fn main() {
    if let Err(error) = run() {
        #[cfg(target_os = "macos")]
        {
            eprintln!("Could not open Academic Enhancement Wizard: {error}");
            std::process::exit(1);
        }
        #[cfg(windows)]
        {
            let message: Vec<u16> = format!("Could not open Academic Enhancement Wizard. {error}\0")
                .encode_utf16()
                .collect();
            let title: Vec<u16> = "Academic Enhancement Wizard\0".encode_utf16().collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    MB_ICONERROR,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quit_guard_requires_an_open_prompt_and_an_uninterrupted_minute() {
        let start = Instant::now();
        let mut guard = QuitGuard::default();
        assert!(!guard.allowed(start, true));
        guard.open = true;
        assert!(guard.allowed(start,true));
        guard.since = Some(start);
        assert!(!guard.allowed(start + Duration::from_millis(59999),false));
        assert!(guard.allowed(start + Duration::from_secs(60),false));
        guard.since = None;
        assert!(!guard.allowed(start + Duration::from_secs(61),false));
    }
    #[test]
    fn defaults_apply_only_on_detection_and_respect_explicit_allow() {
        let mut s = Settings::default();
        let detected = vec!["steam.exe".into(),"slack.exe".into()];
        assert!(s.apps.is_empty());
        assert!(apply_detected_defaults(&mut s,&detected,false));
        assert_eq!(s.apps, ["steam.exe"]);
        s.apps.clear();
        s.app_allowed.push("steam.exe".into());
        assert!(!apply_detected_defaults(&mut s,&detected,false));
        assert!(apply_detected_defaults(&mut s,&detected,true));
        assert_eq!(s.apps, ["steam.exe"]);
    }

    #[test]
    fn migration_keeps_exact_custom_choices_and_discards_scan_paths() {
        #[cfg(windows)]
        let path = r"C:\Games\steam.exe";
        #[cfg(target_os = "macos")]
        let path = "/Applications/Classroom.app";
        let id = if cfg!(windows) { path.to_lowercase() } else { path.to_owned() };
        let mut settings: Settings = serde_json::from_value(json!({
            "apps": ["steamwebhelper.exe", id.clone()],
            "programs": [
                {"name": "Steam", "category": "Game launcher", "id": "steam.exe", "path": "old installation"},
                {"name": "Custom", "category": "Custom", "id": id, "path": path}
            ]
        })).unwrap();
        migrate_app_choices(&mut settings);
        assert_eq!(settings.programs.len(), 1);
        assert_eq!(settings.programs[0].id, id);
        assert!(settings.apps.contains(&id) && settings.apps.contains(&"steam.exe".to_string()));
        settings.apps.clear();
        migrate_app_choices(&mut settings);
        assert!(settings.apps.is_empty());
        assert_eq!(settings.programs.len(), 1, "An unchecked custom app stays available.");
    }

    #[test]
    fn exact_temporary_page() {
        assert_eq!(temporary_page("HTTPS://Example.org:443/Unit?part=2#notes").as_deref(),
            Some("https://example.org/Unit?part=2"));
        for invalid in ["https://user:password@example.org/", "file:///lesson", "https://*.example.org/",
            "javascript:alert(1)", "example.org/lesson", "https:example.org/lesson"] {
            assert!(temporary_page(invalid).is_none(), "{invalid}");
        }
    }
    #[test]
    fn completed_session_breaks() {
        for (study, rest) in [(1, 1), (15, 5), (25, 8), (45, 15), (60, 20), (90, 30), (720, 30)] {
            assert_eq!(suggested_break(study), rest);
        }
    }
    #[test]
    fn migrates_only_personal_choices_from_the_old_blocklist() {
        let mut s: Settings = serde_json::from_value(json!({"sites":["tiktok.com","instagram.com","x.com","twitch.tv"]})).unwrap();
        migrate_site_rules(&mut s);
        assert!(s.domain_rules.is_empty());
        s.legacy_sites = Some(vec!["example.org".into(), "instagram.com".into()]);
        migrate_site_rules(&mut s);
        assert_eq!(s.domain_rules["example.org"], true);
        assert_eq!(s.domain_rules["x.com"], false);
        assert!(!serde_json::to_value(s).unwrap().as_object().unwrap().contains_key("sites"));
    }
}
