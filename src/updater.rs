//! Lightweight GitHub Releases auto-updater powered by built-in Windows WinHTTP.
//! Zero extra TLS/HTTP crates — native Windows TLS 1.3, 0 KB binary bloat.
//! Supports automatic background download, install-on-start / install-on-exit,
//! and graceful offline fallback.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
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
    #[serde(default)]
    pub staged_ready: bool,
    #[serde(default)]
    pub downloading: bool,
    #[serde(default)]
    pub offline: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedUpdate {
    pub version: String,
    pub asset_name: String,
    pub asset_path: String,
    pub is_installer: bool,
    pub release_url: String,
    pub notes: String,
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

/// Persistent update staging folder (`%APPDATA%\RustWall\update`, fallback `%TEMP%\RustWallUpdate`).
pub fn update_stage_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("RustWall").join("update")
}

fn staged_manifest_path() -> PathBuf {
    update_stage_dir().join("staged_manifest.json")
}

/// Returns a valid staged update if one was already downloaded and is newer than `CURRENT_VERSION`.
/// Automatically cleans up obsolete staged files once RustWall has been updated.
pub fn get_staged_update() -> Option<StagedUpdate> {
    let manifest = staged_manifest_path();
    let raw = std::fs::read_to_string(&manifest).ok()?;
    let staged: StagedUpdate = serde_json::from_str(&raw).ok()?;
    if !is_newer(&staged.version, CURRENT_VERSION) {
        cleanup_staged_update();
        return None;
    }
    let asset = PathBuf::from(&staged.asset_path);
    if !asset.exists() {
        return None;
    }
    // Sanity check PE header ('MZ') so partial/HTML files are never executed
    let head = std::fs::read(&asset).ok()?;
    if head.len() < 100_000 || !head.starts_with(b"MZ") {
        cleanup_staged_update();
        return None;
    }
    Some(staged)
}

pub fn cleanup_staged_update() {
    let dir = update_stage_dir();
    if let Ok(raw) = std::fs::read_to_string(staged_manifest_path()) {
        if let Ok(staged) = serde_json::from_str::<StagedUpdate>(&raw) {
            let _ = std::fs::remove_file(&staged.asset_path);
        }
    }
    let _ = std::fs::remove_file(staged_manifest_path());
    let _ = std::fs::remove_file(dir.join("apply_update.bat"));
}

#[derive(Debug)]
pub enum HttpError {
    Offline(String),
    Other(String),
}

impl HttpError {
    pub fn is_offline(&self) -> bool {
        matches!(self, HttpError::Offline(_))
    }
    pub fn message(&self) -> &str {
        match self {
            HttpError::Offline(s) | HttpError::Other(s) => s,
        }
    }
}

/// Performs a native WinHTTP HTTPS GET with crisp timeouts and HTTP status validation.
fn http_get_bytes(
    url: &str,
    accept: &str,
    max_bytes: usize,
    recv_timeout_ms: i32,
) -> Result<Vec<u8>, HttpError> {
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
            .map_err(|e| HttpError::Other(format!("Invalid URL: {e}")))?;

        let host_len = host_buf.iter().position(|&c| c == 0).unwrap_or(host_buf.len());
        let path_len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
        let host = String::from_utf16_lossy(&host_buf[..host_len]);
        let path = String::from_utf16_lossy(&path_buf[..path_len]);
        let port = if comp.nPort == 0 { 443 } else { comp.nPort };
        let secure = comp.nScheme.0 == 2;

        let ua = to_wide_null(&format!("RustWall/{CURRENT_VERSION} (Windows)"));
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err(HttpError::Other("WinHttpOpen failed".to_string()));
        }

        // Fast fail when offline: 4s resolve, 5s connect, 6s send, caller-controlled receive
        let _ = WinHttpSetTimeouts(session, 4000, 5000, 6000, recv_timeout_ms);

        let host_w = to_wide_null(&host);
        let conn = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err(HttpError::Offline(
                "No internet connection — using local version".to_string(),
            ));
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
            return Err(HttpError::Other("WinHttpOpenRequest failed".to_string()));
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
            return Err(HttpError::Offline(
                "Offline — using local version (will retry automatically when online)".to_string(),
            ));
        }

        let mut status: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status >= 400 {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err(HttpError::Other(format!(
                "GitHub returned HTTP {status} (check repo or release)"
            )));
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
                return Err(HttpError::Other("Download exceeded size limit".to_string()));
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

pub fn check_github_release(repo_input: &str) -> Result<UpdateInfo, (String, bool)> {
    let repo = normalize_repo(repo_input)
        .ok_or_else(|| ("Enter a valid GitHub repo (e.g. username/rustwall)".to_string(), false))?;
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let bytes = match http_get_bytes(&api_url, "application/vnd.github+json", 2 * 1024 * 1024, 10_000) {
        Ok(b) => b,
        Err(e) => {
            // Offline fallback: if a newer update was already downloaded earlier, surface it cleanly!
            if let Some(staged) = get_staged_update() {
                return Ok(UpdateInfo {
                    current_version: CURRENT_VERSION.to_string(),
                    latest_version: staged.version,
                    update_available: true,
                    release_url: staged.release_url,
                    notes: staged.notes,
                    asset_name: staged.asset_name,
                    asset_url: String::new(),
                    asset_size_bytes: 0,
                    is_installer: staged.is_installer,
                    staged_ready: true,
                    downloading: false,
                    offline: true,
                });
            }
            return Err((e.message().to_string(), e.is_offline()));
        }
    };

    let text = String::from_utf8_lossy(&bytes);
    let rel: GhRelease = serde_json::from_str(&text)
        .map_err(|_| ("No published release found yet on this GitHub repo".to_string(), false))?;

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

    let latest_version = rel.tag_name.trim_start_matches('v').to_string();
    let update_available = is_newer(&rel.tag_name, CURRENT_VERSION);
    let staged_ready = update_available
        && get_staged_update()
            .map(|s| parse_semver(&s.version) == parse_semver(&latest_version))
            .unwrap_or(false);

    let notes = if rel.body.len() > 800 {
        format!("{}…", &rel.body[..800])
    } else {
        rel.body
    };

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version,
        update_available,
        release_url: rel.html_url,
        notes,
        asset_name,
        asset_url,
        asset_size_bytes,
        is_installer,
        staged_ready,
        downloading: false,
        offline: false,
    })
}

/// Silently downloads the release asset into `%APPDATA%\RustWall\update` and writes `staged_manifest.json`.
/// Safe to run in background; never restarts the app on its own.
pub fn download_and_stage(info: &UpdateInfo) -> Result<StagedUpdate, String> {
    if !info.update_available {
        return Err("Already on the latest version".to_string());
    }
    if let Some(existing) = get_staged_update() {
        if parse_semver(&existing.version) == parse_semver(&info.latest_version) {
            return Ok(existing);
        }
    }
    if info.asset_url.is_empty() {
        return Err("Release has no downloadable Windows .exe asset".to_string());
    }

    let dir = update_stage_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Create update dir failed: {e}"))?;
    let target_name = if info.asset_name.is_empty() {
        "RustWall-update.exe".to_string()
    } else {
        info.asset_name.clone()
    };
    let dl_path: PathBuf = dir.join(&target_name);
    let part_path: PathBuf = dir.join(format!("{target_name}.part"));

    let bytes = http_get_bytes(&info.asset_url, "application/octet-stream", 120 * 1024 * 1024, 60_000)
        .map_err(|e| e.message().to_string())?;
    if bytes.len() < 100_000 || !bytes.starts_with(b"MZ") {
        let _ = std::fs::remove_file(&part_path);
        return Err("Downloaded file is invalid or incomplete".to_string());
    }
    std::fs::write(&part_path, &bytes).map_err(|e| format!("Write update failed: {e}"))?;
    if dl_path.exists() {
        let _ = std::fs::remove_file(&dl_path);
    }
    std::fs::rename(&part_path, &dl_path).map_err(|e| format!("Finalize update file failed: {e}"))?;

    let staged = StagedUpdate {
        version: info.latest_version.clone(),
        asset_name: target_name,
        asset_path: dl_path.to_string_lossy().to_string(),
        is_installer: info.is_installer,
        release_url: info.release_url.clone(),
        notes: info.notes.clone(),
    };
    let json = serde_json::to_string_pretty(&staged).map_err(|e| e.to_string())?;
    std::fs::write(staged_manifest_path(), json).map_err(|e| format!("Write manifest failed: {e}"))?;
    Ok(staged)
}

fn spawn_apply_script(staged: &StagedUpdate, relaunch: bool, extra_arg: &str) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = update_stage_dir();
    let _ = std::fs::create_dir_all(&dir);
    let bat_path = dir.join("apply_update.bat");

    let relaunch_cmd = if relaunch {
        if extra_arg.is_empty() {
            format!("start \"\" \"{}\"\r\n", current_exe.display())
        } else {
            format!("start \"\" \"{}\" {}\r\n", current_exe.display(), extra_arg)
        }
    } else {
        String::new()
    };

    let script = if staged.is_installer {
        format!(
            "@echo off\r\n\"{}\" --exit >nul 2>&1\r\ntimeout /t 2 /nobreak >nul\r\n\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS\r\n{relaunch_cmd}",
            current_exe.display(),
            staged.asset_path
        )
    } else {
        format!(
            "@echo off\r\n\"{}\" --exit >nul 2>&1\r\ntimeout /t 2 /nobreak >nul\r\n:retry\r\ncopy /y \"{}\" \"{}\" >nul 2>&1\r\nif errorlevel 1 (\r\n  timeout /t 1 /nobreak >nul\r\n  copy /y \"{}\" \"{}\" >nul 2>&1\r\n)\r\n{relaunch_cmd}",
            current_exe.display(),
            staged.asset_path,
            current_exe.display(),
            staged.asset_path,
            current_exe.display()
        )
    };
    std::fs::write(&bat_path, script).map_err(|e| format!("Write script failed: {e}"))?;

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd")
        .args(["/C", &bat_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Launch updater failed: {e}"))?;
    Ok(())
}

/// Applies a staged update immediately when the app starts and relaunches the new version.
/// Returns `true` if an update handoff was triggered and this process should exit.
pub fn apply_staged_update_on_start(extra_arg: &str) -> bool {
    let Some(staged) = get_staged_update() else {
        return false;
    };
    spawn_apply_script(&staged, true, extra_arg).is_ok()
}

/// Applies a staged update silently when the app exits (without relaunching).
pub fn apply_staged_update_on_exit() {
    if let Some(staged) = get_staged_update() {
        let _ = spawn_apply_script(&staged, false, "");
    }
}

/// Downloads (if not already staged) and immediately installs + relaunches the new version.
pub fn download_and_install(info: &UpdateInfo) -> Result<String, String> {
    let staged = download_and_stage(info)?;
    spawn_apply_script(&staged, true, "--ui")?;
    Ok(format!(
        "Installing v{} — RustWall will restart automatically!",
        staged.version
    ))
}
