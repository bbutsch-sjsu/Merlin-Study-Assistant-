use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SW_MINIMIZE, ShowWindowAsync,
};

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

fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn executable(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut path = vec![0_u16; 32768];
    let mut len = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    Some(path.to_lowercase())
}

#[derive(Default)]
pub struct ForegroundGuard {
    previous: (HWND, u32),
}
impl ForegroundGuard {
    pub fn sample(
        &mut self,
        apps: &[String],
        active: impl FnOnce() -> bool,
    ) -> Option<(String, bool)> {
        return self.sample_except(apps, 0, active);
    }
    pub fn sample_except(
        &mut self,
        apps: &[String],
        study_pid: u32,
        active: impl FnOnce() -> bool,
    ) -> Option<(String, bool)> {
        let hwnd = unsafe { GetForegroundWindow() };
        let pid = if hwnd.is_null() { 0 } else { owner(hwnd) };
        if self.previous == (hwnd, pid) {
            return None;
        }
        self.previous = (hwnd, pid);
        if pid == 0 || pid == study_pid {
            return None;
        }
        let path = executable(pid)?;
        let app = Path::new(&path).file_name()?.to_str()?.to_string();
        if !(apps.contains(&app)
            || apps.contains(&path)
            || product(&app).is_some_and(|(_, _, id)| apps.iter().any(|a| a == id)))
            || unsafe { GetForegroundWindow() } != hwnd
            || owner(hwnd) != pid
            || unsafe { IsIconic(hwnd) } != 0
            || !active()
        {
            return None;
        }
        let minimized = unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) } != 0;
        if minimized {
            self.previous = (std::ptr::null_mut(), 0);
        }
        Some((app, minimized))
    }
}
#[path = "desktop/browser.rs"]
pub mod study_browser;
