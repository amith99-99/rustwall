//! Bespoke Direct2D widget artwork & silhouettes for RustWall v2.8.0.
//! 100% original MIT code — real multi-stop gradients, soft layered drop shadows,
//! curated DirectWrite font families (Segoe UI Variable, Bahnschrift, Georgia, Cascadia Mono),
//! and distinct hardware/stationery silhouettes on the live Windows desktop!

use crate::config::{AppConfig, WidgetTheme};
use crate::discover::WeatherInfo;
use crate::engine::audio::AudioSnapshot;
use crate::engine::d3d_renderer::{WidgetFonts, WidgetHitBox};
use crate::engine::media_info::NowPlaying;
use crate::engine::sysmon::SysStats;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1LinearGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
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

unsafe fn lin_grad(
    rt: &ID2D1RenderTarget,
    p0: D2D_POINT_2F,
    p1: D2D_POINT_2F,
    stops: &[(f32, D2D1_COLOR_F)],
) -> Option<ID2D1LinearGradientBrush> {
    let gs: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|(pos, col)| D2D1_GRADIENT_STOP { position: *pos, color: *col })
        .collect();
    let coll = rt
        .CreateGradientStopCollection(&gs, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: p0,
        endPoint: p1,
    };
    rt.CreateLinearGradientBrush(&props, None, &coll).ok()
}

/// Soft 3-pass ambient elevation shadow behind any rounded card
unsafe fn soft_shadow_rr(
    rt: &ID2D1RenderTarget,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
    scale: f32,
    alpha: f32,
) {
    for (spread, dy, a) in [(10.0, 12.0, 0.14), (5.0, 6.0, 0.18), (2.0, 3.0, 0.16)] {
        if let Some(ref sb) = br(rt, 0.0, 0.0, 0.0, a * alpha) {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: left - spread * scale,
                        top: top + dy * scale - spread * 0.4 * scale,
                        right: right + spread * scale,
                        bottom: bottom + dy * scale + spread * 0.5 * scale,
                    },
                    radiusX: radius + spread * scale * 0.6,
                    radiusY: radius + spread * scale * 0.6,
                },
                sb,
            );
        }
    }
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
    let days = ["Sun","Mon","Tue","Wed","Thu","Fri","Sat"];
    let full_days = ["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
    let d_sub = format!(
        "{}, {} {}",
        days.get(st.wDayOfWeek as usize).copied().unwrap_or(""),
        st.wDay,
        months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("")
    );
    let full_day = full_days.get(st.wDayOfWeek as usize).copied().unwrap_or("");

    match theme {
        // ── AURA / VAPOR: Luminous Multi-Stop Gradient Arch Clock ──
        WidgetTheme::Aura | WidgetTheme::Vapor => {
            let bw = 186.0 * scale;
            let bh = 248.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Arch Clock", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y + 6.0 * scale, x + bw, y + bh, 22.0 * scale, scale, alpha);
            let stops = if theme == WidgetTheme::Aura {
                [
                    (0.0, c(0.32, 0.56, 1.0, 0.94 * alpha)),
                    (0.52, c(0.24, 0.34, 0.88, 0.92 * alpha)),
                    (1.0, c(0.96, 0.38, 0.62, 0.92 * alpha)),
                ]
            } else {
                [
                    (0.0, c(0.68, 0.44, 0.94, 0.92 * alpha)),
                    (0.55, c(0.28, 0.16, 0.52, 0.92 * alpha)),
                    (1.0, c(0.22, 0.86, 0.80, 0.90 * alpha)),
                ]
            };
            let grad = lin_grad(rt, D2D_POINT_2F { x, y }, D2D_POINT_2F { x: x + bw, y: y + bh }, &stops);
            let top_dome = D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.5, y: y + bw * 0.5 }, radiusX: bw * 0.5, radiusY: bw * 0.5 };
            let bot_rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y + bw * 0.48, right: x + bw, bottom: y + bh }, radiusX: 20.0 * scale, radiusY: 20.0 * scale };
            if let Some(ref g) = grad {
                rt.FillEllipse(&top_dome, g);
                rt.FillRoundedRectangle(&bot_rect, g);
            }
            // Soft luminous highlight orb inside dome
            if let Some(ref orb) = br(rt, 0.98, 0.98, 1.0, 0.18 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + bw * 0.64, y: y + bh * 0.28 }, radiusX: bw * 0.32, radiusY: bw * 0.32 }, orb);
            }
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.42 * alpha) {
                rt.DrawEllipse(&top_dome, rim, 1.2 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x, y: y + bw * 0.5 }, D2D_POINT_2F { x, y: y + bh - 18.0 * scale }, rim, 1.2 * scale, None);
                rt.DrawLine(D2D_POINT_2F { x: x + bw, y: y + bw * 0.5 }, D2D_POINT_2F { x: x + bw, y: y + bh - 18.0 * scale }, rim, 1.2 * scale, None);
            }
            if let (Some(ref fa), Some(ref fb), Some(ref wb), Some(ref db)) =
                (&fonts.arch, &fonts.body, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.95, 0.96, 1.0, 0.86 * alpha))
            {
                let _ = fa.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fa.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                txt(rt, &time_str, fa, D2D_RECT_F { left: x + 4.0 * scale, top: y + bh * 0.58, right: x + bw - 4.0 * scale, bottom: y + bh * 0.82 }, wb);
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &d_sub, fb, D2D_RECT_F { left: x + 8.0 * scale, top: y + bh * 0.81, right: x + bw - 8.0 * scale, bottom: y + bh - 10.0 * scale }, db);
            }
            true
        }

        // ── BLUEPRINT: Clean 24-Hour Drafting Scale Ruler (zero overlap with needle!) ──
        WidgetTheme::Blueprint => {
            let bw = 424.0 * scale;
            let bh = 96.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Ruler Clock", x, y, w: bw, h: bh });
            let ruler_h = 58.0 * scale;
            soft_shadow_rr(rt, x, y, x + bw, y + ruler_h, 5.0 * scale, scale, alpha);
            if let Some(ref bg) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x, y: y + ruler_h },
                &[(0.0, c(0.98, 0.96, 0.91, 0.98 * alpha)), (1.0, c(0.93, 0.90, 0.82, 0.98 * alpha))],
            ) {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + ruler_h }, radiusX: 5.0 * scale, radiusY: 5.0 * scale },
                    bg,
                );
            }
            if let Some(ref bdr) = br(rt, 0.18, 0.22, 0.28, 0.92 * alpha) {
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + ruler_h }, radiusX: 5.0 * scale, radiusY: 5.0 * scale },
                    bdr, 1.5 * scale, None,
                );
            }
            let pad_x = 20.0 * scale;
            let span = bw - pad_x * 2.0;
            if let (Some(ref ink), Some(ref dim), Some(ref fm)) = (br(rt, 0.12, 0.15, 0.20, 0.95 * alpha), br(rt, 0.34, 0.36, 0.40, 0.78 * alpha), &fonts.micro) {
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                for h_i in 0..=24 {
                    let tx = x + pad_x + (h_i as f32 / 24.0) * span;
                    let major = h_i % 2 == 0;
                    let th = if major { 11.0 * scale } else { 6.0 * scale };
                    rt.DrawLine(D2D_POINT_2F { x: tx, y }, D2D_POINT_2F { x: tx, y: y + th }, ink, (if major { 1.3 } else { 0.8 }) * scale, None);
                    if h_i % 4 == 0 {
                        txt(rt, &format!("{h_i}"), fm, D2D_RECT_F { left: tx - 14.0 * scale, top: y + 13.0 * scale, right: tx + 14.0 * scale, bottom: y + 29.0 * scale }, ink);
                    }
                }
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!("{full_day}, {} {}", st.wDay, months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("")), fm, D2D_RECT_F { left: x + pad_x, top: y + 36.0 * scale, right: x + bw - 100.0 * scale, bottom: y + ruler_h - 4.0 * scale }, dim);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, "1 : 86 400", fm, D2D_RECT_F { left: x + bw - 100.0 * scale, top: y + 36.0 * scale, right: x + bw - pad_x, bottom: y + ruler_h - 4.0 * scale }, dim);
            }
            let frac = (st.wHour as f32 + st.wMinute as f32 / 60.0) / 24.0;
            let cx = x + pad_x + frac.clamp(0.0, 1.0) * span;
            if let (Some(ref red), Some(ref wb), Some(ref fm)) = (br(rt, 0.90, 0.18, 0.14, alpha), br(rt, 1.0, 1.0, 1.0, alpha), &fonts.micro) {
                rt.DrawLine(D2D_POINT_2F { x: cx, y: y - 4.0 * scale }, D2D_POINT_2F { x: cx, y: y + ruler_h + 6.0 * scale }, red, 2.2 * scale, None);
                let pw = 56.0 * scale;
                let px = (cx - pw * 0.5).clamp(x, x + bw - pw);
                let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: px, top: y + ruler_h + 6.0 * scale, right: px + pw, bottom: y + bh - 6.0 * scale }, radiusX: 5.0 * scale, radiusY: 5.0 * scale };
                rt.FillRoundedRectangle(&rr, red);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fm.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                txt(rt, &time_str, fm, rr.rect, wb);
            }
            true
        }

        // ── TUBE: 4 Individual Dark Glass Nixie Tubes with copper plinth & glow ──
        WidgetTheme::Tube => {
            let tw = 62.0 * scale;
            let th = 122.0 * scale;
            let gap = 12.0 * scale;
            let bw = tw * 4.0 + gap * 3.0 + 20.0 * scale;
            let bh = th + 24.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Nixie Tubes", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y + th - 6.0 * scale, x + bw, y + bh, 8.0 * scale, scale, alpha);
            if let Some(ref base) = lin_grad(
                rt,
                D2D_POINT_2F { x, y: y + th - 6.0 * scale },
                D2D_POINT_2F { x, y: y + bh },
                &[(0.0, c(0.24, 0.15, 0.09, 0.98 * alpha)), (1.0, c(0.10, 0.06, 0.04, 0.98 * alpha))],
            ) {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y + th - 6.0 * scale, right: x + bw, bottom: y + bh }, radiusX: 8.0 * scale, radiusY: 8.0 * scale },
                    base,
                );
            }
            let digits: Vec<char> = format!("{hh}{mm}").chars().collect();
            for (i, ch) in digits.iter().enumerate() {
                let extra = if i >= 2 { 20.0 * scale } else { 0.0 };
                let tx = x + i as f32 * (tw + gap) + extra;
                let r_top = tw * 0.5;
                if let Some(ref glass) = br(rt, 0.06, 0.03, 0.02, 0.90 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + r_top }, radiusX: r_top, radiusY: r_top }, glass);
                    rt.FillRectangle(&D2D_RECT_F { left: tx, top: y + r_top, right: tx + tw, bottom: y + th }, glass);
                }
                // Warm amber filament bloom
                if let Some(ref g1) = br(rt, 1.0, 0.42, 0.08, 0.24 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + th * 0.54 }, radiusX: r_top * 0.78, radiusY: r_top * 1.1 }, g1);
                }
                // Specular glass highlight streak on left edge
                if let Some(ref hi) = br(rt, 1.0, 0.94, 0.86, 0.16 * alpha) {
                    rt.DrawLine(D2D_POINT_2F { x: tx + 9.0 * scale, y: y + r_top }, D2D_POINT_2F { x: tx + 9.0 * scale, y: y + th - 16.0 * scale }, hi, 3.0 * scale, None);
                }
                if let Some(ref rim) = br(rt, 1.0, 0.68, 0.36, 0.44 * alpha) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r_top, y: y + r_top }, radiusX: r_top, radiusY: r_top }, rim, 1.1 * scale, None);
                    rt.DrawLine(D2D_POINT_2F { x: tx, y: y + r_top }, D2D_POINT_2F { x: tx, y: y + th }, rim, 1.1 * scale, None);
                    rt.DrawLine(D2D_POINT_2F { x: tx + tw, y: y + r_top }, D2D_POINT_2F { x: tx + tw, y: y + th }, rim, 1.1 * scale, None);
                }
                // Brass socket collar
                if let Some(ref col) = br(rt, 0.56, 0.32, 0.14, 0.96 * alpha) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tx + 4.0 * scale, top: y + th - 14.0 * scale, right: tx + tw - 4.0 * scale, bottom: y + th + 2.0 * scale }, radiusX: 3.0 * scale, radiusY: 3.0 * scale },
                        col,
                    );
                }
                if let (Some(ref fd), Some(ref nf), Some(ref ng)) =
                    (&fonts.din_lg, br(rt, 1.0, 0.72, 0.24, alpha), br(rt, 1.0, 0.34, 0.04, 0.40 * alpha))
                {
                    let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = fd.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let dr = D2D_RECT_F { left: tx, top: y + 18.0 * scale, right: tx + tw, bottom: y + th - 16.0 * scale };
                    let s = ch.to_string();
                    for (ox, oy) in [(-2.2, 0.0), (2.2, 0.0), (0.0, -2.2), (0.0, 2.2)] {
                        txt(rt, &s, fd, D2D_RECT_F { left: dr.left + ox * scale, top: dr.top + oy * scale, right: dr.right + ox * scale, bottom: dr.bottom + oy * scale }, ng);
                    }
                    txt(rt, &s, fd, dr, nf);
                }
            }
            let colon_on = (st.wMilliseconds / 500) == 0;
            if let Some(ref dot) = br(rt, 1.0, 0.60, 0.16, if colon_on { alpha } else { 0.22 * alpha }) {
                let cx = x + (tw + gap) * 2.0 + 4.0 * scale;
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: y + th * 0.40 }, radiusX: 4.2 * scale, radiusY: 4.2 * scale }, dot);
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: y + th * 0.62 }, radiusX: 4.2 * scale, radiusY: 4.2 * scale }, dot);
            }
            true
        }

        // ── LCD: Authentic Casio Chrono Watch Bezel ──
        WidgetTheme::Lcd => {
            let bw = 266.0 * scale;
            let bh = 122.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "LCD Watch", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 16.0 * scale, scale, alpha);
            if let Some(ref bezel) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x, y: y + bh },
                &[(0.0, c(0.22, 0.24, 0.26, 0.98 * alpha)), (1.0, c(0.11, 0.12, 0.14, 0.98 * alpha))],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 16.0 * scale, radiusY: 16.0 * scale }, bezel);
            }
            if let Some(ref lcd) = lin_grad(
                rt,
                D2D_POINT_2F { x: x + 14.0 * scale, y: y + 24.0 * scale },
                D2D_POINT_2F { x: x + 14.0 * scale, y: y + bh - 14.0 * scale },
                &[(0.0, c(0.68, 0.76, 0.60, 0.98 * alpha)), (1.0, c(0.58, 0.66, 0.50, 0.98 * alpha))],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 14.0 * scale, top: y + 24.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 14.0 * scale }, radiusX: 6.0 * scale, radiusY: 6.0 * scale }, lcd);
            }
            if let (Some(ref fml), Some(ref fm), Some(ref ink), Some(ref ghost), Some(ref lbl)) = (
                &fonts.mono_lg,
                &fonts.micro,
                br(rt, 0.08, 0.14, 0.07, 0.96 * alpha),
                br(rt, 0.12, 0.18, 0.10, 0.09 * alpha),
                br(rt, 0.86, 0.88, 0.90, 0.78 * alpha),
            ) {
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, "RUSTWALL CHRONO", fm, D2D_RECT_F { left: x + 18.0 * scale, top: y + 6.0 * scale, right: x + bw - 18.0 * scale, bottom: y + 22.0 * scale }, lbl);
                let _ = fml.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fml.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let tr = D2D_RECT_F { left: x + 18.0 * scale, top: y + 32.0 * scale, right: x + bw - 18.0 * scale, bottom: y + bh - 34.0 * scale };
                txt(rt, "88:88", fml, tr, ghost);
                txt(rt, &time_str, fml, tr, ink);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &d_sub.to_uppercase(), fm, D2D_RECT_F { left: x + 18.0 * scale, top: y + bh - 35.0 * scale, right: x + bw - 18.0 * scale, bottom: y + bh - 16.0 * scale }, ink);
            }
            true
        }

        // ── ORBIT: Celestial Roman-Numeral Elliptical Orbit Clock! ──
        WidgetTheme::Orbit => {
            let bw = 286.0 * scale;
            let bh = 172.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Celestial Orbit", x, y, w: bw, h: bh });
            let cx = x + bw * 0.5;
            let cy = y + bh * 0.5;
            let rx = bw * 0.41;
            let ry = bh * 0.34;
            if let (Some(ref line_b), Some(ref dim_b), Some(ref gold_b), Some(ref wb), Some(ref fs), Some(ref ft), Some(ref fb)) = (
                br(rt, 0.96, 0.92, 0.84, 0.46 * alpha),
                br(rt, 0.96, 0.92, 0.84, 0.78 * alpha),
                br(rt, 1.0, 0.80, 0.30, alpha),
                br(rt, 1.0, 0.99, 0.96, alpha),
                &fonts.serif_sm,
                &fonts.title,
                &fonts.body,
            ) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry }, line_b, 1.15 * scale, None);
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx * 0.90, radiusY: ry * 0.86 }, line_b, 0.75 * scale, None);
                let romans = ["XII","I","II","III","IV","V","VI","VII","VIII","IX","X","XI"];
                let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let tx = cx + a.cos() * rx * 1.15;
                    let ty = cy + a.sin() * ry * 1.22;
                    rt.DrawLine(
                        D2D_POINT_2F { x: cx + a.cos() * rx * 0.90, y: cy + a.sin() * ry * 0.86 },
                        D2D_POINT_2F { x: cx + a.cos() * rx, y: cy + a.sin() * ry },
                        line_b, 0.95 * scale, None,
                    );
                    if i % 3 == 0 || i % 2 == 0 {
                        txt(rt, romans[i], fs, D2D_RECT_F { left: tx - 18.0 * scale, top: ty - 9.0 * scale, right: tx + 18.0 * scale, bottom: ty + 9.0 * scale }, dim_b);
                    }
                }
                let frac = ((st.wHour as f32 + st.wMinute as f32 / 60.0) / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let mx = cx + frac.cos() * rx;
                let my = cy + frac.sin() * ry;
                if let Some(ref moon_bg) = br(rt, 0.06, 0.09, 0.16, alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: mx, y: my }, radiusX: 6.5 * scale, radiusY: 6.5 * scale }, moon_bg);
                }
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: mx, y: my }, radiusX: 6.5 * scale, radiusY: 6.5 * scale }, wb, 1.3 * scale, None);

                let sun_x = cx - 50.0 * scale;
                for r_i in 0..12 {
                    let ra = (r_i as f32 / 12.0) * std::f32::consts::TAU;
                    rt.DrawLine(
                        D2D_POINT_2F { x: sun_x + ra.cos() * 11.0 * scale, y: cy + ra.sin() * 11.0 * scale },
                        D2D_POINT_2F { x: sun_x + ra.cos() * 18.0 * scale, y: cy + ra.sin() * 18.0 * scale },
                        gold_b, 1.3 * scale, None,
                    );
                }
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sun_x, y: cy }, radiusX: 9.0 * scale, radiusY: 9.0 * scale }, gold_b);

                let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &d_sub, ft, D2D_RECT_F { left: cx - 22.0 * scale, top: cy - 19.0 * scale, right: cx + 96.0 * scale, bottom: cy + 4.0 * scale }, wb);
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!("{full_day} · {time_str}"), fb, D2D_RECT_F { left: cx - 22.0 * scale, top: cy + 3.0 * scale, right: cx + 96.0 * scale, bottom: cy + 24.0 * scale }, dim_b);
            }
            true
        }

        // ── TERMINAL: Unix Console Window with ● ● ● header & blinking block cursor ──
        WidgetTheme::Terminal => {
            let bw = 290.0 * scale;
            let bh = 122.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "clock", label: "Terminal Clock", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 9.0 * scale, scale, alpha);
            if let Some(ref bg) = br(rt, 0.02, 0.05, 0.03, 0.94 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 9.0 * scale, radiusY: 9.0 * scale }, bg);
            }
            if let Some(ref top) = br(rt, 0.06, 0.14, 0.09, 0.96 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + 26.0 * scale }, radiusX: 9.0 * scale, radiusY: 9.0 * scale }, top);
            }
            if let Some(ref bdr) = br(rt, 0.28, 0.94, 0.48, 0.54 * alpha) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 9.0 * scale, radiusY: 9.0 * scale }, bdr, 1.2 * scale, None);
            }
            for (i, rgb) in [(1.0, 0.36, 0.34), (1.0, 0.74, 0.22), (0.28, 0.86, 0.42)].iter().enumerate() {
                if let Some(ref db) = br(rt, rgb.0, rgb.1, rgb.2, alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x + (16.0 + i as f32 * 14.0) * scale, y: y + 13.0 * scale }, radiusX: 4.0 * scale, radiusY: 4.0 * scale }, db);
                }
            }
            if let (Some(ref fml), Some(ref fm), Some(ref fg), Some(ref dim)) =
                (&fonts.mono_lg, &fonts.mono, br(rt, 0.34, 1.0, 0.56, alpha), br(rt, 0.20, 0.74, 0.38, 0.86 * alpha))
            {
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, "~/clock — bash", fm, D2D_RECT_F { left: x + 64.0 * scale, top: y + 5.0 * scale, right: x + bw - 10.0 * scale, bottom: y + 23.0 * scale }, dim);
                let _ = fml.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!("> {time_str}"), fml, D2D_RECT_F { left: x + 16.0 * scale, top: y + 34.0 * scale, right: x + bw - 34.0 * scale, bottom: y + 86.0 * scale }, fg);
                txt(rt, &format!("$ date  →  {d_sub}"), fm, D2D_RECT_F { left: x + 16.0 * scale, top: y + 90.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 8.0 * scale }, dim);
                if (st.wMilliseconds / 500) == 0 {
                    rt.FillRectangle(&D2D_RECT_F { left: x + 186.0 * scale, top: y + 44.0 * scale, right: x + 200.0 * scale, bottom: y + 78.0 * scale }, fg);
                }
            }
            true
        }

        _ => false,
    }
}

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
    let hdrs = if week_starts_sunday { ["Sun","Mon","Tue","Wed","Thu","Fri","Sat"] } else { ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"] };

    match theme {
        // ── PAPER: Pinned Folded-Spine Desk Calendar (clean spacing, tape, × cross-outs, red circle!) ──
        WidgetTheme::Paper | WidgetTheme::Poster | WidgetTheme::Brutalist => {
            let cw = 308.0 * scale;
            let ch = 224.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "calendar", label: "Paper Calendar", x, y, w: cw, h: ch });
            soft_shadow_rr(rt, x, y, x + cw, y + ch, 4.0 * scale, scale, alpha);
            if let Some(ref bg) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x: x + cw, y: y + ch },
                &[(0.0, c(0.99, 0.98, 0.96, 0.99 * alpha)), (1.0, c(0.95, 0.93, 0.89, 0.99 * alpha))],
            ) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch }, bg);
            }
            if let Some(ref tape) = br(rt, 0.93, 0.84, 0.56, 0.88 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 12.0 * scale, top: y - 7.0 * scale, right: x + 62.0 * scale, bottom: y + 8.0 * scale }, tape);
                rt.FillRectangle(&D2D_RECT_F { left: x + cw - 62.0 * scale, top: y - 7.0 * scale, right: x + cw - 12.0 * scale, bottom: y + 8.0 * scale }, tape);
            }
            // Center vertical fold crease shading
            if let Some(ref fold) = br(rt, 0.0, 0.0, 0.0, 0.055 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + cw * 0.5 - 2.0 * scale, top: y + 40.0 * scale, right: x + cw * 0.5 + 2.0 * scale, bottom: y + ch }, fold);
            }
            // Deep navy weekday header strip
            if let Some(ref hdr_bar) = br(rt, 0.14, 0.34, 0.68, 0.96 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 12.0 * scale, top: y + 42.0 * scale, right: x + cw - 12.0 * scale, bottom: y + 60.0 * scale }, hdr_bar);
            }
            if let (Some(ref ink), Some(ref dim), Some(ref red), Some(ref grid_b), Some(ref blue), Some(ref fsm), Some(ref fm), Some(ref fb)) = (
                br(rt, 0.12, 0.13, 0.17, 0.96 * alpha),
                br(rt, 0.44, 0.44, 0.46, 0.80 * alpha),
                br(rt, 0.84, 0.14, 0.14, 0.94 * alpha),
                br(rt, 0.15, 0.16, 0.22, 0.13 * alpha),
                br(rt, 0.12, 0.32, 0.68, alpha),
                &fonts.serif_md,
                &fonts.micro,
                &fonts.body,
            ) {
                let _ = fsm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, mname, fsm, D2D_RECT_F { left: x + 14.0 * scale, top: y + 12.0 * scale, right: x + cw * 0.65, bottom: y + 36.0 * scale }, blue);
                let _ = fsm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, &yr.to_string(), fsm, D2D_RECT_F { left: x + cw * 0.60, top: y + 12.0 * scale, right: x + cw - 14.0 * scale, bottom: y + 36.0 * scale }, dim);

                let cell_w = (cw - 24.0 * scale) / 7.0;
                let cell_h = 25.0 * scale;
                let gx = x + 12.0 * scale;
                let gy = y + 60.0 * scale;
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fm.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let Some(ref wh) = br(rt, 1.0, 1.0, 1.0, alpha) {
                    for (i, d) in hdrs.iter().enumerate() {
                        txt(rt, d, fm, D2D_RECT_F { left: gx + i as f32 * cell_w, top: y + 42.0 * scale, right: gx + (i + 1) as f32 * cell_w, bottom: y + 60.0 * scale }, wh);
                    }
                }
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fb.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                for day in 1..=dim_days {
                    let idx = start_dow + (day - 1);
                    let col = (idx % 7) as f32;
                    let row = (idx / 7) as f32;
                    let rx = gx + col * cell_w;
                    let ry = gy + row * cell_h;
                    let rect = D2D_RECT_F { left: rx, top: ry, right: rx + cell_w, bottom: ry + cell_h };
                    rt.DrawRectangle(&rect, grid_b, 0.7, None);
                    txt(rt, &day.to_string(), fb, rect, if day < st.wDay as i32 { dim } else { ink });
                    if day < st.wDay as i32 {
                        rt.DrawLine(D2D_POINT_2F { x: rx + 7.0 * scale, y: ry + 4.0 * scale }, D2D_POINT_2F { x: rx + cell_w - 7.0 * scale, y: ry + cell_h - 4.0 * scale }, dim, 1.0 * scale, None);
                        rt.DrawLine(D2D_POINT_2F { x: rx + cell_w - 7.0 * scale, y: ry + 4.0 * scale }, D2D_POINT_2F { x: rx + 7.0 * scale, y: ry + cell_h - 4.0 * scale }, dim, 1.0 * scale, None);
                    } else if day == st.wDay as i32 {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: rx + cell_w * 0.5, y: ry + cell_h * 0.5 }, radiusX: cell_w * 0.36, radiusY: cell_h * 0.42 }, red, 2.0 * scale, None);
                    }
                }
            }
            true
        }

        // ── PIXEL: Beveled Brass/Wood RPG Inventory Calendar with 4-corner white cursor! ──
        WidgetTheme::Pixel => {
            let cw = 278.0 * scale;
            let ch = 214.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "calendar", label: "RPG Calendar", x, y, w: cw, h: ch });
            soft_shadow_rr(rt, x, y, x + cw, y + ch, 4.0 * scale, scale, alpha);
            if let Some(ref outer) = br(rt, 0.24, 0.16, 0.08, 0.98 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch }, outer);
            }
            if let Some(ref gold) = br(rt, 0.86, 0.65, 0.24, 0.96 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x + 2.5 * scale, top: y + 2.5 * scale, right: x + cw - 2.5 * scale, bottom: y + ch - 2.5 * scale }, gold, 3.0 * scale, None);
            }
            if let Some(ref bg) = br(rt, 0.10, 0.24, 0.21, 0.98 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x + 8.0 * scale, top: y + 8.0 * scale, right: x + cw - 8.0 * scale, bottom: y + ch - 8.0 * scale }, bg);
            }
            if let (Some(ref gold), Some(ref cream), Some(ref slot_b), Some(ref fm), Some(ref fmb)) = (
                br(rt, 0.98, 0.82, 0.28, alpha),
                br(rt, 0.96, 0.92, 0.80, alpha),
                br(rt, 0.17, 0.35, 0.31, 0.92 * alpha),
                &fonts.micro,
                &fonts.title,
            ) {
                let _ = fmb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &format!("{mname}  {yr}"), fmb, D2D_RECT_F { left: x + 10.0 * scale, top: y + 12.0 * scale, right: x + cw - 10.0 * scale, bottom: y + 36.0 * scale }, gold);
                let cell_w = (cw - 28.0 * scale) / 7.0;
                let cell_h = 24.0 * scale;
                let gx = x + 14.0 * scale;
                let gy = y + 38.0 * scale;
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fm.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                for (i, d) in hdrs.iter().enumerate() {
                    let s2: String = d.chars().take(2).collect();
                    txt(rt, &s2, fm, D2D_RECT_F { left: gx + i as f32 * cell_w, top: gy, right: gx + (i + 1) as f32 * cell_w, bottom: gy + 18.0 * scale }, cream);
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
                        if let Some(ref wh) = br(rt, 1.0, 1.0, 1.0, alpha) {
                            let bk = 5.0 * scale;
                            let bw2 = 1.9 * scale;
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
                            txt(rt, &day.to_string(), fm, sr, dark);
                        }
                    } else {
                        txt(rt, &day.to_string(), fm, sr, cream);
                    }
                }
            }
            true
        }

        _ => false,
    }
}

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
        // ── AURA / VAPOR: 3 Luminous Gradient Thermal Capsules ──
        WidgetTheme::Aura | WidgetTheme::Vapor => {
            let cw = 52.0 * scale;
            let ch = 148.0 * scale;
            let gap = 14.0 * scale;
            let bw = cw * 3.0 + gap * 2.0;
            let bh = ch + 22.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "Thermal Meters", x, y, w: bw, h: bh });
            let cols = [
                ("CPU", stats.cpu_percent, (0.28, 0.16, 0.56), (1.0, 0.44, 0.24)),
                ("RAM", stats.ram_percent, (0.20, 0.14, 0.52), (1.0, 0.80, 0.26)),
                ("PWR", bat_pct, (0.14, 0.22, 0.52), (0.36, 0.90, 0.98)),
            ];
            for (i, (lbl, val, top_c, bot_c)) in cols.iter().enumerate() {
                let cx = x + i as f32 * (cw + gap);
                soft_shadow_rr(rt, cx, y, cx + cw, y + ch, cw * 0.5, scale, alpha * 0.8);
                let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx, top: y, right: cx + cw, bottom: y + ch }, radiusX: cw * 0.5, radiusY: cw * 0.5 };
                if let Some(ref bg) = lin_grad(
                    rt,
                    D2D_POINT_2F { x: cx, y },
                    D2D_POINT_2F { x: cx, y: y + ch },
                    &[
                        (0.0, c(top_c.0, top_c.1, top_c.2, 0.92 * alpha)),
                        (1.0 - (val / 100.0).clamp(0.18, 0.85), c(top_c.0 * 1.1, top_c.1 * 1.1, top_c.2 * 1.2, 0.92 * alpha)),
                        (1.0, c(bot_c.0, bot_c.1, bot_c.2, 0.96 * alpha)),
                    ],
                ) {
                    rt.FillRoundedRectangle(&rr, bg);
                }
                if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.34 * alpha) {
                    rt.DrawRoundedRectangle(&rr, rim, 1.15 * scale, None);
                }
                if let (Some(ref ft), Some(ref fm), Some(ref wb), Some(ref dim)) =
                    (&fonts.title, &fonts.micro, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.90, 0.92, 0.98, 0.84 * alpha))
                {
                    let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, &format!("{:.0}", val), ft, D2D_RECT_F { left: cx, top: y + 14.0 * scale, right: cx + cw, bottom: y + 38.0 * scale }, wb);
                    let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, lbl, fm, D2D_RECT_F { left: cx, top: y + ch + 4.0 * scale, right: cx + cw, bottom: y + bh }, dim);
                }
            }
            true
        }

        // ── ORBIT / NEON: 3 Precision Radial Ring Gauges ──
        WidgetTheme::Orbit | WidgetTheme::Neon => {
            let d = 96.0 * scale;
            let gap = 14.0 * scale;
            let bw = d * 3.0 + gap * 2.0;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "Ring Gauges", x, y, w: bw, h: d });
            let specs = [
                ("CPU", stats.cpu_percent, (0.28, 0.84, 1.0)),
                ("RAM", stats.ram_percent, (0.68, 0.44, 1.0)),
                ("PWR", bat_pct, (0.28, 0.96, 0.66)),
            ];
            for (i, (lbl, val, rgb)) in specs.iter().enumerate() {
                let cx = x + i as f32 * (d + gap) + d * 0.5;
                let cy = y + d * 0.5;
                let r = d * 0.42;
                if let Some(ref bg) = br(rt, 0.04, 0.07, 0.13, 0.82 * alpha) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r + 5.0 * scale, radiusY: r + 5.0 * scale }, bg);
                }
                let segs = 28usize;
                let lit = ((val / 100.0) * segs as f32).round() as usize;
                let on_b = br(rt, rgb.0, rgb.1, rgb.2, alpha);
                let off_b = br(rt, 1.0, 1.0, 1.0, 0.14 * alpha);
                for s_i in 0..segs {
                    let a = (s_i as f32 / segs as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let p1 = D2D_POINT_2F { x: cx + a.cos() * (r - 6.0 * scale), y: cy + a.sin() * (r - 6.0 * scale) };
                    let p2 = D2D_POINT_2F { x: cx + a.cos() * r, y: cy + a.sin() * r };
                    if let Some(ref b) = if s_i < lit { &on_b } else { &off_b } {
                        rt.DrawLine(p1, p2, b, 2.8 * scale, None);
                    }
                }
                if let (Some(ref ft), Some(ref fm), Some(ref wb), Some(ref db)) =
                    (&fonts.title, &fonts.micro, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.72, 0.84, 0.96, 0.82 * alpha))
                {
                    let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, &format!("{:.0}%", val), ft, D2D_RECT_F { left: cx - 32.0 * scale, top: cy - 16.0 * scale, right: cx + 32.0 * scale, bottom: cy + 5.0 * scale }, wb);
                    let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    txt(rt, lbl, fm, D2D_RECT_F { left: cx - 32.0 * scale, top: cy + 4.0 * scale, right: cx + 32.0 * scale, bottom: cy + 22.0 * scale }, db);
                }
            }
            true
        }

        // ── PIXEL: RPG HP / MP / ST Chunky Segmented Bars ──
        WidgetTheme::Pixel => {
            let bw = 248.0 * scale;
            let bh = 104.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "stats", label: "RPG Bars", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 3.0 * scale, scale, alpha);
            if let Some(ref bg) = br(rt, 0.14, 0.12, 0.18, 0.94 * alpha) {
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
                if let (Some(ref fm), Some(ref cream)) = (&fonts.micro, br(rt, 0.98, 0.94, 0.80, alpha)) {
                    let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    txt(rt, lbl, fm, D2D_RECT_F { left: x + 14.0 * scale, top: ry, right: x + 54.0 * scale, bottom: ry + 18.0 * scale }, cream);
                }
                let bx = x + 58.0 * scale;
                let slots = 12usize;
                let lit = ((val / 100.0) * slots as f32).ceil() as usize;
                let on_b = br(rt, rgb.0, rgb.1, rgb.2, alpha);
                let off_b = br(rt, 0.24, 0.22, 0.30, 0.9 * alpha);
                for k in 0..slots {
                    let sx = bx + k as f32 * 14.0 * scale;
                    if let Some(ref b) = if k < lit { &on_b } else { &off_b } {
                        rt.FillRectangle(&D2D_RECT_F { left: sx, top: ry + 2.0 * scale, right: sx + 10.0 * scale, bottom: ry + 16.0 * scale }, b);
                    }
                }
            }
            true
        }

        _ => false,
    }
}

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
    let cond = if weather.ok { weather.condition.as_str() } else { "Clear Sky" };
    let city = if weather.ok { weather.city.as_str() } else { city_fallback };

    match theme {
        // ── AURA / ORBIT: Circular Multi-Stop Gradient Sky Sphere ──
        WidgetTheme::Aura | WidgetTheme::Orbit => {
            let d = 148.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Weather Orb", x, y, w: d, h: d });
            let cx = x + d * 0.5;
            let cy = y + d * 0.5;
            let r = d * 0.48;
            soft_shadow_rr(rt, x, y, x + d, y + d, r, scale, alpha * 0.9);
            if let Some(ref g) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x: x + d, y: y + d },
                &[
                    (0.0, c(0.46, 0.72, 0.98, 0.95 * alpha)),
                    (0.55, c(0.18, 0.42, 0.80, 0.94 * alpha)),
                    (1.0, c(0.08, 0.18, 0.42, 0.94 * alpha)),
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r }, g);
            }
            let (anim_t, _, _, _) = crate::engine::d3d_renderer::widget_anim_snapshot();
            let pulse = 1.0 + 0.06 * (anim_t * 1.8).sin();
            let drift = 2.5 * (anim_t * 0.7).sin();
            if let Some(ref sun_g) = br(rt, 1.0, 0.86, 0.44, 0.24 * alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx + r * 0.22 + drift * scale, y: cy - r * 0.24 }, radiusX: r * 0.52 * pulse, radiusY: r * 0.52 * pulse }, sun_g);
            }
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.44 * alpha) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r }, rim, 1.4 * scale, None);
            }
            if let (Some(ref ft), Some(ref fb), Some(ref fm), Some(ref wb), Some(ref db)) =
                (&fonts.temp, &fonts.body, &fonts.micro, br(rt, 1.0, 1.0, 1.0, alpha), br(rt, 0.92, 0.96, 1.0, 0.86 * alpha))
            {
                let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &temp, ft, D2D_RECT_F { left: x, top: y + 26.0 * scale, right: x + d, bottom: y + 86.0 * scale }, wb);
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, cond, fb, D2D_RECT_F { left: x + 8.0 * scale, top: y + 88.0 * scale, right: x + d - 8.0 * scale, bottom: y + 108.0 * scale }, wb);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, city, fm, D2D_RECT_F { left: x + 8.0 * scale, top: y + 108.0 * scale, right: x + d - 8.0 * scale, bottom: y + 128.0 * scale }, db);
            }
            true
        }

        // ── PAPER: Refined Bevelled Polaroid Frame with Illustrated Sky & Tree ──
        WidgetTheme::Paper | WidgetTheme::Poster | WidgetTheme::Brutalist => {
            let bw = 204.0 * scale;
            let bh = 164.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Polaroid Weather", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 12.0 * scale, scale, alpha);
            if let Some(ref frame) = br(rt, 0.98, 0.97, 0.94, 0.99 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 12.0 * scale, radiusY: 12.0 * scale }, frame);
            }
            let px = x + 10.0 * scale;
            let py = y + 10.0 * scale;
            let pw = bw - 20.0 * scale;
            let ph = bh - 46.0 * scale;
            let night = st.wHour < 6 || st.wHour >= 19;
            let night_stops = [(0.0, c(0.10, 0.14, 0.28, alpha)), (1.0, c(0.24, 0.30, 0.46, alpha))];
            let day_stops = [(0.0, c(0.56, 0.76, 0.92, alpha)), (1.0, c(0.84, 0.90, 0.96, alpha))];
            if let Some(ref sky) = lin_grad(
                rt,
                D2D_POINT_2F { x: px, y: py },
                D2D_POINT_2F { x: px, y: py + ph },
                if night { &night_stops } else { &day_stops },
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: px, top: py, right: px + pw, bottom: py + ph }, radiusX: 6.0 * scale, radiusY: 6.0 * scale }, sky);
            }
            if let Some(ref orb) = br(rt, 1.0, if night { 0.95 } else { 0.86 }, if night { 0.84 } else { 0.40 }, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.24, y: py + ph * 0.30 }, radiusX: 15.0 * scale, radiusY: 15.0 * scale }, orb);
            }
            if let Some(ref hill) = br(rt, if night { 0.22 } else { 0.94 }, if night { 0.26 } else { 0.96 }, if night { 0.38 } else { 0.98 }, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.24, y: py + ph + 14.0 * scale }, radiusX: pw * 0.56, radiusY: ph * 0.36 }, hill);
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + pw * 0.80, y: py + ph + 18.0 * scale }, radiusX: pw * 0.52, radiusY: ph * 0.32 }, hill);
            }
            if let Some(ref pine) = br(rt, 0.20, 0.34, 0.30, 0.92 * alpha) {
                let tx = px + pw * 0.24;
                let ty = py + ph - 16.0 * scale;
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx, y: ty - 16.0 * scale }, radiusX: 12.0 * scale, radiusY: 22.0 * scale }, pine);
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + 16.0 * scale, y: ty - 10.0 * scale }, radiusX: 9.0 * scale, radiusY: 16.0 * scale }, pine);
            }
            if let (Some(ref ft), Some(ref fb), Some(ref ink), Some(ref dim)) =
                (&fonts.title, &fonts.body, br(rt, 0.14, 0.16, 0.20, alpha), br(rt, 0.42, 0.44, 0.48, alpha))
            {
                let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!("{temp}  {cond}"), ft, D2D_RECT_F { left: px + 2.0 * scale, top: py + ph + 8.0 * scale, right: px + pw * 0.68, bottom: y + bh - 8.0 * scale }, ink);
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, city, fb, D2D_RECT_F { left: px + pw * 0.54, top: py + ph + 10.0 * scale, right: px + pw - 2.0 * scale, bottom: y + bh - 8.0 * scale }, dim);
            }
            true
        }

        // ── BLUEPRINT: Parabolic Sun-Arc Trajectory Diagram ──
        WidgetTheme::Blueprint => {
            let bw = 248.0 * scale;
            let bh = 152.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "weather", label: "Sun Arc Diagram", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 4.0 * scale, scale, alpha);
            if let Some(ref bg) = br(rt, 0.06, 0.22, 0.44, 0.94 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bg);
            }
            if let Some(ref bdr) = br(rt, 0.62, 0.84, 1.0, 0.72 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bdr, 1.4 * scale, None);
            }
            let hy = y + 96.0 * scale;
            if let Some(ref line) = br(rt, 0.62, 0.84, 1.0, 0.56 * alpha) {
                rt.DrawLine(D2D_POINT_2F { x: x + 14.0 * scale, y: hy }, D2D_POINT_2F { x: x + bw - 14.0 * scale, y: hy }, line, 1.2 * scale, None);
            }
            let cx = x + bw * 0.5;
            let rx = bw * 0.36;
            let ry = 62.0 * scale;
            if let Some(ref dot) = br(rt, 0.72, 0.90, 1.0, 0.70 * alpha) {
                for i in 0..=20 {
                    let t = std::f32::consts::PI * (i as f32 / 20.0);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx - t.cos() * rx, y: hy - t.sin() * ry }, radiusX: 1.5 * scale, radiusY: 1.5 * scale }, dot);
                }
            }
            let day_frac = ((st.wHour as f32 + st.wMinute as f32 / 60.0) - 6.0) / 12.0;
            let t_sun = day_frac.clamp(0.0, 1.0) * std::f32::consts::PI;
            let sx = cx - t_sun.cos() * rx;
            let sy = hy - t_sun.sin() * ry;
            if let Some(ref sun) = br(rt, 1.0, 0.84, 0.22, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sx, y: sy }, radiusX: 7.5 * scale, radiusY: 7.5 * scale }, sun);
            }
            if let (Some(ref ft), Some(ref fm), Some(ref wb), Some(ref dim)) =
                (&fonts.title, &fonts.micro, br(rt, 0.96, 0.98, 1.0, alpha), br(rt, 0.68, 0.86, 1.0, 0.88 * alpha))
            {
                let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &format!("{temp}  {cond}"), ft, D2D_RECT_F { left: x + 16.0 * scale, top: y + 106.0 * scale, right: x + bw * 0.64, bottom: y + bh - 12.0 * scale }, wb);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                txt(rt, &city.to_uppercase(), fm, D2D_RECT_F { left: x + bw * 0.56, top: y + 112.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 14.0 * scale }, dim);
            }
            true
        }

        _ => false,
    }
}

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
    let title = if np.title.is_empty() { "No track playing".to_string() } else { trunc_str(&np.title, 22) };
    let artist = if np.artist.is_empty() { if np.playing { "Playing".to_string() } else { "Paused".to_string() } } else { trunc_str(&np.artist, 26) };

    match theme {
        // ── TUBE / LCD: Retro Dual-Spool Cassette Tape Deck ──
        WidgetTheme::Tube | WidgetTheme::Lcd => {
            let bw = 286.0 * scale;
            let bh = 128.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "Cassette Deck", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 11.0 * scale, scale, alpha);
            if let Some(ref shell) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x, y: y + bh },
                &[(0.0, c(0.22, 0.16, 0.13, 0.96 * alpha)), (1.0, c(0.11, 0.08, 0.07, 0.96 * alpha))],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 11.0 * scale, radiusY: 11.0 * scale }, shell);
            }
            if let Some(ref lbl) = br(rt, 0.95, 0.87, 0.72, 0.95 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 16.0 * scale, top: y + 14.0 * scale, right: x + bw - 16.0 * scale, bottom: y + 54.0 * scale }, radiusX: 5.0 * scale, radiusY: 5.0 * scale }, lbl);
            }
            if let Some(ref win) = br(rt, 0.07, 0.05, 0.04, 0.95 * alpha) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 44.0 * scale, top: y + 64.0 * scale, right: x + bw - 44.0 * scale, bottom: y + 108.0 * scale }, radiusX: 6.0 * scale, radiusY: 6.0 * scale }, win);
            }
            if np.playing {
                if let Some(ref eq_br) = br(rt, 0.96, 0.54, 0.18, 0.88 * alpha) {
                    let eq_x0 = x + 114.0 * scale;
                    let eq_w = (bw - 228.0 * scale) / 8.0;
                    for b in 0..8 {
                        let lvl = audio.bands[(b * 3).min(31)].clamp(0.1, 1.0);
                        let bh = lvl * 16.0 * scale;
                        let bx = eq_x0 + b as f32 * eq_w;
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: y + 104.0 * scale - bh, right: bx + eq_w * 0.68, bottom: y + 104.0 * scale },
                                radiusX: 1.5 * scale, radiusY: 1.5 * scale,
                            },
                            eq_br,
                        );
                    }
                }
            }
            let spin = if np.playing { (st.wSecond as f32 + st.wMilliseconds as f32 / 1000.0) * 2.2 } else { 0.0 };
            for sx_off in [86.0, 200.0] {
                let cx = x + sx_off * scale;
                let cy = y + 86.0 * scale;
                if let Some(ref rim) = br(rt, 0.92, 0.58, 0.20, alpha) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 15.0 * scale, radiusY: 15.0 * scale }, rim, 2.2 * scale, None);
                    for s in 0..3 {
                        let a = spin + s as f32 * std::f32::consts::TAU / 3.0;
                        rt.DrawLine(D2D_POINT_2F { x: cx, y: cy }, D2D_POINT_2F { x: cx + a.cos() * 14.0 * scale, y: cy + a.sin() * 14.0 * scale }, rim, 1.8 * scale, None);
                    }
                }
            }
            if let (Some(ref fb), Some(ref fm), Some(ref ink)) = (&fonts.title, &fonts.micro, br(rt, 0.16, 0.12, 0.08, alpha)) {
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &title, fb, D2D_RECT_F { left: x + 22.0 * scale, top: y + 16.0 * scale, right: x + bw - 22.0 * scale, bottom: y + 36.0 * scale }, ink);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &artist, fm, D2D_RECT_F { left: x + 22.0 * scale, top: y + 35.0 * scale, right: x + bw - 22.0 * scale, bottom: y + 52.0 * scale }, ink);
            }
            true
        }

        // ── BLUEPRINT: 20-bar Technical Equalizer Analyzer ──
        WidgetTheme::Blueprint => {
            let bw = 304.0 * scale;
            let bh = 128.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "EQ Analyzer", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 4.0 * scale, scale, alpha);
            if let Some(ref bg) = br(rt, 0.06, 0.22, 0.44, 0.94 * alpha) {
                rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bg);
            }
            if let Some(ref bdr) = br(rt, 0.62, 0.84, 1.0, 0.72 * alpha) {
                rt.DrawRectangle(&D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, bdr, 1.4 * scale, None);
            }
            let bars = 20usize;
            let slot = (bw - 28.0 * scale) / bars as f32;
            let base_y = y + 84.0 * scale;
            let bar_b = br(rt, 0.68, 0.88, 1.0, 0.88 * alpha);
            for i in 0..bars {
                let live_v = audio.bands.get(i % audio.bands.len().max(1)).copied().unwrap_or(0.2);
                let idle_v = 0.20 + 0.14 * ((i as f32 * 0.7).sin().abs());
                let v = if audio.level > 0.005 { live_v.max(0.12) } else { idle_v };
                let bh_i = v * 60.0 * scale;
                if let Some(ref b) = &bar_b {
                    rt.FillRectangle(&D2D_RECT_F { left: x + 14.0 * scale + i as f32 * slot + 2.0, top: base_y - bh_i, right: x + 14.0 * scale + (i + 1) as f32 * slot - 2.0, bottom: base_y }, b);
                }
            }
            if let (Some(ref ft), Some(ref fm), Some(ref wb), Some(ref dim)) =
                (&fonts.title, &fonts.micro, br(rt, 0.96, 0.98, 1.0, alpha), br(rt, 0.68, 0.86, 1.0, 0.88 * alpha))
            {
                let _ = ft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &title, ft, D2D_RECT_F { left: x + 14.0 * scale, top: y + 88.0 * scale, right: x + bw - 14.0 * scale, bottom: y + 108.0 * scale }, wb);
                let _ = fm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                txt(rt, &artist, fm, D2D_RECT_F { left: x + 14.0 * scale, top: y + 106.0 * scale, right: x + bw - 14.0 * scale, bottom: y + bh - 4.0 * scale }, dim);
            }
            true
        }

        // ── FROST / OBSIDIAN / AURA / VAPOR / RUSTFORGE: Glossy Turntable Vinyl Player ──
        WidgetTheme::Frost | WidgetTheme::Obsidian | WidgetTheme::Aura | WidgetTheme::Vapor | WidgetTheme::RustForge => {
            let bw = 208.0 * scale;
            let bh = 208.0 * scale;
            hit_boxes.push(WidgetHitBox { key: "now_playing", label: "Vinyl Player", x, y, w: bw, h: bh });
            soft_shadow_rr(rt, x, y, x + bw, y + bh, 22.0 * scale, scale, alpha);
            if let Some(ref housing) = lin_grad(
                rt,
                D2D_POINT_2F { x, y },
                D2D_POINT_2F { x: x + bw, y: y + bh },
                &[(0.0, c(0.11, 0.14, 0.24, 0.95 * alpha)), (1.0, c(0.04, 0.05, 0.09, 0.95 * alpha))],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 20.0 * scale, radiusY: 20.0 * scale }, housing);
            }
            if let Some(ref rim) = br(rt, 1.0, 1.0, 1.0, 0.18 * alpha) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + bw, bottom: y + bh }, radiusX: 20.0 * scale, radiusY: 20.0 * scale }, rim, 1.2 * scale, None);
            }
            let cx = x + bw * 0.5;
            let cy = y + bh * 0.45;
            let vr = bw * 0.36;
            if let Some(ref disc) = br(rt, 0.02, 0.02, 0.03, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr, radiusY: vr }, disc);
            }
            if let Some(ref gr) = br(rt, 1.0, 1.0, 1.0, 0.10 * alpha) {
                for g_i in 1..=6 {
                    let rg = vr * (0.42 + g_i as f32 * 0.09);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rg, radiusY: rg }, gr, 1.0 * scale, None);
                }
            }
            let spin = if np.playing { (st.wSecond as f32 + st.wMilliseconds as f32 / 1000.0) * 1.9 } else { 0.4 };
            if let Some(ref glint) = br(rt, 1.0, 1.0, 1.0, 0.22 * alpha) {
                rt.DrawLine(D2D_POINT_2F { x: cx + spin.cos() * vr * 0.36, y: cy + spin.sin() * vr * 0.36 }, D2D_POINT_2F { x: cx + spin.cos() * vr * 0.94, y: cy + spin.sin() * vr * 0.94 }, glint, 2.2 * scale, None);
            }
            if let Some(ref lbl) = br(rt, 0.80, 0.56, 0.35, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.30, radiusY: vr * 0.30 }, lbl);
            }
            if let Some(ref hole) = br(rt, 0.05, 0.06, 0.09, alpha) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.06, radiusY: vr * 0.06 }, hole);
            }
            if let (Some(ref fb), Some(ref wb)) = (&fonts.body, br(rt, 0.96, 0.97, 0.99, 0.92 * alpha)) {
                let _ = fb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                txt(rt, &title, fb, D2D_RECT_F { left: x + 12.0 * scale, top: y + bh - 34.0 * scale, right: x + bw - 12.0 * scale, bottom: y + bh - 10.0 * scale }, wb);
            }
            true
        }

        _ => false,
    }
}
