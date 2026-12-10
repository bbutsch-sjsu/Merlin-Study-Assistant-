#![windows_subsystem = "windows"]
#[cfg(windows)]
#[path = "../desktop/session_proxy_client.rs"]
mod session_proxy_client;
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
    dedicated_browser: bool,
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
            dedicated_browser: false,
            minutes: 25,
            developer_mode: cfg!(feature = "developer-runtime"),
            apps: vec![],
            app_allowed: vec![],

            legacy_sites: None,
            domain_rules: BTreeMap::new(),
            page_rules: BTreeMap::new(),
            youtube_cleanup: true,
            reddit_cleanup: true,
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
    PauseQuitHold,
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
    OpenCatalog,
    SiteRule { address: String, scope: String, blocked: Option<bool> },
    SiteCleanup { site: String, enabled: bool },
    AddLinks { text: String },
    RemoveLink { url: String },
    Open,
    Theme { theme: String },
    ImportPasswords,
    OpenProfile { browser: Option<BrowserKind> },
    OpenStudyProfile { browser: BrowserKind },
    ResetProfile,
    InstallFirefox,
    Debloat { enabled: bool },
    RememberTabs { enabled: bool },
    ManageBrowser { browser: BrowserKind, add: bool, #[serde(default)] erase: bool },
    StudyBrowser { browser: Option<BrowserKind> },
    BlurTimer { enabled: bool },
    BrownNoise { enabled: bool, volume: u8 },
    AppsOpened,
    RecommendApps { #[serde(default)] group: discovery::AppGroup },
    Scan,

}
enum UiEvent {
    #[cfg(windows)]
    WebsiteStatus(u64,Result<(),String>),
    Command(Action),
    Scanned(Result<discovery::Scan, String>),
    AppIcons(BTreeMap<String,String>),
    BrowserInstalled(std::io::Result<Browser>),
    #[cfg(windows)]
    ComponentChanged(BrowserKind,bool,std::io::Result<Option<Browser>>),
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
fn apply_app_group<'a>(settings: &mut Settings, installed: impl Iterator<Item = &'a String>, group: discovery::AppGroup) {
    for id in installed.filter(|id| group.includes(id)) {
        settings.app_allowed.retain(|value| value != id);
        if !settings.apps.contains(id) { settings.apps.push(id.clone()); }
    }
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

fn link_separator(ch: char) -> bool {
    ch.is_whitespace() || ch == ','
}

fn add_temporary_links<'a>(links: &mut Vec<String>, mut text: &'a str) -> (usize, Vec<&'a str>) {
    let mut seen: std::collections::HashSet<_> = links.iter().cloned().collect();
    let mut rejected = Vec::new();
    let before = links.len();
    loop {
        text = text.trim_start_matches(link_separator);
        if text.is_empty() { break; }

        // A quoted URL may contain commas. Keep scanning after an unmatched quote.
        let quoted = text.strip_prefix('"')
            .and_then(|rest| rest.split_once('"'))
            .filter(|(url, tail)| !url.contains(char::is_whitespace)
                && (tail.is_empty() || tail.starts_with(link_separator)));
        let (entry, url) = if let Some((url, _)) = quoted {
            (&text[..url.len() + 2], url)
        } else {
            let entry = &text[..text.find(link_separator).unwrap_or(text.len())];
            (entry, entry)
        };
        text = &text[entry.len()..];
        if let Some(page) = (!url.contains('"')).then(|| temporary_page(url)).flatten() {
            if seen.insert(page.clone()) { links.push(page); }
        } else {
            rejected.push(entry);
        }
    }
    (links.len() - before, rejected)
}
const MAX_SESSION_MINUTES: u16 = 30 * 24 * 60;
const QUIT_DELAY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExitIntent { QuitApp, EndSession }

#[derive(Default)]
struct QuitGuard {
    intent: Option<ExitIntent>,
    since: Option<Instant>,
    elapsed: Duration,
}
impl QuitGuard {
    fn pause(&mut self, now: Instant) {
        if let Some(started) = self.since.take() {
            self.elapsed = (self.elapsed + now.saturating_duration_since(started)).min(QUIT_DELAY);
        }
    }

    fn allowed(&self, now: Instant, bypass: bool) -> bool {
        self.intent.is_some() && (bypass || self.since.is_some_and(|started|
            self.elapsed + now.saturating_duration_since(started) >= QUIT_DELAY))
    }
}
struct App {
    quit: QuitGuard,
    _instance_lock: fs::File,
    window: Window,
    ui: WebView,
    browsers: Vec<Browser>,
    installing_browser: bool,
    #[cfg(windows)]
    components: Vec<BrowserKind>,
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
    #[cfg(windows)]
    next_app_sweep: Instant,
    #[cfg(windows)]
    animal_crossing: study_window_host::AnimalCrossingGuard,
    #[cfg(windows)]
    websites: session_proxy_client::Client,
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
        #[cfg(windows)]
        let label = if left > 0 && !session.paused && self.animal_crossing.blocks_new_launches() {
            "Animal Crossing is blocked for this study session. You can open it again when the timer ends."
        } else { label };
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
    fn links_ui(&self, message: &str, clear_input: bool, rejected: &[&str]) {
        let _ = self.ui.evaluate_script(&format!(
            "window.showTemporaryLinks?.({}, {}, {}, {})",
            json!(self.session.borrow().temporary_links), json!(message), clear_input, json!(rejected)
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
            device_dns: false,
            policy_revision: self.policy.as_ref().map_or(0, |p| p.policy_revision),
            end,
            session_id: if end > 0 { session.id } else { 0 },
            sites: self.effective_domains.0.clone(),
            allowed_domains: self.effective_domains.1.clone(),
            allowed_pages: session.settings.page_rules.iter().filter(|(_, b)| !**b).map(|(p, _)| p.clone()).collect(),
            blocked_pages: session.settings.page_rules.iter().filter(|(_, b)| **b).map(|(p, _)| p.clone()).collect(),
            youtube_cleanup: session.settings.youtube_cleanup,
            reddit_cleanup: session.settings.reddit_cleanup,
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
                #[cfg(windows)]
                if !session.settings.dedicated_browser {
                    let relevant=self.policy.as_ref().is_none_or(|p|p.session_id!=policy.session_id || p.sites!=policy.sites || p.allowed_domains!=policy.allowed_domains);
                    if relevant {self.websites.update((end>0).then(||policy.clone()));}
                }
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
        #[cfg(windows)]
        if !self.session.borrow().settings.browser.is_some_and(|k|self.components.contains(&k)) {self.notice("Add this study browser in Settings first.");return}
        match self.browser() {
            // On macOS a Chromium launch can hand off to an existing profile and exit.
            // Resolve that profile in Browser::launch instead of activating the cached PID.
            Some(b) if b.kind != BrowserKind::Firefox && (!cfg!(target_os = "macos") || b.kind.gecko())
                && b.has_live_pid(self.launched_pid) && study_browser::show(self.launched_pid) => return,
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
            #[cfg(windows)]
            None => self.notice("This browser is missing. Add it again in Settings."),
            #[cfg(target_os = "macos")]
            None => self.notice("Firefox is not installed. Choose Install Firefox in study browser setup.")
        }
    }
    fn browser(&self) -> Option<&Browser> {
        self.browsers.iter().find(|b| Some(b.kind) == self.session.borrow().settings.browser)
    }
    fn selected_study_browser(&self) -> Option<BrowserKind> {
        let session = self.session.borrow();
        if cfg!(windows) && !session.settings.dedicated_browser {
            return None;
        }
        session.settings.browser
    }

    fn browser_ui(&self) {
        #[cfg(windows)]
        {
            let root = self.path.parent().unwrap();
            let installed: Vec<_> = self.browsers.iter().map(|b| b.kind).collect();
            let folders: Vec<_> = self.components.iter().filter(|k| k.profile_path(root).is_dir()).collect();
            let _ = self.ui.evaluate_script(&format!("window.studyComponents?.({},{},{},{})",
                json!(self.components), json!(installed), self.installing_browser, json!(folders)));
        }
        let browser = self.browser();
        let selected = self.selected_study_browser();
        let kind = selected.unwrap_or(BrowserKind::Firefox);
        let profile_exists = selected.is_some_and(|kind| kind.profile_path(self.path.parent().unwrap()).is_dir());
        let filters_path = study_browser::assets().ok()
            .map(|assets| kind.filters_setup_path(&assets)).filter(|path| path.is_file() || path.join("manifest.json").is_file());
        let _ = self.ui.evaluate_script(&format!(
            "window.restoreBrowserSettings({}, {}, {}, {}, {})",
            json!(browser.map(|b| b.kind.name())), json!(filters_path), self.installing_browser,
            profile_exists,
            json!(selected.map(BrowserKind::name))
        ));
    }
    fn install_study_browser(&mut self) {
        let kind=self.session.borrow().settings.browser.unwrap_or(BrowserKind::Firefox);
        if self.installing_browser {
            return;
        }
        self.installing_browser = true;
        self.browser_ui();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result=match kind {
                #[cfg(windows)]
                BrowserKind::Chromium=>Browser::install_chromium(),
                _=>Browser::install_firefox(),
            };
            let _ = proxy.send_event(UiEvent::BrowserInstalled(result));
        });
    }
    fn settings_ui(&self) {
        let _ = self.ui.evaluate_script(&format!(
            "window.restoreSettings({}, {})",
            json!(self.session.borrow().settings), cfg!(windows)
        ));
        self.inventory_ui();
        self.browser_ui();
    }
    fn inventory_ui(&self) {
        use discovery::AppGroup;
        let pinned = self.session.borrow().settings.programs.iter().map(|p|p.id.clone()).collect::<std::collections::HashSet<_>>();
        let installed = self.inventory.installed().collect::<Vec<_>>();
        let group_ids = |group: AppGroup| installed.iter().copied().filter(|id| group.includes(id)).collect::<Vec<_>>();
        let _ = self.ui.evaluate_script(&format!(
            "window.appInventory({}, {}, {}, {}, {}, {}, {}, {})",
            json!(discovery::catalog().iter().filter(|p| pinned.contains(p.id) || installed.iter().any(|id| id.as_str()==p.id)).collect::<Vec<_>>()),
            json!(self.inventory.scan.as_ref().map(|_| &installed)),
            self.inventory.scanning,
            json!(self.inventory.error),
            json!(group_ids(AppGroup::Suggested)),
            json!(installed.iter().filter_map(|id| self.inventory.program(id)).collect::<Vec<_>>()),
            json!(self.inventory.scan.as_ref().map(|scan| &scan.details)),
            json!({"messaging":group_ids(AppGroup::Messaging), "streaming":group_ids(AppGroup::Streaming)}),
        ));
    }
    fn scan_apps(&mut self, refresh: bool) {
        if !self.inventory.begin(refresh) {
            return;
        }
        self.inventory_ui();
        let proxy = self.proxy.clone();
        let cache = self.path.with_file_name("app-inventory-v1.json");
        let custom = self.session.borrow().settings.programs.clone();
        std::thread::spawn(move || {
            let result = discovery::scan().map(|mut scan| {
                // Older manual picks used exact paths. Keep their rule authoritative for that installation.
                for p in &custom {
                    if !std::path::Path::new(&p.id).is_absolute() { continue; }
                    let registered = scan.paths.iter().find(|(id,path)| discovery::catalog_contains(id) && app_picker::from_scanned(path).is_some_and(|v|v.id == p.id)).map(|(id,_)|id.clone());
                    if let Some(id) = registered {
                        scan.paths.remove(&id);
                        scan.paths.insert(p.id.clone(), p.path.clone());
                        if let Some(details) = scan.details.remove(&id) {
                            scan.details.insert(p.id.clone(), details);
                        }
                    }
                }
                scan
            }).map_err(|_| "Could not read the local app inventory. Try scanning again.".to_owned());
            // Only a complete, successful scan replaces the previous snapshot.
            if let Ok(scan) = &result {
                if let Ok(bytes) = serde_json::to_vec(scan) {
                    let _ = study_browser::atomic(&cache, &bytes);
                }
            }
            let mut paths = result.as_ref().map(|scan| scan.paths.clone()).unwrap_or_default();
            let _ = proxy.send_event(UiEvent::Scanned(result));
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
    fn add_custom_app(&mut self, program: Program) {
        let id = program.id.clone();
        let mut session = self.session.borrow_mut();
        let settings = &mut session.settings;
        settings.programs.retain(|p| p.id != id);
        settings.apps.retain(|a| *a != id);
        settings.app_allowed.retain(|v| v != &id);
        settings.programs.push(program);
        settings.apps.push(id);
        let _ = self.ui.evaluate_script(&format!(
            "window.customAppAdded({}, {})",
            json!(settings.programs), json!(settings.apps)
        ));
        drop(session);
        self.inventory_ui();
        self.guard = Default::default();
        self.minimize_open_pending = true;
        self.persist();
    }
    fn choose_browser(&mut self, browser: Option<BrowserKind>) {
        if self.session.borrow().left()>0 || self.installing_browser {return}
        if !matches!(browser,None|Some(BrowserKind::Firefox|BrowserKind::Chromium)){return}
        #[cfg(windows)]
        if browser.is_some_and(|k|!self.components.contains(&k) || !self.browsers.iter().any(|b|b.kind==k)){self.notice("Add this study browser in Settings first.");return}
        {let mut s=self.session.borrow_mut();s.settings.dedicated_browser=browser.is_some();s.settings.browser=Some(browser.unwrap_or(BrowserKind::Firefox));}
        self.firefox_launch=None;self.browser_pid=0;self.launched_pid=0;self.next_presence=Instant::now();
        self.persist();self.settings_ui();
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
    #[cfg(windows)]
    fn sync_game(&mut self) {
        let s = self.session.borrow();
        let until = s.deadline.filter(|end| !s.paused && *end > Instant::now());
        let target = until.and_then(|end| s.settings.apps.iter().find(|p| {
            let path = std::path::Path::new(p);
            path.is_absolute() && path.file_name().and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("AnimalCrossing.exe"))
        }).map(|p| (p.as_str(), end)));
        if self.animal_crossing.sync(target) {
            self.notice("Animal Crossing window blocking is on, but Windows could not block new launches.");
        }
    }
    fn request_exit(&mut self, intent: ExitIntent) {
        if self.quit.intent.is_some() || self.session.borrow().left() == 0 { return; }
        self.quit.intent = Some(intent);
        let _ = self.ui.evaluate_script(&format!("window.promptQuit({}, {})",
            self.session.borrow().settings.developer_mode, intent == ExitIntent::EndSession));
    }
    fn command(&mut self, action: Action) {
        if self.session.borrow_mut().finish_if_due() {
            self.links_ui("", false, &[]);
            self.write_policy();
        }
        match action {
            Action::DeveloperMode { enabled } => {
                let mut s = self.session.borrow_mut();
                s.settings.developer_mode = enabled;
                if !enabled && s.paused {
                    s.paused = false;
                    self.guard = Default::default();
                    self.minimize_open_pending = true;
                }
                drop(s);
                self.persist();
                self.settings_ui();
            }
            Action::Ready => {
                self.settings_ui();
                self.links_ui("", false, &[]);
                self.next_presence = Instant::now();
            }
            Action::Start { minutes }
                if !self.installing_browser && (1..=MAX_SESSION_MINUTES).contains(&minutes) && self.session.borrow().left() == 0 =>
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
                #[cfg(windows)]
                self.sync_game();
                self.guard = Default::default();
                self.minimize_open_pending = true;
                self.persist();
                self.write_policy();
                self.scan_apps(false);
                #[cfg(target_os = "macos")]
                if self.browser().is_some() { self.launch(); }
                #[cfg(windows)]
                if self.session.borrow().settings.dedicated_browser { self.launch(); }
            }
            Action::End => self.request_exit(ExitIntent::EndSession),
            Action::AddLinks { text } => {
                let (added, rejected) = add_temporary_links(&mut self.session.borrow_mut().temporary_links, &text);
                let mut message = match added {
                    0 if !rejected.is_empty() => String::new(),
                    0 if text.trim_matches(link_separator).is_empty() =>
                        "Enter a full http:// or https:// page link.".into(),
                    0 => "Already on the list.".into(),
                    1 => "Added one page.".into(),
                    n => format!("Added {n} pages."),
                };
                if !rejected.is_empty() {
                    if added > 0 { message.push(' '); }
                    let noun = if rejected.len() == 1 { "entry" } else { "entries" };
                    message.push_str(&format!("Could not add {} {noun}.", rejected.len()));
                    if added == 0 {
                        message.push_str(" Enter a full http:// or https:// page link without login credentials.");
                    }
                }
                self.links_ui(&message, rejected.is_empty(), &rejected);
            }
            Action::RemoveLink { url } => {
                self.session.borrow_mut().temporary_links.retain(|page| page != &url);
                self.links_ui("Removed from temporary links.", false, &[]);
            }
            Action::DismissCompletion => self.session.borrow_mut().done = false,
            Action::Pause => {
                let mut s = self.session.borrow_mut();
                if s.settings.developer_mode && s.left() > 0 {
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
                    if let Some(program) = self.inventory.program(&id) {
                        s.settings.programs.push(program);
                    }
                }
                let known = discovery::catalog_contains(&id)
                    || s.settings.programs.iter().any(|p| p.id == id);
                if known {
                    s.settings.apps.retain(|a| a != &id);
                    s.settings.app_allowed.retain(|v| v != &id);
                    if enabled { s.settings.apps.push(id.clone()); }
                    else if discovery::AppGroup::Suggested.includes(&id) { s.settings.app_allowed.push(id.clone()); }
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
                    "discord" => session.settings.discord_cleanup = enabled,
                    _ => return,
                }
                drop(session);
                self.persist();
            }
            Action::PickApp => self.pick_app(),
            Action::Open => self.launch(),
            Action::Theme { theme } if ["dark", "light", "system"].contains(&theme.as_str()) => {
                self.window.set_theme(theme_value(&theme));
                self.session.borrow_mut().settings.theme = theme;
                self.persist();
            }
            #[cfg(windows)]
            Action::OpenStudyProfile { browser } if !self.installing_browser && self.components.contains(&browser) => {
                if self.selected_study_browser() == Some(browser) {
                    self.launch();
                } else if let Some(b) = self.browsers.iter().find(|b| b.kind == browser) {
                    if let Err(e) = b.launch(self.path.parent().unwrap()) { self.notice(&e.to_string()); }
                } else {
                    self.notice("Repair this browser in Settings before opening its study profile.");
                }
                self.settings_ui();
            }
            Action::OpenProfile { browser } => {
                let kind = browser.or_else(|| self.selected_study_browser());
                #[cfg(windows)]
                let kind = kind.filter(|k| self.components.contains(k));
                let error = match kind {
                    Some(kind) if !self.installing_browser => kind.open_profile_folder(self.path.parent().unwrap())
                        .err().map(|error| format!("Could not open the study profile. {error}")),
                    _ => Some("Select a dedicated study browser first.".to_string()),
                };
                let _ = self.ui.evaluate_script(&format!("window.studyProfileStatus({})", json!(error.unwrap_or_default())));
            }
            Action::ResetProfile if (!cfg!(windows) || self.session.borrow().settings.dedicated_browser) && self.session.borrow().settings.browser==Some(BrowserKind::Firefox) => {
                let root = self.path.parent().unwrap();
                let status = if self.session.borrow().left() > 0 {
                    "End your study session before resetting the profile.".to_string()
                } else if self.installing_browser || self.firefox_launch.is_some() ||
                    self.browser().is_some_and(|b| b.has_live_pid(self.launched_pid)) {
                    "Close your study browser and try again.".to_string()
                } else {
                    match study_browser::reset_firefox_profile(root) {
                        Ok(()) => "Your new study profile is ready.".to_string(),
                        Err(e) => format!("Could not reset the study profile. {e}"),
                    }
                };
                self.browser_ui();
                let _ = self.ui.evaluate_script(&format!("window.studyProfileStatus({})", json!(status)));
            }
            Action::ImportPasswords if (!cfg!(windows) || self.session.borrow().settings.dedicated_browser) && self.session.borrow().settings.browser==Some(BrowserKind::Firefox) => {
                if let Some(b) = self.browser() {
                    match b.launch_page(self.path.parent().unwrap(), "about:logins") {
                        Ok(pid) => { self.launched_pid = pid; self.next_presence = Instant::now(); self.browser_ui(); }
                        Err(e) => self.notice(&e.to_string()),
                    }
                }
            }
            Action::InstallFirefox if !cfg!(windows) => self.install_study_browser(),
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
            #[cfg(windows)]
            Action::ManageBrowser {browser,add,erase} if !self.installing_browser && self.session.borrow().left()==0 && study_browser::components::supported(browser) => {
                let root=self.path.parent().unwrap().to_path_buf();
                let mut kinds=self.components.clone();
                if !add && !kinds.contains(&browser){return}
                if add && kinds.contains(&browser) && self.browsers.iter().any(|b|b.kind==browser){return}
                self.installing_browser=true; self.settings_ui();
                let proxy=self.proxy.clone();
                std::thread::spawn(move||{
                    let result=(||->std::io::Result<Option<Browser>>{
                        let installed=if add{Some(study_browser::components::provision(browser)?)}else{None};
                        if !add && erase {study_browser::components::delete_profile(&root,browser)?}
                        kinds.retain(|k|*k!=browser);if add{kinds.push(browser)}
                        study_browser::components::save(&root,&kinds)?;
                        Ok(installed)
                    })();
                    let _=proxy.send_event(UiEvent::ComponentChanged(browser,add,result));
                });
            }
            Action::StudyBrowser { browser } if cfg!(windows) => self.choose_browser(browser),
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
            Action::RecommendApps { group } => {
                let mut session = self.session.borrow_mut();
                apply_app_group(&mut session.settings, self.inventory.installed(), group);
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
        #[cfg(windows)]
        self.sync_game();
        self.write_policy();
        self.render();
    }
    fn tick(&mut self) {
        #[cfg(windows)]
        self.sync_game();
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
                && !BrowserKind::Firefox.profile_path(root).is_dir();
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
                && (cfg!(windows) || self.firefox_launch.is_none())
            {
                let apps = &s.settings.apps[..];
                // Firefox can hand off to a different PID during launch. Give just
                // Firefox that grace period while continuing to guard other apps.
                #[cfg(windows)]
                let launch_safe;
                #[cfg(windows)]
                let apps = if self.firefox_launch.is_some() {
                    launch_safe = apps.iter().filter(|id| !id.rsplit(['/', '\\']).next().is_some_and(|exe| exe.eq_ignore_ascii_case("firefox.exe"))).cloned().collect::<Vec<_>>();
                    &launch_safe[..]
                } else { apps };
                #[cfg(windows)]
                if Instant::now() >= self.next_app_sweep {
                    self.minimize_open_pending = true;
                    self.next_app_sweep = Instant::now() + Duration::from_millis(750);
                }
                if self.minimize_open_pending {
                    self.minimize_open_pending = false;
                    let exempt = if self.browser_pid != 0 { self.browser_pid } else { self.launched_pid };
                    if let Some(app) = self.guard.minimize_open(apps, exempt, || s.left() > 0) {
                        self.notice(&format!("Could not block the {app} window."));
                    }
                }
                if let Some((app, false)) = self.guard.sample_except(
                    apps,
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
            self.links_ui("", true, &[]);
            self.window.request_user_attention(Some(tao::window::UserAttentionType::Informational));
        }
        if finished { self.write_policy(); }
        if left == 0 && self.quit.intent.is_some() {
            self.quit = QuitGuard::default();
            let _ = self.ui.evaluate_script("document.getElementById('quit-dialog').close()");
        }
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
    let session_probe = if smoke_test { env::var("AEW_MAC_SESSION_PROBE").ok().map(|v| v.parse::<u16>()).transpose()? } else { None };
    #[cfg(target_os = "macos")]
    let root = if smoke_test {
        env::temp_dir().join(format!("study-smoke-{}", std::process::id()))
    } else {
        study_window_host::macos::support()?.join("Study Assistant")
    };
    #[cfg(windows)]
    let root =
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Windows user directory unavailable")?)
            .join(study_window_host::study_browser::WINDOWS_DATA_FOLDER);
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
        settings.discord_cleanup = false;
        settings.debloat = true;
    }
    settings.minutes = settings.minutes.clamp(1, MAX_SESSION_MINUTES);
    if !cfg!(windows) || settings.browser!=Some(BrowserKind::Chromium){settings.browser=Some(BrowserKind::Firefox); }
    #[cfg(windows)]
    let components=match study_browser::components::read(&root){
        Ok(kinds)=>kinds,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>settings.browser.filter(|_|settings.dedicated_browser).into_iter().collect(),
        Err(_)=>Vec::new(),
    };
    #[cfg(windows)]
    if !settings.browser.is_some_and(|k|components.contains(&k) && Browser::installed(None).iter().any(|b|b.kind==k)){settings.dedicated_browser=false;}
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
        installing_browser: false,
        #[cfg(windows)]
        components,
        picking_app: false,

        proxy: events.create_proxy(),
        inventory: discovery::Inventory::restore(&path.with_file_name("app-inventory-v1.json")),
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
        #[cfg(windows)]
        next_app_sweep: Instant::now(),
        #[cfg(windows)]
        animal_crossing: Default::default(),
        #[cfg(windows)]
        websites: {let proxy=events.create_proxy();session_proxy_client::Client::new(move|id,status|{let _=proxy.send_event(UiEvent::WebsiteStatus(id,status));})},
        last_second: None,
    };
    #[cfg(target_os = "macos")]
    study_window_host::macos::guard_menu_quit();
    #[cfg(target_os = "macos")]
    if session_probe == Some(0) { app.browsers.clear(); } // Exercise a Mac with no available Firefox.
    let mut next = Instant::now();
    events.run(move |event, _, flow| {
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UiEvent::Command(Action::Close)) => {
                if app.session.borrow().left() == 0 {
                    app.write_policy();
                    *flow = ControlFlow::Exit;
                    return;
                }
                app.request_exit(ExitIntent::QuitApp);
            }
            Event::UserEvent(UiEvent::Command(Action::BeginQuitHold)) if app.quit.intent.is_some() => {
                app.quit.since.get_or_insert_with(Instant::now);
            }
            Event::UserEvent(UiEvent::Command(Action::PauseQuitHold)) => { app.quit.pause(Instant::now()); }
            Event::WindowEvent {event:WindowEvent::Focused(false),..} => {
                app.quit.pause(Instant::now());
                if app.quit.intent.is_some() { let _ = app.ui.evaluate_script("window.pauseQuitHold()"); }
            }
            Event::UserEvent(UiEvent::Command(Action::DismissQuit)) => { app.quit = QuitGuard::default(); }
            Event::UserEvent(UiEvent::Command(action @ (Action::ConfirmQuit | Action::DeveloperQuit))) => {
                let bypass = matches!(action,Action::DeveloperQuit) && app.session.borrow().settings.developer_mode;
                if !app.quit.allowed(Instant::now(), bypass) { return; }
                if app.quit.intent == Some(ExitIntent::EndSession) {
                    // Let natural expiry keep its completion dialog if it wins the race.
                    if app.session.borrow().left() > 0 {
                        let mut s = app.session.borrow_mut();
                        s.deadline = None;
                        s.paused = false;
                        s.temporary_links.clear();
                        drop(s);
                        app.links_ui("", true, &[]);
                        #[cfg(windows)]
                        app.sync_game();
                        app.write_policy();
                        app.render();
                    }
                    app.quit = QuitGuard::default();
                    let _ = app.ui.evaluate_script("document.getElementById('quit-dialog').close()");
                } else {
                    app.session.borrow_mut().deadline = None;
                    app.write_policy();
                    *flow = ControlFlow::Exit;
                    return;
                }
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
                if let Some(port) = session_probe {
                    app.command(Action::Ready);
                    let js = include_str!("../../macos/session-probe.js").replace("__PORT__", &port.to_string());
                    app.ui.evaluate_script(&js).expect("run packaged dashboard probe");
                    return;
                }
                *flow = ControlFlow::Exit;
                return;
            }
            #[cfg(windows)]
            Event::UserEvent(UiEvent::WebsiteStatus(id,status)) => {
                if app.session.borrow().id == id && app.session.borrow().left()>0 {
                    let text=match status {
                        Ok(())=>"Website blocking is active in browsers using Windows network settings.".to_owned(),
                        Err(e)=>format!("Website blocking is unavailable. Your timer and app controls are still running. {e}")
                    };
                    let _=app.ui.evaluate_script(&format!("window.websiteStatus?.({})",json!(text)));
                }
            }
            #[cfg(target_os = "macos")]
            Event::UserEvent(UiEvent::Command(cmd @ Action::Start { .. })) if session_probe == Some(0) => {
                app.command(cmd);
                assert!(app.session.borrow().left() > 0 && !app.installing_browser && app.launched_pid == 0,
                    "Starting the timer without Firefox must not install or launch a browser");
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(UiEvent::Command(cmd)) => app.command(cmd),
            Event::UserEvent(UiEvent::AppPicked(result)) => {
                app.picking_app = false;
                let _ = app.ui.evaluate_script("window.appPickerBusy(false)");
                match result {
                    Ok(Some(program)) => app.add_custom_app(program),
                    Ok(None) => {}
                    Err(error) => app.notice(&error.to_string()),
                }
            }
            #[cfg(windows)]
            Event::UserEvent(UiEvent::ComponentChanged(kind,add,result)) => {
                app.installing_browser=false;
                match result{
                    Ok(installed)=>{
                        app.components.retain(|k|*k!=kind);
                        if add{app.components.push(kind)}
                        if let Some(b)=installed{app.browsers.retain(|v|v.kind!=kind);app.browsers.push(b);}
                        if !add && app.session.borrow().settings.browser==Some(kind){
                            app.session.borrow_mut().settings.dedicated_browser=false;
                            app.launched_pid=0;app.browser_pid=0;app.firefox_launch=None;app.persist();
                        }
                    }
                    Err(e)=>app.notice(&e.to_string()),
                }
                app.settings_ui(); app.render();
            }
            Event::UserEvent(UiEvent::BrowserInstalled(result)) => {
                app.installing_browser = false;
                match result {
                    Ok(browser) => {
                        let installed_kind=browser.kind;
                        if !app.browsers.iter().any(|b| b.kind == browser.kind) {
                            app.browsers.push(browser);
                        }
                        if app.session.borrow().settings.browser==Some(installed_kind){app.launch();}
                    }
                    Err(error) => app.notice(&error.to_string()),
                }
                app.browser_ui();
            }
            Event::UserEvent(UiEvent::Scanned(result)) => {
                app.inventory.finish(result);
                app.inventory_ui();
            }
            Event::UserEvent(UiEvent::AppIcons(icons)) => {
                let _ = app.ui.evaluate_script(&format!("window.appIcons({})",json!(icons)));
            }
            _ => {}
        }
        if Instant::now() >= next {
            #[cfg(target_os = "macos")]
            if let Some(port) = session_probe.filter(|p| *p != 0) {
                if fs::remove_file(app.path.with_file_name("smoke-start-session")).is_ok() {
                    app.ui.evaluate_script(&format!(r#"
                        get("link-input").value = "http://localhost:{port}/lesson?unit=1";
                        get("add-links").click();
                        get("duration-unit").value = "1";
                        get("minutes").value = "1";
                        get("start").click();
                    "#)).expect("exercise the session controls");
                }
            }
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
    fn developer_mode_defaults_by_build_and_respects_saved_choices() {
        let expected = cfg!(feature = "developer-runtime");
        assert_eq!(Settings::default().developer_mode, expected);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().developer_mode, expected);
        for saved in [true, false] {
            let settings: Settings = serde_json::from_value(json!({"developer_mode": saved})).unwrap();
            assert_eq!(settings.developer_mode, saved);
        }
    }

    #[test]
    fn quit_guard_only_counts_time_spent_on_the_button() {
        let start = Instant::now();
        let mut guard = QuitGuard::default();
        assert!(!guard.allowed(start, true));
        guard.intent = Some(ExitIntent::QuitApp);
        assert!(guard.allowed(start, true));
        guard.since = Some(start);
        guard.pause(start + Duration::from_secs(52));
        guard.pause(start + Duration::from_secs(80));
        assert_eq!(guard.elapsed, Duration::from_secs(52));
        let resumed = start + Duration::from_secs(180);
        assert!(!guard.allowed(resumed, false));
        guard.since = Some(resumed);
        assert!(!guard.allowed(resumed + Duration::from_millis(7999), false));
        assert!(guard.allowed(resumed + Duration::from_secs(8), false));
    }
    #[test]
    fn app_groups_apply_only_to_detected_apps_and_require_an_explicit_action() {
        use discovery::AppGroup;
        let mut s = Settings::default();
        let detected = ["steam.exe".into(), "slack.exe".into(), "spotify.exe".into(), "7zfm.exe".into()];
        s.app_allowed.push("steam.exe".into());
        apply_app_group(&mut s, detected.iter(), AppGroup::Messaging);
        assert_eq!(s.apps, ["slack.exe"]);
        assert_eq!(s.app_allowed, ["steam.exe"]);
        apply_app_group(&mut s, detected.iter(), AppGroup::Suggested);
        assert_eq!(s.apps, ["slack.exe", "steam.exe"]);
        assert!(s.app_allowed.is_empty());
        apply_app_group(&mut s, detected.iter(), AppGroup::Streaming);
        assert_eq!(s.apps, ["slack.exe", "steam.exe", "spotify.exe"]);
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
    fn bulk_temporary_pages_normalize_duplicates_and_keep_valid_entries() {
        let mut links = vec!["https://example.org/existing".into()];
        let (added, rejected) = add_temporary_links(
            &mut links,
            " https://example.org/existing#notes,https://example.org/a\tfile:///x\r\n\
              \"https://example.org/list?items=a,b\",not-a-url,\"https://missing-quote.test\n\
              https://example.org/b https://example.org/a#duplicate ",
        );
        assert_eq!(added, 3);
        assert_eq!(rejected, ["file:///x", "not-a-url", "\"https://missing-quote.test"]);
        assert_eq!(links, [
            "https://example.org/existing",
            "https://example.org/a",
            "https://example.org/list?items=a,b",
            "https://example.org/b",
        ]);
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
