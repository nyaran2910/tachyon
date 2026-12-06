//! SendInput wrappers. Every synthetic event carries `MARKER` in dwExtraInfo so
//! our own low-level hooks let it through untouched.

use tachyon_core::engine::Stroke;
use tachyon_core::keys::{self, Combo, m, vk};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// 'TACH'
pub const MARKER: usize = 0x5441_4348;

fn key_input(vkc: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if keys::is_extended(vkc) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(vkc as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vkc),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARKER,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        let sent = SendInput(inputs, std::mem::size_of::<INPUT>() as i32) as usize;
        if sent < inputs.len() {
            tracing::debug!("SendInput sent {sent}/{} events (UIPI or blocked?)", inputs.len());
        }
    }
}

pub fn send_strokes(strokes: &[Stroke]) {
    let inputs: Vec<INPUT> = strokes.iter().map(|s| key_input(s.vk, s.up)).collect();
    send(&inputs);
}

/// Send Windows 10/11 native idempotent IME ON/OFF virtual key.
pub fn send_ime_key(on: bool) {
    let k = if on { vk::IME_ON } else { vk::IME_OFF };
    send_strokes(&[Stroke::down(k), Stroke::up(k)]);
}

pub fn is_key_down(v: u16) -> bool {
    unsafe { (GetAsyncKeyState(v as i32) as u16 & 0x8000) != 0 }
}

fn is_down(v: u16) -> bool {
    is_key_down(v)
}

/// Physically held modifier VKs right now.
pub fn held_modifiers() -> Vec<u16> {
    [
        vk::LCONTROL,
        vk::RCONTROL,
        vk::LSHIFT,
        vk::RSHIFT,
        vk::LMENU,
        vk::RMENU,
        vk::LWIN,
        vk::RWIN,
    ]
    .into_iter()
    .filter(|v| is_down(*v))
    .collect()
}

/// Strokes for `combo`, releasing physically held modifiers that are not part of it
/// (and re-pressing them afterwards), like AutoHotkey's Send.
pub fn combo_strokes_releasing(combo: Combo) -> Vec<Stroke> {
    let target = combo.mods & !m::HYPER;
    let held = held_modifiers();
    let held_bits = held.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
    let release: Vec<u16> = held
        .iter()
        .copied()
        .filter(|v| target & keys::modifier_bit(*v).unwrap_or(0) == 0)
        .collect();
    let press: Vec<u16> = [m::CTRL, m::ALT, m::SHIFT, m::WIN]
        .into_iter()
        .filter(|b| target & b != 0 && held_bits & b == 0)
        .map(keys::modifier_vk)
        .collect();
    let mut s = vec![];
    let rb = release.iter().fold(0u8, |b, v| b | keys::modifier_bit(*v).unwrap_or(0));
    if rb & (m::ALT | m::WIN) != 0 {
        s.push(Stroke::down(vk::MASK));
        s.push(Stroke::up(vk::MASK));
    }
    s.extend(release.iter().map(|r| Stroke::up(*r)));
    s.extend(press.iter().map(|p| Stroke::down(*p)));
    if combo.key != 0 {
        s.push(Stroke::down(combo.key));
        s.push(Stroke::up(combo.key));
    }
    s.extend(press.iter().rev().map(|p| Stroke::up(*p)));
    // Do NOT re-press released modifiers: re-pressing Alt/Win after sending a combo from
    // an action/popup/clipboard leaks stuck modifiers and activates menu bars / Start.
    s
}

pub fn send_combo(combo: Combo) {
    send_strokes(&combo_strokes_releasing(combo));
}

pub fn send_sequence(seq: &str) -> Result<(), String> {
    for c in keys::parse_sequence(seq)? {
        send_combo(c);
    }
    Ok(())
}

pub fn tap(vkc: u16) {
    send_strokes(&[Stroke::down(vkc), Stroke::up(vkc)]);
}

/// Release every held modifier (used before typing text / pasting from a popup).
pub fn release_modifiers() {
    let held = held_modifiers();
    if held.is_empty() {
        return;
    }
    let mut s = vec![Stroke::down(vk::MASK), Stroke::up(vk::MASK)];
    s.extend(held.iter().map(|v| Stroke::up(*v)));
    send_strokes(&s);
}

/// Type Unicode text. Newlines become Enter, tabs become Tab.
pub fn type_text(text: &str) {
    let mut inputs = vec![];
    for ch in text.chars() {
        match ch {
            '\r' => continue,
            '\n' => {
                inputs.push(key_input(vk::RETURN, false));
                inputs.push(key_input(vk::RETURN, true));
            }
            '\t' => {
                inputs.push(key_input(vk::TAB, false));
                inputs.push(key_input(vk::TAB, true));
            }
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf).iter() {
                    for up in [false, true] {
                        let mut flags = KEYEVENTF_UNICODE;
                        if up {
                            flags |= KEYEVENTF_KEYUP;
                        }
                        inputs.push(INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: VIRTUAL_KEY(0),
                                    wScan: *unit,
                                    dwFlags: flags,
                                    time: 0,
                                    dwExtraInfo: MARKER,
                                },
                            },
                        });
                    }
                }
            }
        }
    }
    for chunk in inputs.chunks(200) {
        send(chunk);
    }
}

fn mouse_input(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARKER,
            },
        },
    }
}

pub fn wheel(delta: i32, horizontal: bool) {
    let f = if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL };
    send(&[mouse_input(0, 0, delta, f)]);
}

/// Move the cursor to absolute virtual-desktop pixel coordinates.
pub fn move_abs(x: i32, y: i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2);
        let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
        let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
        send(&[mouse_input(
            nx,
            ny,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )]);
    }
}

pub fn right_click() {
    send(&[
        mouse_input(0, 0, 0, MOUSEEVENTF_RIGHTDOWN),
        mouse_input(0, 0, 0, MOUSEEVENTF_RIGHTUP),
    ]);
}

pub fn mouse_click(button: &str) {
    match button.to_ascii_lowercase().as_str() {
        "lbutton" | "left" => send(&[
            mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN),
            mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP),
        ]),
        "rbutton" | "right" => right_click(),
        "mbutton" | "middle" => send(&[
            mouse_input(0, 0, 0, MOUSEEVENTF_MIDDLEDOWN),
            mouse_input(0, 0, 0, MOUSEEVENTF_MIDDLEUP),
        ]),
        "xbutton1" | "x1" | "back" => send(&[
            mouse_input(0, 0, 1, MOUSEEVENTF_XDOWN),
            mouse_input(0, 0, 1, MOUSEEVENTF_XUP),
        ]),
        "xbutton2" | "x2" | "forward" => send(&[
            mouse_input(0, 0, 2, MOUSEEVENTF_XDOWN),
            mouse_input(0, 0, 2, MOUSEEVENTF_XUP),
        ]),
        _ => {}
    }
}
