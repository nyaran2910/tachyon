//! Key names <-> Windows virtual-key codes, and the `Ctrl+Alt+Left` combo syntax.
//!
//! Names follow US-layout semantics of the Windows VK codes. JIS-only keys get
//! their own names (`Yen`, `Ro`, `Henkan`, `Muhenkan`, `Kana`, `ZenkakuHankaku`, `Eisu`).
//! Matching is case-insensitive and a few aliases are accepted (`Esc`, `Del`, `PgUp`, `Return`...).

use std::fmt;

/// Modifier bit flags (generic, side-agnostic).
pub mod m {
    pub const CTRL: u8 = 1;
    pub const ALT: u8 = 2;
    pub const SHIFT: u8 = 4;
    pub const WIN: u8 = 8;
    /// Virtual modifier produced by a `Hyper` remap. Never sent to the OS.
    pub const HYPER: u8 = 16;
}

pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const CAPITAL: u16 = 0x14;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const DELETE: u16 = 0x2E;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCONTROL: u16 = 0xA2;
    pub const RCONTROL: u16 = 0xA3;
    pub const LMENU: u16 = 0xA4;
    pub const RMENU: u16 = 0xA5;
    pub const IME_ON: u16 = 0x16;
    pub const IME_OFF: u16 = 0x1A;
    /// Unassigned VK used to "mask" lone Alt/Win releases (prevents menu bar / Start menu).
    pub const MASK: u16 = 0xE8;
}

pub struct KeyInfo {
    pub name: &'static str,
    pub vk: u16,
    /// Needs KEYEVENTF_EXTENDEDKEY when injected.
    pub ext: bool,
}

macro_rules! k {
    ($n:expr, $v:expr) => {
        KeyInfo {
            name: $n,
            vk: $v,
            ext: false,
        }
    };
    ($n:expr, $v:expr, ext) => {
        KeyInfo {
            name: $n,
            vk: $v,
            ext: true,
        }
    };
}

/// Canonical key table. The first entry for a VK is its canonical name.
pub static KEYS: &[KeyInfo] = &[
    k!("Backspace", 0x08),
    k!("Tab", 0x09),
    k!("Enter", 0x0D),
    k!("Pause", 0x13),
    k!("CapsLock", 0x14),
    k!("Kana", 0x15),
    k!("IMEOn", 0x16),
    k!("Kanji", 0x19),
    k!("IMEOff", 0x1A),
    k!("Escape", 0x1B),
    k!("Henkan", 0x1C),
    k!("Muhenkan", 0x1D),
    k!("Space", 0x20),
    k!("PageUp", 0x21, ext),
    k!("PageDown", 0x22, ext),
    k!("End", 0x23, ext),
    k!("Home", 0x24, ext),
    k!("Left", 0x25, ext),
    k!("Up", 0x26, ext),
    k!("Right", 0x27, ext),
    k!("Down", 0x28, ext),
    k!("PrintScreen", 0x2C, ext),
    k!("Insert", 0x2D, ext),
    k!("Delete", 0x2E, ext),
    k!("0", 0x30),
    k!("1", 0x31),
    k!("2", 0x32),
    k!("3", 0x33),
    k!("4", 0x34),
    k!("5", 0x35),
    k!("6", 0x36),
    k!("7", 0x37),
    k!("8", 0x38),
    k!("9", 0x39),
    k!("A", 0x41),
    k!("B", 0x42),
    k!("C", 0x43),
    k!("D", 0x44),
    k!("E", 0x45),
    k!("F", 0x46),
    k!("G", 0x47),
    k!("H", 0x48),
    k!("I", 0x49),
    k!("J", 0x4A),
    k!("K", 0x4B),
    k!("L", 0x4C),
    k!("M", 0x4D),
    k!("N", 0x4E),
    k!("O", 0x4F),
    k!("P", 0x50),
    k!("Q", 0x51),
    k!("R", 0x52),
    k!("S", 0x53),
    k!("T", 0x54),
    k!("U", 0x55),
    k!("V", 0x56),
    k!("W", 0x57),
    k!("X", 0x58),
    k!("Y", 0x59),
    k!("Z", 0x5A),
    k!("LWin", 0x5B, ext),
    k!("RWin", 0x5C, ext),
    k!("Apps", 0x5D, ext),
    k!("Sleep", 0x5F),
    k!("Num0", 0x60),
    k!("Num1", 0x61),
    k!("Num2", 0x62),
    k!("Num3", 0x63),
    k!("Num4", 0x64),
    k!("Num5", 0x65),
    k!("Num6", 0x66),
    k!("Num7", 0x67),
    k!("Num8", 0x68),
    k!("Num9", 0x69),
    k!("NumMultiply", 0x6A),
    k!("NumAdd", 0x6B),
    k!("NumSeparator", 0x6C),
    k!("NumSubtract", 0x6D),
    k!("NumDecimal", 0x6E),
    k!("NumDivide", 0x6F, ext),
    k!("F1", 0x70),
    k!("F2", 0x71),
    k!("F3", 0x72),
    k!("F4", 0x73),
    k!("F5", 0x74),
    k!("F6", 0x75),
    k!("F7", 0x76),
    k!("F8", 0x77),
    k!("F9", 0x78),
    k!("F10", 0x79),
    k!("F11", 0x7A),
    k!("F12", 0x7B),
    k!("F13", 0x7C),
    k!("F14", 0x7D),
    k!("F15", 0x7E),
    k!("F16", 0x7F),
    k!("F17", 0x80),
    k!("F18", 0x81),
    k!("F19", 0x82),
    k!("F20", 0x83),
    k!("F21", 0x84),
    k!("F22", 0x85),
    k!("F23", 0x86),
    k!("F24", 0x87),
    k!("NumLock", 0x90, ext),
    k!("ScrollLock", 0x91),
    k!("LShift", 0xA0),
    k!("RShift", 0xA1),
    k!("LCtrl", 0xA2),
    k!("RCtrl", 0xA3, ext),
    k!("LAlt", 0xA4),
    k!("RAlt", 0xA5, ext),
    k!("BrowserBack", 0xA6, ext),
    k!("BrowserForward", 0xA7, ext),
    k!("BrowserRefresh", 0xA8, ext),
    k!("BrowserStop", 0xA9, ext),
    k!("BrowserSearch", 0xAA, ext),
    k!("BrowserFavorites", 0xAB, ext),
    k!("BrowserHome", 0xAC, ext),
    k!("VolumeMute", 0xAD, ext),
    k!("VolumeDown", 0xAE, ext),
    k!("VolumeUp", 0xAF, ext),
    k!("MediaNext", 0xB0, ext),
    k!("MediaPrev", 0xB1, ext),
    k!("MediaStop", 0xB2, ext),
    k!("MediaPlayPause", 0xB3, ext),
    k!("LaunchMail", 0xB4, ext),
    k!("LaunchMedia", 0xB5, ext),
    k!("LaunchApp1", 0xB6, ext),
    k!("LaunchApp2", 0xB7, ext),
    k!("Semicolon", 0xBA),
    k!("Equal", 0xBB),
    k!("Comma", 0xBC),
    k!("Minus", 0xBD),
    k!("Period", 0xBE),
    k!("Slash", 0xBF),
    k!("Backquote", 0xC0),
    k!("LBracket", 0xDB),
    k!("Backslash", 0xDC),
    k!("RBracket", 0xDD),
    k!("Quote", 0xDE),
    k!("Oem8", 0xDF),
    k!("Ro", 0xE2),
    k!("Mask", 0xE8),
    k!("Eisu", 0xF0),
    k!("Hiragana", 0xF2),
    k!("ZenkakuHankaku", 0xF3),
    k!("ZenkakuHankaku2", 0xF4),
    // generic modifiers (used by combos / remap targets)
    k!("Shift", 0x10),
    k!("Ctrl", 0x11),
    k!("Alt", 0x12),
];

/// Accepted aliases -> canonical name.
static ALIASES: &[(&str, &str)] = &[
    ("esc", "Escape"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("bs", "Backspace"),
    ("caps", "CapsLock"),
    ("prtsc", "PrintScreen"),
    ("menu", "Apps"),
    ("control", "Ctrl"),
    ("lcontrol", "LCtrl"),
    ("rcontrol", "RCtrl"),
    ("option", "Alt"),
    ("cmd", "Alt"),
    ("command", "Alt"),
    ("win", "LWin"),
    ("super", "LWin"),
    ("meta", "LWin"),
    ("lmenu", "LAlt"),
    ("rmenu", "RAlt"),
    ("altgr", "RAlt"),
    ("convert", "Henkan"),
    ("nonconvert", "Muhenkan"),
    ("yen", "Backslash"),
    ("at", "Backquote"),
    ("caret", "Quote"),
    ("colon", "Semicolon"),
    ("plus", "Equal"),
    ("intlbackslash", "Ro"),
    ("hankaku", "ZenkakuHankaku"),
    ("zenkaku", "ZenkakuHankaku"),
    (";", "Semicolon"),
    ("=", "Equal"),
    (",", "Comma"),
    ("-", "Minus"),
    (".", "Period"),
    ("/", "Slash"),
    ("`", "Backquote"),
    ("[", "LBracket"),
    ("\\", "Backslash"),
    ("]", "RBracket"),
    ("'", "Quote"),
];

pub fn info_by_vk(vk: u16) -> Option<&'static KeyInfo> {
    KEYS.iter().find(|k| k.vk == vk)
}

pub fn vk_from_name(name: &str) -> Option<u16> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    if let Some(k) = KEYS.iter().find(|k| k.name.eq_ignore_ascii_case(n)) {
        return Some(k.vk);
    }
    if let Some((_, canon)) = ALIASES.iter().find(|(a, _)| a.eq_ignore_ascii_case(n)) {
        return KEYS.iter().find(|k| k.name == *canon).map(|k| k.vk);
    }
    // "VK_1D" / "0x1D" raw codes
    let hex = n
        .strip_prefix("VK_")
        .or_else(|| n.strip_prefix("vk_"))
        .or_else(|| n.strip_prefix("0x"));
    if let Some(h) = hex {
        return u16::from_str_radix(h, 16).ok();
    }
    None
}

pub fn name_of(vk: u16) -> String {
    match info_by_vk(vk) {
        Some(k) => k.name.to_string(),
        None => format!("VK_{vk:02X}"),
    }
}

pub fn is_extended(vk: u16) -> bool {
    info_by_vk(vk).map(|k| k.ext).unwrap_or(false)
}

/// Returns the generic modifier bit for a modifier VK.
pub fn modifier_bit(vk: u16) -> Option<u8> {
    match vk {
        vk::SHIFT | vk::LSHIFT | vk::RSHIFT => Some(m::SHIFT),
        vk::CONTROL | vk::LCONTROL | vk::RCONTROL => Some(m::CTRL),
        vk::MENU | vk::LMENU | vk::RMENU => Some(m::ALT),
        vk::LWIN | vk::RWIN => Some(m::WIN),
        _ => None,
    }
}

pub fn is_modifier(vk: u16) -> bool {
    modifier_bit(vk).is_some()
}

/// The left-hand VK used when injecting a generic modifier.
pub fn modifier_vk(bit: u8) -> u16 {
    match bit {
        m::CTRL => vk::LCONTROL,
        m::ALT => vk::LMENU,
        m::SHIFT => vk::LSHIFT,
        m::WIN => vk::LWIN,
        _ => 0,
    }
}

/// Normalize generic modifier VKs (`SHIFT`/`CONTROL`/`MENU`) to side-specific left VKs
/// so `os_mods` and `SendInput` never mix generic and side-specific codes.
pub fn canonical_modifier_vk(v: u16) -> u16 {
    match v {
        vk::SHIFT => vk::LSHIFT,
        vk::CONTROL => vk::LCONTROL,
        vk::MENU => vk::LMENU,
        other => other,
    }
}

/// Whether a synthetic key combo is safe to fire repeatedly on key auto-repeat.
/// Navigation and deletion keys repeat naturally; destructive or one-shot shortcuts
/// (`Alt+F4`, `Ctrl+W`, `Ctrl+Q`, `Ctrl+T`, `Ctrl+N`, etc.) must not repeat.
pub fn is_repeatable_combo(c: Combo) -> bool {
    let nav_or_edit = matches!(
        c.key,
        vk::BACK
            | vk::DELETE
            | vk::LEFT
            | vk::RIGHT
            | vk::UP
            | vk::DOWN
            | vk::HOME
            | vk::END
            | vk::PRIOR
            | vk::NEXT
            | vk::SPACE
            | vk::TAB
            | vk::RETURN
    );
    if nav_or_edit {
        // Alt+Tab / Alt+Enter / Win+Tab should not spam; Ctrl/Shift navigation repeats cleanly.
        return c.mods & (m::ALT | m::WIN) == 0;
    }
    // Undo (Ctrl+Z) and Redo (Ctrl+Y / Ctrl+Shift+Z) are commonly held to step back/forward.
    if (c.key == 0x5A || c.key == 0x59) && (c.mods == m::CTRL || c.mods == (m::CTRL | m::SHIFT)) {
        return true;
    }
    // Plain un-modified character keys (if any) can repeat.
    c.mods == 0
}

/// A key plus modifiers, e.g. `Ctrl+Shift+T`. `key == 0` means "modifiers only".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Combo {
    pub mods: u8,
    pub key: u16,
}

impl Combo {
    pub fn parse(s: &str) -> Result<Combo, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty key combo".into());
        }
        // Allow "Ctrl++" style for the plus key? We use "Equal"/"Plus" instead; split on '+'
        let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
        if parts.iter().any(|p| p.is_empty()) {
            return Err(format!("invalid key combo `{s}` (use `Equal` for the = / + key)"));
        }
        let mut mods = 0u8;
        let mut key = 0u16;
        for (i, p) in parts.iter().enumerate() {
            let last = i == parts.len() - 1;
            let lower = p.to_ascii_lowercase();
            let bit = match lower.as_str() {
                "ctrl" | "control" | "lctrl" | "rctrl" | "^" => Some(m::CTRL),
                "alt" | "lalt" | "ralt" | "option" | "opt" | "cmd" | "command" | "!" => Some(m::ALT),
                "shift" | "lshift" | "rshift" => Some(m::SHIFT),
                "win" | "lwin" | "rwin" | "super" | "meta" | "#" => Some(m::WIN),
                "hyper" => Some(m::HYPER),
                _ => None,
            };
            match bit {
                Some(b) if !last => mods |= b,
                Some(b) => {
                    // a lone modifier as the final key ("Ctrl" or "Shift+Alt"): keep it as a key
                    if parts.len() == 1 {
                        if b == m::HYPER {
                            mods |= b;
                        } else {
                            key = vk_from_name(p).ok_or_else(|| format!("unknown key `{p}`"))?;
                        }
                    } else {
                        mods |= b;
                    }
                }
                None => {
                    if !last {
                        return Err(format!("`{p}` is not a modifier (in `{s}`)"));
                    }
                    key = vk_from_name(p).ok_or_else(|| format!("unknown key `{p}` in `{s}`"))?;
                }
            }
        }
        Ok(Combo { mods, key })
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = vec![];
        if self.mods & m::HYPER != 0 {
            parts.push("Hyper".to_string());
        }
        if self.mods & m::CTRL != 0 {
            parts.push("Ctrl".into());
        }
        if self.mods & m::ALT != 0 {
            parts.push("Alt".into());
        }
        if self.mods & m::SHIFT != 0 {
            parts.push("Shift".into());
        }
        if self.mods & m::WIN != 0 {
            parts.push("Win".into());
        }
        if self.key != 0 {
            parts.push(name_of(self.key));
        }
        write!(f, "{}", parts.join("+"))
    }
}

/// Parse a comma separated sequence: `"Shift+End, Ctrl+X"`.
pub fn parse_sequence(s: &str) -> Result<Vec<Combo>, String> {
    s.split(',').map(|p| p.trim()).filter(|p| !p.is_empty()).map(Combo::parse).collect()
}

/// A trigger expression that supports BOTH standard modifiers (`Ctrl`, `Alt`, `Shift`,
/// `Win`, `Hyper`) AND arbitrary non-modifier keys held as custom modifiers
/// (e.g. `F13+V`, `Ctrl+F13+V`, `Space+H`, `CapsLock+J`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct KeyTrigger {
    pub mods: u8,
    /// Sorted, deduplicated list of arbitrary non-modifier VKs that must be held.
    pub extra_mods: Vec<u16>,
    /// Final key VK (0 if modifiers-only).
    pub key: u16,
}

impl KeyTrigger {
    pub fn from_combo(c: Combo) -> Self {
        Self {
            mods: c.mods,
            extra_mods: vec![],
            key: c.key,
        }
    }

    pub fn parse(s: &str) -> Result<KeyTrigger, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty key trigger".into());
        }
        let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
        if parts.iter().any(|p| p.is_empty()) {
            return Err(format!("invalid key trigger `{s}` (use `Equal` for the = / + key)"));
        }
        let mut mods = 0u8;
        let mut extra_mods: Vec<u16> = vec![];
        let mut key = 0u16;
        for (i, p) in parts.iter().enumerate() {
            let last = i == parts.len() - 1;
            let lower = p.to_ascii_lowercase();
            let bit = match lower.as_str() {
                "ctrl" | "control" | "lctrl" | "rctrl" | "^" => Some(m::CTRL),
                "alt" | "lalt" | "ralt" | "option" | "opt" | "cmd" | "command" | "!" => Some(m::ALT),
                "shift" | "lshift" | "rshift" => Some(m::SHIFT),
                "win" | "lwin" | "rwin" | "super" | "meta" | "#" => Some(m::WIN),
                "hyper" => Some(m::HYPER),
                _ => None,
            };
            match bit {
                Some(b) if !last => mods |= b,
                Some(b) => {
                    if parts.len() == 1 {
                        if b == m::HYPER {
                            mods |= b;
                        } else {
                            key = vk_from_name(p).ok_or_else(|| format!("unknown key `{p}`"))?;
                        }
                    } else {
                        mods |= b;
                    }
                }
                None => {
                    let v = vk_from_name(p).ok_or_else(|| format!("unknown key `{p}` in `{s}`"))?;
                    if !last {
                        if !extra_mods.contains(&v) {
                            extra_mods.push(v);
                        }
                    } else {
                        key = v;
                    }
                }
            }
        }
        extra_mods.sort_unstable();
        Ok(KeyTrigger { mods, extra_mods, key })
    }

    pub fn is_single_key(&self) -> bool {
        self.mods == 0 && self.extra_mods.is_empty() && self.key != 0
    }
}

impl fmt::Display for KeyTrigger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = vec![];
        if self.mods & m::HYPER != 0 {
            parts.push("Hyper".to_string());
        }
        if self.mods & m::CTRL != 0 {
            parts.push("Ctrl".into());
        }
        if self.mods & m::ALT != 0 {
            parts.push("Alt".into());
        }
        if self.mods & m::SHIFT != 0 {
            parts.push("Shift".into());
        }
        if self.mods & m::WIN != 0 {
            parts.push("Win".into());
        }
        for &v in &self.extra_mods {
            parts.push(name_of(v));
        }
        if self.key != 0 {
            parts.push(name_of(self.key));
        }
        write!(f, "{}", parts.join("+"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_combos() {
        let c = Combo::parse("Ctrl+Alt+Left").unwrap();
        assert_eq!(c.mods, m::CTRL | m::ALT);
        assert_eq!(c.key, vk::LEFT);
        assert_eq!(Combo::parse("alt+c").unwrap(), Combo { mods: m::ALT, key: 0x43 });
        assert_eq!(Combo::parse("Hyper+H").unwrap().mods, m::HYPER);
        assert_eq!(Combo::parse("Esc").unwrap().key, vk::ESCAPE);
        assert_eq!(Combo::parse("Ctrl").unwrap().key, vk::CONTROL);
        assert!(Combo::parse("Foo+A").is_err());
        assert_eq!(Combo::parse("Alt+Shift+Z").unwrap().to_string(), "Alt+Shift+Z");
        assert_eq!(parse_sequence("Shift+End, Ctrl+X").unwrap().len(), 2);

        let t = KeyTrigger::parse("F13+V").unwrap();
        assert_eq!(t.mods, 0);
        assert_eq!(t.extra_mods, vec![0x7C]);
        assert_eq!(t.key, 0x56);
        assert_eq!(t.to_string(), "F13+V");

        let t2 = KeyTrigger::parse("Ctrl+F13+V").unwrap();
        assert_eq!(t2.mods, m::CTRL);
        assert_eq!(t2.extra_mods, vec![0x7C]);
        assert_eq!(t2.key, 0x56);
        assert_eq!(t2.to_string(), "Ctrl+F13+V");
    }
}
