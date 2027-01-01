use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShaderPreset {
    Aurora,
    SynthwaveGrid,
    CosmicNebula,
    LiquidSilk,
    MatrixRain,
    FirefliesBokeh,
    RustForge,
    AudioSpectrum,
}

impl ShaderPreset {
    pub fn all() -> &'static [ShaderPreset] {
        &[
            ShaderPreset::Aurora,
            ShaderPreset::SynthwaveGrid,
            ShaderPreset::CosmicNebula,
            ShaderPreset::LiquidSilk,
            ShaderPreset::MatrixRain,
            ShaderPreset::FirefliesBokeh,
            ShaderPreset::RustForge,
            ShaderPreset::AudioSpectrum,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            ShaderPreset::Aurora => "shader:aurora",
            ShaderPreset::SynthwaveGrid => "shader:synthwave",
            ShaderPreset::CosmicNebula => "shader:nebula",
            ShaderPreset::LiquidSilk => "shader:silk",
            ShaderPreset::MatrixRain => "shader:matrix",
            ShaderPreset::FirefliesBokeh => "shader:fireflies",
            ShaderPreset::RustForge => "shader:rustforge",
            ShaderPreset::AudioSpectrum => "shader:audiospectrum",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "shader:aurora" => Some(ShaderPreset::Aurora),
            "shader:synthwave" => Some(ShaderPreset::SynthwaveGrid),
            "shader:nebula" => Some(ShaderPreset::CosmicNebula),
            "shader:silk" => Some(ShaderPreset::LiquidSilk),
            "shader:matrix" => Some(ShaderPreset::MatrixRain),
            "shader:fireflies" => Some(ShaderPreset::FirefliesBokeh),
            "shader:rustforge" => Some(ShaderPreset::RustForge),
            "shader:audiospectrum" => Some(ShaderPreset::AudioSpectrum),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ShaderPreset::Aurora => "Aurora Borealis",
            ShaderPreset::SynthwaveGrid => "Synthwave Grid",
            ShaderPreset::CosmicNebula => "Cosmic Nebula",
            ShaderPreset::LiquidSilk => "Liquid Silk",
            ShaderPreset::MatrixRain => "Matrix Rain",
            ShaderPreset::FirefliesBokeh => "Fireflies Bokeh",
            ShaderPreset::RustForge => "Rust Forge",
            ShaderPreset::AudioSpectrum => "Audio Spectrum",
        }
    }

    #[allow(dead_code)]
    pub fn description(&self) -> &'static str {
        match self {
            ShaderPreset::Aurora => "Flowing northern lights over a starry arctic sky",
            ShaderPreset::SynthwaveGrid => "Retro neon perspective horizon & glowing sun",
            ShaderPreset::CosmicNebula => "Parallax starfield drifting through deep nebula",
            ShaderPreset::LiquidSilk => "Smooth iridescent flowing plasma ribbons",
            ShaderPreset::MatrixRain => "Classic cascading glowing digital rain",
            ShaderPreset::FirefliesBokeh => "Calm ambient bokeh lights with gentle drift",
            ShaderPreset::RustForge => "Signature glowing Rust gear embers & aura",
            ShaderPreset::AudioSpectrum => "Live music-reactive wave from system audio",
        }
    }

    pub fn index(&self) -> u32 {
        match self {
            ShaderPreset::Aurora => 0,
            ShaderPreset::SynthwaveGrid => 1,
            ShaderPreset::CosmicNebula => 2,
            ShaderPreset::LiquidSilk => 3,
            ShaderPreset::MatrixRain => 4,
            ShaderPreset::FirefliesBokeh => 5,
            ShaderPreset::RustForge => 6,
            ShaderPreset::AudioSpectrum => 7,
        }
    }

    #[allow(dead_code)]
    pub fn accent_rgb(&self) -> [u8; 3] {
        match self {
            ShaderPreset::Aurora => [56, 224, 178],
            ShaderPreset::SynthwaveGrid => [255, 72, 165],
            ShaderPreset::CosmicNebula => [124, 114, 255],
            ShaderPreset::LiquidSilk => [78, 178, 255],
            ShaderPreset::MatrixRain => [44, 232, 108],
            ShaderPreset::FirefliesBokeh => [255, 198, 76],
            ShaderPreset::RustForge => [236, 98, 38],
            ShaderPreset::AudioSpectrum => [255, 116, 62],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperKind {
    Shader(ShaderPreset),
    Video,
    Image,
    Gif,
    Web,
    App,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallpaperItem {
    pub id: String,
    pub name: String,
    pub kind: WallpaperKind,
    /// Empty for built-in shaders; absolute path for local media.
    pub path: String,
}

impl WallpaperItem {
    pub fn from_shader(preset: ShaderPreset) -> Self {
        Self {
            id: preset.id().to_string(),
            name: preset.name().to_string(),
            kind: WallpaperKind::Shader(preset),
            path: String::new(),
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy().to_lowercase();
        let kind = match ext.as_str() {
            "mp4" | "mov" | "mkv" | "wmv" | "avi" | "m4v" | "webm" => WallpaperKind::Video,
            "gif" => WallpaperKind::Gif,
            "png" | "jpg" | "jpeg" | "bmp" | "webp" => WallpaperKind::Image,
            "html" | "htm" => WallpaperKind::Web,
            "exe" => WallpaperKind::App,
            _ => return None,
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Wallpaper".to_string());
        let full = path.to_string_lossy().to_string();
        Some(Self {
            id: format!("file:{}", full.to_lowercase()),
            name,
            kind,
            path: full,
        })
    }

    pub fn from_url(url: &str, title: Option<&str>) -> Option<Self> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return None;
        }
        let name = title
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.trim().to_string())
            .unwrap_or_else(|| trimmed.replace("https://", "").replace("http://", ""));
        Some(Self {
            id: format!("web:{}", trimmed.to_lowercase()),
            name,
            kind: WallpaperKind::Web,
            path: trimmed.to_string(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitMode {
    Fill,
    Fit,
    Stretch,
    Center,
}

impl Default for FitMode {
    fn default() -> Self {
        FitMode::Fill
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonitorMode {
    SameOnAll,
    PerMonitor,
    SpanAcrossAll,
}

impl Default for MonitorMode {
    fn default() -> Self {
        MonitorMode::SameOnAll
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CornerPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

impl Default for CornerPosition {
    fn default() -> Self {
        CornerPosition::BottomLeft
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockStyle {
    Minimal,
    GlassCard,
    NeonGlow,
    NixieTube,
}

impl Default for ClockStyle {
    fn default() -> Self {
        ClockStyle::Minimal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioVizStyle {
    Bars,
    MirrorCenter,
}

impl Default for AudioVizStyle {
    fn default() -> Self {
        AudioVizStyle::Bars
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetTheme {
    Frost,
    Aura,
    Blueprint,
    Terminal,
    Paper,
    Neon,
    Obsidian,
    Tube,
    Lcd,
    Orbit,
    Solar,
    Poster,
    Emerald,
    Arctic,
    Vapor,
    Crimson,
    Brutalist,
    Pixel,
    RustForge,
}

impl Default for WidgetTheme {
    fn default() -> Self {
        WidgetTheme::Frost
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetColors {
    pub letters: Option<[f32; 4]>,
    pub highlights: Option<[f32; 4]>,
    pub window: Option<[f32; 4]>,
    pub frame: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedArrangement {
    pub name: String,
    pub widget_theme: WidgetTheme,
    pub custom_positions: HashMap<String, [f32; 2]>,
    pub widget_opacity: f32,
    pub widget_scale: f32,
    #[serde(default)]
    pub per_widget_scale: HashMap<String, f32>,
    pub text_shadow: bool,
    pub week_starts_sunday: bool,
    pub locked_widgets: Vec<String>,
    pub color_overrides: WidgetColors,
    pub per_widget_colors: HashMap<String, WidgetColors>,
    pub enabled_flags: HashMap<String, bool>,
}

fn default_true() -> bool {
    true
}
fn default_clock_font() -> String {
    "Bahnschrift".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    pub widget_theme: WidgetTheme,
    pub show_clock: bool,
    pub clock_24h: bool,
    pub show_date: bool,
    pub show_seconds: bool,
    pub clock_style: ClockStyle,
    pub clock_position: CornerPosition,
    #[serde(default)]
    pub clock_transparent: bool,
    #[serde(default = "default_clock_font")]
    pub clock_font: String,
    pub show_analog_clock: bool,
    pub analog_position: CornerPosition,
    pub show_system_stats: bool,
    pub stats_position: CornerPosition,
    pub show_battery: bool,
    pub battery_position: CornerPosition,
    pub show_calendar: bool,
    pub calendar_position: CornerPosition,
    pub show_now_playing: bool,
    pub now_playing_position: CornerPosition,
    pub show_greeting: bool,
    pub greeting_name: String,
    pub show_weather: bool,
    pub weather_city: String,
    pub weather_position: CornerPosition,
    pub music_mode: bool,
    pub show_audio_bars: bool,
    pub audio_style: AudioVizStyle,
    pub audio_bar_color: [f32; 3],
    pub widget_opacity: f32,
    pub widget_scale: f32,
    #[serde(default)]
    pub per_widget_scale: HashMap<String, f32>,
    #[serde(default)]
    pub lock_all: bool,
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default = "default_true")]
    pub text_shadow: bool,
    #[serde(default = "default_true")]
    pub week_starts_sunday: bool,
    #[serde(default)]
    pub locked_widgets: Vec<String>,
    #[serde(default)]
    pub color_overrides: WidgetColors,
    #[serde(default)]
    pub per_widget_colors: HashMap<String, WidgetColors>,
    #[serde(default)]
    pub saved_arrangements: Vec<SavedArrangement>,
    pub custom_positions: HashMap<String, [f32; 2]>,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            widget_theme: WidgetTheme::Frost,
            show_clock: true,
            clock_24h: false,
            show_date: true,
            show_seconds: false,
            clock_style: ClockStyle::GlassCard,
            clock_position: CornerPosition::TopRight,
            clock_transparent: true,
            clock_font: default_clock_font(),
            show_analog_clock: false,
            analog_position: CornerPosition::BottomRight,
            show_system_stats: true,
            stats_position: CornerPosition::BottomLeft,
            show_battery: false,
            battery_position: CornerPosition::TopLeft,
            show_calendar: false,
            calendar_position: CornerPosition::BottomRight,
            show_now_playing: false,
            now_playing_position: CornerPosition::BottomLeft,
            show_greeting: false,
            greeting_name: String::new(),
            show_weather: false,
            weather_city: "New Delhi".to_string(),
            weather_position: CornerPosition::TopLeft,
            music_mode: false,
            show_audio_bars: true,
            audio_style: AudioVizStyle::MirrorCenter,
            audio_bar_color: [0.95, 0.39, 0.16],
            widget_opacity: 0.92,
            widget_scale: 1.0,
            per_widget_scale: HashMap::new(),
            lock_all: false,
            always_on_top: false,
            text_shadow: true,
            week_starts_sunday: true,
            locked_widgets: Vec::new(),
            color_overrides: WidgetColors::default(),
            per_widget_colors: HashMap::new(),
            saved_arrangements: Vec::new(),
            custom_positions: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeOfDayConfig {
    pub enabled: bool,
    pub morning: String,
    pub afternoon: String,
    pub evening: String,
    pub night: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateConfig {
    pub github_repo: String,
    pub auto_check: bool,
    pub auto_download: bool,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            github_repo: "amith99-99/rustwall".to_string(),
            auto_check: true,
            auto_download: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualConfig {
    pub speed: f32,        // 0.1 .. 3.0
    pub brightness: f32,   // 0.3 .. 1.7
    pub contrast: f32,     // 0.5 .. 1.6
    pub saturation: f32,   // 0.0 .. 2.0
    pub hue_shift: f32,    // 0.0 .. 1.0
    pub parallax: bool,
    pub ken_burns: bool,
    pub fps_cap: u32,      // 0 = uncapped, otherwise 15/24/30/60/120
    pub fit_mode: FitMode,
    pub video_volume: f32, // 0.0 .. 1.0
    pub video_muted: bool,
    pub video_speed: f32,  // 0.25 .. 2.0
}

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            speed: 1.0,
            brightness: 1.0,
            contrast: 1.05,
            saturation: 1.1,
            hue_shift: 0.0,
            parallax: true,
            ken_burns: true,
            fps_cap: 60,
            fit_mode: FitMode::Fill,
            video_volume: 0.25,
            video_muted: true,
            video_speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerConfig {
    pub pause_on_fullscreen: bool,
    pub pause_on_maximized: bool,
    pub pause_on_battery: bool,
    pub pause_on_lock: bool,
    pub auto_mute_fullscreen: bool,
}

impl Default for PowerConfig {
    fn default() -> Self {
        Self {
            pause_on_fullscreen: true,
            pause_on_maximized: false,
            pause_on_battery: true,
            pause_on_lock: true,
            auto_mute_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistConfig {
    pub enabled: bool,
    pub interval_minutes: u32,
    pub shuffle: bool,
    pub items: Vec<String>,
}

impl Default for PlaylistConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_minutes: 15,
            shuffle: true,
            items: ShaderPreset::all()
                .iter()
                .map(|p| p.id().to_string())
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiKeysConfig {
    pub pexels_key: String,
    pub unsplash_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub active_wallpaper: String,
    pub monitor_mode: MonitorMode,
    /// Map of monitor device name -> wallpaper id
    pub per_monitor: HashMap<String, String>,
    pub library: Vec<WallpaperItem>,
    pub visual: VisualConfig,
    pub widgets: WidgetConfig,
    pub power: PowerConfig,
    pub playlist: PlaylistConfig,
    pub time_of_day: TimeOfDayConfig,
    pub updates: UpdateConfig,
    pub api_keys: ApiKeysConfig,
    pub language: String,
    pub paused: bool,
    pub start_with_windows: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let builtins: Vec<WallpaperItem> = ShaderPreset::all()
            .iter()
            .copied()
            .map(WallpaperItem::from_shader)
            .collect();
        Self {
            active_wallpaper: ShaderPreset::RustForge.id().to_string(),
            monitor_mode: MonitorMode::SameOnAll,
            per_monitor: HashMap::new(),
            library: builtins,
            visual: VisualConfig::default(),
            widgets: WidgetConfig::default(),
            power: PowerConfig::default(),
            playlist: PlaylistConfig::default(),
            time_of_day: TimeOfDayConfig::default(),
            updates: UpdateConfig::default(),
            api_keys: ApiKeysConfig::default(),
            language: "en".to_string(),
            paused: false,
            start_with_windows: false,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        // Support portable mode if `portable.txt` sits next to RustWall.exe
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable.txt").exists() {
                    return dir.join("rustwall_config.json");
                }
            }
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("RustWall");
        let _ = std::fs::create_dir_all(&dir);
        dir.join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let mut cfg = if let Ok(data) = std::fs::read_to_string(&path) {
            serde_json::from_str::<AppConfig>(&data).unwrap_or_default()
        } else {
            AppConfig::default()
        };
        cfg.ensure_builtins();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        let _ = std::fs::rename(&tmp, &path);
        Ok(())
    }

    pub fn ensure_builtins(&mut self) {
        for preset in ShaderPreset::all() {
            if !self.library.iter().any(|w| w.id == preset.id()) {
                self.library.push(WallpaperItem::from_shader(*preset));
            }
        }
        // Remove missing local files? Keep them so external drives aren't wiped, UI marks missing.
    }

    pub fn find_item(&self, id: &str) -> Option<&WallpaperItem> {
        self.library.iter().find(|w| w.id == id)
    }

    pub fn wallpaper_for_monitor(&self, monitor_name: &str) -> WallpaperItem {
        let id = match self.monitor_mode {
            MonitorMode::PerMonitor => self
                .per_monitor
                .get(monitor_name)
                .map(|s| s.as_str())
                .unwrap_or(&self.active_wallpaper),
            _ => &self.active_wallpaper,
        };
        self.find_item(id)
            .cloned()
            .unwrap_or_else(|| WallpaperItem::from_shader(ShaderPreset::RustForge))
    }

    pub fn add_file(&mut self, path: &Path) -> Option<WallpaperItem> {
        let item = WallpaperItem::from_path(path)?;
        if let Some(existing) = self.library.iter().find(|w| w.id == item.id) {
            return Some(existing.clone());
        }
        self.library.push(item.clone());
        Some(item)
    }

    pub fn remove_item(&mut self, id: &str) -> bool {
        if ShaderPreset::from_id(id).is_some() {
            return false; // Built-in shaders stay available
        }
        let before = self.library.len();
        self.library.retain(|w| w.id != id);
        self.playlist.items.retain(|i| i != id);
        self.per_monitor.retain(|_, v| v != id);
        if self.active_wallpaper == id {
            self.active_wallpaper = ShaderPreset::RustForge.id().to_string();
        }
        self.library.len() != before
    }
}
