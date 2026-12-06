//! Native layered windows for the on-screen display and the zone guide.
//! (A WebView here would cost tens of MB; GDI costs nothing.)

use crate::win;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use tachyon_core::layout::Rect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

const WM_APP_OSD: u32 = WM_APP + 10;
const OSD_TIMER: usize = 1;
const KEY: COLORREF = COLORREF(0x00FF00FF); // magenta = transparent

static OSD: AtomicIsize = AtomicIsize::new(0);
static ZONES: AtomicIsize = AtomicIsize::new(0);
static OSD_TEXT: Mutex<String> = Mutex::new(String::new());

struct ZonesView {
    origin: (i32, i32),
    zones: Vec<Rect>,
    active: Vec<usize>,
}
static ZONES_VIEW: Mutex<Option<ZonesView>> = Mutex::new(None);

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Create both overlay windows. Must run on a thread with a message loop.
pub fn create() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class = win::wide("TachyonOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc_),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        for (slot, alpha) in [(&OSD, 235u8), (&ZONES, 200u8)] {
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                Some(hinst.into()),
                None,
            );
            if let Ok(h) = h {
                let _ = SetLayeredWindowAttributes(h, KEY, alpha, LWA_COLORKEY | LWA_ALPHA);
                slot.store(win::hval(h), Ordering::SeqCst);
            }
        }
    }
}

/// Show a short message near the bottom of the active monitor (any thread).
pub fn osd(text: &str) {
    if !crate::state::APP.config.load().general.osd {
        return;
    }
    *OSD_TEXT.lock() = text.to_string();
    let h = OSD.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(win::hwnd(h)), WM_APP_OSD, WPARAM(0), LPARAM(0));
        }
    }
}

fn font(dpi: u32, px: i32, weight: i32) -> HFONT {
    let face = win::wide("Segoe UI Variable Display");
    unsafe {
        CreateFontW(
            -(px * dpi as i32 / 96),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        )
    }
}

fn show_osd_now(h: HWND) {
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let Some((mon, _)) = crate::wm::monitor_at(pt.x, pt.y) else {
            return;
        };
        // place first so DPI matches the monitor
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), mon.work.x, mon.work.y, 10, 10, SWP_NOACTIVATE);
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let text = OSD_TEXT.lock().clone();
        let w = ((text.chars().count() as i32 * 11 + 80).clamp(220, 720)) * dpi / 96;
        let hh = 58 * dpi / 96;
        let x = mon.work.x + (mon.work.w - w) / 2;
        let y = mon.work.y + mon.work.h - hh - 90 * dpi / 96;
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(h), None, true);
        SetTimer(Some(h), OSD_TIMER, 1100, None);
    }
}

pub fn show_zones(full: Rect, zones: Vec<Rect>, active: Vec<usize>) {
    let h = win::hwnd(ZONES.load(Ordering::SeqCst));
    if h.0.is_null() {
        return;
    }
    let changed = {
        let mut v = ZONES_VIEW.lock();
        let new = ZonesView {
            origin: (full.x, full.y),
            zones,
            active,
        };
        let changed = v
            .as_ref()
            .map(|o| o.zones != new.zones || o.active != new.active || o.origin != new.origin)
            .unwrap_or(true);
        *v = Some(new);
        changed
    };
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            let _ = SetWindowPos(
                h,
                Some(HWND_TOPMOST),
                full.x,
                full.y,
                full.w,
                full.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else if changed {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), full.x, full.y, full.w, full.h, SWP_NOACTIVATE);
        }
        if changed {
            let _ = InvalidateRect(Some(h), None, true);
        }
    }
}

pub fn hide_zones() {
    let h = win::hwnd(ZONES.load(Ordering::SeqCst));
    *ZONES_VIEW.lock() = None;
    if !h.0.is_null() {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_APP_OSD => {
                show_osd_now(h);
                LRESULT(0)
            }
            WM_TIMER if w.0 == OSD_TIMER => {
                let _ = KillTimer(Some(h), OSD_TIMER);
                let _ = ShowWindow(h, SW_HIDE);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(h, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(h, &mut rc);
                let key = CreateSolidBrush(KEY);
                FillRect(hdc, &rc, key);
                let _ = DeleteObject(key.into());
                let dpi = GetDpiForWindow(h).max(96);
                if win::hval(h) == OSD.load(Ordering::SeqCst) {
                    if !OSD_TEXT.lock().is_empty() {
                        paint_osd(hdc, rc, dpi);
                    }
                } else {
                    paint_zones(hdc, dpi);
                }
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

unsafe fn paint_osd(hdc: HDC, rc: RECT, dpi: u32) {
    unsafe {
        let bg = CreateSolidBrush(rgb(28, 28, 30));
        let pen = CreatePen(PS_SOLID, (1 * dpi / 96).max(1) as i32, rgb(84, 84, 88));
        let ob = SelectObject(hdc, bg.into());
        let op = SelectObject(hdc, pen.into());
        let r = (22 * dpi / 96) as i32;
        let _ = RoundRect(hdc, rc.left + 1, rc.top + 1, rc.right - 1, rc.bottom - 1, r, r);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(bg.into());
        let _ = DeleteObject(pen.into());
        let f = font(dpi, 19, 600);
        let of = SelectObject(hdc, f.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, rgb(245, 245, 247));
        // never hand DrawTextW an empty slice: its dangling pointer is dereferenced
        let mut text: Vec<u16> = OSD_TEXT.lock().encode_utf16().collect();
        if !text.is_empty() {
            let mut r2 = rc;
            DrawTextW(hdc, &mut text, &mut r2, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        SelectObject(hdc, of);
        let _ = DeleteObject(f.into());
    }
}

unsafe fn paint_zones(hdc: HDC, dpi: u32) {
    unsafe {
        let view = ZONES_VIEW.lock();
        let Some(v) = view.as_ref() else { return };
        let f = font(dpi, 44, 700);
        let of = SelectObject(hdc, f.into());
        SetBkMode(hdc, TRANSPARENT);
        let gap = (6 * dpi / 96) as i32;
        let radius = (14 * dpi / 96) as i32;
        for (i, z) in v.zones.iter().enumerate() {
            let active = v.active.contains(&i);
            let fill = if active { rgb(235, 235, 240) } else { rgb(36, 36, 40) };
            let border = if active { rgb(255, 255, 255) } else { rgb(90, 90, 96) };
            let b = CreateSolidBrush(fill);
            let p = CreatePen(PS_SOLID, (3 * dpi / 96) as i32, border);
            let ob = SelectObject(hdc, b.into());
            let op = SelectObject(hdc, p.into());
            let x = z.x - v.origin.0 + gap;
            let y = z.y - v.origin.1 + gap;
            let _ = RoundRect(hdc, x, y, x + z.w - 2 * gap, y + z.h - 2 * gap, radius, radius);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(b.into());
            let _ = DeleteObject(p.into());
            SetTextColor(hdc, if active { rgb(28, 28, 30) } else { rgb(150, 150, 156) });
            let mut t: Vec<u16> = format!("{}", i + 1).encode_utf16().collect();
            let mut r = RECT {
                left: x,
                top: y,
                right: x + z.w - 2 * gap,
                bottom: y + z.h - 2 * gap,
            };
            DrawTextW(hdc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        SelectObject(hdc, of);
        let _ = DeleteObject(f.into());
    }
}
