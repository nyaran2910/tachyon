//! Keymap engine: a pure state machine fed with physical key events.
//!
//! The Windows low-level hook calls [`Engine::on_key`] for every non-injected
//! key event and gets back a [`Decision`]: whether to swallow the original
//! event plus a list of [`Effect`]s (synthetic keystrokes to inject, actions to
//! run, timers to arm). Nothing here blocks or touches the OS, which keeps the
//! hook callback far below Windows' LowLevelHooksTimeout and lets the logic be
//! unit-tested anywhere.
//!
//! Pipeline for a key-down:
//!   emergency stop -> pending tap/hold or chord resolution -> single-key remap
//!   (active layers first) -> chord start -> hotkey match on the *logical* key
//!   with the current modifiers -> pass through / inject.

use crate::action::{Action, InternalAction};
use crate::config::{Config, When};
use crate::keys::{self, Combo, m, vk};
use crate::presets::{self, PresetKind};
use crate::snippets::Snippet;
use regex::Regex;
use std::collections::{HashMap, HashSet};

// ============================================================================ compiled config

#[derive(Clone, Debug, Default)]
pub struct Foreground {
    /// Lower-case executable name, e.g. `chrome.exe`.
    pub process: String,
    pub title: String,
    pub class: String,
}

#[derive(Clone, Debug)]
pub struct Cond {
    any_process: Vec<String>,
    exclude_process: Vec<String>,
    title: Option<Regex>,
    class: Option<Regex>,
    not: Option<Box<Cond>>,
}

impl Cond {
    fn from_when(w: &When, warnings: &mut Vec<String>, ctx: &str) -> Cond {
        let re = |s: &Option<String>, warnings: &mut Vec<String>| {
            s.as_ref().and_then(|p| match Regex::new(&format!("(?i){p}")) {
                Ok(r) => Some(r),
                Err(e) => {
                    warnings.push(format!("{ctx}: invalid regex `{p}`: {e}"));
                    None
                }
            })
        };
        Cond {
            any_process: w.process.iter().map(|p| p.to_lowercase()).collect(),
            exclude_process: vec![],
            title: re(&w.title, warnings),
            class: re(&w.class, warnings),
            not: w.not.as_ref().map(|n| Box::new(Cond::from_when(n, warnings, ctx))),
        }
    }

    fn processes(any: &[String], exclude: &[String]) -> Cond {
        Cond {
            any_process: any.iter().map(|p| p.to_lowercase()).collect(),
            exclude_process: exclude.iter().map(|p| p.to_lowercase()).collect(),
            title: None,
            class: None,
            not: None,
        }
    }

    pub fn matches(&self, fg: &Foreground) -> bool {
        if !self.any_process.is_empty() && !self.any_process.iter().any(|p| *p == fg.process) {
            return false;
        }
        if self.exclude_process.iter().any(|p| *p == fg.process) {
            return false;
        }
        if let Some(r) = &self.title {
            if !r.is_match(&fg.title) {
                return false;
            }
        }
        if let Some(r) = &self.class {
            if !r.is_match(&fg.class) {
                return false;
            }
        }
        if let Some(n) = &self.not {
            if n.matches(fg) {
                return false;
            }
        }
        true
    }

    fn and_exclude(mut self, exclude: &[String]) -> Cond {
        self.exclude_process.extend(exclude.iter().map(|p| p.to_lowercase()));
        self
    }
}

fn cond_ok(c: &Option<Cond>, fg: &Foreground) -> bool {
    c.as_ref().map(|c| c.matches(fg)).unwrap_or(true)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Key(u16),
    Combo(Combo),
    Hyper,
    Layer(usize),
    None,
}

#[derive(Clone, Debug)]
pub enum RemapKind {
    Simple(Target),
    TapHold { tap: Target, hold: Target },
}

#[derive(Clone, Debug)]
pub struct RemapRule {
    pub kind: RemapKind,
    pub cond: Option<Cond>,
}

#[derive(Clone, Debug)]
pub enum Output {
    Send(Vec<Combo>),
    Action(Action),
}

#[derive(Clone, Debug)]
pub struct HotkeyRule {
    pub combo: Combo,
    pub out: Output,
    pub cond: Option<Cond>,
    /// Where it came from, for the UI / logs: `user`, `tool:apps`, `preset:macCommand/cmd-c`...
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct ChordRule {
    pub a: u16,
    pub b: u16,
    pub out: Output,
    pub cond: Option<Cond>,
}

#[derive(Clone, Debug, Default)]
pub struct LayerTable {
    pub name: String,
    pub remaps: HashMap<u16, Vec<RemapRule>>,
    pub hotkeys: HashMap<u16, Vec<HotkeyRule>>,
}

#[derive(Clone, Debug, Default)]
pub struct Compiled {
    pub enabled: bool,
    pub layers: Vec<LayerTable>,
    pub chords: Vec<ChordRule>,
    pub emergency: Option<Combo>,
    pub tap_hold_ms: u32,
    pub chord_ms: u32,
    /// (lower-case keyword, snippet id)
    pub snippets: Vec<(String, String)>,
    pub warnings: Vec<String>,
}

fn parse_target(s: &str, layer_names: &[String]) -> Result<Target, String> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("disabled") {
        return Ok(Target::None);
    }
    if t.eq_ignore_ascii_case("hyper") {
        return Ok(Target::Hyper);
    }
    if let Some(name) = t.strip_prefix("layer:") {
        return layer_names
            .iter()
            .position(|n| n == name)
            .map(Target::Layer)
            .ok_or_else(|| format!("unknown layer `{name}`"));
    }
    let c = Combo::parse(t)?;
    if c.mods == 0 {
        Ok(Target::Key(keys::canonical_modifier_vk(c.key)))
    } else {
        Ok(Target::Combo(c))
    }
}

fn output_of(send: &Option<String>, action: &Option<Action>) -> Result<Output, String> {
    match (send, action) {
        (Some(s), None) => keys::parse_sequence(s).map(Output::Send),
        (None, Some(a)) => Ok(Output::Action(a.clone())),
        (Some(_), Some(_)) => Err("use either `send` or `action`, not both".into()),
        (None, None) => Err("missing `send` or `action`".into()),
    }
}

impl Compiled {
    pub fn compile(cfg: &Config, snippets: &[Snippet]) -> Compiled {
        let kb = &cfg.keyboard;
        let mut warnings = vec![];
        let mut layer_names = vec!["base".to_string()];
        layer_names.extend(kb.layers.keys().cloned());
        let mut layers: Vec<LayerTable> = layer_names
            .iter()
            .map(|n| LayerTable {
                name: n.clone(),
                ..Default::default()
            })
            .collect();

        let add_remap = |table: &mut LayerTable,
                         from: &str,
                         to: &Option<String>,
                         tap: &Option<String>,
                         hold: &Option<String>,
                         cond: Option<Cond>,
                         ctx: &str,
                         warnings: &mut Vec<String>| {
            let Some(from_vk) = keys::vk_from_name(from) else {
                warnings.push(format!("{ctx}: unknown key `{from}`"));
                return;
            };
            let kind = match (to, tap, hold) {
                (Some(t), None, None) => parse_target(t, &layer_names).map(RemapKind::Simple),
                (None, Some(t), Some(h)) => {
                    parse_target(t, &layer_names).and_then(|tap| parse_target(h, &layer_names).map(|hold| RemapKind::TapHold { tap, hold }))
                }
                _ => Err("a remap needs `to`, or both `tap` and `hold`".into()),
            };
            match kind {
                Ok(kind) => table.remaps.entry(from_vk).or_default().push(RemapRule { kind, cond }),
                Err(e) => warnings.push(format!("{ctx}: {e}")),
            }
        };

        let add_hotkey = |table: &mut LayerTable,
                          keys_s: &str,
                          out: Result<Output, String>,
                          cond: Option<Cond>,
                          source: String,
                          warnings: &mut Vec<String>| {
            let combo = match Combo::parse(keys_s) {
                Ok(c) => c,
                Err(e) => {
                    warnings.push(format!("{source}: {e}"));
                    return;
                }
            };
            match out {
                Ok(out) => table
                    .hotkeys
                    .entry(combo.key)
                    .or_default()
                    .push(HotkeyRule { combo, out, cond, source }),
                Err(e) => warnings.push(format!("{source} ({keys_s}): {e}")),
            }
        };

        // ---- user remaps / hotkeys (highest priority)
        for (i, r) in kb.remaps.iter().enumerate() {
            let cond = r.when.as_ref().map(|w| Cond::from_when(w, &mut warnings, "remap"));
            add_remap(
                &mut layers[0],
                &r.from,
                &r.to,
                &r.tap,
                &r.hold,
                cond,
                &format!("keyboard.remaps[{i}]"),
                &mut warnings,
            );
        }
        for (i, h) in kb.hotkeys.iter().enumerate() {
            let ctx = format!("keyboard.hotkeys[{i}]");
            let cond = h.when.as_ref().map(|w| Cond::from_when(w, &mut warnings, &ctx));
            let out = output_of(&h.send, &h.action.as_ref().map(|a| a.0.clone()));
            add_hotkey(&mut layers[0], &h.keys, out, cond, ctx, &mut warnings);
        }
        for (li, (name, layer)) in kb.layers.iter().enumerate() {
            let idx = li + 1;
            for (i, r) in layer.remaps.iter().enumerate() {
                let cond = r.when.as_ref().map(|w| Cond::from_when(w, &mut warnings, "remap"));
                add_remap(
                    &mut layers[idx],
                    &r.from,
                    &r.to,
                    &r.tap,
                    &r.hold,
                    cond,
                    &format!("keyboard.layers.{name}.remaps[{i}]"),
                    &mut warnings,
                );
            }
            for (i, h) in layer.hotkeys.iter().enumerate() {
                let ctx = format!("keyboard.layers.{name}.hotkeys[{i}]");
                let cond = h.when.as_ref().map(|w| Cond::from_when(w, &mut warnings, &ctx));
                let out = output_of(&h.send, &h.action.as_ref().map(|a| a.0.clone()));
                add_hotkey(&mut layers[idx], &h.keys, out, cond, ctx, &mut warnings);
            }
        }

        // ---- launcher hotkeys
        for (tool, hk) in cfg.tools.hotkeys() {
            if hk.trim().is_empty() {
                continue;
            }
            add_hotkey(
                &mut layers[0],
                hk,
                Ok(Output::Action(Action::ToolOpen { tool: tool.to_string() })),
                None,
                format!("tools.{tool}.hotkey"),
                &mut warnings,
            );
        }

        // ---- virtual desktop hotkeys
        let vd = &cfg.virtual_desktops;
        if vd.enabled {
            let excl = Some(Cond::processes(&[], &vd.exclude_processes));
            let n = vd.count.clamp(1, 9);
            for i in 1..=n {
                let tpl = |t: &str| t.replace("{n}", &i.to_string());
                if !vd.hotkeys.switch.is_empty() {
                    add_hotkey(
                        &mut layers[0],
                        &tpl(&vd.hotkeys.switch),
                        Ok(Output::Action(Action::DesktopSwitch { index: i })),
                        excl.clone(),
                        "virtualDesktops.hotkeys.switch".into(),
                        &mut warnings,
                    );
                }
                if !vd.hotkeys.move_window.is_empty() {
                    add_hotkey(
                        &mut layers[0],
                        &tpl(&vd.hotkeys.move_window),
                        Ok(Output::Action(Action::DesktopMoveWindow { index: i, follow: false })),
                        excl.clone(),
                        "virtualDesktops.hotkeys.moveWindow".into(),
                        &mut warnings,
                    );
                }
                if !vd.hotkeys.move_and_follow.is_empty() {
                    add_hotkey(
                        &mut layers[0],
                        &tpl(&vd.hotkeys.move_and_follow),
                        Ok(Output::Action(Action::DesktopMoveWindow { index: i, follow: true })),
                        excl.clone(),
                        "virtualDesktops.hotkeys.moveAndFollow".into(),
                        &mut warnings,
                    );
                }
            }
            if !vd.hotkeys.next.is_empty() {
                add_hotkey(
                    &mut layers[0],
                    &vd.hotkeys.next,
                    Ok(Output::Action(Action::DesktopNext)),
                    excl.clone(),
                    "virtualDesktops.hotkeys.next".into(),
                    &mut warnings,
                );
            }
            if !vd.hotkeys.prev.is_empty() {
                add_hotkey(
                    &mut layers[0],
                    &vd.hotkeys.prev,
                    Ok(Output::Action(Action::DesktopPrev)),
                    excl.clone(),
                    "virtualDesktops.hotkeys.prev".into(),
                    &mut warnings,
                );
            }
        }

        // ---- presets (lowest priority)
        for def in presets::all() {
            let Some(pc) = kb.presets.get(def.id) else { continue };
            if !pc.enabled {
                continue;
            }
            for b in &def.bindings {
                if pc.disabled.iter().any(|d| d == &b.id) {
                    continue;
                }
                let cond = Some(Cond::processes(&b.only_processes, &[]).and_exclude(&pc.exclude_processes));
                let source = format!("preset:{}/{}", def.id, b.id);
                match &b.kind {
                    PresetKind::Hotkey { keys, send, action } => {
                        add_hotkey(&mut layers[0], keys, output_of(send, action), cond, source, &mut warnings);
                    }
                    PresetKind::Remap { from, to, tap, hold } => {
                        add_remap(&mut layers[0], from, to, tap, hold, cond, &source, &mut warnings);
                    }
                }
            }
        }

        // ---- chords
        let mut chords = vec![];
        for (i, ch) in kb.chords.iter().enumerate() {
            let ctx = format!("keyboard.chords[{i}]");
            if ch.keys.len() != 2 {
                warnings.push(format!("{ctx}: chords need exactly 2 keys"));
                continue;
            }
            let (Some(a), Some(b)) = (keys::vk_from_name(&ch.keys[0]), keys::vk_from_name(&ch.keys[1])) else {
                warnings.push(format!("{ctx}: unknown key"));
                continue;
            };
            match output_of(&ch.send, &ch.action.as_ref().map(|a| a.0.clone())) {
                Ok(out) => chords.push(ChordRule {
                    a,
                    b,
                    out,
                    cond: ch.when.as_ref().map(|w| Cond::from_when(w, &mut warnings, &ctx)),
                }),
                Err(e) => warnings.push(format!("{ctx}: {e}")),
            }
        }

        let emergency = match Combo::parse(&cfg.general.emergency_stop) {
            Ok(c) => Some(c),
            Err(e) => {
                warnings.push(format!("general.emergencyStop: {e}"));
                Combo::parse("Ctrl+Alt+Shift+Escape").ok()
            }
        };

        let snippets = if cfg.tools.snippets.auto_expand {
            snippets
                .iter()
                .filter_map(|s| s.keyword.as_ref().filter(|k| !k.is_empty()).map(|k| (k.to_lowercase(), s.id())))
                .collect()
        } else {
            vec![]
        };

        // hotkey conflicts (same combo, both unconditional) -> warning
        for l in &layers {
            for list in l.hotkeys.values() {
                let mut seen: HashSet<Combo> = HashSet::new();
                for r in list.iter().filter(|r| r.cond.is_none()) {
                    if !seen.insert(r.combo) {
                        warnings.push(format!("{}: `{}` is already bound earlier and will never fire", r.source, r.combo));
                    }
                }
            }
        }

        Compiled {
            enabled: kb.enabled,
            layers,
            chords,
            emergency,
            tap_hold_ms: kb.timing.tap_hold_ms.max(50),
            chord_ms: kb.timing.chord_ms.max(10),
            snippets,
            warnings,
        }
    }

    pub fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.name == name)
    }
}

// ============================================================================ runtime

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub vk: u16,
    pub up: bool,
}

impl Stroke {
    pub fn down(vk: u16) -> Stroke {
        Stroke { vk, up: false }
    }
    pub fn up(vk: u16) -> Stroke {
        Stroke { vk, up: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Inject(Vec<Stroke>),
    Run(Action),
    /// Arm (or re-arm) the single engine timer.
    SetTimer(u32),
    KillTimer,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub suppress: bool,
    pub effects: Vec<Effect>,
}

impl Decision {
    fn pass() -> Self {
        Decision {
            suppress: false,
            effects: vec![],
        }
    }
    fn suppress(effects: Vec<Effect>) -> Self {
        Decision { suppress: true, effects }
    }
}

pub struct Env<'a> {
    pub fg: &'a Foreground,
    /// Character produced by a VK with the current keyboard layout (for snippet keywords).
    pub char_for: &'a dyn Fn(u16, bool) -> Option<char>,
    /// Whether the OS currently considers a VK down (`GetAsyncKeyState`).
    /// Used to self-heal if Windows skipped a key-up (Secure Desktop, UAC, Lock).
    pub os_key_down: &'a dyn Fn(u16) -> bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Down {
    /// OS received the physical key.
    Passed,
    /// Swallowed (also swallow the release).
    Suppressed,
    /// We injected this logical key instead.
    Mapped(u16),
    /// A hotkey fired while `mods` were active.
    Hotkey { mods: u8, out: Output2 },
    Hyper,
    Layer(usize),
    TapHoldPending,
    TapHoldHeld(Target),
    ChordPending,
}

/// Output wrapper with PartialEq so `Down` can derive it.
#[derive(Clone, Debug)]
struct Output2(Output);
impl PartialEq for Output2 {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Debug)]
enum Pending {
    TapHold { vk: u16, tap: Target, hold: Target },
    Chord { vk: u16 },
}

#[derive(Default)]
pub struct Engine {
    /// Physically held keys and how we handled their key-down.
    down: HashMap<u16, Down>,
    /// Side-specific modifier VKs the OS currently believes are down.
    /// Kept separate from physical state (`down`) so hotkeys can cleanly release
    /// OS modifiers without re-pressing them (no Alt/Win menu flicker or stuck keys).
    os_mods: HashSet<u16>,
    hyper: u32,
    layers_active: Vec<usize>,
    toggled_layers: Vec<usize>,
    pending: Option<Pending>,
    paused: bool,
    /// Alt/Win bits that need a mask keystroke before their OS release.
    mask_bits: u8,
    typed: String,
}

const MASK_PAIR: [Stroke; 2] = [Stroke { vk: vk::MASK, up: false }, Stroke { vk: vk::MASK, up: true }];

fn merge_effects(effects: Vec<Effect>) -> Vec<Effect> {
    let mut out: Vec<Effect> = Vec::with_capacity(effects.len());
    for e in effects {
        match e {
            Effect::Inject(s) if s.is_empty() => {}
            Effect::Inject(mut s) => {
                if let Some(Effect::Inject(prev)) = out.last_mut() {
                    prev.append(&mut s);
                } else {
                    out.push(Effect::Inject(s));
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn has_inject(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Inject(s) if !s.is_empty()))
}

fn prepend_effects(mut pre: Vec<Effect>, mut dec: Decision) -> Decision {
    if !pre.is_empty() {
        pre.append(&mut dec.effects);
        dec.effects = pre;
    }
    dec
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Pause/resume from outside (tray, action). Releases anything we hold.
    pub fn set_paused(&mut self, p: bool) -> Vec<Effect> {
        let e = self.release_all();
        self.paused = p;
        e
    }

    /// Side-specific modifier VKs currently held according to physical/logical `down` state.
    fn phys_mod_vks(&self) -> Vec<u16> {
        let mut v: Vec<u16> = Vec::new();
        for (&phys, d) in &self.down {
            let candidate = match d {
                Down::Passed if keys::is_modifier(phys) => Some(keys::canonical_modifier_vk(phys)),
                Down::Mapped(l) if keys::is_modifier(*l) => Some(keys::canonical_modifier_vk(*l)),
                Down::TapHoldHeld(Target::Key(k)) if keys::is_modifier(*k) => Some(keys::canonical_modifier_vk(*k)),
                _ => None,
            };
            if let Some(vkc) = candidate {
                if !v.contains(&vkc) {
                    v.push(vkc);
                }
            }
        }
        v.sort_unstable();
        v
    }

    /// Current logical modifier bits (from physical state + any passthrough OS mods + virtual Hyper).
    pub fn mods(&self) -> u8 {
        let mut b = 0;
        for v in self.phys_mod_vks() {
            b |= keys::modifier_bit(v).unwrap_or(0);
        }
        for v in &self.os_mods {
            b |= keys::modifier_bit(*v).unwrap_or(0);
        }
        if self.hyper > 0 {
            b |= m::HYPER;
        }
        b
    }

    /// Modifier bits including a pending TapHold modifier (so emergency stop never misses it).
    fn mods_including_pending(&self) -> u8 {
        let mut b = self.mods();
        if let Some(Pending::TapHold { hold, .. }) = &self.pending {
            match hold {
                Target::Key(k) => b |= keys::modifier_bit(*k).unwrap_or(0),
                Target::Hyper => b |= m::HYPER,
                _ => {}
            }
        }
        b
    }

    pub fn active_layers(&self) -> Vec<usize> {
        let mut v = self.toggled_layers.clone();
        v.extend(self.layers_active.iter().copied());
        v
    }

    pub fn toggle_layer(&mut self, idx: usize) {
        if let Some(p) = self.toggled_layers.iter().position(|l| *l == idx) {
            self.toggled_layers.remove(p);
        } else {
            self.toggled_layers.push(idx);
        }
    }

    pub fn reset_typed(&mut self) {
        self.typed.clear();
    }

    /// Release everything we hold in the OS and forget all state (config reload, pause, lock, UAC).
    pub fn release_all(&mut self) -> Vec<Effect> {
        let mut strokes = vec![];
        for (_, d) in self.down.drain() {
            match d {
                Down::Mapped(l) if !keys::is_modifier(l) => strokes.push(Stroke::up(l)),
                Down::TapHoldHeld(Target::Key(k)) if !keys::is_modifier(k) => strokes.push(Stroke::up(k)),
                _ => {}
            }
        }
        let mut mods: Vec<u16> = self.os_mods.drain().collect();
        mods.sort_unstable();
        let needs_mask = mods
            .iter()
            .any(|v| keys::modifier_bit(*v).unwrap_or(0) & (m::ALT | m::WIN) != 0);
        if needs_mask {
            strokes.extend(MASK_PAIR);
        }
        for v in mods {
            strokes.push(Stroke::up(v));
        }
        self.hyper = 0;
        self.layers_active.clear();
        self.pending = None;
        self.mask_bits = 0;
        self.typed.clear();
        let mut e = vec![Effect::KillTimer];
        if !strokes.is_empty() {
            e.push(Effect::Inject(strokes));
        }
        e
    }

    /// Self-heal if Windows dropped a modifier key-up (Secure Desktop, UAC, Lock, etc.).
    fn reconcile_os_mods(&mut self, env: &Env) {
        let stale: Vec<u16> = self
            .os_mods
            .iter()
            .copied()
            .filter(|v| !(env.os_key_down)(*v))
            .collect();
        if stale.is_empty() {
            return;
        }
        for v in &stale {
            self.os_mods.remove(v);
        }
        self.down.retain(|&phys, d| match d {
            Down::Passed if keys::is_modifier(phys) => !stale.contains(&keys::canonical_modifier_vk(phys)),
            Down::Mapped(l) if keys::is_modifier(*l) => !stale.contains(&keys::canonical_modifier_vk(*l)),
            Down::TapHoldHeld(Target::Key(k)) if keys::is_modifier(*k) => !stale.contains(&keys::canonical_modifier_vk(*k)),
            _ => true,
        });
        for bit in [m::ALT, m::WIN] {
            if !self.os_mods.iter().any(|v| keys::modifier_bit(*v) == Some(bit)) {
                self.mask_bits &= !bit;
            }
        }
    }

    /// Release all modifiers currently held in the OS (with mask if Alt/Win), keeping `self.down` intact.
    fn release_os_mods(&mut self) -> Vec<Stroke> {
        if self.os_mods.is_empty() {
            return vec![];
        }
        let mut mods: Vec<u16> = self.os_mods.drain().collect();
        mods.sort_unstable();
        let bits = mods.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
        let mut s = Vec::with_capacity(mods.len() + 2);
        if bits & (m::ALT | m::WIN) != 0 {
            s.extend(MASK_PAIR);
            self.mask_bits &= !(bits & (m::ALT | m::WIN));
        }
        for v in mods {
            s.push(Stroke::up(v));
        }
        s
    }

    /// Bring OS modifiers up to date with `phys_mod_vks` before passing a real key to Windows.
    fn sync_os_mods_for_passthrough(&mut self) -> Vec<Stroke> {
        let mut s = vec![];
        for v in self.phys_mod_vks() {
            if self.os_mods.insert(v) {
                s.push(Stroke::down(v));
            }
        }
        s
    }

    /// A mouse button went down: resolve pending tap/hold as "hold" (Alt+click etc.).
    pub fn on_mouse_button(&mut self, c: &Compiled) -> Vec<Effect> {
        self.typed.clear();
        match self.pending {
            Some(Pending::TapHold { .. }) => self.resolve_hold(true),
            Some(Pending::Chord { .. }) => self.flush_chord(c, None),
            None => vec![],
        }
    }

    /// Something (e.g. a window drag) consumed input while Alt/Win were held.
    pub fn note_consumed(&mut self) {
        let b = self.os_mods.iter().fold(0u8, |acc, v| acc | keys::modifier_bit(*v).unwrap_or(0)) & (m::ALT | m::WIN);
        self.mask_bits |= b;
    }

    pub fn on_timer(&mut self, c: &Compiled, _env: &Env) -> Vec<Effect> {
        match self.pending {
            Some(Pending::TapHold { .. }) => self.resolve_hold(true),
            Some(Pending::Chord { .. }) => self.flush_chord(c, None),
            None => vec![Effect::KillTimer],
        }
    }

    pub fn on_key(&mut self, c: &Compiled, vkc: u16, is_down: bool, env: &Env) -> Decision {
        let mut dec = if is_down {
            self.key_down(c, vkc, env)
        } else {
            self.key_up(c, vkc, env)
        };
        dec.effects = merge_effects(dec.effects);
        dec
    }

    // ------------------------------------------------------------------ down

    fn key_down(&mut self, c: &Compiled, vkc: u16, env: &Env) -> Decision {
        self.reconcile_os_mods(env);

        // emergency stop works even while paused or while a modifier is TapHoldPending
        if let Some(e) = c.emergency {
            let eff_mods = self.mods_including_pending() & !m::HYPER;
            let want_mods = e.mods & !m::HYPER;
            let os_fallback_match = want_mods != 0
                && (want_mods & m::CTRL == 0 || (env.os_key_down)(vk::LCONTROL) || (env.os_key_down)(vk::RCONTROL))
                && (want_mods & m::ALT == 0 || (env.os_key_down)(vk::LMENU) || (env.os_key_down)(vk::RMENU))
                && (want_mods & m::SHIFT == 0 || (env.os_key_down)(vk::LSHIFT) || (env.os_key_down)(vk::RSHIFT))
                && (want_mods & m::WIN == 0 || (env.os_key_down)(vk::LWIN) || (env.os_key_down)(vk::RWIN));
            if e.key == vkc && (eff_mods == want_mods || os_fallback_match) && !self.down.contains_key(&vkc) {
                let mut effects = self.release_all();
                self.paused = !self.paused;
                self.down.insert(vkc, Down::Suppressed);
                effects.push(Effect::Run(Action::Internal(InternalAction::HooksPaused(self.paused))));
                return Decision::suppress(effects);
            }
        }
        if self.paused || !c.enabled {
            self.track_passthrough(vkc, true);
            return Decision::pass();
        }

        let mut pre = vec![];
        match self.pending.clone() {
            Some(Pending::TapHold { vk: pv, .. }) if pv == vkc => return Decision::suppress(vec![]),
            Some(Pending::TapHold { .. }) => pre.extend(self.resolve_hold(false)),
            Some(Pending::Chord { vk: pv }) if pv == vkc => return Decision::suppress(vec![]),
            Some(Pending::Chord { vk: first }) => {
                if let Some(rule) = c
                    .chords
                    .iter()
                    .find(|r| ((r.a == first && r.b == vkc) || (r.b == first && r.a == vkc)) && cond_ok(&r.cond, env.fg))
                {
                    self.pending = None;
                    self.down.insert(first, Down::Suppressed);
                    self.down.insert(vkc, Down::Suppressed);
                    let mut effects = vec![Effect::KillTimer];
                    effects.extend(self.run_output(&rule.out.clone()));
                    self.note_consumed();
                    return Decision::suppress(effects);
                }
                pre.extend(self.flush_chord(c, Some(env)));
            }
            None => {}
        }

        // auto-repeat handling
        if let Some(d) = self.down.get(&vkc).cloned() {
            match d {
                Down::Hotkey { mods, out } => {
                    if self.mods() != mods {
                        self.down.remove(&vkc);
                    } else {
                        let dec = match &out.0 {
                            Output::Action(_) => Decision::suppress(vec![]),
                            Output::Send(seq) if seq.iter().all(|cb| keys::is_repeatable_combo(*cb)) => {
                                let e = self.run_output(&out.0);
                                Decision::suppress(e)
                            }
                            Output::Send(_) => Decision::suppress(vec![]),
                        };
                        return prepend_effects(pre, dec);
                    }
                }
                Down::Passed => {
                    if keys::is_modifier(vkc) {
                        let cv = keys::canonical_modifier_vk(vkc);
                        if !self.os_mods.contains(&cv) {
                            return prepend_effects(pre, Decision::suppress(vec![]));
                        }
                    }
                    if has_inject(&pre) {
                        return prepend_effects(pre, Decision::suppress(vec![Effect::Inject(vec![Stroke::down(vkc)])]));
                    }
                    return prepend_effects(pre, Decision::pass());
                }
                Down::Mapped(l) => {
                    if keys::is_modifier(l) && !self.os_mods.contains(&keys::canonical_modifier_vk(l)) {
                        return prepend_effects(pre, Decision::suppress(vec![]));
                    }
                    return prepend_effects(pre, Decision::suppress(vec![Effect::Inject(vec![Stroke::down(l)])]));
                }
                _ => return prepend_effects(pre, Decision::suppress(vec![])),
            }
        }

        let pre_has_inject = has_inject(&pre);
        let dec = self.process_down(c, vkc, env, true, pre_has_inject);
        prepend_effects(pre, dec)
    }

    fn find_remap<'c>(&self, c: &'c Compiled, vkc: u16, fg: &Foreground) -> Option<&'c RemapRule> {
        for li in self.active_layers().iter().rev().chain(std::iter::once(&0usize)) {
            if let Some(list) = c.layers.get(*li).and_then(|l| l.remaps.get(&vkc)) {
                if let Some(r) = list.iter().find(|r| cond_ok(&r.cond, fg)) {
                    return Some(r);
                }
            }
        }
        None
    }

    fn find_hotkey<'c>(&self, c: &'c Compiled, key: u16, mods: u8, fg: &Foreground) -> Option<&'c HotkeyRule> {
        for li in self.active_layers().iter().rev().chain(std::iter::once(&0usize)) {
            if let Some(list) = c.layers.get(*li).and_then(|l| l.hotkeys.get(&key)) {
                if let Some(r) = list.iter().find(|r| r.combo.mods == mods && cond_ok(&r.cond, fg)) {
                    return Some(r);
                }
            }
        }
        None
    }

    fn process_down(&mut self, c: &Compiled, vkc: u16, env: &Env, allow_chord: bool, pre_has_inject: bool) -> Decision {
        if let Some(rule) = self.find_remap(c, vkc, env.fg) {
            match rule.kind.clone() {
                RemapKind::Simple(Target::None) => {
                    self.down.insert(vkc, Down::Suppressed);
                    return Decision::suppress(vec![]);
                }
                RemapKind::Simple(Target::Key(l)) => return self.logical_down(c, l, vkc, env, pre_has_inject),
                RemapKind::Simple(Target::Combo(cb)) => {
                    self.down.insert(vkc, Down::Suppressed);
                    let e = self.run_output(&Output::Send(vec![cb]));
                    return Decision::suppress(e);
                }
                RemapKind::Simple(Target::Hyper) => {
                    self.hyper += 1;
                    self.down.insert(vkc, Down::Hyper);
                    return Decision::suppress(vec![]);
                }
                RemapKind::Simple(Target::Layer(i)) => {
                    self.layers_active.push(i);
                    self.down.insert(vkc, Down::Layer(i));
                    return Decision::suppress(vec![]);
                }
                RemapKind::TapHold { tap, hold } => {
                    self.pending = Some(Pending::TapHold { vk: vkc, tap, hold });
                    self.down.insert(vkc, Down::TapHoldPending);
                    return Decision::suppress(vec![Effect::SetTimer(c.tap_hold_ms)]);
                }
            }
        }
        if allow_chord
            && self.pending.is_none()
            && self.mods() == 0
            && c.chords.iter().any(|r| (r.a == vkc || r.b == vkc) && cond_ok(&r.cond, env.fg))
        {
            self.pending = Some(Pending::Chord { vk: vkc });
            self.down.insert(vkc, Down::ChordPending);
            return Decision::suppress(vec![Effect::SetTimer(c.chord_ms)]);
        }
        self.logical_down(c, vkc, vkc, env, pre_has_inject)
    }

    fn logical_down(&mut self, c: &Compiled, l: u16, phys: u16, env: &Env, pre_has_inject: bool) -> Decision {
        if keys::is_modifier(l) {
            let cv = keys::canonical_modifier_vk(l);
            self.os_mods.insert(cv);
            if cv == phys && !pre_has_inject {
                self.down.insert(phys, Down::Passed);
                return Decision::pass();
            }
            self.down.insert(phys, Down::Mapped(cv));
            return Decision::suppress(vec![Effect::Inject(vec![Stroke::down(cv)])]);
        }
        let mods = self.mods();
        if let Some(rule) = self.find_hotkey(c, l, mods, env.fg) {
            let out = rule.out.clone();
            self.down.insert(
                phys,
                Down::Hotkey {
                    mods,
                    out: Output2(out.clone()),
                },
            );
            self.typed.clear();
            let effects = self.run_output(&out);
            self.note_consumed();
            return Decision::suppress(effects);
        }
        if mods & m::HYPER != 0 {
            self.down.insert(phys, Down::Suppressed);
            let combo = Combo {
                mods: m::CTRL | m::ALT | m::SHIFT | m::WIN,
                key: l,
            };
            let e = self.run_output(&Output::Send(vec![combo]));
            return Decision::suppress(e);
        }

        let mut sync = self.sync_os_mods_for_passthrough();
        let os_bits = self.os_mods.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
        self.mask_bits &= !(os_bits & (m::ALT | m::WIN));

        let mut extra = vec![];
        if let Some(e) = self.track_typed(c, l, mods, env) {
            extra.push(e);
        }
        if l == phys && sync.is_empty() && !pre_has_inject {
            self.down.insert(phys, Down::Passed);
            Decision {
                suppress: false,
                effects: extra,
            }
        } else {
            self.down.insert(phys, Down::Mapped(l));
            sync.push(Stroke::down(l));
            let mut e = vec![Effect::Inject(sync)];
            e.extend(extra);
            Decision::suppress(e)
        }
    }

    // ------------------------------------------------------------------ up

    fn key_up(&mut self, c: &Compiled, vkc: u16, env: &Env) -> Decision {
        if self.paused || !c.enabled {
            if let Some(d) = self.down.remove(&vkc) {
                return match d {
                    Down::Passed => {
                        self.track_passthrough(vkc, false);
                        Decision::pass()
                    }
                    _ => Decision::suppress(vec![]),
                };
            }
            self.track_passthrough(vkc, false);
            return Decision::pass();
        }
        let mut pre = vec![];
        match self.pending.clone() {
            Some(Pending::TapHold { vk: pv, tap, .. }) if pv == vkc => {
                self.pending = None;
                self.down.remove(&vkc);
                let mut e = vec![Effect::KillTimer];
                e.extend(self.tap(&tap));
                return Decision::suppress(e);
            }
            Some(Pending::Chord { vk: pv }) if pv == vkc => {
                pre.extend(self.flush_chord(c, Some(env)));
            }
            _ => {}
        }
        let d = self.down.remove(&vkc);
        let dec = match d {
            None => {
                self.track_passthrough(vkc, false);
                Decision::pass()
            }
            Some(Down::Passed) => {
                if keys::is_modifier(vkc) {
                    let cv = keys::canonical_modifier_vk(vkc);
                    if !self.os_mods.remove(&cv) {
                        Decision::suppress(vec![])
                    } else if let Some(strokes) = self.masked_release(cv) {
                        Decision::suppress(vec![Effect::Inject(strokes)])
                    } else {
                        Decision::pass()
                    }
                } else {
                    Decision::pass()
                }
            }
            Some(Down::Mapped(l)) => {
                if keys::is_modifier(l) {
                    let cv = keys::canonical_modifier_vk(l);
                    if !self.os_mods.remove(&cv) {
                        Decision::suppress(vec![])
                    } else {
                        let strokes = self.masked_release(cv).unwrap_or_else(|| vec![Stroke::up(cv)]);
                        Decision::suppress(vec![Effect::Inject(strokes)])
                    }
                } else {
                    Decision::suppress(vec![Effect::Inject(vec![Stroke::up(l)])])
                }
            }
            Some(Down::Hyper) => {
                self.hyper = self.hyper.saturating_sub(1);
                Decision::suppress(vec![])
            }
            Some(Down::Layer(i)) => {
                if let Some(p) = self.layers_active.iter().rposition(|x| *x == i) {
                    self.layers_active.remove(p);
                }
                Decision::suppress(vec![])
            }
            Some(Down::TapHoldHeld(t)) => {
                let e = self.release_hold(&t);
                Decision::suppress(e)
            }
            Some(_) => Decision::suppress(vec![]),
        };
        prepend_effects(pre, dec)
    }

    /// Mask (if needed) then release a modifier VK.
    fn masked_release(&mut self, l: u16) -> Option<Vec<Stroke>> {
        let bit = keys::modifier_bit(l)?;
        if bit & (m::ALT | m::WIN) != 0 && self.mask_bits & bit != 0 {
            if !self.os_mods.iter().any(|v| keys::modifier_bit(*v) == Some(bit)) {
                self.mask_bits &= !bit;
            }
            return Some(vec![MASK_PAIR[0], MASK_PAIR[1], Stroke::up(l)]);
        }
        None
    }

    fn track_passthrough(&mut self, vkc: u16, down: bool) {
        if keys::is_modifier(vkc) {
            let cv = keys::canonical_modifier_vk(vkc);
            if down {
                self.os_mods.insert(cv);
            } else {
                self.os_mods.remove(&cv);
            }
        }
    }

    // ------------------------------------------------------------------ tap/hold, chords

    fn resolve_hold(&mut self, inject_mod: bool) -> Vec<Effect> {
        let Some(Pending::TapHold { vk: pv, hold, .. }) = self.pending.take() else {
            return vec![];
        };
        let mut e = vec![Effect::KillTimer];
        let normalized_hold = match hold {
            Target::Key(k) if keys::is_modifier(k) => {
                let cv = keys::canonical_modifier_vk(k);
                if inject_mod {
                    if self.os_mods.insert(cv) {
                        let bit = keys::modifier_bit(cv).unwrap_or(0);
                        if bit & (m::ALT | m::WIN) != 0 {
                            self.mask_bits |= bit;
                        }
                        e.push(Effect::Inject(vec![Stroke::down(cv)]));
                    }
                }
                Target::Key(cv)
            }
            Target::Key(k) => {
                e.push(Effect::Inject(vec![Stroke::down(k)]));
                Target::Key(k)
            }
            Target::Hyper => {
                self.hyper += 1;
                Target::Hyper
            }
            Target::Layer(i) => {
                self.layers_active.push(i);
                Target::Layer(i)
            }
            Target::Combo(cb) => {
                e.extend(self.run_output(&Output::Send(vec![cb])));
                Target::Combo(cb)
            }
            Target::None => Target::None,
        };
        self.down.insert(pv, Down::TapHoldHeld(normalized_hold));
        e
    }

    fn release_hold(&mut self, t: &Target) -> Vec<Effect> {
        match t {
            Target::Key(k) => {
                if keys::is_modifier(*k) {
                    let cv = keys::canonical_modifier_vk(*k);
                    if !self.os_mods.remove(&cv) {
                        return vec![];
                    }
                    let strokes = self.masked_release(cv).unwrap_or_else(|| vec![Stroke::up(cv)]);
                    return vec![Effect::Inject(strokes)];
                }
                vec![Effect::Inject(vec![Stroke::up(*k)])]
            }
            Target::Hyper => {
                self.hyper = self.hyper.saturating_sub(1);
                vec![]
            }
            Target::Layer(i) => {
                if let Some(p) = self.layers_active.iter().rposition(|x| x == i) {
                    self.layers_active.remove(p);
                }
                vec![]
            }
            _ => vec![],
        }
    }

    fn tap(&mut self, t: &Target) -> Vec<Effect> {
        match t {
            Target::Key(k) => vec![Effect::Inject(vec![Stroke::down(*k), Stroke::up(*k)])],
            Target::Combo(cb) => self.run_output(&Output::Send(vec![*cb])),
            Target::Layer(i) => {
                self.toggle_layer(*i);
                vec![]
            }
            _ => vec![],
        }
    }

    /// Replay the key that started a chord as a normal key.
    fn flush_chord(&mut self, c: &Compiled, env: Option<&Env>) -> Vec<Effect> {
        let Some(Pending::Chord { vk: first }) = self.pending.take() else {
            return vec![];
        };
        self.down.remove(&first);
        let mut e = vec![Effect::KillTimer];
        let fg = Foreground::default();
        let nochar = |_: u16, _: bool| None;
        let always_down = |_: u16| true;
        let fallback = Env {
            fg: &fg,
            char_for: &nochar,
            os_key_down: &always_down,
        };
        let env = env.unwrap_or(&fallback);
        let dec = self.process_down(c, first, env, false, true);
        e.extend(dec.effects);
        if !dec.suppress {
            e.push(Effect::Inject(vec![Stroke::down(first)]));
        }
        e
    }

    // ------------------------------------------------------------------ outputs

    fn run_output(&mut self, out: &Output) -> Vec<Effect> {
        match out {
            Output::Action(a) => {
                let mut e = vec![];
                let rel = self.release_os_mods();
                if !rel.is_empty() {
                    e.push(Effect::Inject(rel));
                }
                e.push(Effect::Run(a.clone()));
                e
            }
            Output::Send(seq) => {
                let mut strokes = vec![];
                for combo in seq {
                    strokes.extend(self.combo_strokes(*combo));
                }
                if strokes.is_empty() {
                    vec![]
                } else {
                    vec![Effect::Inject(strokes)]
                }
            }
        }
    }

    /// Keystrokes for `combo`, cleanly releasing OS-held modifiers that are not part of it
    /// WITHOUT re-pressing them afterwards (physical state stays in `self.down`).
    pub fn combo_strokes(&mut self, combo: Combo) -> Vec<Stroke> {
        let target = combo.mods & !m::HYPER;
        let mut held: Vec<u16> = self.os_mods.iter().copied().collect();
        held.sort_unstable();
        let release: Vec<u16> = held
            .iter()
            .copied()
            .filter(|v| target & keys::modifier_bit(*v).unwrap_or(0) == 0)
            .collect();
        for r in &release {
            self.os_mods.remove(r);
        }
        let held_bits = self.os_mods.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
        let press: Vec<u16> = [m::CTRL, m::ALT, m::SHIFT, m::WIN]
            .into_iter()
            .filter(|b| target & b != 0 && held_bits & b == 0)
            .map(keys::modifier_vk)
            .collect();
        let mut s = vec![];
        let release_bits = release.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
        if release_bits & (m::ALT | m::WIN) != 0 {
            s.extend(MASK_PAIR);
            self.mask_bits &= !(release_bits & (m::ALT | m::WIN));
        }
        for r in &release {
            s.push(Stroke::up(*r));
        }
        for p in &press {
            s.push(Stroke::down(*p));
        }
        if combo.key != 0 {
            s.push(Stroke::down(combo.key));
            s.push(Stroke::up(combo.key));
        }
        for p in press.iter().rev() {
            s.push(Stroke::up(*p));
        }
        s
    }

    fn track_typed(&mut self, c: &Compiled, l: u16, mods: u8, env: &Env) -> Option<Effect> {
        if c.snippets.is_empty() {
            return None;
        }
        if mods & (m::CTRL | m::ALT | m::WIN | m::HYPER) != 0 {
            self.typed.clear();
            return None;
        }
        if l == vk::BACK {
            self.typed.pop();
            return None;
        }
        let Some(ch) = (env.char_for)(l, mods & m::SHIFT != 0) else {
            self.typed.clear();
            return None;
        };
        if ch.is_control() {
            self.typed.clear();
            return None;
        }
        self.typed.extend(ch.to_lowercase());
        if self.typed.chars().count() > 64 {
            let skip = self.typed.chars().count() - 64;
            self.typed = self.typed.chars().skip(skip).collect();
        }
        for (kw, id) in &c.snippets {
            if self.typed.ends_with(kw.as_str()) {
                let erase = kw.chars().count();
                self.typed.clear();
                return Some(Effect::Run(Action::Internal(InternalAction::SnippetAutoExpand {
                    id: id.clone(),
                    erase,
                })));
            }
        }
        None
    }
}

// ============================================================================ tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Hotkey, PresetConfig, Remap};

    const A: u16 = 0x41;
    const C: u16 = 0x43;
    const H: u16 = 0x48;
    const J: u16 = 0x4A;
    const K: u16 = 0x4B;
    const Q: u16 = 0x51;
    const V: u16 = 0x56;
    const ONE: u16 = 0x31;

    fn base_cfg() -> Config {
        let mut c = Config::default();
        c.keyboard.hotkeys.clear();
        c.keyboard.presets.clear();
        c.tools.snippets.auto_expand = false;
        c
    }

    fn env_for(fg: &Foreground) -> Env<'_> {
        Env {
            fg,
            char_for: &|vk, _| {
                if (0x41..=0x5A).contains(&vk) {
                    Some((vk as u8 + 32) as char)
                } else if vk == 0xBA {
                    Some(';')
                } else {
                    None
                }
            },
            os_key_down: &|_| true,
        }
    }

    fn strokes(d: &Decision) -> Vec<Stroke> {
        d.effects
            .iter()
            .filter_map(|e| if let Effect::Inject(s) = e { Some(s.clone()) } else { None })
            .flatten()
            .collect()
    }

    fn runs(d: &Decision) -> Vec<Action> {
        d.effects
            .iter()
            .filter_map(|e| if let Effect::Run(a) = e { Some(a.clone()) } else { None })
            .collect()
    }

    #[test]
    fn passthrough() {
        let c = Compiled::compile(&base_cfg(), &[]);
        let mut e = Engine::new();
        let fg = Foreground::default();
        let d = e.on_key(&c, A, true, &env_for(&fg));
        assert!(!d.suppress);
        let d = e.on_key(&c, A, false, &env_for(&fg));
        assert!(!d.suppress);
    }

    #[test]
    fn mac_alt_c_then_v_never_represses_alt() {
        let mut cfg = base_cfg();
        cfg.keyboard.presets.insert(
            "macCommand".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        let c = Compiled::compile(&cfg, &[]);
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        let mut e = Engine::new();
        let fg = Foreground {
            process: "notepad.exe".into(),
            ..Default::default()
        };
        let env = env_for(&fg);
        assert!(!e.on_key(&c, vk::LMENU, true, &env).suppress);
        let d = e.on_key(&c, C, true, &env);
        assert!(d.suppress);
        assert_eq!(
            strokes(&d),
            vec![
                Stroke::down(vk::MASK),
                Stroke::up(vk::MASK),
                Stroke::up(vk::LMENU),
                Stroke::down(vk::LCONTROL),
                Stroke::down(C),
                Stroke::up(C),
                Stroke::up(vk::LCONTROL),
            ]
        );
        assert!(e.on_key(&c, C, false, &env).suppress);
        let d = e.on_key(&c, V, true, &env);
        assert!(d.suppress);
        assert_eq!(
            strokes(&d),
            vec![
                Stroke::down(vk::LCONTROL),
                Stroke::down(V),
                Stroke::up(V),
                Stroke::up(vk::LCONTROL),
            ]
        );
        assert!(e.on_key(&c, V, false, &env).suppress);
        let d = e.on_key(&c, vk::LMENU, false, &env);
        assert!(d.suppress);
        assert!(strokes(&d).is_empty());
    }

    #[test]
    fn terminal_override_and_exclusion() {
        let mut cfg = base_cfg();
        cfg.keyboard.presets.insert(
            "macCommand".into(),
            PresetConfig {
                enabled: true,
                exclude_processes: vec!["mstsc.exe".into()],
                ..Default::default()
            },
        );
        let c = Compiled::compile(&cfg, &[]);
        let mut e = Engine::new();
        let fg = Foreground {
            process: "windowsterminal.exe".into(),
            ..Default::default()
        };
        let env = env_for(&fg);
        e.on_key(&c, vk::LMENU, true, &env);
        let d = e.on_key(&c, C, true, &env);
        assert!(strokes(&d).contains(&Stroke::down(vk::LSHIFT)));

        let mut e = Engine::new();
        let fg = Foreground {
            process: "mstsc.exe".into(),
            ..Default::default()
        };
        let env = env_for(&fg);
        e.on_key(&c, vk::LMENU, true, &env);
        assert!(!e.on_key(&c, C, true, &env).suppress);
    }

    #[test]
    fn desktop_hotkeys_excluded_in_browsers() {
        let cfg = base_cfg();
        let c = Compiled::compile(&cfg, &[]);
        let mut e = Engine::new();
        let fg = Foreground {
            process: "explorer.exe".into(),
            ..Default::default()
        };
        let env = env_for(&fg);
        e.on_key(&c, vk::LCONTROL, true, &env);
        let d = e.on_key(&c, ONE, true, &env);
        assert_eq!(runs(&d), vec![Action::DesktopSwitch { index: 1 }]);
        assert_eq!(strokes(&d), vec![Stroke::up(vk::LCONTROL)]);

        let mut e = Engine::new();
        let fg = Foreground {
            process: "brave.exe".into(),
            ..Default::default()
        };
        let env = env_for(&fg);
        e.on_key(&c, vk::LCONTROL, true, &env);
        assert!(!e.on_key(&c, ONE, true, &env).suppress);
    }

    #[test]
    fn tap_hold_ordering_and_lazy_resolution() {
        let mut cfg = base_cfg();
        cfg.keyboard.remaps.push(Remap {
            from: "CapsLock".into(),
            tap: Some("Escape".into()),
            hold: Some("Ctrl".into()),
            ..Default::default()
        });
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let env = env_for(&fg);
        // tap
        let mut e = Engine::new();
        let d = e.on_key(&c, vk::CAPITAL, true, &env);
        assert!(d.suppress && d.effects.contains(&Effect::SetTimer(200)));
        let d = e.on_key(&c, vk::CAPITAL, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::down(vk::ESCAPE), Stroke::up(vk::ESCAPE)]);
        // hold via other key: MUST suppress A and inject [LCONTROL DOWN, A DOWN] atomically!
        let d = e.on_key(&c, vk::CAPITAL, true, &env);
        assert!(d.suppress);
        let d = e.on_key(&c, A, true, &env);
        assert!(d.suppress, "must suppress raw A so LCONTROL DOWN arrives strictly before A DOWN");
        assert_eq!(strokes(&d), vec![Stroke::down(vk::LCONTROL), Stroke::down(A)]);
        let d = e.on_key(&c, A, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::up(A)]);
        let d = e.on_key(&c, vk::CAPITAL, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::up(vk::LCONTROL)]);
        // hold via timer
        e.on_key(&c, vk::CAPITAL, true, &env);
        let eff = e.on_timer(&c, &env);
        assert!(eff.contains(&Effect::Inject(vec![Stroke::down(vk::LCONTROL)])));
    }

    #[test]
    fn ime_tap_alt_with_hotkeys_and_alt_tab() {
        let mut cfg = base_cfg();
        cfg.keyboard.presets.insert(
            "macIme".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        cfg.keyboard.presets.insert(
            "macCommand".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let env = env_for(&fg);
        let mut e = Engine::new();

        // 1. Quick tap LAlt -> IMEOff, never touches OS LMENU
        e.on_key(&c, vk::LMENU, true, &env);
        let d = e.on_key(&c, vk::LMENU, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::down(vk::IME_OFF), Stroke::up(vk::IME_OFF)]);

        // 2. Fast LAlt + Space -> opens launcher, ZERO LMENU ever sent to OS!
        e.on_key(&c, vk::LMENU, true, &env);
        let d = e.on_key(&c, vk::SPACE, true, &env);
        assert!(d.suppress);
        assert!(strokes(&d).is_empty(), "OS should never see LMENU for Alt+Space");
        assert_eq!(runs(&d), vec![Action::ToolOpen { tool: "apps".into() }]);
        // Holding Space (auto-repeat) must NOT re-trigger launcher!
        let d_rep = e.on_key(&c, vk::SPACE, true, &env);
        assert!(d_rep.suppress && runs(&d_rep).is_empty());
        e.on_key(&c, vk::SPACE, false, &env);
        let d_up = e.on_key(&c, vk::LMENU, false, &env);
        assert!(d_up.suppress && strokes(&d_up).is_empty());

        // 3. Fast LAlt + C -> Ctrl+C directly, ZERO LMENU ever sent to OS!
        e.on_key(&c, vk::LMENU, true, &env);
        let d = e.on_key(&c, C, true, &env);
        assert_eq!(
            strokes(&d),
            vec![
                Stroke::down(vk::LCONTROL),
                Stroke::down(C),
                Stroke::up(C),
                Stroke::up(vk::LCONTROL),
            ]
        );
        e.on_key(&c, C, false, &env);
        let d = e.on_key(&c, vk::LMENU, false, &env);
        assert!(strokes(&d).is_empty());

        // 4. Fast LAlt + Tab -> atomically injects [LMENU DOWN, TAB DOWN], release is clean LMENU UP (no MASK!)
        e.on_key(&c, vk::LMENU, true, &env);
        let d = e.on_key(&c, vk::TAB, true, &env);
        assert!(d.suppress);
        assert_eq!(strokes(&d), vec![Stroke::down(vk::LMENU), Stroke::down(vk::TAB)]);
        let d = e.on_key(&c, vk::TAB, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::up(vk::TAB)]);
        let d = e.on_key(&c, vk::LMENU, false, &env);
        assert_eq!(strokes(&d), vec![Stroke::up(vk::LMENU)]);
    }

    #[test]
    fn self_heals_dropped_modifier_or_hotkey_keyup() {
        let cfg = base_cfg();
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let mut e = Engine::new();

        // Alt+Space triggers launcher; Alt released, Space key-up dropped!
        let down_env = env_for(&fg);
        e.on_key(&c, vk::LMENU, true, &down_env);
        let d = e.on_key(&c, vk::SPACE, true, &down_env);
        assert_eq!(runs(&d), vec![Action::ToolOpen { tool: "apps".into() }]);
        e.on_key(&c, vk::LMENU, false, &down_env);
        // Pressing plain Space now MUST pass through as normal Space, NOT open launcher!
        let d = e.on_key(&c, vk::SPACE, true, &down_env);
        assert!(!d.suppress, "stale Space hotkey entry must self-heal");
        assert!(runs(&d).is_empty());

        // Ctrl stuck in os_mods when OS reports Ctrl is NOT down (e.g. Lock/UAC)
        let mut e2 = Engine::new();
        e2.on_key(&c, vk::LCONTROL, true, &down_env);
        let healed_env = Env {
            fg: &fg,
            char_for: &|_, _| None,
            os_key_down: &|_| false,
        };
        let d = e2.on_key(&c, ONE, true, &healed_env);
        assert!(!d.suppress, "stale LCONTROL in os_mods must be purged via os_key_down");
        assert!(runs(&d).is_empty());
    }

    #[test]
    fn destructive_send_does_not_repeat_but_emacs_h_does() {
        let mut cfg = base_cfg();
        cfg.keyboard.presets.insert(
            "macCommand".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        cfg.keyboard.presets.insert(
            "macEmacs".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let env = env_for(&fg);
        let mut e = Engine::new();

        // Alt+Q -> Alt+F4 must NOT repeat when held
        e.on_key(&c, vk::LMENU, true, &env);
        let d1 = e.on_key(&c, Q, true, &env);
        let d2 = e.on_key(&c, Q, true, &env);
        assert!(!strokes(&d1).is_empty());
        assert!(strokes(&d2).is_empty(), "Alt+Q (Alt+F4) must not auto-repeat");
        e.on_key(&c, Q, false, &env);
        e.on_key(&c, vk::LMENU, false, &env);

        // Ctrl+H -> Backspace MUST repeat when held
        e.on_key(&c, vk::LCONTROL, true, &env);
        let d1 = e.on_key(&c, H, true, &env);
        let d2 = e.on_key(&c, H, true, &env);
        assert!(strokes(&d1).contains(&Stroke::down(vk::BACK)));
        assert!(strokes(&d2).contains(&Stroke::down(vk::BACK)));
        assert!(e.on_key(&c, H, false, &env).suppress);
    }

    #[test]
    fn chords() {
        let mut cfg = base_cfg();
        cfg.keyboard.chords.push(crate::config::Chord {
            keys: vec!["J".into(), "K".into()],
            send: Some("Escape".into()),
            ..Default::default()
        });
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let env = env_for(&fg);
        let mut e = Engine::new();
        assert!(e.on_key(&c, J, true, &env).suppress);
        let d = e.on_key(&c, K, true, &env);
        assert!(strokes(&d).contains(&Stroke::down(vk::ESCAPE)));
        assert!(e.on_key(&c, J, false, &env).suppress);
        assert!(e.on_key(&c, K, false, &env).suppress);
        // J alone -> replayed after timeout
        e.on_key(&c, J, true, &env);
        let eff = e.on_timer(&c, &env);
        assert!(eff.contains(&Effect::Inject(vec![Stroke::down(J)])));
        assert!(e.on_key(&c, J, false, &env).suppress);
    }

    #[test]
    fn snippet_keyword() {
        let mut cfg = base_cfg();
        cfg.tools.snippets.auto_expand = true;
        let sn = vec![Snippet {
            id: Some("sig".into()),
            name: "Sig".into(),
            keyword: Some(";s".into()),
            text: "x".into(),
            ..Default::default()
        }];
        let c = Compiled::compile(&cfg, &sn);
        let fg = Foreground::default();
        let env = env_for(&fg);
        let mut e = Engine::new();
        e.on_key(&c, 0xBA, true, &env);
        let d = e.on_key(&c, 0x53, true, &env);
        assert!(!d.suppress);
        assert_eq!(
            runs(&d),
            vec![Action::Internal(InternalAction::SnippetAutoExpand {
                id: "sig".into(),
                erase: 2
            })]
        );
    }

    #[test]
    fn emergency_stop_pauses_even_with_taphold_alt() {
        let mut cfg = base_cfg();
        cfg.keyboard.presets.insert(
            "macIme".into(),
            PresetConfig {
                enabled: true,
                ..Default::default()
            },
        );
        cfg.keyboard.hotkeys.push(Hotkey {
            keys: "A".into(),
            send: Some("B".into()),
            ..Default::default()
        });
        let c = Compiled::compile(&cfg, &[]);
        let fg = Foreground::default();
        let env = env_for(&fg);
        let mut e = Engine::new();
        assert!(e.on_key(&c, A, true, &env).suppress);
        e.on_key(&c, A, false, &env);
        // Press Ctrl, Shift, then LAlt (still TapHoldPending!), then Escape!
        for k in [vk::LCONTROL, vk::LSHIFT, vk::LMENU] {
            e.on_key(&c, k, true, &env);
        }
        let d = e.on_key(&c, vk::ESCAPE, true, &env);
        assert!(runs(&d).contains(&Action::Internal(InternalAction::HooksPaused(true))));
        assert!(e.paused());
        for k in [vk::ESCAPE, vk::LCONTROL, vk::LMENU, vk::LSHIFT] {
            e.on_key(&c, k, false, &env);
        }
        assert!(!e.on_key(&c, A, true, &env).suppress);
    }

    #[test]
    fn default_config_compiles_cleanly() {
        let c = Compiled::compile(&Config::default(), &[]);
        assert!(c.warnings.is_empty(), "{:#?}", c.warnings);
    }
}
