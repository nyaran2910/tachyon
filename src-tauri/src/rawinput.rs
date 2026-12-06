//! Per-device mouse settings (LinearMouse style) without a driver.
//!
//! Raw Input tells us which physical mouse is moving. When the active device
//! changes we switch the *session* pointer settings (SPI_SETMOUSESPEED /
//! SPI_SETMOUSE, never persisted) to that device's profile, so Windows' own
//! pointer pipeline applies them. Custom curves set Windows to 1:1 (speed 10,
//! no acceleration) and the mouse hook rescales movement itself. Scroll
//! settings are applied by the mouse hook using the active device's profile.

use crate::state::APP;
use crate::win;
use arc_swap::ArcSwapOption;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use tachyon_core::config::{DeviceProfile, Scroll};
use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetManufacturerString, HidD_GetProductString};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_SETMOUSE, SPI_SETMOUSESPEED, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::PCWSTR;

pub struct PointerRt {
    multiplier: f64,
    curve: Vec<[f64; 2]>,
}

impl PointerRt {
    pub fn factor(&self, speed: f64) -> f64 {
        let c = &self.curve;
        let curve = if c.is_empty() {
            1.0
        } else if speed <= c[0][0] {
            c[0][1]
        } else if speed >= c[c.len() - 1][0] {
            c[c.len() - 1][1]
        } else {
            let mut v = 1.0;
            for w in c.windows(2) {
                if speed >= w[0][0] && speed <= w[1][0] {
                    let t = (speed - w[0][0]) / (w[1][0] - w[0][0]).max(1e-9);
                    v = w[0][1] + t * (w[1][1] - w[0][1]);
                    break;
                }
            }
            v
        };
        self.multiplier * curve
    }
}

static CUSTOM: ArcSwapOption<PointerRt> = ArcSwapOption::const_empty();
static SCROLL: ArcSwapOption<Scroll> = ArcSwapOption::const_empty();
static CURRENT: AtomicIsize = AtomicIsize::new(-1);
static NAMES: LazyLock<Mutex<HashMap<isize, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static REAL_CACHE: LazyLock<Mutex<HashMap<isize, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static ORIGINAL: Mutex<Option<(u32, [i32; 3])>> = Mutex::new(None);
static APPLIED: Mutex<Option<String>> = Mutex::new(None);

pub fn custom_pointer() -> Option<Arc<PointerRt>> {
    CUSTOM.load_full()
}

pub fn current_scroll() -> Option<Arc<Scroll>> {
    SCROLL.load_full()
}

fn spi_get() -> (u32, [i32; 3]) {
    let mut speed: u32 = 10;
    let mut mouse = [6i32, 10, 1];
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETMOUSESPEED,
            0,
            Some(&mut speed as *mut u32 as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let _ = SystemParametersInfoW(
            SPI_GETMOUSE,
            0,
            Some(mouse.as_mut_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    (speed, mouse)
}

fn spi_set(speed: u32, mouse: [i32; 3]) {
    let mut mouse = mouse;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            Some(speed.clamp(1, 20) as usize as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let _ = SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            Some(mouse.as_mut_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
}

/// Register for WM_INPUT on the message window (call on the win32 event thread).
pub fn register(hwnd: HWND) {
    *ORIGINAL.lock() = Some(spi_get());
    let dev = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x02,
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: hwnd,
    };
    unsafe {
        if let Err(e) = RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32) {
            tracing::warn!("RegisterRawInputDevices failed: {e}");
        }
    }
}

/// Restore the user's own pointer settings (exit / pause / mouse disabled).
pub fn restore() {
    CUSTOM.store(None);
    SCROLL.store(None);
    crate::hook::set_custom_pointer_active(false);
    *APPLIED.lock() = None;
    if let Some((s, m)) = *ORIGINAL.lock() {
        spi_set(s, m);
    }
}

pub fn on_pause_changed(paused: bool) {
    if paused {
        restore();
    } else {
        reapply();
    }
}

/// Config changed: re-evaluate the profile of the current device.
pub fn reapply() {
    *APPLIED.lock() = Some("<force>".into());
    let cur = CURRENT.load(Ordering::Relaxed);
    if cur >= 0 {
        switch_to(cur);
    } else {
        apply_profile(None);
    }
}

pub fn on_input(lparam: LPARAM) {
    unsafe {
        let hdr = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let mut stack_buf = [0u8; 128];
        let mut size = stack_buf.len() as u32;
        let got = GetRawInputData(
            HRAWINPUT(lparam.0 as *mut c_void),
            RID_INPUT,
            Some(stack_buf.as_mut_ptr() as *mut c_void),
            &mut size,
            hdr,
        );
        if got == u32::MAX || got < hdr {
            return;
        }
        let ri = &*(stack_buf.as_ptr() as *const RAWINPUT);
        if ri.header.dwType != RIM_TYPEMOUSE.0 {
            return;
        }
        let mouse = ri.data.mouse;
        let flags = mouse.Anonymous.Anonymous.usButtonFlags as u32;
        let moved = mouse.lLastX != 0 || mouse.lLastY != 0;
        if !moved && flags & 0x0400 == 0 && flags & 0x0800 == 0 {
            return;
        }
        let dev = ri.header.hDevice.0 as isize;
        if dev != 0 && !is_real_mouse_handle(dev) {
            return;
        }
        if CURRENT.swap(dev, Ordering::Relaxed) != dev {
            switch_to(dev);
        }
    }
}

fn device_name(dev: isize) -> String {
    if let Some(n) = NAMES.lock().get(&dev) {
        return n.clone();
    }
    let name = unsafe {
        let mut size = 0u32;
        GetRawInputDeviceInfoW(Some(HANDLE(dev as *mut c_void)), RIDI_DEVICENAME, None, &mut size);
        let mut buf = vec![0u16; size as usize + 1];
        GetRawInputDeviceInfoW(
            Some(HANDLE(dev as *mut c_void)),
            RIDI_DEVICENAME,
            Some(buf.as_mut_ptr() as *mut c_void),
            &mut size,
        );
        win::from_wide(&buf)
    };
    NAMES.lock().insert(dev, name.clone());
    name
}

fn hex_after(name: &str, key: &str) -> Option<String> {
    let up = name.to_uppercase();
    let i = up.find(key)? + key.len();
    up.get(i..i + 4).map(|s| s.to_string())
}

fn profile_for(name: &str, profiles: &[DeviceProfile]) -> Option<usize> {
    let vid = hex_after(name, "VID_");
    let pid = hex_after(name, "PID_");
    let lname = name.to_lowercase();
    profiles.iter().position(|p| {
        let m = &p.matcher;
        if m.default {
            return true;
        }
        let mut any = false;
        if let Some(v) = &m.vid {
            any = true;
            if vid.as_deref() != Some(v.to_uppercase().as_str()) {
                return false;
            }
        }
        if let Some(v) = &m.pid {
            any = true;
            if pid.as_deref() != Some(v.to_uppercase().as_str()) {
                return false;
            }
        }
        if let Some(s) = &m.name_contains {
            any = true;
            let pn = product_name(name).unwrap_or_default().to_lowercase();
            if !lname.contains(&s.to_lowercase()) && !pn.contains(&s.to_lowercase()) {
                return false;
            }
        }
        any
    })
}

fn switch_to(dev: isize) {
    let name = if dev == 0 { String::new() } else { device_name(dev) };
    let cfg = APP.config.load();
    let profile = if cfg.mouse.enabled {
        profile_for(&name, &cfg.mouse.devices).map(|i| cfg.mouse.devices[i].clone())
    } else {
        None
    };
    let key = format!("{name}|{:?}", profile.as_ref().map(|p| format!("{:?}{:?}", p.pointer, p.scroll)));
    {
        let mut ap = APPLIED.lock();
        if ap.as_deref() == Some(key.as_str()) {
            return;
        }
        *ap = Some(key);
    }
    tracing::debug!("active mouse: {name} profile={:?}", profile.as_ref().and_then(|p| p.name.clone()));
    apply_profile(profile.as_ref());
}

fn apply_profile(p: Option<&DeviceProfile>) {
    if APP.hooks_paused.load(Ordering::Relaxed) {
        return;
    }
    // never touch pointer settings before we know the user's own values
    let Some(original) = *ORIGINAL.lock() else { return };
    match p.and_then(|p| p.pointer.as_ref()) {
        Some(ptr) if ptr.is_custom() => {
            spi_set(10, [0, 0, 0]);
            CUSTOM.store(Some(Arc::new(PointerRt {
                multiplier: ptr.multiplier,
                curve: ptr.curve.clone(),
            })));
            crate::hook::set_custom_pointer_active(true);
        }
        Some(ptr) => {
            spi_set(ptr.speed, if ptr.acceleration { [6, 10, 1] } else { [0, 0, 0] });
            CUSTOM.store(None);
            crate::hook::set_custom_pointer_active(false);
        }
        None => {
            spi_set(original.0, original.1);
            CUSTOM.store(None);
            crate::hook::set_custom_pointer_active(false);
        }
    }
    SCROLL.store(p.and_then(|p| p.scroll.clone()).map(Arc::new));
}

fn product_name(path: &str) -> Option<String> {
    unsafe {
        let w = win::wide(path);
        let h = CreateFileW(
            PCWSTR(w.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut buf = [0u16; 128];
        let mut mbuf = [0u16; 128];
        let ok = HidD_GetProductString(h, buf.as_mut_ptr() as *mut c_void, 256);
        let okm = HidD_GetManufacturerString(h, mbuf.as_mut_ptr() as *mut c_void, 256);
        let _ = CloseHandle(h);
        let product = if ok { win::from_wide(&buf) } else { String::new() };
        let maker = if okm { win::from_wide(&mbuf) } else { String::new() };
        let s = format!("{maker} {product}").trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MouseDevice {
    pub path: String,
    pub product: Option<String>,
    pub vid: Option<String>,
    pub pid: Option<String>,
    pub active: bool,
    pub filtered: bool,
    pub filter_reason: Option<String>,
}

fn interface_prefix(path: &str) -> Option<String> {
    let up = path.to_uppercase();
    let v_pos = up.find("VID_")?;
    let rest = &up[v_pos..];
    let end = rest.find("&COL").or_else(|| rest.find('#')).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn collect_sibling_device_sets() -> (HashSet<String>, HashSet<(String, String)>) {
    let mut kb_ifaces = HashSet::new();
    let mut gamepad_vp = HashSet::new();
    unsafe {
        let mut n = 0u32;
        let cb = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        GetRawInputDeviceList(None, &mut n, cb);
        if n == 0 {
            return (kb_ifaces, gamepad_vp);
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut n, cb);
        if got == u32::MAX {
            return (kb_ifaces, gamepad_vp);
        }
        for d in list.iter().take(got as usize) {
            let dev = d.hDevice.0 as isize;
            let path = device_name(dev);
            if path.is_empty() {
                continue;
            }
            if d.dwType == RIM_TYPEKEYBOARD {
                if let Some(pref) = interface_prefix(&path) {
                    kb_ifaces.insert(pref);
                }
            } else if d.dwType == RIM_TYPEHID {
                let mut info = RID_DEVICE_INFO::default();
                info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
                let mut sz = info.cbSize;
                let ok = GetRawInputDeviceInfoW(
                    Some(d.hDevice),
                    RIDI_DEVICEINFO,
                    Some(&mut info as *mut _ as *mut c_void),
                    &mut sz,
                );
                let is_gamepad_usage = ok != u32::MAX
                    && info.Anonymous.hid.usUsagePage == 0x01
                    && matches!(info.Anonymous.hid.usUsage, 0x04 | 0x05 | 0x08);
                let is_xinput = path.to_uppercase().contains("&IG_");
                if is_gamepad_usage || is_xinput {
                    if let (Some(v), Some(p)) = (hex_after(&path, "VID_"), hex_after(&path, "PID_")) {
                        gamepad_vp.insert((v, p));
                    }
                }
            }
        }
    }
    (kb_ifaces, gamepad_vp)
}

fn classify_mouse(
    path: &str,
    product: Option<&str>,
    vid: Option<&str>,
    pid: Option<&str>,
    kb_ifaces: &HashSet<String>,
    gamepad_vp: &HashSet<(String, String)>,
) -> Option<&'static str> {
    let up = path.to_uppercase();
    if up.contains("RDP_MOU") || up.contains("ROOT#") || up.contains("TERMINAL") {
        return Some("virtual/remote device");
    }
    let pname = product.unwrap_or("").to_lowercase();
    let explicit_mouse = [
        "mouse",
        "trackball",
        "trackpad",
        "touchpad",
        "pointing",
        "mx master",
        "mx vertical",
        "mx ergo",
        "mx anywhere",
        "deathadder",
        "viper",
        "basilisk",
        "superlight",
        "g pro",
        "g502",
        "g305",
        "aerox",
        "kensington",
        "elecom",
        "protoarc",
        "ploopy",
    ]
    .iter()
    .any(|k| pname.contains(k));
    if explicit_mouse {
        return None;
    }
    let non_mouse_name = [
        "controller",
        "gamepad",
        "joystick",
        "xbox",
        "playstation",
        "dualsense",
        "dualshock",
        "8bitdo",
        "keyboard",
        "keychron",
        "hhkb",
        "realforce",
        "wooting",
        "nuphy",
        "akko",
        "ducky",
        "filco",
        "leopold",
        "qmk",
    ]
    .iter()
    .any(|k| pname.contains(k));
    if non_mouse_name {
        return Some("keyboard or game controller");
    }
    if let (Some(v), Some(p)) = (vid, pid) {
        if gamepad_vp.contains(&(v.to_string(), p.to_string())) {
            return Some("game controller HID interface");
        }
    }
    if up.contains("&COL") {
        if let Some(pref) = interface_prefix(path) {
            if kb_ifaces.contains(&pref) {
                return Some("keyboard virtual mouse collection");
            }
        }
    }
    None
}

fn is_real_mouse_handle(dev: isize) -> bool {
    if let Some(&cached) = REAL_CACHE.lock().get(&dev) {
        return cached;
    }
    let path = device_name(dev);
    if path.is_empty() {
        return true;
    }
    let (kb_ifaces, gamepad_vp) = collect_sibling_device_sets();
    let prod = product_name(&path);
    let vid = hex_after(&path, "VID_");
    let pid = hex_after(&path, "PID_");
    let real = classify_mouse(&path, prod.as_deref(), vid.as_deref(), pid.as_deref(), &kb_ifaces, &gamepad_vp).is_none();
    REAL_CACHE.lock().insert(dev, real);
    real
}

pub fn list_devices(include_all: bool) -> Vec<MouseDevice> {
    let mut out = vec![];
    let (kb_ifaces, gamepad_vp) = collect_sibling_device_sets();
    unsafe {
        let mut n = 0u32;
        let cb = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        GetRawInputDeviceList(None, &mut n, cb);
        let mut list = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut n, cb);
        if got == u32::MAX {
            return out;
        }
        let cur = CURRENT.load(Ordering::Relaxed);
        for d in list.iter().take(got as usize) {
            if d.dwType != RIM_TYPEMOUSE {
                continue;
            }
            let dev = d.hDevice.0 as isize;
            let path = device_name(dev);
            if path.is_empty() || path.to_uppercase().contains("RDP_MOU") {
                continue;
            }
            let product = product_name(&path);
            let vid = hex_after(&path, "VID_");
            let pid = hex_after(&path, "PID_");
            let reason = classify_mouse(&path, product.as_deref(), vid.as_deref(), pid.as_deref(), &kb_ifaces, &gamepad_vp);
            let filtered = reason.is_some();
            REAL_CACHE.lock().insert(dev, !filtered);
            if filtered && !include_all {
                continue;
            }
            out.push(MouseDevice {
                product,
                vid,
                pid,
                active: dev == cur,
                filtered,
                filter_reason: reason.map(|s| s.to_string()),
                path,
            });
        }
    }
    out
}
