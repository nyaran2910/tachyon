//! Low-level input hooks on dedicated, isolated threads:
//! - `tachyon-kb-hook`:    WH_KEYBOARD_LL (keyboard state machine, tap/hold, hotkeys)
//! - `tachyon-mouse-hook`: WH_MOUSE_LL    (O(1) zero-alloc WM_MOUSEMOVE fast path)
//! - `tachyon-drag`:       coalesced window move/resize worker for dragAnywhere
//!
//! Isolating the mouse hook from keyboard SendInput and moving SetWindowPos off
//! WH_MOUSE_LL keeps cursor tracking and window resizing completely lag-free even
//! on high-polling-rate (1000Hz+) mice.

use crate::rawinput;
use crate::state::{APP, Job, dispatch};
use crate::win::{self, input};
use crate::zones;
use parking_lot::Mutex;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::thread::Thread;
use tachyon_core::Action;
use tachyon_core::action::InternalAction;
use tachyon_core::engine::{Decision, Effect, Engine, Env, Stroke};
use tachyon_core::keys::{self, m, vk};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::{HKL, MAPVK_VK_TO_CHAR, MapVirtualKeyExW};
use windows::Win32::UI::WindowsAndMessaging::*;

// Keyboard hook thread messages
const WM_APP_RELOAD: u32 = WM_APP + 1;
const WM_APP_LAYER: u32 = WM_APP + 2;
const WM_APP_PAUSE: u32 = WM_APP + 3;
const WM_APP_RESET: u32 = WM_APP + 4;
const WM_APP_MOUSE_BTN: u32 = WM_APP + 5;
const WM_APP_CONSUMED: u32 = WM_APP + 6;

// Mouse hook thread messages
const WM_APP_MOUSE_RESET: u32 = WM_APP + 20;

// Bitmask for O(1) WM_MOUSEMOVE fast path
const FLAG_DRAG: u8 = 1 << 0;
const FLAG_BTN_GESTURE: u8 = 1 << 1;
const FLAG_MOD_GESTURE: u8 = 1 << 2;
const FLAG_CUSTOM_PTR: u8 = 1 << 3;

static MOUSE_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static MOUSE_FAST_FLAGS: AtomicU8 = AtomicU8::new(0);
/// Published by the keyboard hook thread so the mouse hook reads active modifiers lock-free.
static MODS: AtomicU8 = AtomicU8::new(0);
/// Published by the keyboard hook thread so the mouse hook only notifies on mouse-down when needed.
static HAS_PENDING: AtomicBool = AtomicBool::new(false);

/// Pre-parsed mouse config cached on reload (zero string/combo parsing inside WH_MOUSE_LL).
#[derive(Clone, Copy)]
struct MouseCfg {
    gesture_trigger: Trigger,
    drag_enabled: bool,
    drag_mod_bits: u8,
    drag_resize_right: bool,
}

static MOUSE_CFG: Mutex<MouseCfg> = Mutex::new(MouseCfg {
    gesture_trigger: Trigger::None,
    drag_enabled: false,
    drag_mod_bits: 0,
    drag_resize_right: true,
});

/// Modifier-triggered mouse gesture track shared between kb hook (key up/down) and mouse hook (move).
static MOD_GESTURE: Mutex<Option<Track>> = Mutex::new(None);

// Coalesced dragAnywhere state (written lock-free by WH_MOUSE_LL, consumed by `tachyon-drag`).
static DRAG_ACTIVE: Mutex<Option<Drag>> = Mutex::new(None);
static DRAG_PT_X: AtomicI32 = AtomicI32::new(0);
static DRAG_PT_Y: AtomicI32 = AtomicI32::new(0);
static DRAG_SEQ: AtomicU64 = AtomicU64::new(0);
static DRAG_THREAD: OnceLock<Thread> = OnceLock::new();

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::new());
    static MOUSE: RefCell<MouseState> = RefCell::new(MouseState::default());
    static TIMER: RefCell<usize> = const { RefCell::new(0) };
}

#[derive(Default)]
struct MouseState {
    buttons: u32,
    button_gesture: Option<Track>,
    drag_button: u32,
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
    start_pt: POINT,
    start: RECT,
    resize: Option<(bool, bool)>,
    restore_maximized: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    Mod(u8),
    RButton,
    MButton,
    None,
}

fn set_fast_flag(bit: u8, on: bool) {
    if on {
        MOUSE_FAST_FLAGS.fetch_or(bit, Ordering::Relaxed);
    } else {
        MOUSE_FAST_FLAGS.fetch_and(!bit, Ordering::Relaxed);
    }
}

pub fn set_custom_pointer_active(on: bool) {
    set_fast_flag(FLAG_CUSTOM_PTR, on);
}

fn refresh_mouse_cfg() {
    let cfg = APP.config.load();
    let g = &cfg.mouse.gestures;
    let gesture_trigger = if !cfg.mouse.enabled || !g.enabled {
        Trigger::None
    } else {
        match g.trigger.to_ascii_lowercase().as_str() {
            "rbutton" | "right" => Trigger::RButton,
            "mbutton" | "middle" => Trigger::MButton,
            "shift" => Trigger::Mod(m::SHIFT),
            "ctrl" | "control" => Trigger::Mod(m::CTRL),
            "alt" => Trigger::Mod(m::ALT),
            "win" => Trigger::Mod(m::WIN),
            _ => Trigger::None,
        }
    };
    let da = &cfg.window_manager.drag_anywhere;
    let drag_mod_bits = if cfg.mouse.enabled && da.enabled {
        keys::Combo::parse(&da.modifier)
            .ok()
            .map(|c| c.mods | keys::modifier_bit(c.key).unwrap_or(0))
            .unwrap_or(0)
    } else {
        0
    };
    *MOUSE_CFG.lock() = MouseCfg {
        gesture_trigger,
        drag_enabled: cfg.mouse.enabled && da.enabled && drag_mod_bits != 0,
        drag_mod_bits,
        drag_resize_right: da.resize_with_right_button,
    };
    set_fast_flag(FLAG_MOD_GESTURE, matches!(gesture_trigger, Trigger::Mod(_)));
}

pub fn start() {
    refresh_mouse_cfg();
    start_drag_worker();
    start_kb_thread();
    start_mouse_thread();
}

fn start_kb_thread() {
    std::thread::Builder::new()
        .name("tachyon-kb-hook".into())
        .spawn(|| unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            APP.hook_thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
            let hmod = GetModuleHandleW(None).ok().map(|h| h.into());
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), hmod, 0);
            if let Err(ref e) = kb {
                tracing::error!("failed to install keyboard hook: {e}");
            } else {
                tracing::info!("keyboard hook installed");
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
                            os_key_down: &input::is_key_down,
                        };
                        let e = ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            let eff = eng.on_timer(&c, &env);
                            publish_engine_flags(&eng);
                            eff
                        });
                        apply(e);
                    }
                    WM_APP_RELOAD | WM_APP_RESET => {
                        let e = ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            let eff = eng.release_all();
                            publish_engine_flags(&eng);
                            eff
                        });
                        *MOD_GESTURE.lock() = None;
                        apply(e);
                    }
                    WM_APP_LAYER => {
                        ENGINE.with(|eng| eng.borrow_mut().toggle_layer(msg.wParam.0));
                    }
                    WM_APP_PAUSE => {
                        let p = msg.wParam.0 != 0;
                        let e = ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            let eff = eng.set_paused(p);
                            publish_engine_flags(&eng);
                            eff
                        });
                        *MOD_GESTURE.lock() = None;
                        apply(e);
                        set_paused_state(p);
                    }
                    WM_APP_MOUSE_BTN => {
                        let c = APP.compiled.load();
                        let e = ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            let eff = eng.on_mouse_button(&c);
                            publish_engine_flags(&eng);
                            eff
                        });
                        apply(e);
                    }
                    WM_APP_CONSUMED => {
                        ENGINE.with(|eng| eng.borrow_mut().note_consumed());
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
        })
        .expect("spawn keyboard hook thread");
}

fn start_mouse_thread() {
    std::thread::Builder::new()
        .name("tachyon-mouse-hook".into())
        .spawn(|| unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            MOUSE_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
            let hmod = GetModuleHandleW(None).ok().map(|h| h.into());
            let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
            if let Err(ref e) = ms {
                tracing::error!("failed to install mouse hook: {e}");
            } else {
                tracing::info!("mouse hook installed");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                match msg.message {
                    WM_APP_MOUSE_RESET => {
                        MOUSE.with(|st| {
                            let mut st = st.borrow_mut();
                            st.buttons = 0;
                            st.button_gesture = None;
                            st.drag_button = 0;
                            st.wheel_acc = 0.0;
                            st.hwheel_acc = 0.0;
                            st.ptr_acc = (0.0, 0.0);
                        });
                        *DRAG_ACTIVE.lock() = None;
                        *MOD_GESTURE.lock() = None;
                        set_fast_flag(FLAG_DRAG | FLAG_BTN_GESTURE, false);
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if let Ok(h) = ms {
                let _ = UnhookWindowsHookEx(h);
            }
        })
        .expect("spawn mouse hook thread");
}

fn start_drag_worker() {
    let handle = std::thread::Builder::new()
        .name("tachyon-drag".into())
        .spawn(|| {
            let mut last_seq = 0u64;
            let mut restored_hwnd: isize = 0;
            loop {
                let seq = DRAG_SEQ.load(Ordering::Acquire);
                if seq == last_seq {
                    if APP.quitting.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::park();
                    continue;
                }
                last_seq = seq;
                let Some(d) = *DRAG_ACTIVE.lock() else {
                    restored_hwnd = 0;
                    continue;
                };
                let pt = POINT {
                    x: DRAG_PT_X.load(Ordering::Relaxed),
                    y: DRAG_PT_Y.load(Ordering::Relaxed),
                };
                let h: HWND = win::hwnd(d.hwnd);
                unsafe {
                    if d.restore_maximized && restored_hwnd != d.hwnd {
                        restored_hwnd = d.hwnd;
                        let _ = ShowWindow(h, SW_RESTORE);
                    }
                    apply_drag_pos(&d, pt);
                }
            }
        })
        .expect("spawn drag worker");
    let _ = DRAG_THREAD.set(handle.thread().clone());
}

fn wake_drag_worker() {
    if let Some(t) = DRAG_THREAD.get() {
        t.unpark();
    }
}

fn publish_engine_flags(eng: &Engine) {
    MODS.store(eng.mods(), Ordering::Relaxed);
    HAS_PENDING.store(eng.has_pending(), Ordering::Relaxed);
}

fn post_kb(msg: u32, w: usize) {
    let tid = APP.hook_thread_id.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, msg, WPARAM(w), LPARAM(0));
        }
    }
}

fn post_mouse(msg: u32, w: usize) {
    let tid = MOUSE_THREAD_ID.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, msg, WPARAM(w), LPARAM(0));
        }
    }
}

pub fn notify_reload() {
    refresh_mouse_cfg();
    post_kb(WM_APP_RELOAD, 0);
    post_mouse(WM_APP_MOUSE_RESET, 0);
}

/// Immediately release any tracked keys/modifiers and reset hook state
/// (called on Lock/Unlock, UAC/Secure Desktop switch, KeyCapture start/stop).
pub fn reset_state() {
    post_kb(WM_APP_RESET, 0);
    post_mouse(WM_APP_MOUSE_RESET, 0);
}

pub fn toggle_layer(idx: usize) {
    post_kb(WM_APP_LAYER, idx);
}

pub fn set_paused(p: bool) {
    post_kb(WM_APP_PAUSE, p as usize);
    if p {
        post_mouse(WM_APP_MOUSE_RESET, 0);
    }
}

pub fn stop() {
    let tid = APP.hook_thread_id.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    let mtid = MOUSE_THREAD_ID.load(Ordering::SeqCst);
    if mtid != 0 {
        unsafe {
            let _ = PostThreadMessageW(mtid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    wake_drag_worker();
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
            // recording a shortcut in settings: nothing else sees key-downs;
            // key-ups pass through so the OS never keeps a key stuck.
            if down {
                return LRESULT(1);
            }
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let compiled = APP.compiled.load();
        let fg = APP.foreground.load();
        let cf = char_for(APP.foreground_hkl.load(Ordering::Relaxed));
        let env = Env {
            fg: &fg,
            char_for: &cf,
            os_key_down: &input::is_key_down,
        };
        let mut decision = ENGINE.with(|eng| {
            let mut eng = eng.borrow_mut();
            let d = eng.on_key(&compiled, vkc, down, &env);
            publish_engine_flags(&eng);
            d
        });
        if MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_MOD_GESTURE != 0 {
            gesture_key(vkc, down, &mut decision);
        }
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
    let Trigger::Mod(bit) = MOUSE_CFG.lock().gesture_trigger else {
        return;
    };
    let is_trigger = keys::modifier_bit(vkc) == Some(bit);
    let mut g = MOD_GESTURE.lock();
    if down {
        if !is_trigger {
            *g = None;
        }
        return;
    }
    if !is_trigger {
        return;
    }
    if let Some(t) = g.take() {
        drop(g);
        if !zones::is_active() && finish_gesture(t) {
            if bit & (m::ALT | m::WIN) != 0 {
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
    }
}

// ============================================================================ mouse

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let msg = wparam.0 as u32;
        // Ultra-fast O(1) path for WM_MOUSEMOVE: zero locks, zero heap allocs, zero syscalls
        // when no drag, gesture, or custom pointer scaling is active.
        if msg == WM_MOUSEMOVE && MOUSE_FAST_FLAGS.load(Ordering::Relaxed) == 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if ms.flags & LLMHF_INJECTED != 0 || APP.hooks_paused.load(Ordering::Relaxed) {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        // Fast path for active dragAnywhere: just record latest cursor coords and wake worker.
        if msg == WM_MOUSEMOVE && MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_DRAG != 0 {
            DRAG_PT_X.store(ms.pt.x, Ordering::Relaxed);
            DRAG_PT_Y.store(ms.pt.y, Ordering::Relaxed);
            DRAG_SEQ.fetch_add(1, Ordering::Release);
            wake_drag_worker();
            return CallNextHookEx(None, code, wparam, lparam);
        }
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
    let pt = ms.pt;
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
            let bit = button_bit(msg);
            st.buttons |= bit;
            if HAS_PENDING.load(Ordering::Relaxed) {
                post_kb(WM_APP_MOUSE_BTN, 0);
            }
            if MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_MOD_GESTURE != 0 {
                *MOD_GESTURE.lock() = None;
            }
            let mcfg = *MOUSE_CFG.lock();
            if mcfg.drag_enabled && st.drag_button == 0 {
                let want = msg == WM_LBUTTONDOWN || (msg == WM_RBUTTONDOWN && mcfg.drag_resize_right);
                let mods = MODS.load(Ordering::Relaxed);
                if want && mods & mcfg.drag_mod_bits == mcfg.drag_mod_bits && start_drag(st, msg, pt) {
                    post_kb(WM_APP_CONSUMED, 0);
                    return true;
                }
            }
            let trig = mcfg.gesture_trigger;
            if (trig == Trigger::RButton && msg == WM_RBUTTONDOWN) || (trig == Trigger::MButton && msg == WM_MBUTTONDOWN) {
                if st.buttons == bit {
                    st.button_gesture = Some(Track { start: pt, last: pt });
                    set_fast_flag(FLAG_BTN_GESTURE, true);
                    return true;
                }
            }
            false
        }
        WM_MOUSEMOVE => {
            if let Some(t) = st.button_gesture.as_mut() {
                t.last = pt;
            }
            let flags = MOUSE_FAST_FLAGS.load(Ordering::Relaxed);
            if flags & FLAG_MOD_GESTURE != 0 {
                if let Trigger::Mod(bit) = MOUSE_CFG.lock().gesture_trigger {
                    let held = MODS.load(Ordering::Relaxed) & bit != 0;
                    if held && st.buttons == 0 && !zones::is_active() {
                        let mut g = MOD_GESTURE.lock();
                        match g.as_mut() {
                            Some(t) => t.last = pt,
                            None => *g = Some(Track { start: pt, last: pt }),
                        }
                    } else {
                        let mut g = MOD_GESTURE.lock();
                        if g.is_some() {
                            *g = None;
                        }
                    }
                }
            }
            if flags & FLAG_CUSTOM_PTR != 0 {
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
            }
            false
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
            let bit = button_bit(msg);
            st.buttons &= !bit;
            if st.drag_button == bit {
                st.drag_button = 0;
                DRAG_PT_X.store(pt.x, Ordering::Relaxed);
                DRAG_PT_Y.store(pt.y, Ordering::Relaxed);
                DRAG_SEQ.fetch_add(1, Ordering::Release);
                set_fast_flag(FLAG_DRAG, false);
                *DRAG_ACTIVE.lock() = None;
                wake_drag_worker();
                return true;
            }
            if let Some(t) = st.button_gesture {
                let trig = MOUSE_CFG.lock().gesture_trigger;
                let matches = (trig == Trigger::RButton && msg == WM_RBUTTONUP) || (trig == Trigger::MButton && msg == WM_MBUTTONUP);
                if matches {
                    st.button_gesture = None;
                    set_fast_flag(FLAG_BTN_GESTURE, false);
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
        let is_resize = msg == WM_RBUTTONDOWN;
        if is_resize {
            let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
            if style & WS_THICKFRAME.0 == 0 {
                return false;
            }
        }
        let mut r = RECT::default();
        let mut restore_maximized = false;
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
            restore_maximized = true;
            r = RECT {
                left: pt.x - w / 2,
                top: pt.y - 12,
                right: pt.x - w / 2 + w,
                bottom: pt.y - 12 + hh,
            };
        } else if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let resize = if is_resize {
            let cx = (r.left + r.right) / 2;
            let cy = (r.top + r.bottom) / 2;
            Some((pt.x < cx, pt.y < cy))
        } else {
            None
        };
        *DRAG_ACTIVE.lock() = Some(Drag {
            hwnd: win::hval(h),
            start_pt: pt,
            start: r,
            resize,
            restore_maximized,
        });
        st.drag_button = button_bit(msg);
        DRAG_PT_X.store(pt.x, Ordering::Relaxed);
        DRAG_PT_Y.store(pt.y, Ordering::Relaxed);
        set_fast_flag(FLAG_DRAG, true);
        if restore_maximized {
            DRAG_SEQ.fetch_add(1, Ordering::Release);
            wake_drag_worker();
        }
        true
    }
}

unsafe fn apply_drag_pos(d: &Drag, pt: POINT) {
    let dx = pt.x - d.start_pt.x;
    let dy = pt.y - d.start_pt.y;
    let h: HWND = win::hwnd(d.hwnd);
    let r = d.start;
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        match d.resize {
            None => {
                let _ = SetWindowPos(
                    h,
                    None,
                    r.left + dx,
                    r.top + dy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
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
                let _ = SetWindowPos(
                    h,
                    None,
                    l,
                    t,
                    rr - l,
                    b - t,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
    }
}
