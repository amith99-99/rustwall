use crate::icon;
use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, SetForegroundWindow,
    TrackPopupMenu, HICON, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAYICON: u32 = WM_APP + 42;
pub const ID_TRAY_OPEN: u32 = 1001;
pub const ID_TRAY_PAUSE: u32 = 1002;
pub const ID_TRAY_NEXT: u32 = 1003;
pub const ID_TRAY_MUTE: u32 = 1004;
pub const ID_TRAY_AUTOSTART: u32 = 1005;
pub const ID_TRAY_EXIT: u32 = 1006;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: Option<HICON>,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let hicon = icon::create_hicon(32);
        let mut tray = Self {
            hwnd,
            hicon,
            added: false,
        };
        tray.add();
        tray
    }

    pub fn add(&mut self) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: self.hicon.unwrap_or_default(),
            ..Default::default()
        };
        let tip: Vec<u16> = "RustWall — Live Wallpaper Engine"
            .encode_utf16()
            .collect();
        let copy_len = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        unsafe {
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        }
    }

    pub fn show_menu(
        &self,
        paused: bool,
        muted: bool,
        autostart: bool,
    ) -> u32 {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_OPEN as usize, w!("Open RustWall Studio"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let pause_label = if paused { w!("Resume Wallpaper") } else { w!("Pause Wallpaper") };
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_PAUSE as usize, pause_label);
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_NEXT as usize, w!("Next Wallpaper"));
            let mute_flag = if muted { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, MF_STRING | mute_flag, ID_TRAY_MUTE as usize, w!("Mute Video Audio"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let auto_flag = if autostart { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(
                menu,
                MF_STRING | auto_flag,
                ID_TRAY_AUTOSTART as usize,
                w!("Start with Windows"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT as usize, w!("Exit RustWall"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            cmd.0 as u32
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
        if let Some(h) = self.hicon.take() {
            unsafe {
                let _ = DestroyIcon(h);
            }
        }
    }
}
