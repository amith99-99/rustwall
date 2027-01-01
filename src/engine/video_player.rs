//! Hardware-accelerated Video Wallpaper Player using built-in Windows Media Foundation
//! (`IMFMediaEngine`) — ZERO FFmpeg dependency, near-0% CPU, ultra-low RAM, works on Win10/11.

use std::path::Path;
use windows::core::{implement, BSTR, GUID};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MFCreateAttributes, MFShutdown, MFStartup,
    MF_MEDIA_ENGINE_PLAYBACK_HWND, MF_VERSION, MFSTARTUP_NOSOCKET,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

#[implement(IMFMediaEngineNotify)]
struct MediaEngineCallback;

impl IMFMediaEngineNotify_Impl for MediaEngineCallback_Impl {
    fn EventNotify(&self, _event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        Ok(())
    }
}

pub struct VideoPlayer {
    engine: IMFMediaEngine,
    _notify: IMFMediaEngineNotify,
    mf_started: bool,
}

impl VideoPlayer {
    pub fn new(hwnd: HWND) -> Result<Self, String> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
                .map_err(|e| format!("MFStartup failed: {e}"))?;

            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("MF factory failed: {e}"))?;

            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 4).map_err(|e| format!("MFCreateAttributes: {e}"))?;
            let attrs = attrs.ok_or("null MF attributes")?;

            let notify: IMFMediaEngineNotify = MediaEngineCallback.into();
            attrs
                .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)
                .map_err(|e| format!("SetCallback: {e}"))?;
            attrs
                .SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, hwnd.0 as u64)
                .map_err(|e| format!("SetPlaybackHwnd: {e}"))?;
            // Reduce Media Foundation look-ahead decoded frame buffering dramatically for local looping videos
            let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);

            // Flag 0x8 = MF_MEDIA_ENGINE_REAL_TIME_MODE (minimal ring-buffer RAM!)
            let engine = factory
                .CreateInstance(0x8, &attrs)
                .or_else(|_| factory.CreateInstance(0, &attrs))
                .map_err(|e| format!("CreateInstance IMFMediaEngine: {e}"))?;
            let _ = engine.SetLoop(true);
            let _ = engine.SetAutoPlay(true);

            Ok(Self {
                engine,
                _notify: notify,
                mf_started: true,
            })
        }
    }

    pub fn load_file(&mut self, path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Err("Video file does not exist".to_string());
        }
        let abs = path.to_string_lossy().to_string();
        let uri = if abs.starts_with("file:///") {
            abs
        } else {
            format!("file:///{}", abs.replace('\\', "/"))
        };
        unsafe {
            let bstr = BSTR::from(uri);
            self.engine
                .SetSource(&bstr)
                .map_err(|e| format!("SetSource failed: {e}"))?;
            let _ = self.engine.Load();
            Ok(())
        }
    }

    pub fn play(&self) {
        unsafe {
            let _ = self.engine.Play();
        }
    }

    pub fn pause(&self) {
        unsafe {
            let _ = self.engine.Pause();
        }
    }

    pub fn set_muted(&self, muted: bool) {
        unsafe {
            let _ = self.engine.SetMuted(muted);
        }
    }

    pub fn set_volume(&self, vol: f32) {
        unsafe {
            let _ = self.engine.SetVolume(vol.clamp(0.0, 1.0) as f64);
        }
    }

    pub fn set_speed(&self, speed: f32) {
        unsafe {
            let _ = self.engine.SetPlaybackRate(speed.clamp(0.25, 2.5) as f64);
        }
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
            if self.mf_started {
                let _ = MFShutdown();
                self.mf_started = false;
            }
        }
    }
}

// Well-known MF_MEDIA_ENGINE_CALLBACK & MF_LOW_LATENCY GUIDs
const MF_MEDIA_ENGINE_CALLBACK: GUID = GUID::from_u128(0xc60381b8_83a4_41f8_a3d0_de05076849a9);
const MF_LOW_LATENCY: GUID = GUID::from_u128(0x9c27891a_ed7a_40e1_88e8_b22727a024ee);
