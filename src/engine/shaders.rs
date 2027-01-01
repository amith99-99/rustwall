//! Hand-crafted HLSL shaders for RustWall's 8 built-in live GPU wallpapers
//! plus image/GIF playback with live color grading & Ken Burns motion.

pub const FULLSCREEN_VS: &str = r#"
struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

VSOut main(uint vid : SV_VertexID) {
    VSOut o;
    float2 p = float2((vid << 1) & 2, vid & 2);
    o.uv = p;
    o.pos = float4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    return o;
}
"#;

pub const WALLPAPER_PS: &str = r#"
cbuffer Params : register(b0) {
    float2 uRes;
    float  uTime;
    uint   uMode;       // 0..7 shaders, 8 = image/gif texture
    float2 uMouse;
    float  uBass;
    float  uAudioLevel;
    float4 uGrade;      // x=brightness, y=contrast, z=saturation, w=hueShift
    float4 uMedia;      // x=texW, y=texH, z=fitMode(0=fill,1=fit,2=stretch,3=center), w=kenBurns(0/1)
    float4 uFlags;      // x=parallax(0/1), y=reserved, z=reserved, w=reserved
    float4 uBands[8];   // 32 frequency bands packed
};

Texture2D    tex0 : register(t0);
SamplerState smp0 : register(s0);

static const float PI = 3.14159265;

float hash21(float2 p) {
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float noise(float2 p) {
    float2 i = floor(p);
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + float2(1.0, 0.0));
    float c = hash21(i + float2(0.0, 1.0));
    float d = hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

float fbm(float2 p) {
    float v = 0.0;
    float a = 0.5;
    float2x2 rot = float2x2(0.8, 0.6, -0.6, 0.8);
    for (int i = 0; i < 5; i++) {
        v += a * noise(p);
        p = mul(rot, p) * 2.03;
        a *= 0.5;
    }
    return v;
}

float sampleBand(float x) {
    float idx = clamp(x, 0.0, 1.0) * 31.0;
    uint i0 = (uint)floor(idx);
    uint i1 = min(i0 + 1, 31);
    float fracT = frac(idx);
    float v0 = uBands[i0 >> 2][i0 & 3];
    float v1 = uBands[i1 >> 2][i1 & 3];
    return lerp(v0, v1, fracT);
}

float3 hueRotate(float3 col, float angle) {
    float a = angle * 6.2831853;
    float c = cos(a);
    float s = sin(a);
    float3 k = float3(0.57735, 0.57735, 0.57735);
    return col * c + cross(k, col) * s + k * dot(k, col) * (1.0 - c);
}

float3 applyGrade(float3 col) {
    col = max(col, 0.0);
    if (abs(uGrade.w) > 0.001) {
        col = hueRotate(col, uGrade.w);
    }
    float luma = dot(col, float3(0.299, 0.587, 0.114));
    col = lerp(float3(luma, luma, luma), col, uGrade.z);
    col = (col - 0.5) * uGrade.y + 0.5;
    col *= uGrade.x;
    return saturate(col);
}

// 0: Aurora Borealis
float3 shaderAurora(float2 uv, float2 p, float t, float2 m) {
    float3 sky = lerp(float3(0.015, 0.025, 0.065), float3(0.04, 0.09, 0.16), uv.y);
    // Stars
    float2 sg = uv * float2(140.0, 80.0);
    float2 si = floor(sg);
    float2 sf = frac(sg) - 0.5;
    float r = hash21(si);
    if (r > 0.965) {
        float tw = 0.5 + 0.5 * sin(t * (2.0 + r * 4.0) + r * 60.0);
        float d = length(sf);
        sky += float3(0.85, 0.92, 1.0) * smoothstep(0.16, 0.0, d) * tw * (1.0 - uv.y * 0.7);
    }

    float3 col = sky;
    // Layered glowing curtains
    for (int i = 0; i < 3; i++) {
        float fi = (float)i;
        float speed = 0.16 + fi * 0.07;
        float x = p.x * (1.2 + fi * 0.35) + t * speed + m.x * (0.25 + fi * 0.1);
        float wave = fbm(float2(x, fi * 3.1 + t * 0.08));
        float ridge = 0.18 - fi * 0.08 + (wave - 0.5) * 0.55 + sin(x * 2.2) * 0.08;
        float height = (0.5 - uv.y) - ridge;
        float band = exp(-abs(height) * (5.5 - fi * 0.7)) * smoothstep(-0.22, 0.12, height + 0.18);
        float rays = 0.65 + 0.35 * sin(p.x * (24.0 + fi * 10.0) + wave * 12.0 + t * 0.4);
        float3 c1 = lerp(float3(0.05, 0.95, 0.62), float3(0.28, 0.45, 0.98), fi * 0.45 + saturate(height * 2.2));
        col += c1 * band * rays * (0.48 - fi * 0.08) * (1.0 + uBass * 0.35);
    }

    // Distant mountain silhouette
    float mtn = 0.78 + sin(p.x * 2.1 + 1.3) * 0.06 + fbm(float2(p.x * 3.5, 4.2)) * 0.11;
    if (uv.y > mtn) {
        col = lerp(float3(0.01, 0.018, 0.03), col * 0.16, exp(-(uv.y - mtn) * 14.0));
    }
    return col;
}

// 1: Synthwave Grid
float3 shaderSynthwave(float2 uv, float2 p, float t, float2 m) {
    float horizon = 0.54 + m.y * 0.04;
    float3 col = float3(0.03, 0.01, 0.07);
    if (uv.y < horizon) {
        float h = saturate(uv.y / horizon);
        col = lerp(float3(0.04, 0.01, 0.11), float3(0.32, 0.04, 0.28), pow(h, 2.2));
        // Stars
        float2 sg = uv * float2(120.0, 60.0);
        float r = hash21(floor(sg));
        if (r > 0.97) {
            float d = length(frac(sg) - 0.5);
            col += float3(1.0, 0.85, 1.0) * smoothstep(0.14, 0.0, d) * (1.0 - h) * (0.6 + 0.4 * sin(t * 2.5 + r * 50.0));
        }
        // Retro sun
        float2 sunPos = float2(0.0, horizon - 0.5 - 0.14);
        float2 sp = float2(p.x, (0.5 - uv.y) - 0.14 + (0.5 - horizon));
        float sd = length(sp);
        if (sd < 0.26) {
            float grad = saturate((sp.y + 0.26) / 0.52);
            float3 sunCol = lerp(float3(1.0, 0.14, 0.52), float3(1.0, 0.92, 0.28), grad);
            float stripe = step(0.18, frac((sp.y + 0.26) * 14.0 - t * 0.25)) + step(0.06, sp.y);
            col = lerp(col, sunCol, saturate(stripe));
        }
        col += float3(1.0, 0.25, 0.65) * exp(-sd * 5.2) * (0.45 + uBass * 0.35);

        // Horizon mountains
        float mtn = horizon - 0.02 - abs(sin(p.x * 2.8 + 0.5)) * 0.07 - fbm(float2(p.x * 4.0, 1.7)) * 0.08;
        if (uv.y > mtn) {
            col = float3(0.03, 0.008, 0.06);
        }
    } else {
        // Perspective moving grid
        float dy = max(uv.y - horizon, 0.004);
        float z = 0.28 / dy;
        float gx = p.x * z * 1.65;
        float gz = z + t * 2.8;
        float lineX = smoothstep(0.055, 0.0, abs(frac(gx) - 0.5) * 2.0 > 0.94 ? 0.0 : abs(frac(gx + 0.5) - 0.5));
        float lineZ = smoothstep(0.065, 0.0, abs(frac(gz + 0.5) - 0.5));
        float grid = max(lineX, lineZ);
        float fade = exp(-z * 0.12);
        col = lerp(float3(0.025, 0.008, 0.06), float3(0.08, 0.015, 0.14), fade);
        float3 neon = lerp(float3(1.0, 0.14, 0.72), float3(0.08, 0.92, 1.0), saturate(sin(p.x * 1.5) * 0.5 + 0.5));
        col += neon * grid * fade * (1.2 + uBass * 0.5);
    }
    // Horizon glow line
    col += float3(1.0, 0.28, 0.78) * exp(-abs(uv.y - horizon) * 32.0) * 0.75;
    return col;
}

// 2: Cosmic Nebula & Starfield
float3 shaderNebula(float2 uv, float2 p, float t, float2 m) {
    float2 q = p + m * 0.2;
    float n1 = fbm(q * 1.45 + float2(t * 0.035, -t * 0.02));
    float n2 = fbm(q * 2.35 - float2(n1 * 1.2, t * 0.025));
    float n3 = fbm(q * 3.1 + float2(n2 * 0.9, n1 * 0.7));

    float3 col = float3(0.012, 0.01, 0.032);
    col += float3(0.28, 0.08, 0.55) * pow(n1, 1.6) * 0.9;
    col += float3(0.06, 0.42, 0.85) * pow(n2, 2.0) * 0.85;
    col += float3(0.95, 0.32, 0.58) * pow(max(n3 - 0.32, 0.0001), 2.2) * (1.2 + uBass * 0.5);

    // 3-layer parallax stars
    for (int i = 0; i < 3; i++) {
        float fi = (float)i + 1.0;
        float2 st = (p + m * (0.04 * fi)) * (18.0 * fi) + float2(t * 0.04 * fi, t * 0.015 * fi);
        float2 id = floor(st);
        float2 gv = frac(st) - 0.5;
        float r = hash21(id + fi * 13.7);
        if (r > 0.90) {
            float tw = 0.55 + 0.45 * sin(t * (1.5 + r * 3.0) + r * 50.0);
            float d = length(gv - (float2(hash21(id + 4.1), hash21(id + 8.3)) - 0.5) * 0.6);
            float3 sc = lerp(float3(0.85, 0.9, 1.0), float3(1.0, 0.78, 0.62), hash21(id + 1.9));
            col += sc * smoothstep(0.16, 0.0, d) * tw * (0.65 / fi + 0.35);
        }
    }
    return col;
}

// 3: Liquid Silk Waves
float3 shaderLiquidSilk(float2 uv, float2 p, float t, float2 m) {
    float2 q = p * 1.4 + m * 0.25;
    float3 col = float3(0.02, 0.03, 0.06);
    float acc = 0.0;
    for (int i = 1; i <= 5; i++) {
        float fi = (float)i;
        q.x += 0.38 / fi * sin(fi * q.y + t * 0.55 + 0.3 * fi);
        q.y += 0.34 / fi * cos(fi * q.x + t * 0.42 + 0.5 * fi);
        acc += abs(sin(q.x + q.y));
    }
    float phase = acc * 0.65 + t * 0.25;
    float3 wave = 0.5 + 0.5 * cos(phase + float3(0.0, 2.05, 4.1));
    float sheen = pow(saturate(sin(q.x * 2.1 - q.y * 1.7) * 0.5 + 0.5), 5.0);
    col = lerp(float3(0.025, 0.03, 0.08), wave * 0.78, 0.82);
    col += float3(0.88, 0.95, 1.0) * sheen * (0.28 + uBass * 0.25);
    return col;
}

// 4: Matrix Digital Rain
float3 shaderMatrix(float2 uv, float2 p, float t, float2 m) {
    float3 col = float3(0.004, 0.014, 0.008);
    float cols = 72.0;
    float rows = 38.0;

    for (int layer = 0; layer < 2; layer++) {
        float fl = (float)layer;
        float sc = (layer == 0) ? 1.0 : 0.65;
        float2 grid = float2(uv.x * cols * sc + fl * 17.3, uv.y * rows * sc);
        float2 cell = floor(grid);
        float2 f = frac(grid);

        float speed = 0.45 + hash21(float2(cell.x, fl * 9.1)) * 0.85;
        float offset = hash21(float2(cell.x + 5.7, fl * 3.3)) * 40.0;
        float dropY = frac((uv.y - (t * speed * (0.55 + fl * 0.25) + offset)) * (0.9 + fl * 0.3));
        float trail = pow(1.0 - dropY, 4.5 + fl * 1.5);
        float head = smoothstep(0.045, 0.0, dropY);

        // Pseudo-glyph block flicker
        float tick = floor(t * (6.0 + hash21(cell) * 5.0));
        float gHash = hash21(cell + float2(tick, fl * 12.0));
        float glyph = step(0.18, abs(f.x - 0.5) < 0.32 && abs(f.y - 0.5) < 0.36 ? gHash : 0.0);

        float3 green = float3(0.08, 0.92, 0.36) * trail * glyph * (0.8 - fl * 0.3);
        float3 tip = float3(0.78, 1.0, 0.85) * head * glyph * (0.95 - fl * 0.35);
        col += green + tip;
    }
    return col * (1.0 + uBass * 0.25);
}

// 5: Fireflies Bokeh
float3 shaderFireflies(float2 uv, float2 p, float t, float2 m) {
    float3 col = lerp(float3(0.018, 0.025, 0.055), float3(0.045, 0.032, 0.022), uv.y);
    for (int i = 0; i < 28; i++) {
        float fi = (float)i;
        float r1 = hash21(float2(fi * 1.37, 2.91));
        float r2 = hash21(float2(fi * 3.13, 7.41));
        float r3 = hash21(float2(fi * 5.23, 1.17));
        float2 pos = float2(
            sin(t * (0.14 + r1 * 0.16) + r2 * 6.28) * 0.88 + m.x * (0.04 + r3 * 0.12),
            cos(t * (0.11 + r2 * 0.18) + r1 * 6.28) * 0.44 + m.y * (0.03 + r3 * 0.08)
        );
        float d = length(p - pos);
        float rad = 0.025 + r3 * 0.085;
        float glow = exp(-d * d / (rad * rad * 0.35));
        float pulse = 0.55 + 0.45 * sin(t * (1.1 + r3 * 2.2) + fi);
        float3 fc = lerp(float3(1.0, 0.68, 0.18), float3(1.0, 0.38, 0.12), r1);
        col += fc * glow * pulse * (0.28 + 0.22 * (1.0 - r3)) * (1.0 + uBass * 0.35);
    }
    return col;
}

// 6: Rust Forge (Signature RustWall Theme)
float3 shaderRustForge(float2 uv, float2 p, float t, float2 m) {
    float2 q = p - m * 0.06;
    float d = length(q);
    float ang = atan2(q.y, q.x);

    // Warm furnace ambient backdrop
    float3 col = lerp(float3(0.032, 0.022, 0.026), float3(0.012, 0.012, 0.018), saturate(d * 1.15));
    col += float3(0.45, 0.13, 0.03) * exp(-d * 2.1) * (0.48 + uBass * 0.45);

    // Rotating subtle industrial Rust gear ring silhouette
    float rotAng = ang + t * 0.14;
    float teeth = 0.5 + 0.5 * cos(rotAng * 32.0);
    float rOuter = 0.34 + smoothstep(0.35, 0.72, teeth) * 0.036;
    float gearRing = smoothstep(rOuter + 0.008, rOuter - 0.004, d) * smoothstep(0.245, 0.258, d);
    float gearRim = exp(-abs(d - rOuter) * 95.0) * 0.6 + exp(-abs(d - 0.252) * 110.0) * 0.45;
    col += float3(0.95, 0.35, 0.12) * (gearRing * 0.14 + gearRim * (0.35 + uBass * 0.35));

    // Counter-rotating inner precision ring
    float ring2 = exp(-abs(d - (0.19 + 0.006 * sin(ang * 5.0 - t * 0.5))) * 140.0);
    col += float3(1.0, 0.58, 0.24) * ring2 * 0.28;

    // 5 subtle rivet nodes around inner ring
    for (int r = 0; r < 5; r++) {
        float ra = -PI * 0.5 + (float)r * (2.0 * PI / 5.0) - t * 0.14;
        float2 rp = float2(cos(ra), sin(ra)) * 0.252;
        float rd = length(q - rp);
        col += float3(1.0, 0.48, 0.18) * exp(-rd * 55.0) * 0.42;
    }

    // Rising glowing forge embers
    for (int i = 0; i < 32; i++) {
        float fi = (float)i;
        float rx = hash21(float2(fi * 2.13, 4.7)) * 2.0 - 1.0;
        float sp = 0.08 + hash21(float2(fi * 4.3, 1.9)) * 0.18;
        float ey = 0.62 - frac(t * sp + hash21(float2(fi, 8.2))) * 1.24;
        float ex = rx * (uRes.x / max(uRes.y, 1.0)) * 0.55 + sin(t * 0.9 + fi) * 0.06;
        float ed = length(p - float2(ex, ey));
        float ember = exp(-ed * (55.0 + hash21(float2(fi, 3.1)) * 45.0));
        col += float3(1.0, 0.44 + 0.25 * hash21(float2(fi, 6.4)), 0.1) * ember * (0.65 + uBass * 0.5);
    }

    return col;
}

// 7: Audio Spectrum Wave
float3 shaderAudioSpectrum(float2 uv, float2 p, float t, float2 m) {
    float3 col = float3(0.018, 0.016, 0.032);
    float d = length(p);
    float a = atan2(p.y, p.x);

    // Subtle background radial glow driven by bass
    col += float3(0.92, 0.28, 0.12) * exp(-d * 2.6) * (0.28 + uBass * 0.75);
    col += float3(0.14, 0.48, 0.95) * exp(-abs(d - 0.35) * 4.5) * (0.18 + uAudioLevel * 0.5);

    // Circular audio ring
    float ringBand = sampleBand(abs(a) / PI);
    float rad = 0.21 + uBass * 0.045 + ringBand * 0.16;
    float ringGlow = exp(-abs(d - rad) * 60.0);
    float3 ringCol = lerp(float3(1.0, 0.42, 0.14), float3(0.18, 0.85, 1.0), abs(a) / PI);
    col += ringCol * ringGlow * (0.95 + uAudioLevel * 0.6);

    // Dual harmonic bottom waves
    for (int i = 0; i < 3; i++) {
        float fi = (float)i;
        float band = sampleBand(uv.x);
        float w = sin(p.x * (5.0 + fi * 2.2) + t * (1.2 + fi * 0.4)) * (0.04 + band * 0.14 + uBass * 0.05);
        float yOff = 0.72 - uv.y + w + (fi - 1.0) * 0.025;
        float g = exp(-abs(yOff) * (48.0 - fi * 8.0));
        float3 wc = lerp(float3(1.0, 0.36, 0.12), float3(0.25, 0.72, 1.0), fi * 0.5);
        col += wc * g * 0.52;
    }

    return col;
}

float3 sampleMedia(float2 uv, float t, float2 m) {
    float texAspect = uMedia.x / max(uMedia.y, 1.0);
    float scrAspect = uRes.x / max(uRes.y, 1.0);
    float2 muv = uv;

    if (uMedia.z < 0.5) {
        // Fill (cover)
        if (scrAspect > texAspect) {
            float scale = texAspect / scrAspect;
            muv.y = (uv.y - 0.5) * scale + 0.5;
        } else {
            float scale = scrAspect / texAspect;
            muv.x = (uv.x - 0.5) * scale + 0.5;
        }
    } else if (uMedia.z < 1.5) {
        // Fit (contain)
        if (scrAspect > texAspect) {
            float scale = scrAspect / texAspect;
            muv.x = (uv.x - 0.5) * scale + 0.5;
        } else {
            float scale = texAspect / scrAspect;
            muv.y = (uv.y - 0.5) * scale + 0.5;
        }
    } else if (uMedia.z > 2.5) {
        // Center (native pixel scale)
        muv = (uv - 0.5) * (uRes / max(uMedia.xy, 1.0)) + 0.5;
    }

    // Gentle Ken Burns slow zoom + pan
    if (uMedia.w > 0.5 && uMedia.z < 0.5) {
        float zoom = 1.055 + 0.045 * sin(t * 0.16);
        float2 pan = float2(sin(t * 0.11), cos(t * 0.09)) * 0.018;
        muv = (muv - 0.5) / zoom + 0.5 + pan;
    }

    if (uFlags.x > 0.5 && uMedia.z < 0.5) {
        muv += (m - 0.5) * 0.015;
    }

    if (muv.x < 0.0 || muv.x > 1.0 || muv.y < 0.0 || muv.y > 1.0) {
        return float3(0.02, 0.02, 0.03);
    }
    return tex0.Sample(smp0, muv).rgb;
}

float4 main(float4 pos : SV_POSITION, float2 uv : TEXCOORD0) : SV_TARGET {
    float aspect = uRes.x / max(uRes.y, 1.0);
    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    p.y = -p.y;
    float2 m = (uFlags.x > 0.5) ? (uMouse - 0.5) : float2(0.0, 0.0);

    float3 col;
    if (uMode == 0)      col = shaderAurora(uv, p, uTime, m);
    else if (uMode == 1) col = shaderSynthwave(uv, p, uTime, m);
    else if (uMode == 2) col = shaderNebula(uv, p, uTime, m);
    else if (uMode == 3) col = shaderLiquidSilk(uv, p, uTime, m);
    else if (uMode == 4) col = shaderMatrix(uv, p, uTime, m);
    else if (uMode == 5) col = shaderFireflies(uv, p, uTime, m);
    else if (uMode == 6) col = shaderRustForge(uv, p, uTime, m);
    else if (uMode == 7) col = shaderAudioSpectrum(uv, p, uTime, m);
    else                 col = sampleMedia(uv, uTime, uMouse);

    col = applyGrade(col);
    return float4(col, 1.0);
}
"#;
