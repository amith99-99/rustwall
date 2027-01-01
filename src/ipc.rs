use serde::{Deserialize, Serialize};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};

pub const DAEMON_MSG_CLASS: PCWSTR = w!("RustWallDaemonMsgWnd_v1");
pub const IPC_MAGIC: usize = 0x5257_414C; // "RWAL"

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcCommand {
    ReloadConfig,
    SetWallpaper { id: String, monitor: Option<String> },
    TogglePause,
    SetPaused(bool),
    NextWallpaper,
    ToggleMute,
    SetWidgetEditMode(bool),
    OpenUi,
    Exit,
}

pub fn find_daemon_window() -> Option<HWND> {
    unsafe {
        let hwnd = FindWindowW(DAEMON_MSG_CLASS, PCWSTR::null()).ok()?;
        if hwnd.0.is_null() {
            None
        } else {
            Some(hwnd)
        }
    }
}

pub fn send_command(cmd: &IpcCommand) -> bool {
    let Some(hwnd) = find_daemon_window() else {
        return false;
    };
    let Ok(bytes) = serde_json::to_vec(cmd) else {
        return false;
    };
    let cds = COPYDATASTRUCT {
        dwData: IPC_MAGIC,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut _,
    };
    unsafe {
        let mut result: usize = 0;
        let ok = SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            1500,
            Some(&mut result),
        );
        ok.0 != 0
    }
}

pub unsafe fn decode_copydata(lparam: LPARAM) -> Option<IpcCommand> {
    let cds = &*(lparam.0 as *const COPYDATASTRUCT);
    if cds.dwData != IPC_MAGIC || cds.lpData.is_null() || cds.cbData == 0 {
        return None;
    }
    let slice = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
    serde_json::from_slice(slice).ok()
}
