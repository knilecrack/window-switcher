use crate::utils::{get_foreground_window, get_window_exe, list_windows};
use anyhow::{Result, bail};
use indexmap::IndexSet;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            EVENT_SYSTEM_FOREGROUND, IsWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        },
    },
};

pub static IS_FOREGROUND_IN_BLACKLIST: AtomicBool = AtomicBool::new(false);

static BLACKLIST: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// Windows in the order they were first seen, oldest first. Windows doesn't expose the
/// creation time of a window, but a new window normally comes to the foreground.
static SEEN_WINDOWS: LazyLock<Mutex<IndexSet<isize>>> = LazyLock::new(Default::default);

#[derive(Debug)]
pub struct ForegroundWatcher {
    hook: HWINEVENTHOOK,
}

impl ForegroundWatcher {
    pub fn init(blacklist: &HashSet<String>) -> Result<Self> {
        // Always install the hook, so that a reload can add a blacklist later.
        set_blacklist(blacklist);

        // The real order of windows opened before us is unknown, z-order is the best guess.
        for windows in list_windows(false, false, true, false)?.values() {
            sort_by_creation(windows.iter().map(|(hwnd, _)| *hwnd));
        }

        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_invalid() {
            bail!("Failed to watch foreground");
        }

        info!("foreground watcher start");

        Ok(Self { hook })
    }
}

/// Replaces the blacklist and re-evaluates the current foreground window.
pub fn set_blacklist(blacklist: &HashSet<String>) {
    *BLACKLIST.lock() = blacklist.iter().map(|v| v.to_lowercase()).collect();
    update_foreground(get_foreground_window());
}

/// Sorts windows given in z-order (topmost first) by creation, oldest first.
pub fn sort_by_creation(windows: impl Iterator<Item = HWND>) -> Vec<HWND> {
    let windows: IndexSet<isize> = windows.map(|v| v.0 as isize).collect();
    let mut seen = SEEN_WINDOWS.lock();
    // Windows that never came to the foreground: the topmost is most likely the newest
    seen.extend(windows.iter().rev());
    seen.iter()
        .filter(|v| windows.contains(*v))
        .map(|v| HWND(*v as _))
        .collect()
}

/// Remembers a window and forgets the closed ones, as their handles can be reused.
fn track_window(hwnd: HWND) {
    let mut seen = SEEN_WINDOWS.lock();
    if seen.insert(hwnd.0 as isize) {
        seen.retain(|v| unsafe { IsWindow(Some(HWND(*v as _))) }.as_bool());
    }
}

fn update_foreground(hwnd: HWND) {
    if BLACKLIST.lock().is_empty() {
        IS_FOREGROUND_IN_BLACKLIST.store(false, Ordering::SeqCst);
        return;
    }
    let exe = match get_window_exe(hwnd) {
        Some(v) => v.to_lowercase(),
        None => return,
    };
    let is_in_blacklist = BLACKLIST.lock().contains(&exe);
    IS_FOREGROUND_IN_BLACKLIST.store(is_in_blacklist, Ordering::SeqCst);
    debug!("foreground {exe} {is_in_blacklist}");
}

impl Drop for ForegroundWatcher {
    fn drop(&mut self) {
        debug!("foreground watcher destroyed");
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _dw_event_thread: u32,
    _dwms_event_time: u32,
) {
    track_window(hwnd);
    update_foreground(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_by_creation() {
        let sort = |ids: &[isize]| -> Vec<isize> {
            sort_by_creation(ids.iter().map(|v| HWND(*v as _)))
                .iter()
                .map(|v| v.0 as isize)
                .collect()
        };
        assert_eq!(sort(&[3, 2, 1]), [1, 2, 3]);
        // Using the windows changes the z-order, but not the creation order
        assert_eq!(sort(&[2, 3, 1]), [1, 2, 3]);
        // New windows go last, closed windows are skipped
        assert_eq!(sort(&[4, 1, 3]), [1, 3, 4]);
    }

    #[test]
    fn test_set_blacklist_replaces_previous() {
        set_blacklist(&HashSet::from(["Foo.exe".to_string()]));
        assert!(BLACKLIST.lock().contains("foo.exe"));
        IS_FOREGROUND_IN_BLACKLIST.store(true, Ordering::SeqCst);
        set_blacklist(&HashSet::new());
        assert!(BLACKLIST.lock().is_empty());
        assert!(!IS_FOREGROUND_IN_BLACKLIST.load(Ordering::SeqCst));
    }
}
