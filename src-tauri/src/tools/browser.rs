//! Browser launcher: bookmarks + reading list of a Chromium browser (Brave by
//! default). Falls back to a web search when nothing matches.

use super::{ExecResult, Item, acc, act};
use crate::state::APP;
use crate::{launch, paths, popup};
use parking_lot::Mutex;
use serde_json::Value;
use std::path::PathBuf;
use std::time::SystemTime;
use tachyon_core::fuzzy;

#[derive(Clone, Debug)]
struct Entry {
    title: String,
    url: String,
    folder: String,
    reading: bool,
    added: u64,
}

struct Cache {
    key: String,
    entries: Vec<Entry>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn user_data(browser: &str) -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let rel = match browser.to_lowercase().as_str() {
        "chrome" => "Google\\Chrome\\User Data",
        "edge" => "Microsoft\\Edge\\User Data",
        "vivaldi" => "Vivaldi\\User Data",
        "chromium" => "Chromium\\User Data",
        _ => "BraveSoftware\\Brave-Browser\\User Data",
    };
    PathBuf::from(local).join(rel)
}

fn exe_path(browser: &str) -> Option<String> {
    let rel = match browser.to_lowercase().as_str() {
        "chrome" => "Google\\Chrome\\Application\\chrome.exe",
        "edge" => "Microsoft\\Edge\\Application\\msedge.exe",
        "vivaldi" => "Vivaldi\\Application\\vivaldi.exe",
        "chromium" => "Chromium\\Application\\chrome.exe",
        _ => "BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    };
    for base in ["%ProgramFiles%", "%ProgramFiles(x86)%", "%LOCALAPPDATA%"] {
        let p = format!("{}\\{rel}", paths::expand_env(base));
        if std::path::Path::new(&p).exists() {
            return Some(p);
        }
    }
    None
}

fn mtime(p: &std::path::Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn walk(node: &Value, folder: &str, out: &mut Vec<Entry>) {
    match node.get("type").and_then(|t| t.as_str()) {
        Some("url") => {
            let added = node
                .get("date_added")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            out.push(Entry {
                title: node.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                url: node.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                folder: folder.to_string(),
                reading: false,
                added,
            });
        }
        Some("folder") => {
            let name = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let path = if folder.is_empty() {
                name.to_string()
            } else {
                format!("{folder} / {name}")
            };
            if let Some(ch) = node.get("children").and_then(|c| c.as_array()) {
                for c in ch {
                    walk(c, &path, out);
                }
            }
        }
        _ => {}
    }
}

fn bookmarks(profile_dir: &std::path::Path) -> Vec<Entry> {
    let mut out = vec![];
    let Ok(s) = std::fs::read_to_string(profile_dir.join("Bookmarks")) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<Value>(&s) else { return out };
    if let Some(roots) = v.get("roots").and_then(|r| r.as_object()) {
        for (_, node) in roots {
            walk(node, "", &mut out);
        }
    }
    out
}

/// Minimal protobuf reader: (field number, bytes) for length-delimited fields.
fn proto_strings(mut b: &[u8]) -> Vec<(u64, Vec<u8>)> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let (&byte, rest) = b.split_first()?;
            *b = rest;
            v |= ((byte & 0x7f) as u64) << (7 * i);
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = vec![];
    while !b.is_empty() {
        let Some(key) = varint(&mut b) else { break };
        let (field, wt) = (key >> 3, key & 7);
        match wt {
            0 => {
                if varint(&mut b).is_none() {
                    break;
                }
            }
            1 => {
                if b.len() < 8 {
                    break;
                }
                b = &b[8..];
            }
            2 => {
                let Some(len) = varint(&mut b) else { break };
                let len = len as usize;
                if b.len() < len {
                    break;
                }
                out.push((field, b[..len].to_vec()));
                b = &b[len..];
            }
            5 => {
                if b.len() < 4 {
                    break;
                }
                b = &b[4..];
            }
            _ => break,
        }
    }
    out
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_file() && e.file_name() != "LOCK" {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Chromium keeps the reading list in the sync LevelDB (keys `reading_list-dt-*`).
fn reading_list(profile_dir: &std::path::Path) -> Vec<Entry> {
    let src = profile_dir.join("Sync Data").join("LevelDB");
    if !src.exists() {
        return vec![];
    }
    let tmp = paths::data_dir().join("tmp-readinglist");
    if let Err(e) = copy_dir(&src, &tmp) {
        tracing::debug!("reading list copy failed: {e}");
        return vec![];
    }
    let mut out = vec![];
    let opts = rusty_leveldb::Options {
        create_if_missing: false,
        ..Default::default()
    };
    match rusty_leveldb::DB::open(&tmp, opts) {
        Ok(mut db) => {
            if let Ok(mut it) = db.new_iter() {
                use rusty_leveldb::LdbIterator;
                while let Some((k, v)) = it.next() {
                    let key = String::from_utf8_lossy(&k);
                    if !(key.starts_with("reading_list") && key.contains("-dt-")) {
                        continue;
                    }
                    let fields = proto_strings(&v);
                    let get = |n: u64| {
                        fields
                            .iter()
                            .find(|(f, _)| *f == n)
                            .map(|(_, b)| String::from_utf8_lossy(b).to_string())
                    };
                    let url = get(3)
                        .filter(|u| u.starts_with("http"))
                        .or_else(|| get(1).filter(|u| u.starts_with("http")));
                    if let Some(url) = url {
                        let title = get(2).unwrap_or_else(|| url.clone());
                        out.push(Entry {
                            title,
                            url,
                            folder: "Reading List".into(),
                            reading: true,
                            added: u64::MAX,
                        });
                    }
                }
            }
        }
        Err(e) => tracing::debug!("reading list open failed: {e:?}"),
    }
    let _ = std::fs::remove_dir_all(&tmp);
    out
}

fn entries() -> Vec<Entry> {
    let cfg = APP.config.load();
    let b = &cfg.tools.browser;
    let dir = user_data(&b.browser).join(&b.profile);
    let want_rl = b.sources.iter().any(|s| s == "readingList");
    let want_bm = b.sources.iter().any(|s| s == "bookmarks");
    let key = format!(
        "{}|{}|{}|{}",
        dir.display(),
        mtime(&dir.join("Bookmarks")),
        mtime(&dir.join("Sync Data").join("LevelDB")),
        b.sources.join(",")
    );
    let mut c = CACHE.lock();
    if let Some(cache) = c.as_ref() {
        if cache.key == key {
            return cache.entries.clone();
        }
    }
    let mut v = vec![];
    if want_rl {
        v.extend(reading_list(&dir));
    }
    if want_bm {
        let mut bm = bookmarks(&dir);
        bm.sort_by(|a, b| b.added.cmp(&a.added));
        v.extend(bm);
    }
    *c = Some(Cache { key, entries: v.clone() });
    v
}

pub fn query(q: &str, limit: usize) -> (Vec<Item>, Option<String>) {
    let all = entries();
    let n_rl = all.iter().filter(|e| e.reading).count();
    let status = format!("{} bookmarks · {} reading list", all.len() - n_rl, n_rl);
    let hits = fuzzy::rank_multi(&all, |e| (e.title.as_str(), e.url.as_str()), q, limit);
    let mut items: Vec<Item> = hits
        .into_iter()
        .map(|h| {
            let e = &all[h.index];
            Item {
                id: format!("url:{}", e.url),
                title: if e.title.is_empty() { e.url.clone() } else { e.title.clone() },
                subtitle: Some(e.url.clone()),
                icon: Some(if e.reading {
                    "lucide:book-open".into()
                } else {
                    "lucide:bookmark".into()
                }),
                accessories: if e.folder.is_empty() {
                    vec![]
                } else {
                    vec![acc(e.folder.clone(), if e.reading { "accent" } else { "muted" })]
                },
                highlight: h.indices,
                actions: vec![
                    act("open", "Open", "Enter"),
                    act("default", "Open in Default Browser", "Ctrl+Enter"),
                    act("copy", "Copy URL", "Ctrl+C"),
                ],
                ..Default::default()
            }
        })
        .collect();
    if !q.trim().is_empty() {
        let looks_url = q.contains('.') && !q.contains(' ');
        items.push(Item {
            id: format!("search:{q}"),
            title: if looks_url {
                format!("Open “{q}”")
            } else {
                format!("Search “{q}”")
            },
            subtitle: Some(if looks_url { "Open as URL".into() } else { "Web search".into() }),
            icon: Some("lucide:search".into()),
            actions: vec![act("open", if looks_url { "Open" } else { "Search" }, "Enter")],
            ..Default::default()
        });
    }
    (items, Some(status))
}

fn open_url(url: &str, default_browser: bool) -> Result<(), String> {
    let cfg = APP.config.load();
    if !default_browser {
        if let Some(exe) = exe_path(&cfg.tools.browser.browser) {
            return launch::run(&exe, &[url.to_string()], None, false);
        }
    }
    launch::open(url)
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    let url = if let Some(u) = id.strip_prefix("url:") {
        u.to_string()
    } else if let Some(q) = id.strip_prefix("search:") {
        if q.contains('.') && !q.contains(' ') {
            if q.starts_with("http") {
                q.to_string()
            } else {
                format!("https://{q}")
            }
        } else {
            APP.config
                .load()
                .tools
                .browser
                .fallback_search_url
                .replace("{query}", &urlencoding::encode(q))
        }
    } else {
        return ExecResult::default();
    };
    if action == "copy" {
        return super::copy(&url);
    }
    popup::hide(false);
    let r = open_url(&url, action == "default");
    ExecResult {
        close: true,
        message: r.err(),
        ..Default::default()
    }
}
