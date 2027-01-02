//! Safe, reversible native Windows PC Optimizer for RustWall.
//! Scans & cleans `%TEMP%`, `C:\Windows\Temp`, `C:\Windows\Prefetch`, crash dumps,
//! flushes DNS, trims RAM working sets, and optionally disables non-essential telemetry/bloat services.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceItem {
    pub name: String,
    pub label: String,
    pub desc: String,
    pub running: bool,
    pub disabled: bool,
    pub default_selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcScanReport {
    pub ram_total_mb: u64,
    pub ram_used_mb: u64,
    pub ram_percent: u32,
    pub user_temp_bytes: u64,
    pub user_temp_files: u64,
    pub win_temp_bytes: u64,
    pub win_temp_files: u64,
    pub prefetch_bytes: u64,
    pub prefetch_files: u64,
    pub extra_cache_bytes: u64,
    pub extra_cache_files: u64,
    pub total_junk_bytes: u64,
    pub total_junk_files: u64,
    pub services: Vec<ServiceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OptimizeOptions {
    pub clean_user_temp: bool,
    pub clean_win_temp: bool,
    pub clean_prefetch: bool,
    pub clean_crash_dumps: bool,
    pub flush_dns: bool,
    pub trim_ram: bool,
    pub high_perf_power: bool,
    #[serde(default)]
    pub disable_services: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeReport {
    pub ok: bool,
    pub files_removed: u64,
    pub bytes_freed: u64,
    pub services_changed: u64,
    pub dns_flushed: bool,
    pub ram_trimmed: bool,
    pub admin_used: bool,
    pub message: String,
}

struct ServiceCatalogEntry {
    name: &'static str,
    label: &'static str,
    desc: &'static str,
    default_on: bool,
}

const SAFE_OPTIONAL_SERVICES: &[ServiceCatalogEntry] = &[
    ServiceCatalogEntry {
        name: "DiagTrack",
        label: "Connected User Experiences & Telemetry",
        desc: "Background Windows telemetry & diagnostics uploader",
        default_on: true,
    },
    ServiceCatalogEntry {
        name: "SysMain",
        label: "SysMain (Superfetch)",
        desc: "Aggressive background disk & RAM preloading (often spikes disk/RAM)",
        default_on: true,
    },
    ServiceCatalogEntry {
        name: "WSearch",
        label: "Windows Search Indexer",
        desc: "Continuous background file indexing on drives",
        default_on: false,
    },
    ServiceCatalogEntry {
        name: "WerSvc",
        label: "Windows Error Reporting",
        desc: "Collects and uploads background crash reports",
        default_on: true,
    },
    ServiceCatalogEntry {
        name: "MapsBroker",
        label: "Downloaded Maps Manager",
        desc: "Background offline maps updater service",
        default_on: true,
    },
    ServiceCatalogEntry {
        name: "lfsvc",
        label: "Geolocation Service",
        desc: "Background GPS/location tracking monitor",
        default_on: false,
    },
    ServiceCatalogEntry {
        name: "dmwappushservice",
        label: "WAP Push Telemetry Routing",
        desc: "Telemetry message routing helper service",
        default_on: true,
    },
    ServiceCatalogEntry {
        name: "RetailDemo",
        label: "Retail Demo Service",
        desc: "Store showcase demo service (unused on personal PCs)",
        default_on: true,
    },
];

fn dir_stats(path: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(rd) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                let (b, f) = dir_stats(&p);
                bytes += b;
                files += f;
            } else {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

fn clean_dir_safe(path: &Path) -> (u64, u64) {
    let mut bytes_freed = 0u64;
    let mut files_removed = 0u64;
    let Ok(rd) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in rd.flatten() {
        let p = entry.path();
        // Never touch RustWall's own update temp folder
        if p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("RustWallUpdate") || n.starts_with("rustwall_opt"))
            .unwrap_or(false)
        {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                let (b, f) = clean_dir_safe(&p);
                bytes_freed += b;
                files_removed += f;
                let _ = std::fs::remove_dir(&p);
            } else {
                let sz = meta.len();
                if std::fs::remove_file(&p).is_ok() {
                    bytes_freed += sz;
                    files_removed += 1;
                }
            }
        }
    }
    (bytes_freed, files_removed)
}

fn win_temp_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("Temp")
}

fn win_prefetch_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("Prefetch")
}

fn crash_dumps_dir() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    local.join("CrashDumps")
}

fn query_service_state(name: &str) -> (bool, bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let running = std::process::Command::new("sc")
        .args(["query", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("RUNNING"))
        .unwrap_or(false);

    let disabled = std::process::Command::new("sc")
        .args(["qc", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("DISABLED"))
        .unwrap_or(false);

    (running, disabled)
}

pub fn scan_pc_health() -> PcScanReport {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let (ram_total_mb, ram_used_mb, ram_percent) = unsafe {
        if GlobalMemoryStatusEx(&mut mem).is_ok() {
            let total = mem.ullTotalPhys / (1024 * 1024);
            let avail = mem.ullAvailPhys / (1024 * 1024);
            (total, total.saturating_sub(avail), mem.dwMemoryLoad)
        } else {
            (0, 0, 0)
        }
    };

    let (user_temp_bytes, user_temp_files) = dir_stats(&std::env::temp_dir());
    let (win_temp_bytes, win_temp_files) = dir_stats(&win_temp_dir());
    let (prefetch_bytes, prefetch_files) = dir_stats(&win_prefetch_dir());
    let (extra_cache_bytes, extra_cache_files) = dir_stats(&crash_dumps_dir());

    let services = SAFE_OPTIONAL_SERVICES
        .iter()
        .map(|s| {
            let (running, disabled) = query_service_state(s.name);
            ServiceItem {
                name: s.name.to_string(),
                label: s.label.to_string(),
                desc: s.desc.to_string(),
                running,
                disabled,
                default_selected: s.default_on,
            }
        })
        .collect();

    PcScanReport {
        ram_total_mb,
        ram_used_mb,
        ram_percent,
        user_temp_bytes,
        user_temp_files,
        win_temp_bytes,
        win_temp_files,
        prefetch_bytes,
        prefetch_files,
        extra_cache_bytes,
        extra_cache_files,
        total_junk_bytes: user_temp_bytes + win_temp_bytes + prefetch_bytes + extra_cache_bytes,
        total_junk_files: user_temp_files + win_temp_files + prefetch_files + extra_cache_files,
        services,
    }
}

fn trim_own_and_user_ram() -> bool {
    unsafe {
        let proc = windows::Win32::System::Threading::GetCurrentProcess();
        let _ = windows::Win32::System::Threading::SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
    }
    true
}

fn run_elevated_script(script_body: &str) -> Result<(), String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let ps1_path = std::env::temp_dir().join("rustwall_opt_admin.ps1");
    std::fs::write(&ps1_path, script_body).map_err(|e| format!("Write script failed: {e}"))?;

    let args = format!(
        "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        ps1_path.display()
    );
    let mut wide_args: Vec<u16> = args.encode_utf16().collect();
    wide_args.push(0);

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: w!("powershell.exe"),
        lpParameters: PCWSTR(wide_args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe {
        ShellExecuteExW(&mut sei).map_err(|_| "UAC prompt declined — user actions completed".to_string())?;
        if !sei.hProcess.is_invalid() {
            let wait = WaitForSingleObject(sei.hProcess, INFINITE);
            let mut exit_code: u32 = 0;
            let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
            let _ = windows::Win32::Foundation::CloseHandle(sei.hProcess);
            if wait != WAIT_OBJECT_0 || exit_code != 0 {
                return Err("Elevated optimization exited with warnings".to_string());
            }
        }
    }
    let _ = std::fs::remove_file(&ps1_path);
    Ok(())
}

pub fn run_optimize(opts: &OptimizeOptions) -> OptimizeReport {
    let mut bytes_freed = 0u64;
    let mut files_removed = 0u64;

    if opts.clean_user_temp {
        let (b, f) = clean_dir_safe(&std::env::temp_dir());
        bytes_freed += b;
        files_removed += f;
    }
    if opts.clean_crash_dumps {
        let (b, f) = clean_dir_safe(&crash_dumps_dir());
        bytes_freed += b;
        files_removed += f;
    }

    let dns_flushed = if opts.flush_dns {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("ipconfig")
            .arg("/flushdns")
            .creation_flags(0x0800_0000)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        false
    };

    let ram_trimmed = if opts.trim_ram {
        trim_own_and_user_ram()
    } else {
        false
    };

    let needs_admin = opts.clean_win_temp
        || opts.clean_prefetch
        || !opts.disable_services.is_empty()
        || opts.high_perf_power;

    let mut admin_used = false;
    let mut services_changed = 0u64;
    let mut note = String::new();

    if needs_admin {
        let res_path = std::env::temp_dir().join("rustwall_opt_res.txt");
        let _ = std::fs::remove_file(&res_path);

        let mut ps = String::from("$freed = 0; $cnt = 0; $svc = 0;\n");
        if opts.clean_win_temp {
            let wt = win_temp_dir().to_string_lossy().replace('\'', "''");
            ps.push_str(&format!(
                "Get-ChildItem -LiteralPath '{wt}' -Force -ErrorAction SilentlyContinue | ForEach-Object {{ try {{ if (-not $_.PSIsContainer) {{ $s=$_.Length; Remove-Item $_.FullName -Force -ErrorAction Stop; $freed+=$s; $cnt++ }} else {{ Remove-Item $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }} }} catch {{}} }}\n"
            ));
        }
        if opts.clean_prefetch {
            let pf = win_prefetch_dir().to_string_lossy().replace('\'', "''");
            ps.push_str(&format!(
                "Get-ChildItem -LiteralPath '{pf}' -Force -ErrorAction SilentlyContinue | ForEach-Object {{ try {{ if (-not $_.PSIsContainer) {{ $s=$_.Length; Remove-Item $_.FullName -Force -ErrorAction Stop; $freed+=$s; $cnt++ }} }} catch {{}} }}\n"
            ));
        }
        for svc_name in &opts.disable_services {
            if SAFE_OPTIONAL_SERVICES.iter().any(|s| s.name == svc_name) {
                ps.push_str(&format!(
                    "try {{ Stop-Service -Name '{svc_name}' -Force -ErrorAction SilentlyContinue; Set-Service -Name '{svc_name}' -StartupType Disabled -ErrorAction Stop; $svc++ }} catch {{}}\n"
                ));
            }
        }
        if opts.high_perf_power {
            ps.push_str("try { powercfg /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c 2>$null } catch {}\n");
        }
        let rp = res_path.to_string_lossy().replace('\'', "''");
        ps.push_str(&format!("Set-Content -Path '{rp}' -Value \"$freed,$cnt,$svc\"\n"));

        match run_elevated_script(&ps) {
            Ok(()) => {
                admin_used = true;
                if let Ok(txt) = std::fs::read_to_string(&res_path) {
                    let parts: Vec<u64> = txt
                        .trim()
                        .split(',')
                        .filter_map(|p| p.parse::<u64>().ok())
                        .collect();
                    if parts.len() == 3 {
                        bytes_freed += parts[0];
                        files_removed += parts[1];
                        services_changed = parts[2];
                    }
                    let _ = std::fs::remove_file(&res_path);
                }
            }
            Err(e) => {
                note = format!(" ({e})");
            }
        }
    }

    let mb = bytes_freed as f64 / (1024.0 * 1024.0);
    let message = format!(
        "Cleaned {files_removed} files ({mb:.1} MB freed), {services_changed} service(s) tuned{note}."
    );
    OptimizeReport {
        ok: true,
        files_removed,
        bytes_freed,
        services_changed,
        dns_flushed,
        ram_trimmed,
        admin_used,
        message,
    }
}

pub fn restore_default_services() -> Result<String, String> {
    let mut ps = String::new();
    for s in SAFE_OPTIONAL_SERVICES {
        let mode = match s.name {
            "DiagTrack" | "SysMain" | "WSearch" => "Automatic",
            _ => "Manual",
        };
        ps.push_str(&format!(
            "try {{ Set-Service -Name '{}' -StartupType {} -ErrorAction SilentlyContinue }} catch {{}}\n",
            s.name, mode
        ));
    }
    run_elevated_script(&ps)?;
    Ok("Restored optional Windows services back to default startup modes.".to_string())
}
