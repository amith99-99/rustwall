//! Lazy HTML / Web Wallpaper runner.
//! Spawns a separate `RustWall.exe --web-wallpaper <url> <parent_hwnd> <x> <y> <w> <h>`
//! process hosting a borderless WebView2 attached inside the desktop WorkerW.
//! Uses 0 MB RAM when no web wallpaper is selected!

use std::process::{Child, Command};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetParent, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
    HWND_TOP, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_CHILD, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};
use wry::{WebContext, WebViewBuilder};

pub struct WebWallpaper {
    child: Child,
}

impl WebWallpaper {
    pub fn spawn(url: &str, parent: HWND, x: i32, y: i32, w: i32, h: i32) -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let child = Command::new(exe)
            .args([
                "--web-wallpaper",
                url,
                &(parent.0 as isize).to_string(),
                &x.to_string(),
                &y.to_string(),
                &w.to_string(),
                &h.to_string(),
            ])
            .spawn()
            .map_err(|e| format!("spawn web wallpaper: {e}"))?;
        Ok(Self { child })
    }
}

impl Drop for WebWallpaper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Child process entry point for `--web-wallpaper`.
pub fn run_web_wallpaper_child(url: &str, parent_raw: isize, x: i32, y: i32, w: i32, h: i32) {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(w.max(64) as f64, h.max(64) as f64))
        .with_position(LogicalPosition::new(x as f64, y as f64))
        .build(&event_loop)
        .expect("Failed to create web wallpaper window");

    let hwnd = HWND(window.hwnd() as *mut _);
    unsafe {
        let st = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_STYLE, ((st & !WS_POPUP.0) | WS_CHILD.0 | WS_VISIBLE.0) as isize);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) as isize,
        );
        if parent_raw != 0 {
            let _ = SetParent(hwnd, HWND(parent_raw as *mut _));
        }
        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
    }

    let data_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("RustWall")
        .join("WebWallpaper");
    let _ = std::fs::create_dir_all(&data_dir);
    let mut ctx = WebContext::new(Some(data_dir));

    let target_url = if url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("file:///")
    {
        url.to_string()
    } else {
        format!("file:///{}", url.replace('\\', "/"))
    };

    let _webview = WebViewBuilder::with_web_context(&mut ctx)
        .with_url(&target_url)
        .with_background_color((8, 9, 12, 255))
        .build(&window)
        .expect("Failed to start WebView2 wallpaper");

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
        }
    });
}
