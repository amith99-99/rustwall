//! Bespoke Direct2D widget artwork & silhouettes for RustWall v2.6.0.
//! 100% original MIT code — gives every flagship widget family genuinely distinct
//! geometry, hardware metaphors, and illustrations (not just recolored rectangles!).

use crate::config::{AppConfig, WidgetTheme};
use crate::discover::WeatherInfo;
use crate::engine::audio::AudioSnapshot;
use crate::engine::d3d_renderer::{WidgetFonts, WidgetHitBox};
use crate::engine::media_info::NowPlaying;
use crate::engine::sysmon::SysStats;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};

#[inline]
fn c(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

unsafe fn br(rt: &ID2D1RenderTarget, r: f32, g: f32, b: f32, a: f32) -> Option<ID2D1SolidColorBrush> {
    rt.CreateSolidColorBrush(&c(r, g, b, a), None).ok()
}

unsafe fn txt(
    rt: &ID2D1RenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
) {
    let w: Vec<u16> = text.encode_utf16().collect();
    rt.DrawText(
        &w,
        fmt,
        &rect,
        brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

fn month_days(yr: i32, mo: i32) -> i32 {
    let leap = (yr % 4 == 0 && yr % 100 != 0) || (yr % 400 == 0);
    match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => 30,
    }
}

fn first_dow_sun0(yr: i32, mo: i32) -> i32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let sy = if mo < 3 { yr - 1 } else { yr };
    (sy + sy / 4 - sy / 100 + sy / 400 + t[(mo - 1).clamp(0, 11) as usize] + 1) % 7
}

fn trunc_str(s: &str, max_ch: usize) -> String {
    let mut it = s.chars();
    let out: String = it.by_ref().take(max_ch).collect();
    if it.next().is_some() { format!("{out}…") } else { out }
}

/// Returns `true` if this widget key received a bespoke handcrafted artwork drawing
/// for the active `WidgetTheme` (so caller skips drawing the generic fallback rectangle).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_bespoke_clock(
    rt: &ID2D1RenderTarget,
    theme: WidgetTheme,
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
    st: &SYSTEMTIME,
    cfg: &AppConfig,
    fonts: &WidgetFonts,
    hit_boxes: &mut Vec<WidgetHitBox>,
) -> bool {
    let hh = if cfg.widgets.clock_24h {
        format!("{:02}", st.wHour)
    } else {
        let h12 = match st.wHour % 12 { 0 => 12, v => v };
        format!("{:02}", h12)
    };
    let mm = format!("{:02}", st.wMinute);
    let time_str = format!("{hh}:{mm}");
    let months = ["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
    let days = ["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
    let d_sub = format!(
        "{}, {} {}",
        days.get(st.wDayOfWeek as usize).copied().unwrap_or(""),
        st.wDay,
        months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("")
    );

    match theme {
        // ── AURA: Tall luminous Arch/Dome Clock with radial ambient glow! ──
        WidgetTheme::Aura | WidgetTheme::Vapor => {
            let bw = 188.0 * scale;
            let bh = 248.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Arch Clock", x, y, w: bw, h: bh });
            let (base_rgb, glow1, glow2) = if theme == WidgetTheme::Aura {
                ((0.18, 0.34, 0.84), (0.50, 0.72, 1.0), (1.0, 0.44, 0.68))
            } else {
                ((0.28, 0.14, 0.42), (0.86, 0.56, 0.96), (0.36, 0.92, 0.86))
            };
            let body = br(rt, base_rgb.0, base_rgb.1, base_rgb.2, 0.86 * alpha);
            let top_dome = D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.5, y: y + bw * 0.5 }, radiusX: bw * 0.5, radiusY: bw * 0.5 };
            let bot_rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y + bw * 0.5, right: x + bw, bottom: y + bh }, radiusX: 18.0 * scale, radiusY: 18.0 * scale };
            if let Some(ref b) = body {
                rt.FillEllipse(&top_dome, b);
                rt.FillRoundedRectangle(&bot_rect, b);
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y + bw * 0.48, right: x + bw, bottom: y + bh - 20.0 * scale }, b);
            }
            // Layered radial aura blooms inside the arch
            if let Some(ref g1) = br(rt, glow1.0, glow1.1, glow1.2, 0.24 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.66, y: y + bh * 0.30 }, radiusX: bw * 0.38, radiusY: bw * 0.38 }, g1);
            }
            if let Some(ref g1b) = br(rt, glow1.0, glow1.1, glow1.2, 0.18 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.70, y: y + bh * 0.26 }, radiusX: bw * 0.20, radiusY: bw * 0.20 }, g1b);
            }
            if let Some(ref g2) = br(rt, glow2.0, glow2.1, glow2.2, 0.22 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.28, y: y + bh * 0.80 }, radiusX: bw * 0.32, radiusY: bw * 0.26 }, g2);
            }
            // Crisp hairline arch outline
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.38 * alpha) {
                rt.DrawEllipse(&top_dome, rim, 1.2 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x, y: y + bw * 0.5 }, D2D_POINT_2F { x, y: y + bh - 16.0 * scale }, rim, 1.2 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x: x + bw, y: y + bw * 0.5 }, D2D_POINT_2F { x: x + bw, y: y + bh - 16.0 * scale }, rim, 1.2 * scale, None);
            }
            if let (Some(ref fc), Some(ref fs), Some(ref wb), Some(ref db)) =
                (&fonts.clock, &fonts.stats, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.90, 0.94, 1.0, 0.82 * alpha))
            {
                let _ = fc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fc.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                txt(rt, &time_str, fc, D2D_RECT_F { left: x, top: y + bh * 0.58, right: x + bw, bottom: y + bh * 0.84 }, wb);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &d_sub, fs, D2D_RECT_F { left: x + 8.0 * scale, top: y + bh * 0.82, right: x + bw - 8.0 * scale, bottom: y + bh - 8.0 * scale }, db);
            }
            true
        }

        // ── BLUEPRINT: 24-Hour Horizontal Drafting Ruler Clock! ──
        WidgetTheme::Blueprint => {
            let bw = 420.0 * scale;
            let bh = 88.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Ruler Clock", x, y, w: bw, h: bh });
            let ruler_h = 54.0 * scale;
            // Warm architectural wood/ivory ruler strip
            if let Some(ref bg) = br(rt, 0.97, 0.95, 0.89, 0.96 * alpha) {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + ruler_h }, radiusX: 4.0 * scale, radiusY: 4.0 * scale },
                    bg,
                );
            }
            if let Some(ref bdr) = br(rt, 0.22, 0.26, 0.34, 0.88 * alpha) {
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + ruler_h }, radiusX: 4.0 * scale, radiusY: 4.0 * scale },
                    bdr, 1.5 * scale, None,
                );
            }
            let pad_x = 18.0 * scale;
            let span = bw - pad_x * 2.0;
            if let (Some(ref ink), Some(ref fs)) = (br(rt, 0.14, 0.16, 0.20, 0.92 * alpha), &fonts.stats) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                for h_i in 0..=24 {
                    let tx = x + pad_x + (h_i as f32 / 24.0) * span;
                    let major = h_i % 2 == 0;
                    let th = if major { 12.0 * scale } else { 7.0 * scale };
                    rt.DrawLine(D2D_POINT_2F { x: tx, y }, D2D_POINT_2F { x: tx, y: y + th }, ink, (if major { 1.4 } else { 0.9 }) * scale, None);
                    if major && h_i % 4 == 0 {
                        txt(rt, &format!("{h_i}"), fs, D2D_RECT_F { left: tx - 14.0 * scale, top: y + 14.0 * scale, right: tx + 14.0 * scale, bottom: y + 32.0 * scale }, ink);
                    }
                }
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &d_sub, fs, D2D_RECT_F { left: x + pad_x, top: y + 32.0 * scale, right: x + bw - 80.0 * scale, bottom: y + ruler_h - 4.0 * scale }, ink);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, "1 : 86 400", fs, D2D_RECT_F { left: x + bw - 100.0 * scale, top: y + 32.0 * scale, right: x + bw - pad_x, bottom: y + ruler_h - 4.0 * scale }, ink);
            }
            // Bright red moving time cursor needle + pill tag
            let frac = (st.wHour as f32 + st.wMinute as f32 / 60.0) / 24.0;
            let cx = x + pad_x + frac.clamp(0.0, 1.0) * span;
            if let (Some(ref red), Some(ref wb), Some(ref fs)) = (br(rt, 0.92, 0.20, 0.16, alpha), br(rt, 1.0, 1.0, 1.0, alpha), &fonts.stats) {
                rt.DrawLine(D2D_POINT_2F { x: cx, y: y - 4.0 * scale }, D2D_POINT_2F { x: cx, y: y + ruler_h + 6.0 * scale }, red, 2.4 * scale, None);
                let pw = 66.0 * scale;
                let px = (cx - pw * 0.5).clamp(x, x + bw - pw);
                let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: px, top: y + ruler_h + 4.0 * scale, right: px + pw, bottom: y + bh - 4.0 * scale }, radiusX: 5.0 * scale, radiusY: 5.0 * scale };
                rt.FillRoundedRectangle(&rr, red);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                txt(rt, &time_str, fs, rr.rect, wb);
            }
            true
        }

        // ── TUBE: 4 Individual Dark Glass Nixie Tubes with copper bases & glowing filaments! ──
        WidgetTheme::Tube => {
            let tw = 64.0 * scale;
            let th = 128.0 * scale;
            let gap = 12.0 * scale;
            let bw = tw * 4.0 + gap * 3.0 + 18.0 * scale;
            let bh = th + 24.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Nixie Tubes", x, y, w: bw, h: bh });
            // Wooden / dark steel base plinth
            if let Some(ref base) = br(rt, 0.14, 0.09, 0.06, 0.94 * alpha) {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y + th - 6.0 * scale, right: x + bw, bottom: y + bh }, radiusX: 8.0 * scale, radiusY: 8.0 * scale },
                    base,
                );
            }
            let digits: Vec<char> = format!("{hh}{mm}").chars().collect();
            for (i, ch) in digits.iter().enumerate() {
                let extra = if i >= 2 { 18.0 * scale } else { 0.0 };
                let tx = x + i as f32 * (tw + gap) + extra;
                let r_top = tw * 0.5;
                // Glass cylinder silhouette
                if let Some(ref glass) = br(rt, 0.06, 0.03, 0.02, 0.88 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + r_top }, radiusX: r_top, radiusY: r_top }, glass);
                    rt.FillRectangle(&D2D_RECT_F { left: tx, top: y + r_top, right: tx + tw, bottom: y + th }, glass);
                }
                if let Some(ref glow) = br(rt, 1.0, 0.42, 0.08, 0.24 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + th * 0.56 }, radiusX: r_top * 0.72, radiusY: r_top * 0.95 }, glow);
                }
                if let Some(ref rim) = br(rt, 1.0, 0.62, 0.26, 0.42 * alpha) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + r_top }, radiusX: r_top, radiusY: r_top }, rim, 1.1 * scale, None);
                    rt.DrawLine(D2D_POINT_2F { x: tx, y: y + r_top }, D2D_POINT_2F { x: tx, y: y + th }, rim, 1.1 * scale, None);
                    rt.DrawLine(D2D_POINT_2F { x: tx + tw, y: y + r_top }, D2D_POINT_2F { x: tx + tw, y: y + th }, rim, 1.1 * scale, None);
                }
                // Copper base collar
                if let Some(ref col) = br(rt, 0.52, 0.30, 0.14, 0.95 * alpha) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tx + 4.0 * scale, top: y + th - 14.0 * scale, right: tx + tw - 4.0 * scale, bottom: y + th + 2.0 * scale }, radiusX: 3.0 * scale, radiusY: 3.0 * scale },
                        col,
                    );
                }
                // Glowing filament digit
                if let (Some(ref fc), Some(ref nf), Some(ref ng)) =
                    (&fonts.clock, br(rt, 1.0, 0.68, 0.20, alpha), br(rt, 1.0, 0.34, 0.04, 0.38 * alpha))
                {
                    let _ = fc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = fc.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let dr = D2D_RECT_F { left: tx, top: y + 18.0 * scale, right: tx + tw, bottom: y + th - 16.0 * scale };
                    let s = ch.to_string();
                    for (ox, oy) in [(-2.5, 0.0), (2.5, 0.0), (0.0, -2.5), (0.0, 2.5)] {
                        txt(rt, &s, fc, D2D_RECT_F { left: dr.left + ox * scale, top: dr.top + oy * scale, right: dr.right + ox * scale, bottom: dr.bottom + oy * scale }, ng);
                    }
                    txt(rt, &s, fc, dr, nf);
                }
            }
            // Blinking center neon colon dots
            let colon_on = (st.wMilliseconds / 500) == 0;
            if let Some(ref dot) = br(rt, 1.0, 0.56, 0.12, if colon_on { alpha } else { 0.25 * alpha }) {
                let cx = x + (tw + gap) * 2.0 + 3.0 * scale;
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: y + th * 0.42 }, radiusX: 4.5 * scale, radiusY: 4.5 * scale }, dot);
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: y + th * 0.64 }, radiusX: 4.5 * scale, radiusY: 4.5 * scale }, dot);
            }
            true
        }

        // ── LCD: Classic Casio Watch Outer Bezel & Recessed Olive-Green Matrix! ──
        WidgetTheme::Lcd => {
            let bw = 276.0 * scale;
            let bh = 122.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "LCD Watch", x, y, w: bw, h: bh });
            if let Some(ref bezel) = br(rt, 0.16, 0.17, 0.19, 0.96 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 16.0 * scale, radiusY: 16.0 * scale }, bezel);
            }
            if let Some(ref lcd) = br(rt, 0.64, 0.72, 0.56, 0.98 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 14.0 * scale, top: y + 22.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 14.0 * scale }, radiusX: 6.0 * scale, radiusY: 6.0 * scale }, lcd);
            }
            if let (Some(ref fc), Some(ref fs), Some(ref ink), Some(ref ghost), Some(ref lbl)) = (
                &fonts.clock,
                &fonts.stats,
                br(rt, 0.08, 0.13, 0.07, 0.95 * alpha),
                br(rt, 0.14, 0.20, 0.12, 0.10 * alpha),
                br(rt, 0.86, 0.88, 0.90, 0.75 * alpha),
            ) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, "RUSTWALL CHRONO", fs, D2D_RECT_F { left: x + 16.0 * scale, top: y + 4.0 * scale, right: x + bw - 16.0 * scale, bottom: y + 20.0 * scale }, lbl);
                let _ = fc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fc.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let tr = D2D_RECT_F { left: x + 18.0 * scale, top: y + 32.0 * scale, right: x + bw - 18.0 * scale, bottom: y + bh - 26.0 * scale };
                txt(rt, "88:88", fc, tr, ghost);
                txt(rt, &time_str, fc, tr, ink);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &d_sub.to_uppercase(), fs, D2D_RECT_F { left: x + 18.0 * scale, top: y + bh - 34.0 * scale, right: x + bw - 18.0 * scale, bottom: y + bh - 16.0 * scale }, ink);
            }
            true
        }

        // ── ORBIT: Celestial Roman-Numeral Elliptical Orbit Clock! ──
        WidgetTheme::Orbit => {
            let bw = 276.0 * scale;
            let bh = 166.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Celestial Orbit", x, y, w: bw, h: bh });
            let cx = x + bw * 0.5;
            let cy = y + bh * 0.5;
            let rx = bw * 0.41;
            let ry = bh * 0.34;
            if let (Some(ref line_b), Some(ref dim_b), Some(ref gold_b), Some(ref wb), Some(ref fs), Some(ref fd)) = (
                br(rt, 0.94, 0.90, 0.82, 0.46 * alpha),
                br(rt, 0.94, 0.90, 0.82, 0.72 * alpha),
                br(rt, 0.98, 0.78, 0.30, alpha),
                br(rt, 1.0, 0.98, 0.95, alpha),
                &fonts.stats,
                &fonts.date,
            ) {
                // Double concentric orbit ellipses
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry }, line_b, 1.2 * scale, None);
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx * 0.90, radiusY: ry * 0.86 }, line_b, 0.8 * scale, None);
                // 12 radial tick marks & cardinal Roman numerals
                let romans = ["XII","I","II","III","IV","V","VI","VII","VIII","IX","X","XI"];
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let tx = cx + a.cos() * rx * 1.14;
                    let ty = cy + a.sin() * ry * 1.20;
                    rt.DrawLine(
                        D2D_POINT_2F { x: cx + a.cos() * rx * 0.90, y: cy + a.sin() * ry * 0.86 },
                        D2D_POINT_2F { x: cx + a.cos() * rx, y: cy + a.sin() * ry },
                        line_b,
                        1.0 * scale,
                        None,
                    );
                    if i % 3 == 0 || i % 2 == 0 {
                        txt(rt, romans[i], fs, D2D_RECT_F { left: tx - 16.0 * scale, top: ty - 9.0 * scale, right: tx + 16.0 * scale, bottom: ty + 9.0 * scale }, dim_b);
                    }
                }
                // Live orbiting crescent moon dot
                let frac = ((st.wHour as f32 + st.wMinute as f32 / 60.0) / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let mx = cx + frac.cos() * rx;
                let my = cy + frac.sin() * ry;
                if let Some(ref moon_bg) = br(rt, 0.08, 0.12, 0.20, alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: mx, y: my }, radiusX: 7.0 * scale, radiusY: 7.0 * scale }, moon_bg);
                }
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: mx, y: my }, radiusX: 7.0 * scale, radiusY: 7.0 * scale }, wb, 1.3 * scale, None);

                // Radiant sun emblem on left side of center
                let sun_x = cx - 54.0 * scale;
                for r_i in 0..12 {
                    let ra = (r_i as f32 / 12.0) * std::f32::consts::TAU;
                    rt.DrawLine(
                        D2D_POINT_2F { x: sun_x + ra.cos() * 11.0 * scale, y: cy + ra.sin() * 11.0 * scale },
                        D2D_POINT_2F { x: sun_x + ra.cos() * 18.0 * scale, y: cy + ra.sin() * 18.0 * scale },
                        gold_b, 1.3 * scale, None,
                    );
                }
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sun_x, y: cy }, radiusX: 9.0 * scale, radiusY: 9.0 * scale }, gold_b);

                // Centered crisp date & time
                let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &time_str, fd, D2D_RECT_F { left: cx - 28.0 * scale, top: cy - 22.0 * scale, right: cx + 82.0 * scale, bottom: cy + 4.0 * scale }, wb);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &d_sub, fs, D2D_RECT_F { left: cx - 28.0 * scale, top: cy + 3.0 * scale, right: cx + 88.0 * scale, bottom: cy + 24.0 * scale }, dim_b);
            }
            true
        }

        // ── TERMINAL: Unix Console Window with ● ● ● header & blinking block cursor! ──
        WidgetTheme::Terminal => {
            let bw = 304.0 * scale;
            let bh = 126.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Terminal Clock", x, y, w: bw, h: bh });
            if let Some(ref bg) = br(rt, 0.02, 0.05, 0.03, 0.92 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 8.0 * scale, radiusY: 8.0 * scale }, bg);
            }
            if let Some(ref top) = br(rt, 0.05, 0.12, 0.08, 0.95 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + 26.0 * scale }, radiusX: 8.0 * scale, radiusY: 8.0 * scale }, top);
            }
            if let Some(ref bdr) = br(rt, 0.28, 0.94, 0.48, 0.56 * alpha) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 8.0 * scale, radiusY: 8.0 * scale }, bdr, 1.3 * scale, None);
            }
            // Traffic light dots
            for (i, rgb) in [(1.0, 0.36, 0.34), (1.0, 0.74, 0.22), (0.28, 0.86, 0.42)].iter().enumerate() {
                if let Some(ref db) = br(rt, rgb.0, rgb.1, rgb.2, alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + (16.0 + i as f32 * 14.0) * scale, y: y + 13.0 * scale }, radiusX: 4.0 * scale, radiusY: 4.0 * scale }, db);
                }
            }
            if let (Some(ref fc), Some(ref fs), Some(ref fg), Some(ref dim)) =
                (&fonts.clock, &fonts.stats, br(rt, 0.34, 1.0, 0.56, alpha), br(rt, 0.20, 0.74, 0.38, 0.86 * alpha))
            {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, "~/clock — bash", fs, D2D_RECT_F { left: x + 64.0 * scale, top: y + 4.0 * scale, right: x + bw - 10.0 * scale, bottom: y + 24.0 * scale }, dim);
                let _ = fc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!(">{time_str}"), fc, D2D_RECT_F { left: x + 14.0 * scale, top: y + 32.0 * scale, right: x + bw - 14.0 * scale, bottom: y + 98.0 * scale }, fg);
                txt(rt, &format!("$ date  →  {d_sub}"), fs, D2D_RECT_F { left: x + 14.0 * scale, top: y + 96.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 6.0 * scale }, dim);
                if (st.wMilliseconds / 500) == 0 {
                    rt.FillRectangle(&D2D_RECT_F { left: x + bw - 26.0 * scale, top: y + 50.0 * scale, right: x + bw - 14.0 * scale, bottom: y + 84.0 * scale }, fg);
                }
            }
            true
        }

        _ => false,
    }
}

/// Bespoke Calendar artwork (Pinned Tape Paper Calendar with × cross-outs & red circle,
/// OR RPG Pixel Inventory Calendar with wood/gold bevel & emerald grid!).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_bespoke_calendar(
    rt: &ID2D1RenderTarget,
    theme: WidgetTheme,
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
    st: &SYSTEMTIME,
    week_starts_sunday: bool,
    fonts: &WidgetFonts,
    hit_boxes: &mut Vec<WidgetHitBox>,
) -> bool {
    let months = ["January","February","March","April","May","June","July","August","September","October","November","December"];
    let mname = months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("");
    let yr = st.wYear as i32;
    let mo = st.wMonth as i32;
    let dim_days = month_days(yr, mo);
    let d0 = first_dow_sun0(yr, mo);
    let start_dow = if week_starts_sunday { d0 } else { (d0 + 6) % 7 };
    let hdrs = if week_starts_sunday { ["S","M","T","W","T","F","S"] } else { ["M","T","W","T","F","S","S"] };

    match theme {
        // ── PAPER: Pinned Desk Calendar with masking tape strips, × cross-outs & red circle on today! ──
        WidgetTheme::Paper | WidgetTheme::Poster | WidgetTheme::Brutalist => {
            let cw = 266.0 * scale;
            let ch = 208.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "calendar", label: "Paper Calendar", x, y, w: cw, h: ch });
            // Drop shadow
            if let Some(ref sh) = br(rt, 0.0, 0.0, 0.0, 0.30 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 5.0 * scale, top: y + 6.0 * scale, right: x + cw + 5.0 * scale, bottom: y + ch + 6.0 * scale }, sh);
            }
            if let Some(ref bg) = br(rt, 0.98, 0.96, 0.92, 0.98 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch }, bg);
            }
            // Top masking tape strips (angled look via stacked bevel strips)!
            if let Some(ref tape) = br(rt, 0.94, 0.84, 0.56, 0.86 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 12.0 * scale, top: y - 7.0 * scale, right: x + 56.0 * scale, bottom: y + 8.0 * scale }, tape);
                rt.FillRectangle(&D2D_RECT_F { left: x + cw - 56.0 * scale, top: y - 7.0 * scale, right: x + cw - 12.0 * scale, bottom: y + 8.0 * scale }, tape);
            }
            // Subtle center fold crease line shading
            if let Some(ref fold) = br(rt, 0.0, 0.0, 0.0, 0.06 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + cw * 0.5 - 1.5 * scale, top: y + 36.0 * scale, right: x + cw * 0.5 + 1.5 * scale, bottom: y + ch }, fold);
            }
            // Header color strip for days of week
            if let Some(ref hdr_bar) = br(rt, 0.14, 0.34, 0.70, 0.92 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 12.0 * scale, top: y + 36.0 * scale, right: x + cw - 12.0 * scale, bottom: y + 54.0 * scale }, hdr_bar);
            }
            if let (Some(ref ink), Some(ref dim), Some(ref red), Some(ref grid_b), Some(ref fs)) = (
                br(rt, 0.12, 0.13, 0.16, 0.95 * alpha),
                br(rt, 0.42, 0.40, 0.38, 0.85 * alpha),
                br(rt, 0.86, 0.16, 0.16, 0.92 * alpha),
                br(rt, 0.15, 0.16, 0.20, 0.14 * alpha),
                &fonts.stats,
            ) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, mname, fs, D2D_RECT_F { left: x + 14.0 * scale, top: y + 10.0 * scale, right: x + cw * 0.65, bottom: y + 32.0 * scale }, br(rt, 0.14, 0.32, 0.68, alpha).as_ref().unwrap_or(ink));
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, &yr.to_string(), fs, D2D_RECT_F { left: x + cw * 0.60, top: y + 10.0 * scale, right: x + cw - 14.0 * scale, bottom: y + 32.0 * scale }, ink);

                let cell_w = (cw - 24.0 * scale) / 7.0;
                let cell_h = 24.0 * scale;
                let gx = x + 12.0 * scale;
                let gy = y + 36.0 * scale;
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let Some(ref hdr_fg) = br(rt, 1.0, 1.0, 1.0, 0.96 * alpha) {
                    for (i, d) in hdrs.iter().enumerate() {
                        txt(rt, d, fs, D2D_RECT_F { left: gx + i as f32 * cell_w, top: gy, right: gx + (i + 1) as f32 * cell_w, bottom: gy + 18.0 * scale }, hdr_fg);
                    }
                }
                for day in 1..=dim_days {
                    let idx = start_dow + (day - 1);
                    let col = (idx % 7) as f32;
                    let row = (idx / 7) as f32;
                    let rx = gx + col * cell_w;
                    let ry = gy + 20.0 * scale + row * cell_h;
                    let rect = D2D_RECT_F { left: rx, top: ry, right: rx + cell_w, bottom: ry + cell_h };
                    rt.DrawRectangle(&rect, grid_b, 0.7, None);
                    txt(rt, &day.to_string(), fs, rect, if day < st.wDay as i32 { dim } else { ink });
                    if day < st.wDay as i32 {
                        // Cross out past days with pencil ×!
                        rt.DrawLine(D2D_POINT_2F { x: rx + 5.0 * scale, y: ry + 4.0 * scale }, D2D_POINT_2F { x: rx + cell_w - 5.0 * scale, y: ry + cell_h - 4.0 * scale }, dim, 1.0 * scale, None);
                        rt.DrawLine(D2D_POINT_2F { x: rx + cell_w - 5.0 * scale, y: ry + 4.0 * scale }, D2D_POINT_2F { x: rx + 5.0 * scale, y: ry + cell_h - 4.0 * scale }, dim, 1.0 * scale, None);
                    } else if day == st.wDay as i32 {
                        // Hand-drawn red oval around today!
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: rx + cell_w * 0.5, y: ry + cell_h * 0.5 }, radiusX: cell_w * 0.42, radiusY: cell_h * 0.42 }, red, 2.0 * scale, None);
                    }
                }
            }
            true
        }

        // ── PIXEL: Retro RPG Inventory Calendar (wood/gold bevel + emerald slots + golden cursor!) ──
        WidgetTheme::Pixel => {
            let cw = 266.0 * scale;
            let ch = 204.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "calendar", label: "RPG Calendar", x, y, w: cw, h: ch });
            // Double pixel frame: outer brown + gold inner bevel
            if let Some(ref outer) = br(rt, 0.24, 0.16, 0.08, 0.96 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch }, outer);
            }
            if let Some(ref gold) = br(rt, 0.84, 0.64, 0.24, 0.95 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x + 2.0 * scale, top: y + 2.0 * scale, right: x + cw - 2.0 * scale, bottom: y + ch - 2.0 * scale }, gold, 3.0 * scale, None);
            }
            if let Some(ref bg) = br(rt, 0.10, 0.24, 0.21, 0.96 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 8.0 * scale, top: y + 8.0 * scale, right: x + cw - 8.0 * scale, bottom: y + ch - 8.0 * scale }, bg);
            }
            if let (Some(ref gold), Some(ref cream), Some(ref slot_b), Some(ref fs)) = (
                br(rt, 0.98, 0.80, 0.26, alpha),
                br(rt, 0.96, 0.92, 0.80, alpha),
                br(rt, 0.18, 0.36, 0.32, 0.92 * alpha),
                &fonts.stats,
            ) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &format!("{mname}  {yr}"), fs, D2D_RECT_F { left: x + 10.0 * scale, top: y + 12.0 * scale, right: x + cw - 10.0 * scale, bottom: y + 34.0 * scale }, gold);
                let cell_w = (cw - 28.0 * scale) / 7.0;
                let cell_h = 23.0 * scale;
                let gx = x + 14.0 * scale;
                let gy = y + 34.0 * scale;
                for (i, d) in hdrs.iter().enumerate() {
                    txt(rt, d, fs, D2D_RECT_F { left: gx + i as f32 * cell_w, top: gy, right: gx + (i + 1) as f32 * cell_w, bottom: gy + 20.0 * scale }, cream);
                }
                for day in 1..=dim_days {
                    let idx = start_dow + (day - 1);
                    let col = (idx % 7) as f32;
                    let row = (idx / 7) as f32;
                    let rx = gx + col * cell_w + 2.0 * scale;
                    let ry = gy + 20.0 * scale + row * cell_h + 2.0 * scale;
                    let sr = D2D_RECT_F { left: rx, top: ry, right: rx + cell_w - 4.0 * scale, bottom: ry + cell_h - 4.0 * scale };
                    rt.DrawRectangle(&sr, slot_b, 1.2 * scale, None);
                    if day == st.wDay as i32 {
                        rt.FillRectangle(&sr, gold);
                        // 4 crisp RPG corner selector brackets around today!
                        if let Some(ref wh) = br(rt, 1.0, 1.0, 1.0, alpha) {
                            let bk = 5.0 * scale;
                            let bw2 = 1.8 * scale;
                            rt.DrawLine(D2D_POINT_2F { x: sr.left - 1.0, y: sr.top - 1.0 }, D2D_POINT_2F { x: sr.left + bk, y: sr.top - 1.0 }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.left - 1.0, y: sr.top - 1.0 }, D2D_POINT_2F { x: sr.left - 1.0, y: sr.top + bk }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.right + 1.0, y: sr.top - 1.0 }, D2D_POINT_2F { x: sr.right - bk, y: sr.top - 1.0 }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.right + 1.0, y: sr.top - 1.0 }, D2D_POINT_2F { x: sr.right + 1.0, y: sr.top + bk }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.left - 1.0, y: sr.bottom + 1.0 }, D2D_POINT_2F { x: sr.left + bk, y: sr.bottom + 1.0 }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.left - 1.0, y: sr.bottom + 1.0 }, D2D_POINT_2F { x: sr.left - 1.0, y: sr.bottom - bk }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.right + 1.0, y: sr.bottom + 1.0 }, D2D_POINT_2F { x: sr.right - bk, y: sr.bottom + 1.0 }, wh, bw2, None);
                            rt.DrawLine(D2D_POINT_2F { x: sr.right + 1.0, y: sr.bottom + 1.0 }, D2D_POINT_2F { x: sr.right + 1.0, y: sr.bottom - bk }, wh, bw2, None);
                        }
                        if let Some(ref dark) = br(rt, 0.12, 0.10, 0.06, alpha) {
                            txt(rt, &day.to_string(), fs, sr, dark);
                        }
                    } else {
                        txt(rt, &day.to_string(), fs, sr, cream);
                    }
                }
            }
            true
        }

        _ => false,
    }
}

/// Bespoke System Stats artwork:
/// - `Aura`: 3 tall glowing vertical thermal capsules (CPU / RAM / BAT)!
/// - `Orbit`: 3 crisp circular radial ring gauges!
/// - `Terminal`: unix shell readout!
/// - `Pixel`: chunky RPG HP/MP/ST bars!
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_bespoke_stats(
    rt: &ID2D1RenderTarget,
    theme: WidgetTheme,
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
    stats: &SysStats,
    fonts: &WidgetFonts,
    hit_boxes: &mut Vec<WidgetHitBox>,
) -> bool {
    let bat_pct = if stats.has_battery { stats.battery_pct as f32 } else { 100.0 };
    match theme {
        // ── AURA: 3 Glowing Vertical Thermal Capsules side-by-side! ──
        WidgetTheme::Aura | WidgetTheme::Vapor => {
            let cw = 54.0 * scale;
            let ch = 152.0 * scale;
            let gap = 14.0 * scale;
            let bw = cw * 3.0 + gap * 2.0;
            let bh = ch + 22.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "Thermal Meters", x, y, w: bw, h: bh });
            let cols = [
                ("CPU", stats.cpu_percent, (0.56, 0.36, 1.0), (1.0, 0.44, 0.24)),
                ("RAM", stats.ram_percent, (0.34, 0.22, 0.86), (1.0, 0.82, 0.26)),
                ("PWR", bat_pct, (0.24, 0.26, 0.72), (0.38, 0.92, 0.98)),
            ];
            for (i, (lbl, val, base, hot)) in cols.iter().enumerate() {
                let cx = x + i as f32 * (cw + gap);
                let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx, top: y, right: cx + cw, bottom: y + ch }, radiusX: cw * 0.5, radiusY: cw * 0.5 };
                if let Some(ref bg) = br(rt, base.0 * 0.42, base.1 * 0.42, base.2 * 0.62, 0.88 * alpha) {
                    rt.FillRoundedRectangle(&rr, bg);
                }
                let fill_h = (ch * (val / 100.0).clamp(0.14, 1.0)).max(24.0 * scale);
                let fr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx + 4.0 * scale, top: y + ch - fill_h, right: cx + cw - 4.0 * scale, bottom: y + ch - 4.0 * scale }, radiusX: (cw - 8.0 * scale) * 0.5, radiusY: (cw - 8.0 * scale) * 0.5 };
                if let Some(ref glow) = br(rt, hot.0, hot.1, hot.2, 0.88 * alpha) {
                    rt.FillRoundedRectangle(&fr, glow);
                }
                if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.34 * alpha) {
                    rt.DrawRoundedRectangle(&rr, rim, 1.2 * scale, None);
                }
                if let (Some(ref fs), Some(ref wb), Some(ref dim)) = (&fonts.stats, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.88, 0.90, 0.98, 0.80 * alpha)) {
                    let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, &format!("{:.0}", val), fs, D2D_RECT_F { left: cx, top: y + 12.0 * scale, right: cx + cw, bottom: y + 34.0 * scale }, wb);
                    txt(rt, lbl, fs, D2D_RECT_F { left: cx, top: y + ch + 3.0 * scale, right: cx + cw, bottom: y + bh }, dim);
                }
            }
            true
        }

        // ── ORBIT: 3 Segmented Circular Radial Ring Gauges! ──
        WidgetTheme::Orbit | WidgetTheme::Neon => {
            let d = 96.0 * scale;
            let gap = 14.0 * scale;
            let bw = d * 3.0 + gap * 2.0;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "Ring Gauges", x, y, w: bw, h: d });
            let specs = [
                ("CPU", stats.cpu_percent, (0.28, 0.84, 1.0)),
                ("RAM", stats.ram_percent, (0.64, 0.44, 1.0)),
                ("PWR", bat_pct, (0.28, 0.96, 0.66)),
            ];
            for (i, (lbl, val, rgb)) in specs.iter().enumerate() {
                let cx = x + i as f32 * (d + gap) + d * 0.5;
                let cy = y + d * 0.5;
                let r = d * 0.42;
                if let Some(ref bg) = br(rt, 0.04, 0.07, 0.12, 0.78 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r + 5.0 * scale, radiusY: r + 5.0 * scale }, bg);
                }
                let segs = 24usize;
                let lit = ((val / 100.0) * segs as f32).round() as usize;
                let on_b = br(rt, rgb.0, rgb.1, rgb.2, alpha);
                let off_b = br(rt, 1.0, 1.0, 1.0, 0.16 * alpha);
                for s_i in 0..segs {
                    let a = (s_i as f32 / segs as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let p1 = D2D_POINT_2F { x: cx + a.cos() * (r - 6.0 * scale), y: cy + a.sin() * (r - 6.0 * scale) };
                    let p2 = D2D_POINT_2F { x: cx + a.cos() * r, y: cy + a.sin() * r };
                    if let Some(ref b) = if s_i < lit { &on_b } else { &off_b } {
                        rt.DrawLine(p1, p2, b, 3.0 * scale, None);
                    }
                }
                if let (Some(ref fs), Some(ref wb), Some(ref db)) = (&fonts.stats, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.72, 0.84, 0.96, 0.82 * alpha)) {
                    let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, &format!("{:.0}%", val), fs, D2D_RECT_F { left: cx - 32.0 * scale, top: cy - 16.0 * scale, right: cx + 32.0 * scale, bottom: cy + 4.0 * scale }, wb);
                    txt(rt, lbl, fs, D2D_RECT_F { left: cx - 32.0 * scale, top: cy + 4.0 * scale, right: cx + 32.0 * scale, bottom: cy + 22.0 * scale }, db);
                }
            }
            true
        }

        // ── PIXEL: RPG HP / MP / ST Chunky Segmented Bars! ──
        WidgetTheme::Pixel => {
            let bw = 248.0 * scale;
            let bh = 104.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "RPG Bars", x, y, w: bw, h: bh });
            if let Some(ref bg) = br(rt, 0.14, 0.12, 0.18, 0.92 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bg);
            }
            if let Some(ref gold) = br(rt, 0.88, 0.68, 0.24, alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x + 2.0 * scale, top: y + 2.0 * scale, right: x + bw - 2.0 * scale, bottom: y + bh - 2.0 * scale }, gold, 2.5 * scale, None);
            }
            let rows = [
                ("CPU", stats.cpu_percent, (0.94, 0.26, 0.28)),
                ("RAM", stats.ram_percent, (0.24, 0.62, 1.0)),
                ("PWR", bat_pct, (0.28, 0.88, 0.42)),
            ];
            for (i, (lbl, val, rgb)) in rows.iter().enumerate() {
                let ry = y + (16.0 + i as f32 * 28.0) * scale;
                if let (Some(ref fs), Some(ref cream)) = (&fonts.stats, br(rt, 0.98, 0.94, 0.80, alpha)) {
                    let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    txt(rt, lbl, fs, D2D_RECT_F { left: x + 12.0 * scale, top: ry - 2.0 * scale, right: x + 56.0 * scale, bottom: ry + 18.0 * scale }, cream);
                }
                let bx = x + 60.0 * scale;
                let slots = 12usize;
                let lit = ((val / 100.0) * slots as f32).ceil() as usize;
                let on_b = br(rt, rgb.0, rgb.1, rgb.2, alpha);
                let off_b = br(rt, 0.24, 0.22, 0.30, 0.9 * alpha);
                for k in 0..slots {
                    let sx = bx + k as f32 * 14.0 * scale;
                    if let Some(ref b) = if k < lit { &on_b } else { &off_b } {
                        rt.FillRectangle(&D2D_RECT_F { left: sx, top: ry + 1.0 * scale, right: sx + 10.0 * scale, bottom: ry + 15.0 * scale }, b);
                    }
                }
            }
            true
        }

        _ => false,
    }
}

/// Bespoke Weather artwork:
/// - `Aura`: Circular glowing frosted sky sphere!
/// - `Paper`: Polaroid picture frame with painted sky + sun/moon + hills illustration!
/// - `Blueprint`: Parabolic sun-arc trajectory diagram!
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_bespoke_weather(
    rt: &ID2D1RenderTarget,
    theme: WidgetTheme,
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
    st: &SYSTEMTIME,
    weather: &WeatherInfo,
    city_fallback: &str,
    fonts: &WidgetFonts,
    hit_boxes: &mut Vec<WidgetHitBox>,
) -> bool {
    let temp = if weather.ok { format!("{:.0}°", weather.temp_c) } else { "22°".to_string() };
    let cond = if weather.ok { weather.condition.as_str() } else { "Fetching…" };
    let city = if weather.ok { weather.city.as_str() } else { city_fallback };

    match theme {
        // ── AURA: Circular Glowing Sky Sphere! ──
        WidgetTheme::Aura | WidgetTheme::Orbit => {
            let d = 148.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Weather Orb", x, y, w: d, h: d });
            let cx = x + d * 0.5;
            let cy = y + d * 0.5;
            let r = d * 0.48;
            if let Some(ref bg) = br(rt, 0.14, 0.36, 0.72, 0.88 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r }, bg);
            }
            if let Some(ref sun_g) = br(rt, 0.96, 0.82, 0.42, 0.24 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx + r * 0.22, y: cy - r * 0.22 }, radiusX: r * 0.56, radiusY: r * 0.56 }, sun_g);
            }
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.38 * alpha) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r }, rim, 1.4 * scale, None);
            }
            if let (Some(ref fc), Some(ref fs), Some(ref wb), Some(ref db)) = (&fonts.clock, &fonts.stats, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.90, 0.95, 1.0, 0.85 * alpha)) {
                let _ = fc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &temp, fc, D2D_RECT_F { left: x, top: y + 18.0 * scale, right: x + d, bottom: y + 88.0 * scale }, wb);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, cond, fs, D2D_RECT_F { left: x + 8.0 * scale, top: y + 88.0 * scale, right: x + d - 8.0 * scale, bottom: y + 110.0 * scale }, wb);
                txt(rt, city, fs, D2D_RECT_F { left: x + 8.0 * scale, top: y + 108.0 * scale, right: x + d - 8.0 * scale, bottom: y + 132.0 * scale }, db);
            }
            true
        }

        // ── PAPER: Polaroid Picture Frame with Sky + Sun + Hills! ──
        WidgetTheme::Paper | WidgetTheme::Poster | WidgetTheme::Brutalist => {
            let bw = 186.0 * scale;
            let bh = 166.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Polaroid Weather", x, y, w: bw, h: bh });
            if let Some(ref sh) = br(rt, 0.0, 0.0, 0.0, 0.28 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 4.0 * scale, top: y + 5.0 * scale, right: x + bw + 4.0 * scale, bottom: y + bh + 5.0 * scale }, radiusX: 10.0 * scale, radiusY: 10.0 * scale }, sh);
            }
            if let Some(ref frame) = br(rt, 0.98, 0.97, 0.94, 0.98 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 10.0 * scale, radiusY: 10.0 * scale }, frame);
            }
            // Inner painted sky window
            let px = x + 10.0 * scale;
            let py = y + 10.0 * scale;
            let pw = bw - 20.0 * scale;
            let ph = bh - 52.0 * scale;
            let night = st.wHour < 6 || st.wHour >= 19;
            if let Some(ref sky) = br(rt, if night { 0.14 } else { 0.62 }, if night { 0.19 } else { 0.78 }, if night { 0.34 } else { 0.92 }, alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: px, top: py, right: px + pw, bottom: py + ph }, sky);
            }
            if let Some(ref orb) = br(rt, 1.0, if night { 0.95 } else { 0.84 }, if night { 0.82 } else { 0.36 }, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.28, y: py + ph * 0.34 }, radiusX: 18.0 * scale, radiusY: 18.0 * scale }, orb);
            }
            // Horizon snow hills + illustrated winter branching tree
            if let Some(ref hill) = br(rt, if night { 0.22 } else { 0.92 }, if night { 0.26 } else { 0.94 }, if night { 0.38 } else { 0.96 }, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.24, y: py + ph + 10.0 * scale }, radiusX: pw * 0.56, radiusY: ph * 0.38 }, hill);
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.78, y: py + ph + 14.0 * scale }, radiusX: pw * 0.52, radiusY: ph * 0.34 }, hill);
            }
            if let Some(ref bark) = br(rt, 0.38, 0.27, 0.20, 0.94 * alpha) {
                let tx = px + pw * 0.26;
                let base_y = py + ph - 6.0 * scale;
                rt.DrawLine(D2D_POINT_2F { x: tx, y: base_y }, D2D_POINT_2F { x: tx + 1.5 * scale, y: base_y - 52.0 * scale }, bark, 5.2 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x: tx, y: base_y - 26.0 * scale }, D2D_POINT_2F { x: tx - 14.0 * scale, y: base_y - 44.0 * scale }, bark, 2.8 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x: tx + 1.0 * scale, y: base_y - 34.0 * scale }, D2D_POINT_2F { x: tx + 16.0 * scale, y: base_y - 50.0 * scale }, bark, 2.8 * scale, None);
                if let Some(ref snow) = br(rt, 1.0, 1.0, 1.0, 0.92 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx - 14.0 * scale, y: base_y - 46.0 * scale }, radiusX: 6.0 * scale, radiusY: 3.0 * scale }, snow);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + 16.0 * scale, y: base_y - 52.0 * scale }, radiusX: 7.0 * scale, radiusY: 3.5 * scale }, snow);
                }
            }
            if let (Some(ref fd), Some(ref fs), Some(ref ink), Some(ref dim)) =
                (&fonts.date, &fonts.stats, br(rt, 0.12, 0.14, 0.18, alpha), br(rt, 0.38, 0.40, 0.44, alpha))
            {
                let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &temp, fd, D2D_RECT_F { left: px, top: py + ph + 6.0 * scale, right: px + 60.0 * scale, bottom: y + bh - 6.0 * scale }, ink);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, &format!("{cond} · {city}"), fs, D2D_RECT_F { left: px + 46.0 * scale, top: py + ph + 10.0 * scale, right: px + pw, bottom: y + bh - 8.0 * scale }, dim);
            }
            true
        }

        // ── BLUEPRINT: Parabolic Sun-Arc Trajectory Diagram! ──
        WidgetTheme::Blueprint => {
            let bw = 248.0 * scale;
            let bh = 152.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Sun Arc Diagram", x, y, w: bw, h: bh });
            if let Some(ref bg) = br(rt, 0.06, 0.22, 0.44, 0.92 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bg);
            }
            if let Some(ref bdr) = br(rt, 0.62, 0.84, 1.0, 0.72 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bdr, 1.4 * scale, None);
            }
            // Horizon line & parabolic sun arc dots
            let hy = y + 96.0 * scale;
            if let Some(ref line) = br(rt, 0.62, 0.84, 1.0, 0.56 * alpha) {
                rt.DrawLine(D2D_POINT_2F { x: x + 14.0 * scale, y: hy }, D2D_POINT_2F { x: x + bw - 14.0 * scale, y: hy }, line, 1.2 * scale, None);
            }
            let cx = x + bw * 0.5;
            let rx = bw * 0.36;
            let ry = 64.0 * scale;
            if let Some(ref dot) = br(rt, 0.72, 0.90, 1.0, 0.65 * alpha) {
                for i in 0..=18 {
                    let t = std::f32::consts::PI * (i as f32 / 18.0);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx - t.cos() * rx, y: hy - t.sin() * ry }, radiusX: 1.5 * scale, radiusY: 1.5 * scale }, dot);
                }
            }
            let day_frac = ((st.wHour as f32 + st.wMinute as f32 / 60.0) - 6.0) / 12.0;
            let t_sun = day_frac.clamp(0.0, 1.0) * std::f32::consts::PI;
            let sx = cx - t_sun.cos() * rx;
            let sy = hy - t_sun.sin() * ry;
            if let Some(ref sun) = br(rt, 1.0, 0.84, 0.22, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sx, y: sy }, radiusX: 7.0 * scale, radiusY: 7.0 * scale }, sun);
            }
            if let (Some(ref fd), Some(ref fs), Some(ref wb), Some(ref dim)) =
                (&fonts.date, &fonts.stats, br(rt, 0.96, 0.98, 1.0, alpha), br(rt, 0.66, 0.84, 1.0, 0.86 * alpha))
            {
                let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &temp, fd, D2D_RECT_F { left: x + 16.0 * scale, top: y + 104.0 * scale, right: x + 90.0 * scale, bottom: y + bh - 8.0 * scale }, wb);
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, &format!("{cond}  ·  {city}"), fs, D2D_RECT_F { left: x + 76.0 * scale, top: y + 112.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 10.0 * scale }, dim);
            }
            true
        }

        _ => false,
    }
}

/// Bespoke Now Playing artwork:
/// - `Tube`: Dual-spool retro Cassette Tape Deck!
/// - `Blueprint`: Technical 20-bar Equalizer Analyzer!
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_bespoke_now_playing(
    rt: &ID2D1RenderTarget,
    theme: WidgetTheme,
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
    st: &SYSTEMTIME,
    audio: &AudioSnapshot,
    np: &NowPlaying,
    fonts: &WidgetFonts,
    hit_boxes: &mut Vec<WidgetHitBox>,
) -> bool {
    let title = if np.title.is_empty() { "No track".to_string() } else { trunc_str(&np.title, 24) };
    let artist = if np.artist.is_empty() { if np.playing { "Playing".to_string() } else { "Paused".to_string() } } else { trunc_str(&np.artist, 28) };

    match theme {
        // ── TUBE: Retro Dual-Spool Cassette Tape Deck! ──
        WidgetTheme::Tube | WidgetTheme::Lcd => {
            let bw = 290.0 * scale;
            let bh = 128.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "Cassette Deck", x, y, w: bw, h: bh });
            if let Some(ref shell) = br(rt, 0.16, 0.12, 0.10, 0.94 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 10.0 * scale, radiusY: 10.0 * scale }, shell);
            }
            if let Some(ref lbl) = br(rt, 0.94, 0.86, 0.72, 0.92 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 16.0 * scale, top: y + 14.0 * scale, right: x + bw - 16.0 * scale, bottom: y + 54.0 * scale }, radiusX: 5.0 * scale, radiusY: 5.0 * scale }, lbl);
            }
            if let Some(ref win) = br(rt, 0.08, 0.06, 0.05, 0.94 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 46.0 * scale, top: y + 64.0 * scale, right: x + bw - 46.0 * scale, bottom: y + 108.0 * scale }, radiusX: 6.0 * scale, radiusY: 6.0 * scale }, win);
            }
            let spin = if np.playing { (st.wSecond as f32 + st.wMilliseconds as f32 / 1000.0) * 2.2 } else { 0.0 };
            for sx_off in [86.0, 204.0] {
                let cx = x + sx_off * scale;
                let cy = y + 86.0 * scale;
                if let Some(ref rim) = br(rt, 0.92, 0.56, 0.18, alpha) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 15.0 * scale, radiusY: 15.0 * scale }, rim, 2.2 * scale, None);
                    for s in 0..3 {
                        let a = spin + s as f32 * std::f32::consts::TAU / 3.0;
                        rt.DrawLine(D2D_POINT_2F { x: cx, y: cy }, D2D_POINT_2F { x: cx + a.cos() * 14.0 * scale, y: cy + a.sin() * 14.0 * scale }, rim, 1.8 * scale, None);
                    }
                }
            }
            if let (Some(ref fs), Some(ref ink)) = (&fonts.stats, br(rt, 0.16, 0.12, 0.08, alpha)) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &title, fs, D2D_RECT_F { left: x + 22.0 * scale, top: y + 16.0 * scale, right: x + bw - 22.0 * scale, bottom: y + 36.0 * scale }, ink);
                txt(rt, &artist, fs, D2D_RECT_F { left: x + 22.0 * scale, top: y + 35.0 * scale, right: x + bw - 22.0 * scale, bottom: y + 52.0 * scale }, ink);
            }
            true
        }

        // ── BLUEPRINT: 20-Bar Technical Equalizer Analyzer! ──
        WidgetTheme::Blueprint => {
            let bw = 304.0 * scale;
            let bh = 126.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "EQ Analyzer", x, y, w: bw, h: bh });
            if let Some(ref bg) = br(rt, 0.06, 0.22, 0.44, 0.92 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bg);
            }
            if let Some(ref bdr) = br(rt, 0.62, 0.84, 1.0, 0.72 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bdr, 1.4 * scale, None);
            }
            let bars = 20usize;
            let slot = (bw - 28.0 * scale) / bars as f32;
            let base_y = y + 84.0 * scale;
            let bar_b = br(rt, 0.66, 0.86, 1.0, 0.84 * alpha);
            for i in 0..bars {
                let live_v = audio.bands.get(i % audio.bands.len().max(1)).copied().unwrap_or(0.2);
                let idle_v = 0.20 + 0.14 * ((i as f32 * 0.7).sin().abs());
                let v = if audio.level > 0.005 { live_v.max(0.12) } else { idle_v };
                let bh_i = v * 62.0 * scale;
                if let Some(ref b) = &bar_b {
                    rt.FillRectangle(&D2D_RECT_F { left: x + 14.0 * scale + i as f32 * slot + 2.0, top: base_y - bh_i, right: x + 14.0 * scale + (i + 1) as f32 * slot - 2.0, bottom: base_y }, b);
                }
            }
            if let (Some(ref fs), Some(ref wb), Some(ref dim)) = (&fonts.stats, br(rt, 0.96, 0.98, 1.0, alpha), br(rt, 0.68, 0.86, 1.0, 0.86 * alpha)) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &title, fs, D2D_RECT_F { left: x + 14.0 * scale, top: y + 88.0 * scale, right: x + bw - 14.0 * scale, bottom: y + 106.0 * scale }, wb);
                txt(rt, &artist, fs, D2D_RECT_F { left: x + 14.0 * scale, top: y + 104.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 4.0 * scale }, dim);
            }
            true
        }

        // ── FROST / OBSIDIAN / AURA / RUSTFORGE: Glossy Turntable Vinyl Record Card! ──
        WidgetTheme::Frost | WidgetTheme::Obsidian | WidgetTheme::Aura | WidgetTheme::Vapor | WidgetTheme::RustForge => {
            let bw = 208.0 * scale;
            let bh = 208.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "Vinyl Player", x, y, w: bw, h: bh });
            if let Some(ref sh) = br(rt, 0.0, 0.0, 0.0, 0.42 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 6.0 * scale, top: y + 10.0 * scale, right: x + bw + 6.0 * scale, bottom: y + bh + 10.0 * scale }, radiusX: 22.0 * scale, radiusY: 22.0 * scale }, sh);
            }
            if let Some(ref housing) = br(rt, 0.06, 0.09, 0.16, 0.94 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 20.0 * scale, radiusY: 20.0 * scale }, housing);
            }
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.16 * alpha) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 20.0 * scale, radiusY: 20.0 * scale }, rim, 1.2 * scale, None);
            }
            let cx = x + bw * 0.5;
            let cy = y + bh * 0.46;
            let vr = bw * 0.36;
            if let Some(ref disc) = br(rt, 0.02, 0.02, 0.03, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr, radiusY: vr }, disc);
            }
            if let Some(ref gr) = br(rt, 1.0, 1.0, 1.0, 0.09 * alpha) {
                for g_i in 1..=6 {
                    let rg = vr * (0.42 + g_i as f32 * 0.09);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rg, radiusY: rg }, gr, 1.0 * scale, None);
                }
            }
            let spin = if np.playing { (st.wSecond as f32 + st.wMilliseconds as f32 / 1000.0) * 1.9 } else { 0.4 };
            if let Some(ref glint) = br(rt, 1.0, 1.0, 1.0, 0.18 * alpha) {
                rt.DrawLine(D2D_POINT_2F { x: cx + spin.cos() * vr * 0.36, y: cy + spin.sin() * vr * 0.36 }, D2D_POINT_2F { x: cx + spin.cos() * vr * 0.94, y: cy + spin.sin() * vr * 0.94 }, glint, 2.2 * scale, None);
            }
            if let Some(ref lbl) = br(rt, 0.78, 0.54, 0.34, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.31, radiusY: vr * 0.31 }, lbl);
            }
            if let Some(ref hole) = br(rt, 0.05, 0.06, 0.09, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.06, radiusY: vr * 0.06 }, hole);
            }
            if let (Some(ref fs), Some(ref wb)) = (&fonts.stats, br(rt, 0.96, 0.96, 0.98, 0.92 * alpha)) {
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &title, fs, D2D_RECT_F { left: x + 12.0 * scale, top: y + bh - 34.0 * scale, right: x + bw - 12.0 * scale, bottom: y + bh - 10.0 * scale }, wb);
            }
            true
        }

        _ => false,
    }
}
