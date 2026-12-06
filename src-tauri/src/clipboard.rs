//! Clipboard access and history (text, images, files).
//!
//! Respects the formats password managers set to opt out of history
//! (ExcludeClipboardContentFromMonitorProcessing / CanIncludeInClipboardHistory)
//! and the configured ignore list.

use crate::paths;
use crate::state::APP;
use crate::win;
use base64::Engine;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BI_BITFIELDS, BI_RGB, BITMAPINFOHEADER};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::PCWSTR;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub id: u64,
    /// text | image | files
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// PNG file name in the clipboard data folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    pub ts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

pub enum Content {
    Text(String),
    Files(Vec<String>),
    Image { png: Vec<u8>, width: u32, height: u32 },
}

static HISTORY: Mutex<Vec<ClipEntry>> = Mutex::new(Vec::new());
static IGNORE_UNTIL: AtomicU64 = AtomicU64::new(0);
static LISTENER: AtomicIsize = AtomicIsize::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dir() -> std::path::PathBuf {
    paths::data_dir().join("clipboard")
}

pub fn set_listener_hwnd(h: HWND) {
    LISTENER.store(win::hval(h), Ordering::SeqCst);
}

pub fn init() {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(s) = std::fs::read_to_string(dir().join("history.json")) {
        if let Ok(v) = serde_json::from_str::<Vec<ClipEntry>>(&s) {
            *HISTORY.lock() = v;
        }
    }
}

fn save(v: &[ClipEntry]) {
    if let Ok(s) = serde_json::to_string(v) {
        let _ = paths::write_atomic(&dir().join("history.json"), &s);
    }
}

pub fn entries() -> Vec<ClipEntry> {
    HISTORY.lock().clone()
}

pub fn image_path(e: &ClipEntry) -> Option<std::path::PathBuf> {
    e.image.as_ref().map(|f| dir().join(f))
}

pub fn delete(id: u64) {
    let mut h = HISTORY.lock();
    if let Some(i) = h.iter().position(|e| e.id == id) {
        let e = h.remove(i);
        if let Some(p) = image_path(&e) {
            let _ = std::fs::remove_file(p);
        }
    }
    save(&h);
}

pub fn toggle_pin(id: u64) {
    let mut h = HISTORY.lock();
    if let Some(e) = h.iter_mut().find(|e| e.id == id) {
        e.pinned = !e.pinned;
    }
    save(&h);
}

pub fn clear() {
    let mut h = HISTORY.lock();
    h.retain(|e| {
        if !e.pinned {
            if let Some(p) = image_path(e) {
                let _ = std::fs::remove_file(p);
            }
        }
        e.pinned
    });
    save(&h);
}

/// Move an entry to the top (after pasting it).
pub fn bump(id: u64) {
    let mut h = HISTORY.lock();
    if let Some(i) = h.iter().position(|e| e.id == id) {
        let mut e = h.remove(i);
        e.ts = now_ms();
        h.insert(0, e);
        save(&h);
    }
}

/// Ignore clipboard updates caused by us for a short while.
pub fn ignore_for(ms: u64) {
    IGNORE_UNTIL.store(now_ms() + ms, Ordering::SeqCst);
}

struct Opened;
impl Drop for Opened {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn open() -> Option<Opened> {
    let owner = win::hwnd(LISTENER.load(Ordering::SeqCst));
    for _ in 0..10 {
        unsafe {
            if OpenClipboard(if owner.0.is_null() { None } else { Some(owner) }).is_ok() {
                return Some(Opened);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    None
}

fn fmt(name: &str) -> u32 {
    let w = win::wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(w.as_ptr())) }
}

unsafe fn global_bytes(h: HANDLE) -> Option<Vec<u8>> {
    unsafe {
        let g = HGLOBAL(h.0);
        let size = GlobalSize(g);
        let p = GlobalLock(g) as *const u8;
        if p.is_null() || size == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(p, size).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}

fn excluded_by_owner() -> bool {
    unsafe {
        if IsClipboardFormatAvailable(fmt("ExcludeClipboardContentFromMonitorProcessing")).is_ok()
            || IsClipboardFormatAvailable(fmt("Clipboard Viewer Ignore")).is_ok()
        {
            return true;
        }
        let f = fmt("CanIncludeInClipboardHistory");
        if IsClipboardFormatAvailable(f).is_ok() {
            if let Ok(h) = GetClipboardData(f) {
                if let Some(b) = global_bytes(h) {
                    if b.len() >= 4 && u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0 {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn owner_process() -> Option<String> {
    unsafe {
        let h = GetClipboardOwner().ok()?;
        if h.0.is_null() {
            return None;
        }
        Some(win::process_name(win::window_pid(h)))
    }
}

/// Read the current clipboard (call with the clipboard closed).
pub fn read() -> Option<(Content, Option<String>, bool)> {
    let _g = open()?;
    unsafe {
        let excluded = excluded_by_owner();
        let source = owner_process();
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
            if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
                let hd = HDROP(h.0);
                let n = DragQueryFileW(hd, u32::MAX, None);
                let mut files = vec![];
                for i in 0..n {
                    let len = DragQueryFileW(hd, i, None);
                    let mut buf = vec![0u16; len as usize + 1];
                    DragQueryFileW(hd, i, Some(&mut buf));
                    files.push(win::from_wide(&buf));
                }
                if !files.is_empty() {
                    return Some((Content::Files(files), source, excluded));
                }
            }
        }
        let png_fmt = fmt("PNG");
        if IsClipboardFormatAvailable(png_fmt).is_ok() {
            if let Ok(h) = GetClipboardData(png_fmt) {
                if let Some(bytes) = global_bytes(h) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        return Some((
                            Content::Image {
                                png: bytes,
                                width: img.width(),
                                height: img.height(),
                            },
                            source,
                            excluded,
                        ));
                    }
                }
            }
        }
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if !p.is_null() {
                    let size = GlobalSize(g) / 2;
                    let s = std::slice::from_raw_parts(p, size);
                    let text = win::from_wide(s);
                    let _ = GlobalUnlock(g);
                    if !text.is_empty() {
                        return Some((Content::Text(text), source, excluded));
                    }
                }
            }
        }
        if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
            if let Ok(h) = GetClipboardData(CF_DIB.0 as u32) {
                if let Some(bytes) = global_bytes(h) {
                    if let Some((png, w, hh)) = dib_to_png(&bytes) {
                        return Some((Content::Image { png, width: w, height: hh }, source, excluded));
                    }
                }
            }
        }
    }
    None
}

fn dib_to_png(b: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if b.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let hdr = unsafe { &*(b.as_ptr() as *const BITMAPINFOHEADER) };
    let w = hdr.biWidth;
    let h = hdr.biHeight;
    let bpp = hdr.biBitCount as usize;
    if w <= 0 || h == 0 || !(bpp == 24 || bpp == 32) {
        return None;
    }
    let (w, top_down, hh) = (w as usize, h < 0, h.unsigned_abs() as usize);
    let mut offset = hdr.biSize as usize;
    if hdr.biCompression == BI_BITFIELDS.0 && hdr.biSize == 40 {
        offset += 12;
    }
    offset += hdr.biClrUsed as usize * 4;
    let stride = (w * bpp / 8 + 3) & !3;
    if b.len() < offset + stride * hh {
        return None;
    }
    let mut rgba = vec![0u8; w * hh * 4];
    let mut any_alpha = false;
    for y in 0..hh {
        let src_y = if top_down { y } else { hh - 1 - y };
        let row = &b[offset + src_y * stride..];
        for x in 0..w {
            let px = &row[x * bpp / 8..];
            let i = (y * w + x) * 4;
            rgba[i] = px[2];
            rgba[i + 1] = px[1];
            rgba[i + 2] = px[0];
            rgba[i + 3] = if bpp == 32 { px[3] } else { 255 };
            if bpp == 32 && px[3] != 0 {
                any_alpha = true;
            }
        }
    }
    if bpp == 32 && !any_alpha {
        for p in rgba.chunks_mut(4) {
            p[3] = 255;
        }
    }
    let img = image::RgbaImage::from_raw(w as u32, hh as u32, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some((out.into_inner(), w as u32, hh as u32))
}

fn thumb_data_url(png: &[u8]) -> Option<String> {
    let img = image::load_from_memory(png).ok()?;
    let t = img.thumbnail(96, 96);
    let mut out = std::io::Cursor::new(Vec::new());
    t.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}

/// WM_CLIPBOARDUPDATE handler (event thread).
pub fn on_update() {
    let cfg = APP.config.load();
    let c = &cfg.tools.clipboard;
    if !c.enabled || now_ms() < IGNORE_UNTIL.load(Ordering::SeqCst) {
        return;
    }
    // let the source app finish writing all formats
    std::thread::sleep(Duration::from_millis(30));
    let Some((content, source, excluded)) = read() else { return };
    if excluded {
        return;
    }
    if let Some(s) = &source {
        if c.ignore_processes.iter().any(|p| p.eq_ignore_ascii_case(s)) {
            return;
        }
    }
    let ts = now_ms();
    let mut entry = ClipEntry {
        id: ts,
        kind: String::new(),
        text: None,
        files: vec![],
        image: None,
        thumb: None,
        width: 0,
        height: 0,
        ts,
        source,
        pinned: false,
    };
    match content {
        Content::Text(t) => {
            if !c.types.iter().any(|x| x == "text") || t.trim().is_empty() || t.len() > 2_000_000 {
                return;
            }
            entry.kind = "text".into();
            entry.text = Some(t);
        }
        Content::Files(f) => {
            if !c.types.iter().any(|x| x == "files") {
                return;
            }
            entry.kind = "files".into();
            entry.files = f;
        }
        Content::Image { png, width, height } => {
            if !c.types.iter().any(|x| x == "image") || png.len() > 40_000_000 {
                return;
            }
            let name = format!("{ts}.png");
            if std::fs::write(dir().join(&name), &png).is_err() {
                return;
            }
            entry.kind = "image".into();
            entry.image = Some(name);
            entry.thumb = thumb_data_url(&png);
            entry.width = width;
            entry.height = height;
        }
    }
    let mut h = HISTORY.lock();
    // de-duplicate identical text / file lists
    if let Some(i) = h
        .iter()
        .position(|e| e.kind == entry.kind && e.kind != "image" && e.text == entry.text && e.files == entry.files)
    {
        let old = h.remove(i);
        entry.pinned = old.pinned;
    }
    h.insert(0, entry);
    let max = c.max_items.max(10);
    let mut kept = 0usize;
    let mut removed = vec![];
    h.retain(|e| {
        if e.pinned {
            return true;
        }
        kept += 1;
        if kept > max {
            removed.push(e.clone());
            false
        } else {
            true
        }
    });
    for e in removed {
        if let Some(p) = image_path(&e) {
            let _ = std::fs::remove_file(p);
        }
    }
    save(&h);
}

// ---------------------------------------------------------------- writing

unsafe fn alloc(bytes: &[u8]) -> Option<HANDLE> {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(g);
        Some(HANDLE(g.0))
    }
}

fn utf16_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect()
}

pub fn set(content: &Content) -> bool {
    ignore_for(600);
    let Some(_g) = open() else { return false };
    unsafe {
        let _ = EmptyClipboard();
        match content {
            Content::Text(t) => {
                if let Some(h) = alloc(&utf16_bytes(t)) {
                    let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(h));
                }
            }
            Content::Files(files) => {
                let mut list: Vec<u16> = vec![];
                for f in files {
                    list.extend(f.encode_utf16());
                    list.push(0);
                }
                list.push(0);
                let df = DROPFILES {
                    pFiles: std::mem::size_of::<DROPFILES>() as u32,
                    fWide: true.into(),
                    ..Default::default()
                };
                let mut bytes = std::slice::from_raw_parts(&df as *const DROPFILES as *const u8, std::mem::size_of::<DROPFILES>()).to_vec();
                bytes.extend(list.iter().flat_map(|u| u.to_le_bytes()));
                if let Some(h) = alloc(&bytes) {
                    let _ = SetClipboardData(CF_HDROP.0 as u32, Some(h));
                }
            }
            Content::Image { png, .. } => {
                if let Some(h) = alloc(png) {
                    let _ = SetClipboardData(fmt("PNG"), Some(h));
                }
                if let Ok(img) = image::load_from_memory(png) {
                    let rgba = img.to_rgba8();
                    let (w, hh) = rgba.dimensions();
                    let hdr = BITMAPINFOHEADER {
                        biSize: 40,
                        biWidth: w as i32,
                        biHeight: hh as i32,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        biSizeImage: w * hh * 4,
                        ..Default::default()
                    };
                    let mut bytes = std::slice::from_raw_parts(&hdr as *const _ as *const u8, 40).to_vec();
                    for y in (0..hh).rev() {
                        for x in 0..w {
                            let p = rgba.get_pixel(x, y).0;
                            bytes.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
                        }
                    }
                    if let Some(h) = alloc(&bytes) {
                        let _ = SetClipboardData(CF_DIB.0 as u32, Some(h));
                    }
                }
            }
        }
    }
    true
}

pub fn get_text() -> Option<String> {
    match read()?.0 {
        Content::Text(t) => Some(t),
        Content::Files(f) => Some(f.join("\n")),
        _ => None,
    }
}

pub fn set_text(t: &str) -> bool {
    set(&Content::Text(t.to_string()))
}

pub fn entry_content(e: &ClipEntry, plain: bool) -> Option<Content> {
    match e.kind.as_str() {
        "text" => e.text.clone().map(Content::Text),
        "files" if plain => Some(Content::Text(e.files.join("\n"))),
        "files" => Some(Content::Files(e.files.clone())),
        "image" => {
            let png = std::fs::read(image_path(e)?).ok()?;
            Some(Content::Image {
                png,
                width: e.width,
                height: e.height,
            })
        }
        _ => None,
    }
}

pub fn image_data_url(e: &ClipEntry) -> Option<String> {
    let png = std::fs::read(image_path(e)?).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Copy the current selection of the foreground app and return it as text,
/// then put the previous clipboard back.
pub fn selected_text() -> Option<String> {
    let before = read().map(|r| r.0);
    let seq = sequence();
    ignore_for(1500);
    crate::win::input::send_sequence("Ctrl+C").ok()?;
    let start = std::time::Instant::now();
    while sequence() == seq && start.elapsed() < Duration::from_millis(350) {
        std::thread::sleep(Duration::from_millis(15));
    }
    if sequence() == seq {
        return None;
    }
    let text = get_text();
    if let Some(prev) = before {
        set(&prev);
    }
    text.filter(|t| !t.trim().is_empty())
}
