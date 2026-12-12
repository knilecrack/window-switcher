use crate::app::{IDM_CONFIGURE, IDM_EXIT, IDM_STARTUP, NAME, WM_USER_TRAYICON};

use anyhow::{Result, anyhow};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyIcon, DestroyMenu,
            GetCursorPos, HMENU, LR_DEFAULTCOLOR, LookupIconIdFromDirectoryEx, MF_CHECKED,
            MF_STRING, MF_UNCHECKED, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
            TrackPopupMenu,
        },
    },
};
use windows::core::{PCWSTR, w};

const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");
const TEXT_CONFIGURE: PCWSTR = w!("Configure");
const TEXT_STARTUP: PCWSTR = w!("Startup");
const TEXT_EXIT: PCWSTR = w!("Exit");

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
}

impl TrayIcon {
    pub fn create() -> Self {
        let data = Self::create_nid();
        Self { data }
    }

    pub fn register(&mut self, hwnd: HWND) -> Result<()> {
        self.data.hWnd = hwnd;
        unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }
            .ok()
            .map_err(|e| anyhow!("Fail to add trayicon, {}", e))
    }

    pub fn exist(&mut self) -> bool {
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) }.as_bool()
    }

    pub fn show(&mut self, startup: bool) -> Result<()> {
        let hwnd = self.data.hWnd;
        let mut cursor = POINT::default();
        unsafe {
            SetForegroundWindow(hwnd)
                .ok()
                .map_err(|e| anyhow!("Fail to set foreground window, {}", e))?;
            GetCursorPos(&mut cursor).map_err(|e| anyhow!("Fail to get cursor pos, {}", e))?;
            let hmenu = self
                .create_menu(startup)
                .map_err(|e| anyhow!("Fail to create menu, {}", e))?;
            let ret = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                cursor.x,
                cursor.y,
                None,
                hwnd,
                None,
            )
            .ok();
            let _ = DestroyMenu(hmenu);
            ret.map_err(|e| anyhow!("Fail to show popup menu, {}", e))?
        };
        Ok(())
    }

    fn create_nid() -> NOTIFYICONDATAW {
        // SAFETY: ICON_BYTES is a valid embedded .ico file
        let offset = unsafe {
            LookupIconIdFromDirectoryEx(ICON_BYTES.as_ptr(), true, 0, 0, LR_DEFAULTCOLOR)
        };
        let icon_data = &ICON_BYTES[offset as usize..];
        // SAFETY: icon_data points to valid icon resource data
        let hicon =
            unsafe { CreateIconFromResourceEx(icon_data, true, 0x30000, 0, 0, LR_DEFAULTCOLOR) }
                .expect("Failed to load embedded icon resource - this is a compile-time asset");
        // SAFETY: NAME is a valid wide string constant
        let mut tooltip: Vec<u16> = unsafe { NAME.as_wide() }.to_vec();
        tooltip.resize(128, 0);
        tooltip.pop();
        tooltip.push(0);
        // This conversion is infallible because we've resized to exactly 128 elements
        let tooltip: [u16; 128] = tooltip.try_into().expect("tooltip buffer size mismatch");
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            uID: WM_USER_TRAYICON,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_USER_TRAYICON,
            hIcon: hicon,
            szTip: tooltip,
            ..Default::default()
        }
    }

    fn create_menu(&mut self, startup: bool) -> Result<HMENU> {
        let startup_flags = if startup { MF_CHECKED } else { MF_UNCHECKED };
        unsafe {
            let hmenu = CreatePopupMenu().map_err(|err| anyhow!("Failed to create menu, {err}"))?;
            let ret = (|| -> Result<()> {
                AppendMenuW(hmenu, MF_STRING, IDM_CONFIGURE as usize, TEXT_CONFIGURE)?;
                AppendMenuW(hmenu, startup_flags, IDM_STARTUP as usize, TEXT_STARTUP)?;
                AppendMenuW(hmenu, MF_STRING, IDM_EXIT as usize, TEXT_EXIT)?;
                Ok(())
            })();
            if let Err(err) = ret {
                let _ = DestroyMenu(hmenu);
                return Err(err);
            }
            Ok(hmenu)
        }
    }

    pub fn show_balloon(&mut self, title: &str, message: &str) -> Result<()> {
        let mut info_title: Vec<u16> = title.encode_utf16().collect();
        info_title.resize(63, 0);
        info_title.push(0);
        // This conversion is infallible because we've resized to exactly 64 elements
        let info_title: [u16; 64] = info_title
            .try_into()
            .expect("info_title buffer size mismatch");

        let mut info: Vec<u16> = message.encode_utf16().collect();
        info.resize(255, 0);
        info.push(0);
        // This conversion is infallible because we've resized to exactly 256 elements
        let info: [u16; 256] = info.try_into().expect("info buffer size mismatch");

        self.data.uFlags = NIF_INFO;
        self.data.szInfoTitle = info_title;
        self.data.szInfo = info;
        self.data.dwInfoFlags = NIIF_INFO;

        // SAFETY: self.data contains valid NOTIFYICONDATAW structure
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) }
            .ok()
            .map_err(|e| anyhow!("Failed to show balloon notification, {}", e))?;

        // Reset flags
        self.data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        Ok(())
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        debug!("trayicon destroyed");
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}
