//! Clipboard history launcher (list + preview).

use super::{ExecResult, Item, acc, act, ago};
use crate::clipboard::{self, ClipEntry, Content};
use crate::paste;
use tachyon_core::fuzzy;

fn title_of(e: &ClipEntry) -> String {
    match e.kind.as_str() {
        "image" => format!("Image  {}×{}", e.width, e.height),
        "files" => {
            let names: Vec<String> = e.files.iter().map(|f| crate::win::file_name(f)).collect();
            if names.len() == 1 {
                names[0].clone()
            } else {
                format!("{} files: {}", names.len(), names.join(", "))
            }
        }
        _ => {
            let t = e.text.as_deref().unwrap_or("").trim();
            let first: String = t
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .chars()
                .take(140)
                .collect();
            first
        }
    }
}

fn search_text(e: &ClipEntry) -> String {
    match e.kind.as_str() {
        "files" => e.files.join(" "),
        "image" => "image".into(),
        _ => e.text.as_deref().unwrap_or("").chars().take(2000).collect(),
    }
}

pub fn query(q: &str, limit: usize) -> Vec<Item> {
    let all = clipboard::entries();
    let titles: Vec<(String, String)> = all.iter().map(|e| (title_of(e), search_text(e))).collect();
    let mut order: Vec<usize> = (0..all.len()).collect();
    // pinned first when browsing
    if q.trim().is_empty() {
        order.sort_by_key(|i| !all[*i].pinned);
    }
    let hits: Vec<(usize, Vec<u32>)> = if q.trim().is_empty() {
        order.into_iter().take(limit).map(|i| (i, vec![])).collect()
    } else {
        fuzzy::rank_multi(&titles, |t| (t.0.as_str(), t.1.as_str()), q, limit)
            .into_iter()
            .map(|h| (h.index, h.indices))
            .collect()
    };
    hits.into_iter()
        .map(|(i, hl)| {
            let e = &all[i];
            let mut accessories = vec![];
            if e.pinned {
                accessories.push(acc("Pinned", "accent"));
            }
            accessories.push(acc(ago(e.ts), "muted"));
            let icon = match e.kind.as_str() {
                "image" => e.thumb.clone().or(Some("lucide:image".into())),
                "files" => Some("lucide:files".into()),
                _ => Some("lucide:text".into()),
            };
            let detail = match e.kind.as_str() {
                "text" => e.text.as_ref().map(|t| t.chars().take(20_000).collect()),
                "files" => Some(e.files.join("\n")),
                _ => None,
            };
            Item {
                id: e.id.to_string(),
                title: titles[i].0.clone(),
                subtitle: e.source.clone(),
                icon,
                accessories,
                highlight: hl,
                detail,
                actions: vec![
                    act("paste", "Paste", "Enter"),
                    act("plain", "Paste as Plain Text", "Shift+Enter"),
                    act("copy", "Copy to Clipboard", "Ctrl+C"),
                    act("pin", if e.pinned { "Unpin" } else { "Pin" }, "Ctrl+P"),
                    act("delete", "Delete", "Ctrl+D"),
                ],
                ..Default::default()
            }
        })
        .collect()
}

pub fn detail(id: &str) -> Option<String> {
    let id: u64 = id.parse().ok()?;
    let e = clipboard::entries().into_iter().find(|e| e.id == id)?;
    if e.kind == "image" { clipboard::image_data_url(&e) } else { None }
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    let Ok(n) = id.parse::<u64>() else { return ExecResult::default() };
    let Some(e) = clipboard::entries().into_iter().find(|e| e.id == n) else {
        return ExecResult::refresh(None);
    };
    match action {
        "delete" => {
            clipboard::delete(n);
            ExecResult::refresh(None)
        }
        "pin" => {
            clipboard::toggle_pin(n);
            ExecResult::refresh(None)
        }
        "copy" => {
            if let Some(c) = clipboard::entry_content(&e, false) {
                clipboard::set(&c);
                clipboard::bump(n);
            }
            ExecResult::msg("Copied to clipboard")
        }
        "plain" | "paste" => {
            let plain = action == "plain";
            let content = match clipboard::entry_content(&e, plain) {
                Some(Content::Text(t)) if plain => Content::Text(t),
                Some(c) => c,
                None => return ExecResult::msg("Entry is no longer available"),
            };
            clipboard::bump(n);
            paste::paste_from_popup(content);
            ExecResult::closed()
        }
        _ => ExecResult::default(),
    }
}
