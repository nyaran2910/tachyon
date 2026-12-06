//! System tray icon and menu.

use crate::state::{APP, run_action};
use parking_lot::Mutex;
use std::sync::atomic::Ordering;
use tachyon_core::Action;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

static PAUSE_ITEM: Mutex<Option<MenuItem<Wry>>> = Mutex::new(None);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Open Settings…", true, None::<&str>)?;
    let launcher = MenuItem::with_id(app, "apps", "Search Apps", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause Keyboard & Mouse", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, "reload", "Reload Config", true, None::<&str>)?;
    let folder = MenuItem::with_id(app, "folder", "Open Config Folder", true, None::<&str>)?;
    let unhide = MenuItem::with_id(app, "unhide", "Show Hidden Windows", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Tachyon", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&settings, &launcher, &sep, &pause, &reload, &folder, &unhide, &sep2, &quit])?;
    *PAUSE_ITEM.lock() = Some(pause);
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("Tachyon")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|_app, ev| match ev.id().as_ref() {
            "settings" => run_action(Action::AppOpenSettings),
            "apps" => run_action(Action::ToolOpen { tool: "apps".into() }),
            "pause" => run_action(Action::AppToggleHooks),
            "reload" => run_action(Action::AppReloadConfig),
            "folder" => run_action(Action::AppOpenConfigFolder),
            "unhide" => run_action(Action::WindowUnhideAll),
            "quit" => run_action(Action::AppQuit),
            _ => {}
        })
        .on_tray_icon_event(|_tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                run_action(Action::AppOpenSettings);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

pub fn refresh() {
    let paused = APP.hooks_paused.load(Ordering::SeqCst);
    if let Some(item) = PAUSE_ITEM.lock().as_ref() {
        let _ = item.set_text(if paused {
            "Resume Keyboard & Mouse"
        } else {
            "Pause Keyboard & Mouse"
        });
    }
    if let Some(h) = crate::state::handle() {
        if let Some(t) = h.tray_by_id("main") {
            let err = APP.status.lock().config_error.is_some();
            let tip = if paused {
                "Tachyon — paused"
            } else if err {
                "Tachyon — config.json has an error"
            } else {
                "Tachyon"
            };
            let _ = t.set_tooltip(Some(tip));
        }
    }
}
