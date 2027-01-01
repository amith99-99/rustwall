use crate::config::PowerConfig;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct PowerState {
    pub should_pause: bool,
    pub should_mute: bool,
    #[allow(dead_code)]
    pub reason: Option<&'static str>,
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "NotifyIconOverflowWindow"
    )
}

pub fn evaluate(cfg: &PowerConfig, session_locked: bool) -> PowerState {
    if cfg.pause_on_lock && session_locked {
        return PowerState {
            should_pause: true,
            should_mute: true,
            reason: Some("Screen locked"),
        };
    }

    if cfg.pause_on_battery {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
            // ACLineStatus == 0 means running on battery; SystemStatusFlag == 1 means Battery Saver ON
            if status.SystemStatusFlag == 1 || (status.ACLineStatus == 0 && status.BatteryLifePercent < 40) {
                return PowerState {
                    should_pause: true,
                    should_mute: true,
                    reason: Some("Battery saving"),
                };
            }
        }
    }

    if cfg.pause_on_fullscreen || cfg.pause_on_maximized || cfg.auto_mute_fullscreen {
        unsafe {
            let fg = GetForegroundWindow();
            if !fg.0.is_null() && IsWindowVisible(fg).as_bool() && !IsIconic(fg).as_bool() {
                let mut cls_buf = [0u16; 128];
                let len = GetClassNameW(fg, &mut cls_buf) as usize;
                let cls = String::from_utf16_lossy(&cls_buf[..len]);
                // Skip desktop shell and our own windows
                if !is_shell_class(&cls) && !cls.starts_with("RustWall") {
                    let mut wr = RECT::default();
                    if GetWindowRect(fg, &mut wr).is_ok() {
                        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                        let mut mi = MONITORINFO {
                            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                            let mr = mi.rcMonitor;
                            let is_zoomed = IsZoomed(fg).as_bool();
                            // A maximized desktop app (like Chrome/VS Code with auto-hide taskbar) has
                            // invisible ~8px resize borders overhanging rcMonitor. It is NOT a fullscreen game!
                            let style = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                                fg,
                                windows::Win32::UI::WindowsAndMessaging::GWL_STYLE,
                            ) as u32;
                            let has_titlebar = (style
                                & windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0)
                                == windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0;
                            let true_fullscreen = !is_zoomed
                                && !has_titlebar
                                && wr.left <= mr.left + 1
                                && wr.top <= mr.top + 1
                                && wr.right >= mr.right - 1
                                && wr.bottom >= mr.bottom - 1;
                            if true_fullscreen {
                                return PowerState {
                                    should_pause: cfg.pause_on_fullscreen,
                                    should_mute: cfg.auto_mute_fullscreen,
                                    reason: if cfg.pause_on_fullscreen {
                                        Some("Fullscreen app")
                                    } else {
                                        None
                                    },
                                };
                            }
                            if cfg.pause_on_maximized && is_zoomed {
                                return PowerState {
                                    should_pause: true,
                                    should_mute: false,
                                    reason: Some("Maximized window"),
                                };
                            }
                        }
                    }
                }
            }
        }
    }

    PowerState::default()
}
