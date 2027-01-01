use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone, Copy, Default)]
pub struct SysStats {
    pub cpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub has_battery: bool,
    pub battery_pct: u8,
    pub on_ac: bool,
    pub charging: bool,
}

pub struct SysMonitor {
    last_idle: u64,
    last_kernel: u64,
    last_user: u64,
    last_sample: Instant,
    cached: SysStats,
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

impl SysMonitor {
    pub fn new() -> Self {
        let mut s = Self {
            last_idle: 0,
            last_kernel: 0,
            last_user: 0,
            last_sample: Instant::now() - Duration::from_secs(5),
            cached: SysStats::default(),
        };
        s.poll_cpu_raw();
        s.sample();
        s
    }

    fn poll_cpu_raw(&mut self) -> Option<f32> {
        unsafe {
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
            let i = ft_to_u64(idle);
            let k = ft_to_u64(kernel);
            let u = ft_to_u64(user);

            let di = i.saturating_sub(self.last_idle);
            let dk = k.saturating_sub(self.last_kernel);
            let du = u.saturating_sub(self.last_user);
            let total = dk.saturating_add(du);

            self.last_idle = i;
            self.last_kernel = k;
            self.last_user = u;

            if total == 0 {
                return None;
            }
            let busy = total.saturating_sub(di);
            Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
        }
    }

    pub fn sample(&mut self) -> SysStats {
        if self.last_sample.elapsed() < Duration::from_millis(850) {
            return self.cached;
        }
        self.last_sample = Instant::now();

        if let Some(cpu) = self.poll_cpu_raw() {
            self.cached.cpu_percent = cpu;
        }

        unsafe {
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() {
                self.cached.ram_percent = mem.dwMemoryLoad as f32;
                let total = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                let avail = mem.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                self.cached.ram_total_gb = total as f32;
                self.cached.ram_used_gb = (total - avail).max(0.0) as f32;
            }
            let mut pwr = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut pwr).is_ok() {
                self.cached.has_battery = pwr.BatteryFlag != 128 && pwr.BatteryLifePercent <= 100;
                self.cached.battery_pct = if pwr.BatteryLifePercent <= 100 {
                    pwr.BatteryLifePercent
                } else {
                    100
                };
                self.cached.on_ac = pwr.ACLineStatus == 1;
                self.cached.charging = (pwr.BatteryFlag & 8) != 0;
            }
        }
        self.cached
    }
}
