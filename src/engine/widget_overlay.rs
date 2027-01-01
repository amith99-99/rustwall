//! Transparent per-pixel-alpha Direct2D widget overlay for CUSTOM VIDEO wallpapers.
//! Renders the exact same 7 Apple/Wallpaper-Engine-grade widgets transparently *over*
//! the hardware-decoded `IMFMediaEngine` video and *below* `SHELLDLL_DefView` desktop icons!
//!
//! Zero D3D11/DXGI swapchain overhead (~3-6 MB total RAM), smart FPS throttling
//! (1-4 FPS for clocks/stats/calendar, ~28 FPS when live audio visualizer is active).

use crate::config::AppConfig;
use crate::discover::WeatherInfo;
use crate::engine::audio::AudioSnapshot;
use crate::engine::d3d_renderer::{self, WidgetFonts};
use crate::engine::media_info::NowPlaying;
use crate::engine::sysmon::SysStats;
use crate::win::desktop::DesktopHost;
use crate::win::monitors::MonitorInfo;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, RegisterClassW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow, GWLP_HWNDPARENT,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

const WIDGET_WND_CLASS: PCWSTR = w!("RustWallWidgetWnd_v1");

static REGISTERED: std::sync::Once = std::sync::Once::new();

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn any_widget_enabled(cfg: &AppConfig) -> bool {
    let wg = &cfg.widgets;
    wg.show_clock
        || wg.show_analog_clock
        || wg.show_system_stats
        || wg.show_battery
        || wg.show_calendar
        || wg.show_now_playing
        || wg.show_greeting
        || wg.show_weather
        || wg.music_mode
        || wg.show_audio_bars
}

pub struct WidgetOverlay {
    hwnd: HWND,
    pos_x: i32,
    pos_y: i32,
    width: i32,
    height: i32,
    hdc_mem: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    _d2d_factory: ID2D1Factory,
    d2d_dc_rt: ID2D1DCRenderTarget,
    fonts: WidgetFonts,
    last_draw: Instant,
    last_z_fix: Instant,
}

impl WidgetOverlay {
    pub fn new(info: &MonitorInfo, _host: DesktopHost) -> Result<Self, String> {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            REGISTERED.call_once(|| {
                let wc = windows::Win32::UI::WindowsAndMessaging::WNDCLASSW {
                    lpfnWndProc: Some(widget_wnd_proc),
                    hInstance: hinst.into(),
                    lpszClassName: WIDGET_WND_CLASS,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);
            });

            // Rainmeter-grade "On Desktop" overlay window:
            // Top-level WS_POPUP with per-pixel alpha (WS_EX_LAYERED) + click-through (WS_EX_TRANSPARENT)
            // + no focus/taskbar (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) + owned by Progman (survives Win+D!)
            // + pinned strictly at HWND_BOTTOM (always BELOW all apps like Chrome/Studio/games,
            //   and always ABOVE IMFMediaEngine hardware-decoded video!).
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                WIDGET_WND_CLASS,
                w!("RustWall Widgets"),
                WS_POPUP,
                info.x,
                info.y,
                info.width,
                info.height,
                None,
                None,
                hinst,
                None,
            )
            .map_err(|e| format!("CreateWindowExW widget overlay: {e}"))?;

            // Set Progman as OWNER (NOT parent!) so Win+D / Show Desktop never hides widgets
            if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) {
                if !progman.0.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
                }
            }

            let _ = SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                info.x,
                info.y,
                info.width,
                info.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

            // Create 32-bit premultiplied BGRA DIB section for crisp per-pixel alpha
            let hdc_mem = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: info.width,
                    biHeight: -info.height, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(hdc_mem, &bi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection: {e}"))?;
            let old_obj = SelectObject(hdc_mem, hbmp);

            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let d2d_dc_rt = d2d_factory
                .CreateDCRenderTarget(&props)
                .map_err(|e| format!("CreateDCRenderTarget: {e}"))?;

            let fonts = WidgetFonts::new(info.height.max(1) as u32);

            Ok(Self {
                hwnd,
                pos_x: info.x,
                pos_y: info.y,
                width: info.width,
                height: info.height,
                hdc_mem,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                _d2d_factory: d2d_factory,
                d2d_dc_rt,
                fonts,
                last_draw: Instant::now() - Duration::from_secs(5),
                last_z_fix: Instant::now(),
            })
        }
    }

    pub fn update(
        &mut self,
        cfg: &AppConfig,
        audio: &AudioSnapshot,
        stats: &SysStats,
        now_playing: &NowPlaying,
        weather: &WeatherInfo,
        force: bool,
    ) {
        // Smart CPU-friendly refresh interval
        let min_interval = if (cfg.widgets.show_audio_bars && audio.level > 0.005)
            || (cfg.widgets.music_mode && now_playing.playing)
        {
            Duration::from_millis(33) // ~30 FPS for live music bars / spinning vinyl
        } else if cfg.widgets.show_analog_clock || cfg.widgets.show_seconds {
            Duration::from_millis(200) // ~5 FPS smooth second hand
        } else {
            Duration::from_millis(1000) // 1 FPS for clock/stats/calendar/battery/media/weather
        };
        if !force && self.last_draw.elapsed() < min_interval {
            return;
        }
        self.last_draw = Instant::now();

        unsafe {
            // Clear DIB to full transparent (0,0,0,0)
            let byte_len = (self.width as usize) * (self.height as usize) * 4;
            if !self.bits.is_null() {
                std::ptr::write_bytes(self.bits, 0, byte_len);
            }

            let rc = RECT {
                left: 0,
                top: 0,
                right: self.width,
                bottom: self.height,
            };
            let bind_res = self.d2d_dc_rt.BindDC(self.hdc_mem, &rc);
            if let Err(e) = bind_res {
                crate::engine::log_line(&format!("WidgetOverlay BindDC FAILED: {e}"));
                return;
            }
            let rt: ID2D1RenderTarget = match windows::core::Interface::cast(&self.d2d_dc_rt) {
                Ok(r) => r,
                Err(e) => {
                    crate::engine::log_line(&format!("WidgetOverlay cast FAILED: {e}"));
                    return;
                }
            };
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            d3d_renderer::draw_widgets(
                &rt,
                self.width as f32,
                self.height as f32,
                &self.fonts,
                cfg,
                audio,
                stats,
                now_playing,
                weather,
            );
            let end_res = rt.EndDraw(None, None);

            // Check non-zero pixels rendered into DIB
            static LOGGED_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !LOGGED_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let slice = std::slice::from_raw_parts(self.bits, byte_len);
                let nonzero = slice.chunks_exact(4).filter(|p| p[3] > 0).count();
                crate::engine::log_line(&format!("WidgetOverlay EndDraw={end_res:?} nonzero_alpha_px={nonzero}"));
            }

            let size = SIZE {
                cx: self.width,
                cy: self.height,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let pt_dst = POINT {
                x: self.pos_x,
                y: self.pos_y,
            };
            let blend = BLENDFUNCTION {
                BlendOp: 0, // AC_SRC_OVER
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1, // AC_SRC_ALPHA
            };
            let ulw_res = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pt_dst),
                Some(&size),
                self.hdc_mem,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            if self.last_z_fix.elapsed() >= Duration::from_secs(2) {
                self.last_z_fix = Instant::now();
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            static LOGGED_ULW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !LOGGED_ULW.swap(true, std::sync::atomic::Ordering::Relaxed) {
                crate::engine::log_line(&format!("WidgetOverlay ULW={ulw_res:?}"));
            }
        }
    }
}

impl Drop for WidgetOverlay {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc_mem.0.is_null() {
                let _ = SelectObject(self.hdc_mem, self.old_obj);
                let _ = DeleteObject(self.hbmp);
                let _ = DeleteDC(self.hdc_mem);
            }
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
