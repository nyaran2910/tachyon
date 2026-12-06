//! The settings window (created on demand, destroyed on close to save memory).

use crate::state::handle;
use tauri::utils::WindowEffect;
use tauri::utils::config::WindowEffectsConfig;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

pub fn open() {
    let Some(app) = handle() else { return };
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Ok(h) = w.hwnd() {
            crate::wm::force_foreground(h);
        }
        return;
    }
    let app = app.clone();
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        match WebviewWindowBuilder::new(&app2, "settings", WebviewUrl::App("settings.html".into()))
            .title("Tachyon Settings")
            .inner_size(1240.0, 820.0)
            .min_inner_size(980.0, 640.0)
            .center()
            .transparent(true)
            .effects(WindowEffectsConfig {
                effects: vec![WindowEffect::Mica],
                ..Default::default()
            })
            .visible(true)
            .build()
        {
            Ok(w) => {
                let _ = w.set_focus();
            }
            Err(e) => tracing::error!("settings window: {e}"),
        }
    });
}
