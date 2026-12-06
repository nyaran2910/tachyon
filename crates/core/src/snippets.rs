//! `snippets.json` model and placeholder expansion.
//!
//! Placeholders: `{date}` `{time}` `{datetime}` `{date:%Y/%m/%d}` `{clipboard}` `{cursor}`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct SnippetsFile {
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub snippets: Vec<Snippet>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Snippet {
    /// Stable id (defaults to the keyword or name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// Typing this anywhere expands the snippet (e.g. `;sig`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Snippet {
    pub fn id(&self) -> String {
        self.id
            .clone()
            .or_else(|| self.keyword.clone())
            .unwrap_or_else(|| self.name.clone())
    }
}

pub const DEFAULT_SNIPPETS_JSON: &str = r#"{
  "$schema": "./snippets.schema.json",
  "snippets": [
    { "name": "Today's date", "keyword": ";date", "text": "{date}" },
    { "name": "Current time", "keyword": ";time", "text": "{time}" },
    { "name": "Date and time", "keyword": ";now", "text": "{datetime}" },
    { "name": "Quote clipboard", "keyword": ";quote", "text": "> {clipboard}\n\n{cursor}" },
    { "name": "Shrug", "keyword": ";shrug", "text": "¯\\_(ツ)_/¯" }
  ]
}
"#;

#[derive(Clone, Copy, Debug, Default)]
pub struct DateParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 = Sunday
    pub weekday: u32,
}

pub struct ExpandCtx<'a> {
    pub now: DateParts,
    pub clipboard: Option<&'a str>,
}

#[derive(Debug, PartialEq)]
pub struct Expanded {
    pub text: String,
    /// Move the caret left by this many characters after inserting.
    pub cursor_back: usize,
}

const WD: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WD_JA: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

pub fn strftime(fmt: &str, d: &DateParts) -> String {
    let mut out = String::new();
    let mut it = fmt.chars().peekable();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('Y') => out.push_str(&format!("{:04}", d.year)),
            Some('y') => out.push_str(&format!("{:02}", d.year % 100)),
            Some('m') => out.push_str(&format!("{:02}", d.month)),
            Some('d') => out.push_str(&format!("{:02}", d.day)),
            Some('e') => out.push_str(&d.day.to_string()),
            Some('H') => out.push_str(&format!("{:02}", d.hour)),
            Some('M') => out.push_str(&format!("{:02}", d.minute)),
            Some('S') => out.push_str(&format!("{:02}", d.second)),
            Some('a') => out.push_str(WD[(d.weekday % 7) as usize]),
            Some('J') => out.push_str(WD_JA[(d.weekday % 7) as usize]),
            Some('%') => out.push('%'),
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    out
}

pub fn expand(text: &str, ctx: &ExpandCtx) -> Expanded {
    let mut out = String::new();
    let mut cursor_at: Option<usize> = None;
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let token = &after[..end];
        let (name, arg) = match token.split_once(':') {
            Some((n, a)) => (n, Some(a)),
            None => (token, None),
        };
        match name {
            "date" => out.push_str(&strftime(arg.unwrap_or("%Y-%m-%d"), &ctx.now)),
            "time" => out.push_str(&strftime(arg.unwrap_or("%H:%M"), &ctx.now)),
            "datetime" => out.push_str(&strftime(arg.unwrap_or("%Y-%m-%d %H:%M"), &ctx.now)),
            "clipboard" => out.push_str(ctx.clipboard.unwrap_or("")),
            "cursor" => cursor_at = Some(out.chars().count()),
            _ => {
                out.push('{');
                out.push_str(token);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    let total = out.chars().count();
    Expanded {
        cursor_back: cursor_at.map(|c| total - c).unwrap_or(0),
        text: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands() {
        let now = DateParts {
            year: 2026,
            month: 12,
            day: 6,
            hour: 9,
            minute: 5,
            second: 0,
            weekday: 0,
        };
        let e = expand(
            "> {clipboard}\n\n{cursor}!",
            &ExpandCtx {
                now,
                clipboard: Some("hi"),
            },
        );
        assert_eq!(e.text, "> hi\n\n!");
        assert_eq!(e.cursor_back, 1);
        let e = expand("{date:%Y/%m/%d}({date:%J}) {time}", &ExpandCtx { now, clipboard: None });
        assert_eq!(e.text, "2026/12/06(日) 09:05");
        let f: SnippetsFile = serde_json::from_str(DEFAULT_SNIPPETS_JSON).unwrap();
        assert_eq!(f.snippets.len(), 5);
    }
}
