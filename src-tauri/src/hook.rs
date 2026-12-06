//! Low-level input hooks on dedicated, isolated threads:
//! - `tachyon-kb-hook`:    WH_KEYBOARD_LL (Karabiner/AHK keyboard state machine, arbitrary custom mods, layers)
//! - `tachyon-mouse-hook`: WH_MOUSE_LL    (O(1) zero-alloc WM_MOUSEMOVE fast path, X-Mouse multi-behavior button rules, multi-trigger gestures)
//! - `tachyon-drag`:       coalesced window move/resize worker for dragAnywhere & mouse button window drag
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
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, LazyLock, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::thread::Thread;
use std::time::Instant;
use tachyon_core::Action;
use tachyon_core::action::{ActionSpec, InternalAction};
use tachyon_core::config::{MouseMoveMode, RuleOutput};
use tachyon_core::engine::{Cond, Effect, Engine, Env, Stroke};
use tachyon_core::keys::{self, KeyTrigger, m, vk};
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
const WM_APP_LAYER_PUSH: u32 = WM_APP + 7;
const WM_APP_LAYER_POP: u32 = WM_APP + 8;
const WM_APP_CONSUME_KEY: u32 = WM_APP + 9;

// Mouse hook thread messages
const WM_APP_MOUSE_RESET: u32 = WM_APP + 20;

// Bitmask for O(1) WM_MOUSEMOVE fast path
const FLAG_DRAG: u8 = 1 << 0;
const FLAG_BTN_RULE: u8 = 1 << 1;
const FLAG_KB_GESTURE: u8 = 1 << 2;
const FLAG_CUSTOM_PTR: u8 = 1 << 3;

// Mouse button bits
const BTN_L: u32 = 1 << 0;
const BTN_R: u32 = 1 << 1;
const BTN_M: u32 = 1 << 2;
const BTN_X1: u32 = 1 << 3;
const BTN_X2: u32 = 1 << 4;

static MOUSE_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static MOUSE_FAST_FLAGS: AtomicU8 = AtomicU8::new(0);
/// Published by the keyboard hook thread so the mouse hook reads active modifiers lock-free.
static MODS: AtomicU8 = AtomicU8::new(0);
/// Published by the keyboard hook thread so the mouse hook only notifies on mouse-down when needed.
static HAS_PENDING: AtomicBool = AtomicBool::new(false);
/// True when we need held physical keys / active layers synced to the mouse hook (keyboard gestures or key-modified mouse button rules).
static SYNC_KB_STATE: AtomicBool = AtomicBool::new(false);
static HELD_KEYS: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static ACTIVE_LAYERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Keyboard chords active while a mouse button rule is held.
static ACTIVE_BTN_KB_CHORDS: Mutex<Vec<(u16, RuleOutput)>> = Mutex::new(Vec::new());
static MOUSE_BTN_RULE_ACTIVE: AtomicBool = AtomicBool::new(false);
static MOUSE_BTN_CHORDED: AtomicBool = AtomicBool::new(false);
static MOUSE_BTN_HOLD_LAYER: AtomicBool = AtomicBool::new(false);

/// Compiled keyboard-triggered mouse gesture set (supports ANY key, standard modifiers, or `layer:<name>`).
#[derive(Clone)]
struct KbGestureRule {
    trigger: KbGestureTrigger,
    threshold_px: u32,
    bindings: BTreeMap<String, ActionSpec>,
    cond: Option<Cond>,
}

#[derive(Clone)]
enum KbGestureTrigger {
    Key { mods: u8, keys: Vec<u16> },
    Layer(usize),
}

/// Compiled X-Mouse + Karabiner multi-behavior mouse button rule.
#[derive(Clone)]
struct BtnRuleCompiled {
    button_name: String,
    button_bit: u32,
    modifier: Option<BtnMod>,
    tap_ms: u32,
    drag_threshold_px: u32,
    on_tap: Option<RuleOutput>,
    on_move: MouseMoveMode,
    hold_layer: Option<usize>,
    on_release: Option<RuleOutput>,
    mouse_chords: Vec<(MouseChordWith, RuleOutput)>,
    kb_chords: Vec<(u16, RuleOutput)>,
    cond: Option<Cond>,
    is_standalone_gesture: bool,
}

#[derive(Clone)]
struct BtnMod {
    mods: u8,
    keys: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MouseChordWith {
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    Button(u32),
}

#[derive(Clone, Default)]
struct MouseCfg {
    kb_gestures: Vec<KbGestureRule>,
    btn_rules: Vec<BtnRuleCompiled>,
    drag_enabled: bool,
    drag_mod_bits: u8,
    drag_resize_right: bool,
}

static MOUSE_CFG: LazyLock<Mutex<Arc<MouseCfg>>> = LazyLock::new(|| {
    Mutex::new(Arc::new(MouseCfg {
        kb_gestures: Vec::new(),
        btn_rules: Vec::new(),
        drag_enabled: false,
        drag_mod_bits: 0,
        drag_resize_right: true,
    }))
});

#[derive(Clone, Copy)]
struct KbGestureTrack {
    rule_idx: usize,
    start: POINT,
    last: POINT,
}

/// Keyboard-triggered mouse gesture track shared between kb hook (key up/down) and mouse hook (move).
static KB_GESTURE_TRACK: Mutex<Option<KbGestureTrack>> = Mutex::new(None);

// Coalesced dragAnywhere / mouse-button-drag state.
static DRAG_ACTIVE: Mutex<Option<Drag>> = Mutex::new(None);
static DRAG_PT_X: AtomicI32 = AtomicI32::new(0);
static DRAG_PT_Y: AtomicI32 = AtomicI32::new(0);
static DRAG_SEQ: AtomicU64 = AtomicU64::new(0);
static DRAG_THREAD: OnceLock<Thread> = OnceLock::new();

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::new());
    static SWALLOWED_MOUSE_CHORD_KEYS: RefCell<HashSet<u16>> = RefCell::new(HashSet::new());
    static MOUSE: RefCell<MouseState> = RefCell::new(MouseState::default());
    static TIMER: RefCell<usize> = const { RefCell::new(0) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnPhase {
    Pending,
    Panning,
    Gesturing,
    WindowDragging,
    Chorded,
}

struct ActiveBtnRule {
    rule: BtnRuleCompiled,
    down_at: Instant,
    start: POINT,
    last: POINT,
    phase: BtnPhase,
    pan_acc: (f64, f64),
}

#[derive(Default)]
struct MouseState {
    buttons: u32,
    swallowed_chord_btns: u32,
    active_btn: Option<ActiveBtnRule>,
    drag_button: u32,
    wheel_acc: f64,
    hwheel_acc: f64,
    ptr_acc: (f64, f64),
}

#[derive(Clone, Copy)]
struct Drag {
    hwnd: isize,
    start_pt: POINT,
    start: RECT,
    resize: Option<(bool, bool)>,
    restore_maximized: bool,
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

fn parse_btn_bit(name: &str) -> Option<(&'static str, u32)> {
    match name.trim().to_ascii_lowercase().as_str() {
        "lbutton" | "left" => Some(("LButton", BTN_L)),
        "rbutton" | "right" => Some(("RButton", BTN_R)),
        "mbutton" | "middle" => Some(("MButton", BTN_M)),
        "xbutton1" | "x1" | "back" => Some(("XButton1", BTN_X1)),
        "xbutton2" | "x2" | "forward" => Some(("XButton2", BTN_X2)),
        _ => None,
    }
}

fn parse_kb_trigger(s: &str, compiled: &tachyon_core::engine::Compiled) -> Option<KbGestureTrigger> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(layer_name) = t.strip_prefix("layer:") {
        let idx = compiled.layer_index(layer_name.trim())?;
        return Some(KbGestureTrigger::Layer(idx));
    }
    let parsed = KeyTrigger::parse(t).ok()?;
    let mut mods = parsed.mods;
    let mut keys = parsed.extra_mods;
    if parsed.key != 0 {
        if let Some(bit) = keys::modifier_bit(parsed.key) {
            mods |= bit;
        } else if !keys.contains(&parsed.key) {
            keys.push(parsed.key);
        }
    }
    keys.sort_unstable();
    if mods == 0 && keys.is_empty() {
        return None;
    }
    Some(KbGestureTrigger::Key { mods, keys })
}

fn parse_btn_mod(s: &str) -> Option<BtnMod> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let parsed = KeyTrigger::parse(t).ok()?;
    let mut mods = parsed.mods;
    let mut keys = parsed.extra_mods;
    if parsed.key != 0 {
        if let Some(bit) = keys::modifier_bit(parsed.key) {
            mods |= bit;
        } else if !keys.contains(&parsed.key) {
            keys.push(parsed.key);
        }
    }
    keys.sort_unstable();
    if mods == 0 && keys.is_empty() {
        None
    } else {
        Some(BtnMod { mods, keys })
    }
}

fn refresh_mouse_cfg() {
    let cfg = APP.config.load();
    let compiled = APP.compiled.load();
    let mut dummy_warn = vec![];

    // 1. Keyboard-triggered mouse gestures (unlimited triggers in cfg.keyboard.gestures + legacy modifier gesture)
    let mut kb_gestures = vec![];
    if cfg.keyboard.enabled {
        for (i, g) in cfg.keyboard.gestures.iter().enumerate() {
            if !g.enabled || g.bindings.is_empty() {
                continue;
            }
            if let Some(trigger) = parse_kb_trigger(&g.trigger, &compiled) {
                kb_gestures.push(KbGestureRule {
                    trigger,
                    threshold_px: g.threshold_px.max(10),
                    bindings: g.bindings.clone(),
                    cond: g.when.as_ref().map(|w| Cond::from_when(w, &mut dummy_warn, &format!("keyboard.gestures[{i}]"))),
                });
            }
        }
    }
    // Legacy cfg.mouse.gestures if trigger is a keyboard modifier
    if cfg.mouse.enabled && cfg.mouse.gestures.enabled && !cfg.mouse.gestures.bindings.is_empty() {
        if parse_btn_bit(&cfg.mouse.gestures.trigger).is_none() {
            if let Some(trigger) = parse_kb_trigger(&cfg.mouse.gestures.trigger, &compiled) {
                kb_gestures.push(KbGestureRule {
                    trigger,
                    threshold_px: cfg.mouse.gestures.threshold_px.max(10),
                    bindings: cfg.mouse.gestures.bindings.clone(),
                    cond: None,
                });
            }
        }
    }

    // 2. X-Mouse + Karabiner button rules + standalone mouse gesture sets
    let mut btn_rules = vec![];
    let mut needs_kb_sync = !kb_gestures.is_empty();

    if cfg.mouse.enabled {
        for (i, r) in cfg.mouse.button_rules.iter().enumerate() {
            if !r.enabled {
                continue;
            }
            let Some((bname, bbit)) = parse_btn_bit(&r.button) else {
                continue;
            };
            let modifier = r.modifier.as_deref().and_then(parse_btn_mod);
            if modifier.as_ref().is_some_and(|m| !m.keys.is_empty()) {
                needs_kb_sync = true;
            }
            let hold_layer = r
                .hold_layer
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .and_then(|l| compiled.layer_index(l));
            let mut mouse_chords = vec![];
            let mut kb_chords = vec![];
            for ch in &r.chords {
                let w = ch.with.trim();
                match w.to_ascii_lowercase().as_str() {
                    "wheelup" => mouse_chords.push((MouseChordWith::WheelUp, ch.output.clone())),
                    "wheeldown" => mouse_chords.push((MouseChordWith::WheelDown, ch.output.clone())),
                    "wheelleft" => mouse_chords.push((MouseChordWith::WheelLeft, ch.output.clone())),
                    "wheelright" => mouse_chords.push((MouseChordWith::WheelRight, ch.output.clone())),
                    _ => {
                        if let Some((_, cbit)) = parse_btn_bit(w) {
                            mouse_chords.push((MouseChordWith::Button(cbit), ch.output.clone()));
                        } else if let Some(vkc) = keys::vk_from_name(w) {
                            kb_chords.push((vkc, ch.output.clone()));
                        }
                    }
                }
            }
            btn_rules.push(BtnRuleCompiled {
                button_name: bname.to_string(),
                button_bit: bbit,
                modifier,
                tap_ms: r.tap_ms.clamp(50, 2000),
                drag_threshold_px: r.drag_threshold_px.max(2),
                on_tap: r.on_tap.clone(),
                on_move: r.on_move.clone(),
                hold_layer,
                on_release: r.on_release.clone(),
                mouse_chords,
                kb_chords,
                cond: r.when.as_ref().map(|w| Cond::from_when(w, &mut dummy_warn, &format!("mouse.buttonRules[{i}]"))),
                is_standalone_gesture: false,
            });
        }

        // Standalone mouse gesture sets (cfg.mouse.gesture_sets)
        for (i, g) in cfg.mouse.gesture_sets.iter().enumerate() {
            if !g.enabled || g.bindings.is_empty() {
                continue;
            }
            let Some((bname, bbit)) = parse_btn_bit(&g.trigger) else {
                continue;
            };
            btn_rules.push(BtnRuleCompiled {
                button_name: bname.to_string(),
                button_bit: bbit,
                modifier: None,
                tap_ms: 450,
                drag_threshold_px: 8,
                on_tap: None,
                on_move: MouseMoveMode::Gesture {
                    threshold_px: g.threshold_px.max(10),
                    bindings: g.bindings.clone(),
                },
                hold_layer: None,
                on_release: None,
                mouse_chords: vec![],
                kb_chords: vec![],
                cond: g.when.as_ref().map(|w| Cond::from_when(w, &mut dummy_warn, &format!("mouse.gestureSets[{i}]"))),
                is_standalone_gesture: true,
            });
        }

        // Legacy cfg.mouse.gestures if trigger is a mouse button
        if cfg.mouse.gestures.enabled && !cfg.mouse.gestures.bindings.is_empty() {
            if let Some((bname, bbit)) = parse_btn_bit(&cfg.mouse.gestures.trigger) {
                btn_rules.push(BtnRuleCompiled {
                    button_name: bname.to_string(),
                    button_bit: bbit,
                    modifier: None,
                    tap_ms: 450,
                    drag_threshold_px: 8,
                    on_tap: None,
                    on_move: MouseMoveMode::Gesture {
                        threshold_px: cfg.mouse.gestures.threshold_px.max(10),
                        bindings: cfg.mouse.gestures.bindings.clone(),
                    },
                    hold_layer: None,
                    on_release: None,
                    mouse_chords: vec![],
                    kb_chords: vec![],
                    cond: None,
                    is_standalone_gesture: true,
                });
            }
        }
    }

    let da = &cfg.window_manager.drag_anywhere;
    let drag_mod_bits = if cfg.mouse.enabled && da.enabled {
        keys::Combo::parse(&da.modifier)
            .ok()
            .map(|c| c.mods | keys::modifier_bit(c.key).unwrap_or(0))
            .unwrap_or(0)
    } else {
        0
    };

    let has_kb_gest = !kb_gestures.is_empty();
    SYNC_KB_STATE.store(needs_kb_sync, Ordering::Relaxed);
    *MOUSE_CFG.lock() = Arc::new(MouseCfg {
        kb_gestures,
        btn_rules,
        drag_enabled: cfg.mouse.enabled && da.enabled && drag_mod_bits != 0,
        drag_mod_bits,
        drag_resize_right: da.resize_with_right_button,
    });
    set_fast_flag(FLAG_KB_GESTURE, has_kb_gest);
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
                        SWALLOWED_MOUSE_CHORD_KEYS.with(|s| s.borrow_mut().clear());
                        *KB_GESTURE_TRACK.lock() = None;
                        apply(e);
                    }
                    WM_APP_LAYER => {
                        ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            eng.toggle_layer(msg.wParam.0);
                            publish_engine_flags(&eng);
                        });
                    }
                    WM_APP_LAYER_PUSH => {
                        ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            eng.push_external_layer(msg.wParam.0);
                            publish_engine_flags(&eng);
                        });
                    }
                    WM_APP_LAYER_POP => {
                        ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            eng.pop_external_layer(msg.wParam.0);
                            publish_engine_flags(&eng);
                        });
                    }
                    WM_APP_CONSUME_KEY => {
                        ENGINE.with(|eng| {
                            eng.borrow_mut().mark_key_consumed(msg.wParam.0 as u16);
                        });
                    }
                    WM_APP_PAUSE => {
                        let p = msg.wParam.0 != 0;
                        let e = ENGINE.with(|eng| {
                            let mut eng = eng.borrow_mut();
                            let eff = eng.set_paused(p);
                            publish_engine_flags(&eng);
                            eff
                        });
                        *KB_GESTURE_TRACK.lock() = None;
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
                            if let Some(active) = st.active_btn.take() {
                                if let Some(li) = active.rule.hold_layer {
                                    post_kb(WM_APP_LAYER_POP, li);
                                }
                            }
                            st.buttons = 0;
                            st.swallowed_chord_btns = 0;
                            st.drag_button = 0;
                            st.wheel_acc = 0.0;
                            st.hwheel_acc = 0.0;
                            st.ptr_acc = (0.0, 0.0);
                        });
                        ACTIVE_BTN_KB_CHORDS.lock().clear();
                        MOUSE_BTN_RULE_ACTIVE.store(false, Ordering::Relaxed);
                        MOUSE_BTN_CHORDED.store(false, Ordering::Relaxed);
                        MOUSE_BTN_HOLD_LAYER.store(false, Ordering::Relaxed);
                        *DRAG_ACTIVE.lock() = None;
                        *KB_GESTURE_TRACK.lock() = None;
                        set_fast_flag(FLAG_DRAG | FLAG_BTN_RULE, false);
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
    if SYNC_KB_STATE.load(Ordering::Relaxed) {
        *HELD_KEYS.lock() = eng.held_physical_keys();
        *ACTIVE_LAYERS.lock() = eng.active_layers();
    }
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

fn run_rule_output(out: &RuleOutput) {
    match out {
        RuleOutput::None => {}
        RuleOutput::Key { key } => {
            if let Ok(c) = keys::Combo::parse(key) {
                dispatch(Job::Action(Action::KeysSend { keys: c.to_string() }));
            }
        }
        RuleOutput::Send { keys: s } => {
            dispatch(Job::Action(Action::KeysSend { keys: s.clone() }));
        }
        RuleOutput::Action { action } => {
            dispatch(Job::Action(action.0.clone()));
        }
        RuleOutput::Layer { layer, .. } => {
            dispatch(Job::Action(Action::LayerToggle { layer: layer.clone() }));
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
            if down {
                return LRESULT(1);
            }
            return CallNextHookEx(None, code, wparam, lparam);
        }

        // Check active mouse-button + keyboard simultaneous chords first
        if !down {
            let was_swallowed = SWALLOWED_MOUSE_CHORD_KEYS.with(|s| s.borrow_mut().remove(&vkc));
            if was_swallowed {
                return LRESULT(1);
            }
        } else if MOUSE_BTN_RULE_ACTIVE.load(Ordering::Relaxed) {
            let hit = {
                let chords = ACTIVE_BTN_KB_CHORDS.lock();
                chords.iter().find(|(k, _)| *k == vkc).map(|(_, o)| o.clone())
            };
            if let Some(out) = hit {
                MOUSE_BTN_CHORDED.store(true, Ordering::Relaxed);
                SWALLOWED_MOUSE_CHORD_KEYS.with(|s| {
                    s.borrow_mut().insert(vkc);
                });
                run_rule_output(&out);
                return LRESULT(1);
            }
        }

        // Evaluate keyboard-triggered mouse gesture BEFORE key_up so we can mark trigger key consumed
        let mut gesture_fired_vk = false;
        if !down && MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_KB_GESTURE != 0 {
            gesture_fired_vk = try_finish_kb_gesture_on_key_up(vkc);
        } else if down && MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_KB_GESTURE != 0 {
            // Pressing any non-trigger key cancels any in-progress keyboard gesture
            cancel_kb_gesture_if_other_key(vkc);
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
            if gesture_fired_vk {
                eng.mark_key_consumed(vkc);
            }
            let d = eng.on_key(&compiled, vkc, down, &env);
            publish_engine_flags(&eng);
            d
        });

        // If a mouse button hold-layer was active and this key triggered something, mark mouse button chorded
        if down && MOUSE_BTN_HOLD_LAYER.load(Ordering::Relaxed) && decision.suppress {
            MOUSE_BTN_CHORDED.store(true, Ordering::Relaxed);
        }

        if gesture_fired_vk {
            if let Some(bit) = keys::modifier_bit(vkc) {
                if bit & (m::ALT | m::WIN) != 0 && !decision.suppress {
                    decision.suppress = true;
                    decision
                        .effects
                        .push(Effect::Inject(vec![Stroke::down(vk::MASK), Stroke::up(vk::MASK), Stroke::up(vkc)]));
                }
            }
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

fn fire_gesture_bindings(start: POINT, last: POINT, threshold_px: u32, bindings: &BTreeMap<String, ActionSpec>) -> bool {
    let dx = last.x - start.x;
    let dy = last.y - start.y;
    let dist = ((dx * dx + dy * dy) as f64).sqrt();
    if dist < threshold_px.max(10) as f64 {
        return false;
    }
    let dir = direction(dx, dy);
    if let Some(a) = bindings.get(dir) {
        dispatch(Job::Osd(format!("Gesture · {}", arrow(dir))));
        dispatch(Job::Action(a.0.clone()));
        true
    } else {
        false
    }
}

fn kb_trigger_matches(trig: &KbGestureTrigger, mods: u8, held_keys: &[u16], active_layers: &[usize]) -> bool {
    match trig {
        KbGestureTrigger::Layer(idx) => active_layers.contains(idx),
        KbGestureTrigger::Key { mods: want_m, keys: want_k } => {
            if *want_m != 0 && (mods & *want_m) != *want_m {
                return false;
            }
            for k in want_k {
                if !held_keys.contains(k) {
                    return false;
                }
            }
            true
        }
    }
}

fn kb_trigger_contains_vk(trig: &KbGestureTrigger, vkc: u16) -> bool {
    match trig {
        KbGestureTrigger::Layer(_) => true,
        KbGestureTrigger::Key { mods, keys } => {
            if let Some(bit) = keys::modifier_bit(vkc) {
                if *mods & bit != 0 {
                    return true;
                }
            }
            keys.contains(&vkc)
        }
    }
}

fn cancel_kb_gesture_if_other_key(vkc: u16) {
    let mut tr = KB_GESTURE_TRACK.lock();
    let Some(t) = *tr else { return };
    let mcfg = MOUSE_CFG.lock().clone();
    let keep = mcfg
        .kb_gestures
        .get(t.rule_idx)
        .is_some_and(|r| kb_trigger_contains_vk(&r.trigger, vkc));
    if !keep {
        *tr = None;
    }
}

fn try_finish_kb_gesture_on_key_up(vkc: u16) -> bool {
    let track = {
        let mut tr = KB_GESTURE_TRACK.lock();
        let Some(t) = *tr else { return false };
        let mcfg = MOUSE_CFG.lock().clone();
        let Some(rule) = mcfg.kb_gestures.get(t.rule_idx) else {
            *tr = None;
            return false;
        };
        if !kb_trigger_contains_vk(&rule.trigger, vkc) {
            return false;
        }
        *tr = None;
        (t, rule.threshold_px, rule.bindings.clone())
    };
    if zones::is_active() {
        return false;
    }
    fire_gesture_bindings(track.0.start, track.0.last, track.1, &track.2)
}

// ============================================================================ mouse

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let msg = wparam.0 as u32;
        // Ultra-fast O(1) path for WM_MOUSEMOVE: zero locks, zero heap allocs, zero syscalls
        // when no drag, button rule, keyboard gesture, or custom pointer scaling is active.
        if msg == WM_MOUSEMOVE && MOUSE_FAST_FLAGS.load(Ordering::Relaxed) == 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if ms.flags & LLMHF_INJECTED != 0 || APP.hooks_paused.load(Ordering::Relaxed) {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        // Fast path for active dragAnywhere / window-drag: just record latest cursor coords and wake worker.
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

fn button_bit_from_msg(msg: u32, mouse_data: u32) -> u32 {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => BTN_L,
        WM_RBUTTONDOWN | WM_RBUTTONUP => BTN_R,
        WM_MBUTTONDOWN | WM_MBUTTONUP => BTN_M,
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let xbtn = (mouse_data >> 16) as u16;
            if xbtn == 1 {
                BTN_X1
            } else if xbtn == 2 {
                BTN_X2
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn btn_mod_matches(m: &Option<BtnMod>) -> bool {
    let Some(m) = m else { return true };
    let mods = MODS.load(Ordering::Relaxed);
    if m.mods != 0 && (mods & m.mods) != m.mods {
        return false;
    }
    if !m.keys.is_empty() {
        let held = HELD_KEYS.lock();
        for k in &m.keys {
            if !held.contains(k) {
                return false;
            }
        }
    }
    true
}

fn handle_mouse(st: &mut MouseState, msg: u32, ms: &MSLLHOOKSTRUCT) -> bool {
    let pt = ms.pt;
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
            let bit = button_bit_from_msg(msg, ms.mouseData);
            if bit == 0 {
                return false;
            }
            st.buttons |= bit;
            if HAS_PENDING.load(Ordering::Relaxed) {
                post_kb(WM_APP_MOUSE_BTN, 0);
            }
            if MOUSE_FAST_FLAGS.load(Ordering::Relaxed) & FLAG_KB_GESTURE != 0 {
                *KB_GESTURE_TRACK.lock() = None;
            }

            // 1. If a mouse button rule is ALREADY held, check simultaneous mouse-button chords!
            if let Some(active) = st.active_btn.as_mut() {
                if let Some((_, out)) = active
                    .rule
                    .mouse_chords
                    .iter()
                    .find(|(w, _)| *w == MouseChordWith::Button(bit))
                {
                    let out = out.clone();
                    active.phase = BtnPhase::Chorded;
                    st.swallowed_chord_btns |= bit;
                    run_rule_output(&out);
                    return true;
                }
                return false;
            }

            let mcfg = MOUSE_CFG.lock().clone();

            // 2. DragAnywhere (Win + left/right drag)
            if mcfg.drag_enabled && st.drag_button == 0 {
                let want = bit == BTN_L || (bit == BTN_R && mcfg.drag_resize_right);
                let mods = MODS.load(Ordering::Relaxed);
                if want && (mods & mcfg.drag_mod_bits) == mcfg.drag_mod_bits && start_drag_kind(st, bit, pt, bit == BTN_R) {
                    post_kb(WM_APP_CONSUMED, 0);
                    return true;
                }
            }

            // 3. X-Mouse + Karabiner MouseButtonRules (and standalone mouse gesture sets)
            if !mcfg.btn_rules.is_empty() && st.buttons == bit {
                let fg = APP.foreground.load();
                let matched = mcfg.btn_rules.iter().find(|r| {
                    r.button_bit == bit
                        && btn_mod_matches(&r.modifier)
                        && r.cond.as_ref().map(|c| c.matches(&fg)).unwrap_or(true)
                });
                if let Some(rule) = matched.cloned() {
                    if let Some(bm) = &rule.modifier {
                        if bm.mods & (m::ALT | m::WIN) != 0 {
                            post_kb(WM_APP_CONSUMED, 0);
                        }
                        for &k in &bm.keys {
                            post_kb(WM_APP_CONSUME_KEY, k as usize);
                        }
                    }
                    if let Some(li) = rule.hold_layer {
                        MOUSE_BTN_HOLD_LAYER.store(true, Ordering::Relaxed);
                        post_kb(WM_APP_LAYER_PUSH, li);
                    } else {
                        MOUSE_BTN_HOLD_LAYER.store(false, Ordering::Relaxed);
                    }
                    if !rule.kb_chords.is_empty() {
                        *ACTIVE_BTN_KB_CHORDS.lock() = rule.kb_chords.clone();
                        MOUSE_BTN_RULE_ACTIVE.store(true, Ordering::Relaxed);
                    } else {
                        ACTIVE_BTN_KB_CHORDS.lock().clear();
                        MOUSE_BTN_RULE_ACTIVE.store(false, Ordering::Relaxed);
                    }
                    MOUSE_BTN_CHORDED.store(false, Ordering::Relaxed);
                    st.active_btn = Some(ActiveBtnRule {
                        rule,
                        down_at: Instant::now(),
                        start: pt,
                        last: pt,
                        phase: BtnPhase::Pending,
                        pan_acc: (0.0, 0.0),
                    });
                    set_fast_flag(FLAG_BTN_RULE, true);
                    return true;
                }
            }
            false
        }
        WM_MOUSEMOVE => {
            // 1. Active X-Mouse button rule movement (Pan / Gesture / WindowMove / WindowResize)
            if let Some(active) = st.active_btn.as_mut() {
                let dx_start = pt.x - active.start.x;
                let dy_start = pt.y - active.start.y;
                let dist_sq = (dx_start as i64) * (dx_start as i64) + (dy_start as i64) * (dy_start as i64);
                let thr_sq = (active.rule.drag_threshold_px as i64).pow(2);
                match &active.rule.on_move {
                    MouseMoveMode::Pan {
                        speed,
                        reverse,
                        horizontal,
                        lock_cursor,
                    } => {
                        if active.phase == BtnPhase::Panning || (active.phase == BtnPhase::Pending && dist_sq >= thr_sq) {
                            active.phase = BtnPhase::Panning;
                            let (dx, dy) = if *lock_cursor {
                                (pt.x - active.start.x, pt.y - active.start.y)
                            } else {
                                let d = (pt.x - active.last.x, pt.y - active.last.y);
                                active.last = pt;
                                d
                            };
                            let scale = (*speed).clamp(0.1, 10.0) * 6.0;
                            let vy = (dy as f64) * scale * if *reverse { 1.0 } else { -1.0 };
                            let vx = (dx as f64) * scale * if *reverse { -1.0 } else { 1.0 };
                            active.pan_acc.1 += vy;
                            let out_y = active.pan_acc.1.trunc();
                            active.pan_acc.1 -= out_y;
                            if out_y != 0.0 {
                                input::wheel(out_y as i32, false);
                            }
                            if *horizontal {
                                active.pan_acc.0 += vx;
                                let out_x = active.pan_acc.0.trunc();
                                active.pan_acc.0 -= out_x;
                                if out_x != 0.0 {
                                    input::wheel(out_x as i32, true);
                                }
                            }
                            return *lock_cursor;
                        }
                    }
                    MouseMoveMode::Gesture { threshold_px, .. } => {
                        active.last = pt;
                        let g_sq = (*threshold_px as i64).pow(2);
                        if active.phase == BtnPhase::Pending && dist_sq >= g_sq {
                            active.phase = BtnPhase::Gesturing;
                        }
                    }
                    MouseMoveMode::WindowMove => {
                        if active.phase == BtnPhase::Pending && dist_sq >= thr_sq {
                            let bbit = active.rule.button_bit;
                            let start_pt = active.start;
                            active.phase = BtnPhase::WindowDragging;
                            let _ = start_drag_kind(st, bbit, start_pt, false);
                        }
                    }
                    MouseMoveMode::WindowResize => {
                        if active.phase == BtnPhase::Pending && dist_sq >= thr_sq {
                            let bbit = active.rule.button_bit;
                            let start_pt = active.start;
                            active.phase = BtnPhase::WindowDragging;
                            let _ = start_drag_kind(st, bbit, start_pt, true);
                        }
                    }
                    MouseMoveMode::None => {}
                }
            }

            // 2. Multi-trigger keyboard-triggered mouse gestures
            let flags = MOUSE_FAST_FLAGS.load(Ordering::Relaxed);
            if flags & FLAG_KB_GESTURE != 0 && st.buttons == 0 && !zones::is_active() {
                let mcfg = MOUSE_CFG.lock().clone();
                let mods = MODS.load(Ordering::Relaxed);
                let held_keys = HELD_KEYS.lock().clone();
                let active_layers = ACTIVE_LAYERS.lock().clone();
                let fg = APP.foreground.load();
                let matched_idx = mcfg.kb_gestures.iter().position(|r| {
                    kb_trigger_matches(&r.trigger, mods, &held_keys, &active_layers)
                        && r.cond.as_ref().map(|c| c.matches(&fg)).unwrap_or(true)
                });
                let mut g = KB_GESTURE_TRACK.lock();
                match (matched_idx, g.as_mut()) {
                    (Some(idx), Some(t)) if t.rule_idx == idx => {
                        t.last = pt;
                    }
                    (Some(idx), _) => {
                        *g = Some(KbGestureTrack {
                            rule_idx: idx,
                            start: pt,
                            last: pt,
                        });
                    }
                    (None, Some(_)) => {
                        *g = None;
                    }
                    (None, None) => {}
                }
            } else if flags & FLAG_KB_GESTURE != 0 {
                let mut g = KB_GESTURE_TRACK.lock();
                if g.is_some() {
                    *g = None;
                }
            }

            // 3. Custom pointer speed/curve pipeline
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
            let bit = button_bit_from_msg(msg, ms.mouseData);
            if bit == 0 {
                return false;
            }
            st.buttons &= !bit;

            if st.swallowed_chord_btns & bit != 0 {
                st.swallowed_chord_btns &= !bit;
                return true;
            }

            // End window drag (from DragAnywhere OR from MouseButtonRule WindowMove/Resize)
            let mut ended_drag = false;
            if st.drag_button == bit {
                st.drag_button = 0;
                DRAG_PT_X.store(pt.x, Ordering::Relaxed);
                DRAG_PT_Y.store(pt.y, Ordering::Relaxed);
                DRAG_SEQ.fetch_add(1, Ordering::Release);
                set_fast_flag(FLAG_DRAG, false);
                *DRAG_ACTIVE.lock() = None;
                wake_drag_worker();
                ended_drag = true;
            }

            if let Some(active) = st.active_btn.as_ref() {
                if active.rule.button_bit == bit {
                    let active = st.active_btn.take().unwrap();
                    set_fast_flag(FLAG_BTN_RULE, false);
                    ACTIVE_BTN_KB_CHORDS.lock().clear();
                    MOUSE_BTN_RULE_ACTIVE.store(false, Ordering::Relaxed);
                    MOUSE_BTN_HOLD_LAYER.store(false, Ordering::Relaxed);
                    let kb_chorded = MOUSE_BTN_CHORDED.swap(false, Ordering::Relaxed);
                    if let Some(li) = active.rule.hold_layer {
                        post_kb(WM_APP_LAYER_POP, li);
                    }

                    let elapsed_ms = active.down_at.elapsed().as_millis();
                    let mut fired_gesture = false;
                    if active.phase == BtnPhase::WindowDragging || ended_drag {
                        // already ended drag above
                    } else if active.phase == BtnPhase::Panning || active.phase == BtnPhase::Chorded || kb_chorded {
                        // consumed by pan or simultaneous chord
                    } else {
                        if let MouseMoveMode::Gesture { threshold_px, bindings } = &active.rule.on_move {
                            fired_gesture = fire_gesture_bindings(active.start, active.last, *threshold_px, bindings);
                        }
                        if !fired_gesture {
                            let allow_tap = if active.rule.is_standalone_gesture {
                                true
                            } else {
                                elapsed_ms <= active.rule.tap_ms as u128
                            };
                            if allow_tap {
                                match &active.rule.on_tap {
                                    Some(out) => run_rule_output(out),
                                    None => input::mouse_click(&active.rule.button_name),
                                }
                            }
                        }
                    }

                    if let Some(rel) = &active.rule.on_release {
                        run_rule_output(rel);
                    }
                    return true;
                }
            }
            ended_drag
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let horiz = msg == WM_MOUSEHWHEEL;
            let delta = (ms.mouseData >> 16) as u16 as i16;
            // 1. Check active mouse-button + wheel chord first!
            if let Some(active) = st.active_btn.as_mut() {
                let kind = match (horiz, delta >= 0) {
                    (false, true) => MouseChordWith::WheelUp,
                    (false, false) => MouseChordWith::WheelDown,
                    (true, true) => MouseChordWith::WheelRight,
                    (true, false) => MouseChordWith::WheelLeft,
                };
                if let Some((_, out)) = active.rule.mouse_chords.iter().find(|(w, _)| *w == kind) {
                    let out = out.clone();
                    active.phase = BtnPhase::Chorded;
                    run_rule_output(&out);
                    return true;
                }
            }

            // 2. Per-device scroll speed / natural scroll
            let Some(s) = rawinput::current_scroll() else { return false };
            let rev = if horiz { s.reverse_horizontal } else { s.reverse };
            if !rev && (s.speed - 1.0).abs() < 1e-3 {
                return false;
            }
            let v = (delta as f64) * s.speed * if rev { -1.0 } else { 1.0 };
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

fn start_drag_kind(st: &mut MouseState, btn_bit: u32, pt: POINT, is_resize: bool) -> bool {
    unsafe {
        let h = win::root(WindowFromPoint(pt));
        if h.0.is_null() || win::is_own_window(h) {
            return false;
        }
        let class = win::window_class(h);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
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
        st.drag_button = btn_bit;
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
