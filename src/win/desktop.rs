use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetWindowLongPtrW, SendMessageTimeoutW, SetParent,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_BOTTOM,
    SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOW, WS_CHILD,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

const PROGMAN_CLASS: PCWSTR = w!("Progman");
const WORKERW_CLASS: PCWSTR = w!("WorkerW");
const SHELLDLL_CLASS: PCWSTR = w!("SHELLDLL_DefView");

#[derive(Debug, Clone, Copy)]
pub struct DesktopHost {
    pub parent: HWND,
    pub insert_after: HWND,
    pub is_modern_24h2: bool,
}

unsafe extern "system" fn find_classic_workerw(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let shell = FindWindowExW(hwnd, HWND::default(), SHELLDLL_CLASS, PCWSTR::null())
        .unwrap_or_default();
    if !shell.0.is_null() {
        let workerw = FindWindowExW(HWND::default(), hwnd, WORKERW_CLASS, PCWSTR::null())
            .unwrap_or_default();
        if !workerw.0.is_null() {
            *(lparam.0 as *mut HWND) = workerw;
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Discovers the proper Windows desktop parent HWND behind desktop icons.
/// Supports BOTH:
/// - Classic Windows 10 / Windows 11 <= 23H2 (top-level sibling WorkerW)
/// - Modern Windows 11 24H2 / 25H2 Build 26100+ (child WorkerW inside Progman below SHELLDLL_DefView)
pub fn acquire_desktop_host() -> Option<DesktopHost> {
    unsafe {
        let progman = FindWindowW(PROGMAN_CLASS, PCWSTR::null()).ok()?;
        if progman.0.is_null() {
            return None;
        }

        // Ask Progman to spawn the WorkerW layer behind icons
        let mut res: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0x0000_000D),
            LPARAM(0x0000_0001),
            SMTO_NORMAL,
            1000,
            Some(&mut res),
        );

        // 1. Check classic top-level sibling WorkerW first
        let mut classic_workerw = HWND::default();
        let _ = EnumWindows(
            Some(find_classic_workerw),
            LPARAM(&mut classic_workerw as *mut HWND as isize),
        );
        if !classic_workerw.0.is_null() {
            return Some(DesktopHost {
                parent: classic_workerw,
                insert_after: HWND_BOTTOM,
                is_modern_24h2: false,
            });
        }

        // 2. Check modern Windows 11 24H2+ (SHELLDLL_DefView & WorkerW are children of Progman)
        let shell_child =
            FindWindowExW(progman, HWND::default(), SHELLDLL_CLASS, PCWSTR::null())
                .unwrap_or_default();
        if !shell_child.0.is_null() {
            // Ensure the child WorkerW exists inside Progman
            let mut workerw_child =
                FindWindowExW(progman, shell_child, WORKERW_CLASS, PCWSTR::null())
                    .unwrap_or_default();
            if workerw_child.0.is_null() {
                let _ = SendMessageTimeoutW(
                    progman,
                    0x052C,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_NORMAL,
                    1000,
                    Some(&mut res),
                );
                workerw_child =
                    FindWindowExW(progman, HWND::default(), WORKERW_CLASS, PCWSTR::null())
                        .unwrap_or_default();
            }
            if !workerw_child.0.is_null() {
                // Attach directly INSIDE the child WorkerW (Windows 11 24H2+ wallpaper host!)
                // This sits strictly below SHELLDLL_DefView (icons) and covers the static wallpaper.
                return Some(DesktopHost {
                    parent: workerw_child,
                    insert_after: windows::Win32::UI::WindowsAndMessaging::HWND_TOP,
                    is_modern_24h2: true,
                });
            }
            return Some(DesktopHost {
                parent: progman,
                insert_after: shell_child,
                is_modern_24h2: true,
            });
        }

        // Fallback: send classic (0, 0) and retry classic scan
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            1000,
            Some(&mut res),
        );
        let mut retry = HWND::default();
        let _ = EnumWindows(
            Some(find_classic_workerw),
            LPARAM(&mut retry as *mut HWND as isize),
        );
        if !retry.0.is_null() {
            return Some(DesktopHost {
                parent: retry,
                insert_after: HWND_BOTTOM,
                is_modern_24h2: false,
            });
        }

        Some(DesktopHost {
            parent: progman,
            insert_after: HWND_BOTTOM,
            is_modern_24h2: false,
        })
    }
}

/// Convert virtual screen coordinates (may be negative for multi-monitor) into parent-client coords.
pub fn screen_to_host_rect(host: DesktopHost, vx: i32, vy: i32, vw: i32, vh: i32) -> (i32, i32, i32, i32) {
    unsafe {
        let mut pt = windows::Win32::Foundation::POINT { x: vx, y: vy };
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(host.parent, &mut pt);
        (pt.x, pt.y, vw, vh)
    }
}

/// Attach a wallpaper window cleanly behind desktop icons without stealing focus or blocking clicks.
pub fn attach_to_desktop(hwnd: HWND, host: DesktopHost, vx: i32, vy: i32, vw: i32, vh: i32) {
    unsafe {
        // Style: borderless child window (matches Windows' own WorkerW child inside Progman)
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let new_style = (style & !(WS_POPUP.0)) | WS_CHILD.0 | WS_VISIBLE.0;
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);

        // Extended style: toolwindow + no-activate + mouse-transparent.
        // IMPORTANT: Do NOT set WS_EX_LAYERED on a D3D11/DXGI swapchain child HWND on Win11 24H2+,
        // because layered redirection turns the hardware swapchain output solid black!
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let new_ex =
            (ex_style & !(WS_EX_LAYERED.0)) | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex as isize);

        let _ = SetParent(hwnd, host.parent);

        let (x, y, w, h) = screen_to_host_rect(host, vx, vy, vw, vh);
        let _ = SetWindowPos(
            hwnd,
            host.insert_after,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

/// Refresh Windows desktop so original static wallpaper returns cleanly on exit.
pub fn refresh_desktop() {
    unsafe {
        if let Ok(progman) = FindWindowW(PROGMAN_CLASS, PCWSTR::null()) {
            let _ = RedrawWindow(
                progman,
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
            let _ = InvalidateRect(progman, None, true);
        }
    }
}
