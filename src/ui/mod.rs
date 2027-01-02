//! RustWall Studio — Apple macOS Sequoia + Wallpaper Engine Pro 3-pane Control Panel.
//! Powered by native Windows WebView2 (via `wry` + `tao`) in the `--ui` child process.
//! Closing the window exits this process completely → 0 MB idle UI RAM & VRAM!

use crate::config::{AppConfig, WallpaperItem, WallpaperKind};
use crate::discover::{self, DiscoverItem};
use crate::icon;
use crate::ipc::{self, IpcCommand};
use crate::optimizer::{self, OptimizeOptions, OptimizeReport, PcScanReport};
use crate::updater::{self, UpdateInfo};
use crate::win::autostart;
use crate::win::monitors;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

const STUDIO_HTML: &str = include_str!("studio.html");

#[derive(Debug)]
enum UserEvent {
    Ipc(String),
    DroppedFiles(Vec<std::path::PathBuf>),
    DragHover(bool),
    UpdateResult(Result<UpdateInfo, (String, bool)>),
    UpdateInstallResult(Result<String, String>),
    DiscoverResult(Result<Vec<DiscoverItem>, String>),
    DownloadResult(Result<(std::path::PathBuf, String), String>),
    PcScanDone(PcScanReport),
    OptimizeDone(OptimizeReport),
    RestoreServicesDone(Result<String, String>),
}

#[derive(Deserialize)]
struct UiMsg {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    config: Option<AppConfig>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    update_info: Option<UpdateInfo>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    resolution: Option<String>,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    item: Option<DiscoverItem>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    opt_options: Option<OptimizeOptions>,
}

fn set_titlebar_theme(hwnd_raw: isize, is_dark: bool) {
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut _);
        let dark: i32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        // COLORREF is 0x00BBGGRR: Dark = #07111b, Light = #e7f0fa
        let caption_color: u32 = if is_dark { 0x001B_1107 } else { 0x00FA_F0E7 };
        let text_color: u32 = if is_dark { 0x00FF_F8F3 } else { 0x0028_160B };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(35), // DWMWA_CAPTION_COLOR
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(34), // DWMWA_BORDER_COLOR
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(36), // DWMWA_TEXT_COLOR
            &text_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn thumb_cache_path(id: &str) -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let safe_id: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    base.join("RustWall").join("thumbs").join(format!("{safe_id}.jpg"))
}

fn extract_video_thumb_jpeg(path: &Path) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };

    unsafe {
        let mut wide: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
        wide.push(0);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbmp = factory
            .GetImage(
                SIZE { cx: 320, cy: 200 },
                SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;

        let mut bm = BITMAP::default();
        if GetObjectW(
            hbmp,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut _),
        ) == 0
            || bm.bmWidth <= 0
            || bm.bmHeight <= 0
        {
            let _ = DeleteObject(hbmp);
            return None;
        }

        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.bmWidth,
                biHeight: -bm.bmHeight, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let hdc = CreateCompatibleDC(None);
        let rows = GetDIBits(
            hdc,
            hbmp,
            0,
            h,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        let _ = DeleteObject(hbmp);
        if rows == 0 {
            return None;
        }

        let mut rgb = image::RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                rgb.put_pixel(x, y, image::Rgb([bgra[i + 2], bgra[i + 1], bgra[i]]));
            }
        }
        let mut buf = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut buf);
        image::DynamicImage::ImageRgb8(rgb)
            .thumbnail(320, 200)
            .to_rgb8()
            .write_to(&mut cursor, image::ImageFormat::Jpeg)
            .ok()?;
        Some(buf)
    }
}

fn generate_thumb_url(item: &WallpaperItem) -> Option<String> {
    if !matches!(
        item.kind,
        WallpaperKind::Image | WallpaperKind::Gif | WallpaperKind::Video
    ) {
        return None;
    }
    let path = Path::new(&item.path);
    if !path.exists() {
        return None;
    }

    if item.kind == WallpaperKind::Video {
        let cache = thumb_cache_path(&item.id);
        if let Ok(cached) = std::fs::read(&cache) {
            if !cached.is_empty() {
                return Some(format!("data:image/jpeg;base64,{}", icon::encode_base64(&cached)));
            }
        }
        let buf = extract_video_thumb_jpeg(path)?;
        if let Some(parent) = cache.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&cache, &buf);
        return Some(format!("data:image/jpeg;base64,{}", icon::encode_base64(&buf)));
    }

    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let thumb = img.thumbnail(320, 200).to_rgb8();
    let mut buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buf);
    thumb.write_to(&mut cursor, image::ImageFormat::Jpeg).ok()?;
    Some(format!("data:image/jpeg;base64,{}", icon::encode_base64(&buf)))
}

fn build_init_payload(cfg: &AppConfig) -> String {
    let mut thumbs: HashMap<String, String> = HashMap::new();
    for item in &cfg.library {
        if let Some(url) = generate_thumb_url(item) {
            thumbs.insert(item.id.clone(), url);
        }
    }
    let payload = serde_json::json!({
        "cfg": cfg,
        "version": updater::CURRENT_VERSION,
        "monitors": monitors::list_monitors(),
        "engine_running": ipc::find_daemon_window().is_some(),
        "config_path": AppConfig::config_path().to_string_lossy().to_string(),
        "logo": icon::icon_data_url(),
        "thumbs": thumbs,
    });
    payload.to_string()
}

pub fn run_ui() {
    // Keep WebView2 JS heap & background processes lean while Studio is open
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--js-flags=--max-old-space-size=64 --disable-background-networking",
        );
    }
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_ipc = event_loop.create_proxy();
    let proxy_drop = event_loop.create_proxy();
    let proxy_upd = event_loop.create_proxy();
    let proxy_disc = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("RustWall Studio")
        .with_inner_size(LogicalSize::new(1360.0, 820.0))
        .with_min_inner_size(LogicalSize::new(1040.0, 620.0))
        .with_window_icon(icon::tao_icon())
        .build(&event_loop)
        .expect("Failed to create RustWall Studio window");

    // Seamless Windows 11 titlebar matching our Studio canvas
    set_titlebar_theme(window.hwnd(), true);

    // Store WebView2 profile in %LOCALAPPDATA%\RustWall\WebView2 so Program Files installs work cleanly
    let wv_data_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("RustWall")
        .join("WebView2");
    let _ = std::fs::create_dir_all(&wv_data_dir);
    let mut web_context = WebContext::new(Some(wv_data_dir));

    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_html(STUDIO_HTML)
        .with_devtools(cfg!(debug_assertions))
        .with_background_color((8, 9, 12, 255))
        .with_ipc_handler(move |req| {
            let body = req.body().to_string();
            let _ = proxy_ipc.send_event(UserEvent::Ipc(body));
        })
        .with_drag_drop_handler(move |ev| {
            match ev {
                DragDropEvent::Enter { .. } => {
                    let _ = proxy_drop.send_event(UserEvent::DragHover(true));
                }
                DragDropEvent::Leave => {
                    let _ = proxy_drop.send_event(UserEvent::DragHover(false));
                }
                DragDropEvent::Drop { paths, .. } => {
                    let _ = proxy_drop.send_event(UserEvent::DragHover(false));
                    if !paths.is_empty() {
                        let _ = proxy_drop.send_event(UserEvent::DroppedFiles(paths));
                    }
                }
                _ => {}
            }
            true
        })
        .build(&window)
        .expect("Failed to initialize WebView2");

    let mut cfg = AppConfig::load();
    cfg.start_with_windows = autostart::is_enabled();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::DragHover(show)) => {
                let js = if show {
                    "document.getElementById('dropOverlay').classList.add('show');"
                } else {
                    "document.getElementById('dropOverlay').classList.remove('show');"
                };
                let _ = webview.evaluate_script(js);
            }
            Event::UserEvent(UserEvent::DroppedFiles(paths)) => {
                let mut added = 0usize;
                let mut last_id = None;
                for p in paths {
                    if let Some(item) = cfg.add_file(&p) {
                        last_id = Some(item.id);
                        added += 1;
                    }
                }
                if let Some(id) = last_id {
                    cfg.active_wallpaper = id;
                    let _ = cfg.save();
                    ipc::send_command(&IpcCommand::ReloadConfig);
                    let js = format!(
                        "window.__RUSTWALL_INIT__({}); window.__RUSTWALL_TOAST__('Added {} wallpaper(s) & applied');",
                        build_init_payload(&cfg),
                        added
                    );
                    let _ = webview.evaluate_script(&js);
                } else {
                    let _ = webview.evaluate_script(
                        "window.__RUSTWALL_TOAST__('Unsupported file format');",
                    );
                }
            }
            Event::UserEvent(UserEvent::DiscoverResult(res)) => {
                let js = match res {
                    Ok(items) => {
                        let j = serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string());
                        format!("window.__RUSTWALL_DISCOVER__({{ok:true, items:{j}}});")
                    }
                    Err(e) => {
                        let j = serde_json::to_string(&e).unwrap_or_else(|_| "\"Failed\"".to_string());
                        format!("window.__RUSTWALL_DISCOVER__({{ok:false, error:{j}}});")
                    }
                };
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::DownloadResult(res)) => {
                match res {
                    Ok((path, title)) => {
                        if let Some(mut item) = cfg.add_file(&path) {
                            item.name = title.clone();
                            if let Some(existing) = cfg.library.iter_mut().find(|w| w.id == item.id) {
                                existing.name = title;
                            }
                            cfg.active_wallpaper = item.id;
                            cfg.paused = false;
                            let _ = cfg.save();
                            ipc::send_command(&IpcCommand::ReloadConfig);
                            let js = format!(
                                "window.__RUSTWALL_INIT__({}); window.__RUSTWALL_TOAST__('Downloaded & applied!');",
                                build_init_payload(&cfg)
                            );
                            let _ = webview.evaluate_script(&js);
                        }
                    }
                    Err(e) => {
                        let j = serde_json::to_string(&e).unwrap_or_default();
                        let _ = webview.evaluate_script(&format!(
                            "window.__RUSTWALL_TOAST__({j});"
                        ));
                    }
                }
            }
            Event::UserEvent(UserEvent::UpdateResult(res)) => {
                let js = match res {
                    Ok(info) => {
                        let j = serde_json::to_string(&info).unwrap_or_else(|_| "null".to_string());
                        format!("window.__RUSTWALL_UPDATE__({{ok:true, info:{j}}});")
                    }
                    Err((e, offline)) => {
                        let j = serde_json::to_string(&e).unwrap_or_else(|_| "\"Error\"".to_string());
                        format!("window.__RUSTWALL_UPDATE__({{ok:false, offline:{offline}, error:{j}}});")
                    }
                };
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::PcScanDone(rep)) => {
                let j = serde_json::to_string(&rep).unwrap_or_else(|_| "null".to_string());
                let _ = webview.evaluate_script(&format!("window.__RUSTWALL_PC_SCAN__({j});"));
            }
            Event::UserEvent(UserEvent::OptimizeDone(rep)) => {
                let j = serde_json::to_string(&rep).unwrap_or_else(|_| "null".to_string());
                let _ = webview.evaluate_script(&format!("window.__RUSTWALL_PC_OPT__({j});"));
            }
            Event::UserEvent(UserEvent::RestoreServicesDone(res)) => {
                let (ok, msg) = match res {
                    Ok(m) => (true, m),
                    Err(e) => (false, e),
                };
                let j = serde_json::to_string(&msg).unwrap_or_default();
                let _ = webview.evaluate_script(&format!(
                    "window.__RUSTWALL_PC_RESTORE__({{ok:{ok}, message:{j}}});"
                ));
            }
            Event::UserEvent(UserEvent::UpdateInstallResult(res)) => {
                match res {
                    Ok(msg) => {
                        let j = serde_json::to_string(&msg).unwrap_or_default();
                        let _ = webview.evaluate_script(&format!(
                            "window.__RUSTWALL_UPDATE_STATUS__({{ok:true, message:{j}}});"
                        ));
                        // Close Studio promptly so updater script can replace / reinstall cleanly
                        std::thread::sleep(std::time::Duration::from_millis(600));
                        *control_flow = ControlFlow::Exit;
                    }
                    Err(e) => {
                        let j = serde_json::to_string(&e).unwrap_or_default();
                        let _ = webview.evaluate_script(&format!(
                            "window.__RUSTWALL_UPDATE_STATUS__({{ok:false, message:{j}}});"
                        ));
                    }
                }
            }
            Event::UserEvent(UserEvent::Ipc(raw)) => {
                let Ok(msg) = serde_json::from_str::<UiMsg>(&raw) else {
                    return;
                };
                match msg.kind.as_str() {
                    "ready" => {
                        cfg = AppConfig::load();
                        cfg.start_with_windows = autostart::is_enabled();
                        let js = format!("window.__RUSTWALL_INIT__({});", build_init_payload(&cfg));
                        let _ = webview.evaluate_script(&js);
                        // Silent background check & auto-download if enabled
                        if cfg.updates.auto_check {
                            let repo = if cfg.updates.github_repo.trim().is_empty() {
                                "amith99-99/rustwall".to_string()
                            } else {
                                cfg.updates.github_repo.clone()
                            };
                            let auto_dl = cfg.updates.auto_download;
                            let p = proxy_upd.clone();
                            std::thread::spawn(move || {
                                match updater::check_github_release(&repo) {
                                    Ok(mut info) => {
                                        if info.update_available && auto_dl && !info.staged_ready && !info.asset_url.is_empty() {
                                            info.downloading = true;
                                            let _ = p.send_event(UserEvent::UpdateResult(Ok(info.clone())));
                                            if updater::download_and_stage(&info).is_ok() {
                                                info.staged_ready = true;
                                            }
                                            info.downloading = false;
                                        }
                                        let _ = p.send_event(UserEvent::UpdateResult(Ok(info)));
                                    }
                                    Err(e) => {
                                        let _ = p.send_event(UserEvent::UpdateResult(Err(e)));
                                    }
                                }
                            });
                        }
                    }
                    "check_update" => {
                        let repo = msg
                            .repo
                            .filter(|r| !r.trim().is_empty())
                            .unwrap_or_else(|| {
                                if cfg.updates.github_repo.trim().is_empty() {
                                    "amith99-99/rustwall".to_string()
                                } else {
                                    cfg.updates.github_repo.clone()
                                }
                            });
                        cfg.updates.github_repo = repo.clone();
                        let _ = cfg.save();
                        let auto_dl = cfg.updates.auto_download;
                        let p = proxy_upd.clone();
                        std::thread::spawn(move || {
                            match updater::check_github_release(&repo) {
                                Ok(mut info) => {
                                    if info.update_available && auto_dl && !info.staged_ready && !info.asset_url.is_empty() {
                                        info.downloading = true;
                                        let _ = p.send_event(UserEvent::UpdateResult(Ok(info.clone())));
                                        if updater::download_and_stage(&info).is_ok() {
                                            info.staged_ready = true;
                                        }
                                        info.downloading = false;
                                    }
                                    let _ = p.send_event(UserEvent::UpdateResult(Ok(info)));
                                }
                                Err(e) => {
                                    let _ = p.send_event(UserEvent::UpdateResult(Err(e)));
                                }
                            }
                        });
                    }
                    "install_update" => {
                        if let Some(info) = msg.update_info {
                            let p = proxy_upd.clone();
                            std::thread::spawn(move || {
                                let res = updater::download_and_install(&info);
                                let _ = p.send_event(UserEvent::UpdateInstallResult(res));
                            });
                        }
                    }
                    "save_config" => {
                        if let Some(mut new_cfg) = msg.config {
                            new_cfg.ensure_builtins();
                            cfg = new_cfg;
                            let _ = cfg.save();
                            ipc::send_command(&IpcCommand::ReloadConfig);
                        }
                    }
                    "remove_item" => {
                        if let Some(id) = msg.id {
                            cfg.remove_item(&id);
                            let _ = cfg.save();
                            ipc::send_command(&IpcCommand::ReloadConfig);
                        }
                    }
                    "pick_files" => {
                        if let Some(files) = rfd::FileDialog::new()
                            .set_title("Add Wallpaper Media / Web HTML / App EXE")
                            .add_filter(
                                "All Wallpapers",
                                &[
                                    "mp4", "mov", "mkv", "wmv", "avi", "m4v", "webm", "gif",
                                    "png", "jpg", "jpeg", "bmp", "webp", "html", "htm", "exe",
                                ],
                            )
                            .pick_files()
                        {
                            let mut added = 0usize;
                            let mut last_id = None;
                            for f in files {
                                if let Some(item) = cfg.add_file(&f) {
                                    last_id = Some(item.id);
                                    added += 1;
                                }
                            }
                            if let Some(id) = last_id {
                                cfg.active_wallpaper = id;
                                cfg.paused = false;
                                let _ = cfg.save();
                                ipc::send_command(&IpcCommand::ReloadConfig);
                                let js = format!(
                                    "window.__RUSTWALL_INIT__({}); window.__RUSTWALL_TOAST__('Added {} wallpaper(s) & applied');",
                                    build_init_payload(&cfg),
                                    added
                                );
                                let _ = webview.evaluate_script(&js);
                            }
                        }
                    }
                    "add_web_url" => {
                        if let Some(url) = msg.url {
                            if let Some(item) = WallpaperItem::from_url(&url, msg.title.as_deref()) {
                                if !cfg.library.iter().any(|w| w.id == item.id) {
                                    cfg.library.push(item.clone());
                                }
                                cfg.active_wallpaper = item.id;
                                cfg.paused = false;
                                let _ = cfg.save();
                                ipc::send_command(&IpcCommand::ReloadConfig);
                                let js = format!(
                                    "window.__RUSTWALL_INIT__({}); window.__RUSTWALL_TOAST__('Web wallpaper applied!');",
                                    build_init_payload(&cfg)
                                );
                                let _ = webview.evaluate_script(&js);
                            }
                        }
                    }
                    "open_url" => {
                        if let Some(url) = msg.url {
                            if url.starts_with("https://") || url.starts_with("http://") {
                                let _ = std::process::Command::new("cmd")
                                    .args(["/C", "start", "", &url])
                                    .spawn();
                            }
                        }
                    }
                    "discover_search" => {
                        let source = msg.source.unwrap_or_else(|| "wallhaven".to_string());
                        let query = msg.query.unwrap_or_default();
                        let sort = msg.sort.unwrap_or_else(|| "top".to_string());
                        let cat = msg.category.unwrap_or_else(|| "all".to_string());
                        let res_filter = msg.resolution.unwrap_or_else(|| "any".to_string());
                        let page = msg.page.unwrap_or(1);
                        let pexels_key = cfg.api_keys.pexels_key.clone();
                        let unsplash_key = cfg.api_keys.unsplash_key.clone();
                        let p = proxy_disc.clone();
                        std::thread::spawn(move || {
                            let res = match source.as_str() {
                                "motionbgs" => discover::search_motionbgs(&query, page),
                                "wallsflow" => discover::fetch_wallsflow(&cat, page),
                                "openverse" => discover::search_openverse(&query, page),
                                "wikimedia" => discover::fetch_wikimedia_featured(page),
                                "nasa" => discover::search_nasa_images(&query, page),
                                "bing" => discover::fetch_bing_uhd(),
                                "picsum" => discover::fetch_picsum(page),
                                "pexels" => discover::search_pexels(&query, &pexels_key, page),
                                "unsplash" => discover::search_unsplash(&query, &unsplash_key, page),
                                _ => discover::search_wallhaven(&query, &sort, &cat, &res_filter, page),
                            };
                            let _ = p.send_event(UserEvent::DiscoverResult(res));
                        });
                    }
                    "discover_download" => {
                        if let Some(item) = msg.item {
                            let p = proxy_disc.clone();
                            std::thread::spawn(move || {
                                let title = item.title.clone();
                                let res = discover::download_wallpaper(&item).map(|path| (path, title));
                                let _ = p.send_event(UserEvent::DownloadResult(res));
                            });
                        }
                    }
                    "next" => {
                        ipc::send_command(&IpcCommand::NextWallpaper);
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        cfg = AppConfig::load();
                        let js = format!(
                            "window.__RUSTWALL_INIT__({}); window.__RUSTWALL_TOAST__('Switched to next wallpaper');",
                            build_init_payload(&cfg)
                        );
                        let _ = webview.evaluate_script(&js);
                    }
                    "set_ui_theme" => {
                        let is_dark = msg.enabled.unwrap_or(true);
                        set_titlebar_theme(window.hwnd(), is_dark);
                    }
                    "set_autostart" => {
                        if let Some(en) = msg.enabled {
                            let _ = autostart::set_enabled(en);
                            cfg.start_with_windows = autostart::is_enabled();
                        }
                    }
                    "widget_edit_mode" => {
                        let enable = msg.enabled.unwrap_or(true);
                        ipc::send_command(&IpcCommand::SetWidgetEditMode(enable));
                        if enable {
                            let _ = webview.evaluate_script(
                                "window.__RUSTWALL_TOAST__('Desktop Arrange Mode ON — Drag widgets, scroll to scale, Right-click or ESC to lock!');",
                            );
                        } else {
                            let _ = webview.evaluate_script(
                                "window.__RUSTWALL_TOAST__('Desktop widgets locked & saved!');",
                            );
                        }
                    }
                    "scan_pc" => {
                        let p = proxy_disc.clone();
                        std::thread::spawn(move || {
                            let rep = optimizer::scan_pc_health();
                            let _ = p.send_event(UserEvent::PcScanDone(rep));
                        });
                    }
                    "optimize_pc" => {
                        let opts = msg.opt_options.unwrap_or_default();
                        let p = proxy_disc.clone();
                        std::thread::spawn(move || {
                            let rep = optimizer::run_optimize(&opts);
                            let _ = p.send_event(UserEvent::OptimizeDone(rep));
                            let scan = optimizer::scan_pc_health();
                            let _ = p.send_event(UserEvent::PcScanDone(scan));
                        });
                    }
                    "restore_services" => {
                        let p = proxy_disc.clone();
                        std::thread::spawn(move || {
                            let res = optimizer::restore_default_services();
                            let _ = p.send_event(UserEvent::RestoreServicesDone(res));
                            let scan = optimizer::scan_pc_health();
                            let _ = p.send_event(UserEvent::PcScanDone(scan));
                        });
                    }
                    "quit" => {
                        ipc::send_command(&IpcCommand::Exit);
                        *control_flow = ControlFlow::Exit;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
