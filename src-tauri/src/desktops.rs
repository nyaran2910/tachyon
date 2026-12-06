//! Virtual desktops (macOS Spaces style: Ctrl+1..6).
//!
//! Uses the undocumented IVirtualDesktopManagerInternal interface through
//! `winvd` (Windows 11 24H2+). If that fails, switching falls back to sending
//! Ctrl+Win+Left/Right the required number of times.

use crate::state::{APP, Job, dispatch};
use crate::win::{self, input};
use crate::wm;
use std::ffi::c_void;
use tachyon_core::keys::{Combo, m, vk};
use windows::Win32::Foundation::HWND;

fn vd_hwnd(h: HWND) -> windows058::Win32::Foundation::HWND {
    windows058::Win32::Foundation::HWND(h.0 as *mut c_void)
}

fn set_status(ok: bool, err: Option<String>) {
    let mut s = APP.status.lock();
    s.virtual_desktops_ok = ok;
    s.virtual_desktops_error = err;
}

pub fn count() -> Option<u32> {
    match winvd::get_desktop_count() {
        Ok(n) => Some(n),
        Err(e) => {
            set_status(false, Some(format!("{e:?}")));
            None
        }
    }
}

/// 0-based index of the current desktop.
pub fn current() -> Option<u32> {
    winvd::get_current_desktop().ok().and_then(|d| d.get_index().ok())
}

pub fn name_of(idx0: u32) -> String {
    let cfg = APP.config.load();
    if let Some(n) = cfg.virtual_desktops.names.get(idx0 as usize) {
        if !n.is_empty() {
            return n.clone();
        }
    }
    winvd::get_desktop(idx0)
        .get_name()
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
}

fn osd(idx0: u32) {
    let name = name_of(idx0);
    let text = if name.is_empty() {
        format!("Desktop {}", idx0 + 1)
    } else {
        format!("Desktop {} · {}", idx0 + 1, name)
    };
    dispatch(Job::Osd(text));
}

/// Make sure `n` desktops exist and apply configured names.
pub fn ensure(n: u32) {
    let Some(mut c) = count() else { return };
    set_status(true, None);
    while c < n {
        if winvd::create_desktop().is_err() {
            break;
        }
        c += 1;
    }
    let cfg = APP.config.load();
    for (i, name) in cfg.virtual_desktops.names.iter().enumerate() {
        if !name.is_empty() && (i as u32) < c {
            let _ = winvd::get_desktop(i as u32).set_name(name);
        }
    }
}

pub fn switch(idx1: u32) {
    let target = idx1.saturating_sub(1);
    let Some(n) = count() else { return fallback_switch(target) };
    if target >= n {
        ensure(target + 1);
    }
    if current() == Some(target) {
        osd(target);
        return;
    }
    match winvd::switch_desktop(target) {
        Ok(()) => osd(target),
        Err(e) => {
            tracing::warn!("switch_desktop failed: {e:?}; using keyboard fallback");
            fallback_switch(target);
        }
    }
}

fn fallback_switch(target: u32) {
    let Some(cur) = current() else { return };
    let diff = target as i32 - cur as i32;
    let key = if diff > 0 { vk::RIGHT } else { vk::LEFT };
    for _ in 0..diff.abs() {
        input::send_combo(Combo {
            mods: m::CTRL | m::WIN,
            key,
        });
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    osd(target);
}

pub fn step(delta: i32) {
    let (Some(cur), Some(n)) = (current(), count()) else { return };
    let wrap = APP.config.load().virtual_desktops.wrap_around;
    let mut t = cur as i32 + delta;
    if t < 0 {
        if !wrap {
            return;
        }
        t = n as i32 - 1;
    }
    if t >= n as i32 {
        if !wrap {
            return;
        }
        t = 0;
    }
    switch(t as u32 + 1);
}

pub fn move_window(idx1: u32, follow: bool) {
    let Some(h) = wm::target_window() else { return };
    let target = idx1.saturating_sub(1);
    if let Some(n) = count() {
        if target >= n {
            ensure(target + 1);
        }
    }
    match winvd::move_window_to_desktop(target, &vd_hwnd(h)) {
        Ok(()) => {
            if follow {
                let _ = winvd::switch_desktop(target);
                std::thread::sleep(std::time::Duration::from_millis(80));
                wm::force_foreground(h);
                osd(target);
            } else {
                dispatch(Job::Osd(format!("Moved to Desktop {}", target + 1)));
            }
        }
        Err(e) => {
            tracing::warn!("move_window_to_desktop failed: {e:?}");
            dispatch(Job::Osd("Could not move window (virtual desktop API unavailable)".into()));
        }
    }
}

pub fn move_window_step(delta: i32, follow: bool) {
    let (Some(cur), Some(n)) = (current(), count()) else { return };
    let t = cur as i32 + delta;
    if t < 0 || t >= n as i32 {
        return;
    }
    move_window(t as u32 + 1, follow);
}

pub fn toggle_pin() {
    let Some(h) = wm::target_window() else { return };
    let vh = vd_hwnd(h);
    let pinned = winvd::is_pinned_window(vh).unwrap_or(false);
    let r = if pinned { winvd::unpin_window(vh) } else { winvd::pin_window(vh) };
    if r.is_ok() {
        dispatch(Job::Osd(if pinned {
            "Window: this desktop only".into()
        } else {
            "Window: all desktops".into()
        }));
    }
}

pub fn create() {
    if winvd::create_desktop().is_ok() {
        if let Some(n) = count() {
            let _ = winvd::switch_desktop(n - 1);
            osd(n - 1);
        }
    }
}

pub fn remove() {
    let (Some(cur), Some(n)) = (current(), count()) else { return };
    if n <= 1 {
        return;
    }
    let fallback = if cur == 0 { 1 } else { cur - 1 };
    let _ = winvd::remove_desktop(cur, fallback);
}

/// 1-based desktop index of a window (for the window switcher).
pub fn desktop_of(h: HWND) -> Option<u32> {
    winvd::get_desktop_by_window(vd_hwnd(h))
        .ok()
        .and_then(|d| d.get_index().ok())
        .map(|i| i + 1)
}

pub fn switch_to_window(h: HWND) {
    if let Some(d) = desktop_of(h) {
        if current().map(|c| c + 1) != Some(d) {
            let _ = winvd::switch_desktop(d - 1);
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    }
    wm::force_foreground(h);
}

/// Apply desktop rules to a newly shown window.
pub fn on_new_window(h: HWND) {
    let cfg = APP.config.load();
    if !cfg.virtual_desktops.enabled || cfg.virtual_desktops.rules.is_empty() || !win::is_app_window(h) {
        return;
    }
    let proc_name = win::process_name(win::window_pid(h)).to_lowercase();
    for r in &cfg.virtual_desktops.rules {
        if r.process.to_lowercase() != proc_name {
            continue;
        }
        if r.pin {
            let _ = winvd::pin_window(vd_hwnd(h));
        }
        if let Some(d) = r.desktop {
            if let Some(n) = count() {
                if d >= 1 && d <= n {
                    let _ = winvd::move_window_to_desktop(d - 1, &vd_hwnd(h));
                }
            }
        }
        break;
    }
}
