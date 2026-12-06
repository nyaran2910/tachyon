//! fzf-style fuzzy ranking on top of `nucleo-matcher` (the matcher used by Helix).
//! Large candidate lists are scored in parallel with rayon.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;

#[derive(Clone, Debug)]
pub struct Hit {
    pub index: usize,
    pub score: u32,
    /// Matched char indices in the haystack (for highlighting).
    pub indices: Vec<u32>,
}

fn matcher(path_mode: bool) -> Matcher {
    let cfg = if path_mode {
        Config::DEFAULT.match_paths()
    } else {
        Config::DEFAULT
    };
    Matcher::new(cfg)
}

/// Rank `items` by `query`. Empty query keeps the original order.
/// `key` returns the text to match. Returns at most `limit` hits, best first.
pub fn rank<T: Sync>(items: &[T], key: impl Fn(&T) -> &str + Sync, query: &str, limit: usize, path_mode: bool) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return (0..items.len().min(limit))
            .map(|i| Hit {
                index: i,
                score: 0,
                indices: vec![],
            })
            .collect();
    }
    let pattern = Pattern::parse(q, CaseMatching::Smart, Normalization::Smart);
    let chunk = 4096;
    let mut scored: Vec<(usize, u32)> = items
        .par_chunks(chunk)
        .enumerate()
        .flat_map_iter(|(ci, slice)| {
            let mut m = matcher(path_mode);
            let mut buf = Vec::new();
            let mut out = Vec::new();
            for (i, it) in slice.iter().enumerate() {
                let hay = Utf32Str::new(key(it), &mut buf);
                if let Some(s) = pattern.score(hay, &mut m) {
                    out.push((ci * chunk + i, s));
                }
            }
            out.into_iter()
        })
        .collect();
    scored.par_sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.truncate(limit);
    let mut m = matcher(path_mode);
    let mut buf = Vec::new();
    scored
        .into_iter()
        .map(|(index, score)| {
            let mut indices = Vec::new();
            let hay = Utf32Str::new(key(&items[index]), &mut buf);
            pattern.indices(hay, &mut m, &mut indices);
            indices.sort_unstable();
            indices.dedup();
            Hit { index, score, indices }
        })
        .collect()
}

/// Rank by several fields (e.g. title and keywords); highlight uses the first field.
pub fn rank_multi<T: Sync>(items: &[T], fields: impl Fn(&T) -> (&str, &str) + Sync, query: &str, limit: usize) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return (0..items.len().min(limit))
            .map(|i| Hit {
                index: i,
                score: 0,
                indices: vec![],
            })
            .collect();
    }
    let pattern = Pattern::parse(q, CaseMatching::Smart, Normalization::Smart);
    let mut m = matcher(false);
    let mut buf = Vec::new();
    let mut scored: Vec<(usize, u32, Vec<u32>)> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let (primary, extra) = fields(it);
        let s1 = pattern.score(Utf32Str::new(primary, &mut buf), &mut m);
        let s2 = if extra.is_empty() {
            None
        } else {
            pattern.score(Utf32Str::new(extra, &mut buf), &mut m)
        };
        let best = match (s1, s2) {
            (Some(a), Some(b)) => Some(a.max(b.saturating_sub(10))),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b.saturating_sub(10)),
            (None, None) => None,
        };
        if let Some(score) = best {
            let mut idx = Vec::new();
            if s1.is_some() {
                pattern.indices(Utf32Str::new(primary, &mut buf), &mut m, &mut idx);
                idx.sort_unstable();
                idx.dedup();
            }
            scored.push((i, score, idx));
        }
    }
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.truncate(limit);
    scored
        .into_iter()
        .map(|(index, score, indices)| Hit { index, score, indices })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks() {
        let items = vec!["Visual Studio Code", "Brave Browser", "Windows Terminal", "Calculator"];
        let hits = rank(&items, |s| s, "vsc", 10, false);
        assert_eq!(items[hits[0].index], "Visual Studio Code");
        assert!(!hits[0].indices.is_empty());
        let hits = rank(&items, |s| s, "", 2, false);
        assert_eq!(hits.len(), 2);
        let big: Vec<String> = (0..20000).map(|i| format!("C:\\Users\\me\\dir{i}\\project")).collect();
        let hits = rank(&big, |s| s.as_str(), "dir19999", 5, true);
        assert_eq!(big[hits[0].index], "C:\\Users\\me\\dir19999\\project");
    }
}
