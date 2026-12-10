use serde::{Deserialize, Serialize};
use std::ptr::{null, null_mut};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, RwLock},
    thread,
    time::Duration,
};
use study_window_host::study_browser::{Policy, atomic};
use windows_sys::Win32::{Foundation::GlobalFree, Networking::WinInet::*};
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
struct Config {
    flags: u32,
    url: String,
}
fn options(flags: u32, url: *mut u16, write: bool) -> io::Result<Config> {
    unsafe {
        let mut opts = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: if write {
                    INTERNET_PER_CONN_FLAGS
                } else {
                    INTERNET_PER_CONN_FLAGS_UI
                },
                Value: INTERNET_PER_CONN_OPTIONW_0 { dwValue: flags },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
                Value: INTERNET_PER_CONN_OPTIONW_0 { pszValue: url },
            },
        ];
        let mut size = std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32;
        let mut list = INTERNET_PER_CONN_OPTION_LISTW {
            dwSize: size,
            pszConnection: null_mut(),
            dwOptionCount: 2,
            dwOptionError: 0,
            pOptions: opts.as_mut_ptr(),
        };
        let ptr = (&mut list as *mut INTERNET_PER_CONN_OPTION_LISTW).cast();
        let ok = if write {
            InternetSetOptionW(null(), INTERNET_OPTION_PER_CONNECTION_OPTION, ptr, size)
        } else {
            InternetQueryOptionW(
                null(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                ptr,
                &mut size,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if write {
            for option in [
                INTERNET_OPTION_SETTINGS_CHANGED,
                INTERNET_OPTION_PROXY_SETTINGS_CHANGED,
                INTERNET_OPTION_REFRESH,
            ] {
                InternetSetOptionW(null(), option, null(), 0);
            }
            return Ok(Config {
                flags,
                url: String::new(),
            });
        }
        let p = opts[1].Value.pszValue;
        let url = if p.is_null() {
            String::new()
        } else {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            GlobalFree(p.cast());
            s
        };
        Ok(Config {
            flags: opts[0].Value.dwValue,
            url,
        })
    }
}
fn current() -> io::Result<Config> {
    options(0, null_mut(), false)
}
fn set(c: &Config) -> io::Result<()> {
    let mut url: Vec<_> = c.url.encode_utf16().chain(Some(0)).collect();
    options(c.flags, url.as_mut_ptr(), true).map(|_| ())
}
#[derive(Serialize, Deserialize)]
struct Lease {
    before: Config,
    prefix: String,
}
fn owns(lease: &Lease, c: &Config) -> bool {
    c.flags == PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL
        && c.url
            .strip_prefix(&lease.prefix)
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|v| v.is_ascii_digit()))
}
fn recover(path: &Path) -> io::Result<()> {
    recover_with(path, current, set)
}
fn recover_with(
    path: &Path,
    read: impl FnOnce() -> io::Result<Config>,
    apply: impl FnOnce(&Config) -> io::Result<()>,
) -> io::Result<()> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let lease: Lease = serde_json::from_slice(&bytes)?;
    if owns(&lease, &read()?) {
        apply(&lease.before)?
    }
    std::fs::remove_file(path)
}
fn pac(p: &Policy, port: u16) -> String {
    let mut rules = std::collections::BTreeMap::new();
    for d in &p.sites {
        rules.insert(format!("@{d}"), true);
    }
    for d in &p.allowed_domains {
        rules.insert(format!("@{d}"), false);
    }
    format!(
        r#"var rules={};function FindProxyForURL(url,host){{if(new Date().getTime()>={}000)return "DIRECT";host=host.toLowerCase().replace(/\.$/,"");while(host){{var r=rules["@"+host];if(r===true)return "PROXY 127.0.0.1:{}";if(r===false)return "DIRECT";var i=host.indexOf(".");if(i<0)break;host=host.substring(i+1);}}return "DIRECT";}}"#,
        serde_json::to_string(&rules).unwrap(),
        p.end,
        port
    )
}
fn serve(listener: TcpListener, route: String, body: Arc<RwLock<String>>) {
    for mut s in listener.incoming().flatten() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(350)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
        let mut line = vec![];
        if BufReader::new((&mut s).take(8192))
            .read_until(b'\n', &mut line)
            .is_err()
        {
            continue;
        }
        let request = String::from_utf8_lossy(&line);
        let mut parts = request.split_ascii_whitespace();
        if parts.next() == Some("GET")
            && parts.next().is_some_and(|v| {
                v.strip_prefix(&route)
                    .is_some_and(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
            })
        {
            let b = body.read().unwrap();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                b.len(),
                *b
            );
        } else {
            let _ = s.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    }
}
pub fn helper(root: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let _lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(root.join("site-filter.lock"))?;
    let path = root.join("site-filter-restore.json");
    recover(&path)?;
    let mut lines = io::stdin().lock().lines();
    let Some(first) = lines.next().transpose()? else {
        return Ok(());
    };
    let first: Policy = serde_json::from_str(&first)?;
    // Never write a machine-scoped or administratively locked proxy configuration.
    use windows_sys::Win32::System::Registry::*;
    let dword = |key, sub: &str, name: &str| -> Option<u32> {
        let sub: Vec<u16> = sub.encode_utf16().chain(Some(0)).collect();
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut n = 4;
        let mut value = 0u32;
        (unsafe {
            RegGetValueW(
                key,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut value as *mut u32).cast(),
                &mut n,
            )
        } == 0)
            .then_some(value)
    };
    if dword(
        HKEY_LOCAL_MACHINE,
        r"Software\Policies\Microsoft\Windows\CurrentVersion\Internet Settings",
        "ProxySettingsPerUser",
    ) == Some(0)
        || [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].iter().any(|k| {
            dword(
                *k,
                r"Software\Policies\Microsoft\Internet Explorer\Control Panel",
                "Proxy",
            ) == Some(1)
        })
    {
        return Err(io::Error::other(
            "An administrator manages this PC’s network settings.",
        ));
    }
    let before = current()?;
    if before.flags & (PROXY_TYPE_PROXY | PROXY_TYPE_AUTO_PROXY_URL) != 0 {
        return Err(io::Error::other(
            "An existing network proxy is already in use.",
        ));
    }
    if before.flags & PROXY_TYPE_AUTO_DETECT != 0 {
        use windows_sys::Win32::Networking::WinHttp::*;
        let mut found = null_mut();
        let ok = unsafe {
            WinHttpDetectAutoProxyConfigUrl(
                WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A,
                &mut found,
            )
        };
        let error = io::Error::last_os_error();
        if !found.is_null() {
            unsafe {
                GlobalFree(found.cast());
            }
        }
        if ok != 0 || error.raw_os_error() != Some(12180) {
            return Err(io::Error::other(
                "The network’s automatic proxy could not be safely replaced.",
            ));
        }
    }
    let socket = TcpListener::bind("127.0.0.1:0")?;
    let port = socket.local_addr()?.port();
    let route = format!("/study-{}-{}/", std::process::id(), first.session_id);
    let lease = Lease {
        before,
        prefix: format!("http://127.0.0.1:{port}{route}"),
    };
    let body = Arc::new(RwLock::new(pac(&first, port)));
    let shared = body.clone();
    thread::spawn(move || serve(socket, route, shared));
    atomic(&path, &serde_json::to_vec(&lease)?)?;
    let result = (|| -> io::Result<()> {
        let mut p = first;
        let mut expected = lease.before.clone();
        loop {
            let c = Config {
                flags: PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL,
                url: format!("{}{}", lease.prefix, p.policy_revision),
            };
            let cur = current()?;
            if cur != expected {
                return Err(io::Error::other(
                    "Network settings changed outside the Wizard.",
                ));
            }
            *body.write().unwrap() = pac(&p, port);
            set(&c)?;
            if current()? != c {
                return Err(io::Error::other("Windows did not apply session blocking."));
            }
            expected = c;
            writeln!(io::stdout(), "ready")?;
            io::stdout().flush()?;
            let Some(next) = lines.next().transpose()? else {
                break;
            };
            if next == "stop" {
                break;
            }
            p = serde_json::from_str(&next)?;
        }
        Ok(())
    })();
    recover(&path)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, process::Command};
    #[test]
    fn restores_only_the_owned_configuration() {
        let path = env::temp_dir().join(format!("study-proxy-restore-{}.json", std::process::id()));
        let original = Config {
            flags: PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_DETECT,
            url: "previous disabled value".into(),
        };
        let lease = Lease {
            before: original.clone(),
            prefix: "http://127.0.0.1:35000/study-fixture/".into(),
        };
        for (suffix, restore) in [("3", true), ("4", true), ("other", false)] {
            atomic(&path, &serde_json::to_vec(&lease).unwrap()).unwrap();
            let cur = Config {
                flags: PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL,
                url: format!("{}{suffix}", lease.prefix),
            };
            let mut applied = false;
            recover_with(
                &path,
                || Ok(cur),
                |c| {
                    assert_eq!(c, &original);
                    applied = true;
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(applied, restore);
            assert!(!path.exists());
        }
    }
    // Uses an isolated Edge profile. Does not write Windows settings.
    #[test]
    #[ignore = "requires Microsoft Edge"]
    fn edge_loads_allowed_origin_and_rejects_blocked_origin() {
        let edge = std::path::PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap())
            .join("Microsoft/Edge/Application/msedge.exe");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut p = Policy {
            end: study_window_host::study_browser::epoch() + 300,
            sites: vec!["focus.test".into()],
            allowed_domains: vec!["school.focus.test".into()],
            ..Default::default()
        };
        let body = Arc::new(RwLock::new(pac(&p, port)));
        let content = body.clone();
        thread::spawn(move || serve(listener, "/fixture/".into(), content));
        let origin = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin_port = origin.local_addr().unwrap().port();
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = hits.clone();
        thread::spawn(move || {
            for mut s in origin.incoming().flatten() {
                s.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let mut b = [0; 8192];
                if s.read(&mut b).unwrap_or(0) > 0 {
                    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let _=s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: 16\r\n\r\nSTUDY_ORIGIN_OK!");
                }
            }
        });
        for (i, (host, allowed)) in [
            ("school.focus.test", true),
            ("x.focus.test", false),
            ("x.focus.test", true),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 2 {
                p.end = 1;
                *body.write().unwrap() = pac(&p, port);
            }
            let profile =
                env::temp_dir().join(format!("edge-study-test-{}-{i}", std::process::id()));
            let before = hits.load(std::sync::atomic::Ordering::SeqCst);
            let out = Command::new(&edge)
                .args([
                    "--headless",
                    "--no-first-run",
                    "--disable-gpu",
                    "--disable-background-networking",
                    "--disable-extensions",
                    "--dump-dom",
                ])
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg(format!("--proxy-pac-url=http://127.0.0.1:{port}/fixture/1"))
                .arg("--host-resolver-rules=MAP *.focus.test 127.0.0.1")
                .arg(format!("http://{host}:{origin_port}/lesson"))
                .output()
                .unwrap();
            let _ = fs::remove_dir_all(profile);
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).contains("STUDY_ORIGIN_OK!"),
                allowed,
                "{host} {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                hits.load(std::sync::atomic::Ordering::SeqCst) > before,
                allowed
            );
        }
    }
}
