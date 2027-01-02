pub mod app_player;
pub mod audio;
pub mod d3d_renderer;
pub mod image_loader;
pub mod media_info;
pub mod shaders;
pub mod sysmon;
pub mod video_player;
pub mod web_player;
pub mod widget_art;
pub mod widget_overlay;

use crate::config::{AppConfig, MonitorMode, WallpaperKind};
use crate::discover::{self, WeatherInfo};
use crate::ipc::{self, IpcCommand, DAEMON_MSG_CLASS};
use crate::win::desktop::{self, DesktopHost};
use crate::win::monitors::{self, MonitorInfo};
use crate::win::power;
use crate::win::tray::{
    TrayIcon, ID_TRAY_AUTOSTART, ID_TRAY_EXIT, ID_TRAY_MUTE, ID_TRAY_NEXT, ID_TRAY_OPEN,
    ID_TRAY_PAUSE, WM_TRAYICON,
};
use app_player::AppWallpaper;
use audio::AudioCapture;
use d3d_renderer::D3DRenderer;
use media_info::MediaPoller;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysmon::SysMonitor;
use video_player::VideoPlayer;
use web_player::WebWallpaper;
use widget_overlay::WidgetOverlay;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, MSG,
    MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_COPYDATA, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK,
    WM_QUIT, WM_RBUTTONUP, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

const WALL_WND_CLASS: PCWSTR = w!("RustWallSurfaceWnd_v1");
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;

thread_local! {
    static PENDING_CMDS: RefCell<VecDeque<IpcCommand>> = RefCell::new(VecDeque::new());
    static DISPLAY_CHANGED: RefCell<bool> = RefCell::new(false);
    static TASKBAR_RECREATED: RefCell<bool> = RefCell::new(false);
    static SESSION_LOCKED: RefCell<bool> = RefCell::new(false);
    static TASKBAR_MSG: RefCell<u32> = RefCell::new(0);
    static TRAY_ACTION: RefCell<u32> = RefCell::new(0);
}

pub fn log_line(msg: &str) {
    use std::io::Write;
    let path = crate::config::AppConfig::config_path()
        .parent()
        .map(|p| p.join("engine.log"))
        .unwrap_or_else(|| std::path::PathBuf::from("engine.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}

/// Sleep for `dur` while immediately waking on ANY Win32 message (prevents desktop / Explorer right-click lag!).
fn pump_wait(dur: Duration) {
    let ms = dur.as_millis().min(u32::MAX as u128) as u32;
    if ms == 0 {
        return;
    }
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

pub fn trim_working_set() {
    unsafe {
        let proc = windows::Win32::System::Threading::GetCurrentProcess();
        let _ = windows::Win32::System::Threading::SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
    }
}

fn needs_audio(cfg: &AppConfig) -> bool {
    if cfg.widgets.show_audio_bars {
        return true;
    }
    if cfg.active_wallpaper == "shader:audiospectrum" {
        return true;
    }
    cfg.per_monitor.values().any(|v| v == "shader:audiospectrum")
}

struct MonitorSurface {
    info: MonitorInfo,
    host: DesktopHost,
    hwnd: HWND,
    renderer: Option<D3DRenderer>,
    video: Option<VideoPlayer>,
    web: Option<WebWallpaper>,
    app: Option<AppWallpaper>,
    widget_overlay: Option<WidgetOverlay>,
    loaded_id: String,
    loaded_kind: Option<WallpaperKind>,
}

impl MonitorSurface {
    fn new(info: MonitorInfo, host: DesktopHost) -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                WALL_WND_CLASS,
                w!("RustWall Surface"),
                WS_POPUP,
                0,
                0,
                info.width,
                info.height,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            desktop::attach_to_desktop(hwnd, host, info.x, info.y, info.width, info.height);
            // Lazy renderer: only spin up D3D11/D2D when a non-video wallpaper needs it!
            Some(Self {
                info,
                host,
                hwnd,
                renderer: None,
                video: None,
                web: None,
                app: None,
                widget_overlay: None,
                loaded_id: String::new(),
                loaded_kind: None,
            })
        }
    }

    fn is_external(&self) -> bool {
        self.video.is_some() || self.web.is_some() || self.app.is_some()
    }

    fn sync_video_overlay(&mut self, cfg: &AppConfig) {
        if self.is_external() && widget_overlay::any_widget_enabled(cfg) {
            if self.widget_overlay.is_none() {
                match WidgetOverlay::new(&self.info, self.host) {
                    Ok(ov) => {
                        log_line(&format!("WidgetOverlay OK for {} ({}x{})", self.info.name, self.info.width, self.info.height));
                        self.widget_overlay = Some(ov);
                    }
                    Err(e) => {
                        log_line(&format!("WidgetOverlay FAILED for {}: {}", self.info.name, e));
                    }
                }
            }
        } else {
            self.widget_overlay = None;
        }
    }

    fn apply_wallpaper(&mut self, cfg: &AppConfig, force: bool) {
        let item = cfg.wallpaper_for_monitor(&self.info.name);
        if !force && self.loaded_id == item.id {
            // Update live video audio/speed settings & widget overlay without reloading video
            if let Some(v) = &self.video {
                v.set_muted(cfg.visual.video_muted);
                v.set_volume(cfg.visual.video_volume);
                v.set_speed(cfg.visual.video_speed);
            }
            self.sync_video_overlay(cfg);
            return;
        }

        // Tear down previous external media & overlay if switching away
        self.video = None;
        self.web = None;
        self.app = None;
        self.widget_overlay = None;

        match &item.kind {
            WallpaperKind::Shader(preset) => {
                if self.renderer.is_none() {
                    self.renderer = match D3DRenderer::new(self.hwnd, self.info.width as u32, self.info.height as u32) {
                        Ok(r) => {
                            log_line(&format!("D3DRenderer OK for {} ({}x{})", self.info.name, self.info.width, self.info.height));
                            Some(r)
                        }
                        Err(e) => {
                            log_line(&format!("D3DRenderer FAILED for {}: {}", self.info.name, e));
                            None
                        }
                    };
                }
                if let Some(r) = &mut self.renderer {
                    r.clear_media();
                    let _ = preset;
                }
                self.loaded_id = item.id.clone();
                self.loaded_kind = Some(item.kind.clone());
            }
            WallpaperKind::Image | WallpaperKind::Gif => {
                if self.renderer.is_none() {
                    self.renderer = D3DRenderer::new(self.hwnd, self.info.width as u32, self.info.height as u32).ok();
                }
                if let Some(r) = &mut self.renderer {
                    let _ = r.load_media_file(Path::new(&item.path));
                }
                self.loaded_id = item.id.clone();
                self.loaded_kind = Some(item.kind.clone());
            }
            WallpaperKind::Video => {
                // Free the entire D3D11/D2D shader renderer while playing video — huge RAM savings!
                self.renderer = None;
                let mut vp = VideoPlayer::new(self.hwnd).ok();
                if let Some(v) = &mut vp {
                    if v.load_file(Path::new(&item.path)).is_ok() {
                        v.set_muted(cfg.visual.video_muted);
                        v.set_volume(cfg.visual.video_volume);
                        v.set_speed(cfg.visual.video_speed);
                        if !cfg.paused {
                            v.play();
                        }
                    } else {
                        vp = None;
                    }
                }
                self.video = vp;
                self.loaded_id = item.id.clone();
                self.loaded_kind = Some(item.kind.clone());
                self.sync_video_overlay(cfg);
            }
            WallpaperKind::Web => {
                self.renderer = None;
                self.web = WebWallpaper::spawn(
                    &item.path,
                    self.hwnd,
                    self.info.x,
                    self.info.y,
                    self.info.width,
                    self.info.height,
                )
                .ok();
                self.loaded_id = item.id.clone();
                self.loaded_kind = Some(item.kind.clone());
                self.sync_video_overlay(cfg);
            }
            WallpaperKind::App => {
                self.renderer = None;
                self.app = AppWallpaper::spawn(
                    Path::new(&item.path),
                    self.hwnd,
                    self.info.width,
                    self.info.height,
                )
                .ok();
                self.loaded_id = item.id.clone();
                self.loaded_kind = Some(item.kind.clone());
                self.sync_video_overlay(cfg);
            }
        }
        trim_working_set();
    }

    fn set_paused(&self, paused: bool) {
        if let Some(v) = &self.video {
            if paused {
                v.pause();
            } else {
                v.play();
            }
        }
    }

    fn set_muted(&self, muted: bool) {
        if let Some(v) = &self.video {
            v.set_muted(muted);
        }
    }
}

impl Drop for MonitorSurface {
    fn drop(&mut self) {
        self.widget_overlay = None;
        self.video = None;
        self.web = None;
        self.app = None;
        self.renderer = None;
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn wall_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn msg_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_MSG.with(|c| *c.borrow());
    if tb_msg != 0 && msg == tb_msg {
        TASKBAR_RECREATED.with(|c| *c.borrow_mut() = true);
        return LRESULT(0);
    }

    match msg {
        WM_COPYDATA => {
            if let Some(cmd) = ipc::decode_copydata(lparam) {
                PENDING_CMDS.with(|q| q.borrow_mut().push_back(cmd));
                return LRESULT(1);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            DISPLAY_CHANGED.with(|c| *c.borrow_mut() = true);
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let ev = wparam.0;
            if ev == WTS_SESSION_LOCK {
                SESSION_LOCKED.with(|c| *c.borrow_mut() = true);
            } else if ev == WTS_SESSION_UNLOCK {
                SESSION_LOCKED.with(|c| *c.borrow_mut() = false);
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONDBLCLK {
                TRAY_ACTION.with(|c| *c.borrow_mut() = ID_TRAY_OPEN);
            } else if ev == WM_RBUTTONUP {
                TRAY_ACTION.with(|c| *c.borrow_mut() = 0xFFFF); // signal: open menu
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CREATE => {
            let _ = lparam.0 as *const CREATESTRUCTW;
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn spawn_ui() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--ui").spawn();
    }
}

fn rebuild_surfaces(cfg: &AppConfig, host: DesktopHost) -> Vec<MonitorSurface> {
    let mons = monitors::list_monitors();
    let mut surfaces = Vec::new();
    match cfg.monitor_mode {
        MonitorMode::SpanAcrossAll => {
            let (vx, vy, vw, vh) = monitors::virtual_bounds(&mons);
            let span = MonitorInfo {
                name: "SPAN".to_string(),
                x: vx,
                y: vy,
                width: vw,
                height: vh,
                is_primary: true,
            };
            if let Some(mut s) = MonitorSurface::new(span, host) {
                s.apply_wallpaper(cfg, true);
                surfaces.push(s);
            }
        }
        _ => {
            for m in mons {
                if let Some(mut s) = MonitorSurface::new(m, host) {
                    s.apply_wallpaper(cfg, true);
                    surfaces.push(s);
                }
            }
        }
    }
    surfaces
}

fn pick_next_wallpaper(cfg: &mut AppConfig) {
    let pool: Vec<String> = if !cfg.playlist.items.is_empty() {
        cfg.playlist
            .items
            .iter()
            .filter(|id| cfg.find_item(id).is_some())
            .cloned()
            .collect()
    } else {
        cfg.library.iter().map(|w| w.id.clone()).collect()
    };
    if pool.is_empty() {
        return;
    }
    let next_id = if cfg.playlist.shuffle && pool.len() > 1 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(1);
        let mut idx = nanos % pool.len();
        if pool[idx] == cfg.active_wallpaper {
            idx = (idx + 1) % pool.len();
        }
        pool[idx].clone()
    } else {
        let cur = pool
            .iter()
            .position(|id| id == &cfg.active_wallpaper)
            .unwrap_or(0);
        pool[(cur + 1) % pool.len()].clone()
    };
    cfg.active_wallpaper = next_id;
    let _ = cfg.save();
}

pub fn run_daemon(open_ui_on_start: bool) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hinst = GetModuleHandleW(None).unwrap_or_default();

        // Register classes
        let wall_wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wall_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: WALL_WND_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassW(&wall_wc);

        let msg_wc = WNDCLASSW {
            lpfnWndProc: Some(msg_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: DAEMON_MSG_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassW(&msg_wc);

        let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_MSG.with(|c| *c.borrow_mut() = tb_msg);

        let msg_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            DAEMON_MSG_CLASS,
            w!("RustWall Daemon"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
        .expect("Failed to create daemon message window");

        let _ = WTSRegisterSessionNotification(msg_hwnd, NOTIFY_FOR_THIS_SESSION);

        let mut cfg = AppConfig::load();
        // Sync autostart flag with real registry state
        cfg.start_with_windows = crate::win::autostart::is_enabled();

        let tray = TrayIcon::new(msg_hwnd);
        let mut audio: Option<AudioCapture> = if needs_audio(&cfg) {
            Some(AudioCapture::start())
        } else {
            None
        };
        let mut media_poller: Option<MediaPoller> =
            if cfg.widgets.show_now_playing || cfg.widgets.music_mode {
                Some(MediaPoller::start())
            } else {
                None
            };
        let weather_cache: Arc<Mutex<WeatherInfo>> = Arc::new(Mutex::new(WeatherInfo::default()));
        let mut last_weather_fetch = Instant::now() - Duration::from_secs(10_000);
        let mut last_weather_city = String::new();
        let mut last_tod_slot = String::new();
        let mut sysmon = SysMonitor::new();

        let mut host = desktop::acquire_desktop_host().unwrap_or(DesktopHost {
            parent: msg_hwnd,
            insert_after: windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM,
            is_modern_24h2: false,
        });
        log_line(&format!(
            "--- RustWall daemon start --- host={:?} modern_24h2={} active={} paused={}",
            host.parent.0, host.is_modern_24h2, cfg.active_wallpaper, cfg.paused
        ));
        let mut surfaces = rebuild_surfaces(&cfg, host);
        log_line(&format!("Surfaces created: {}", surfaces.len()));

        if open_ui_on_start {
            spawn_ui();
        }

        // Silent background update check + auto-download (runs after 4s so startup stays instant)
        if cfg.updates.auto_check {
            let repo = if cfg.updates.github_repo.trim().is_empty() {
                "amith99-99/rustwall".to_string()
            } else {
                cfg.updates.github_repo.clone()
            };
            let auto_dl = cfg.updates.auto_download;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                if let Ok(info) = crate::updater::check_github_release(&repo) {
                    if info.update_available && auto_dl && !info.staged_ready && !info.asset_url.is_empty() {
                        let _ = crate::updater::download_and_stage(&info);
                    }
                }
            });
        }

        let start_time = Instant::now();
        let mut anim_time = 0.0f32;
        let mut frame_count: u64 = 0;
        let mut force_render_once = true;
        let mut last_frame = Instant::now();
        let mut last_power_check = Instant::now() - Duration::from_secs(5);
        let mut last_playlist_tick = Instant::now();
        let mut last_trim = Instant::now();
        let mut power_state;
        let mut effective_paused = cfg.paused;
        let mut effective_muted = cfg.visual.video_muted;
        let mut widget_edit_mode = false;
        let mut running = true;

        let mut msg = MSG::default();
        while running {
            // Drain Win32 messages
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    running = false;
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !running {
                break;
            }

            // Handle tray actions
            let ta = TRAY_ACTION.with(|c| {
                let v = *c.borrow();
                *c.borrow_mut() = 0;
                v
            });
            if ta == 0xFFFF {
                let chosen = tray.show_menu(
                    cfg.paused,
                    cfg.visual.video_muted,
                    cfg.start_with_windows,
                );
                match chosen {
                    ID_TRAY_OPEN => spawn_ui(),
                    ID_TRAY_PAUSE => {
                        cfg.paused = !cfg.paused;
                        let _ = cfg.save();
                    }
                    ID_TRAY_NEXT => {
                        pick_next_wallpaper(&mut cfg);
                        for s in &mut surfaces {
                            s.apply_wallpaper(&cfg, false);
                        }
                        force_render_once = true;
                        last_playlist_tick = Instant::now();
                    }
                    ID_TRAY_MUTE => {
                        cfg.visual.video_muted = !cfg.visual.video_muted;
                        let _ = cfg.save();
                    }
                    ID_TRAY_AUTOSTART => {
                        let target = !cfg.start_with_windows;
                        if crate::win::autostart::set_enabled(target).is_ok() {
                            cfg.start_with_windows = target;
                            let _ = cfg.save();
                        }
                    }
                    ID_TRAY_EXIT => running = false,
                    _ => {}
                }
            } else if ta == ID_TRAY_OPEN {
                spawn_ui();
            }

            // Drain IPC commands
            while let Some(cmd) = PENDING_CMDS.with(|q| q.borrow_mut().pop_front()) {
                match cmd {
                    IpcCommand::ReloadConfig => {
                        let old_mode = cfg.monitor_mode;
                        cfg = AppConfig::load();
                        // Start or stop WASAPI audio thread dynamically
                        if needs_audio(&cfg) && audio.is_none() {
                            audio = Some(AudioCapture::start());
                        } else if !needs_audio(&cfg) && audio.is_some() {
                            audio = None;
                        }
                        // Start or stop SMTC Now Playing poller dynamically
                        let want_smtc = cfg.widgets.show_now_playing || cfg.widgets.music_mode;
                        if want_smtc && media_poller.is_none() {
                            media_poller = Some(MediaPoller::start());
                        } else if !want_smtc && media_poller.is_some() {
                            media_poller = None;
                        }
                        if cfg.monitor_mode != old_mode {
                            surfaces = rebuild_surfaces(&cfg, host);
                        } else {
                            for s in &mut surfaces {
                                s.apply_wallpaper(&cfg, false);
                            }
                        }
                        force_render_once = true;
                    }
                    IpcCommand::SetWallpaper { id, monitor } => {
                        if let Some(mon) = monitor {
                            cfg.monitor_mode = MonitorMode::PerMonitor;
                            cfg.per_monitor.insert(mon, id);
                        } else {
                            cfg.active_wallpaper = id;
                        }
                        let _ = cfg.save();
                        for s in &mut surfaces {
                            s.apply_wallpaper(&cfg, false);
                        }
                        force_render_once = true;
                        last_playlist_tick = Instant::now();
                    }
                    IpcCommand::TogglePause => {
                        cfg.paused = !cfg.paused;
                        let _ = cfg.save();
                    }
                    IpcCommand::SetPaused(p) => {
                        cfg.paused = p;
                        let _ = cfg.save();
                    }
                    IpcCommand::NextWallpaper => {
                        pick_next_wallpaper(&mut cfg);
                        for s in &mut surfaces {
                            s.apply_wallpaper(&cfg, false);
                        }
                        force_render_once = true;
                        last_playlist_tick = Instant::now();
                    }
                    IpcCommand::ToggleMute => {
                        cfg.visual.video_muted = !cfg.visual.video_muted;
                        let _ = cfg.save();
                    }
                    IpcCommand::SetWidgetEditMode(on) => {
                        widget_edit_mode = on;
                        for s in &mut surfaces {
                            if on {
                                if s.widget_overlay.is_none() {
                                    s.widget_overlay = WidgetOverlay::new(&s.info, s.host).ok();
                                }
                                if let Some(ov) = &mut s.widget_overlay {
                                    ov.set_edit_mode(true);
                                }
                            } else if let Some(ov) = &mut s.widget_overlay {
                                ov.set_edit_mode(false);
                                if !s.is_external() {
                                    s.widget_overlay = None;
                                }
                            }
                        }
                        if !on {
                            let _ = cfg.save();
                        }
                        force_render_once = true;
                    }
                    IpcCommand::OpenUi => spawn_ui(),
                    IpcCommand::Exit => running = false,
                }
            }

            // Drain live direct-on-desktop widget drag events
            let mut drag_dirty = false;
            let mut exit_edit_now = false;
            for ev in widget_overlay::drain_events() {
                match ev {
                    widget_overlay::OverlayEvent::MoveWidget { key, nx, ny } => {
                        if !cfg.widgets.lock_all && !cfg.widgets.locked_widgets.iter().any(|k| k == key) {
                            cfg.widgets.custom_positions.insert(key.to_string(), [nx, ny]);
                            drag_dirty = true;
                        }
                    }
                    widget_overlay::OverlayEvent::CommitMove => {
                        let _ = cfg.save();
                        drag_dirty = true;
                    }
                    widget_overlay::OverlayEvent::ScaleDelta(delta) => {
                        cfg.widgets.widget_scale = (cfg.widgets.widget_scale + delta).clamp(0.6, 1.8);
                        let _ = cfg.save();
                        drag_dirty = true;
                    }
                    widget_overlay::OverlayEvent::ExitEdit => {
                        exit_edit_now = true;
                    }
                }
            }
            if drag_dirty {
                force_render_once = true;
            }
            if exit_edit_now && widget_edit_mode {
                widget_edit_mode = false;
                let _ = cfg.save();
                for s in &mut surfaces {
                    if let Some(ov) = &mut s.widget_overlay {
                        ov.set_edit_mode(false);
                        if !s.is_external() {
                            s.widget_overlay = None;
                        }
                    }
                }
                force_render_once = true;
            }
            if !running {
                break;
            }

            // Handle Explorer restart or display topology change
            let tb_re = TASKBAR_RECREATED.with(|c| {
                let v = *c.borrow();
                *c.borrow_mut() = false;
                v
            });
            let disp_ch = DISPLAY_CHANGED.with(|c| {
                let v = *c.borrow();
                *c.borrow_mut() = false;
                v
            });
            if tb_re || disp_ch {
                surfaces.clear();
                std::thread::sleep(Duration::from_millis(250));
                if let Some(h) = desktop::acquire_desktop_host() {
                    host = h;
                }
                surfaces = rebuild_surfaces(&cfg, host);
            }

            // Time-of-Day auto-rotation (Morning / Afternoon / Evening / Night)
            if cfg.time_of_day.enabled {
                let st = windows::Win32::System::SystemInformation::GetLocalTime();
                let (slot, target_id) = match st.wHour {
                    6..=11 => ("morning", &cfg.time_of_day.morning),
                    12..=16 => ("afternoon", &cfg.time_of_day.afternoon),
                    17..=20 => ("evening", &cfg.time_of_day.evening),
                    _ => ("night", &cfg.time_of_day.night),
                };
                if slot != last_tod_slot && !target_id.is_empty() && cfg.find_item(target_id).is_some() {
                    last_tod_slot = slot.to_string();
                    if cfg.active_wallpaper != *target_id {
                        cfg.active_wallpaper = target_id.clone();
                        let _ = cfg.save();
                        for s in &mut surfaces {
                            s.apply_wallpaper(&cfg, false);
                        }
                        force_render_once = true;
                    }
                }
            }

            // Lazy Weather fetch (every 15 mins or when city changes, ONLY when widget is ON!)
            if cfg.widgets.show_weather
                && (last_weather_fetch.elapsed() >= Duration::from_secs(900)
                    || last_weather_city != cfg.widgets.weather_city)
            {
                last_weather_fetch = Instant::now();
                last_weather_city = cfg.widgets.weather_city.clone();
                let city = cfg.widgets.weather_city.clone();
                let wc = weather_cache.clone();
                std::thread::spawn(move || {
                    if let Ok(info) = discover::fetch_weather(&city) {
                        if let Ok(mut g) = wc.lock() {
                            *g = info;
                        }
                    }
                });
            }

            // Playlist auto-rotation
            if cfg.playlist.enabled && cfg.playlist.interval_minutes > 0 {
                let interval = Duration::from_secs(cfg.playlist.interval_minutes as u64 * 60);
                if last_playlist_tick.elapsed() >= interval {
                    pick_next_wallpaper(&mut cfg);
                    for s in &mut surfaces {
                        s.apply_wallpaper(&cfg, false);
                    }
                    last_playlist_tick = Instant::now();
                }
            }

            // Smart power / fullscreen check every 350ms
            if last_power_check.elapsed() >= Duration::from_millis(350) {
                last_power_check = Instant::now();
                let locked = SESSION_LOCKED.with(|c| *c.borrow());
                power_state = power::evaluate(&cfg.power, locked);

                let new_paused = cfg.paused || power_state.should_pause;
                if new_paused != effective_paused {
                    effective_paused = new_paused;
                    for s in &surfaces {
                        s.set_paused(effective_paused);
                    }
                }
                let new_muted = cfg.visual.video_muted || power_state.should_mute;
                if new_muted != effective_muted {
                    effective_muted = new_muted;
                    for s in &surfaces {
                        s.set_muted(effective_muted);
                    }
                }
            }

            // Sleep cheaply while paused (wakes instantly on Win32/Explorer messages!)
            if effective_paused && !force_render_once && !widget_edit_mode {
                last_frame = Instant::now();
                pump_wait(Duration::from_millis(80));
                continue;
            }
            let bypass_budget = force_render_once;
            force_render_once = false;

            // When playing external wallpapers (Video / Web / App), update our transparent overlay cleanly!
            if !surfaces.is_empty() && surfaces.iter().all(|s| s.is_external()) {
                let has_overlay = surfaces.iter().any(|s| s.widget_overlay.is_some());
                if has_overlay {
                    let audio_snap = audio.as_ref().map(|a| a.snapshot()).unwrap_or_default();
                    let now_playing = media_poller
                        .as_ref()
                        .map(|m| m.snapshot())
                        .unwrap_or_default();
                    let weather_snap = weather_cache.lock().map(|g| g.clone()).unwrap_or_default();
                    let sys_stats = sysmon.sample();
                    for s in &mut surfaces {
                        if let Some(ov) = &mut s.widget_overlay {
                            ov.update(&cfg, &audio_snap, &sys_stats, &now_playing, &weather_snap, bypass_budget);
                        }
                    }
                    let sleep_ms = if (cfg.widgets.show_audio_bars && audio_snap.level > 0.005)
                        || (cfg.widgets.music_mode && now_playing.playing)
                    {
                        28
                    } else if cfg.widgets.show_analog_clock || cfg.widgets.show_seconds {
                        120
                    } else {
                        250
                    };
                    if last_trim.elapsed() >= Duration::from_secs(20) {
                        last_trim = Instant::now();
                        trim_working_set();
                    }
                    pump_wait(Duration::from_millis(sleep_ms));
                } else {
                    if last_trim.elapsed() >= Duration::from_secs(12) {
                        last_trim = Instant::now();
                        trim_working_set();
                    }
                    pump_wait(Duration::from_millis(120));
                }
                continue;
            }

            // Respect FPS cap
            let target_fps = cfg.visual.fps_cap;
            let frame_budget = if target_fps == 0 {
                Duration::from_millis(4)
            } else {
                Duration::from_secs_f64(1.0 / target_fps as f64)
            };
            let elapsed = last_frame.elapsed();
            if !bypass_budget && elapsed < frame_budget {
                let remain = frame_budget - elapsed;
                if remain > Duration::from_millis(2) {
                    pump_wait(remain - Duration::from_millis(1));
                } else {
                    std::thread::yield_now();
                }
                continue;
            }
            let dt = elapsed.as_secs_f32().clamp(0.001, 0.1);
            last_frame = Instant::now();
            anim_time += dt * cfg.visual.speed;

            // Global cursor normalized to [0..1]
            let mut cur_pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut cur_pt);

            // Immediate post-init trim at frame 10, then gentle periodic trim
            if frame_count == 10 || last_trim.elapsed() >= Duration::from_secs(15) {
                last_trim = Instant::now();
                trim_working_set();
            }

            let audio_snap = audio.as_ref().map(|a| a.snapshot()).unwrap_or_default();
            let now_playing = media_poller
                .as_ref()
                .map(|m| m.snapshot())
                .unwrap_or_default();
            let weather_snap = weather_cache.lock().map(|g| g.clone()).unwrap_or_default();
            let sys_stats = sysmon.sample();
            let _ = start_time;

            for s in &mut surfaces {
                // Update transparent widget overlay on external monitors in mixed multi-monitor mode
                if s.is_external() {
                    if let Some(ov) = &mut s.widget_overlay {
                        ov.update(&cfg, &audio_snap, &sys_stats, &now_playing, &weather_snap, bypass_budget);
                    }
                    continue;
                }
                let mouse_nx = ((cur_pt.x - s.info.x) as f32 / s.info.width.max(1) as f32).clamp(0.0, 1.0);
                let mouse_ny = ((cur_pt.y - s.info.y) as f32 / s.info.height.max(1) as f32).clamp(0.0, 1.0);
                let preset_idx = match &s.loaded_kind {
                    Some(WallpaperKind::Shader(p)) => Some(p.index()),
                    _ => None,
                };
                    if let Some(r) = &mut s.renderer {
                    r.render(
                        preset_idx,
                        anim_time,
                        dt,
                        mouse_nx,
                        mouse_ny,
                        &cfg,
                        &audio_snap,
                        &sys_stats,
                        &now_playing,
                        &weather_snap,
                        widget_edit_mode,
                    );
                    if frame_count == 0 {
                        log_line(&format!("First frame rendered! preset={:?} res={}x{}", preset_idx, s.info.width, s.info.height));
                    }
                }
                if widget_edit_mode {
                    if let Some(ov) = &mut s.widget_overlay {
                        ov.update(&cfg, &audio_snap, &sys_stats, &now_playing, &weather_snap, bypass_budget);
                    }
                }
            }
            frame_count += 1;
        }

        // Clean shutdown: drop surfaces & tray, refresh original desktop wallpaper
        drop(surfaces);
        drop(tray);
        drop(audio);
        let _ = WTSUnRegisterSessionNotification(msg_hwnd);
        let _ = DestroyWindow(msg_hwnd);
        desktop::refresh_desktop();
        CoUninitialize();
        crate::updater::apply_staged_update_on_exit();
    }
}
