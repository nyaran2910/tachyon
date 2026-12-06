//! Tachyon — keyboard remapping, mouse control, window management and
//! launchers for Windows in one lightweight elevated process.

mod autostart;
mod clipboard;
mod config_store;
mod desktops;
mod dispatch;
mod hook;
mod icons;
mod ipc;
mod launch;
mod overlay;
mod paste;
mod paths;
mod popup;
mod rawinput;
mod settings;
mod state;
mod tools;
mod tray;
mod win;
mod winevent;
mod wm;
mod zones;

use state::{APP, run_action};
use std::sync::atomic::Ordering;
use tachyon_core::Action;
use tauri::{Manager, RunEvent, WindowEvent};

fn init_logging() {
    paths::ensure_dirs();
    let appender = tracing_appender::rolling::daily(paths::log_dir(), "tachyon.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    Box::leak(Box::new(guard));
    let filter = tracing_subscriber::EnvFilter::try_from_env("TACHYON_LOG").unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_env_filter(filter)
        .try_init();
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let msg = format!("PANIC: {info}\n{bt}\n");
        tracing::error!("{msg}");
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(paths::log_dir().join("panic.log"))
        {
            let _ = f.write_all(msg.as_bytes());
        }
    }));
}

/// Log fatal SEH exceptions (access violations etc.) with a backtrace before
/// Windows kills the process — panics are logged by the panic hook.
fn install_crash_logger() {
    use windows::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_ILLEGAL_INSTRUCTION, EXCEPTION_STACK_OVERFLOW, NTSTATUS};
    use windows::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};
    unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
        unsafe {
            let rec = &*(*info).ExceptionRecord;
            let code: NTSTATUS = rec.ExceptionCode;
            if code == EXCEPTION_ACCESS_VIOLATION || code == EXCEPTION_STACK_OVERFLOW || code == EXCEPTION_ILLEGAL_INSTRUCTION {
                let bt = if code == EXCEPTION_STACK_OVERFLOW {
                    String::from("(stack overflow: no backtrace)")
                } else {
                    std::backtrace::Backtrace::force_capture().to_string()
                };
                let msg = format!(
                    "SEH EXCEPTION 0x{:08X} at {:?} (thread {:?})\n{bt}\n",
                    code.0 as u32,
                    rec.ExceptionAddress,
                    std::thread::current().name()
                );
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(paths::log_dir().join("crash.log"))
                {
                    let _ = f.write_all(msg.as_bytes());
                }
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH
    }
    unsafe {
        AddVectoredExceptionHandler(1, Some(handler));
    }
}

fn round_corners(w: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    if let Ok(h) = w.hwnd() {
        let pref = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const std::ffi::c_void,
                std::mem::size_of_val(&pref) as u32,
            );
        }
    }
}

/// `tachyon.exe --action '{"type":"window.snap","layout":"leftHalf"}'` or
/// `tachyon.exe --open apps` sends work to the running instance (scripts, AI agents).
fn handle_cli(args: &[String]) -> bool {
    let mut it = args.iter();
    let mut handled = false;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--action" => {
                if let Some(j) = it.next() {
                    match serde_json::from_str::<serde_json::Value>(j)
                        .map_err(|e| e.to_string())
                        .and_then(Action::parse_json)
                    {
                        Ok(action) => run_action(action),
                        Err(e) => tracing::warn!("--action: {e}"),
                    }
                    handled = true;
                }
            }
            "--open" => {
                if let Some(t) = it.next() {
                    run_action(Action::ToolOpen { tool: t.clone() });
                    handled = true;
                }
            }
            "--settings" => {
                run_action(Action::AppOpenSettings);
                handled = true;
            }
            "--page" => {
                if let Some(p) = it.next() {
                    run_action(Action::AppOpenSettings);
                    let page = p.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(600));
                        if let Some(h) = state::handle() {
                            use tauri::Emitter;
                            let _ = h.emit("settings-page", page);
                        }
                    });
                    handled = true;
                }
            }
            "--quit" => {
                run_action(Action::AppQuit);
                handled = true;
            }
            _ => {}
        }
    }
    handled
}

fn shutdown() {
    if APP.quitting.swap(true, Ordering::SeqCst) {
        return;
    }
    tracing::info!("shutting down");
    hook::stop();
    rawinput::restore();
    if APP.config.load().window_manager.restore_hidden_on_exit {
        wm::unhide_all();
    }
}

pub fn run() {
    init_logging();
    install_crash_logger();
    let elevated = win::is_elevated();
    APP.status.lock().elevated = elevated;
    tracing::info!("Tachyon {} starting (elevated: {elevated})", env!("CARGO_PKG_VERSION"));
    wm::restore_hidden_from_disk();
    clipboard::init();
    let first_run = config_store::init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, args, _cwd| {
            if !handle_cli(&args) {
                run_action(Action::AppOpenSettings);
            }
        }))
        .invoke_handler(tauri::generate_handler![
            ipc::get_state,
            ipc::save_config,
            ipc::get_config_text,
            ipc::save_config_text,
            ipc::get_snippets,
            ipc::save_snippets,
            ipc::list_mice,
            ipc::set_key_tester,
            ipc::set_key_capture,
            ipc::open_path,
            ipc::open_url,
            ipc::run_action_json,
            ipc::action_catalog,
            ipc::languages,
            ipc::popup_hide,
            ipc::tool_query,
            ipc::tool_execute,
            ipc::tool_icons,
            ipc::tool_detail,
            ipc::translate,
            ipc::copy_text,
            ipc::paste_text,
            ipc::clipboard_clear,
            ipc::set_hooks_paused,
        ])
        .setup(move |app| {
            let _ = APP.handle.set(app.handle().clone());
            tray::create(app.handle())?;
            // TACHYON_DISABLE=hooks,events,apps,... (diagnostics)
            let off = std::env::var("TACHYON_DISABLE").unwrap_or_default();
            let on = |n: &str| !off.split(',').any(|x| x.trim() == n);
            if on("events") {
                winevent::start();
            }
            dispatch::start();
            if on("hooks") {
                hook::start();
            }
            config_store::watch();
            if on("folders") {
                tools::folders::start_indexer();
            }
            if on("processes") {
                tools::processes::prime();
            }
            if on("apps") {
                std::thread::spawn(|| tools::apps::refresh(true));
            }
            if let Some(w) = app.get_webview_window("popup") {
                round_corners(&w);
                let w2 = w.clone();
                w.on_window_event(move |e| match e {
                    WindowEvent::Focused(false) => popup::on_blur(),
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                    _ => {}
                });
            }
            // apply config-dependent state now that the app handle exists
            config_store::reload();
            std::thread::spawn(|| match (desktops::count(), desktops::current()) {
                (Some(n), Some(c)) => tracing::info!("virtual desktop API ok: {n} desktops, current {}", c + 1),
                _ => tracing::warn!("virtual desktop API unavailable; falling back to Ctrl+Win+Arrow"),
            });
            if first_run {
                settings::open();
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tachyon");

    app.run(|_app, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => shutdown(),
        _ => {}
    });
}
