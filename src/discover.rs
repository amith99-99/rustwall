//! Online Wallpaper Discovery & Weather module powered by built-in Windows WinHTTP.
//! Live zero-key catalogs:
//! - Wallhaven HD/4K/8K public API
//! - NASA Image Library (unlimited, no API key!)
//! - Bing Daily 4K UHD Archive (16 curated high-res photos!)
//! - Picsum Photography Archive (high-res curated photos)
//! Optional official API-key catalogs:
//! - Pexels API (https://www.pexels.com/api/)
//! - Unsplash API (https://unsplash.com/developers)
//! Free Weather widget:
//! - Open-Meteo (no API key!)

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverItem {
    pub id: String,
    pub source: String,
    pub title: String,
    pub resolution: String,
    pub thumb_url: String,
    pub full_url: String,
    pub ext: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeatherInfo {
    pub temp_c: f32,
    pub wind_kmh: f32,
    pub code: u32,
    pub condition: String,
    pub city: String,
    pub ok: bool,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn http_get(url: &str, accept: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    http_get_with_auth(url, accept, None, max_bytes)
}

pub fn http_get_with_auth(
    url: &str,
    accept: &str,
    auth_header: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    unsafe {
        let wide_url = to_wide_null(url);
        let mut host_buf = vec![0u16; 256];
        let mut path_buf = vec![0u16; 2048];
        let mut comp = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
            dwHostNameLength: host_buf.len() as u32,
            lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
            dwUrlPathLength: path_buf.len() as u32,
            ..Default::default()
        };
        WinHttpCrackUrl(&wide_url[..wide_url.len() - 1], 0, &mut comp)
            .map_err(|e| format!("Invalid URL: {e}"))?;

        let host_len = host_buf.iter().position(|&c| c == 0).unwrap_or(host_buf.len());
        let path_len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
        let host = String::from_utf16_lossy(&host_buf[..host_len]);
        let path = String::from_utf16_lossy(&path_buf[..path_len]);
        let port = if comp.nPort == 0 { 443 } else { comp.nPort };
        let secure = comp.nScheme.0 == 2;

        let ua = to_wide_null(concat!("RustWall/", env!("CARGO_PKG_VERSION"), " (Windows)"));
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        let host_w = to_wide_null(&host);
        let conn = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".to_string());
        }
        let path_w = to_wide_null(if path.is_empty() { "/" } else { &path });
        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = WinHttpOpenRequest(
            conn,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".to_string());
        }
        let mut hdr = format!("Accept: {accept}\r\n");
        if let Some(auth) = auth_header {
            hdr.push_str(&format!("Authorization: {auth}\r\n"));
        }
        let hdr_w = to_wide_null(&hdr);
        let ok = WinHttpSendRequest(req, Some(&hdr_w[..hdr_w.len() - 1]), None, 0, 0, 0);
        if ok.is_err() || WinHttpReceiveResponse(req, std::ptr::null_mut()).is_err() {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("HTTP request failed".to_string());
        }
        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            if out.len() + avail as usize > max_bytes {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(conn);
                let _ = WinHttpCloseHandle(session);
                return Err("File too large".to_string());
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(req, chunk.as_mut_ptr() as *mut _, avail, &mut read).is_err()
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..read as usize]);
        }
        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        Ok(out)
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn search_wallhaven(
    query: &str,
    sort: &str,
    category: &str,
    page: u32,
) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let sorting = match sort {
        "latest" => "date_added",
        "random" => "random",
        "favorites" => "favorites",
        _ => if query.trim().is_empty() { "toplist" } else { "relevance" },
    };
    let cats = match category {
        "anime" => "010",
        "general" => "100",
        _ => "110",
    };
    let url = if query.trim().is_empty() {
        if sorting == "toplist" {
            format!("https://wallhaven.cc/api/v1/search?categories={cats}&purity=100&sorting=toplist&topRange=1y&atleast=1920x1080&page={page}")
        } else {
            format!("https://wallhaven.cc/api/v1/search?categories={cats}&purity=100&sorting={sorting}&atleast=1920x1080&page={page}")
        }
    } else {
        format!(
            "https://wallhaven.cc/api/v1/search?q={}&categories={cats}&purity=100&sorting={sorting}&page={page}",
            url_encode(query.trim())
        )
    };
    let bytes = http_get(&url, "application/json", 4 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Wallhaven returned unexpected response (rate-limited)".to_string())?;
    let mut items = Vec::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for e in arr.iter().take(24) {
            let id = e.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let full = e.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let thumb = e
                .pointer("/thumbs/small")
                .or_else(|| e.pointer("/thumbs/large"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let res = e.get("resolution").and_then(|v| v.as_str()).unwrap_or("HD").to_string();
            let ext = full.rsplit('.').next().unwrap_or("jpg").to_lowercase();
            if !full.is_empty() && !thumb.is_empty() {
                items.push(DiscoverItem {
                    id: format!("wh_{id}"),
                    source: "Wallhaven".to_string(),
                    title: format!("Wallhaven #{id}"),
                    resolution: res,
                    thumb_url: thumb,
                    full_url: full,
                    ext,
                });
            }
        }
    }
    Ok(items)
}

/// Unlimited NASA Image & Video Library (no API key, never rate-limits like DEMO_KEY APOD!)
pub fn search_nasa_images(query: &str, page: u32) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let q = if query.trim().is_empty() { "nebula galaxy" } else { query.trim() };
    let url = format!(
        "https://images-api.nasa.gov/search?q={}&media_type=image&page_size=24&page={page}",
        url_encode(q)
    );
    let bytes = http_get(&url, "application/json", 6 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "NASA Library returned invalid JSON".to_string())?;
    let mut items = Vec::new();
    if let Some(arr) = val.pointer("/collection/items").and_then(|v| v.as_array()) {
        for entry in arr {
            let Some(data) = entry.get("data").and_then(|v| v.as_array()).and_then(|a| a.first()) else {
                continue;
            };
            let nasa_id = data.get("nasa_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("NASA Space").to_string();
            let thumb = entry
                .get("links")
                .and_then(|v| v.as_array())
                .and_then(|a| a.iter().find_map(|l| l.get("href").and_then(|h| h.as_str())))
                .unwrap_or("")
                .to_string();
            if thumb.is_empty() || nasa_id.is_empty() {
                continue;
            }
            // Prefer high-res ~large or ~orig when available via NASA URL convention
            let full = thumb.replace("~thumb.jpg", "~large.jpg");
            items.push(DiscoverItem {
                id: format!("nasa_{nasa_id}"),
                source: "NASA Library".to_string(),
                title,
                resolution: "HD Space".to_string(),
                thumb_url: thumb,
                full_url: full,
                ext: "jpg".to_string(),
            });
        }
    }
    Ok(items)
}

/// Bing Daily 4K UHD Wallpapers (16 curated high-res world photos, zero API key!)
pub fn fetch_bing_uhd() -> Result<Vec<DiscoverItem>, String> {
    let mut items = Vec::new();
    for idx in [0, 8] {
        let url = format!("https://www.bing.com/HPImageArchive.aspx?format=js&idx={idx}&n=8&mkt=en-US");
        let Ok(bytes) = http_get(&url, "application/json", 2 * 1024 * 1024) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if let Some(arr) = val.get("images").and_then(|v| v.as_array()) {
            for e in arr {
                let Some(urlbase) = e.get("urlbase").and_then(|v| v.as_str()) else {
                    continue;
                };
                let date = e.get("startdate").and_then(|v| v.as_str()).unwrap_or("");
                let title = e
                    .get("title")
                    .or_else(|| e.get("copyright"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Bing Daily UHD")
                    .to_string();
                let id = format!("bing_{date}");
                if items.iter().any(|x: &DiscoverItem| x.id == id) {
                    continue;
                }
                items.push(DiscoverItem {
                    id,
                    source: "Bing UHD".to_string(),
                    title,
                    resolution: "4K UHD".to_string(),
                    thumb_url: format!("https://www.bing.com{urlbase}_640x360.jpg"),
                    full_url: format!("https://www.bing.com{urlbase}_UHD.jpg"),
                    ext: "jpg".to_string(),
                });
            }
        }
    }
    if items.is_empty() {
        return Err("Could not reach Bing UHD feed".to_string());
    }
    Ok(items)
}

/// Curated 4K photography via Picsum (zero API key, paginated!)
pub fn fetch_picsum(page: u32) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let url = format!("https://picsum.photos/v2/list?page={page}&limit=28");
    let bytes = http_get(&url, "application/json", 2 * 1024 * 1024)?;
    let arr: Vec<serde_json::Value> = serde_json::from_slice(&bytes)
        .map_err(|_| "Picsum returned invalid JSON".to_string())?;
    let mut items = Vec::new();
    for e in arr {
        let id = e.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let author = e.get("author").and_then(|v| v.as_str()).unwrap_or("Photo");
        let w = e.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
        let h = e.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
        if id.is_empty() || w < h {
            continue; // keep landscape desktop photos!
        }
        items.push(DiscoverItem {
            id: format!("picsum_{id}"),
            source: "Picsum".to_string(),
            title: format!("Photo by {author}"),
            resolution: format!("{w}×{h}"),
            thumb_url: format!("https://picsum.photos/id/{id}/480/270"),
            full_url: format!("https://picsum.photos/id/{id}/2560/1440"),
            ext: "jpg".to_string(),
        });
    }
    Ok(items)
}

/// Openverse CC-licensed wide high-res photo catalog (800M+ indexed photos, zero API key!)
pub fn search_openverse(query: &str, page: u32) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let q = if query.trim().is_empty() {
        "landscape mountain"
    } else {
        query.trim()
    };
    let url = format!(
        "https://api.openverse.org/v1/images/?q={}&aspect_ratio=wide&size=large&page_size=24&page={page}",
        url_encode(q)
    );
    let bytes = http_get(&url, "application/json", 5 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Openverse returned invalid JSON".to_string())?;
    let mut items = Vec::new();
    if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
        for e in arr {
            let id = e.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let title = e.get("title").and_then(|v| v.as_str()).unwrap_or("Openverse Photo");
            let full = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let thumb = e
                .get("thumbnail")
                .and_then(|v| v.as_str())
                .unwrap_or(full);
            let w = e.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let h = e.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            let src = e.get("source").and_then(|v| v.as_str()).unwrap_or("openverse");
            if id.is_empty() || full.is_empty() || w < h {
                continue;
            }
            let ext = full
                .split('?')
                .next()
                .and_then(|p| p.rsplit('.').next())
                .unwrap_or("jpg")
                .to_lowercase();
            let clean_ext = match ext.as_str() {
                "jpg" | "jpeg" | "png" | "webp" => ext.as_str(),
                _ => "jpg",
            };
            items.push(DiscoverItem {
                id: format!("ov_{id}"),
                source: format!("Openverse ({src})"),
                title: title.to_string(),
                resolution: if w > 0 && h > 0 {
                    format!("{w}×{h}")
                } else {
                    "HD".to_string()
                },
                thumb_url: thumb.to_string(),
                full_url: full.to_string(),
                ext: clean_ext.to_string(),
            });
        }
    }
    Ok(items)
}

/// Wikimedia Commons Featured Pictures of Landscapes (genuine 4K/8K photography, zero key!)
pub fn fetch_wikimedia_featured(page: u32) -> Result<Vec<DiscoverItem>, String> {
    let cats = [
        "Category:Featured_pictures_of_landscapes",
        "Category:Featured_pictures_of_night_scenes",
        "Category:Featured_pictures_of_mountains",
        "Category:Featured_pictures_of_space",
        "Category:Featured_pictures_of_sunsets_and_sunrises",
    ];
    let cat = cats[((page.saturating_sub(1)) as usize) % cats.len()];
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&generator=categorymembers&gcmtitle={cat}&gcmtype=file&gcmlimit=24&prop=imageinfo&iiprop=url|size&iiurlwidth=640&format=json"
    );
    let bytes = http_get(&url, "application/json", 4 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Wikimedia returned invalid JSON".to_string())?;
    let mut items = Vec::new();
    if let Some(pages) = val.pointer("/query/pages").and_then(|v| v.as_object()) {
        for (pid, pval) in pages {
            let raw_title = pval.get("title").and_then(|v| v.as_str()).unwrap_or("Featured");
            let title = raw_title
                .trim_start_matches("File:")
                .replace('_', " ");
            let Some(ii) = pval.get("imageinfo").and_then(|v| v.as_array()).and_then(|a| a.first()) else {
                continue;
            };
            let full = ii.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let thumb = ii.get("thumburl").and_then(|v| v.as_str()).unwrap_or(full);
            let w = ii.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let h = ii.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            if full.is_empty() || w < h || w < 1280 {
                continue;
            }
            let ext = full
                .split('?')
                .next()
                .and_then(|p| p.rsplit('.').next())
                .unwrap_or("jpg")
                .to_lowercase();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                continue;
            }
            let tag = if w >= 7000 { "8K" } else if w >= 3800 { "4K" } else { "HD" };
            items.push(DiscoverItem {
                id: format!("wm_{pid}"),
                source: "Wikimedia 8K".to_string(),
                title,
                resolution: format!("{tag} ({w}×{h})"),
                thumb_url: thumb.to_string(),
                full_url: full.to_string(),
                ext,
            });
        }
    }
    Ok(items)
}

/// Official Pexels API (requires user's free API key from pexels.com/api)
pub fn search_pexels(query: &str, api_key: &str, page: u32) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Add your free Pexels API key below (pexels.com/api) to unlock millions of 4K/8K photos!".to_string());
    }
    let q = if query.trim().is_empty() { "8k wallpaper landscape" } else { query.trim() };
    let url = format!(
        "https://api.pexels.com/v1/search?query={}&orientation=landscape&per_page=24&page={page}",
        url_encode(q)
    );
    let bytes = http_get_with_auth(&url, "application/json", Some(key), 4 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Pexels API returned invalid JSON (check your API key)".to_string())?;
    let mut items = Vec::new();
    if let Some(arr) = val.get("photos").and_then(|v| v.as_array()) {
        for e in arr {
            let id = e.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let w = e.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let h = e.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            let alt = e.get("alt").and_then(|v| v.as_str()).unwrap_or("Pexels Wallpaper");
            let thumb = e.pointer("/src/medium").and_then(|v| v.as_str()).unwrap_or("");
            let full = e
                .pointer("/src/original")
                .or_else(|| e.pointer("/src/large2x"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !full.is_empty() && !thumb.is_empty() {
                items.push(DiscoverItem {
                    id: format!("px_{id}"),
                    source: "Pexels".to_string(),
                    title: if alt.is_empty() { format!("Pexels #{id}") } else { alt.to_string() },
                    resolution: format!("{w}×{h}"),
                    thumb_url: thumb.to_string(),
                    full_url: full.to_string(),
                    ext: "jpg".to_string(),
                });
            }
        }
    }
    Ok(items)
}

/// Official Unsplash API (requires user's free Access Key from unsplash.com/developers)
pub fn search_unsplash(query: &str, api_key: &str, page: u32) -> Result<Vec<DiscoverItem>, String> {
    let page = page.max(1);
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Add your free Unsplash Access Key below (unsplash.com/developers) to browse 4K/8K photos!".to_string());
    }
    let q = if query.trim().is_empty() { "8k wallpaper" } else { query.trim() };
    let url = format!(
        "https://api.unsplash.com/search/photos?query={}&orientation=landscape&per_page=24&page={page}",
        url_encode(q)
    );
    let auth = format!("Client-ID {key}");
    let bytes = http_get_with_auth(&url, "application/json", Some(&auth), 4 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Unsplash API returned invalid JSON (check your Access Key)".to_string())?;
    let mut items = Vec::new();
    if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
        for e in arr {
            let id = e.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let w = e.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let h = e.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            let desc = e
                .get("alt_description")
                .or_else(|| e.get("description"))
                .and_then(|v| v.as_str())
                .unwrap_or("Unsplash Photo");
            let thumb = e.pointer("/urls/small").and_then(|v| v.as_str()).unwrap_or("");
            let full = e
                .pointer("/urls/raw")
                .or_else(|| e.pointer("/urls/full"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !full.is_empty() && !thumb.is_empty() {
                items.push(DiscoverItem {
                    id: format!("us_{id}"),
                    source: "Unsplash".to_string(),
                    title: desc.to_string(),
                    resolution: format!("{w}×{h}"),
                    thumb_url: thumb.to_string(),
                    full_url: full.to_string(),
                    ext: "jpg".to_string(),
                });
            }
        }
    }
    Ok(items)
}

pub fn download_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("RustWall").join("Downloads");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn download_wallpaper(item: &DiscoverItem) -> Result<PathBuf, String> {
    let bytes = http_get(&item.full_url, "image/*,*/*", 50 * 1024 * 1024)?;
    if bytes.len() < 4096 {
        return Err("Downloaded image was too small".to_string());
    }
    let safe_id: String = item
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let ext = match item.ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => item.ext.as_str(),
        _ => "jpg",
    };
    let path = download_dir().join(format!("{safe_id}.{ext}"));
    std::fs::write(&path, &bytes).map_err(|e| format!("Save failed: {e}"))?;
    Ok(path)
}

pub fn fetch_weather(city: &str) -> Result<WeatherInfo, String> {
    let q = city.trim();
    let (lat, lon, display_city) = if q.is_empty() {
        (28.6139, 77.2090, "New Delhi".to_string())
    } else {
        let geo_url = format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json",
            url_encode(q)
        );
        let gb = http_get(&geo_url, "application/json", 512 * 1024)?;
        let gv: serde_json::Value = serde_json::from_slice(&gb).map_err(|e| e.to_string())?;
        let first = gv
            .get("results")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .ok_or_else(|| format!("City '{q}' not found"))?;
        let lat = first.get("latitude").and_then(|v| v.as_f64()).unwrap_or(28.6139);
        let lon = first.get("longitude").and_then(|v| v.as_f64()).unwrap_or(77.2090);
        let name = first.get("name").and_then(|v| v.as_str()).unwrap_or(q).to_string();
        (lat, lon, name)
    };

    let w_url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current_weather=true"
    );
    let wb = http_get(&w_url, "application/json", 512 * 1024)?;
    let wv: serde_json::Value = serde_json::from_slice(&wb).map_err(|e| e.to_string())?;
    let cw = wv.get("current_weather").ok_or("No weather data")?;
    let temp_c = cw.get("temperature").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let wind_kmh = cw.get("windspeed").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let code = cw.get("weathercode").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let condition = wmo_condition(code).to_string();
    Ok(WeatherInfo {
        temp_c,
        wind_kmh,
        code,
        condition,
        city: display_city,
        ok: true,
    })
}

fn wmo_condition(code: u32) -> &'static str {
    match code {
        0 => "Clear Sky",
        1 | 2 => "Partly Cloudy",
        3 => "Overcast",
        45 | 48 => "Foggy",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow Showers",
        95..=99 => "Thunderstorm",
        _ => "Cloudy",
    }
}
