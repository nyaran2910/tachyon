//! FancyZones-style drag snapping: while dragging a window, hold the activation
//! key (Shift) to show zones; release the mouse over a zone to snap into it.
//! Hold the span key (Ctrl) as well to cover several zones.

use crate::overlay;
use crate::state::APP;
use crate::win;
use crate::wm::{self, Monitor};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use tachyon_core::keys::{Combo, m};
use tachyon_core::layout::{self, Rect};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer};

pub const ZONES_TIMER: usize = 77;
pub static MSG_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

struct Session {
    hwnd: isize,
    start_size: (i32, i32),
    act_bits: u8,
    span_bits: u8,
    monitor: Option<isize>,
    zones: Vec<Rect>,
    first: Option<usize>,
    active: Vec<usize>,
    showing: bool,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn parse_mod_bits(name: &str) -> u8 {
    Combo::parse(name)
        .map(|c| c.mods | tachyon_core::keys::modifier_bit(c.key).unwrap_or(0))
        .unwrap_or(0)
}

fn bits_held(bits: u8) -> bool {
    if bits == 0 {
        return false;
    }
    let check = |v: i32| unsafe { (GetAsyncKeyState(v) as u16 & 0x8000) != 0 };
    (bits & m::SHIFT == 0 || check(0x10))
        && (bits & m::CTRL == 0 || check(0x11))
        && (bits & m::ALT == 0 || check(0x12))
        && (bits & m::WIN == 0 || check(0x5B) || check(0x5C))
}

pub fn begin(h: HWND) {
    let cfg = APP.config.load();
    if !cfg.window_manager.zones.enabled || win::is_own_window(h) {
        return;
    }
    let r = wm::visible_rect(h);
    let act_bits = parse_mod_bits(&cfg.window_manager.zones.activation_key);
    let span_bits = parse_mod_bits(&cfg.window_manager.zones.span_key);
    *SESSION.lock() = Some(Session {
        hwnd: win::hval(h),
        start_size: (r.w, r.h),
        act_bits,
        span_bits,
        monitor: None,
        zones: vec![],
        first: None,
        active: vec![],
        showing: false,
    });
    ACTIVE.store(true, Ordering::Relaxed);
    let mh = MSG_HWND.load(Ordering::SeqCst);
    unsafe {
        SetTimer(Some(win::hwnd(mh)), ZONES_TIMER, 16, None);
    }
}

/// Automatically pick the best zone layout name for a monitor based on its orientation & size.
pub fn auto_layout_name(mon: &Monitor) -> String {
    let cfg = APP.config.load();
    let layouts = &cfg.window_manager.zones.layouts;
    let pick = |candidates: &[&str]| -> String {
        for &c in candidates {
            if layouts.contains_key(c) {
                return c.to_string();
            }
        }
        candidates[0].to_string()
    };
    if mon.work.h > mon.work.w {
        // Portrait display (e.g. 2160x3840)
        if mon.work.h >= 2800 {
            pick(&["rows3", "rows2"])
        } else {
            pick(&["rows2", "rows3"])
        }
    } else if (mon.work.w as f64) / (mon.work.h.max(1) as f64) >= 2.0 {
        // Ultrawide display
        pick(&["columns3", "focus", "halves"])
    } else if mon.work.w >= 3000 {
        // 4K+ landscape display
        pick(&["columns3", "halves", "grid"])
    } else {
        // Standard 1080p / 1440p landscape display
        pick(&["halves", "columns3"])
    }
}

fn builtin_fallback(name: &str, mon: &Monitor) -> tachyon_core::config::ZoneLayout {
    use tachyon_core::config::ZoneLayout;
    match name {
        "rows2" => ZoneLayout::Rows { ratios: vec![1.0, 1.0] },
        "rows3" => ZoneLayout::Rows {
            ratios: vec![1.0, 1.0, 1.0],
        },
        "halves" => ZoneLayout::Columns { ratios: vec![1.0, 1.0] },
        "columns3" => ZoneLayout::Columns {
            ratios: vec![1.0, 1.0, 1.0],
        },
        "grid" => ZoneLayout::Grid { cols: 2, rows: 2 },
        _ if mon.work.h > mon.work.w => ZoneLayout::Rows { ratios: vec![1.0, 1.0] },
        _ => ZoneLayout::Columns {
            ratios: vec![1.0, 1.0, 1.0],
        },
    }
}

fn zones_for(mon: &Monitor, name: &str) -> Vec<Rect> {
    let cfg = APP.config.load();
    let z = &cfg.window_manager.zones;
    let short = name.trim_start_matches("\\\\.\\");
    let raw_name = z
        .monitors
        .iter()
        .find(|(k, _)| k.as_str() != "default" && (k.as_str() == name || k.as_str() == short))
        .map(|(_, v)| v.clone())
        .or_else(|| z.monitors.get("default").cloned())
        .unwrap_or_else(|| "auto".to_string());
    let layout_name = if raw_name.is_empty() || raw_name.eq_ignore_ascii_case("auto") {
        auto_layout_name(mon)
    } else {
        raw_name
    };
    let gap = cfg.window_manager.gap;
    match z.layouts.get(&layout_name) {
        Some(l) => layout::zone_rects(l, mon.work, gap),
        None => layout::zone_rects(&builtin_fallback(&layout_name, mon), mon.work, gap),
    }
}

pub fn tick() {
    let mut guard = SESSION.lock();
    let Some(s) = guard.as_mut() else { return };
    // If the window's size changed, the user is resizing rather than moving:
    // stop polling immediately so zones never add overhead or flicker during resize.
    let now = wm::visible_rect(win::hwnd(s.hwnd));
    if (now.w - s.start_size.0).abs() > 2 || (now.h - s.start_size.1).abs() > 2 {
        if s.showing {
            overlay::hide_zones();
        }
        *guard = None;
        ACTIVE.store(false, Ordering::Relaxed);
        let mh = MSG_HWND.load(Ordering::SeqCst);
        unsafe {
            let _ = KillTimer(Some(win::hwnd(mh)), ZONES_TIMER);
        }
        return;
    }
    if !bits_held(s.act_bits) {
        if s.showing {
            overlay::hide_zones();
            s.showing = false;
            s.active.clear();
            s.first = None;
        }
        return;
    }
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let Some((mon, name)) = wm::monitor_at(pt.x, pt.y) else { return };
    if s.monitor != Some(mon.handle) {
        s.monitor = Some(mon.handle);
        s.zones = zones_for(&mon, &name);
        s.first = None;
    }
    let cur = s.zones.iter().position(|r| r.contains(pt.x, pt.y));
    let span = bits_held(s.span_bits);
    match (cur, span) {
        (Some(c), true) => {
            let first = *s.first.get_or_insert(c);
            let bbox = s.zones[first].union(&s.zones[c]);
            s.active = s
                .zones
                .iter()
                .enumerate()
                .filter(|(_, r)| r.x < bbox.right() && r.right() > bbox.x && r.y < bbox.bottom() && r.bottom() > bbox.y)
                .map(|(i, _)| i)
                .collect();
        }
        (Some(c), false) => {
            s.first = Some(c);
            s.active = vec![c];
        }
        (None, _) => s.active.clear(),
    }
    overlay::show_zones(mon.full, s.zones.clone(), s.active.clone());
    s.showing = true;
}

pub fn end(h: HWND) {
    ACTIVE.store(false, Ordering::Relaxed);
    let mh = MSG_HWND.load(Ordering::SeqCst);
    unsafe {
        let _ = KillTimer(Some(win::hwnd(mh)), ZONES_TIMER);
    }
    let Some(s) = SESSION.lock().take() else { return };
    if s.showing {
        overlay::hide_zones();
    }
    if !s.showing || s.active.is_empty() || s.hwnd != win::hval(h) {
        return;
    }
    let now = wm::visible_rect(h);
    if (now.w - s.start_size.0).abs() > 2 || (now.h - s.start_size.1).abs() > 2 {
        return; // it was a resize, not a move
    }
    let target = s.active.iter().skip(1).fold(s.zones[s.active[0]], |acc, i| acc.union(&s.zones[*i]));
    // let the system finish its own move first
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        wm::set_visible_rect(win::hwnd(s.hwnd), target);
    });
}
