//! Single-instance enforcement. A per-session named mutex ensures at most one
//! TokenPulse is running; a second launch focuses the existing window and
//! exits immediately (no duplicate windows / port conflicts).

use std::ffi::c_void;
use std::path::PathBuf;
use std::time::Duration;

use tauri::AppHandle;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(h_object: *mut c_void) -> i32;
}

const ERROR_ALREADY_EXISTS: u32 = 183;

/// The running build version, used by the single-instance upgrade handoff.
/// Bump this with each release so launching a newer build replaces the older
/// running instance instead of just focusing it.
pub const APP_VERSION: &str = "8.10.0";

fn app_data_dir() -> PathBuf {
    crate::logging::app_data_dir()
}

fn version_file() -> PathBuf {
    app_data_dir().join("app_version.txt")
}

fn upgrade_marker() -> PathBuf {
    app_data_dir().join("upgrade_requested.txt")
}

fn parse_version(s: &str) -> (u64, u64, u64) {
    let parts: Vec<u64> = s.split('.').filter_map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [a] => (*a, 0, 0),
        [a, b] => (*a, *b, 0),
        [a, b, c] => (*a, *b, *c),
        _ => (0, 0, 0),
    }
}

pub fn version_greater(a: &str, b: &str) -> bool {
    parse_version(a) > parse_version(b)
}

/// Record this build's version so a later launch can decide whether to replace
/// the running instance.
pub fn write_version_file() {
    let _ = std::fs::create_dir_all(app_data_dir());
    let _ = std::fs::write(version_file(), APP_VERSION);
}

/// Called when the single-instance mutex is already held. If this build is
/// NEWER than the running one, ask the old instance to exit and wait for the
/// mutex (config in the DB is never touched, so the switch is seamless).
/// Returns a guard when the takeover succeeded, or `None` to just focus the
/// existing window.
pub fn maybe_upgrade() -> Option<SingleInstance> {
    let running = std::fs::read_to_string(version_file()).unwrap_or_default();
    if version_greater(APP_VERSION, running.trim()) {
        let _ = std::fs::create_dir_all(app_data_dir());
        let _ = std::fs::write(upgrade_marker(), APP_VERSION);
        for _ in 0..60 {
            // ~15s in 250ms steps: the old instance polls the marker and exits.
            std::thread::sleep(Duration::from_millis(250));
            if let Some(guard) = acquire() {
                let _ = std::fs::remove_file(upgrade_marker());
                return Some(guard);
            }
        }
    }
    None
}

/// Background poll: when a newer build writes the upgrade marker, exit
/// gracefully so the new instance can take over (position/config are restored
/// from the DB and window-state, so the switch looks seamless).
pub fn poll_upgrade(handle: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let marker = upgrade_marker();
        if marker.exists() {
            let _ = std::fs::remove_file(&marker);
            crate::logging::info("upgrade requested by a newer build; exiting");
            handle.exit(0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_is_numeric() {
        assert!(version_greater("8.8.0", "8.7.0"));
        assert!(version_greater("8.10.0", "8.9.0"));
        assert!(version_greater("9.0.0", "8.99.99"));
        assert!(!version_greater("8.7.0", "8.8.0"));
        assert!(!version_greater("8.8.0", "8.8.0"));
        assert!(!version_greater("", "8.8.0"));
    }

    #[test]
    fn parse_version_tolerates_garbage() {
        assert_eq!(parse_version("8.8.0"), (8, 8, 0));
        assert_eq!(parse_version("8.8"), (8, 8, 0));
        assert_eq!(parse_version("not-a-version"), (0, 0, 0));
    }
}

/// Owns the named mutex; keep alive for the whole process lifetime.
pub struct SingleInstance(*mut c_void);

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Try to acquire the single-instance mutex.
/// Returns `Some(guard)` when this is the first instance (caller must keep the
/// guard alive), or `None` when another instance already owns it.
pub fn acquire() -> Option<SingleInstance> {
    unsafe {
        let name: Vec<u16> = "Local\\TokenPulse_SingleInstance\0".encode_utf16().collect();
        let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if handle.is_null() {
            // Failed to create the mutex at all — do not block startup.
            return Some(SingleInstance(std::ptr::null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            None
        } else {
            Some(SingleInstance(handle))
        }
    }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let target = &mut *(lparam.0 as *mut Option<HWND>);
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(hwnd, &mut buf);
    let title = String::from_utf16_lossy(&buf[..n as usize]);
    if title == "TokenPulse" {
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        if rect.right - rect.left > 100 && rect.bottom - rect.top > 100 {
            *target = Some(hwnd);
            return BOOL(0); // stop enumerating
        }
    }
    BOOL(1)
}

/// Bring the already-running TokenPulse window to the foreground.
pub fn focus_existing() {
    unsafe {
        let mut found: Option<HWND> = None;
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut _ as isize));
        if let Some(hwnd) = found {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}
