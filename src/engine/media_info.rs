//! Reads currently playing media (Spotify, YouTube, Chrome, VLC, Apple Music)
//! via built-in Windows 10/11 SMTC (`GlobalSystemMediaTransportControlsSessionManager`).
//! Runs lazily on a lightweight background poller (~every 1.5s) ONLY when the widget is enabled!

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

#[derive(Debug, Clone, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub has_media: bool,
}

pub struct MediaPoller {
    stop: Arc<AtomicBool>,
    data: Arc<Mutex<NowPlaying>>,
    handle: Option<JoinHandle<()>>,
}

impl MediaPoller {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let data = Arc::new(Mutex::new(NowPlaying::default()));
        let stop_t = stop.clone();
        let data_t = data.clone();

        let handle = thread::Builder::new()
            .name("rustwall-smtc".to_string())
            .spawn(move || {
                while !stop_t.load(Ordering::Relaxed) {
                    let info = query_smtc().unwrap_or_default();
                    if let Ok(mut g) = data_t.lock() {
                        *g = info;
                    }
                    for _ in 0..15 {
                        if stop_t.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .ok();

        Self { stop, data, handle }
    }

    pub fn snapshot(&self) -> NowPlaying {
        self.data.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for MediaPoller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn query_smtc() -> Option<NowPlaying> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let session = mgr.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().ok()?.to_string();
    let artist = props.Artist().ok().map(|s| s.to_string()).unwrap_or_default();
    if title.is_empty() {
        return Some(NowPlaying::default());
    }
    let playing = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    Some(NowPlaying {
        title,
        artist,
        playing,
        has_media: true,
    })
}
