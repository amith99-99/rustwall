use std::sync::OnceLock;
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

pub const ICON_PNG: &[u8] = include_bytes!("../assets/rustwall_256.png");

struct RgbaIcon {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn decoded_icon() -> &'static RgbaIcon {
    static ICON: OnceLock<RgbaIcon> = OnceLock::new();
    ICON.get_or_init(|| {
        let img = image::load_from_memory(ICON_PNG)
            .expect("embedded rustwall icon PNG must be valid")
            .to_rgba8();
        let (width, height) = img.dimensions();
        RgbaIcon {
            width,
            height,
            rgba: img.into_raw(),
        }
    })
}

pub fn tao_icon() -> Option<tao::window::Icon> {
    let ic = decoded_icon();
    tao::window::Icon::from_rgba(ic.rgba.clone(), ic.width, ic.height).ok()
}

pub fn icon_data_url() -> &'static str {
    static URL: OnceLock<String> = OnceLock::new();
    URL.get_or_init(|| format!("data:image/png;base64,{}", encode_base64(ICON_PNG)))
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Create a crisp Win32 HICON (sized to `target_size`, e.g. 32 or 16) from the embedded PNG.
pub fn create_hicon(target_size: u32) -> Option<HICON> {
    unsafe {
        let src = image::load_from_memory(ICON_PNG).ok()?;
        let resized = src
            .resize_exact(target_size, target_size, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let (w, h) = resized.dimensions();

        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hcolor = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hcolor);
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let raw = resized.as_raw();
        // RGBA -> BGRA
        for i in (0..raw.len()).step_by(4) {
            dst[i] = raw[i + 2];
            dst[i + 1] = raw[i + 1];
            dst[i + 2] = raw[i];
            dst[i + 3] = raw[i + 3];
        }

        let mask_stride = ((w + 15) / 16) * 2;
        let mask_bytes = vec![0u8; (mask_stride * h) as usize];
        let hmask = CreateBitmap(w as i32, h as i32, 1, 1, Some(mask_bytes.as_ptr() as *const _));

        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hmask,
            hbmColor: hcolor,
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(hcolor);
        let _ = DeleteObject(hmask);
        icon
    }
}

#[allow(dead_code)]
pub fn exe_instance() -> HINSTANCE {
    unsafe {
        let m = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        HINSTANCE(m.0)
    }
}
