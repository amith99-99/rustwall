#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod icon;
mod ipc;
mod ui;
mod updater;
mod win;

use ipc::IpcCommand;

fn main() {
    // Enable Per-Monitor DPI awareness cleanly
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("RustWall {}", updater::CURRENT_VERSION);
        return;
    }
    if args.iter().any(|a| a == "--ui") {
        // Ensure daemon is running so Studio controls a live engine
        if ipc::find_daemon_window().is_none() {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg("--daemon-only").spawn();
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        ui::run_ui();
        return;
    }

    // Convenience CLI controls
    if args.iter().any(|a| a == "--exit") {
        ipc::send_command(&IpcCommand::Exit);
        return;
    }
    if args.iter().any(|a| a == "--next") {
        ipc::send_command(&IpcCommand::NextWallpaper);
        return;
    }
    if args.iter().any(|a| a == "--pause") {
        ipc::send_command(&IpcCommand::SetPaused(true));
        return;
    }
    if args.iter().any(|a| a == "--resume") {
        ipc::send_command(&IpcCommand::SetPaused(false));
        return;
    }

    let daemon_only = args.iter().any(|a| a == "--daemon-only");

    // Single-instance check: if daemon is already running, just open the Studio UI
    if ipc::find_daemon_window().is_some() {
        if !daemon_only {
            ipc::send_command(&IpcCommand::OpenUi);
        }
        return;
    }

    engine::run_daemon(!daemon_only);
}
