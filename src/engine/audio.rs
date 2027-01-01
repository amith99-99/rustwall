//! Ultra-light WASAPI loopback audio spectrum analyzer.
//! Runs on a dedicated low-priority thread capturing system playback (Spotify, YouTube, games, etc.)
//! and computes 32 smoothed logarithmic frequency bands + bass energy in [0.0, 1.0].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

pub const NUM_BANDS: usize = 32;
const FFT_SIZE: usize = 512;

#[derive(Clone)]
pub struct AudioSnapshot {
    pub bands: [f32; NUM_BANDS],
    pub bass: f32,
    pub level: f32,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            bands: [0.0; NUM_BANDS],
            bass: 0.0,
            level: 0.0,
        }
    }
}

pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    data: Arc<Mutex<AudioSnapshot>>,
    handle: Option<JoinHandle<()>>,
}

impl AudioCapture {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let data = Arc::new(Mutex::new(AudioSnapshot::default()));
        let stop_t = stop.clone();
        let data_t = data.clone();

        let handle = thread::Builder::new()
            .name("rustwall-audio".to_string())
            .spawn(move || {
                run_capture_loop(stop_t, data_t);
            })
            .ok();

        Self { stop, data, handle }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        self.data.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_capture_loop(stop: Arc<AtomicBool>, data: Arc<Mutex<AudioSnapshot>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        while !stop.load(Ordering::Relaxed) {
            if let Err(_) = capture_session(&stop, &data) {
                // Retry calmly if audio device changes or isn't ready yet
                for _ in 0..20 {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }

        CoUninitialize();
    }
}

unsafe fn capture_session(
    stop: &Arc<AtomicBool>,
    data: &Arc<Mutex<AudioSnapshot>>,
) -> windows::core::Result<()> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
    let mix_ptr = audio_client.GetMixFormat()?;
    if mix_ptr.is_null() {
        return Ok(());
    }
    let fmt: WAVEFORMATEX = *mix_ptr;
    let channels = fmt.nChannels.max(1) as usize;
    let sample_rate = fmt.nSamplesPerSec.max(8000) as f32;
    let bits = fmt.wBitsPerSample;
    let is_float = fmt.wFormatTag == 3 || (fmt.wFormatTag == 0xFFFE && bits == 32);

    // 100ms buffer
    let hns_duration: i64 = 1_000_000;
    audio_client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        hns_duration,
        0,
        mix_ptr,
        None,
    )?;

    let capture: IAudioCaptureClient = audio_client.GetService()?;
    audio_client.Start()?;

    let mut ring = vec![0.0f32; FFT_SIZE];
    let mut ring_pos = 0usize;
    let mut smooth = [0.0f32; NUM_BANDS];
    let mut re = vec![0.0f32; FFT_SIZE];
    let mut im = vec![0.0f32; FFT_SIZE];
    let mut window = vec![0.0f32; FFT_SIZE];
    for i in 0..FFT_SIZE {
        window[i] = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE - 1) as f32).cos();
    }

    while !stop.load(Ordering::Relaxed) {
        let mut got_audio = false;
        while let Ok(pkt_len) = capture.GetNextPacketSize() {
            if pkt_len == 0 {
                break;
            }
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            if capture
                .GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)
                .is_err()
            {
                break;
            }
            got_audio = true;
            let silent = (flags & 0x2) != 0; // AUDCLNT_BUFFERFLAGS_SILENT
            if !silent && !ptr.is_null() {
                for f in 0..frames as usize {
                    let sample = if is_float && bits == 32 {
                        let fp = ptr as *const f32;
                        let mut sum = 0.0f32;
                        for c in 0..channels {
                            sum += *fp.add(f * channels + c);
                        }
                        sum / channels as f32
                    } else if bits == 16 {
                        let ip = ptr as *const i16;
                        let mut sum = 0.0f32;
                        for c in 0..channels {
                            sum += *ip.add(f * channels + c) as f32 / 32768.0;
                        }
                        sum / channels as f32
                    } else {
                        0.0
                    };
                    ring[ring_pos] = sample;
                    ring_pos = (ring_pos + 1) % FFT_SIZE;
                }
            } else {
                for _ in 0..frames as usize {
                    ring[ring_pos] = 0.0;
                    ring_pos = (ring_pos + 1) % FFT_SIZE;
                }
            }
            let _ = capture.ReleaseBuffer(frames);
        }

        // Compute FFT spectrum
        for i in 0..FFT_SIZE {
            let idx = (ring_pos + i) % FFT_SIZE;
            re[i] = ring[idx] * window[i];
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im);

        let half = FFT_SIZE / 2;
        let min_freq = 40.0f32;
        let max_freq = (sample_rate * 0.42).min(14000.0);
        let mut bass_sum = 0.0f32;
        let mut total_sum = 0.0f32;

        for b in 0..NUM_BANDS {
            let t0 = b as f32 / NUM_BANDS as f32;
            let t1 = (b + 1) as f32 / NUM_BANDS as f32;
            let f0 = min_freq * (max_freq / min_freq).powf(t0);
            let f1 = min_freq * (max_freq / min_freq).powf(t1);
            let k0 = ((f0 * FFT_SIZE as f32 / sample_rate).floor() as usize).clamp(1, half - 1);
            let k1 = ((f1 * FFT_SIZE as f32 / sample_rate).ceil() as usize).clamp(k0 + 1, half);

            let mut peak = 0.0f32;
            for k in k0..k1 {
                let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / (FFT_SIZE as f32 * 0.22);
                if mag > peak {
                    peak = mag;
                }
            }
            // Gentle perceptual tilt boost for upper frequencies
            let tilt = 1.0 + t0 * 1.45;
            let val = (peak * tilt).powf(0.68).clamp(0.0, 1.0);
            if val > smooth[b] {
                smooth[b] = smooth[b] * 0.35 + val * 0.65;
            } else {
                smooth[b] = smooth[b] * 0.84 + val * 0.16;
            }
            if b < 5 {
                bass_sum += smooth[b];
            }
            total_sum += smooth[b];
        }

        if let Ok(mut guard) = data.lock() {
            guard.bands = smooth;
            guard.bass = (bass_sum / 5.0).clamp(0.0, 1.0);
            guard.level = (total_sum / NUM_BANDS as f32).clamp(0.0, 1.0);
        }

        if !got_audio {
            thread::sleep(Duration::from_millis(24));
        } else {
            thread::sleep(Duration::from_millis(16));
        }
    }

    let _ = audio_client.Stop();
    windows::Win32::System::Com::CoTaskMemFree(Some(mix_ptr as *const _));
    Ok(())
}

/// Simple iterative radix-2 Cooley-Tukey FFT.
fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len / 2;
        for i in (0..n).step_by(len) {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * wr - im[i + k + half] * wi;
                let v_im = re[i + k + half] * wi + im[i + k + half] * wr;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_wr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
}
