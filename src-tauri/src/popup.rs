//! The shared launcher popup: one pre-created, hidden WebView window that every
//! tool reuses (instant to show). Esc or losing focus hides it.

use crate::state::{APP, handle};
use crate::{clipboard, win, wm};
use parking_lot::Mutex;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetForegroundWindow};

static PREV: AtomicIsize = AtomicIsize::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(false);
static TOOL: Mutex<String> = Mutex::new(String::new());
/// Ignore blur events right after showing (focus juggling).
static SHOWN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub const TOOLS: &[&str] = &[
    "apps",
    "commands",
    "windows",
    "processes",
    "folders",
    "browser",
    "translate",
    "clipboard",
    "snippets",
];

pub fn prev_hwnd() -> isize {
    PREV.load(Ordering::SeqCst)
}

pub fn is_visible() -> bool {
    VISIBLE.load(Ordering::SeqCst)
}

fn size_for(tool: &str) -> (f64, f64) {
    let c = &APP.config.load().tools.common;
    match tool {
        "translate" => (920.0, 460.0),
        "clipboard" | "snippets" => ((c.width as f64).max(900.0), (c.height as f64).max(520.0)),
        _ => (c.width as f64, c.height as f64),
    }
}

pub fn open(tool: &str) {
    if !TOOLS.contains(&tool) {
        tracing::warn!("unknown tool `{tool}`");
        return;
    }
    let Some(app) = handle() else { return };
    let Some(w) = app.get_webview_window("popup") else { return };
    if is_visible() && *TOOL.lock() == tool {
        hide(true);
        return;
    }
    if !is_visible() {
        if let Some(h) = wm::target_window() {
            PREV.store(win::hval(h), Ordering::SeqCst);
        }
    }
    let mut payload = json!({ "tool": tool });
    let cfg = APP.config.load();
    if tool == "translate" && cfg.tools.translate.use_selected_text && !is_visible() {
        if let Some(t) = clipboard::selected_text() {
            payload["text"] = json!(t);
        }
    }
    let (lw, lh) = size_for(tool);
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let pos_size = wm::monitor_at(pt.x, pt.y).map(|(mon, _)| {
        let mut dx = 96u32;
        let mut dy = 96u32;
        unsafe {
            let _ = GetDpiForMonitor(HMONITOR(mon.handle as *mut _), MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        }
        let scale = dx.max(96) as f64 / 96.0;
        let pw = (lw * scale) as i32;
        let ph = (lh * scale) as i32;
        let x = mon.work.x + (mon.work.w - pw) / 2;
        let y = mon.work.y + ((mon.work.h - ph) as f64 * 0.32) as i32;
        (x, y, pw as u32, ph as u32)
    });
    *TOOL.lock() = tool.to_string();
    *SHOWN_AT.lock() = Some(std::time::Instant::now());
    VISIBLE.store(true, Ordering::SeqCst);
    let _ = app.run_on_main_thread(move || {
        if let Some((x, y, pw, ph)) = pos_size {
            let _ = w.set_size(PhysicalSize::new(pw, ph));
            let _ = w.set_position(PhysicalPosition::new(x, y));
        }
        let _ = w.emit("popup:open", payload);
        *SHOWN_AT.lock() = Some(std::time::Instant::now());
        let _ = w.show();
        let _ = w.set_focus();
        if let Ok(h) = w.hwnd() {
            wm::force_foreground(h);
        }
    });
}

pub fn hide(restore_focus: bool) {
    let Some(app) = handle() else { return };
    VISIBLE.store(false, Ordering::SeqCst);
    let prev_val = if restore_focus { prev_hwnd() } else { 0 };
    if let Some(w) = app.get_webview_window("popup") {
        let _ = app.run_on_main_thread(move || {
            let _ = w.emit("popup:hide", ());
            let _ = w.hide();
            if prev_val != 0 {
                let prev = win::hwnd(prev_val);
                if !prev.0.is_null() {
                    unsafe {
                        if !SetForegroundWindow(prev).as_bool() {
                            wm::force_foreground(prev);
                        }
                    }
                }
            }
        });
    }
}

/// Window lost focus: hide unless we just opened (focus juggling).
pub fn on_blur() {
    if let Some(t) = *SHOWN_AT.lock() {
        if t.elapsed() < std::time::Duration::from_millis(250) {
            return;
        }
    }
    if is_visible() {
        hide(false);
    }
}

/// Hide the popup, give focus back and wait until the target is in front.
pub fn hide_and_settle() {
    hide(true);
    std::thread::sleep(std::time::Duration::from_millis(70));
}
