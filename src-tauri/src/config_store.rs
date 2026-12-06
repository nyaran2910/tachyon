//! config.json / snippets.json: load, validate, hot reload, save.
//!
//! The config folder is watched; any change (GUI, text editor, AI agent)
//! is validated and applied within ~150 ms. Invalid JSON never takes effect:
//! the last good config keeps running and the error is shown.

use crate::state::{APP, Job, dispatch};
use crate::{hook, paths, rawinput, tray};
use notify::{RecursiveMode, Watcher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tachyon_core::config::{Config, DEFAULT_CONFIG_JSON};
use tachyon_core::engine::Compiled;
use tachyon_core::snippets::{DEFAULT_SNIPPETS_JSON, Snippet, SnippetsFile};
use tauri::Emitter;

static IGNORE_WATCH_UNTIL: AtomicU64 = AtomicU64::new(0);
static INITIAL_RELOAD_DONE: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn ignore_watch_for(ms: u64) {
    IGNORE_WATCH_UNTIL.store(now_ms() + ms, Ordering::SeqCst);
}

/// Create missing files and write the JSON schemas. Returns true on first run.
pub fn init() -> bool {
    paths::ensure_dirs();
    let cfg_path = paths::config_file();
    let first = !cfg_path.exists();
    if first {
        let _ = std::fs::write(&cfg_path, DEFAULT_CONFIG_JSON);
    }
    if !paths::snippets_file().exists() {
        let _ = std::fs::write(paths::snippets_file(), DEFAULT_SNIPPETS_JSON);
    }
    let schema = serde_json::to_string_pretty(&Config::json_schema()).unwrap_or_default();
    let _ = std::fs::write(paths::config_dir().join("config.schema.json"), schema);
    let sschema = serde_json::to_string_pretty(&schemars::schema_for!(SnippetsFile)).unwrap_or_default();
    let _ = std::fs::write(paths::config_dir().join("snippets.schema.json"), sschema);
    reload();
    first
}

pub fn reload() {
    let prev_cfg = APP.config.load_full();
    let is_first = !INITIAL_RELOAD_DONE.swap(true, Ordering::SeqCst);
    let mut status_changed = false;
    match std::fs::read_to_string(paths::config_file()) {
        Ok(text) => match Config::from_json_str(&text) {
            Ok(cfg) => {
                APP.config.store(Arc::new(cfg));
                APP.status.lock().config_error = None;
            }
            Err(e) => {
                tracing::warn!("config.json invalid: {e}");
                dispatch(Job::Osd(format!("config.json error — {}", e.path)));
                APP.status.lock().config_error = Some(e);
                status_changed = true;
            }
        },
        Err(e) => tracing::warn!("cannot read config.json: {e}"),
    }
    match std::fs::read_to_string(paths::snippets_file()) {
        Ok(text) => match serde_json::from_str::<SnippetsFile>(&text) {
            Ok(f) => {
                APP.snippets.store(Arc::new(f.snippets));
                APP.status.lock().snippets_error = None;
            }
            Err(e) => {
                APP.status.lock().snippets_error = Some(e.to_string());
                status_changed = true;
            }
        },
        Err(_) => APP.snippets.store(Arc::new(vec![])),
    }
    let cfg = APP.config.load_full();
    let snippets: Arc<Vec<Snippet>> = APP.snippets.load_full();
    let compiled = Compiled::compile(&cfg, &snippets);
    for w in &compiled.warnings {
        tracing::warn!("config: {w}");
    }
    APP.status.lock().warnings = compiled.warnings.clone();
    APP.compiled.store(Arc::new(compiled));
    hook::notify_reload();
    rawinput::reapply();
    let folders_changed = is_first
        || serde_json::to_string(&prev_cfg.tools.folders).ok() != serde_json::to_string(&cfg.tools.folders).ok();
    if folders_changed {
        crate::tools::folders::invalidate();
    }
    let vd_changed = is_first
        || prev_cfg.virtual_desktops.enabled != cfg.virtual_desktops.enabled
        || prev_cfg.virtual_desktops.count != cfg.virtual_desktops.count
        || prev_cfg.virtual_desktops.names != cfg.virtual_desktops.names;
    if cfg.virtual_desktops.enabled && vd_changed {
        let n = cfg.virtual_desktops.count;
        std::thread::spawn(move || crate::desktops::ensure(n));
    }
    if is_first || prev_cfg.general.launch_at_login != cfg.general.launch_at_login {
        crate::autostart::sync(cfg.general.launch_at_login);
    }
    if let Some(h) = crate::state::handle() {
        let _ = h.emit("config-changed", ());
    }
    let _ = status_changed;
    tray::refresh();
}

pub fn watch() {
    std::thread::Builder::new()
        .name("tachyon-config-watch".into())
        .spawn(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            let mut watcher = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(ev) = res {
                    let relevant = ev.paths.iter().any(|p| {
                        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                        n == "config.json" || n == "snippets.json"
                    });
                    if relevant {
                        let _ = tx.send(());
                    }
                }
            }) {
                Ok(w) => w,
                Err(e) => {
                    tracing::error!("config watcher: {e}");
                    return;
                }
            };
            if let Err(e) = watcher.watch(&paths::config_dir(), RecursiveMode::NonRecursive) {
                tracing::error!("watch config dir: {e}");
                return;
            }
            while rx.recv().is_ok() {
                // debounce bursts (editors write several times)
                std::thread::sleep(Duration::from_millis(150));
                while rx.try_recv().is_ok() {}
                if now_ms() < IGNORE_WATCH_UNTIL.load(Ordering::SeqCst) {
                    continue;
                }
                tracing::info!("config changed on disk, reloading");
                reload();
            }
        })
        .ok();
}

pub fn raw_text() -> String {
    std::fs::read_to_string(paths::config_file()).unwrap_or_else(|_| DEFAULT_CONFIG_JSON.to_string())
}

pub fn save_text(text: &str) -> Result<(), String> {
    Config::from_json_str(text).map_err(|e| e.to_string())?;
    ignore_watch_for(600);
    paths::write_atomic(&paths::config_file(), text).map_err(|e| e.to_string())?;
    reload();
    Ok(())
}

pub fn save_value(v: serde_json::Value) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    text.push('\n');
    save_text(&text)
}

pub fn save_snippets(f: &SnippetsFile) -> Result<(), String> {
    let mut f = f.clone();
    if f.schema.is_none() {
        f.schema = Some("./snippets.schema.json".into());
    }
    let mut text = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    text.push('\n');
    ignore_watch_for(600);
    paths::write_atomic(&paths::snippets_file(), &text).map_err(|e| e.to_string())?;
    reload();
    Ok(())
}

pub fn snippets_file() -> SnippetsFile {
    std::fs::read_to_string(paths::snippets_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
