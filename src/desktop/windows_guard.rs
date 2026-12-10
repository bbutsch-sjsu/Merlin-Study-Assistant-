use std::path::Path;
use windows_sys::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_MINIMIZE, SW_SHOWMINNOACTIVE, ShowWindowAsync,
};

use crate::product;
fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

pub(crate) fn executable(pid: u32) -> Option<String> {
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

fn selected<'a>(path: &'a str, apps: &[String]) -> Option<&'a str> {
    let exe = Path::new(path).file_name()?.to_str()?;
    let id = crate::steam::identify(Path::new(path)).or_else(|| product(exe).map(|(_, _, id)| id));
    apps.iter()
        .any(|item| {
            item.eq_ignore_ascii_case(exe)
                || item.eq_ignore_ascii_case(path)
                || id.is_some_and(|id| item.eq_ignore_ascii_case(id))
        })
        .then_some(exe)
}

unsafe extern "system" fn list_visible(hwnd: HWND, data: LPARAM) -> BOOL {
    if unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 } {
        unsafe { &mut *(data as *mut Vec<(HWND, u32)>) }.push((hwnd, owner(hwnd)));
    }
    1
}

#[derive(Default)]
pub struct ForegroundGuard {
    previous: (HWND, u32),
}
impl ForegroundGuard {
    pub fn minimize_open(
        &mut self,
        apps: &[String],
        exempt: u32,
        active: impl Fn() -> bool,
    ) -> Option<String> {
        self.previous = (std::ptr::null_mut(), 0);
        let mut windows: Vec<(HWND, u32)> = Vec::new();
        unsafe { EnumWindows(Some(list_visible), (&mut windows as *mut Vec<_>) as LPARAM) };
        let mut failure = None;
        for (hwnd, pid) in windows {
            if !active() {
                break;
            }
            if pid == 0 || pid == exempt {
                continue;
            }
            let Some(path) = executable(pid) else {
                continue;
            };
            let Some(app) = selected(&path, apps) else {
                continue;
            };
            if owner(hwnd) == pid
                && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
                && active()
                && unsafe { ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE) } == 0
            {
                failure.get_or_insert_with(|| app.to_owned());
            }
        }
        failure
    }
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
        let app = selected(&path, apps)?;
        if unsafe { GetForegroundWindow() } != hwnd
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
        Some((app.to_owned(), minimized))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
    };

    struct TestWindow(HWND);
    impl Drop for TestWindow {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.0) };
        }
    }

    // Offscreen tool windows belong only to this test process. Exercise the real top-level
    // window enumerator, the study PID exemption, and repeated minimization after restoring.
    #[test]
    fn sweep_minimizes_all_selected_windows_on_start_and_resume() {
        let selected_path = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let selected_apps = [selected_path];
        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        let mut windows = Vec::new();
        for _ in 0..8 {
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_OVERLAPPEDWINDOW,
                    -4000,
                    -4000,
                    16,
                    16,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            windows.push(TestWindow(hwnd));
        }
        let mut guard = ForegroundGuard::default();
        for _ in 0..3 {
            for window in &windows {
                unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
            }
            guard.minimize_open(&selected_apps, std::process::id(), || true);
            guard.minimize_open(&selected_apps, 0, || false);
            assert!(windows.iter().all(|w| unsafe { IsIconic(w.0) == 0 }));
            assert_eq!(guard.minimize_open(&selected_apps, 0, || true), None);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 }
                {
                    unsafe { DispatchMessageW(&msg) };
                }
                if windows.iter().all(|w| unsafe { IsIconic(w.0) != 0 }) {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "selected window stayed visible"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn match_product_aliases_and_exact_user_paths() {
        let apps = vec!["discord.exe".into(), r"C:\Games\Lesson.exe".into()];
        for exe in ["discord.exe", "DiscorDPTB.exe", "DiscordCanary.exe"] {
            let path = format!(r"D:\Installed\{exe}");
            assert_eq!(selected(&path, &apps), Some(exe));
        }
        assert!(selected(r"c:\games\lesson.exe", &apps).is_some());
        assert!(selected(r"D:\Unrelated\lesson.exe", &apps).is_none());
        assert!(selected(r"C:\Discord\discord-helper.exe", &apps).is_none());
    }
}
use std::{
    cell::RefCell,
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{
    Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
    WindowsAndMessaging::{
        EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    },
};

thread_local! {
    static GAME: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
}

unsafe extern "system" fn game_activated(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if hwnd.is_null() {
        return;
    }
    GAME.with(|target| {
        let target = target.borrow();
        let Some((path, until)) = target.as_ref() else {
            return;
        };
        if Instant::now() < *until
            && unsafe { GetForegroundWindow() } == hwnd
            && executable(owner(hwnd)).as_deref() == Some(path.as_str())
            && unsafe { GetForegroundWindow() } == hwnd
        {
            unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) };
        }
    });
}

fn game_running(path: &str) -> bool {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut info: PROCESSENTRY32W = std::mem::zeroed();
        info.dwSize = std::mem::size_of_val(&info) as u32;
        let mut has = Process32FirstW(snap, &mut info);
        let mut found = false;
        while has != 0 {
            let len = info
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szExeFile.len());
            if String::from_utf16_lossy(&info.szExeFile[..len])
                .eq_ignore_ascii_case("AnimalCrossing.exe")
                && executable(info.th32ProcessID).as_deref() == Some(path)
            {
                found = true;
                break;
            }
            has = Process32NextW(snap, &mut info);
        }
        CloseHandle(snap);
        found
    }
}

#[derive(Default)]
pub struct AnimalCrossingGuard {
    target: Option<(String, Instant)>,
    hook: HWINEVENTHOOK,
    file: Option<File>,
    retry: Option<Instant>,
    warned: bool,
}

impl AnimalCrossingGuard {
    pub fn blocks_new_launches(&self) -> bool {
        self.file.is_some()
    }

    pub fn sync(&mut self, target: Option<(&str, Instant)>) -> bool {
        if self.target.as_ref().map(|(p, t)| (p.as_str(), *t)) != target {
            self.clear();
            if let Some((p, t)) = target {
                self.target = Some((p.to_owned(), t));
                GAME.with(|g| *g.borrow_mut() = Some((p.to_lowercase(), t)));
                self.hook = unsafe {
                    SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        std::ptr::null_mut(),
                        Some(game_activated),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
            }
        }
        let Some((p, _)) = target else { return false };
        if self.file.is_some() || self.retry.is_some_and(|at| Instant::now() < at) {
            return false;
        }
        self.retry = Some(Instant::now() + Duration::from_millis(500));
        if game_running(&p.to_lowercase()) {
            return false;
        }
        // Only hold the selected image. No file contents or permissions are changed.
        match OpenOptions::new().read(true).share_mode(0).open(p) {
            Ok(file) => {
                self.file = Some(file);
                false
            }
            Err(_) => !std::mem::replace(&mut self.warned, true),
        }
    }
    fn clear(&mut self) {
        self.file = None;
        GAME.with(|g| *g.borrow_mut() = None);
        if !self.hook.is_null() {
            unsafe { UnhookWinEvent(self.hook) };
            self.hook = std::ptr::null_mut()
        }
        self.target = None;
        self.retry = None;
        self.warned = false;
    }
}
impl Drop for AnimalCrossingGuard {
    fn drop(&mut self) {
        self.clear()
    }
}
#[cfg(test)]
mod game_launch_tests {
    use super::*;
    #[test]
    fn selected_copy_is_locked_only_until_release_or_drop() {
        let dir = std::env::temp_dir().join(format!("study-game-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let game = dir.join("AnimalCrossing.exe");
        let other = dir.join("other.exe");
        for path in [&game, &other] {
            std::fs::write(path, b"fixture").unwrap();
        }
        let until = Instant::now() + Duration::from_secs(60);
        let mut guard = AnimalCrossingGuard::default();
        for _ in 0..2 {
            assert!(!guard.sync(Some((game.to_str().unwrap(), until))));
            assert!(guard.blocks_new_launches());
            assert_eq!(File::open(&game).unwrap_err().raw_os_error(), Some(32));
            assert!(File::open(&other).is_ok());
            guard.sync(None);
            assert!(!guard.blocks_new_launches());
            assert!(File::open(&game).is_ok());
        }
        guard.sync(Some((game.to_str().unwrap(), until)));
        drop(guard);
        assert!(File::open(&game).is_ok());
        std::fs::remove_file(game).unwrap();
        std::fs::remove_file(other).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
