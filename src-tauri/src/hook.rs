//! The hook thread: WH_KEYBOARD_LL + WH_MOUSE_LL and a message loop.
//!
//! Everything here must return quickly (Windows silently removes a low-level
//! hook that exceeds LowLevelHooksTimeout). Heavy work goes to the dispatcher
//! thread through a channel; window moves use SWP_ASYNCWINDOWPOS.

use crate::rawinput;
use crate::state::{APP, Job, dispatch};
use crate::win::{self, input};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use tachyon_core::Action;
use tachyon_core::action::InternalAction;
use tachyon_core::engine::{Decision, Effect, Engine, Env, Stroke};
use tachyon_core::keys::{self, m, vk};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{HKL, MAPVK_VK_TO_CHAR, MapVirtualKeyExW};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_APP_RELOAD: u32 = WM_APP + 1;
const WM_APP_LAYER: u32 = WM_APP + 2;
const WM_APP_PAUSE: u32 = WM_APP + 3;

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::new());
    static MOUSE: RefCell<MouseState> = RefCell::new(MouseState::default());
    static TIMER: RefCell<usize> = const { RefCell::new(0) };
}

#[derive(Default)]
struct MouseState {
    buttons: u32,
    gesture: Option<Track>,
    button_gesture: Option<Track>,
    drag: Option<Drag>,
    wheel_acc: f64,
    hwheel_acc: f64,
    ptr_acc: (f64, f64),
}

#[derive(Clone, Copy)]
struct Track {
    start: POINT,
    last: POINT,
}

#[derive(Clone, Copy)]
struct Drag {
    hwnd: isize,
    button: u32,
    start_pt: POINT,
    start: RECT,
    resize: Option<(bool, bool)>,
}

pub fn start() {
    std::thread::Builder::new()
        .name("tachyon-hooks".into())
        .spawn(|| unsafe {
            let _ = windows::Win32::System::Threading::SetThreadPriority(
                windows::Win32::System::Threading::GetCurrentThread(),
                windows::Win32::System::Threading::THREAD_PRIORITY_TIME_CRITICAL,
            );
            APP.hook_thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
            let hmod = GetModuleHandleW(None).ok().map(|h| h.into());
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), hmod, 0);
            let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
            if kb.is_err() || ms.is_err() {
                tracing::error!("failed to install hooks: kb={:?} mouse={:?}", kb.as_ref().err(), ms.as_ref().err());
            } else {
                tracing::info!("keyboard and mouse hooks installed");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                match msg.message {
                    WM_TIMER => {
                        let c = APP.compiled.load();
                        let fg = APP.foreground.load();
                        let nochar = |_: u16, _: bool| None;
                        let env = Env {
                            fg: &fg,
                            char_for: &nochar,
                        };
                        let e = ENGINE.with(|e| e.borrow_mut().on_timer(&c, &env));
                        apply(e);
                    }
                    WM_APP_RELOAD => {
                        let e = ENGINE.with(|e| e.borrow_mut().release_all());
                        apply(e);
                    }
                    WM_APP_LAYER => {
                        ENGINE.with(|e| e.borrow_mut().toggle_layer(msg.wParam.0));
                    }
                    WM_APP_PAUSE => {
                        let p = msg.wParam.0 != 0;
                        let e = ENGINE.with(|e| e.borrow_mut().set_paused(p));
                        apply(e);
                        set_paused_state(p);
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if let Ok(h) = kb {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Ok(h) = ms {
                let _ = UnhookWindowsHookEx(h);
            }
        })
        .expect("spawn hook thread");
}

fn post(msg: u32, w: usize) {
    let tid = APP.hook_thread_id.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, msg, WPARAM(w), LPARAM(0));
        }
    }
}

pub fn notify_reload() {
    post(WM_APP_RELOAD, 0);
}

pub fn toggle_layer(idx: usize) {
    post(WM_APP_LAYER, idx);
}

pub fn set_paused(p: bool) {
    post(WM_APP_PAUSE, p as usize);
}

pub fn stop() {
    let tid = APP.hook_thread_id.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn set_paused_state(p: bool) {
    APP.hooks_paused.store(p, Ordering::SeqCst);
    APP.status.lock().hooks_paused = p;
    rawinput::on_pause_changed(p);
    dispatch(Job::Osd(if p { "Tachyon paused".into() } else { "Tachyon resumed".into() }));
    if let Some(h) = crate::state::handle() {
        use tauri::Emitter;
        let _ = h.emit("status-changed", ());
    }
    crate::tray::refresh();
}

fn apply(effects: Vec<Effect>) {
    for e in effects {
        match e {
            Effect::Inject(strokes) => {
                let mut rest = Vec::with_capacity(strokes.len());
                for s in strokes {
                    if s.vk == vk::IME_ON || s.vk == vk::IME_OFF {
                        if !s.up {
                            dispatch(Job::ImeSet(s.vk == vk::IME_ON));
                        }
                    } else {
                        rest.push(s);
                    }
                }
                input::send_strokes(&rest);
            }
            Effect::Run(Action::Internal(InternalAction::HooksPaused(p))) => set_paused_state(p),
            Effect::Run(a) => dispatch(Job::Action(a)),
            Effect::SetTimer(ms) => TIMER.with(|t| unsafe {
                let mut t = t.borrow_mut();
                *t = SetTimer(None, *t, ms, None);
            }),
            Effect::KillTimer => TIMER.with(|t| unsafe {
                let mut t = t.borrow_mut();
                if *t != 0 {
                    let _ = KillTimer(None, *t);
                    *t = 0;
                }
            }),
        }
    }
}

fn char_for(hkl: isize) -> impl Fn(u16, bool) -> Option<char> {
    move |v: u16, shift: bool| {
        let r = unsafe { MapVirtualKeyExW(v as u32, MAPVK_VK_TO_CHAR, Some(HKL(hkl as *mut _))) };
        if r == 0 || r & 0x8000_0000 != 0 {
            return None;
        }
        char::from_u32(r & 0xFFFF).map(|c| if shift { c } else { c.to_ascii_lowercase() })
    }
}

unsafe extern "system" fn kb_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if (k.flags & LLKHF_INJECTED).0 != 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let vkc = k.vkCode as u16;
        if vkc == 0xE7 || vkc == 0xFF || vkc == 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let msg = wparam.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let capture = APP.key_capture.load(Ordering::Relaxed);
        if capture || APP.key_tester.load(Ordering::Relaxed) {
            dispatch(Job::KeyEvent { vk: vkc, down });
        }
        if capture {
            // recording a shortcut in settings: nothing else sees the key-down
            // (key-ups pass so the OS never keeps a key "stuck")
            if down {
                return LRESULT(1);
            }
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let compiled = APP.compiled.load();
        let fg = APP.foreground.load();
        let cf = char_for(APP.foreground_hkl.load(Ordering::Relaxed));
        let env = Env { fg: &fg, char_for: &cf };
        let mut decision = ENGINE.with(|e| e.borrow_mut().on_key(&compiled, vkc, down, &env));
        gesture_key(vkc, down, &mut decision);
        let suppress = decision.suppress;
        apply(decision.effects);
        if suppress {
            LRESULT(1)
        } else {
            CallNextHookEx(None, code, wparam, lparam)
        }
    }
}

// ============================================================================ gestures

#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    Mod(u8),
    RButton,
    MButton,
    None,
}

fn trigger() -> Trigger {
    let cfg = APP.config.load();
    let g = &cfg.mouse.gestures;
    if !cfg.mouse.enabled || !g.enabled {
        return Trigger::None;
    }
    match g.trigger.to_ascii_lowercase().as_str() {
        "rbutton" | "right" => Trigger::RButton,
        "mbutton" | "middle" => Trigger::MButton,
        "shift" => Trigger::Mod(m::SHIFT),
        "ctrl" | "control" => Trigger::Mod(m::CTRL),
        "alt" => Trigger::Mod(m::ALT),
        "win" => Trigger::Mod(m::WIN),
        _ => Trigger::None,
    }
}

fn direction(dx: i32, dy: i32) -> &'static str {
    let ang = (-(dy as f64)).atan2(dx as f64).to_degrees();
    let a = if ang < 0.0 { ang + 360.0 } else { ang };
    const NAMES: [&str; 8] = ["Right", "UpRight", "Up", "UpLeft", "Left", "DownLeft", "Down", "DownRight"];
    NAMES[(((a + 22.5) / 45.0) as usize) % 8]
}

/// Evaluate a finished gesture; returns true if an action fired.
fn finish_gesture(t: Track) -> bool {
    let cfg = APP.config.load();
    let dx = t.last.x - t.start.x;
    let dy = t.last.y - t.start.y;
    let dist = ((dx * dx + dy * dy) as f64).sqrt();
    if dist < cfg.mouse.gestures.threshold_px.max(10) as f64 {
        return false;
    }
    let dir = direction(dx, dy);
    if let Some(a) = cfg.mouse.gestures.bindings.get(dir) {
        dispatch(Job::Osd(format!("Gesture · {}", arrow(dir))));
        dispatch(Job::Action(a.0.clone()));
        true
    } else {
        false
    }
}

fn arrow(dir: &str) -> &'static str {
    match dir {
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        "UpLeft" => "↖",
        "UpRight" => "↗",
        "DownLeft" => "↙",
        _ => "↘",
    }
}

fn gesture_key(vkc: u16, down: bool, decision: &mut Decision) {
    let Trigger::Mod(bit) = trigger() else { return };
    let is_trigger = keys::modifier_bit(vkc) == Some(bit);
    MOUSE.with(|st| {
        let mut st = st.borrow_mut();
        if down {
            if !is_trigger {
                st.gesture = None;
            }
            return;
        }
        if !is_trigger {
            return;
        }
        if let Some(t) = st.gesture.take() {
            if finish_gesture(t) {
                // a lone modifier release after a gesture: mask it (IME / menu / Start)
                let mask = vec![Stroke::down(vk::MASK), Stroke::up(vk::MASK)];
                if decision.suppress {
                    decision.effects.insert(0, Effect::Inject(mask));
                } else {
                    decision.suppress = true;
                    let mut s = mask;
                    s.push(Stroke::up(vkc));
                    decision.effects.push(Effect::Inject(s));
                }
            }
        }
    });
}

// ============================================================================ mouse

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if ms.flags & LLMHF_INJECTED != 0 || APP.hooks_paused.load(Ordering::Relaxed) {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let msg = wparam.0 as u32;
        let suppress = MOUSE.with(|st| handle_mouse(&mut st.borrow_mut(), msg, ms));
        if suppress {
            LRESULT(1)
        } else {
            CallNextHookEx(None, code, wparam, lparam)
        }
    }
}

fn button_bit(msg: u32) -> u32 {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
        WM_RBUTTONDOWN | WM_RBUTTONUP => 2,
        WM_MBUTTONDOWN | WM_MBUTTONUP => 4,
        WM_XBUTTONDOWN | WM_XBUTTONUP => 8,
        _ => 0,
    }
}

fn handle_mouse(st: &mut MouseState, msg: u32, ms: &MSLLHOOKSTRUCT) -> bool {
    let cfg = APP.config.load();
    let pt = ms.pt;
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
            st.buttons |= button_bit(msg);
            let compiled = APP.compiled.load();
            let e = ENGINE.with(|e| e.borrow_mut().on_mouse_button(&compiled));
            apply(e);
            st.gesture = None;
            let mods = ENGINE.with(|e| e.borrow().mods());
            let da = &cfg.window_manager.drag_anywhere;
            if cfg.mouse.enabled && da.enabled && st.drag.is_none() {
                if let Some(bit) = keys::Combo::parse(&da.modifier)
                    .ok()
                    .map(|c| c.mods | keys::modifier_bit(c.key).unwrap_or(0))
                {
                    let want = msg == WM_LBUTTONDOWN || (msg == WM_RBUTTONDOWN && da.resize_with_right_button);
                    if want && bit != 0 && mods & bit == bit && start_drag(st, msg, pt) {
                        ENGINE.with(|e| e.borrow_mut().note_consumed());
                        return true;
                    }
                }
            }
            let trig = trigger();
            if (trig == Trigger::RButton && msg == WM_RBUTTONDOWN) || (trig == Trigger::MButton && msg == WM_MBUTTONDOWN) {
                if st.buttons == button_bit(msg) {
                    st.button_gesture = Some(Track { start: pt, last: pt });
                    return true;
                }
            }
            false
        }
        WM_MOUSEMOVE => {
            if let Some(d) = st.drag {
                drag_to(&d, pt);
                return false;
            }
            if let Some(t) = st.button_gesture.as_mut() {
                t.last = pt;
            }
            if let Trigger::Mod(bit) = trigger() {
                let held = ENGINE.with(|e| e.borrow().mods()) & bit != 0;
                if held && st.buttons == 0 {
                    match st.gesture.as_mut() {
                        Some(t) => t.last = pt,
                        None => st.gesture = Some(Track { start: pt, last: pt }),
                    }
                } else {
                    st.gesture = None;
                }
            }
            if let Some(p) = rawinput::custom_pointer() {
                let mut cur = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                }
                let dx = (pt.x - cur.x) as f64;
                let dy = (pt.y - cur.y) as f64;
                if dx == 0.0 && dy == 0.0 {
                    return false;
                }
                let f = p.factor((dx * dx + dy * dy).sqrt());
                st.ptr_acc.0 += dx * f;
                st.ptr_acc.1 += dy * f;
                let mx = st.ptr_acc.0.trunc();
                let my = st.ptr_acc.1.trunc();
                st.ptr_acc.0 -= mx;
                st.ptr_acc.1 -= my;
                input::move_abs(cur.x + mx as i32, cur.y + my as i32);
                return true;
            }
            false
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
            st.buttons &= !button_bit(msg);
            if let Some(d) = st.drag {
                if d.button == button_bit(msg) {
                    st.drag = None;
                    return true;
                }
            }
            if let Some(t) = st.button_gesture {
                let trig = trigger();
                let matches = (trig == Trigger::RButton && msg == WM_RBUTTONUP) || (trig == Trigger::MButton && msg == WM_MBUTTONUP);
                if matches {
                    st.button_gesture = None;
                    if !finish_gesture(t) {
                        if msg == WM_RBUTTONUP {
                            input::right_click();
                        } else {
                            return false;
                        }
                    }
                    return true;
                }
            }
            false
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let Some(s) = rawinput::current_scroll() else { return false };
            let horiz = msg == WM_MOUSEHWHEEL;
            let rev = if horiz { s.reverse_horizontal } else { s.reverse };
            if !rev && (s.speed - 1.0).abs() < 1e-3 {
                return false;
            }
            let delta = (ms.mouseData >> 16) as u16 as i16 as f64;
            let v = delta * s.speed * if rev { -1.0 } else { 1.0 };
            let acc = if horiz { &mut st.hwheel_acc } else { &mut st.wheel_acc };
            *acc += v;
            let out = acc.trunc();
            *acc -= out;
            if out != 0.0 {
                input::wheel(out as i32, horiz);
            }
            true
        }
        _ => false,
    }
}

fn start_drag(st: &mut MouseState, msg: u32, pt: POINT) -> bool {
    unsafe {
        let h = win::root(WindowFromPoint(pt));
        if h.0.is_null() || win::is_own_window(h) {
            return false;
        }
        let class = win::window_class(h);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        let mut r = RECT::default();
        if IsZoomed(h).as_bool() {
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(h, &mut wp).is_err() {
                return false;
            }
            let w = wp.rcNormalPosition.right - wp.rcNormalPosition.left;
            let hh = wp.rcNormalPosition.bottom - wp.rcNormalPosition.top;
            let _ = ShowWindowAsync(h, SW_RESTORE);
            r = RECT {
                left: pt.x - w / 2,
                top: pt.y - 12,
                right: pt.x - w / 2 + w,
                bottom: pt.y - 12 + hh,
            };
            let _ = SetWindowPos(h, None, r.left, r.top, w, hh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        } else if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let resize = if msg == WM_RBUTTONDOWN {
            let cx = (r.left + r.right) / 2;
            let cy = (r.top + r.bottom) / 2;
            Some((pt.x < cx, pt.y < cy))
        } else {
            None
        };
        st.drag = Some(Drag {
            hwnd: win::hval(h),
            button: button_bit(msg),
            start_pt: pt,
            start: r,
            resize,
        });
        true
    }
}

fn drag_to(d: &Drag, pt: POINT) {
    let dx = pt.x - d.start_pt.x;
    let dy = pt.y - d.start_pt.y;
    let h: HWND = win::hwnd(d.hwnd);
    let r = d.start;
    unsafe {
        match d.resize {
            None => {
                let _ = SetWindowPos(
                    h,
                    None,
                    r.left + dx,
                    r.top + dy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
            Some((left, top)) => {
                let (mut l, mut t, mut rr, mut b) = (r.left, r.top, r.right, r.bottom);
                if left {
                    l += dx
                } else {
                    rr += dx
                }
                if top {
                    t += dy
                } else {
                    b += dy
                }
                if rr - l < 160 || b - t < 100 {
                    return;
                }
                let _ = SetWindowPos(h, None, l, t, rr - l, b - t, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }
}
