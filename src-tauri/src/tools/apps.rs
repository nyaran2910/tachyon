//! Application launcher: everything in shell:AppsFolder (Start menu shortcuts
//! and Store/UWP apps), ranked fuzzily with a launch-frequency boost.

use super::{ExecResult, Item, act};
use crate::state::APP;
use crate::{launch, paths, popup, win};
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tachyon_core::fuzzy;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub parsing: String,
}

static APPS: RwLock<Vec<App>> = RwLock::new(Vec::new());
static LOADED: Mutex<Option<Instant>> = Mutex::new(None);
static USAGE: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn usage_file() -> std::path::PathBuf {
    paths::data_dir().join("app-usage.json")
}

fn usage() -> HashMap<String, u32> {
    let mut u = USAGE.lock();
    if u.is_none() {
        *u = Some(
            std::fs::read_to_string(usage_file())
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
        );
    }
    u.clone().unwrap_or_default()
}

fn bump_usage(key: &str) {
    let mut u = USAGE.lock();
    let map = u.get_or_insert_with(HashMap::new);
    *map.entry(key.to_string()).or_insert(0) += 1;
    let _ = std::fs::write(usage_file(), serde_json::to_string(map).unwrap_or_default());
}

fn enumerate() -> Vec<App> {
    win::with_com(|| unsafe {
        let mut out = vec![];
        let folder = match SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!("AppsFolder: {e}");
                return out;
            }
        };
        let en = match folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("AppsFolder enum: {e}");
                return out;
            }
        };
        loop {
            let mut items = [None];
            let mut fetched = 0u32;
            let r = en.Next(&mut items, Some(&mut fetched));
            if fetched == 0 {
                if let Err(e) = r {
                    tracing::warn!("AppsFolder next: {e}");
                }
                break;
            }
            let Some(item) = items[0].take() else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            });
            let parsing = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            });
            if let (Some(name), Some(parsing)) = (name, parsing) {
                if !name.is_empty() && !parsing.is_empty() {
                    out.push(App { name, parsing });
                }
            }
        }
        out
    })
    .unwrap_or_default()
}

/// (Re)load the app list if older than a minute.
pub fn refresh(force: bool) {
    {
        let l = LOADED.lock();
        if !force {
            if let Some(t) = *l {
                if t.elapsed() < Duration::from_secs(60) {
                    return;
                }
            }
        }
    }
    let cfg = APP.config.load();
    let mut apps: Vec<App> = enumerate()
        .into_iter()
        .filter(|a| !cfg.tools.apps.exclude.iter().any(|p| super::glob_match(p, &a.name)))
        .collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.name == b.name && a.parsing == b.parsing);
    tracing::info!("apps indexed: {}", apps.len());
    *APPS.write() = apps;
    *LOADED.lock() = Some(Instant::now());
}

pub fn query(q: &str, limit: usize) -> Vec<Item> {
    if APPS.read().is_empty() {
        refresh(true);
    } else {
        std::thread::spawn(|| refresh(false));
    }
    let apps = APPS.read();
    let use_map = usage();
    let mut ranked: Vec<(usize, i64, Vec<u32>)> = if q.trim().is_empty() {
        let mut v: Vec<(usize, i64, Vec<u32>)> = apps
            .iter()
            .enumerate()
            .map(|(i, a)| (i, *use_map.get(&a.parsing).unwrap_or(&0) as i64, vec![]))
            .collect();
        v.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(apps[a.0].name.to_lowercase().cmp(&apps[b.0].name.to_lowercase()))
        });
        v
    } else {
        let hits = fuzzy::rank_multi(&apps, |a| (a.name.as_str(), a.parsing.as_str()), q, limit * 2);
        let mut v: Vec<(usize, i64, Vec<u32>)> = hits
            .into_iter()
            .map(|h| {
                let boost = (*use_map.get(&apps[h.index].parsing).unwrap_or(&0) as i64 * 6).min(60);
                (h.index, h.score as i64 + boost, h.indices)
            })
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    };
    ranked.truncate(limit);
    ranked
        .into_iter()
        .map(|(i, _, hl)| {
            let a = &apps[i];
            let kind = if a.parsing.contains('!') { "Store app" } else { "Application" };
            Item {
                id: a.parsing.clone(),
                title: a.name.clone(),
                subtitle: Some(kind.into()),
                icon_key: Some(format!("shell:AppsFolder\\{}", a.parsing)),
                highlight: hl,
                actions: vec![
                    act("open", "Open", "Enter"),
                    act("admin", "Run as Administrator", "Ctrl+Shift+Enter"),
                    act("copy", "Copy Name", "Ctrl+C"),
                ],
                ..Default::default()
            }
        })
        .collect()
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    match action {
        "copy" => {
            let name = APPS
                .read()
                .iter()
                .find(|a| a.parsing == id)
                .map(|a| a.name.clone())
                .unwrap_or_default();
            super::copy(&name)
        }
        "open" | "admin" => {
            popup::hide(false);
            bump_usage(id);
            match launch::launch_app(id, action == "admin") {
                Ok(()) => ExecResult::closed(),
                Err(e) => ExecResult {
                    close: true,
                    message: Some(e),
                    ..Default::default()
                },
            }
        }
        _ => ExecResult::default(),
    }
}
