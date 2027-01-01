//! Embeds any Windows executable (.exe) cleanly behind desktop icons inside WorkerW,
//! closing it cleanly when switching wallpapers or exiting RustWall.

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible, SetParent,
    SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, HWND_TOP, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
};

struct FindCtx {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn enum_find_pid(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut FindCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == ctx.pid && IsWindowVisible(hwnd).as_bool() {
        ctx.found = hwnd;
        return BOOL(0);
    }
    BOOL(1)
}

pub struct AppWallpaper {
    child: Child,
}

impl AppWallpaper {
    pub fn spawn(exe_path: &Path, parent: HWND, w: i32, h: i32) -> Result<Self, String> {
        if !exe_path.exists() {
            return Err("Executable not found".to_string());
        }
        let child = Command::new(exe_path)
            .spawn()
            .map_err(|e| format!("launch app wallpaper: {e}"))?;
        let pid = child.id();

        // Wait up to 4s for the app's main window to appear
        let start = Instant::now();
        let mut target = HWND::default();
        while start.elapsed() < Duration::from_secs(4) {
            let mut ctx = FindCtx {
                pid,
                found: HWND::default(),
            };
            unsafe {
                let _ = EnumWindows(
                    Some(enum_find_pid),
                    LPARAM(&mut ctx as *mut FindCtx as isize),
                );
            }
            if !ctx.found.0.is_null() {
                target = ctx.found;
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        if !target.0.is_null() {
            unsafe {
                let st = GetWindowLongPtrW(target, GWL_STYLE) as u32;
                let clean = (st & !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_BORDER.0 | WS_POPUP.0))
                    | WS_CHILD.0
                    | WS_VISIBLE.0;
                SetWindowLongPtrW(target, GWL_STYLE, clean as isize);
                let ex = GetWindowLongPtrW(target, GWL_EXSTYLE) as u32;
                SetWindowLongPtrW(
                    target,
                    GWL_EXSTYLE,
                    (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize,
                );
                let _ = SetParent(target, parent);
                let _ = SetWindowPos(
                    target,
                    HWND_TOP,
                    0,
                    0,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
            }
        }

        Ok(Self { child })
    }
}

impl Drop for AppWallpaper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
