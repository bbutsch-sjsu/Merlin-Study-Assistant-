use serde_json::json;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
    time::Duration,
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
fn memory_enabled(root: &std::path::Path) -> bool {
    fs::read(root.join("settings.json"))
        .ok()
        .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        .is_some_and(|v| v["remember_tabs"] == true)
}

fn main() -> io::Result<()> {
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--setup")) {
        let args: Vec<_> = env::args_os().skip(2).collect();
        if args.len() != 3 {
            return Err(io::Error::other(
                "Expected study profile, filter directory and launch timestamp",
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
    let root = env::var_os("STUDY_ASSISTANT_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            #[cfg(target_os = "macos")]
            return study_window_host::macos::support()
                .unwrap_or_default()
                .join("Study Assistant");
            #[cfg(windows)]
            PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join("StudyAssistantPrototype/Desktop")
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
            if len > 1024 * 1024 {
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
    let browser = browser_process();
    let mut last = None;
    let mut revision = 0u64;
    let mut acknowledged = None;
    let mut heartbeat = 0;
    let mut last_memory = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(350)) {
            Ok(s) if s.get("appliedRevision").and_then(|v| v.as_u64()) == Some(revision) => {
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
                    if launched_profile && valid && memory_enabled(&root) {
                        atomic(&kind.tabs_path(&root), &serde_json::to_vec(tabs)?)?;
                        if !memory_enabled(&root) {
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
        let mut p: Policy = if alive {
            fs::read(root.join("study-profile-policy.json"))
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
                .unwrap_or_default()
        } else {
            Policy::default()
        };
        if p.end <= epoch() {
            p = Policy::default()
        }
        let memory = launched_profile && memory_enabled(&root);
        if last.as_ref() != Some(&p) || last_memory != Some(memory) {
            revision += 1;
            let mut update = json!(p);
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
            let bytes = serde_json::to_vec(&update)?;
            let mut out = io::stdout().lock();
            out.write_all(&(bytes.len() as u32).to_le_bytes())?;
            out.write_all(&bytes)?;
            out.flush()?;
            last = Some(p);
        }
        if let Some((pid, kind)) =
            browser.filter(|_| acknowledged == Some(revision) && epoch() >= heartbeat)
        {
            let _ = atomic(
                &kind.presence_path(&root),
                &serde_json::to_vec(&Presence {
                    pid,
                    at: epoch(),
                    policy: last.clone().unwrap_or_default(),
                })?,
            );
            heartbeat = epoch() + 2;
        }
    }
    Ok(())
}
