//! File locations. Overridable with TACHYON_CONFIG_DIR / TACHYON_DATA_DIR (tests, portable use).

use std::path::PathBuf;

fn env_dir(var: &str, fallback_var: &str) -> PathBuf {
    if let Ok(p) = std::env::var(var) {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var(fallback_var).unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Tachyon")
}

/// `%APPDATA%\Tachyon` — config.json, snippets.json, schemas.
pub fn config_dir() -> PathBuf {
    env_dir("TACHYON_CONFIG_DIR", "APPDATA")
}

/// `%LOCALAPPDATA%\Tachyon` — logs, caches, clipboard history.
pub fn data_dir() -> PathBuf {
    env_dir("TACHYON_DATA_DIR", "LOCALAPPDATA")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn snippets_file() -> PathBuf {
    config_dir().join("snippets.json")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn ensure_dirs() {
    for d in [config_dir(), data_dir(), log_dir(), data_dir().join("clipboard")] {
        let _ = std::fs::create_dir_all(d);
    }
}

/// Expand `%VAR%` references and a leading `~`.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(j) = after.find('%') {
            let name = &after[..j];
            match std::env::var(name) {
                Ok(v) if !name.is_empty() => out.push_str(&v),
                _ => {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
            }
            rest = &after[j + 1..];
        } else {
            out.push_str(&rest[i..]);
            rest = "";
        }
    }
    out.push_str(rest);
    if let Some(stripped) = out.strip_prefix('~') {
        if let Ok(home) = std::env::var("USERPROFILE") {
            return format!("{home}{stripped}");
        }
    }
    out
}

/// Atomic write: temp file + rename.
pub fn write_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}
