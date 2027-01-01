//! Online Wallpaper Discovery & Weather module using built-in Windows WinHTTP.
//! Supports:
//! - Wallhaven public catalog (search, categories, sorting, 1-click download)
//! - NASA APOD (Astronomy Picture of the Day)
//! - Open-Meteo free weather API (no API key required!)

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

        let ua = to_wide_null("RustWall/2.0.0 (Windows)");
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
        let hdr_w = to_wide_null(&format!("Accept: {accept}\r\n"));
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

pub fn search_wallhaven(query: &str, sort: &str, category: &str) -> Result<Vec<DiscoverItem>, String> {
    let sorting = match sort {
        "latest" => "date_added",
        "random" => "random",
        "favorites" => "favorites",
        _ => "toplist",
    };
    let cats = match category {
        "anime" => "010",
        "general" => "100",
        "people" => "001",
        _ => "110",
    };
    let url = if query.trim().is_empty() {
        format!("https://wallhaven.cc/api/v1/search?categories={cats}&purity=100&sorting={sorting}&atleast=1920x1080")
    } else {
        format!(
            "https://wallhaven.cc/api/v1/search?q={}&categories={cats}&purity=100&sorting={sorting}",
            url_encode(query.trim())
        )
    };
    let bytes = http_get(&url, "application/json", 4 * 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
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
            let res = e
                .get("resolution")
                .and_then(|v| v.as_str())
                .unwrap_or("HD")
                .to_string();
            let ext = full
                .rsplit('.')
                .next()
                .unwrap_or("jpg")
                .to_lowercase();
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

pub fn fetch_nasa_apod() -> Result<Vec<DiscoverItem>, String> {
    let url = "https://api.nasa.gov/planetary/apod?api_key=DEMO_KEY&count=12";
    let bytes = http_get(url, "application/json", 4 * 1024 * 1024)?;
    let arr: Vec<serde_json::Value> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for (idx, e) in arr.into_iter().enumerate() {
        let mtype = e.get("media_type").and_then(|v| v.as_str()).unwrap_or("");
        if mtype != "image" {
            continue;
        }
        let full = e
            .get("hdurl")
            .or_else(|| e.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let thumb = e.get("url").and_then(|v| v.as_str()).unwrap_or(&full).to_string();
        let title = e
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("NASA Space")
            .to_string();
        let date = e.get("date").and_then(|v| v.as_str()).unwrap_or("");
        if !full.is_empty() {
            items.push(DiscoverItem {
                id: format!("nasa_{date}_{idx}"),
                source: "NASA APOD".to_string(),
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

pub fn download_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("RustWall").join("Downloads");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn download_wallpaper(item: &DiscoverItem) -> Result<PathBuf, String> {
    let bytes = http_get(&item.full_url, "image/*,*/*", 40 * 1024 * 1024)?;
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
