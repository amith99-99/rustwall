"""
Generate a crisp, multi-resolution Rust logo .ico (16, 24, 32, 48, 64, 128, 256)
and 256x256 PNG for RustWall.exe, system tray, and UI window icon.

Renders the iconic Rust 32-tooth gear silhouette with 5 inner mounting holes
and a bold slab-serif 'R' centered inside, styled with a rich Rust copper-orange
gradient so it looks razor-sharp on both dark and light Windows 11 themes.
"""
import math
import os
from PIL import Image, ImageDraw, ImageFont
import numpy as np

OUT_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets")
os.makedirs(OUT_DIR, exist_ok=True)

SIZE = 1024
CX = CY = SIZE / 2.0


def gear_polygon(cx, cy, n_teeth=32, r_outer=470, r_root=412, tooth_half_deg=3.0, root_half_deg=2.6):
    pts = []
    step = 360.0 / n_teeth
    for i in range(n_teeth):
        a = i * step - 90.0
        for ang_off, r in [
            (-step / 2 + root_half_deg * 0.15, r_root),
            (-tooth_half_deg * 1.18, r_root),
            (-tooth_half_deg * 0.78, r_outer),
            (tooth_half_deg * 0.78, r_outer),
            (tooth_half_deg * 1.18, r_root),
        ]:
            rad = math.radians(a + ang_off)
            pts.append((cx + r * math.cos(rad), cy + r * math.sin(rad)))
    return pts


def draw_slab_r(mask_draw, cx, cy, scale=1.0):
    """Draw a super crisp, clean bold slab-serif R matching the iconic Rust logo."""
    def p(x, y):
        return (cx + x * scale, cy + y * scale)

    stem_l = -190
    stem_r = -62
    top_y = -210
    bot_y = 205

    # 1. Left vertical stem
    mask_draw.rectangle([p(stem_l, top_y), p(stem_r, bot_y)], fill=255)

    # 2. Top-left slab serif (clean sharp block)
    mask_draw.rectangle([p(stem_l - 62, top_y), p(stem_r, top_y + 72)], fill=255)

    # 3. Bottom-left slab serif
    mask_draw.rectangle([p(stem_l - 62, bot_y - 72), p(stem_r + 58, bot_y)], fill=255)

    # 4. Top horizontal bar & upper rounded bowl
    bowl_cx = 42
    bowl_cy = -62
    bowl_r_out = 148
    mask_draw.rectangle([p(stem_l, top_y), p(bowl_cx, top_y + 2 * bowl_r_out)], fill=255)
    mask_draw.ellipse(
        [p(bowl_cx - bowl_r_out, bowl_cy - bowl_r_out), p(bowl_cx + bowl_r_out, bowl_cy + bowl_r_out)],
        fill=255,
    )

    # 5. Lower middle bar connecting stem to leg
    mask_draw.rectangle([p(stem_r - 10, 12), p(bowl_cx + 35, 86)], fill=255)

    # 6. Bold angled right leg with clean slab-serif foot
    mask_draw.polygon([
        p(16, 48),
        p(116, 48),
        p(178, 134),
        p(238, 134),
        p(238, bot_y),
        p(118, bot_y),
        p(42, 86),
        p(-62, 86),
        p(-62, 48),
    ], fill=255)

    # 7. Crisp inner bowl counter (D-hole)
    c_l = -62
    c_top = -126
    c_bot = -2
    c_r_cx = 36
    c_mid = (c_top + c_bot) / 2.0
    c_hr = (c_bot - c_top) / 2.0
    mask_draw.rectangle([p(c_l, c_top), p(c_r_cx, c_bot)], fill=0)
    mask_draw.ellipse(
        [p(c_r_cx - c_hr, c_mid - c_hr), p(c_r_cx + c_hr, c_mid + c_hr)],
        fill=0,
    )

    # 8. Trim baseline cleanly and inner gap between stem serif & right leg
    mask_draw.polygon([
        p(stem_r, 86),
        p(42, 86),
        p(118, bot_y + 2),
        p(stem_r, bot_y + 2),
    ], fill=0)
    # Re-apply bottom-left slab serif so it's intact
    mask_draw.rectangle([p(stem_l - 62, bot_y - 72), p(stem_r + 58, bot_y)], fill=255)
    # Clean bottom baseline clip
    mask_draw.rectangle([p(-300, bot_y + 1), p(300, bot_y + 120)], fill=0)


def main():
    # Build gear + inner cutouts mask
    gear_mask = Image.new("L", (SIZE, SIZE), 0)
    gd = ImageDraw.Draw(gear_mask)

    # Outer 32-tooth gear
    pts = gear_polygon(CX, CY, n_teeth=32, r_outer=478, r_root=416, tooth_half_deg=2.7, root_half_deg=2.6)
    gd.polygon(pts, fill=255)

    # Punch inner ring hole (leaves classic thick gear ring)
    r_inner = 330
    gd.ellipse([CX - r_inner, CY - r_inner, CX + r_inner, CY + r_inner], fill=0)

    # Add 5 mounting ears (bumps pointing inward around the inner ring, classic Rust logo)
    r_bump_orbit = 328
    r_bump_outer = 62
    r_hole = 29
    # Classic Rust logo places 5 holes at top (-90°), ±72° apart
    for i in range(5):
        ang = math.radians(-90.0 + i * 72.0)
        bx = CX + r_bump_orbit * math.cos(ang)
        by = CY + r_bump_orbit * math.sin(ang)
        gd.ellipse([bx - r_bump_outer, by - r_bump_outer, bx + r_bump_outer, by + r_bump_outer], fill=255)

    # Punch the 5 rivet holes
    for i in range(5):
        ang = math.radians(-90.0 + i * 72.0)
        bx = CX + r_bump_orbit * math.cos(ang)
        by = CY + r_bump_orbit * math.sin(ang)
        gd.ellipse([bx - r_hole, by - r_hole, bx + r_hole, by + r_hole], fill=0)

    # Now draw the crisp bold R in the center with generous clearance from rivet bumps
    r_mask = Image.new("L", (SIZE, SIZE), 0)
    rd = ImageDraw.Draw(r_mask)
    draw_slab_r(rd, CX + 6, CY + 6, scale=0.84)

    # Combine gear and R masks
    combined = np.maximum(np.array(gear_mask, dtype=np.uint8), np.array(r_mask, dtype=np.uint8))

    # Dark backing disc strictly inside gear root circle (no black slivers between teeth)
    disc_mask = Image.new("L", (SIZE, SIZE), 0)
    dd = ImageDraw.Draw(disc_mask)
    dd.ellipse([CX - 412, CY - 412, CX + 412, CY + 412], fill=255)
    disc_arr = np.array(disc_mask, dtype=np.uint8)

    # Build rich metallic Rust orange gradient
    yy, xx = np.mgrid[0:SIZE, 0:SIZE].astype(np.float32)
    t = np.clip((yy / SIZE) * 0.72 + (xx / SIZE) * 0.28, 0.0, 1.0)
    # Top-left bright copper (#FF8A3D) -> mid Rust (#E8541E) -> deep burnt Rust (#B82F0F)
    r_ch = (255 * (1 - t) + 184 * t).astype(np.uint8)
    g_ch = np.where(t < 0.5, 138 * (1 - t * 2) + 84 * (t * 2), 84 * (1 - (t - 0.5) * 2) + 47 * ((t - 0.5) * 2)).astype(np.uint8)
    b_ch = np.where(t < 0.5, 61 * (1 - t * 2) + 30 * (t * 2), 30 * (1 - (t - 0.5) * 2) + 15 * ((t - 0.5) * 2)).astype(np.uint8)

    # Dark slate backing disc (#11141C) behind the gear holes/interior for high contrast everywhere
    out = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    bg_alpha = disc_arr
    out[..., 0] = 17
    out[..., 1] = 20
    out[..., 2] = 28
    out[..., 3] = bg_alpha

    # Blend Rust logo on top with proper alpha compositing
    fg_a = (combined.astype(np.float32) / 255.0)
    bg_a = (bg_alpha.astype(np.float32) / 255.0)
    out_a = fg_a + bg_a * (1.0 - fg_a)
    safe_a = np.where(out_a > 1e-5, out_a, 1.0)

    out[..., 0] = np.clip((r_ch * fg_a + 17.0 * bg_a * (1.0 - fg_a)) / safe_a, 0, 255).astype(np.uint8)
    out[..., 1] = np.clip((g_ch * fg_a + 20.0 * bg_a * (1.0 - fg_a)) / safe_a, 0, 255).astype(np.uint8)
    out[..., 2] = np.clip((b_ch * fg_a + 28.0 * bg_a * (1.0 - fg_a)) / safe_a, 0, 255).astype(np.uint8)
    out[..., 3] = np.clip(out_a * 255.0, 0, 255).astype(np.uint8)

    img = Image.fromarray(out, mode="RGBA")

    # Save crisp 256x256 PNG (for embedding inside binary / UI / tray)
    png_256 = img.resize((256, 256), Image.Resampling.LANCZOS)
    png_path = os.path.join(OUT_DIR, "rustwall_256.png")
    png_256.save(png_path, format="PNG", optimize=True)

    # Save multi-size .ico
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_path = os.path.join(OUT_DIR, "rustwall.ico")
    img.save(ico_path, format="ICO", sizes=sizes)
    print(f"Generated {ico_path} and {png_path}")


if __name__ == "__main__":
    main()
