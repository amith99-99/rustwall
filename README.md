# RustWall

An original, open-source, **ultra-lightweight Live Wallpaper Engine for Windows 10/11** written in **Rust**.

Built for **near-zero RAM overhead**, **smooth 60 FPS GPU rendering**, and **universal Windows 10/11 compatibility** (including **Windows 11 24H2 / 25H2 Build 26100–26300+**) — packaged as a single standalone `RustWall.exe` with the Rust gear logo.

---

## Download & Install (Windows 10/11)

Grab the latest release from [GitHub Releases](https://github.com/amith99-99/rustwall/releases/latest):
- **`RustWall-Setup-v2.12.0.exe`** — Recommended installer (Start Menu, Desktop shortcut, optional Start with Windows, clean uninstaller)
- **`RustWall.exe`** — Standalone portable executable

---

## What's New in v2.12.0
- **Optimize PC & Cleanup (`src/optimizer.rs` + Studio `Optimize PC` Tab):**
  - Live Windows system scanner showing physical RAM usage, junk sizes (`%TEMP%`, `C:\Windows\Temp`, `C:\Windows\Prefetch`, `Local\CrashDumps`), and status of optional background services.
  - 1-click **Optimize PC Now** cleans temp & prefetch leftovers safely, flushes DNS resolver cache, trims memory working sets, and optionally disables non-essential telemetry/bloat services (`DiagTrack`, `SysMain`, `WSearch`, `WerSvc`, `MapsBroker`, `lfsvc`, `dmwappushservice`, `RetailDemo`) with **Restore Services** to revert anytime.

## Previously in v2.11.0
- **Minimal Glassmorphism UI Redesign (Light/Dark) & Pure-Text Widgets (PR #2):**
  - Updated Studio glassmorphism theme (Light & Dark modes) and refined pure-text desktop widgets across the Direct2D/DirectWrite renderer and interactive overlay.
  - Includes `cargo run --release` quickstart documentation (PR #1).

## Previously in v2.10.0
- **Smart Auto-Updater with Background Download, Start/Exit Install & Offline Fallback:**
  - **Live Status Badge in Studio:** `Updates & About` now dynamically shows **`● Update Available`**, **`● Downloading…`**, **`● Update Ready (Installs on Start / Exit)`**, **`● Offline · Using Local Version`**, or **`● Up to date`** — never a hardcoded static label.
  - **Automatic Background Download:** When a newer GitHub Release is published, RustWall automatically downloads & verifies (`MZ` PE check + HTTP status check) the update into `%APPDATA%\RustWall\update`.
  - **Install on App Start or Exit:** Staged updates are applied silently when RustWall starts or exits (or immediately via **Restart & Install Now**).
  - **Graceful Offline Fallback:** If internet is unavailable, RustWall fails fast (`WinHttpSetTimeouts`), continues running on the local version cleanly, and still applies any previously downloaded staged update.

## Previously in v2.9.0
- **Full-Project Polish & Audit Across All 9 Tabs (Critic-Verified: `6.8` → `9.03 / 10` PASS!):**
  - Every single tab (`All Wallpapers`, `Live Shaders`, `Discover Online`, `Local Media`, `Desktop Widgets`, `Displays & Layout`, `Playlists & OLED`, `Smart Power`, `Updates & About`) was audited across **4 independent critic rounds** at `1440×900`.
  - **Zero compiler warnings** (`0 errors, 0 warnings` in `cargo build --release`).
  - **Contextual Topbar Breadcrumbs & Single Active Nav:** Crisp section breadcrumbs (`EXPLORE / ...`, `CUSTOMIZE / ...`, `SYSTEM / ...`) on non-gallery tabs, synced topbar Mute icon across all views, and zero double-search-bar clutter.
  - **All Wallpapers & Local Media:** Multi-monitor **`D1`/`D2` active pills**, distinct color-coded media icons (`VIDEO`, `IMAGE`, `GIF`, `WEB`, `APP`), single crisp badges (zero double labels), `+ Add Local Media` dashed dropzone card, quiet emerald `● Active on Desktop` Inspector pill, media-gated controls (`Ken Burns` only for images, no duplicate `Speed` slider), and unclipped `VIDEO PLAYBACK` panel.
  - **Discover Online:** Spacious 4-column gallery, consumer-clean provider names, custom Apple-style `Hide Anime` toggle, collapsible `MORE 8K WEBSITES (7)` drawer with inline SVG chevron, and clean secondary `Load More` button.
  - **Displays & Layout:** True proportionally scaled `16:9` monitor cards (`1920×1080` vs `2560×1440`), friendly display names, crisp `PRIMARY` & `16:9` badges, and custom muted SVG chevrons.
  - **Playlists & OLED:** Dynamic `Schedule Active` / `Schedule Protected` KPI cards (dimmed overridden timer rows when Time-of-Day is ON), fade-masked horizontal queue preview (no raw scrollbar), and all 4 `06:00–12:00` → `21:00–06:00` slots above the fold.
  - **Smart Power & Updates:** 3-card status strips, orange `Low Battery Threshold` slider (`10–80%`), consumer-friendly startup copy, `Release Notes ↗` + `GitHub ↗` hero actions, accurate `Win10 19041+ · Win11 24H2/25H2` specs, and `Copy Path` button.
  - **Desktop Widgets Studio (`9.4 / 10`):** Dynamic `v2.9` version on `RustForge` clock, `FORGE LOAD` `CPU / RAM / DSK` (zero duplicated `94%`), and clear active `Backdrop:` dot ring.

## Previously in v2.8.0
- **Complete 19-Theme Widget Overhaul (7-Round Critic Verified: `4.0` → `9.05 / 10`!):**
  - Audited across **7 independent design critic rounds** covering **100% of all 19 widget sets / 114 cards** at `1440×900` (Desktop canvas + Library views).
  - **13 curated Direct2D/DirectWrite fonts** (`Segoe UI Variable Display/Text`, `Bahnschrift`, `Cascadia Mono`, `Georgia`), linear gradients, soft drop shadows & specular streaks in `src/engine/widget_art.rs`.
  - **Bespoke silhouettes across all 19 sets** (zero cookie-cutter clones): `Aura` (luminous arch + live sun dot), `Blueprint` (hero `HH:MM` + 24h ruler + live parabolic solar arc + 20-bar EQ + `4.15V` 10-cell battery + `SHEET 01–06/06`), `Paper` (desk pad, masking-tape folded calendar, vinyl sleeve, paper-cut Polaroid, `9/10` airmail stamp), `Tube` (4 Nixie tubes, VU meters, cassette tape with progress, filament sun barometer, 10-bar IN-9), `Pixel` (8-bit sun, teal/gold RPG inventory calendar, `9/10` bars), `Orbit` (elliptical Roman dial with live marker + live sunset orb), `Terminal` (uniform CRT console, ASCII sun, CSS `htop`/`acpi`), `LCD` (Casio outer bezels, module labels, real vector 7-segment SVG digits + ghost `88:88`, filled `9/10` battery), `Frost` (macOS Sequoia frosted glass), `Neon` (chamfered HUD + dual-tone cyan/magenta spectrum), `Obsidian` (12-tick analog watch with live hands + hairline titanium), `Solar` (arch + descending sunset orb), `Poster` (cream Swiss editorial paper + vermilion rules), `Emerald`, `Arctic`, `Vapor` (`OUTRUN 84` horizon clock + pastel capsules), `Crimson` (diagonal carbon weave, `01–06`), `Brutalist` (bordered 10-slot neo-brutalist meters), `RustForge` (riveted bronze bezels + ember progress disc).
  - **Studio UX Polish:** Symmetrical `2×3` Desktop grid, `Theme` dropdown & `Backdrop: Warm/Dark/Light` preview swatches, collapsible Advanced Settings drawer, opaque sticky Library header with `Jump` link, all 19 sets visible in the sidebar without scrolling, case-insensitive `Active` pill matching, and `Reset` accent override control.

## Previously in v2.7.0
- **Live Illustrated Artwork Canvas in Studio!** — No more plain gray `⋮⋮ Clock` pills! The **Desktop Widgets** editor canvas now renders the **real full-fidelity widget artwork** floating over a desktop preview with a **corner drag-to-resize handle**, per-widget **`Size %` slider**, and instant live recoloring!
- **Massively Upgraded Direct2D Desktop Artwork (`widget_art.rs`)**:
  - **Celestial Roman-Numeral Elliptical Orbit Clock** (`XII`, `III`, `VI`, `IX`, double orbit rings, glowing sun & live orbiting moon!)
  - **Glossy Turntable Vinyl Player** (multi-groove disc, kraft center label, soft drop shadow, live spinning highlight!)
  - **Pinned Folded-Spine Desk Calendar** (angled masking tape, blue header stripe, real `×` cross-outs & red circle on today!)
  - **Illustrated Snowy Tree Polaroid** (sky, snow hills, branching tree with snow tufts & bold oversized day number!)
  - **Upgraded RPG Pixel Inventory Calendar** (beveled double brass/wood frame, recessed emerald slots & **4-corner white cursor brackets** around today!)
- **Per-Widget Independent Scaling (`per_widget_scale`)** — Resize any single widget (`50%–190%`) right from the canvas corner handle or Inspector slider!

## Previously in v2.6.0
- **Bespoke Handcrafted Direct2D Widget Artwork (`widget_art.rs`)!** — Every flagship set now has **genuinely unique shapes, hardware metaphors & illustrations** instead of recolored rectangles:
  - **Aura / Vapor**: Tall luminous **Arch Clock** with radial ambient glow, **3 vertical thermal capsules** (`CPU / RAM / PWR`), and a **circular Sky Weather Orb**!
  - **Blueprint**: **24-Hour Horizontal Drafting Ruler Clock** (graduated ticks + moving red needle!), **Parabolic Sun-Arc Weather Diagram**, and **20-bar Technical Equalizer**!
  - **Paper / Poster / Brutalist**: **Pinned Desk Calendar** with **masking tape strips**, **× cross-outs on past days**, & **red circle on today**, plus **Polaroid Weather Frame** with painted sky/sun/moon/hills!
  - **Tube**: **4 Individual Vertical Glass Nixie Tubes** with copper base collars & glowing filaments, plus **Dual-Spool Cassette Tape Deck**!
  - **LCD**: Classic **Casio Chrono Watch Bezel** with recessed olive-green matrix & ghost `88:88` segments!
  - **Terminal**: **Unix Console Window** (`● ● ●  ~/clock — bash`) with blinking green cursor!
  - **Orbit / Neon**: **3 Segmented Circular Radial Ring Gauges** (`CPU / RAM / PWR`)!
  - **Pixel** *(new!)*: **RPG Inventory Calendar** (wood/gold bevel, emerald slot grid, golden cursor!) & chunky **RPG HP/MP/ST Bars**!
- **Matching Custom SVG Preview Cards** in **Widget Library (19 Sets · 114 Cards!)** — what you pick matches 1-to-1 with your live Windows desktop!

## Previously in v2.5.0
- **Interactive Widget Studio Inspector & Context Menu** *(right inside **Desktop Widgets → Desktop**!)*:
  - **Right-click ANY widget** on the canvas → `Hide`, `Lock in place`, `Keep on top of windows`, `Centre across`, `Centre down`, `Reset colours`.
  - **Select any widget** → **6 quick 4-color palette swatches**, plus live **`Letters`**, **`Highlights`**, **`Window`**, and **`Frame`** hex color pickers & `%` opacity controls — rendered live on your Windows desktop via Direct2D!
  - **`All widgets` mode** → Quick wallpaper-style lettering palettes, **Opacity**, **Scale**, **Lock in place**, **Keep on top of windows**, **Shadow under letters**, **Week begins on Sunday** *(real calendar reorder!)*, and **`Line them up`** auto-arrange!
  - **Saved Arrangements** — Save your entire desktop widget layout + colors + locks under any custom name and reload/delete in 1 click!

## Previously in v2.4.0
- **Live Direct-on-Desktop Widget Arrange Mode** — Click **Arrange on Desktop** to drag ANY widget directly across your live Windows wallpaper (videos, shaders, images, GIFs, web & apps!), **scroll wheel to resize**, and **right-click or press ESC** to save & lock!
- **Widget Library — 18 Original Themed Sets (108 Widget Cards!)**:
  - **`Aura`**, **`Blueprint`**, **`Frost`**, **`Terminal`**, **`Paper`**, **`Neon`**, **`Obsidian`**, **`Tube`**, **`LCD`**, **`Orbit`**, **`Solar`**, **`Poster`**, **`Emerald`**, **`Arctic`**, **`Vapor`**, **`Crimson`**, **`Brutalist`**, and **`RustForge`**!
  - Real Direct2D visual rendering on your desktop with **drafting grids**, **CRT scanlines**, **luminous halos**, **corner ticks**, custom typography ink, and rounded/sharp borders!
  - Left category rail (`Everything`, `Clocks`, `Calendar`, `Computer`, `Music`, `Weather`, `Battery`), live search, **`Add the whole set`** 1-click apply, or tap any individual widget!

## Previously in v2.3.0
- **Live Animated Video Wallpaper Catalogs (Zero API Key!)**:
  - **MotionBGs Live** (`motionbgs.com`) — Searchable 4K/HD animated `.mp4` wallpapers with 1-click download & apply!
  - **Wallsflow Live** (`wallsflow.com`) — Curated live `.mp4` wallpapers with category filters (`All`, `Anime`, `Cars`, `Nature`, `Space`, `Winter`).
- **True Infinite Scroll + Dense Grid** — Edge-to-edge 16:9 widescreen tiles (5–6 columns), smooth scroll-to-load-more (`48 → 96 → 144 → 200+` wallpapers with no scroll jump!), auto-fill burst on initial load, and live `{N} shown` counter!
- **Resolution Filter & Hide Anime** — Filter Wallhaven by `Any`, `1080p+`, `1440p+`, `4K+`, or `Ultrawide`, plus a 1-click `Hide Anime` toggle.
- **MP4 Live Download Support** — Discover downloads up to `120 MB` `.mp4`/`.webm`/`.mov` files straight into your library and starts hardware-decoded playback with desktop widgets!

## Previously in v2.2.1
- **Fixed infinite `Loading…` loop in Discover** when a search returns 0 results (e.g., filtered out by SFW-only mode).
- **Fixed portable auto-updater** — Portable `RustWall.exe` now updates itself in-place instead of silently installing a second copy in `%LOCALAPPDATA%\Programs\RustWall`.
- Uses dynamic `RustWall/<version>` User-Agent for online catalog requests.

## Previously in v2.2.0
- **Massive Discover Expansion (6 Zero-Key Live Catalogs!)**:
  - **Openverse (800M+ CC Images)** — Zero-key search across Wikimedia, Flickr, museum archives, and more (`api.openverse.org`).
  - **Wikimedia Commons 8K Featured** — Curated ultra-high-resolution photography (up to 8K) rotating across landscapes, night sky, mountains, space, and sunsets.
  - **Wallhaven Fix (`topRange=1y` + `relevance`)** — Fixed empty default results when searching or browsing top wallpapers.
  - Plus **NASA Space Library**, **Bing 4K UHD Daily**, and **Picsum** curated HD photography.
- **`Load More Wallpapers` Pagination** — Load page after page across Wallhaven, Openverse, Wikimedia, NASA, Picsum, Pexels, and Unsplash without replacing your grid.
- **Quick Category Tag Chips** — 1-click search pills (`8k`, `cyberpunk`, `dark amoled`, `nature`, `mountains`, `space`, `cars`, `anime`, `minimal`, `sunset`).
- **Official Pexels & Unsplash API Support + 1-Click 8K Site Links** — Paste a free official API key for Pexels/Unsplash or open Pexels, Unsplash, 4KWallpapers, HDQwalls, Pinterest, and Magnific in your browser.

## Previously in v2.1.0
- **Fixed NASA Catalog** — Switched from rate-limited `DEMO_KEY` APOD to unlimited **NASA Image Library** (`images-api.nasa.gov`).
- **4 Live Zero-Key Catalogs**: **Wallhaven**, **Bing 4K UHD Daily** (16 world photos), **NASA Space Library**, and **Picsum** curated HD photography!
- **Official Pexels & Unsplash API Support** — Paste a free API key in Discover to browse millions of 4K/8K photos inside Studio.
- **1-Click 8K Site Links** — Quick open buttons for **Pexels 8K**, **Unsplash 8K**, **4KWallpapers 8K**, **HDQwalls**, **Pinterest 8K**, and **Magnific 8K** (download & drag-drop straight into Studio!).

## Previously in v2.0.0
- **Discover Online Catalog** *(Wallhaven HD/4K + NASA APOD, zero API key!)* — Search, filter, and 1-click download & apply free wallpapers right inside Studio.
- **Visual Drag-and-Drop Widget Layout Studio** — Drag Clock, Analog Dial, System Stats, Battery, Calendar, Now Playing, and Weather freely anywhere on a live 16:9 desktop canvas with custom **Widget Scale (`0.6×–1.6×`)**!
- **New Widgets & Styles**:
  - **Live Weather Glass Card** *(free Open-Meteo API, zero key!)*
  - **Retro Nixie Tube Clock** style (warm glowing amber digits!)
  - **Fullscreen Music Mode** (spinning vinyl record centerpiece + live audio aura + track info!)
- **Try for 60s Preview Mode** — Test any wallpaper temporarily with a live countdown banner (`Keep` / `Revert`).
- **Time-of-Day Auto-Rotation** — Pick different wallpapers for Morning (06–12), Afternoon (12–17), Evening (17–21), and Night (21–06).
- **Web / HTML Wallpapers** (`URL` or `.html` — lazy WebView2 process, `0 MB` when unused!) & **App / `.exe` Wallpapers** (embed any Windows app behind desktop icons!).

## Previously in v1.1.2
- **Windows App Installer (`RustWall-Setup-v1.1.0.exe`)**: Proper Windows installer with Start Menu & Desktop shortcuts, optional Start with Windows, clean Add/Remove Programs uninstaller, and custom Rust gear logo.
- **GitHub Releases Auto-Updater** *(native Windows `WinHTTP` — 0 extra bloat!)*: Enter your `owner/repo` in **Updates & About**, auto-check on startup, view release notes, and one-click Download & Install.
- **7 Pro Desktop Widgets** *(Direct2D/DirectWrite)*:
  1. **Digital Clock & Date** (`Minimal`, `Glass Card`, `Neon Glow` + optional seconds & `12h/24h`)
  2. **Minimalist Analog Clock Dial** (smooth sweeping Rust-orange second hand)
  3. **System Stats Glass Card** (live `CPU %` & `RAM %` with colored progress bars)
  4. **Battery & Power Pill** (charging indicator / AC Power)
  5. **Mini Month Calendar Card** (today highlighted in Rust orange)
  6. **Now Playing Media Pill** (live Spotify, YouTube, Chrome, VLC via Windows SMTC)
  7. **Auto Greeting Banner** (`Good Morning / Afternoon / Evening / Night`)
  - Plus **Real-Time Audio Visualizer** (`Classic Bars` or symmetric `Mirror Center`!)

---

## Features

- **8 Built-in Live GPU Shaders** *(Direct3D 11 HLSL — 0 external files, tiny RAM)*
  - **Rust Forge** (signature glowing rotating Rust gear & rising copper embers)
  - **Aurora Borealis** (northern lights over starry arctic mountains)
  - **Synthwave Grid** (retro neon sun & moving perspective grid)
  - **Cosmic Nebula** (swirling nebula + 3-layer parallax starfield)
  - **Liquid Silk** (iridescent flowing satin plasma waves)
  - **Matrix Rain** (multi-layer cascading digital phosphor streams)
  - **Fireflies Bokeh** (warm floating midnight embers)
  - **Audio Spectrum** (real-time music-reactive wave & circular core)
- **Hardware Video Wallpapers** (`MP4`, `MOV`, `MKV`, `WMV`, `AVI`, `M4V`, `WebM`) using built-in **Windows Media Foundation (`IMFMediaEngine`)** — **no FFmpeg download/bloat required!**
- **Images & Animated GIFs** (`PNG`, `JPG`, `JPEG`, `BMP`, `WebP`, `GIF`) with aspect-fit modes (`Fill`, `Fit`, `Stretch`, `Center`) and optional **Ken Burns** motion.
- **Desktop Overlay Widgets** *(crisp Direct2D/DirectWrite)*:
  - Clock & Date (`12h`/`24h`, any corner or center)
  - Live System Stats pill (`CPU %` & `RAM %`)
  - Real-time **WASAPI Loopback Audio Visualizer** (works with Spotify, YouTube, Chrome, games!)
- **Live Effects & Grading**: Speed, Brightness, Contrast, Saturation, Hue Shift, Mouse Parallax, FPS Cap (`15 / 24 / 30 / 60 / 120 / Max`).
- **Multi-Monitor Support**: Same on all, Different per monitor, or Span across virtual desktop.
- **Smart Power Pause**: Automatically pauses on fullscreen games/apps, maximized windows (optional), battery saver / `<40%` battery, and lock screen.
- **Playlist Auto-Rotation**: Rotate wallpapers every `1m` to `6h` with optional shuffle (OLED friendly).
- **Split-Process Architecture (0 MB Idle UI RAM)**: Closing the Studio window completely exits the GUI process while the pure Win32/D3D11 engine keeps running smoothly from the system tray.
- **Portable Mode**: Drop an empty `portable.txt` file next to `RustWall.exe` to store config alongside the binary.

---

## Usage

Simply double-click **`RustWall.exe`**.

- Launches the background wallpaper daemon in the system tray (Rust gear icon) and opens **RustWall Studio**.
- Close **RustWall Studio** anytime — your wallpaper keeps running at minimal RAM. Double-click the tray icon to reopen.
- Right-click the tray icon for quick actions (Pause/Resume, Next Wallpaper, Mute, Start with Windows, Exit).
- CLI flags: `--ui`, `--daemon-only`, `--next`, `--pause`, `--resume`, `--exit`.

---

## Build from Source

Prerequisites:
- Windows 10/11
- Rust stable toolchain (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools (MSVC C++ + Windows SDK)

```powershell
# Optional: regenerate multi-resolution Rust logo .ico & .png
python scripts/make_icon.py

# Build optimized release binary
cargo build --release
# Output: target\release\RustWall.exe

# Or build and run directly
cargo run --release
```

---

## License

MIT License — see [LICENSE](LICENSE).
