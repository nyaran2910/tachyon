//! Tauri commands used by the settings window and the launcher popup.

use crate::state::{APP, Status, run_action};
use crate::tools::{self, ExecResult, QueryResponse};
use crate::{config_store, desktops, launch, paths, popup, rawinput, wm};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tachyon_core::Action;
use tachyon_core::snippets::SnippetsFile;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardType;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub version: &'static str,
    pub config: serde_json::Value,
    pub config_path: String,
    pub config_dir: String,
    pub data_dir: String,
    pub status: Status,
    pub presets: Vec<tachyon_core::presets::PresetDef>,
    /// "jis" or "ansi" (from Windows' keyboard type)
    pub keyboard_kind: &'static str,
    pub desktop_count: Option<u32>,
    pub current_desktop: Option<u32>,
    pub hidden_windows: usize,
    pub autostart_registered: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub title: String,
    pub category: &'static str,
    pub action: serde_json::Value,
}

fn keyboard_kind() -> &'static str {
    if unsafe { GetKeyboardType(0) } == 7 { "jis" } else { "ansi" }
}

#[tauri::command]
pub async fn get_state() -> AppState {
    tauri::async_runtime::spawn_blocking(|| {
        let cfg = APP.config.load_full();
        AppState {
            version: env!("CARGO_PKG_VERSION"),
            config: serde_json::to_value(&*cfg).unwrap_or_default(),
            config_path: paths::config_file().to_string_lossy().into(),
            config_dir: paths::config_dir().to_string_lossy().into(),
            data_dir: paths::data_dir().to_string_lossy().into(),
            status: APP.status.lock().clone(),
            presets: tachyon_core::presets::all(),
            keyboard_kind: keyboard_kind(),
            desktop_count: desktops::count(),
            current_desktop: desktops::current().map(|c| c + 1),
            hidden_windows: wm::hidden_count(),
            autostart_registered: crate::autostart::is_registered(),
        }
    })
    .await
    .expect("get_state")
}

#[tauri::command]
pub fn save_config(config: serde_json::Value) -> Result<(), String> {
    config_store::save_value(config)
}

#[tauri::command]
pub fn get_config_text() -> String {
    config_store::raw_text()
}

#[tauri::command]
pub fn save_config_text(text: String) -> Result<(), String> {
    config_store::save_text(&text)
}

#[tauri::command]
pub fn get_snippets() -> SnippetsFile {
    config_store::snippets_file()
}

#[tauri::command]
pub fn save_snippets(file: SnippetsFile) -> Result<(), String> {
    config_store::save_snippets(&file)
}

#[tauri::command]
pub async fn list_mice(include_all: Option<bool>) -> Vec<rawinput::MouseDevice> {
    let all = include_all.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || rawinput::list_devices(all))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn list_monitors() -> Vec<wm::MonitorDetail> {
    tauri::async_runtime::spawn_blocking(wm::list_monitors_detail)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_key_tester(on: bool) {
    APP.key_tester.store(on, Ordering::SeqCst);
}

static CAPTURE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[tauri::command]
pub fn set_key_capture(on: bool) {
    let seq = CAPTURE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    APP.key_capture.store(on, Ordering::SeqCst);
    // Reset hook engine state on every capture transition so no half-captured
    // key or modifier can ever remain stuck after recording a shortcut.
    crate::hook::reset_state();
    if on {
        // safety net: never leave capture mode on
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(15));
            if CAPTURE_GEN.load(Ordering::SeqCst) == seq && APP.key_capture.swap(false, Ordering::SeqCst) {
                crate::hook::reset_state();
            }
        });
    }
}

#[tauri::command]
pub fn open_path(kind: String) -> Result<(), String> {
    let p = match kind.as_str() {
        "config" => paths::config_dir(),
        "configFile" => paths::config_file(),
        "logs" => paths::log_dir(),
        _ => paths::data_dir(),
    };
    launch::open(&p.to_string_lossy())
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    launch::open(&url)
}

#[tauri::command]
pub fn run_action_json(action: serde_json::Value) -> Result<(), String> {
    let a = Action::parse_json(action)?;
    run_action(a);
    Ok(())
}

#[tauri::command]
pub fn action_catalog() -> Vec<CatalogEntry> {
    let n = APP.config.load().virtual_desktops.count.max(1);
    tachyon_core::commands::catalog(n)
        .into_iter()
        .map(|c| CatalogEntry {
            action: serde_json::to_value(tachyon_core::action::ActionSpec(c.action.clone())).unwrap_or_default(),
            title: c.title,
            category: c.category,
        })
        .collect()
}

#[tauri::command]
pub fn languages() -> Vec<(String, String)> {
    tachyon_core::lang::LANGUAGES
        .iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

#[tauri::command]
pub fn popup_hide(restore: bool) {
    popup::hide(restore);
}

#[tauri::command]
pub async fn tool_query(tool: String, query: String, seq: u64) -> QueryResponse {
    tauri::async_runtime::spawn_blocking(move || tools::query(&tool, &query, seq))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn tool_execute(tool: String, id: String, action: String) -> ExecResult {
    tauri::async_runtime::spawn_blocking(move || tools::execute(&tool, &id, &action))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn tool_icons(keys: Vec<String>) -> HashMap<String, String> {
    tauri::async_runtime::spawn_blocking(move || crate::icons::resolve(keys))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn tool_detail(tool: String, id: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || tools::detail(&tool, &id))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub async fn translate(text: String, from: Option<String>, to: Option<String>) -> Result<tools::translate::Translation, String> {
    tools::translate::translate(text, from, to).await
}

#[tauri::command]
pub fn copy_text(text: String) {
    crate::clipboard::set_text(&text);
}

#[tauri::command]
pub fn paste_text(text: String) {
    std::thread::spawn(move || crate::paste::paste_from_popup(crate::clipboard::Content::Text(text)));
}

#[tauri::command]
pub fn clipboard_clear() {
    crate::clipboard::clear();
}

#[tauri::command]
pub fn set_hooks_paused(paused: bool) {
    crate::hook::set_paused(paused);
}
