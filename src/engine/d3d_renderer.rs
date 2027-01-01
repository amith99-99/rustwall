use crate::config::{AppConfig, AudioVizStyle, ClockStyle, CornerPosition, FitMode};
use crate::discover::WeatherInfo;
use crate::engine::audio::{AudioSnapshot, NUM_BANDS};
use crate::engine::image_loader::{self, LoadedMedia};
use crate::engine::media_info::NowPlaying;
use crate::engine::shaders;
use crate::engine::sysmon::SysStats;
use std::path::Path;
use std::time::Duration;
use windows::core::{w, Interface, PCSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDeviceAndSwapChain, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_WRITE_DISCARD,
    D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISurface, IDXGISwapChain, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[repr(C)]
#[derive(Clone, Copy)]
struct ShaderParams {
    res: [f32; 2],
    time: f32,
    mode: u32,
    mouse: [f32; 2],
    bass: f32,
    audio_level: f32,
    grade: [f32; 4],
    media: [f32; 4],
    flags: [f32; 4],
    bands: [[f32; 4]; 8],
}

pub struct WidgetFonts {
    _dwrite: Option<IDWriteFactory>,
    pub clock: Option<IDWriteTextFormat>,
    pub date: Option<IDWriteTextFormat>,
    pub stats: Option<IDWriteTextFormat>,
}

impl WidgetFonts {
    pub fn new(height: u32) -> Self {
        unsafe {
            let dwrite: Option<IDWriteFactory> =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok();
            let (clock, date, stats) = if let Some(ref dw) = dwrite {
                let scale = (height as f32 / 1080.0).clamp(0.75, 1.8);
                let fc = dw
                    .CreateTextFormat(
                        w!("Segoe UI Variable Display"),
                        None,
                        DWRITE_FONT_WEIGHT_LIGHT,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        68.0 * scale,
                        w!("en-US"),
                    )
                    .or_else(|_| {
                        dw.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            DWRITE_FONT_WEIGHT_LIGHT,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            68.0 * scale,
                            w!("en-US"),
                        )
                    })
                    .ok();
                let fd = dw
                    .CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        DWRITE_FONT_WEIGHT_MEDIUM,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        18.0 * scale,
                        w!("en-US"),
                    )
                    .ok();
                let fs = dw
                    .CreateTextFormat(
                        w!("Consolas"),
                        None,
                        DWRITE_FONT_WEIGHT_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        14.0 * scale,
                        w!("en-US"),
                    )
                    .ok();
                (fc, fd, fs)
            } else {
                (None, None, None)
            };
            Self {
                _dwrite: dwrite,
                clock,
                date,
                stats,
            }
        }
    }
}

pub struct D3DRenderer {
    width: u32,
    height: u32,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain,
    rtv: ID3D11RenderTargetView,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    // Direct2D / DirectWrite widget overlay
    d2d_rt: Option<ID2D1RenderTarget>,
    _d2d_factory: Option<ID2D1Factory>,
    fonts: WidgetFonts,
    // Media (Image / Animated GIF)
    media: Option<LoadedMedia>,
    media_frame_idx: usize,
    media_frame_elapsed: Duration,
    media_tex: Option<ID3D11Texture2D>,
    media_srv: Option<ID3D11ShaderResourceView>,
    fallback_srv: ID3D11ShaderResourceView,
}

fn compile_hlsl(source: &str, target: &str) -> Result<ID3DBlob, String> {
    let mut blob: Option<ID3DBlob> = None;
    let mut err: Option<ID3DBlob> = None;
    let target_c = std::ffi::CString::new(target).unwrap();
    let entry = std::ffi::CString::new("main").unwrap();
    let hr = unsafe {
        D3DCompile(
            source.as_ptr() as *const _,
            source.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry.as_ptr() as *const u8),
            PCSTR(target_c.as_ptr() as *const u8),
            0,
            0,
            &mut blob,
            Some(&mut err),
        )
    };
    if hr.is_err() {
        let msg = if let Some(e) = err {
            unsafe {
                let s = std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize());
                String::from_utf8_lossy(s).to_string()
            }
        } else {
            format!("{hr:?}")
        };
        return Err(msg);
    }
    blob.ok_or_else(|| "D3DCompile returned null blob".to_string())
}

impl D3DRenderer {
    pub fn new(hwnd: windows::Win32::Foundation::HWND, width: u32, height: u32) -> Result<Self, String> {
        let width = width.max(64);
        let height = height.max(64);
        unsafe {
            let mut sc_desc = DXGI_SWAP_CHAIN_DESC {
                BufferCount: 2,
                BufferDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_MODE_DESC {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    ..Default::default()
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                OutputWindow: hwnd,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Windowed: true.into(),
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };

            let levels = [
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            let mut swapchain: Option<IDXGISwapChain> = None;

            // Try hardware GPU with FLIP_DISCARD (modern Win10/11 DWM compositor)
            let mut res = D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&sc_desc),
                Some(&mut swapchain),
                Some(&mut device),
                None,
                Some(&mut context),
            );
            // Fallback to classic DISCARD on older drivers
            if res.is_err() {
                sc_desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
                res = D3D11CreateDeviceAndSwapChain(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&sc_desc),
                    Some(&mut swapchain),
                    Some(&mut device),
                    None,
                    Some(&mut context),
                );
            }
            if res.is_err() {
                D3D11CreateDeviceAndSwapChain(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&sc_desc),
                    Some(&mut swapchain),
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .map_err(|e| format!("D3D11 init failed: {e}"))?;
            }

            let device = device.ok_or("No D3D11 device")?;
            let context = context.ok_or("No D3D11 context")?;
            let swapchain = swapchain.ok_or("No DXGI swapchain")?;

            let backbuf: ID3D11Texture2D = swapchain.GetBuffer(0).map_err(|e| e.to_string())?;
            let mut rtv: Option<ID3D11RenderTargetView> = None;
            device
                .CreateRenderTargetView(&backbuf, None, Some(&mut rtv))
                .map_err(|e| e.to_string())?;
            let rtv = rtv.ok_or("No RTV")?;

            // Compile shaders
            let vs_blob = compile_hlsl(shaders::FULLSCREEN_VS, "vs_4_0")?;
            let ps_blob = compile_hlsl(shaders::WALLPAPER_PS, "ps_4_0")?;
            let mut vs: Option<ID3D11VertexShader> = None;
            let mut ps: Option<ID3D11PixelShader> = None;
            device
                .CreateVertexShader(
                    std::slice::from_raw_parts(vs_blob.GetBufferPointer() as *const u8, vs_blob.GetBufferSize()),
                    None,
                    Some(&mut vs),
                )
                .map_err(|e| e.to_string())?;
            device
                .CreatePixelShader(
                    std::slice::from_raw_parts(ps_blob.GetBufferPointer() as *const u8, ps_blob.GetBufferSize()),
                    None,
                    Some(&mut ps),
                )
                .map_err(|e| e.to_string())?;

            // Constant buffer
            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<ShaderParams>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cbuffer: Option<ID3D11Buffer> = None;
            device
                .CreateBuffer(&cb_desc, None, Some(&mut cbuffer))
                .map_err(|e| e.to_string())?;

            // Linear clamp sampler
            let smp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ..Default::default()
            };
            let mut sampler: Option<ID3D11SamplerState> = None;
            device
                .CreateSamplerState(&smp_desc, Some(&mut sampler))
                .map_err(|e| e.to_string())?;

            // 1x1 dark fallback texture so t0 is always validly bound
            let px: [u8; 4] = [10, 12, 18, 255];
            let fb_desc = D3D11_TEXTURE2D_DESC {
                Width: 1,
                Height: 1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let fb_data = D3D11_SUBRESOURCE_DATA {
                pSysMem: px.as_ptr() as *const _,
                SysMemPitch: 4,
                SysMemSlicePitch: 0,
            };
            let mut fb_tex: Option<ID3D11Texture2D> = None;
            device
                .CreateTexture2D(&fb_desc, Some(&fb_data), Some(&mut fb_tex))
                .map_err(|e| e.to_string())?;
            let mut fallback_srv: Option<ID3D11ShaderResourceView> = None;
            device
                .CreateShaderResourceView(&fb_tex.unwrap(), None, Some(&mut fallback_srv))
                .map_err(|e| e.to_string())?;

            // Initialize Direct2D + DirectWrite for razor-sharp desktop widgets
            let d2d_factory: Option<ID2D1Factory> =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
            let d2d_rt = if let Some(ref fac) = d2d_factory {
                if let Ok(dxgi_surf) = backbuf.cast::<IDXGISurface>() {
                    let props = D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        ..Default::default()
                    };
                    fac.CreateDxgiSurfaceRenderTarget(&dxgi_surf, &props).ok()
                } else {
                    None
                }
            } else {
                None
            };

            let fonts = WidgetFonts::new(height);

            Ok(Self {
                width,
                height,
                device,
                context,
                swapchain,
                rtv,
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                cbuffer: cbuffer.unwrap(),
                sampler: sampler.unwrap(),
                d2d_rt,
                _d2d_factory: d2d_factory,
                fonts,
                media: None,
                media_frame_idx: 0,
                media_frame_elapsed: Duration::ZERO,
                media_tex: None,
                media_srv: None,
                fallback_srv: fallback_srv.unwrap(),
            })
        }
    }

    pub fn clear_media(&mut self) {
        self.media = None;
        self.media_tex = None;
        self.media_srv = None;
        self.media_frame_idx = 0;
        self.media_frame_elapsed = Duration::ZERO;
    }

    pub fn load_media_file(&mut self, path: &Path) -> Result<(), String> {
        let loaded = image_loader::load_image_or_gif(path)?;
        self.upload_frame(loaded.width, loaded.height, &loaded.frames[0].rgba)?;
        self.media = Some(loaded);
        self.media_frame_idx = 0;
        self.media_frame_elapsed = Duration::ZERO;
        Ok(())
    }

    fn upload_frame(&mut self, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
        unsafe {
            // Reuse existing texture if dimensions match (huge RAM & GC win for GIFs!)
            if let Some(ref tex) = self.media_tex {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut desc);
                if desc.Width == w && desc.Height == h {
                    self.context.UpdateSubresource(
                        tex,
                        0,
                        None,
                        rgba.as_ptr() as *const _,
                        w * 4,
                        0,
                    );
                    return Ok(());
                }
            }

            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: rgba.as_ptr() as *const _,
                SysMemPitch: w * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
                .map_err(|e| e.to_string())?;
            let tex = tex.ok_or("null media tex")?;
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            self.device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| e.to_string())?;
            self.media_tex = Some(tex);
            self.media_srv = srv;
            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        shader_preset: Option<u32>,
        time: f32,
        dt: f32,
        mouse_nx: f32,
        mouse_ny: f32,
        cfg: &AppConfig,
        audio: &AudioSnapshot,
        stats: &SysStats,
        now_playing: &NowPlaying,
        weather: &WeatherInfo,
    ) {
        // Advance animated GIF frame if applicable
        if shader_preset.is_none() {
            let next_upload = if let Some(ref mut media) = self.media {
                if media.frames.len() > 1 {
                    self.media_frame_elapsed += Duration::from_secs_f32(dt * cfg.visual.speed);
                    let delay = media.frames[self.media_frame_idx].delay;
                    if self.media_frame_elapsed >= delay {
                        self.media_frame_elapsed = Duration::ZERO;
                        self.media_frame_idx = (self.media_frame_idx + 1) % media.frames.len();
                        let f = &media.frames[self.media_frame_idx];
                        Some((f.width, f.height, f.rgba.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            if let Some((w, h, rgba)) = next_upload {
                let _ = self.upload_frame(w, h, &rgba);
            }
        }

        let (mw, mh) = self
            .media
            .as_ref()
            .map(|m| (m.width as f32, m.height as f32))
            .unwrap_or((1.0, 1.0));
        let fit_id = match cfg.visual.fit_mode {
            FitMode::Fill => 0.0,
            FitMode::Fit => 1.0,
            FitMode::Stretch => 2.0,
            FitMode::Center => 3.0,
        };

        let mut bands = [[0.0f32; 4]; 8];
        for i in 0..NUM_BANDS {
            bands[i >> 2][i & 3] = audio.bands[i];
        }

        let params = ShaderParams {
            res: [self.width as f32, self.height as f32],
            time,
            mode: shader_preset.unwrap_or(8),
            mouse: [mouse_nx, mouse_ny],
            bass: audio.bass,
            audio_level: audio.level,
            grade: [
                cfg.visual.brightness,
                cfg.visual.contrast,
                cfg.visual.saturation,
                cfg.visual.hue_shift,
            ],
            media: [
                mw,
                mh,
                fit_id,
                if cfg.visual.ken_burns { 1.0 } else { 0.0 },
            ],
            flags: [if cfg.visual.parallax { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            bands,
        };

        unsafe {
            // Upload constant buffer
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .is_ok()
            {
                std::ptr::copy_nonoverlapping(
                    &params as *const ShaderParams as *const u8,
                    mapped.pData as *mut u8,
                    std::mem::size_of::<ShaderParams>(),
                );
                self.context.Unmap(&self.cbuffer, 0);
            }

            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.context.RSSetViewports(Some(&[vp]));
            self.context.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let srv = self.media_srv.as_ref().unwrap_or(&self.fallback_srv);
            self.context.PSSetShaderResources(0, Some(&[Some(srv.clone())]));
            self.context.Draw(3, 0);
            // Release D3D11 RTV binding before Direct2D draws on the shared DXGI backbuffer
            self.context.OMSetRenderTargets(None, None);

            // Render crisp Direct2D/DirectWrite overlay widgets
            let wg = &cfg.widgets;
            if wg.show_clock
                || wg.show_analog_clock
                || wg.show_system_stats
                || wg.show_battery
                || wg.show_calendar
                || wg.show_now_playing
                || wg.show_greeting
                || wg.show_weather
                || wg.music_mode
                || wg.show_audio_bars
            {
                self.render_widgets(cfg, audio, stats, now_playing, weather);
            }

            let hr = self.swapchain.Present(1, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0));
            if hr.is_err() {
                crate::engine::log_line(&format!("Present failed: {:?}", hr));
            }
        }
    }

    unsafe fn render_widgets(
        &self,
        cfg: &AppConfig,
        audio: &AudioSnapshot,
        stats: &SysStats,
        now_playing: &NowPlaying,
        weather: &WeatherInfo,
    ) {
        let Some(ref rt) = self.d2d_rt else {
            return;
        };
        rt.BeginDraw();
        draw_widgets(
            rt,
            self.width as f32,
            self.height as f32,
            &self.fonts,
            cfg,
            audio,
            stats,
            now_playing,
            weather,
        );
        let _ = rt.EndDraw(None, None);
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_widgets(
    rt: &ID2D1RenderTarget,
    w: f32,
    h: f32,
    fonts: &WidgetFonts,
    cfg: &AppConfig,
    audio: &AudioSnapshot,
    stats: &SysStats,
    now_playing: &NowPlaying,
    weather: &WeatherInfo,
) {
    let wg = &cfg.widgets;
    let user_scale = wg.widget_scale.clamp(0.6, 1.8);
    let scale = (h / 1080.0).clamp(0.75, 1.8) * user_scale;
    let alpha = wg.widget_opacity.clamp(0.2, 1.0);
    let pad = (h * 0.048).clamp(32.0, 72.0);
    let ac = wg.audio_bar_color;
    let st = GetLocalTime();

    let col_rgba = |r: f32, g: f32, b: f32, a: f32| D2D1_COLOR_F { r, g, b, a };
    let draw_txt = |text: &str,
                    fmt: &IDWriteTextFormat,
                    rect: D2D_RECT_F,
                    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush| {
        let wide: Vec<u16> = text.encode_utf16().collect();
        rt.DrawText(
            &wide,
            fmt,
            &rect,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    };
    let resolve_pos = |key: &str, fallback: CornerPosition, bw: f32, bh: f32, bottom_extra: f32| -> (f32, f32) {
        if let Some(p) = wg.custom_positions.get(key) {
            let x = (p[0].clamp(0.0, 1.0) * (w - bw).max(0.0)).clamp(0.0, (w - bw).max(0.0));
            let y = (p[1].clamp(0.0, 1.0) * (h - bh).max(0.0)).clamp(0.0, (h - bh).max(0.0));
            return (x, y);
        }
        match fallback {
            CornerPosition::TopLeft => (pad, pad),
            CornerPosition::TopRight => (w - pad - bw, pad),
            CornerPosition::BottomLeft => (pad, h - pad - bh - bottom_extra),
            CornerPosition::BottomRight => (w - pad - bw, h - pad - bh - bottom_extra),
            CornerPosition::Center => ((w - bw) * 0.5, (h - bh) * 0.36),
        }
    };

    let white = rt.CreateSolidColorBrush(&col_rgba(0.98, 0.98, 1.0, alpha), None);
    let dim = rt.CreateSolidColorBrush(&col_rgba(0.84, 0.87, 0.94, alpha * 0.72), None);
    let glass = rt.CreateSolidColorBrush(&col_rgba(0.05, 0.06, 0.09, alpha * 0.54), None);
    let border = rt.CreateSolidColorBrush(&col_rgba(1.0, 1.0, 1.0, alpha * 0.16), None);
    let track = rt.CreateSolidColorBrush(&col_rgba(1.0, 1.0, 1.0, alpha * 0.12), None);
    let accent = rt.CreateSolidColorBrush(&col_rgba(ac[0], ac[1], ac[2], alpha * 0.95), None);
    let accent_soft = rt.CreateSolidColorBrush(&col_rgba(ac[0], ac[1], ac[2], alpha * 0.28), None);
    let shadow = rt.CreateSolidColorBrush(&col_rgba(0.0, 0.0, 0.0, alpha * 0.52), None);
    let green = rt.CreateSolidColorBrush(&col_rgba(0.20, 0.84, 0.29, alpha * 0.95), None);
    let amber = rt.CreateSolidColorBrush(&col_rgba(1.0, 0.68, 0.16, alpha * 0.95), None);
    let red = rt.CreateSolidColorBrush(&col_rgba(1.0, 0.27, 0.23, alpha * 0.95), None);

    let bottom_reserve = if wg.show_audio_bars { 68.0 * scale } else { 0.0 };

    // ── 1. Digital Clock + Date + Optional Greeting (Minimal / GlassCard / NeonGlow) ──
    if wg.show_clock || wg.show_greeting {
        if let (
            Some(ref fc),
            Some(ref fd),
            Ok(ref wb),
            Ok(ref db),
            Ok(ref gb),
            Ok(ref br),
            Ok(ref ab),
            Ok(ref asb),
            Ok(ref sb),
        ) = (
            &fonts.clock,
            &fonts.date,
            &white,
            &dim,
            &glass,
            &border,
            &accent,
            &accent_soft,
            &shadow,
        ) {
            let time_str = if wg.clock_24h {
                if wg.show_seconds {
                    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
                } else {
                    format!("{:02}:{:02}", st.wHour, st.wMinute)
                }
            } else {
                let h12 = match st.wHour % 12 {
                    0 => 12,
                    x => x,
                };
                let ap = if st.wHour >= 12 { "PM" } else { "AM" };
                if wg.show_seconds {
                    format!("{:02}:{:02}:{:02} {}", h12, st.wMinute, st.wSecond, ap)
                } else {
                    format!("{:02}:{:02} {}", h12, st.wMinute, ap)
                }
            };
            let months = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            let dow = days.get(st.wDayOfWeek as usize).copied().unwrap_or("");
            let mon = months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("");
            let date_str = format!("{}, {:02} {} {}", dow, st.wDay, mon, st.wYear);

            let box_w = if wg.show_seconds { 430.0 * scale } else { 360.0 * scale };
            let box_h = (if wg.show_greeting { 142.0 } else { 116.0 }) * scale;
            let (x, y) = resolve_pos("clock", wg.clock_position, box_w, box_h, bottom_reserve);
            let align = match wg.clock_position {
                CornerPosition::TopLeft | CornerPosition::BottomLeft => DWRITE_TEXT_ALIGNMENT_LEADING,
                CornerPosition::TopRight | CornerPosition::BottomRight => DWRITE_TEXT_ALIGNMENT_TRAILING,
                CornerPosition::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            };
            let _ = fc.SetTextAlignment(align);
            let _ = fd.SetTextAlignment(align);

            let pad_in = if wg.clock_style == ClockStyle::GlassCard || wg.clock_style == ClockStyle::NixieTube { 18.0 * scale } else { 0.0 };
            if wg.clock_style == ClockStyle::GlassCard || wg.clock_style == ClockStyle::NixieTube {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x - pad_in,
                        top: y - 10.0 * scale,
                        right: x + box_w + pad_in,
                        bottom: y + box_h + 6.0 * scale,
                    },
                    radiusX: 18.0 * scale,
                    radiusY: 18.0 * scale,
                };
                rt.FillRoundedRectangle(&rr, gb);
                rt.DrawRoundedRectangle(&rr, if wg.clock_style == ClockStyle::NixieTube { ab } else { br }, 1.2, None);
            }

            if wg.show_clock {
                let trect = D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + box_w,
                    bottom: y + 80.0 * scale,
                };
                if wg.clock_style == ClockStyle::NixieTube {
                    let nixie_core = rt.CreateSolidColorBrush(&col_rgba(1.0, 0.56, 0.14, alpha), None);
                    let nixie_glow = rt.CreateSolidColorBrush(&col_rgba(1.0, 0.36, 0.05, alpha * 0.34), None);
                    if let (Ok(ref nc), Ok(ref ng)) = (nixie_core, nixie_glow) {
                        for (ox, oy) in [(-3.0, 0.0), (3.0, 0.0), (0.0, -3.0), (0.0, 3.0), (-2.0, -2.0), (2.0, 2.0)] {
                            draw_txt(
                                &time_str,
                                fc,
                                D2D_RECT_F {
                                    left: trect.left + ox * scale,
                                    top: trect.top + oy * scale,
                                    right: trect.right + ox * scale,
                                    bottom: trect.bottom + oy * scale,
                                },
                                ng,
                            );
                        }
                        draw_txt(&time_str, fc, trect, nc);
                    }
                } else if wg.clock_style == ClockStyle::NeonGlow {
                    for (ox, oy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                        draw_txt(
                            &time_str,
                            fc,
                            D2D_RECT_F {
                                left: trect.left + ox * scale,
                                top: trect.top + oy * scale,
                                right: trect.right + ox * scale,
                                bottom: trect.bottom + oy * scale,
                            },
                            asb,
                        );
                    }
                    draw_txt(&time_str, fc, trect, ab);
                } else {
                    draw_txt(
                        &time_str,
                        fc,
                        D2D_RECT_F {
                            left: trect.left + 2.0,
                            top: trect.top + 2.0,
                            right: trect.right + 2.0,
                            bottom: trect.bottom + 2.0,
                        },
                        sb,
                    );
                    draw_txt(&time_str, fc, trect, wb);
                }

                if wg.show_date {
                    draw_txt(
                        &date_str,
                        fd,
                        D2D_RECT_F {
                            left: x,
                            top: y + 78.0 * scale,
                            right: x + box_w,
                            bottom: y + 108.0 * scale,
                        },
                        db,
                    );
                }
            }

            if wg.show_greeting {
                let greet = match st.wHour {
                    5..=11 => "Good Morning",
                    12..=16 => "Good Afternoon",
                    17..=21 => "Good Evening",
                    _ => "Good Night",
                };
                let msg = if wg.greeting_name.trim().is_empty() {
                    greet.to_string()
                } else {
                    format!("{}, {}", greet, wg.greeting_name.trim())
                };
                let gy = if wg.show_clock { y + 106.0 * scale } else { y + 8.0 * scale };
                draw_txt(
                    &msg,
                    fd,
                    D2D_RECT_F {
                        left: x,
                        top: gy,
                        right: x + box_w,
                        bottom: gy + 28.0 * scale,
                    },
                    ab,
                );
            }
        }
    }

    // ── 2. Minimalist Analog Clock (Apple Watch / macOS inspired) ──
    if wg.show_analog_clock {
        if let (Ok(ref wb), Ok(ref gb), Ok(ref br), Ok(ref ab)) =
            (&white, &glass, &border, &accent)
        {
            let d = 166.0 * scale;
            let (x, y) = resolve_pos("analog", wg.analog_position, d, d, bottom_reserve);
            let cx = x + d * 0.5;
            let cy = y + d * 0.5;
            let r = d * 0.48;
            let dial = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            };
            rt.FillEllipse(&dial, gb);
            rt.DrawEllipse(&dial, br, 1.5 * scale, None);

            for i in 0..12 {
                let a = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let major = i % 3 == 0;
                let r_in = r * if major { 0.78 } else { 0.85 };
                let r_out = r * 0.92;
                rt.DrawLine(
                    D2D_POINT_2F { x: cx + a.cos() * r_in, y: cy + a.sin() * r_in },
                    D2D_POINT_2F { x: cx + a.cos() * r_out, y: cy + a.sin() * r_out },
                    if major { wb } else { br },
                    (if major { 2.6 } else { 1.4 }) * scale,
                    None,
                );
            }

            let sec = st.wSecond as f32 + (st.wMilliseconds as f32 / 1000.0);
            let min = st.wMinute as f32 + sec / 60.0;
            let hr = (st.wHour % 12) as f32 + min / 60.0;

            let ha = (hr / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let ma = (min / 60.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let sa = (sec / 60.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;

            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy },
                D2D_POINT_2F { x: cx + ha.cos() * r * 0.48, y: cy + ha.sin() * r * 0.48 },
                wb,
                4.0 * scale,
                None,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx, y: cy },
                D2D_POINT_2F { x: cx + ma.cos() * r * 0.70, y: cy + ma.sin() * r * 0.70 },
                wb,
                2.6 * scale,
                None,
            );
            rt.DrawLine(
                D2D_POINT_2F { x: cx - sa.cos() * r * 0.14, y: cy - sa.sin() * r * 0.14 },
                D2D_POINT_2F { x: cx + sa.cos() * r * 0.78, y: cy + sa.sin() * r * 0.78 },
                ab,
                1.6 * scale,
                None,
            );
            let dot = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: 4.0 * scale,
                radiusY: 4.0 * scale,
            };
            rt.FillEllipse(&dot, ab);
        }
    }

    // ── 3. System Stats Glass Card (CPU % & RAM % with Live Progress Bars) ──
    if wg.show_system_stats {
        if let (
            Some(ref fs),
            Ok(ref wb),
            Ok(ref db),
            Ok(ref gb),
            Ok(ref br),
            Ok(ref tr),
            Ok(ref ab),
            Ok(ref gr),
            Ok(ref am),
            Ok(ref rd),
        ) = (
            &fonts.stats,
            &white,
            &dim,
            &glass,
            &border,
            &track,
            &accent,
            &green,
            &amber,
            &red,
        ) {
            let cw = 264.0 * scale;
            let ch = 84.0 * scale;
            let (x, y) = resolve_pos("stats", wg.stats_position, cw, ch, bottom_reserve);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch },
                radiusX: 14.0 * scale,
                radiusY: 14.0 * scale,
            };
            rt.FillRoundedRectangle(&rr, gb);
            rt.DrawRoundedRectangle(&rr, br, 1.0, None);

            let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let pad_x = 14.0 * scale;
            let bar_w = cw - pad_x * 2.0;
            let bar_h = 6.0 * scale;

            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            draw_txt("CPU", fs, D2D_RECT_F { left: x + pad_x, top: y + 10.0 * scale, right: x + cw * 0.5, bottom: y + 28.0 * scale }, db);
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            draw_txt(&format!("{:.0}%", stats.cpu_percent), fs, D2D_RECT_F { left: x + cw * 0.5, top: y + 10.0 * scale, right: x + cw - pad_x, bottom: y + 28.0 * scale }, wb);
            let cpu_tr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x + pad_x, top: y + 31.0 * scale, right: x + pad_x + bar_w, bottom: y + 31.0 * scale + bar_h },
                radiusX: 3.0 * scale, radiusY: 3.0 * scale,
            };
            rt.FillRoundedRectangle(&cpu_tr, tr);
            let cpu_fill_w = (bar_w * (stats.cpu_percent / 100.0).clamp(0.03, 1.0)).max(6.0 * scale);
            let cpu_brush = if stats.cpu_percent > 85.0 { rd } else if stats.cpu_percent > 60.0 { am } else { ab };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: cpu_tr.rect.left, top: cpu_tr.rect.top, right: cpu_tr.rect.left + cpu_fill_w, bottom: cpu_tr.rect.bottom },
                    radiusX: 3.0 * scale, radiusY: 3.0 * scale,
                },
                cpu_brush,
            );

            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            draw_txt("RAM", fs, D2D_RECT_F { left: x + pad_x, top: y + 46.0 * scale, right: x + cw * 0.5, bottom: y + 64.0 * scale }, db);
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            draw_txt(
                &format!("{:.0}%  ({:.1}/{:.0}G)", stats.ram_percent, stats.ram_used_gb, stats.ram_total_gb),
                fs,
                D2D_RECT_F { left: x + cw * 0.35, top: y + 46.0 * scale, right: x + cw - pad_x, bottom: y + 64.0 * scale },
                wb,
            );
            let ram_tr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x + pad_x, top: y + 67.0 * scale, right: x + pad_x + bar_w, bottom: y + 67.0 * scale + bar_h },
                radiusX: 3.0 * scale, radiusY: 3.0 * scale,
            };
            rt.FillRoundedRectangle(&ram_tr, tr);
            let ram_fill_w = (bar_w * (stats.ram_percent / 100.0).clamp(0.03, 1.0)).max(6.0 * scale);
            let ram_brush = if stats.ram_percent > 85.0 { rd } else if stats.ram_percent > 65.0 { am } else { gr };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: ram_tr.rect.left, top: ram_tr.rect.top, right: ram_tr.rect.left + ram_fill_w, bottom: ram_tr.rect.bottom },
                    radiusX: 3.0 * scale, radiusY: 3.0 * scale,
                },
                ram_brush,
            );
        }
    }

    // ── 4. Battery & Power Glass Pill ──
    if wg.show_battery {
        if let (Some(ref fs), Ok(ref wb), Ok(ref db), Ok(ref gb), Ok(ref br), Ok(ref gr), Ok(ref am), Ok(ref rd)) =
            (&fonts.stats, &white, &dim, &glass, &border, &green, &amber, &red)
        {
            let pw = 210.0 * scale;
            let ph = 42.0 * scale;
            let (x, y) = resolve_pos("battery", wg.battery_position, pw, ph, bottom_reserve);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x, top: y, right: x + pw, bottom: y + ph },
                radiusX: 12.0 * scale, radiusY: 12.0 * scale,
            };
            rt.FillRoundedRectangle(&rr, gb);
            rt.DrawRoundedRectangle(&rr, br, 1.0, None);

            let bx = x + 14.0 * scale;
            let by = y + 13.0 * scale;
            let bw = 28.0 * scale;
            let bh = 16.0 * scale;
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: by + bh },
                radiusX: 3.0 * scale, radiusY: 3.0 * scale,
            };
            rt.DrawRoundedRectangle(&body, db, 1.3 * scale, None);
            rt.FillRectangle(
                &D2D_RECT_F { left: bx + bw + 1.5 * scale, top: by + 4.5 * scale, right: bx + bw + 4.0 * scale, bottom: by + bh - 4.5 * scale },
                db,
            );
            let pct = if stats.has_battery { stats.battery_pct } else { 100 };
            let fbrush = if stats.charging || pct > 45 { gr } else if pct > 20 { am } else { rd };
            let fw = ((bw - 5.0 * scale) * (pct as f32 / 100.0)).max(3.0 * scale);
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: bx + 2.5 * scale, top: by + 2.5 * scale, right: bx + 2.5 * scale + fw, bottom: by + bh - 2.5 * scale },
                    radiusX: 1.5 * scale, radiusY: 1.5 * scale,
                },
                fbrush,
            );

            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let txt = if !stats.has_battery {
                "AC POWER".to_string()
            } else if stats.charging {
                format!("{}%  ⚡ CHARGING", stats.battery_pct)
            } else if stats.on_ac {
                format!("{}%  PLUGGED", stats.battery_pct)
            } else {
                format!("{}%  BATTERY", stats.battery_pct)
            };
            draw_txt(
                &txt,
                fs,
                D2D_RECT_F { left: bx + bw + 12.0 * scale, top: y, right: x + pw - 10.0 * scale, bottom: y + ph },
                wb,
            );
        }
    }

    // ── 5. Mini Month Calendar Card (Today highlighted in Rust orange!) ──
    if wg.show_calendar {
        if let (Some(ref fs), Ok(ref wb), Ok(ref db), Ok(ref gb), Ok(ref br), Ok(ref ab)) =
            (&fonts.stats, &white, &dim, &glass, &border, &accent)
        {
            let cw = 250.0 * scale;
            let ch = 196.0 * scale;
            let (x, y) = resolve_pos("calendar", wg.calendar_position, cw, ch, bottom_reserve);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x, top: y, right: x + cw, bottom: y + ch },
                radiusX: 16.0 * scale, radiusY: 16.0 * scale,
            };
            rt.FillRoundedRectangle(&rr, gb);
            rt.DrawRoundedRectangle(&rr, br, 1.0, None);

            let months = [
                "JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE",
                "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER",
            ];
            let mname = months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("");
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            draw_txt(
                &format!("{}  {}", mname, st.wYear),
                fs,
                D2D_RECT_F { left: x, top: y + 8.0 * scale, right: x + cw, bottom: y + 32.0 * scale },
                ab,
            );

            let cell_w = (cw - 24.0 * scale) / 7.0;
            let cell_h = 22.0 * scale;
            let gx = x + 12.0 * scale;
            let gy = y + 34.0 * scale;
            for (i, dname) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
                draw_txt(
                    dname,
                    fs,
                    D2D_RECT_F {
                        left: gx + i as f32 * cell_w,
                        top: gy,
                        right: gx + (i + 1) as f32 * cell_w,
                        bottom: gy + cell_h,
                    },
                    db,
                );
            }

            let yr = st.wYear as i32;
            let mo = st.wMonth as i32;
            let leap = (yr % 4 == 0 && yr % 100 != 0) || (yr % 400 == 0);
            let dim_days = match mo {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 => if leap { 29 } else { 28 },
                _ => 30,
            };
            let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
            let sy = if mo < 3 { yr - 1 } else { yr };
            let start_dow = (sy + sy / 4 - sy / 100 + sy / 400 + t[(mo - 1).clamp(0, 11) as usize] + 1) % 7;

            for day in 1..=dim_days {
                let idx = start_dow + (day - 1);
                let col = (idx % 7) as f32;
                let row = (idx / 7) as f32;
                let rx = gx + col * cell_w;
                let ry = gy + (row + 1.0) * cell_h + 2.0 * scale;
                let rect = D2D_RECT_F { left: rx, top: ry, right: rx + cell_w, bottom: ry + cell_h };
                if day == st.wDay as i32 {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: rx + 3.0 * scale, top: ry + 1.0 * scale, right: rx + cell_w - 3.0 * scale, bottom: ry + cell_h - 1.0 * scale },
                            radiusX: 6.0 * scale, radiusY: 6.0 * scale,
                        },
                        ab,
                    );
                }
                draw_txt(&day.to_string(), fs, rect, wb);
            }
        }
    }

    // ── 6. Now Playing Media Pill (Spotify, YouTube, Chrome, VLC via SMTC!) ──
    if wg.show_now_playing && now_playing.has_media {
        if let (Some(ref fd), Some(ref fs), Ok(ref wb), Ok(ref db), Ok(ref gb), Ok(ref br), Ok(ref ab)) =
            (&fonts.date, &fonts.stats, &white, &dim, &glass, &border, &accent)
        {
            let nw = 320.0 * scale;
            let nh = 68.0 * scale;
            let (x, y) = resolve_pos("now_playing", wg.now_playing_position, nw, nh, bottom_reserve);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x, top: y, right: x + nw, bottom: y + nh },
                radiusX: 15.0 * scale, radiusY: 15.0 * scale,
            };
            rt.FillRoundedRectangle(&rr, gb);
            rt.DrawRoundedRectangle(&rr, br, 1.0, None);

            let dot = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: x + 22.0 * scale, y: y + nh * 0.5 },
                radiusX: 6.0 * scale, radiusY: 6.0 * scale,
            };
            rt.FillEllipse(&dot, if now_playing.playing { ab } else { db });

            let trunc = |s: &str, max_ch: usize| -> String {
                let mut chars = s.chars();
                let out: String = chars.by_ref().take(max_ch).collect();
                if chars.next().is_some() { format!("{out}…") } else { out }
            };
            let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            draw_txt(
                &trunc(&now_playing.title, 26),
                fd,
                D2D_RECT_F { left: x + 38.0 * scale, top: y + 11.0 * scale, right: x + nw - 14.0 * scale, bottom: y + 38.0 * scale },
                wb,
            );
            let sub = if now_playing.artist.is_empty() {
                if now_playing.playing { "Playing now" } else { "Paused" }.to_string()
            } else {
                trunc(&now_playing.artist, 34)
            };
            draw_txt(
                &sub,
                fs,
                D2D_RECT_F { left: x + 38.0 * scale, top: y + 38.0 * scale, right: x + nw - 14.0 * scale, bottom: y + 58.0 * scale },
                db,
            );
        }
    }

    // ── 7. Live Weather Glass Card (Open-Meteo, zero API key!) ──
    if wg.show_weather {
        if let (Some(ref fd), Some(ref fs), Ok(ref wb), Ok(ref db), Ok(ref gb), Ok(ref br), Ok(ref ab)) =
            (&fonts.date, &fonts.stats, &white, &dim, &glass, &border, &accent)
        {
            let ww = 228.0 * scale;
            let wh = 76.0 * scale;
            let (x, y) = resolve_pos("weather", wg.weather_position, ww, wh, bottom_reserve);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x, top: y, right: x + ww, bottom: y + wh },
                radiusX: 15.0 * scale, radiusY: 15.0 * scale,
            };
            rt.FillRoundedRectangle(&rr, gb);
            rt.DrawRoundedRectangle(&rr, br, 1.0, None);
            let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fd.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fs.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if weather.ok {
                draw_txt(
                    &format!("{:.0}°C  •  {}", weather.temp_c, weather.condition),
                    fd,
                    D2D_RECT_F { left: x + 16.0 * scale, top: y + 10.0 * scale, right: x + ww - 12.0 * scale, bottom: y + 42.0 * scale },
                    wb,
                );
                draw_txt(
                    &format!("{}  ·  Wind {:.0} km/h", weather.city, weather.wind_kmh),
                    fs,
                    D2D_RECT_F { left: x + 16.0 * scale, top: y + 42.0 * scale, right: x + ww - 12.0 * scale, bottom: y + 66.0 * scale },
                    db,
                );
            } else {
                draw_txt(
                    "Loading Weather…",
                    fd,
                    D2D_RECT_F { left: x + 16.0 * scale, top: y + 10.0 * scale, right: x + ww - 12.0 * scale, bottom: y + 44.0 * scale },
                    ab,
                );
                draw_txt(
                    &wg.weather_city,
                    fs,
                    D2D_RECT_F { left: x + 16.0 * scale, top: y + 42.0 * scale, right: x + ww - 12.0 * scale, bottom: y + 66.0 * scale },
                    db,
                );
            }
        }
    }

    // ── 8. Fullscreen Music Mode (Spinning Vinyl Record + Track Centerpiece!) ──
    if wg.music_mode && now_playing.has_media {
        if let (Some(ref fd), Some(ref fs), Ok(ref wb), Ok(ref db), Ok(ref gb), Ok(ref br), Ok(ref ab)) =
            (&fonts.date, &fonts.stats, &white, &dim, &glass, &border, &accent)
        {
            let cx = w * 0.5;
            let cy = h * 0.45;
            let vr = (h * 0.165).clamp(110.0, 220.0) * (1.0 + audio.bass * 0.045);
            let aura = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: vr * 1.12,
                radiusY: vr * 1.12,
            };
            rt.FillEllipse(&aura, gb);
            let disc = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: vr,
                radiusY: vr,
            };
            rt.FillEllipse(&disc, gb);
            rt.DrawEllipse(&disc, ab, 2.2, None);
            for g_i in 1..=5 {
                let gr = vr * (0.42 + g_i as f32 * 0.10);
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: gr, radiusY: gr },
                    br,
                    1.0,
                    None,
                );
            }
            let spin = (st.wSecond as f32 + st.wMilliseconds as f32 / 1000.0) * 1.8;
            let sx = cx + spin.cos() * vr * 0.92;
            let sy = cy + spin.sin() * vr * 0.92;
            if now_playing.playing {
                rt.DrawLine(D2D_POINT_2F { x: cx, y: cy }, D2D_POINT_2F { x: sx, y: sy }, br, 2.0, None);
            }
            let lbl = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.30, radiusY: vr * 0.30 };
            rt.FillEllipse(&lbl, ab);
            let spindle = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: vr * 0.06, radiusY: vr * 0.06 };
            rt.FillEllipse(&spindle, gb);

            let _ = fd.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = fs.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            draw_txt(
                &now_playing.title,
                fd,
                D2D_RECT_F { left: cx - 340.0 * scale, top: cy + vr + 18.0 * scale, right: cx + 340.0 * scale, bottom: cy + vr + 52.0 * scale },
                wb,
            );
            draw_txt(
                &now_playing.artist,
                fs,
                D2D_RECT_F { left: cx - 300.0 * scale, top: cy + vr + 50.0 * scale, right: cx + 300.0 * scale, bottom: cy + vr + 76.0 * scale },
                db,
            );
        }
    }

    // ── 9. Real-Time Audio Visualizer (Bars or MirrorCenter) ──
    if wg.show_audio_bars && audio.level > 0.005 {
        if let Ok(ref ab) = &accent {
            let total_w = (w * 0.60).min(900.0 * scale);
            let start_x = (w - total_w) * 0.5;
            let base_y = h - (h * 0.042).clamp(26.0, 56.0);
            let slot = total_w / NUM_BANDS as f32;
            let bar_w = (slot * 0.62).max(4.0);
            let max_bar_h = (h * 0.14).clamp(64.0, 185.0);

            match wg.audio_style {
                AudioVizStyle::Bars => {
                    for i in 0..NUM_BANDS {
                        let v = audio.bands[i].clamp(0.02, 1.0);
                        let bh = v * max_bar_h;
                        let bx = start_x + i as f32 * slot + (slot - bar_w) * 0.5;
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: base_y - bh, right: bx + bar_w, bottom: base_y },
                                radiusX: bar_w * 0.35, radiusY: bar_w * 0.35,
                            },
                            ab,
                        );
                    }
                }
                AudioVizStyle::MirrorCenter => {
                    let center = w * 0.5;
                    let half_n = NUM_BANDS / 2;
                    let half_slot = (total_w * 0.5) / half_n as f32;
                    let bw = (half_slot * 0.60).max(4.0);
                    for i in 0..half_n {
                        let v = audio.bands[i].clamp(0.025, 1.0);
                        let bh = v * max_bar_h;
                        let off = i as f32 * half_slot + half_slot * 0.2;
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: center + off, top: base_y - bh, right: center + off + bw, bottom: base_y },
                                radiusX: bw * 0.38, radiusY: bw * 0.38,
                            },
                            ab,
                        );
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: center - off - bw, top: base_y - bh, right: center - off, bottom: base_y },
                                radiusX: bw * 0.38, radiusY: bw * 0.38,
                            },
                            ab,
                        );
                    }
                }
            }
        }
    }
}
