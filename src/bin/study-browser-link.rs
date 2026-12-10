#[cfg(windows)]
#[path = "../desktop/session_proxy.rs"]
mod session_proxy;
#[cfg(windows)]
#[path = "../desktop/local_dns.rs"]
mod local_dns;
use same_file::Handle;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    env, fs,
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use study_window_host::study_browser::{BrowserKind, Policy, Presence, atomic, epoch};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
};

// Only the launching browser's ancestry identifies the window exempt from app rules.
#[cfg(windows)]
fn browser_process() -> Option<(u32, BrowserKind)> {
    let mut processes = std::collections::HashMap::new();
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of_val(&entry) as u32;
        let mut ok = Process32FirstW(handle, &mut entry);
        while ok != 0 {
            let n = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            processes.insert(
                entry.th32ProcessID,
                (
                    entry.th32ParentProcessID,
                    String::from_utf16_lossy(&entry.szExeFile[..n]).to_ascii_lowercase(),
                ),
            );
            ok = Process32NextW(handle, &mut entry);
        }
        CloseHandle(handle);
    }
    let mut pid = std::process::id();
    for _ in 0..12 {
        let Some((parent, name)) = processes.get(&pid) else {
            break;
        };
        if let Some(kind) = BrowserKind::from_exe(name) {
            let kind=BrowserKind::from_process(pid).unwrap_or(kind);
            return Some((pid, kind));
        }
        pid = *parent;
    }
    None
}
#[cfg(target_os = "macos")]
fn browser_process() -> Option<(u32, BrowserKind)> {
    let mut pid = std::process::id();
    for _ in 0..12 {
        if let Some(kind) = study_window_host::macos::identity(pid)
            .as_deref()
            .and_then(BrowserKind::from_bundle)
        {
            return Some((pid, kind));
        }
        let out = std::process::Command::new("/bin/ps")
            .args(["-o", "ppid=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        pid = std::str::from_utf8(&out.stdout).ok()?.trim().parse().ok()?;
        if pid <= 1 {
            break;
        }
    }
    None
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct TabSettings {
    remember_tabs: bool,
}

// App writes replace these files atomically. Hold the previous file open so its
// identity cannot be recycled, even for a same-size replacement with the same mtime.
#[derive(Default)]
struct JsonFile<T> {
    identity: Option<(Handle, SystemTime, u64)>,
    value: T,
}

impl<T: DeserializeOwned + Default> JsonFile<T> {
    fn refresh(&mut self, path: &Path) -> bool {
        let identity = fs::File::open(path)
            .and_then(|file| {
                let metadata = file.metadata()?;
                Ok((
                    Handle::from_file(file)?,
                    metadata.modified()?,
                    metadata.len(),
                ))
            })
            .ok();
        if identity == self.identity {
            return false;
        }
        self.value = identity
            .as_ref()
            .and_then(|(handle, _, _)| {
                serde_json::from_reader(BufReader::new(handle.as_file())).ok()
            })
            .unwrap_or_default();
        self.identity = identity;
        true
    }
}

const NATIVE_LIMIT: usize = 1024 * 1024;

fn write_frame(out: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    if payload.len() > NATIVE_LIMIT {
        return Err(io::Error::other(
            "Native message exceeds the browser frame limit",
        ));
    }
    out.write_all(&(payload.len() as u32).to_le_bytes())?;
    out.write_all(payload)
}

fn send_update(out: &mut impl Write, update: &serde_json::Value) -> io::Result<()> {
    let message = serde_json::to_string(update)?;
    if message.len() <= NATIVE_LIMIT {
        write_frame(out, message.as_bytes())?;
    } else {
        // Serialized JSON has no literal control characters. Escaping it inside a
        // fragment can at most double its length, so each envelope fits the limit.
        let mut remaining = message.as_str();
        while !remaining.is_empty() {
            let end = remaining.floor_char_boundary((NATIVE_LIMIT / 3).min(remaining.len()));
            let (part, rest) = remaining.split_at(end);
            let frame = json!({"policyFragment": part, "finalFragment": rest.is_empty()});
            write_frame(out, &serde_json::to_vec(&frame)?)?;
            remaining = rest;
        }
    }
    out.flush()
}

fn main() -> io::Result<()> {
    #[cfg(windows)]
    if env::args().nth(1).as_deref()==Some("--configure-browsers"){
        use study_window_host::study_browser::{components,WINDOWS_DATA_FOLDER};
        let root=PathBuf::from(env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("Missing user data folder"))?).join(WINDOWS_DATA_FOLDER);
        let choices=env::args().skip(2).map(|s|match s.as_str(){"firefox"=>Ok(BrowserKind::Firefox),"chromium"=>Ok(BrowserKind::Chromium),_=>Err(io::Error::other("Unknown browser choice"))}).collect::<io::Result<Vec<_>>>()?;
        for k in &choices { components::provision(*k)?; }
        return components::save(&root,&choices)
    }
    #[cfg(windows)]
    if env::args().nth(1).as_deref()==Some("--session-websites") {
        let root=PathBuf::from(env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("Missing Windows data folder"))?).join(study_window_host::study_browser::WINDOWS_DATA_FOLDER);
        if let Err(e)=session_proxy::helper(&root){println!("error {e}");return Err(e)} return Ok(())
    }
    #[cfg(windows)]
    if env::args().nth(1).as_deref() == Some("--dns-forward") {
        let upstream = env::args().nth(2).and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::other("Expected upstream DNS IP:port after --dns-forward"))?;
        let port = env::args().nth(3).map_or(Ok(53), |s| s.parse::<u16>()).map_err(io::Error::other)?;
        let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Missing LOCALAPPDATA"))?)
            .join(study_window_host::study_browser::WINDOWS_DATA_FOLDER);
        return local_dns::run(upstream, port, root);
    }
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--setup")) {
        let args: Vec<_> = env::args_os().skip(2).collect();
        if args.len() != 3 {
            return Err(io::Error::other(
                "Expected study profile, filter package and launch timestamp",
            ));
        }
        let millis = args[2]
            .to_string_lossy()
            .parse::<u64>()
            .map_err(io::Error::other)?;
        return study_window_host::study_browser::load_filters(
            PathBuf::from(&args[0]),
            PathBuf::from(&args[1]),
            std::time::UNIX_EPOCH + Duration::from_millis(millis),
        );
    }
    let launched_profile = env::var_os("STUDY_ASSISTANT_DATA").is_some();
    let browser = browser_process();
    // Firefox can keep the add-on installed. Only the launched study profile can apply rules.
    if !launched_profile && matches!(browser, Some((_, BrowserKind::Firefox | BrowserKind::Chromium))) {
        return Ok(());
    }
    let root = env::var_os("STUDY_ASSISTANT_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            #[cfg(target_os = "macos")]
            return study_window_host::macos::support()
                .unwrap_or_default()
                .join("Study Assistant");
            #[cfg(windows)]
            PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join(study_window_host::study_browser::WINDOWS_DATA_FOLDER)
        });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut head = [0; 4];
            if input.read_exact(&mut head).is_err() {
                break;
            }
            let len = u32::from_le_bytes(head) as usize;
            if len > NATIVE_LIMIT {
                break;
            }
            let mut data = vec![0; len];
            if input.read_exact(&mut data).is_err() {
                break;
            }
            if tx
                .send(serde_json::from_slice::<serde_json::Value>(&data).unwrap_or_default())
                .is_err()
            {
                break;
            }
        }
    });
    let policy_path = root.join("study-profile-policy.json");
    let settings_path = root.join("settings.json");
    let mut policy_file = JsonFile::<Policy>::default();
    let mut settings = JsonFile::<TabSettings>::default();
    let inactive = Policy::default();
    let mut last_active = None;
    let mut revision = 0u64;
    let mut acknowledged = None;
    let mut heartbeat = 0;
    let mut last_memory = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(350)) {
            Ok(s)
                if s.get("appliedRevision").and_then(|v| v.as_u64()) == Some(revision)
                    && s["policyVersion"] == 2 =>
            {
                acknowledged = Some(revision);
                heartbeat = 0;
            }
            Ok(message) => {
                if let (Some((_, kind)), Some(tabs)) = (browser, message["tabs"].as_array()) {
                    let valid = tabs.iter().all(|t| {
                        t.as_str().is_some_and(|s| {
                            url::Url::parse(s).is_ok_and(|u| {
                                matches!(u.scheme(), "http" | "https")
                                    && u.has_host()
                                    && u.username().is_empty()
                                    && u.password().is_none()
                            })
                        })
                    });
                    settings.refresh(&settings_path);
                    if launched_profile && valid && settings.value.remember_tabs {
                        atomic(&kind.tabs_path(&root), &serde_json::to_vec(tabs)?)?;
                        settings.refresh(&settings_path);
                        if !settings.value.remember_tabs {
                            let _ = fs::remove_file(kind.tabs_path(&root));
                        }
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
        #[cfg(target_os = "macos")]
        let alive = fs::File::open(root.join("study-profile-session.lock"))
            .is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        #[cfg(windows)]
        let alive = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join("study-profile-session.lock"))
            .err()
            .and_then(|e| e.raw_os_error())
            == Some(32);
        let policy_changed = (launched_profile || alive) && policy_file.refresh(&policy_path);
        let active = alive && policy_file.value.end > epoch();
        let policy = if active || launched_profile {
            &policy_file.value
        } else {
            &inactive
        };
        settings.refresh(&settings_path);
        let memory = launched_profile && settings.value.remember_tabs;
        if last_active != Some(active) || ((active || launched_profile) && policy_changed) || last_memory != Some(memory)
        {
            revision += 1;
            let mut update = json!(policy);
            if !active {
                update["end"] = json!(0);
                update["session_id"] = json!(0);
                update["temporary_links"] = json!([]);
            }
            update["revision"] = json!(revision);
            update["rememberTabs"] = json!(memory);
            if let Some((pid, kind)) = browser {
                update["launch"] = json!(pid);
                if memory && last_memory.is_none() {
                    update["restoreTabs"] = fs::read(kind.tabs_path(&root))
                        .ok()
                        .and_then(|v| serde_json::from_slice(&v).ok())
                        .unwrap_or(json!([]));
                }
            }
            last_memory = Some(memory);
            send_update(&mut io::stdout().lock(), &update)?;
            last_active = Some(active);
        }
        if let Some((pid, kind)) =
            browser.filter(|_| acknowledged == Some(revision) && epoch() >= heartbeat)
        {
            let _ = atomic(
                &kind.presence_path(&root),
                &serde_json::to_vec(&Presence {
                    pid,
                    at: epoch(),
                    session_id: if active { policy.session_id } else { 0 },
                    policy_revision: policy.policy_revision,
                })?,
            );
            heartbeat = epoch() + 2;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_update_round_trips_through_bounded_frames() {
        let update = json!({
            "revision": 9,
            "sites": (0..8327).map(|i| format!("distracting-site-{i}.example")).collect::<Vec<_>>(),
            "restoreTabs": ["https://example.org/".to_owned() + &"é\\\"".repeat(155_000)]
        });
        let mut bytes = vec![];
        send_update(&mut bytes, &update).unwrap();
        let mut data = bytes.as_slice();
        let mut joined = String::new();
        let mut count = 0;
        while !data.is_empty() {
            let mut length = [0u8; 4];
            data.read_exact(&mut length).unwrap();
            let length = u32::from_le_bytes(length) as usize;
            assert!(length <= NATIVE_LIMIT);
            let frame: serde_json::Value = serde_json::from_slice(&data[..length]).unwrap();
            data = &data[length..];
            assert_eq!(frame["finalFragment"], data.is_empty());
            joined.push_str(frame["policyFragment"].as_str().unwrap());
            count += 1;
        }
        assert!(count > 1);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&joined).unwrap(),
            update
        );
    }

    #[test]
    fn cache_detects_same_size_same_time_atomic_replacements_and_removal() {
        let path = env::temp_dir().join(format!("study-cache-{}.json", std::process::id()));
        let mut cache = JsonFile::<u64>::default();
        atomic(&path, b"11").unwrap();
        assert!(cache.refresh(&path));
        assert_eq!(cache.value, 11);
        assert!(!cache.refresh(&path));
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let replacement = path.with_extension("replacement");
        fs::write(&replacement, b"12").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(time)
            .unwrap();
        fs::rename(replacement, &path).unwrap();
        assert!(cache.refresh(&path));
        assert_eq!(cache.value, 12);
        fs::remove_file(&path).unwrap();
        assert!(cache.refresh(&path));
        assert_eq!(cache.value, 0);
    }
}
