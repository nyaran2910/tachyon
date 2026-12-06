//! Built-in keyboard presets. They are referenced from `keyboard.presets` by id
//! (enable / excludeProcesses / disabled binding ids) so config.json stays short,
//! while the settings UI can still show every binding.
//!
//! macOS preset (for a Windows keyboard: Ctrl | Win | Alt | Space):
//!   - `macCommand`: Alt acts as ⌘ (Alt+C copy, Alt+A select all, Alt+Q quit, Alt+1 tab 1...)
//!   - `macEmacs`:   Ctrl gives Cocoa/Emacs text editing (Ctrl+A/E/F/B/N/P/H/D/K/Y/O)
//!   - `macOption`:  Win acts as ⌥ for word movement (Win+Left = word left, Win+Backspace = delete word)
//!   - `macIme`:     tap left Alt = 英数 (IME off), tap right Alt = かな (IME on); JIS 無変換/変換 likewise

use crate::action::Action;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PresetKind {
    Hotkey {
        keys: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        send: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<Action>,
    },
    Remap {
        from: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tap: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hold: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetBinding {
    pub id: String,
    #[serde(flatten)]
    pub kind: PresetKind,
    /// If non-empty, the binding only applies in these processes (app-specific override).
    pub only_processes: Vec<String>,
    pub description: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetDef {
    pub id: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub bindings: Vec<PresetBinding>,
}

pub const TERMINALS: &[&str] = &[
    "WindowsTerminal.exe",
    "OpenConsole.exe",
    "conhost.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "mintty.exe",
    "ghostty.exe",
    "Tabby.exe",
    "Hyper.exe",
];

pub const OFFICE: &[&str] = &["WINWORD.EXE", "EXCEL.EXE", "POWERPNT.EXE", "OUTLOOK.EXE", "ONENOTE.EXE"];

pub const BROWSERS: &[&str] = &[
    "brave.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "vivaldi.exe",
    "opera.exe",
    "arc.exe",
    "zen.exe",
    "floorp.exe",
    "librewolf.exe",
    "waterfox.exe",
    "thorium.exe",
    "chromium.exe",
];

fn hk(id: &str, keys: &str, send: &str, desc: &str) -> PresetBinding {
    PresetBinding {
        id: id.into(),
        kind: PresetKind::Hotkey {
            keys: keys.into(),
            send: Some(send.into()),
            action: None,
        },
        only_processes: vec![],
        description: desc.into(),
    }
}

fn hk_only(id: &str, keys: &str, send: &str, only: &[&str], desc: &str) -> PresetBinding {
    PresetBinding {
        id: id.into(),
        kind: PresetKind::Hotkey {
            keys: keys.into(),
            send: Some(send.into()),
            action: None,
        },
        only_processes: only.iter().map(|s| s.to_string()).collect(),
        description: desc.into(),
    }
}

fn act(id: &str, keys: &str, action: Action, desc: &str) -> PresetBinding {
    PresetBinding {
        id: id.into(),
        kind: PresetKind::Hotkey {
            keys: keys.into(),
            send: None,
            action: Some(action),
        },
        only_processes: vec![],
        description: desc.into(),
    }
}

fn remap(id: &str, from: &str, tap: &str, hold: Option<&str>, desc: &str) -> PresetBinding {
    PresetBinding {
        id: id.into(),
        kind: PresetKind::Remap {
            from: from.into(),
            to: if hold.is_none() { Some(tap.into()) } else { None },
            tap: hold.map(|_| tap.to_string()),
            hold: hold.map(|h| h.to_string()),
        },
        only_processes: vec![],
        description: desc.into(),
    }
}

fn mac_command() -> Vec<PresetBinding> {
    let mut v = vec![
        // terminals: copy/paste without sending SIGINT
        hk_only("cmd-c-terminal", "Alt+C", "Ctrl+Shift+C", TERMINALS, "Copy (terminal)"),
        hk_only("cmd-v-terminal", "Alt+V", "Ctrl+Shift+V", TERMINALS, "Paste (terminal)"),
        hk_only("cmd-t-terminal", "Alt+T", "Ctrl+Shift+T", TERMINALS, "New tab (terminal)"),
        hk_only("cmd-w-terminal", "Alt+W", "Ctrl+Shift+W", TERMINALS, "Close tab (terminal)"),
        hk_only("cmd-f-terminal", "Alt+F", "Ctrl+Shift+F", TERMINALS, "Find (terminal)"),
        hk_only("cmd-n-terminal", "Alt+N", "Ctrl+Shift+N", TERMINALS, "New window (terminal)"),
        hk_only("cmd-shift-z-office", "Alt+Shift+Z", "Ctrl+Y", OFFICE, "Redo (Office)"),
        // specials
        hk("cmd-q", "Alt+Q", "Alt+F4", "Quit app"),
        act("cmd-h", "Alt+H", Action::WindowMinimize, "Hide window"),
        act("cmd-m", "Alt+M", Action::WindowMinimize, "Minimize window"),
        hk("cmd-g", "Alt+G", "F3", "Find next"),
        hk("cmd-shift-g", "Alt+Shift+G", "Shift+F3", "Find previous"),
        hk_only("cmd-y-browser", "Alt+Y", "Ctrl+H", BROWSERS, "History (browser)"),
        hk("cmd-y", "Alt+Y", "Ctrl+Y", "Redo"),
        hk("cmd-shift-z", "Alt+Shift+Z", "Ctrl+Shift+Z", "Redo"),
        hk("cmd-period", "Alt+Period", "Escape", "Cancel"),
        hk("cmd-comma", "Alt+Comma", "Ctrl+Comma", "Preferences"),
        hk("cmd-slash", "Alt+Slash", "Ctrl+Slash", "Toggle comment"),
        hk("cmd-enter", "Alt+Enter", "Ctrl+Enter", "Submit / send"),
        hk("cmd-equal", "Alt+Equal", "Ctrl+Equal", "Zoom in"),
        hk("cmd-shift-equal", "Alt+Shift+Equal", "Ctrl+Shift+Equal", "Zoom in"),
        hk("cmd-minus", "Alt+Minus", "Ctrl+Minus", "Zoom out"),
        hk_only("cmd-lbracket-browser", "Alt+LBracket", "Alt+Left", BROWSERS, "Back (browser)"),
        hk_only("cmd-rbracket-browser", "Alt+RBracket", "Alt+Right", BROWSERS, "Forward (browser)"),
        hk("cmd-lbracket", "Alt+LBracket", "Ctrl+LBracket", "Outdent / bracket"),
        hk("cmd-rbracket", "Alt+RBracket", "Ctrl+RBracket", "Indent / bracket"),
        hk("cmd-shift-lbracket", "Alt+Shift+LBracket", "Ctrl+Shift+Tab", "Previous tab"),
        hk("cmd-shift-rbracket", "Alt+Shift+RBracket", "Ctrl+Tab", "Next tab"),
        hk("cmd-left", "Alt+Left", "Home", "Line start"),
        hk("cmd-right", "Alt+Right", "End", "Line end"),
        hk("cmd-up", "Alt+Up", "Ctrl+Home", "Document start"),
        hk("cmd-down", "Alt+Down", "Ctrl+End", "Document end"),
        hk("cmd-shift-left", "Alt+Shift+Left", "Shift+Home", "Select to line start"),
        hk("cmd-shift-right", "Alt+Shift+Right", "Shift+End", "Select to line end"),
        hk("cmd-shift-up", "Alt+Shift+Up", "Ctrl+Shift+Home", "Select to document start"),
        hk("cmd-shift-down", "Alt+Shift+Down", "Ctrl+Shift+End", "Select to document end"),
        hk("cmd-backspace", "Alt+Backspace", "Shift+Home, Backspace", "Delete to line start"),
        hk("cmd-delete", "Alt+Delete", "Shift+End, Delete", "Delete to line end"),
        hk("cmd-shift-3", "Alt+Shift+3", "PrintScreen", "Screenshot (full)"),
        hk("cmd-shift-4", "Alt+Shift+4", "Win+Shift+S", "Screenshot (selection)"),
        hk("cmd-shift-5", "Alt+Shift+5", "Win+Shift+R", "Screen recording"),
        act("ctrl-cmd-q", "Ctrl+Alt+Q", Action::SystemLock, "Lock screen"),
    ];
    let special: &[&str] = &["Q", "H", "M", "G", "Y"];
    for c in 'A'..='Z' {
        let k = c.to_string();
        if !special.contains(&k.as_str()) {
            v.push(hk(
                &format!("cmd-{}", k.to_lowercase()),
                &format!("Alt+{k}"),
                &format!("Ctrl+{k}"),
                &format!("⌘{k}"),
            ));
        }
        if !["G", "Z"].contains(&k.as_str()) {
            v.push(hk(
                &format!("cmd-shift-{}", k.to_lowercase()),
                &format!("Alt+Shift+{k}"),
                &format!("Ctrl+Shift+{k}"),
                &format!("⇧⌘{k}"),
            ));
        }
    }
    for d in 0..=9 {
        v.push(hk(
            &format!("cmd-{d}"),
            &format!("Alt+{d}"),
            &format!("Ctrl+{d}"),
            &format!("⌘{d} (tab {d})"),
        ));
    }
    v
}

fn mac_emacs() -> Vec<PresetBinding> {
    vec![
        hk("ctrl-a", "Ctrl+A", "Home", "Line start"),
        hk("ctrl-e", "Ctrl+E", "End", "Line end"),
        hk("ctrl-f", "Ctrl+F", "Right", "Forward char"),
        hk("ctrl-b", "Ctrl+B", "Left", "Backward char"),
        hk("ctrl-n", "Ctrl+N", "Down", "Next line"),
        hk("ctrl-p", "Ctrl+P", "Up", "Previous line"),
        hk("ctrl-h", "Ctrl+H", "Backspace", "Delete backward"),
        hk("ctrl-d", "Ctrl+D", "Delete", "Delete forward"),
        hk("ctrl-k", "Ctrl+K", "Shift+End, Delete", "Kill to line end"),
        hk("ctrl-y", "Ctrl+Y", "Ctrl+V", "Yank"),
        hk("ctrl-o", "Ctrl+O", "Enter, Left", "Open line"),
        hk("ctrl-v", "Ctrl+V", "PageDown", "Page down"),
    ]
}

fn mac_option() -> Vec<PresetBinding> {
    vec![
        hk("opt-left", "Win+Left", "Ctrl+Left", "Word left"),
        hk("opt-right", "Win+Right", "Ctrl+Right", "Word right"),
        hk("opt-up", "Win+Up", "Ctrl+Up", "Paragraph up"),
        hk("opt-down", "Win+Down", "Ctrl+Down", "Paragraph down"),
        hk("opt-shift-left", "Win+Shift+Left", "Ctrl+Shift+Left", "Select word left"),
        hk("opt-shift-right", "Win+Shift+Right", "Ctrl+Shift+Right", "Select word right"),
        hk("opt-backspace", "Win+Backspace", "Ctrl+Backspace", "Delete word backward"),
        hk("opt-delete", "Win+Delete", "Ctrl+Delete", "Delete word forward"),
    ]
}

fn mac_ime() -> Vec<PresetBinding> {
    vec![
        remap("lalt-eisu", "LAlt", "IMEOff", Some("LAlt"), "Tap left Alt: 英数 (IME off)"),
        remap("ralt-kana", "RAlt", "IMEOn", Some("RAlt"), "Tap right Alt: かな (IME on)"),
        remap("muhenkan-eisu", "Muhenkan", "IMEOff", None, "無変換: 英数 (IME off)"),
        remap("henkan-kana", "Henkan", "IMEOn", None, "変換: かな (IME on)"),
    ]
}

pub fn all() -> Vec<PresetDef> {
    vec![
        PresetDef {
            id: "macCommand",
            group: "macOS",
            title: "Command (⌘) shortcuts",
            description: "Alt behaves like the Mac Command key: Alt+C copy, Alt+V paste, Alt+A select all, Alt+Q quit, Alt+1-9 tabs, Alt+Arrows line/document navigation. Terminals get Ctrl+Shift variants.",
            bindings: mac_command(),
        },
        PresetDef {
            id: "macEmacs",
            group: "macOS",
            title: "Control (Emacs) text editing",
            description: "Cocoa text bindings: Ctrl+A/E line start/end, Ctrl+F/B/N/P move, Ctrl+H/D delete, Ctrl+K kill, Ctrl+Y yank.",
            bindings: mac_emacs(),
        },
        PresetDef {
            id: "macOption",
            group: "macOS",
            title: "Option (⌥) word navigation",
            description: "Win behaves like Option for text: Win+Left/Right word jump, Win+Backspace delete word.",
            bindings: mac_option(),
        },
        PresetDef {
            id: "macIme",
            group: "macOS",
            title: "英数 / かな keys",
            description: "Tap left Alt for 英数 (IME off) and right Alt for かな (IME on), like a Mac JIS keyboard. 無変換/変換 do the same on JIS keyboards.",
            bindings: mac_ime(),
        },
    ]
}

pub fn get(id: &str) -> Option<PresetDef> {
    all().into_iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Combo;

    #[test]
    fn all_preset_keys_parse() {
        for p in all() {
            for b in p.bindings {
                if let PresetKind::Hotkey { keys, send, .. } = &b.kind {
                    Combo::parse(keys).unwrap_or_else(|e| panic!("{}: {e}", b.id));
                    if let Some(s) = send {
                        crate::keys::parse_sequence(s).unwrap_or_else(|e| panic!("{}: {e}", b.id));
                    }
                }
            }
        }
    }

    #[test]
    fn ids_unique() {
        for p in all() {
            let mut ids: Vec<_> = p.bindings.iter().map(|b| b.id.clone()).collect();
            let n = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(n, ids.len(), "duplicate id in {}", p.id);
        }
    }
}
