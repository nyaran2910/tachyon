//! Launcher tools. Each tool answers `query` with ranked items and runs
//! `execute` for an item action. Heavy work (indexes, fuzzy ranking over
//! large lists) happens here in Rust; the WebView only renders.

pub mod apps;
pub mod browser;
pub mod clipboard_tool;
pub mod commands;
pub mod folders;
pub mod processes;
pub mod snippets_tool;
pub mod translate;
pub mod windows_tool;

use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItemAction {
    pub id: String,
    pub title: String,
    /// "Enter", "Shift+Enter", "Ctrl+Enter", "Ctrl+C", ...
    pub shortcut: String,
}

pub fn act(id: &str, title: &str, shortcut: &str) -> ItemAction {
    ItemAction {
        id: id.into(),
        title: title.into(),
        shortcut: shortcut.into(),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Accessory {
    pub text: String,
    /// default | accent | warn | muted
    pub tone: String,
}

pub fn acc(text: impl Into<String>, tone: &str) -> Accessory {
    Accessory {
        text: text.into(),
        tone: tone.into(),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// Inline icon: data URL, or `lucide:<name>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Icon to resolve lazily through `tool_icons`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_key: Option<String>,
    pub accessories: Vec<Accessory>,
    /// Matched char indices (title, or subtitle if `highlight_subtitle`).
    pub highlight: Vec<u32>,
    pub highlight_subtitle: bool,
    pub actions: Vec<ItemAction>,
    /// Text preview for list+detail layouts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct QueryResponse {
    pub seq: u64,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExecResult {
    /// The popup was hidden by the action.
    pub close: bool,
    /// Re-run the query (list changed).
    pub refresh: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl ExecResult {
    pub fn closed() -> Self {
        ExecResult {
            close: true,
            ..Default::default()
        }
    }
    pub fn msg(m: impl Into<String>) -> Self {
        ExecResult {
            message: Some(m.into()),
            ..Default::default()
        }
    }
    pub fn refresh(m: Option<String>) -> Self {
        ExecResult {
            refresh: true,
            message: m,
            ..Default::default()
        }
    }
}

pub fn query(tool: &str, q: &str, seq: u64) -> QueryResponse {
    let limit = crate::state::APP.config.load().tools.common.max_results.clamp(10, 500);
    let (items, status) = match tool {
        "apps" => (apps::query(q, limit), None),
        "commands" => (commands::query(q, limit), None),
        "windows" => (windows_tool::query(q, limit), None),
        "processes" => processes::query(q, limit),
        "folders" => folders::query(q, limit),
        "browser" => browser::query(q, limit),
        "clipboard" => (clipboard_tool::query(q, limit), None),
        "snippets" => (snippets_tool::query(q, limit), None),
        _ => (vec![], None),
    };
    QueryResponse { seq, items, status }
}

pub fn execute(tool: &str, id: &str, action: &str) -> ExecResult {
    let r = match tool {
        "apps" => apps::execute(id, action),
        "commands" => commands::execute(id, action),
        "windows" => windows_tool::execute(id, action),
        "processes" => processes::execute(id, action),
        "folders" => folders::execute(id, action),
        "browser" => browser::execute(id, action),
        "clipboard" => clipboard_tool::execute(id, action),
        "snippets" => snippets_tool::execute(id, action),
        _ => ExecResult::msg("Unknown tool"),
    };
    if let Some(m) = &r.message {
        tracing::info!("{tool}/{action}: {m}");
    }
    r
}

pub fn detail(tool: &str, id: &str) -> Option<String> {
    match tool {
        "clipboard" => clipboard_tool::detail(id),
        _ => None,
    }
}

/// Copy text to the clipboard (used by many "Copy ..." actions).
pub fn copy(text: &str) -> ExecResult {
    crate::clipboard::set_text(text);
    ExecResult::msg("Copied to clipboard")
}

/// Simple `*` glob, case-insensitive.
pub fn glob_match(pat: &str, s: &str) -> bool {
    let p = pat.to_lowercase();
    let s = s.to_lowercase();
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == s;
    }
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            if !s.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if let Some(f) = s[pos..].find(part) {
            pos += f + part.len();
        } else {
            return false;
        }
    }
    p.ends_with('*') || s.ends_with(parts.last().unwrap_or(&""))
}

pub fn human_bytes(b: u64) -> String {
    let f = b as f64;
    if f >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", f / 1024.0 / 1024.0 / 1024.0)
    } else if f >= 1024.0 * 1024.0 {
        format!("{:.0} MB", f / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB", f / 1024.0)
    }
}

pub fn ago(ms: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86399 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}
