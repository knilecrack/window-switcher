use crate::utils::{get_foreground_window, get_window_exe};
use anyhow::{Result, bail};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        },
    },
};

pub static IS_FOREGROUND_IN_BLACKLIST: AtomicBool = AtomicBool::new(false);

static BLACKLIST: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

#[derive(Debug)]
pub struct ForegroundWatcher {
    hook: HWINEVENTHOOK,
}

impl ForegroundWatcher {
    pub fn init(blacklist: &HashSet<String>) -> Result<Self> {
        // Always install the hook, so that a reload can add a blacklist later.
        set_blacklist(blacklist);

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
    update_foreground(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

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
