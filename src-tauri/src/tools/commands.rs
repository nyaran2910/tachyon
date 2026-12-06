//! Command palette: every built-in action, with its bound shortcut shown.

use super::{ExecResult, Item, acc, act};
use crate::popup;
use crate::state::{APP, run_action};
use std::collections::HashMap;
use tachyon_core::commands::{CommandDef, catalog};
use tachyon_core::engine::Output;
use tachyon_core::fuzzy;

fn icon_for(cat: &str) -> &'static str {
    match cat {
        "Window" => "lucide:app-window",
        "Desktop" => "lucide:layout-grid",
        "Launcher" => "lucide:search",
        "Tachyon" => "lucide:zap",
        _ => "lucide:power",
    }
}

/// Compare actions ignoring options that don't change what they are (cycle).
fn key_of(a: &tachyon_core::Action) -> String {
    match a {
        tachyon_core::Action::WindowSnap { layout, .. } => format!("snap:{layout}"),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn shortcuts() -> HashMap<String, String> {
    let c = APP.compiled.load();
    let mut m = HashMap::new();
    if let Some(base) = c.layers.first() {
        for list in base.hotkeys.values() {
            for r in list {
                if let Output::Action(a) = &r.out {
                    m.entry(key_of(a)).or_insert_with(|| r.trigger.to_string());
                }
            }
        }
    }
    m
}

fn defs() -> Vec<CommandDef> {
    let n = APP.config.load().virtual_desktops.count.max(1);
    catalog(n)
}

pub fn query(q: &str, limit: usize) -> Vec<Item> {
    let all = defs();
    let sc = shortcuts();
    let hits = fuzzy::rank_multi(&all, |c| (c.title.as_str(), c.keywords.as_str()), q, limit);
    hits.into_iter()
        .map(|h| {
            let c = &all[h.index];
            let mut accessories = vec![];
            if let Some(s) = sc.get(&key_of(&c.action)) {
                accessories.push(acc(s.clone(), "muted"));
            }
            accessories.push(acc(c.category, "default"));
            Item {
                id: c.id.clone(),
                title: c.title.clone(),
                icon: Some(icon_for(c.category).into()),
                accessories,
                highlight: h.indices,
                actions: vec![act("run", "Run Command", "Enter")],
                ..Default::default()
            }
        })
        .collect()
}

pub fn execute(id: &str, _action: &str) -> ExecResult {
    let Some(c) = defs().into_iter().find(|c| c.id == id) else {
        return ExecResult::msg("Unknown command");
    };
    // tools open their own popup; everything else acts on the previous window
    if !matches!(c.action, tachyon_core::Action::ToolOpen { .. }) {
        popup::hide_and_settle();
    } else {
        popup::hide(false);
    }
    run_action(c.action);
    ExecResult::closed()
}
