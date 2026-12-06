//! Inserting text into the focused app: pasting, typing, snippet expansion, IME control.

use crate::clipboard::{self, Content};
use crate::popup;
use crate::state::APP;
use crate::win::{self, input};
use std::time::Duration;
use tachyon_core::keys::{Combo, m, vk};
use tachyon_core::snippets::{ExpandCtx, expand};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_IME_CONTROL,
};

const IMC_GETOPENSTATUS: usize = 5;
const IMC_SETOPENSTATUS: usize = 6;

fn ctrl_v() {
    input::send_combo(Combo { mods: m::CTRL, key: 0x56 });
}

/// Put content on the clipboard and paste it into the previous window.
pub fn paste_from_popup(c: Content) {
    popup::hide_and_settle();
    clipboard::set(&c);
    std::thread::sleep(Duration::from_millis(40));
    input::release_modifiers();
    ctrl_v();
}

fn focused() -> HWND {
    unsafe {
        let fg = GetForegroundWindow();
        let tid = GetWindowThreadProcessId(fg, None);
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut gti).is_ok() && !gti.hwndFocus.0.is_null() {
            gti.hwndFocus
        } else {
            fg
        }
    }
}

pub fn ime_open() -> bool {
    unsafe {
        let ime = ImmGetDefaultIMEWnd(focused());
        if ime.0.is_null() {
            return false;
        }
        let mut r = 0usize;
        SendMessageTimeoutW(
            ime,
            WM_IME_CONTROL,
            WPARAM(IMC_GETOPENSTATUS),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            80,
            Some(&mut r),
        );
        r != 0
    }
}

pub fn ime_set(open: bool) {
    // 1. Native Windows 10/11 TSF idempotent VK_IME_ON / VK_IME_OFF (works in WinUI3, UWP,
    //    Start/Search, Chrome, VS Code, Terminal with both MS-IME and Google Japanese Input).
    input::send_ime_key(open);
    // 2. Classic IMM32 fallback for older Win32 apps that don't handle VK_IME_ON/OFF.
    unsafe {
        let ime = ImmGetDefaultIMEWnd(focused());
        if ime.0.is_null() {
            return;
        }
        SendMessageTimeoutW(
            ime,
            WM_IME_CONTROL,
            WPARAM(IMC_SETOPENSTATUS),
            LPARAM(open as isize),
            SMTO_ABORTIFHUNG,
            100,
            None,
        );
    }
}

/// Insert text at the caret: short text is typed, long text goes through the clipboard.
pub fn insert_text(text: &str, cursor_back: usize) {
    if text.chars().count() <= 200 {
        input::type_text(text);
    } else {
        let prev = clipboard::read().map(|r| r.0);
        clipboard::set_text(text);
        std::thread::sleep(Duration::from_millis(30));
        ctrl_v();
        std::thread::sleep(Duration::from_millis(200));
        if let Some(p) = prev {
            clipboard::set(&p);
        }
    }
    for _ in 0..cursor_back {
        input::tap(vk::LEFT);
    }
}

fn expanded(id: &str) -> Option<(String, usize)> {
    let snippets = APP.snippets.load();
    let s = snippets.iter().find(|s| s.id() == id)?;
    let clip = if s.text.contains("{clipboard}") {
        clipboard::get_text()
    } else {
        None
    };
    let e = expand(
        &s.text,
        &ExpandCtx {
            now: win::now_parts(),
            clipboard: clip.as_deref(),
        },
    );
    Some((e.text, e.cursor_back))
}

/// A snippet keyword was typed: erase it and insert the snippet.
pub fn auto_expand(id: &str, erase: usize) {
    std::thread::sleep(Duration::from_millis(15));
    if ime_open() {
        return;
    }
    let Some((text, back)) = expanded(id) else { return };
    let mut s = vec![];
    for _ in 0..erase {
        s.push(tachyon_core::engine::Stroke::down(vk::BACK));
        s.push(tachyon_core::engine::Stroke::up(vk::BACK));
    }
    input::send_strokes(&s);
    insert_text(&text, back);
}

/// Insert a snippet into the previous window (from the snippet launcher or an action).
pub fn insert_snippet(id: &str, from_popup: bool) {
    let Some((text, back)) = expanded(id) else { return };
    if from_popup {
        popup::hide_and_settle();
    }
    input::release_modifiers();
    insert_text(&text, back);
}

pub fn expanded_text(id: &str) -> Option<String> {
    expanded(id).map(|e| e.0)
}
