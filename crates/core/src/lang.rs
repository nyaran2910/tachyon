//! Language detection for the translator and the priority-list target choice.
//!
//! Rules (script based, no network):
//!   * any kana                                  -> ja
//!   * mostly Hangul                             -> ko
//!   * Han only, with Chinese-only characters    -> zh
//!   * Han only otherwise: ja if `ja` ranks above `zh` in the priority list
//!     (or zh is absent), else zh                -> prevents 漢字 being read as Chinese
//!   * Cyrillic / Thai / Arabic / Greek / Hebrew  -> ru / th / ar / el / he
//!   * otherwise unknown (ask the translation API to detect)

/// Characters that appear in Chinese text but (practically) never in Japanese.
const ZH_ONLY: &str =
    "们這这说說个吗嗎呢吧你妳她很谁怎么麼哪给还过发对现动东车长门问间关开见电话语习书买卖风飞马鸟鱼钱银铁错听觉认让请谢们啊嘛咱俩喔哦";

#[derive(Debug, Default, Clone, Copy)]
struct Counts {
    kana: usize,
    hangul: usize,
    han: usize,
    zh_only: usize,
    latin: usize,
    cyrillic: usize,
    thai: usize,
    arabic: usize,
    greek: usize,
    hebrew: usize,
}

fn count(text: &str) -> Counts {
    let mut c = Counts::default();
    for ch in text.chars() {
        let u = ch as u32;
        match u {
            0x3040..=0x309F | 0x30A0..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => c.kana += 1,
            0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => c.hangul += 1,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF => {
                c.han += 1;
                if ZH_ONLY.contains(ch) {
                    c.zh_only += 1;
                }
            }
            0x0400..=0x04FF => c.cyrillic += 1,
            0x0E00..=0x0E7F => c.thai += 1,
            0x0600..=0x06FF => c.arabic += 1,
            0x0370..=0x03FF => c.greek += 1,
            0x0590..=0x05FF => c.hebrew += 1,
            _ if ch.is_ascii_alphabetic() || (0x00C0..=0x024F).contains(&u) => c.latin += 1,
            _ => {}
        }
    }
    c
}

fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

fn rank(priority: &[String], lang: &str) -> Option<usize> {
    priority.iter().position(|p| base(p).eq_ignore_ascii_case(base(lang)))
}

/// Detect the source language locally. `None` = let the API decide.
pub fn detect(text: &str, priority: &[String]) -> Option<String> {
    let c = count(text);
    if c.kana > 0 {
        return Some("ja".into());
    }
    let letters = c.hangul + c.han + c.latin + c.cyrillic + c.thai + c.arabic + c.greek + c.hebrew;
    if letters == 0 {
        return None;
    }
    if c.hangul * 2 >= letters {
        return Some("ko".into());
    }
    if c.han > 0 && c.han * 2 >= letters {
        if c.zh_only > 0 {
            return Some("zh-CN".into());
        }
        let ja = rank(priority, "ja");
        let zh = rank(priority, "zh");
        return match (ja, zh) {
            (Some(j), Some(z)) if z < j => Some("zh-CN".into()),
            (Some(_), _) => Some("ja".into()),
            (None, Some(_)) => Some("zh-CN".into()),
            (None, None) => None,
        };
    }
    let scripts = [
        (c.cyrillic, "ru"),
        (c.thai, "th"),
        (c.arabic, "ar"),
        (c.greek, "el"),
        (c.hebrew, "he"),
    ];
    for (n, code) in scripts {
        if n * 2 >= letters {
            return Some(code.into());
        }
    }
    None
}

/// First priority language that differs from the source.
pub fn target_for(source: &str, priority: &[String]) -> String {
    priority
        .iter()
        .find(|p| !base(p).eq_ignore_ascii_case(base(source)))
        .cloned()
        .or_else(|| priority.first().cloned())
        .unwrap_or_else(|| "en".into())
}

pub fn same_lang(a: &str, b: &str) -> bool {
    base(a).eq_ignore_ascii_case(base(b))
}

/// Display names for common languages (UI is English).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("ja", "Japanese"),
    ("en", "English"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("ko", "Korean"),
    ("fr", "French"),
    ("de", "German"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("vi", "Vietnamese"),
    ("th", "Thai"),
    ("id", "Indonesian"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("el", "Greek"),
    ("he", "Hebrew"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn detection_and_targets() {
        let pri = p(&["ja", "en"]);
        assert_eq!(detect("こんにちは", &pri).as_deref(), Some("ja"));
        assert_eq!(detect("東京大学", &pri).as_deref(), Some("ja"), "kanji-only Japanese");
        assert_eq!(detect("我爱你，你好吗", &pri).as_deref(), Some("zh-CN"));
        assert_eq!(detect("안녕하세요", &pri).as_deref(), Some("ko"));
        assert_eq!(detect("hello world", &pri), None);
        assert_eq!(target_for("ko", &pri), "ja");
        assert_eq!(target_for("ja", &pri), "en");
        assert_eq!(target_for("en", &pri), "ja");
        assert_eq!(detect("東京大学", &p(&["zh-CN", "ja"])).as_deref(), Some("zh-CN"));
    }
}
