//! Snippet launcher.

use super::{ExecResult, Item, acc, act};
use crate::paste;
use crate::state::APP;
use tachyon_core::fuzzy;

pub fn query(q: &str, limit: usize) -> Vec<Item> {
    let snippets = APP.snippets.load();
    let keys: Vec<(String, String)> = snippets
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                format!(
                    "{} {} {}",
                    s.keyword.clone().unwrap_or_default(),
                    s.tags.join(" "),
                    s.text.chars().take(500).collect::<String>()
                ),
            )
        })
        .collect();
    let hits = fuzzy::rank_multi(&keys, |k| (k.0.as_str(), k.1.as_str()), q, limit);
    hits.into_iter()
        .map(|h| {
            let s = &snippets[h.index];
            let mut accessories = vec![];
            if let Some(k) = &s.keyword {
                accessories.push(acc(k.clone(), "accent"));
            }
            for t in &s.tags {
                accessories.push(acc(t.clone(), "muted"));
            }
            Item {
                id: s.id(),
                title: s.name.clone(),
                subtitle: Some(s.text.lines().next().unwrap_or("").chars().take(120).collect()),
                icon: Some("lucide:text-cursor-input".into()),
                accessories,
                highlight: h.indices,
                detail: Some(paste::expanded_text(&s.id()).unwrap_or_else(|| s.text.clone())),
                actions: vec![act("paste", "Paste", "Enter"), act("copy", "Copy to Clipboard", "Ctrl+C")],
                ..Default::default()
            }
        })
        .collect()
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    match action {
        "copy" => match paste::expanded_text(id) {
            Some(t) => super::copy(&t),
            None => ExecResult::msg("Snippet not found"),
        },
        _ => {
            paste::insert_snippet(id, true);
            ExecResult::closed()
        }
    }
}
