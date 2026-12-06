//! The Win32 event thread: a hidden message-only window that receives raw
//! input, clipboard updates and WinEvents (foreground changes, window drags),
//! and hosts the native overlay windows.

use crate::state::{APP, Job, dispatch};
use crate::{clipboard, hook, overlay, rawinput, win, zones};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

pub fn start() {
    std::thread::Builder::new()
        .name("tachyon-events".into())
        .spawn(|| unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class = win::wide("TachyonMessageWindow");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(msg_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst.into()),
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    tracing::error!("message window: {e}");
                    return;
                }
            };
            zones::MSG_HWND.store(win::hval(hwnd), Ordering::SeqCst);
            let off = std::env::var("TACHYON_DISABLE").unwrap_or_default();
            let on = |n: &str| !off.split(',').any(|x| x.trim() == n);
            if on("overlay") {
                overlay::create();
            }
            if on("rawinput") {
                rawinput::register(hwnd);
            }
            if on("clipboard") {
                if let Err(e) = AddClipboardFormatListener(hwnd) {
                    tracing::warn!("clipboard listener: {e}");
                }
            }
            if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
                tracing::warn!("WTSRegisterSessionNotification: {e}");
            }
            clipboard::set_listener_hwnd(hwnd);
            let skip_own = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let hooks: Vec<HWINEVENTHOOK> = if !on("winevents") {
                vec![]
            } else {
                vec![
                    // Track ALL foreground windows (including tachyon.exe) so per-app
                    // exclusions and presets know when Tachyon's own popup/settings is focused.
                    SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        None,
                        Some(win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    ),
                    // Secure Desktop switch (UAC, Ctrl+Alt+Del, Lock screen): reset hook state
                    // immediately so no modifier or key can ever stay stuck.
                    SetWinEventHook(
                        EVENT_SYSTEM_DESKTOPSWITCH,
                        EVENT_SYSTEM_DESKTOPSWITCH,
                        None,
                        Some(win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    ),
                    SetWinEventHook(
                        EVENT_SYSTEM_MOVESIZESTART,
                        EVENT_SYSTEM_MOVESIZEEND,
                        None,
                        Some(win_event),
                        0,
                        0,
                        skip_own,
                    ),
                    SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(win_event), 0, 0, skip_own),
                    SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(win_event), 0, 0, skip_own),
                ]
            };
            tracing::info!(
                "win32 event thread ready ({} winevent hooks)",
                hooks.iter().filter(|h| !h.0.is_null()).count()
            );
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                update_foreground(fg);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn event thread");
}

fn update_foreground(h: HWND) {
    let info = win::foreground_info(h);
    APP.foreground.store(Arc::new(info));
    unsafe {
        let tid = GetWindowThreadProcessId(h, None);
        APP.foreground_hkl.store(GetKeyboardLayout(tid).0 as isize, Ordering::Relaxed);
    }
    if !win::is_own_window(h) {
        APP.last_external_hwnd.store(win::hval(h), Ordering::Relaxed);
    }
}

unsafe extern "system" fn win_event(_hook: HWINEVENTHOOK, event: u32, h: HWND, id_object: i32, id_child: i32, _thread: u32, _time: u32) {
    if event == EVENT_SYSTEM_DESKTOPSWITCH {
        hook::reset_state();
        return;
    }
    if h.0.is_null() {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND => update_foreground(h),
        EVENT_OBJECT_NAMECHANGE => {
            if id_object == OBJID_WINDOW.0 && id_child == 0 && win::hval(h) == APP.last_external_hwnd.load(Ordering::Relaxed) {
                let mut f = (**APP.foreground.load()).clone();
                f.title = win::window_title(h);
                APP.foreground.store(Arc::new(f));
            }
        }
        EVENT_SYSTEM_MOVESIZESTART => zones::begin(h),
        EVENT_SYSTEM_MOVESIZEEND => zones::end(h),
        EVENT_OBJECT_SHOW => {
            if id_object == OBJID_WINDOW.0 && id_child == 0 && !APP.config.load().virtual_desktops.rules.is_empty() && win::root(h) == h {
                dispatch(Job::NewWindow(win::hval(h)));
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn msg_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_INPUT => {
                rawinput::on_input(l);
                DefWindowProcW(h, msg, w, l)
            }
            WM_CLIPBOARDUPDATE => {
                clipboard::on_update();
                LRESULT(0)
            }
            WM_WTSSESSION_CHANGE => {
                let ev = w.0 as u32;
                if matches!(
                    ev,
                    WTS_SESSION_LOCK | WTS_SESSION_UNLOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT
                ) {
                    hook::reset_state();
                }
                LRESULT(0)
            }
            WM_TIMER if w.0 == zones::ZONES_TIMER => {
                zones::tick();
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
