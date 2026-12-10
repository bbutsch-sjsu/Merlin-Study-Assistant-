use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::{ffi::OsStringExt, process::CommandExt};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{ASSOCSTR_EXECUTABLE, AssocQueryStringW};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM},
    System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
        RRF_SUBKEY_WOW6432KEY, RegGetValueW,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
        SetForegroundWindow, ShowWindow,
    },
};

#[path = "gecko_setup.rs"]
mod gecko_setup;
pub use gecko_setup::load as load_filters;
#[cfg(target_os = "macos")]
#[path = "firefox_install.rs"]
mod firefox_install;
#[path = "layout.rs"]
mod layout;

pub fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    // On Windows an inventory reader or antivirus can briefly hold the destination
    // without delete sharing. Retry replacement without truncating the saved file.
    #[cfg(windows)]
    for _ in 0..5 {
        match fs::rename(&tmp, path) {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) =>
                std::thread::sleep(std::time::Duration::from_millis(8)),
            result => return result,
        }
    }
    fs::rename(tmp, path)
}
fn cleanup_enabled_by_default() -> bool { true }
#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Policy {
    pub end: u64,
    pub session_id: u64,
    pub policy_revision: u64,
    pub sites: Vec<String>,
    pub debloat: bool,
    pub temporary_links: Vec<String>,
    pub allowed_domains: Vec<String>,
    pub blocked_pages: Vec<String>,
    pub allowed_pages: Vec<String>,
    pub youtube_cleanup: bool,
    pub reddit_cleanup: bool,
    #[serde(default = "cleanup_enabled_by_default")]
    pub github_cleanup: bool,
    #[serde(default = "cleanup_enabled_by_default")]
    pub pinterest_cleanup: bool,
    #[serde(default = "cleanup_enabled_by_default")]
    pub discord_cleanup: bool,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Presence {
    pub pid: u32,
    pub at: u64,
    pub session_id: u64,
    pub policy_revision: u64,
}
pub fn presence(root: &Path, browser: BrowserKind) -> Option<Presence> {
    [
        browser.presence_path(root),
        root.join("study-profile-ready.json"),
    ]
    .into_iter()
    .find_map(|path| {
        let p: Presence = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        if p.pid == 0 || epoch().abs_diff(p.at) >= 8 {
            return None;
        }
        #[cfg(target_os = "macos")]
        let running = BrowserKind::from_bundle(&crate::macos::identity(p.pid)?)?;
        #[cfg(windows)]
        let path = crate::windows_guard::executable(p.pid)?;
        #[cfg(windows)]
        let running = BrowserKind::from_exe(Path::new(&path).file_name()?.to_str()?)?;
        (running == browser).then_some(p)
    })
}
#[cfg(windows)]
unsafe extern "system" fn activate(hwnd: HWND, target: LPARAM) -> BOOL {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == target as u32 && IsWindowVisible(hwnd) != 0 {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
            return 0;
        }
    }
    1
}

#[cfg(windows)]
pub fn show(pid: u32) -> bool {
    pid != 0 && unsafe { EnumWindows(Some(activate), pid as isize) == 0 }
}

#[cfg(target_os = "macos")]
pub fn show(pid: u32) -> bool {
    crate::macos::activate(pid)
}

pub fn assets() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("Missing executable directory"))?;
    #[cfg(target_os = "macos")]
    return Ok(dir.join("../Resources/browser"));
    #[cfg(windows)]
    return Ok(dir.join("browser"));
}

pub struct Browser {
    path: PathBuf,
    pub kind: BrowserKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BrowserKind {
    LibreWolf,
    Firefox,
    Chrome,
    Edge,
    Brave,
}

impl BrowserKind {
    pub const ALL: [Self; 5] = [
        Self::LibreWolf,
        Self::Firefox,
        Self::Chrome,
        Self::Edge,
        Self::Brave,
    ];

    fn details(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::LibreWolf => ("LibreWolf", "librewolf.exe", "LibreWolf/librewolf.exe"),
            Self::Firefox => ("Firefox", "firefox.exe", "Mozilla Firefox/firefox.exe"),
            Self::Chrome => (
                "Chrome",
                "chrome.exe",
                "Google/Chrome/Application/chrome.exe",
            ),
            Self::Edge => (
                "Edge",
                "msedge.exe",
                "Microsoft/Edge/Application/msedge.exe",
            ),
            Self::Brave => (
                "Brave",
                "brave.exe",
                "BraveSoftware/Brave-Browser/Application/brave.exe",
            ),
        }
    }

    pub fn name(self) -> &'static str {
        self.details().0
    }

    pub fn gecko(self) -> bool {
        matches!(self, Self::LibreWolf | Self::Firefox)
    }

    pub fn from_exe(exe: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.details().1.eq_ignore_ascii_case(exe))
    }

    pub fn tabs_path(self, root: &Path) -> PathBuf {
        root.join(format!(
            "study-tabs-{}.json",
            self.name().to_ascii_lowercase()
        ))
    }

    pub fn presence_path(self, root: &Path) -> PathBuf {
        root.join(format!(
            "study-profile-ready-{}.json",
            self.name().to_ascii_lowercase()
        ))
    }

    pub fn filters_setup_path(self, assets: &Path) -> PathBuf {
        match self {
            Self::Firefox => {
                let signed = assets.join("study-filters.xpi");
                if signed.is_file() {
                    signed
                } else {
                    assets.join("gecko/manifest.json")
                }
            }
            Self::LibreWolf => assets.join("gecko/manifest.json"),
            _ => assets.join("chromium"),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn from_bundle(bundle: &str) -> Option<Self> {
        Self::from_exe(crate::macos::catalog_id(bundle)?)
    }
    #[cfg(target_os = "macos")]
    fn installed_path(self) -> Option<PathBuf> {
        if self == Self::Firefox
            && let Ok(applications) = firefox_applications()
        {
            let path = applications.join("Firefox.app/Contents/MacOS/firefox");
            if path.is_file() {
                return Some(path);
            }
        }
        crate::macos::CATALOG
            .iter()
            .find(|(_, id)| *id == self.details().1)
            .and_then(|(bundle, _)| crate::macos::app(bundle))
    }
    #[cfg(windows)]
    fn installed_path(self) -> Option<PathBuf> {
        let (_, exe, relative) = self.details();
        let key: Vec<u16> =
            format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe}\0")
                .encode_utf16()
                .collect();
        let registered = [
            (HKEY_CURRENT_USER, 0),
            (HKEY_LOCAL_MACHINE, 0),
            (HKEY_LOCAL_MACHINE, RRF_SUBKEY_WOW6432KEY),
        ]
        .into_iter()
        .filter_map(|(hive, flags)| {
            let mut buf = vec![0u16; 32768];
            let mut len = (buf.len() * size_of::<u16>()) as u32;
            let status = unsafe {
                RegGetValueW(
                    hive,
                    key.as_ptr(),
                    std::ptr::null(),
                    flags | RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            let end = buf.iter().position(|&unit| unit == 0)?;
            (status == 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..end])))
        });
        let standard = [
            "ProgramW6432",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
        ]
        .into_iter()
        .filter_map(env::var_os)
        .map(|dir| PathBuf::from(dir).join(relative));
        registered.chain(standard).find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(exe))
                && path.is_file()
        })
    }
}

#[cfg(target_os = "macos")]
fn firefox_applications() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Applications"))
        .ok_or_else(|| io::Error::other("Home directory unavailable"))
}

impl Browser {
    pub fn install_firefox() -> io::Result<Self> {
        let kind = BrowserKind::Firefox;
        let path = match kind.installed_path() {
            Some(path) => path,
            #[cfg(target_os = "macos")]
            None => firefox_install::install(&firefox_applications()?)?,
            #[cfg(windows)]
            None => {
                install_windows_firefox()?;
                kind.installed_path().ok_or_else(|| {
                    io::Error::other(
                        "Firefox was not found after setup. Try installing it again in Settings.",
                    )
                })?
            }
        };
        Ok(Self { path, kind })
    }

    fn profile(&self, root: &Path) -> PathBuf {
        root.join("Profiles").join(self.kind.name())
    }

    pub fn has_live_pid(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        #[cfg(target_os = "macos")]
        let kind = crate::macos::identity(pid)
            .as_deref()
            .and_then(BrowserKind::from_bundle);
        #[cfg(windows)]
        let kind = crate::windows_guard::executable(pid)
            .and_then(|path| BrowserKind::from_exe(Path::new(&path).file_name()?.to_str()?));
        kind == Some(self.kind)
    }

    pub fn running_firefox_pid(&self, root: &Path) -> Option<u32> {
        if self.kind != BrowserKind::Firefox {
            return None;
        }
        let profile = self.profile(root);
        #[cfg(target_os = "macos")]
        return crate::macos::profile_pid("org.mozilla.firefox", profile.as_os_str());
        #[cfg(windows)]
        return firefox_lock_owner(&profile).filter(|&pid| self.has_live_pid(pid));
    }

    fn chromium_profile_argument(&self, root: &Path) -> std::ffi::OsString {
        let mut argument = std::ffi::OsString::from("--user-data-dir=");
        argument.push(self.profile(root));
        argument
    }

    #[cfg(target_os = "macos")]
    pub fn running_chromium_pid(&self, root: &Path) -> Option<u32> {
        if self.kind.gecko() {
            return None;
        }
        let (_, exe, _) = self.kind.details();
        let (bundle, _) = crate::macos::CATALOG.iter().find(|(_, id)| *id == exe)?;
        crate::macos::profile_pid(bundle, &self.chromium_profile_argument(root))
    }

    #[cfg(target_os = "macos")]
    pub fn system_default() -> Option<Self> {
        let kind = BrowserKind::from_bundle(&crate::macos::default_browser()?)?;
        Some(Self {
            path: kind.installed_path()?,
            kind,
        })
    }
    #[cfg(windows)]
    pub fn system_default() -> Option<Self> {
        let protocol: Vec<u16> = "https\0".encode_utf16().collect();
        let mut len = 32768;
        let mut buf = vec![0u16; len as usize];
        if unsafe {
            AssocQueryStringW(
                0,
                ASSOCSTR_EXECUTABLE,
                protocol.as_ptr(),
                std::ptr::null(),
                buf.as_mut_ptr(),
                &mut len,
            )
        } != 0
        {
            return None;
        }
        let path = PathBuf::from(String::from_utf16_lossy(
            &buf[..len.saturating_sub(1) as usize],
        ));
        let kind = BrowserKind::from_exe(path.file_name()?.to_str()?)?;
        path.is_file().then_some(Self { path, kind })
    }

    pub fn installed(default: Option<Self>) -> Vec<Self> {
        let default_kind = default.as_ref().map(|browser| browser.kind);
        default
            .into_iter()
            .chain(
                BrowserKind::ALL
                    .into_iter()
                    .filter(move |kind| Some(*kind) != default_kind)
                    .filter_map(|kind| {
                        Some(Self {
                            path: kind.installed_path()?,
                            kind,
                        })
                    }),
            )
            .collect()
    }

    pub fn launch(&self, root: &Path) -> io::Result<u32> {
        self.launch_page(root, "about:newtab")
    }

    pub fn launch_page(&self, root: &Path, page: &'static str) -> io::Result<u32> {
        #[cfg(target_os = "macos")]
        self.register_host()?;
        // Firefox's launcher may hand off to another PID before the add-on connects.
        if let Some(pid) = self.running_firefox_pid(root) {
            show(pid);
            return Ok(pid);
        }
        #[cfg(target_os = "macos")]
        let running = if self.kind.gecko() {
            presence(root, self.kind).map(|p| p.pid)
        } else {
            self.running_chromium_pid(root)
        };
        #[cfg(windows)]
        let running = presence(root, self.kind).map(|p| p.pid);
        if let Some(pid) = running.filter(|&pid| self.kind != BrowserKind::Firefox && show(pid)) {
            return Ok(pid);
        }
        let name = self.kind.name();
        let gecko = self.kind.gecko();
        let addon = match self.kind {
            BrowserKind::Firefox if page != "about:logins" => assets().ok()
                .map(|dir| dir.join("study-filters.xpi"))
                .filter(|xpi| xpi.is_file() && !self.profile(root)
                    .join("extensions/study-filters@study-assistant.local.xpi").is_file()),
            BrowserKind::LibreWolf => Some(assets()?.join("gecko")),
            _ => None,
        };
        let profile = self.profile(root);
        if !profile.exists() {
            if self.kind == BrowserKind::Firefox {
                clear_firefox_tabs(root)?;
            }
            fs::create_dir_all(&profile)?;
            layout::seed(&profile, name, gecko);
        }
        if self.kind == BrowserKind::Firefox {
            layout::firefox_study_defaults(&profile)?;
        }
        let mut c = Command::new(&self.path);
        let since = SystemTime::now();
        if gecko {
            c.args(["-no-remote", "-profile"])
                .arg(&profile)
                .arg(page);
        } else {
            c.arg(self.chromium_profile_argument(root))
                .args(["--no-first-run", "--no-default-browser-check"]);
            let scheme = if self.kind == BrowserKind::Edge {
                "edge"
            } else {
                "chrome"
            };
            c.arg(format!("{scheme}://extensions/"));
        }
        if addon.is_some() {
            c.env("MOZ_MARIONETTE", "1").env(
                "MOZ_MARIONETTE_PREF_STATE_ACROSS_RESTARTS",
                r#"{"marionette.port":0}"#,
            );
        }
        #[cfg(windows)]
        c.creation_flags(0x08000000);
        let child = c
            .env("STUDY_ASSISTANT_DATA", root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(ext) = addon {
            let helper = env::current_exe()?
                .with_file_name(format!("study-browser-link{}", env::consts::EXE_SUFFIX));
            let mut setup = Command::new(helper);
            #[cfg(windows)]
            setup.creation_flags(0x08000000);
            setup
                .arg("--setup")
                .arg(profile)
                .arg(ext)
                .arg(
                    since
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                        .to_string(),
                )
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
        }
        Ok(child.id())
    }
}

// Firefox opens parent.lock exclusively. Windows Restart Manager can identify
// the owner even after Study Assistant restarts or Firefox's launcher exits.
fn clear_firefox_tabs(root: &Path) -> io::Result<()> {
    match fs::remove_file(BrowserKind::Firefox.tabs_path(root)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub fn reset_firefox_profile(root: &Path) -> io::Result<()> {
    let root = root.canonicalize()?;
    let profile = root.join("Profiles").join("Firefox");
    if profile.canonicalize()? != profile {
        return Err(io::Error::other("The profile folder points to a different location."));
    }
    #[cfg(windows)]
    let open = match fs::File::open(profile.join("parent.lock")) {
        Ok(_) => false,
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    };
    #[cfg(target_os = "macos")]
    let open = crate::macos::profile_pid("org.mozilla.firefox", profile.as_os_str()).is_some();
    if open {
        return Err(io::Error::other("Close the study browser and try again."));
    }
    clear_firefox_tabs(&root)?;
    fs::remove_dir_all(&profile)?;
    fs::create_dir(&profile)?;
    layout::seed(&profile, "Firefox", true);
    layout::firefox_study_defaults(&profile)
}

#[cfg(windows)]
fn firefox_lock_owner(profile: &Path) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null;
    use windows_sys::Win32::{
        Foundation::{ERROR_SHARING_VIOLATION, ERROR_SUCCESS},
        System::RestartManager::{
            CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
            RmStartSession,
        },
    };

    let lock = std::path::absolute(profile.join("parent.lock")).ok()?;
    if fs::File::open(&lock).err()?.raw_os_error()? != ERROR_SHARING_VIOLATION as i32 {
        return None;
    }
    let file: Vec<u16> = lock.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut key = [0; CCH_RM_SESSION_KEY as usize + 1];
    let mut session = 0;
    unsafe {
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != ERROR_SUCCESS {
            return None;
        }
        let mut info: RM_PROCESS_INFO = std::mem::zeroed();
        let (mut needed, mut count, mut reasons) = (0, 1, 0);
        let found = RmRegisterResources(session, 1, &file.as_ptr(), 0, null(), 0, null())
            == ERROR_SUCCESS
            && RmGetList(session, &mut needed, &mut count, &mut info, &mut reasons)
                == ERROR_SUCCESS
            && count == 1;
        RmEndSession(session);
        found.then_some(info.Process.dwProcessId)
    }
}

#[cfg(windows)]
fn install_windows_firefox() -> io::Result<()> {
    let system_root = env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("Windows could not locate PowerShell."))?;
    let output = Command::new(system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .env_remove("PSModulePath")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("firefox_install_windows.ps1"),
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| io::Error::other("Windows could not start the Firefox setup helper."))?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let message = error.trim();
    Err(io::Error::other(if message.is_empty() {
        "Windows could not complete Firefox setup."
    } else {
        message
    }))
}

#[cfg(all(test, windows))]
#[test]
fn finds_the_owner_of_the_locked_firefox_profile() {
    use std::os::windows::fs::OpenOptionsExt;
    let profile = env::temp_dir().join(format!("study-lock-{}", std::process::id()));
    fs::create_dir(&profile).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(profile.join("parent.lock"))
        .unwrap();
    assert_eq!(firefox_lock_owner(&profile), Some(std::process::id()));
    drop(lock);
    assert_eq!(firefox_lock_owner(&profile), None);
    fs::remove_dir_all(profile).unwrap();
}

#[cfg(target_os = "macos")]
impl Browser {
    fn register_host(&self) -> io::Result<()> {
        let vendor = match self.kind {
            BrowserKind::Firefox => "Mozilla",
            BrowserKind::LibreWolf => "LibreWolf",
            BrowserKind::Chrome => "Google/Chrome",
            BrowserKind::Brave => "BraveSoftware/Brave-Browser",
            BrowserKind::Edge => "Microsoft Edge",
        };
        let dir = crate::macos::support()?
            .join(vendor)
            .join("NativeMessagingHosts");
        fs::create_dir_all(&dir)?;
        let mut manifest = serde_json::json!({"name":"study_assistant.policy","description":"Study Assistant session rules","path":env::current_exe()?.with_file_name("study-browser-link"),"type":"stdio"});
        if self.kind.gecko() {
            manifest["allowed_extensions"] =
                serde_json::json!(["study-filters@study-assistant.local"]);
        } else {
            manifest["allowed_origins"] =
                serde_json::json!(["chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/"]);
        }
        atomic(
            &dir.join("study_assistant.policy.json"),
            &serde_json::to_vec(&manifest)?,
        )
    }
}
