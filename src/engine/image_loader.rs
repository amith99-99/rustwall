use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, ImageReader};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub delay: Duration,
}

pub struct LoadedMedia {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<DecodedFrame>,
}

const MAX_TEX_DIM: u32 = 3840;
const MAX_GIF_FRAMES: usize = 180;

pub fn load_image_or_gif(path: &Path) -> Result<LoadedMedia, String> {
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    if ext == "gif" {
        let file = File::open(path).map_err(|e| format!("open gif: {e}"))?;
        let decoder = GifDecoder::new(BufReader::new(file)).map_err(|e| format!("gif decode: {e}"))?;
        let mut frames = Vec::new();
        let mut width = 0;
        let mut height = 0;
        for (idx, frame_res) in decoder.into_frames().enumerate() {
            if idx >= MAX_GIF_FRAMES {
                break;
            }
            let frame = frame_res.map_err(|e| format!("gif frame: {e}"))?;
            let (numer, denom) = frame.delay().numer_denom_ms();
            let ms = if denom == 0 { 100 } else { (numer / denom).max(20) };
            let buf = frame.into_buffer();
            width = buf.width();
            height = buf.height();
            frames.push(DecodedFrame {
                width,
                height,
                rgba: buf.into_raw(),
                delay: Duration::from_millis(ms as u64),
            });
        }
        if frames.is_empty() {
            return Err("GIF contains no frames".to_string());
        }
        return Ok(LoadedMedia {
            width,
            height,
            frames,
        });
    }

    let mut img = ImageReader::open(path)
        .map_err(|e| format!("open image: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("guess format: {e}"))?
        .decode()
        .map_err(|e| format!("decode image: {e}"))?;

    // Guard RAM against giant 8K/12K photos on low-RAM PCs
    if img.width() > MAX_TEX_DIM || img.height() > MAX_TEX_DIM {
        img = img.thumbnail(MAX_TEX_DIM, MAX_TEX_DIM);
    }
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(LoadedMedia {
        width,
        height,
        frames: vec![DecodedFrame {
            width,
            height,
            rgba: rgba.into_raw(),
            delay: Duration::from_secs(10),
        }],
    })
}
