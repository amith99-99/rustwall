//! Lightweight GitHub Releases auto-updater powered by built-in Windows WinHTTP.
//! Zero extra TLS/HTTP crates — native Windows TLS 1.3, 0 KB binary bloat.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size_bytes: u64,
    pub is_installer: bool,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn parse_semver(s: &str) -> (u32, u32, u32) {
    let cleaned = s.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = cleaned
        .split(['.', '-', '+'])
        .filter_map(|p| p.parse::<u32>().ok());
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Performs a native WinHTTP HTTPS GET and returns raw response bytes.
fn http_get_bytes(url: &str, accept: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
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
        let secure = comp.nScheme.0 == 2; // INTERNET_SCHEME_HTTPS

        let ua = to_wide_null(&format!("RustWall/{CURRENT_VERSION} (Windows)"));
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
        let flags = if secure { WINHTTP_FLAG_SECURE } else { windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0) };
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

        let headers = format!("Accept: {accept}\r\n");
        let hdr_w = to_wide_null(&headers);
        let send_ok = WinHttpSendRequest(
            req,
            Some(&hdr_w[..hdr_w.len() - 1]),
            None,
            0,
            0,
            0,
        );
        if send_ok.is_err() || WinHttpReceiveResponse(req, std::ptr::null_mut()).is_err() {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("Network request failed (check internet / repo name)".to_string());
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
                return Err("Download exceeded size limit".to_string());
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(req, chunk.as_mut_ptr() as *mut _, avail, &mut read).is_err() || read == 0 {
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

/// Validates and normalizes `owner/repo` from either `owner/repo` or a full GitHub URL.
pub fn normalize_repo(input: &str) -> Option<String> {
    let trimmed = input
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let stripped = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = stripped.split('/').filter(|s| !s.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

pub fn check_github_release(repo_input: &str) -> Result<UpdateInfo, String> {
    let repo = normalize_repo(repo_input)
        .ok_or_else(|| "Enter a valid GitHub repo (e.g. username/rustwall)".to_string())?;
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let bytes = http_get_bytes(&api_url, "application/vnd.github+json", 2 * 1024 * 1024)?;
    let text = String::from_utf8_lossy(&bytes);
    let rel: GhRelease = serde_json::from_str(&text)
        .map_err(|_| "No published release found yet on this GitHub repo".to_string())?;

    // If installed via Inno Setup (unins000.exe exists next to current exe), prefer Setup installer.
    // Otherwise (portable RustWall.exe), prefer standalone RustWall.exe so it updates in-place!
    let is_installed = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("unins000.exe").exists()))
        .unwrap_or(false);

    let find_setup = || {
        rel.assets.iter().find(|a| {
            let n = a.name.to_lowercase();
            n.ends_with(".exe") && n.contains("setup")
        })
    };
    let find_portable = || {
        rel.assets.iter().find(|a| {
            let n = a.name.to_lowercase();
            n == "rustwall.exe"
        })
    };

    let chosen = if is_installed {
        find_setup().or_else(find_portable)
    } else {
        find_portable().or_else(find_setup)
    }
    .or_else(|| rel.assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")));

    let (asset_name, asset_url, asset_size_bytes, is_installer) = match chosen {
        Some(a) => {
            let is_inst = a.name.to_lowercase().contains("setup");
            (a.name.clone(), a.browser_download_url.clone(), a.size, is_inst)
        }
        None => (String::new(), String::new(), 0, false),
    };

    let update_available = is_newer(&rel.tag_name, CURRENT_VERSION);
    let notes = if rel.body.len() > 800 {
        format!("{}…", &rel.body[..800])
    } else {
        rel.body
    };

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: rel.tag_name.trim_start_matches('v').to_string(),
        update_available,
        release_url: rel.html_url,
        notes,
        asset_name,
        asset_url,
        asset_size_bytes,
        is_installer,
    })
}

/// Downloads the release asset and spawns a clean self-update helper script that
/// exits RustWall, installs/replaces the binary, and relaunches the new version.
pub fn download_and_install(info: &UpdateInfo) -> Result<String, String> {
    if info.asset_url.is_empty() {
        return Err("Release has no downloadable Windows .exe asset".to_string());
    }
    let dir = std::env::temp_dir().join("RustWallUpdate");
    let _ = std::fs::create_dir_all(&dir);
    let target_name = if info.asset_name.is_empty() {
        "RustWall-update.exe"
    } else {
        &info.asset_name
    };
    let dl_path: PathBuf = dir.join(target_name);
    let bytes = http_get_bytes(&info.asset_url, "application/octet-stream", 120 * 1024 * 1024)?;
    if bytes.len() < 100_000 {
        return Err("Downloaded file looks too small / invalid".to_string());
    }
    std::fs::write(&dl_path, &bytes).map_err(|e| format!("Write update failed: {e}"))?;

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bat_path = dir.join("apply_update.bat");

    let script = if info.is_installer {
        format!(
            "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n\"{}\" --exit >nul 2>&1\r\ntimeout /t 1 /nobreak >nul\r\n\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS\r\ndel /f /q \"{}\"\r\n",
            current_exe.display(),
            dl_path.display(),
            dl_path.display()
        )
    } else {
        format!(
            "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n\"{}\" --exit >nul 2>&1\r\ntimeout /t 1 /nobreak >nul\r\ncopy /y \"{}\" \"{}\"\r\nstart \"\" \"{}\"\r\ndel /f /q \"{}\"\r\n",
            current_exe.display(),
            dl_path.display(),
            current_exe.display(),
            current_exe.display(),
            dl_path.display()
        )
    };
    std::fs::write(&bat_path, script).map_err(|e| format!("Write script failed: {e}"))?;

    // Run updater script detached with hidden window
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd")
        .args(["/C", &bat_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Launch updater failed: {e}"))?;

    Ok(format!("Installing v{} — RustWall will restart automatically!", info.latest_version))
}
