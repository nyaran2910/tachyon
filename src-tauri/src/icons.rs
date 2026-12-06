//! Icons for files, executables and shell:AppsFolder entries as PNG data URLs
//! (IShellItemImageFactory handles Win32 and UWP apps alike). Cached.

use crate::win;
use base64::Engine;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::LazyLock;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, GetObjectW,
    HBITMAP,
};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
use windows::core::PCWSTR;

static CACHE: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Resolve icons for many keys (paths or `shell:AppsFolder\...`) on one COM thread.
pub fn resolve(keys: Vec<String>) -> HashMap<String, String> {
    let missing: Vec<String> = {
        let c = CACHE.lock();
        keys.iter().filter(|k| !c.contains_key(*k)).cloned().collect()
    };
    if !missing.is_empty() {
        let computed = win::with_com(move || {
            missing
                .into_iter()
                .map(|k| {
                    let v = unsafe { icon_png(&k) };
                    (k, v)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
        let mut c = CACHE.lock();
        for (k, v) in computed {
            c.insert(k, v);
        }
    }
    let c = CACHE.lock();
    keys.into_iter()
        .filter_map(|k| c.get(&k).cloned().flatten().map(|v| (k, v)))
        .collect()
}

unsafe fn icon_png(key: &str) -> Option<String> {
    unsafe {
        let w = win::wide(key);
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let hbm = factory
            .GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let r = hbitmap_to_png(hbm);
        let _ = DeleteObject(hbm.into());
        r
    }
}

unsafe fn hbitmap_to_png(hbm: HBITMAP) -> Option<String> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(
            hbm.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        ) == 0
        {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, hbm, 0, h as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        for p in buf.chunks_mut(4) {
            let (b, g, r, a) = (p[0], p[1], p[2], p[3]);
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
            p[0] = un(r);
            p[1] = un(g);
            p[2] = un(b);
            p[3] = a;
        }
        let img = image::RgbaImage::from_raw(w as u32, h as u32, buf)?;
        let img = if w > 40 {
            image::imageops::resize(&img, 40, 40, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(out.into_inner())
        ))
    }
}
