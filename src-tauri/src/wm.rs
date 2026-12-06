//! Window management: snapping (Rectangle Pro style), monitors, hide/unhide.
//!
//! All rectangles passed around are *visible* frames (DWM extended frame
//! bounds). Windows 10/11 windows have invisible resize borders; we measure
//! them per window and compensate so snapped windows line up pixel-perfectly.

use crate::paths;
use crate::state::APP;
use crate::win;
use parking_lot::Mutex;
use serde::Serialize;
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use tachyon_core::layout::{self, Frac, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
    MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

pub fn to_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// The window actions should apply to: the foreground window, or the last
/// external one if Tachyon's own popup/settings is in front.
pub fn target_window() -> Option<HWND> {
    unsafe {
        let fg = GetForegroundWindow();
        let h = if fg.0.is_null() || win::is_own_window(fg) {
            win::hwnd(APP.last_external_hwnd.load(Ordering::Relaxed))
        } else {
            fg
        };
        if h.0.is_null() || !IsWindow(Some(h)).as_bool() {
            return None;
        }
        let h = win::root(h);
        let class = win::window_class(h);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return None;
        }
        Some(h)
    }
}

pub fn window_rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    to_rect(r)
}

/// Visible frame (without the invisible borders).
pub fn visible_rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
        {
            return to_rect(r);
        }
    }
    window_rect(h)
}

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub handle: isize,
    pub work: Rect,
    pub full: Rect,
    pub primary: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorDetail {
    pub name: String,
    pub device_name: String,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_width: i32,
    pub work_height: i32,
    pub dpi: u32,
    /// "portrait" | "ultrawide" | "landscape"
    pub orientation: &'static str,
    pub auto_layout: String,
}

pub fn orientation_of(w: i32, h: i32) -> &'static str {
    if h > w {
        "portrait"
    } else if (w as f64) / (h.max(1) as f64) >= 2.0 {
        "ultrawide"
    } else {
        "landscape"
    }
}

pub fn monitor_info(hm: HMONITOR) -> Option<(Monitor, String)> {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(hm, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
            return None;
        }
        Some((
            Monitor {
                handle: hm.0 as isize,
                work: to_rect(mi.monitorInfo.rcWork),
                full: to_rect(mi.monitorInfo.rcMonitor),
                primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            },
            win::from_wide(&mi.szDevice),
        ))
    }
}

pub fn monitor_of(h: HWND) -> Option<Monitor> {
    unsafe { monitor_info(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).map(|m| m.0) }
}

pub fn monitor_at(x: i32, y: i32) -> Option<(Monitor, String)> {
    unsafe {
        monitor_info(MonitorFromPoint(
            windows::Win32::Foundation::POINT { x, y },
            MONITOR_DEFAULTTONEAREST,
        ))
    }
}

pub fn monitors() -> Vec<Monitor> {
    monitors_named().into_iter().map(|(m, _)| m).collect()
}

pub fn monitors_named() -> Vec<(Monitor, String)> {
    unsafe extern "system" fn cb(hm: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        unsafe {
            let v = &mut *(data.0 as *mut Vec<(Monitor, String)>);
            if let Some(m) = monitor_info(hm) {
                v.push(m);
            }
        }
        BOOL(1)
    }
    let mut v: Vec<(Monitor, String)> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|(m, _)| (!m.primary, m.full.x, m.full.y));
    v
}

pub fn list_monitors_detail() -> Vec<MonitorDetail> {
    monitors_named()
        .into_iter()
        .map(|(m, dev)| {
            let mut dx = 96u32;
            let mut dy = 96u32;
            unsafe {
                let _ = GetDpiForMonitor(HMONITOR(m.handle as *mut _), MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            }
            let short = dev.trim_start_matches("\\\\.\\").to_string();
            let orientation = orientation_of(m.work.w, m.work.h);
            let auto_layout = crate::zones::auto_layout_name(&m);
            MonitorDetail {
                name: short,
                device_name: dev,
                primary: m.primary,
                x: m.full.x,
                y: m.full.y,
                width: m.full.w,
                height: m.full.h,
                work_width: m.work.w,
                work_height: m.work.h,
                dpi: dx.max(96),
                orientation,
                auto_layout,
            }
        })
        .collect()
}

fn is_maximized(h: HWND) -> bool {
    unsafe { IsZoomed(h).as_bool() }
}

/// Move/resize so that the *visible* frame equals `target`.
pub fn set_visible_rect(h: HWND, target: Rect) {
    unsafe {
        if is_maximized(h) || IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        for _ in 0..2 {
            let outer = window_rect(h);
            let vis = visible_rect(h);
            let l = vis.x - outer.x;
            let t = vis.y - outer.y;
            let r = outer.right() - vis.right();
            let b = outer.bottom() - vis.bottom();
            let _ = SetWindowPos(
                h,
                None,
                target.x - l,
                target.y - t,
                target.w + l + r,
                target.h + t + b,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            // crossing monitors with a different DPI resizes the window once more
            if visible_rect(h).approx_eq(&target, 2) {
                break;
            }
        }
    }
}

struct LastSnap {
    hwnd: isize,
    layout: String,
    idx: usize,
    rect: Rect,
}

static LAST: Mutex<Option<LastSnap>> = Mutex::new(None);

pub fn snap(layout_name: &str, cycle: bool) {
    let Some(h) = target_window() else { return };
    let Some(mon) = monitor_of(h) else { return };
    let gap = APP.config.load().window_manager.gap;
    let variants: Vec<Frac> = if cycle {
        layout::cycle_variants(layout_name)
    } else {
        layout::named(layout_name).into_iter().collect()
    };
    if variants.is_empty() {
        tracing::warn!("unknown layout `{layout_name}`");
        return;
    }
    let cur = visible_rect(h);
    let mut idx = 0;
    {
        let last = LAST.lock();
        if let Some(l) = last.as_ref() {
            if cycle && l.hwnd == win::hval(h) && l.layout == layout_name && l.rect.approx_eq(&cur, 3) {
                idx = (l.idx + 1) % variants.len();
            }
        }
    }
    let target = layout::apply_frac(mon.work, variants[idx], gap);
    set_visible_rect(h, target);
    *LAST.lock() = Some(LastSnap {
        hwnd: win::hval(h),
        layout: layout_name.into(),
        idx,
        rect: visible_rect(h),
    });
}

pub fn grid(cols: u32, rows: u32, x: u32, y: u32, w: u32, hh: u32) {
    let Some(h) = target_window() else { return };
    let Some(mon) = monitor_of(h) else { return };
    let gap = APP.config.load().window_manager.gap;
    set_visible_rect(h, layout::apply_frac(mon.work, layout::grid_frac(cols, rows, x, y, w, hh), gap));
}

pub fn maximize() {
    if let Some(h) = target_window() {
        unsafe {
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
    }
}

pub fn toggle_maximize() {
    if let Some(h) = target_window() {
        unsafe {
            let _ = ShowWindow(h, if is_maximized(h) { SW_RESTORE } else { SW_MAXIMIZE });
        }
    }
}

pub fn almost_maximize() {
    let Some(h) = target_window() else { return };
    let Some(mon) = monitor_of(h) else { return };
    let ratio = APP.config.load().window_manager.almost_maximize_ratio.clamp(0.3, 1.0);
    let w = (mon.work.w as f64 * ratio) as i32;
    let hh = (mon.work.h as f64 * ratio) as i32;
    set_visible_rect(h, layout::centered(mon.work, w, hh));
}

pub fn minimize() {
    if let Some(h) = target_window() {
        unsafe {
            let _ = ShowWindow(h, SW_MINIMIZE);
        }
    }
}

pub fn restore() {
    if let Some(h) = target_window() {
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
        }
    }
}

pub fn close() {
    if let Some(h) = target_window() {
        unsafe {
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
        }
    }
}

pub fn center() {
    let Some(h) = target_window() else { return };
    let Some(mon) = monitor_of(h) else { return };
    let cur = visible_rect(h);
    set_visible_rect(h, layout::centered(mon.work, cur.w, cur.h));
}

pub fn nudge(dx: i32, dy: i32) {
    let Some(h) = target_window() else { return };
    let r = visible_rect(h);
    set_visible_rect(h, Rect::new(r.x + dx, r.y + dy, r.w, r.h));
}

pub fn move_to_monitor(delta: i32) {
    let Some(h) = target_window() else { return };
    let mons = monitors();
    if mons.len() < 2 {
        return;
    }
    let Some(cur) = monitor_of(h) else { return };
    let i = mons.iter().position(|m| m.handle == cur.handle).unwrap_or(0) as i32;
    let n = mons.len() as i32;
    let next = mons[(((i + delta) % n + n) % n) as usize];
    let was_max = is_maximized(h);
    let r = visible_rect(h);
    let fx = (r.x - cur.work.x) as f64 / cur.work.w as f64;
    let fy = (r.y - cur.work.y) as f64 / cur.work.h as f64;
    let fw = r.w as f64 / cur.work.w as f64;
    let fh = r.h as f64 / cur.work.h as f64;
    let target = Rect::new(
        next.work.x + (fx * next.work.w as f64) as i32,
        next.work.y + (fy * next.work.h as f64) as i32,
        (fw * next.work.w as f64) as i32,
        (fh * next.work.h as f64) as i32,
    );
    set_visible_rect(h, target);
    if was_max {
        unsafe {
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
    }
}

pub fn toggle_topmost() {
    let Some(h) = target_window() else { return };
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let top = ex & WS_EX_TOPMOST.0 != 0;
        let after = if top { HWND_NOTOPMOST } else { HWND_TOPMOST };
        let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        crate::state::dispatch(crate::state::Job::Osd(if top {
            "Always on top: off".into()
        } else {
            "Always on top: on".into()
        }));
    }
}

// ---------------------------------------------------------------- hide / unhide

static HIDDEN: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn hidden_file() -> std::path::PathBuf {
    paths::data_dir().join("hidden-windows.json")
}

fn save_hidden(v: &[isize]) {
    let _ = std::fs::write(hidden_file(), serde_json::to_string(v).unwrap_or_default());
}

pub fn hide() {
    let Some(h) = target_window() else { return };
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
    let mut v = HIDDEN.lock();
    v.push(win::hval(h));
    save_hidden(&v);
    crate::state::dispatch(crate::state::Job::Osd(format!(
        "Hidden · {} (show again: Show Hidden Windows)",
        trim(&win::window_title(h), 40)
    )));
}

pub fn unhide_all() {
    let mut v = HIDDEN.lock();
    for h in v.drain(..) {
        unsafe {
            let hw = win::hwnd(h);
            if IsWindow(Some(hw)).as_bool() {
                let _ = ShowWindow(hw, SW_SHOW);
            }
        }
    }
    save_hidden(&v);
}

/// Restore windows hidden by a previous (crashed) session.
pub fn restore_hidden_from_disk() {
    if let Ok(s) = std::fs::read_to_string(hidden_file()) {
        if let Ok(v) = serde_json::from_str::<Vec<isize>>(&s) {
            *HIDDEN.lock() = v;
            unhide_all();
        }
    }
}

pub fn hidden_count() -> usize {
    HIDDEN.lock().len()
}

fn trim(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

/// Bring a window to the front reliably (works around the foreground lock).
pub fn force_foreground(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        if SetForegroundWindow(h).as_bool() {
            return;
        }
        // An injected key counts as "last input" for our process.
        crate::win::input::tap(tachyon_core::keys::vk::MASK);
        if SetForegroundWindow(h).as_bool() {
            return;
        }
        let fg = GetForegroundWindow();
        let fg_tid = GetWindowThreadProcessId(fg, None);
        let me = windows::Win32::System::Threading::GetCurrentThreadId();
        let _ = windows::Win32::System::Threading::AttachThreadInput(me, fg_tid, true);
        let _ = BringWindowToTop(h);
        let _ = SetForegroundWindow(h);
        let _ = windows::Win32::System::Threading::AttachThreadInput(me, fg_tid, false);
    }
}

/// Visible top-level app windows in Z-order.
pub fn app_windows() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let v = &mut *(data.0 as *mut Vec<HWND>);
            if win::is_app_window(h) && !win::is_own_window(h) {
                let cloak = win::is_cloaked(h);
                // cloaked by the shell = on another virtual desktop (still listed)
                if cloak == 0 || cloak == 2 {
                    v.push(h);
                }
            }
        }
        BOOL(1)
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
