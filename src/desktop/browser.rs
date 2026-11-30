use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::UI::Shell::{ASSOCSTR_EXECUTABLE, AssocQueryStringW};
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
    fs::rename(tmp, path)
}
#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Policy {
    pub end: u64,
    pub sites: Vec<String>,
    pub debloat: bool,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Presence {
    pub pid: u32,
    pub at: u64,
    #[serde(default)]
    pub policy: Policy,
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
        let path = crate::executable(p.pid)?;
        let running = BrowserKind::from_exe(Path::new(&path).file_name()?.to_str()?)?;
        (running == browser).then_some(p)
    })
}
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

pub fn show(pid: u32) -> bool {
    pid != 0 && unsafe { EnumWindows(Some(activate), pid as isize) == 0 }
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
    const ALL: [Self; 5] = [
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

    pub fn presence_path(self, root: &Path) -> PathBuf {
        root.join(format!(
            "study-profile-ready-{}.json",
            self.name().to_ascii_lowercase()
        ))
    }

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

impl Browser {
    pub fn windows_default() -> Option<Self> {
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
        if let Some(p) = presence(root, self.kind) {
            if show(p.pid) {
                return Ok(p.pid);
            }
        }
        let name = self.kind.name();
        let gecko = self.kind.gecko();
        let profile = root.join("Profiles").join(name);
        if !profile.exists() {
            fs::create_dir_all(&profile)?;
            layout::seed(&profile, name, gecko);
        }
        let mut c = Command::new(&self.path);
        let since = SystemTime::now();
        if gecko {
            c.env("MOZ_MARIONETTE", "1")
                .env(
                    "MOZ_MARIONETTE_PREF_STATE_ACROSS_RESTARTS",
                    r#"{"marionette.port":0}"#,
                )
                .args(["-no-remote", "-profile"])
                .arg(&profile)
                .arg("about:newtab");
        } else {
            c.arg(format!("--user-data-dir={}", profile.display()))
                .args(["--no-first-run", "--no-default-browser-check"]);
            let scheme = if self.kind == BrowserKind::Edge {
                "edge"
            } else {
                "chrome"
            };
            c.arg(format!("{scheme}://extensions/"));
        }
        let child = c
            .env("STUDY_ASSISTANT_DATA", root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()?;
        if gecko {
            let ext = std::env::current_exe()?
                .parent()
                .unwrap()
                .join("browser/gecko");
            let helper = std::env::current_exe()?.with_file_name("study-browser-link.exe");
            Command::new(helper)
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
                .creation_flags(0x08000000)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
        }
        Ok(child.id())
    }
}
