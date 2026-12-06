//! Folder launcher: a background index of folders under the configured roots
//! (user profile, drives, WSL paths), searched fzf-style in parallel.

use super::{ExecResult, Item, act};
use crate::state::APP;
use crate::{launch, paths, popup};
use parking_lot::{Mutex, RwLock};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tachyon_core::fuzzy;

static INDEX: RwLock<Vec<String>> = RwLock::new(Vec::new());
static INDEXING: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn cache_file() -> std::path::PathBuf {
    paths::data_dir().join("folders.idx")
}
fn history_file() -> std::path::PathBuf {
    paths::data_dir().join("folder-history.json")
}

pub fn start_indexer() {
    if let Ok(s) = std::fs::read_to_string(cache_file()) {
        *INDEX.write() = s.lines().map(|l| l.to_string()).collect();
    }
    if let Ok(s) = std::fs::read_to_string(history_file()) {
        *HISTORY.lock() = serde_json::from_str(&s).unwrap_or_default();
    }
    std::thread::Builder::new()
        .name("tachyon-folder-index".into())
        .spawn(|| {
            let mut last_gen = u64::MAX;
            let mut last_run = Instant::now() - Duration::from_secs(1 << 20);
            loop {
                let generation = GENERATION.load(Ordering::SeqCst);
                let every = Duration::from_secs(APP.config.load().tools.folders.reindex_minutes.max(1) * 60);
                if generation != last_gen || last_run.elapsed() >= every {
                    last_gen = generation;
                    build();
                    last_run = Instant::now();
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        })
        .ok();
}

/// Config changed: rebuild soon.
pub fn invalidate() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

fn build() {
    INDEXING.store(true, Ordering::SeqCst);
    let t = Instant::now();
    let cfg = APP.config.load();
    let f = &cfg.tools.folders;
    let exclude: Vec<String> = f.exclude.iter().map(|s| s.to_lowercase()).collect();
    let roots: Vec<(String, usize)> = f
        .roots
        .iter()
        .filter(|r| r.enabled)
        .map(|r| (paths::expand_env(&r.path), r.max_depth.max(1)))
        .collect();
    let mut all: Vec<String> = roots
        .par_iter()
        .flat_map_iter(|(root, depth)| {
            walkdir::WalkDir::new(root)
                .max_depth(*depth)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| {
                    if e.depth() == 0 {
                        return true;
                    }
                    if !e.file_type().is_dir() {
                        return false;
                    }
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    !exclude.iter().any(|x| *x == n) && !n.starts_with('.') || n == ".config"
                })
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_dir())
                .map(|e| e.path().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .into_iter()
        })
        .collect();
    all.sort_by_key(|p| p.len());
    all.dedup();
    let n = all.len();
    let _ = std::fs::write(cache_file(), all.join("\n"));
    *INDEX.write() = all;
    INDEXING.store(false, Ordering::SeqCst);
    tracing::info!("folder index: {n} folders in {:?}", t.elapsed());
}

fn name_of(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    t.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(t).to_string()
}

fn item(path: &str, hl: Vec<u32>) -> Item {
    Item {
        id: path.to_string(),
        title: name_of(path),
        subtitle: Some(path.to_string()),
        icon: Some(if path.starts_with("\\\\wsl") {
            "lucide:terminal-square".into()
        } else {
            "lucide:folder".into()
        }),
        highlight: hl,
        highlight_subtitle: true,
        actions: vec![
            act("open", "Open in Explorer", "Enter"),
            act("terminal", "Open in Terminal", "Ctrl+Enter"),
            act("code", "Open in VS Code", "Ctrl+O"),
            act("copy", "Copy Path", "Ctrl+C"),
        ],
        ..Default::default()
    }
}

pub fn query(q: &str, limit: usize) -> (Vec<Item>, Option<String>) {
    let idx = INDEX.read();
    let status = if INDEXING.load(Ordering::SeqCst) {
        format!("Indexing… {} folders", idx.len())
    } else {
        format!("{} folders indexed", idx.len())
    };
    if q.trim().is_empty() {
        let h = HISTORY.lock();
        let mut items: Vec<Item> = h.iter().take(limit).map(|p| item(p, vec![])).collect();
        for it in items.iter_mut() {
            it.section = Some("Recent".into());
        }
        return (items, Some(status));
    }
    let hits = fuzzy::rank(&idx, |s| s.as_str(), q, limit, true);
    (hits.into_iter().map(|h| item(&idx[h.index], h.indices)).collect(), Some(status))
}

fn remember(path: &str) {
    let mut h = HISTORY.lock();
    h.retain(|p| p != path);
    h.insert(0, path.to_string());
    h.truncate(30);
    let _ = std::fs::write(history_file(), serde_json::to_string(&*h).unwrap_or_default());
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    match action {
        "copy" => super::copy(id),
        "terminal" => {
            popup::hide(false);
            remember(id);
            let r = launch::run("wt.exe", &["-d".into(), id.into()], None, false);
            ExecResult {
                close: true,
                message: r.err(),
                ..Default::default()
            }
        }
        "code" => {
            popup::hide(false);
            remember(id);
            let code = paths::expand_env("%LOCALAPPDATA%\\Programs\\Microsoft VS Code\\Code.exe");
            let exe = if std::path::Path::new(&code).exists() {
                code
            } else {
                "code".into()
            };
            let r = launch::run(&exe, &[id.into()], None, false);
            ExecResult {
                close: true,
                message: r.err(),
                ..Default::default()
            }
        }
        _ => {
            popup::hide(false);
            remember(id);
            let r = launch::run("explorer.exe", &[id.into()], None, false);
            ExecResult {
                close: true,
                message: r.err(),
                ..Default::default()
            }
        }
    }
}
