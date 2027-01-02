//! Transparent per-pixel-alpha Direct2D widget overlay for CUSTOM VIDEO wallpapers.
//! Renders the exact same 7 Apple/Wallpaper-Engine-grade widgets transparently *over*
//! the hardware-decoded `IMFMediaEngine` video and *below* `SHELLDLL_DefView` desktop icons!
//!
//! Zero D3D11/DXGI swapchain overhead (~3-6 MB total RAM), smart FPS throttling
//! (1-4 FPS for clocks/stats/calendar, ~28 FPS when live audio visualizer is active).

use crate::config::AppConfig;
use crate::discover::WeatherInfo;
use crate::engine::audio::AudioSnapshot;
use crate::engine::d3d_renderer::{self, WidgetFonts, WidgetHitBox};
use crate::engine::media_info::NowPlaying;
use crate::engine::sysmon::SysStats;
use crate::win::desktop::DesktopHost;
use crate::win::monitors::MonitorInfo;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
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
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetWindowLongPtrW, RegisterClassW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow,
    GWLP_HWNDPARENT, GWL_EXSTYLE, HWND_BOTTOM, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

const WIDGET_WND_CLASS: PCWSTR = w!("RustWallWidgetWnd_v1");

#[derive(Debug, Clone)]
pub enum OverlayEvent {
    MoveWidget { key: &'static str, nx: f32, ny: f32 },
    CommitMove,
    ScaleDelta(f32),
    ExitEdit,
}

#[derive(Default)]
struct DragState {
    edit_mode: bool,
    hit_boxes: Vec<WidgetHitBox>,
    surf_w: f32,
    surf_h: f32,
    dragging_key: Option<&'static str>,
    grab_dx: f32,
    grab_dy: f32,
    drag_w: f32,
    drag_h: f32,
}

thread_local! {
    static DRAG_STATE: RefCell<DragState> = RefCell::new(DragState::default());
    static OVERLAY_EVENTS: RefCell<VecDeque<OverlayEvent>> = RefCell::new(VecDeque::new());
}

pub fn drain_events() -> Vec<OverlayEvent> {
    OVERLAY_EVENTS.with(|q| q.borrow_mut().drain(..).collect())
}

static REGISTERED: std::sync::Once = std::sync::Once::new();

fn lp_xy(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let editing = DRAG_STATE.with(|s| s.borrow().edit_mode);
    if !editing {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    match msg {
        WM_LBUTTONDOWN => {
            let (mx, my) = lp_xy(lparam);
            let picked = DRAG_STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(hb) = st.hit_boxes.iter().rev().find(|h| {
                    mx >= h.x - 8.0 && mx <= h.x + h.w + 8.0 && my >= h.y - 26.0 && my <= h.y + h.h + 8.0
                }).cloned() {
                    st.dragging_key = Some(hb.key);
                    st.grab_dx = mx - hb.x;
                    st.grab_dy = my - hb.y;
                    st.drag_w = hb.w;
                    st.drag_h = hb.h;
                    true
                } else {
                    false
                }
            });
            if picked {
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (mx, my) = lp_xy(lparam);
            let moved = DRAG_STATE.with(|s| {
                let st = s.borrow();
                if let Some(key) = st.dragging_key {
                    let denom_x = (st.surf_w - st.drag_w).max(1.0);
                    let denom_y = (st.surf_h - st.drag_h).max(1.0);
                    let mut nx = ((mx - st.grab_dx) / denom_x).clamp(0.0, 1.0);
                    let mut ny = ((my - st.grab_dy) / denom_y).clamp(0.0, 1.0);
                    // Magnetic snap to center & clean outer margins
                    for &snap in &[0.03_f32, 0.5, 0.97] {
                        if (nx - snap).abs() < 0.015 {
                            nx = snap;
                        }
                        if (ny - snap).abs() < 0.015 {
                            ny = snap;
                        }
                    }
                    Some((key, nx, ny))
                } else {
                    None
                }
            });
            if let Some((key, nx, ny)) = moved {
                OVERLAY_EVENTS.with(|q| q.borrow_mut().push_back(OverlayEvent::MoveWidget { key, nx, ny }));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let was_drag = DRAG_STATE.with(|s| s.borrow_mut().dragging_key.take().is_some());
            if was_drag {
                let _ = ReleaseCapture();
                OVERLAY_EVENTS.with(|q| q.borrow_mut().push_back(OverlayEvent::CommitMove));
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            if delta.abs() > 0.01 {
                OVERLAY_EVENTS.with(|q| q.borrow_mut().push_back(OverlayEvent::ScaleDelta(delta * 0.06)));
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            OVERLAY_EVENTS.with(|q| q.borrow_mut().push_back(OverlayEvent::ExitEdit));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B { // VK_ESCAPE
                OVERLAY_EVENTS.with(|q| q.borrow_mut().push_back(OverlayEvent::ExitEdit));
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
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
    edit_mode: bool,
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
                edit_mode: false,
            })
        }
    }

    pub fn set_edit_mode(&mut self, enable: bool) {
        if self.edit_mode == enable {
            return;
        }
        self.edit_mode = enable;
        DRAG_STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.edit_mode = enable;
            st.dragging_key = None;
            st.surf_w = self.width as f32;
            st.surf_h = self.height as f32;
        });
        unsafe {
            let mut ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if enable {
                ex &= !(WS_EX_TRANSPARENT.0 as isize);
                ex &= !(WS_EX_NOACTIVATE.0 as isize);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    self.pos_x,
                    self.pos_y,
                    self.width,
                    self.height,
                    SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
                let _ = SetForegroundWindow(self.hwnd);
            } else {
                ex |= WS_EX_TRANSPARENT.0 as isize;
                ex |= WS_EX_NOACTIVATE.0 as isize;
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_BOTTOM,
                    self.pos_x,
                    self.pos_y,
                    self.width,
                    self.height,
                    SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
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
        // Smart CPU-friendly refresh interval (60 FPS for active animations, 30 FPS for telemetry, 2 FPS idle)
        let min_interval = if self.edit_mode {
            Duration::from_millis(16) // ultra-responsive 60 FPS dragging!
        } else if (cfg.widgets.show_audio_bars && audio.level > 0.003)
            || ((cfg.widgets.music_mode || cfg.widgets.show_now_playing) && now_playing.playing)
            || cfg.widgets.show_analog_clock
            || cfg.widgets.show_seconds
        {
            Duration::from_millis(16) // silky 60 FPS for live visualizer, vinyl, second hand, media pill
        } else if cfg.widgets.show_weather || cfg.widgets.show_system_stats {
            Duration::from_millis(33) // smooth 30 FPS for animated weather & telemetry sparklines
        } else {
            Duration::from_millis(1000) // 1 FPS for static clock/calendar/battery (zero DWM bloat)
        };
        if !force && self.last_draw.elapsed() < min_interval {
            return;
        }
        self.last_draw = Instant::now();

        unsafe {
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
            let hit_boxes = d3d_renderer::draw_widgets(
                &rt,
                self.width as f32,
                self.height as f32,
                &self.fonts,
                cfg,
                audio,
                stats,
                now_playing,
                weather,
                self.edit_mode,
            );
            if self.edit_mode {
                DRAG_STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    st.hit_boxes = hit_boxes;
                    st.surf_w = self.width as f32;
                    st.surf_h = self.height as f32;
                });
            }
            let end_res = rt.EndDraw(None, None);

            // Check non-zero pixels rendered into DIB
            static LOGGED_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !LOGGED_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let byte_len = (self.width as usize) * (self.height as usize) * 4;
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
            if !self.edit_mode && self.last_z_fix.elapsed() >= Duration::from_secs(10) {
                self.last_z_fix = Instant::now();
                let z = if cfg.widgets.always_on_top { HWND_TOPMOST } else { HWND_BOTTOM };
                let _ = SetWindowPos(
                    self.hwnd,
                    z,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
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
