//! The dispatcher thread: executes actions off the hook thread.

use crate::state::{APP, Job};
use crate::win::{self, input};
use crate::{config_store, desktops, hook, launch, overlay, paste, paths, popup, settings, wm};
use std::sync::atomic::Ordering;
use tachyon_core::Action;
use tachyon_core::action::InternalAction;
use tauri::Emitter;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::SHEmptyRecycleBinW;
use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_TOPMOST, MB_YESNO, MessageBoxW};
use windows::core::PCWSTR;

pub fn start() {
    std::thread::Builder::new()
        .name("tachyon-dispatch".into())
        .spawn(|| {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            }
            let rx = APP.jobs.1.clone();
            while let Ok(job) = rx.recv() {
                if APP.quitting.load(Ordering::SeqCst) {
                    break;
                }
                let r = std::panic::catch_unwind(|| handle(job));
                if r.is_err() {
                    tracing::error!("dispatcher job panicked");
                }
            }
        })
        .expect("spawn dispatcher");
}

fn handle(job: Job) {
    match job {
        Job::Action(a) => execute(a),
        Job::ImeSet(on) => paste::ime_set(on),
        Job::Osd(t) => overlay::osd(&t),
        Job::KeyEvent { vk, down } => {
            if let Some(h) = crate::state::handle() {
                let _ = h.emit(
                    "key-event",
                    serde_json::json!({ "vk": vk, "name": tachyon_core::keys::name_of(vk), "down": down }),
                );
            }
        }
        Job::NewWindow(h) => {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(250));
                desktops::on_new_window(win::hwnd(h));
            });
        }
    }
}

fn confirm_elevated(path: &str, args: &[String]) -> bool {
    // allow-list lives in ProgramData (admin-owned), so a non-admin process that
    // edits config.json cannot silently run things as administrator
    let dir = std::path::PathBuf::from(paths::expand_env("%ProgramData%")).join("Tachyon");
    let file = dir.join("elevated-allowlist.json");
    let key = format!("{path}|{}", args.join(" "));
    let mut list: Vec<String> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if list.contains(&key) {
        return true;
    }
    let text = win::wide(&format!(
        "config.json asks Tachyon to run this as administrator:\n\n{path} {}\n\nAllow this (remembered)?",
        args.join(" ")
    ));
    let title = win::wide("Tachyon");
    let r = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_TOPMOST,
        )
    };
    if r == IDYES {
        let _ = std::fs::create_dir_all(&dir);
        list.push(key);
        let _ = std::fs::write(&file, serde_json::to_string_pretty(&list).unwrap_or_default());
        true
    } else {
        false
    }
}

pub fn execute(a: Action) {
    tracing::debug!("action: {a:?}");
    match a {
        Action::WindowSnap { layout, cycle } => wm::snap(&layout, cycle),
        Action::WindowGrid { cols, rows, x, y, w, h } => wm::grid(cols, rows, x, y, w, h),
        Action::WindowMaximize => wm::maximize(),
        Action::WindowToggleMaximize => wm::toggle_maximize(),
        Action::WindowAlmostMaximize => wm::almost_maximize(),
        Action::WindowMinimize => wm::minimize(),
        Action::WindowRestore => wm::restore(),
        Action::WindowClose => wm::close(),
        Action::WindowCenter => wm::center(),
        Action::WindowHide => wm::hide(),
        Action::WindowUnhideAll => wm::unhide_all(),
        Action::WindowNextMonitor => wm::move_to_monitor(1),
        Action::WindowPrevMonitor => wm::move_to_monitor(-1),
        Action::WindowToggleTopmost => wm::toggle_topmost(),
        Action::WindowNudge { dx, dy } => wm::nudge(dx, dy),
        Action::DesktopSwitch { index } => desktops::switch(index),
        Action::DesktopNext => desktops::step(1),
        Action::DesktopPrev => desktops::step(-1),
        Action::DesktopMoveWindow { index, follow } => desktops::move_window(index, follow),
        Action::DesktopMoveWindowNext { follow } => desktops::move_window_step(1, follow),
        Action::DesktopMoveWindowPrev { follow } => desktops::move_window_step(-1, follow),
        Action::DesktopTogglePin => desktops::toggle_pin(),
        Action::DesktopCreate => desktops::create(),
        Action::DesktopRemove => desktops::remove(),
        Action::ToolOpen { tool } => popup::open(&tool),
        Action::KeysSend { keys } => {
            if let Err(e) = input::send_sequence(&keys) {
                tracing::warn!("keys.send: {e}");
            }
        }
        Action::TextType { text } => input::type_text(&text),
        Action::Macro { steps } => {
            for s in steps {
                execute(s.0);
            }
        }
        Action::Delay { ms } => std::thread::sleep(std::time::Duration::from_millis(ms.min(10_000))),
        Action::LayerToggle { layer } => {
            if let Some(i) = APP.compiled.load().layer_index(&layer) {
                hook::toggle_layer(i);
                overlay::osd(&format!("Layer: {layer}"));
            }
        }
        Action::Run { path, args, cwd, elevated } => {
            if elevated && !confirm_elevated(&path, &args) {
                return;
            }
            if let Err(e) = launch::run(&path, &args, cwd.as_deref(), elevated) {
                overlay::osd(&e);
            }
        }
        Action::Open { target } => {
            if let Err(e) = launch::open(&target) {
                overlay::osd(&e);
            }
        }
        Action::ProcessKill { name } => {
            let m = crate::tools::processes::kill_by_name(&name);
            overlay::osd(&m);
        }
        Action::SnippetExpand { id } => paste::insert_snippet(&id, false),
        Action::ClipboardPastePlain => {
            if let Some(t) = crate::clipboard::get_text() {
                crate::clipboard::set_text(&t);
                input::release_modifiers();
                input::send_sequence("Ctrl+V").ok();
            }
        }
        Action::AppOpenSettings => settings::open(),
        Action::AppReloadConfig => {
            config_store::reload();
            overlay::osd("Config reloaded");
        }
        Action::AppToggleHooks => hook::set_paused(!APP.hooks_paused.load(Ordering::SeqCst)),
        Action::AppOpenConfigFolder => {
            let _ = launch::open(&paths::config_dir().to_string_lossy());
        }
        Action::AppQuit => {
            if let Some(h) = crate::state::handle() {
                h.exit(0);
            }
        }
        Action::SystemLock => unsafe {
            let _ = LockWorkStation();
        },
        Action::SystemSleep => unsafe {
            let _ = SetSuspendState(false, false, false);
        },
        Action::SystemShutdown => {
            let _ = launch::run("shutdown.exe", &["/s".into(), "/t".into(), "0".into()], None, false);
        }
        Action::SystemRestart => {
            let _ = launch::run("shutdown.exe", &["/r".into(), "/t".into(), "0".into()], None, false);
        }
        Action::SystemSignOut => {
            let _ = launch::run("shutdown.exe", &["/l".into()], None, false);
        }
        Action::SystemEmptyRecycleBin => unsafe {
            let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
        },
        Action::Internal(InternalAction::SnippetAutoExpand { id, erase }) => paste::auto_expand(&id, erase),
        Action::Internal(InternalAction::HooksPaused(_)) => {}
    }
}
