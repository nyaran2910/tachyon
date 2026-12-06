//! Google Translate with the priority-language rule:
//! the text goes into the first language of `priorityLanguages` that is not
//! the source language. Kanji-only Japanese is treated as Japanese when `ja`
//! is in the list (see tachyon_core::lang).

use crate::state::APP;
use serde::Serialize;
use serde_json::Value;
use std::sync::LazyLock;
use tachyon_core::lang;

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Tachyon/0.1")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_default()
});

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub text: String,
    pub source: String,
    pub target: String,
    /// How the source was decided: local | api | manual
    pub detected_by: String,
}

async fn google_free(text: &str, sl: &str, tl: &str) -> Result<(String, String), String> {
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&dt=t&dj=1&sl={}&tl={}&q={}",
        urlencoding::encode(sl),
        urlencoding::encode(tl),
        urlencoding::encode(text)
    );
    let v: Value = CLIENT
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let out: String = v
        .get("sentences")
        .and_then(|s| s.as_array())
        .map(|arr| arr.iter().filter_map(|s| s.get("trans").and_then(|t| t.as_str())).collect())
        .unwrap_or_default();
    let src = v.get("src").and_then(|s| s.as_str()).unwrap_or(sl).to_string();
    Ok((out, src))
}

async fn google_cloud(key: &str, text: &str, sl: Option<&str>, tl: &str) -> Result<(String, String), String> {
    let mut body = serde_json::json!({ "q": text, "target": tl, "format": "text" });
    if let Some(s) = sl {
        body["source"] = Value::String(s.to_string());
    }
    let url = format!(
        "https://translation.googleapis.com/language/translate/v2?key={}",
        urlencoding::encode(key)
    );
    let v: Value = CLIENT
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(err) = v.get("error") {
        return Err(err.get("message").and_then(|m| m.as_str()).unwrap_or("API error").to_string());
    }
    let t = &v["data"]["translations"][0];
    let out = t["translatedText"].as_str().unwrap_or("").to_string();
    let src = t["detectedSourceLanguage"].as_str().or(sl).unwrap_or("").to_string();
    Ok((out, src))
}

async fn call(text: &str, sl: Option<&str>, tl: &str) -> Result<(String, String), String> {
    let cfg = APP.config.load();
    let t = &cfg.tools.translate;
    if t.provider == "googleCloud" {
        let key = t
            .api_key
            .clone()
            .filter(|k| !k.is_empty())
            .ok_or("googleCloud provider needs tools.translate.apiKey")?;
        google_cloud(&key, text, sl, tl).await
    } else {
        google_free(text, sl.unwrap_or("auto"), tl).await
    }
}

pub async fn translate(text: String, from: Option<String>, to: Option<String>) -> Result<Translation, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(Translation {
            text: String::new(),
            source: String::new(),
            target: String::new(),
            detected_by: "local".into(),
        });
    }
    let pri = {
        let cfg = APP.config.load();
        let p = cfg.tools.translate.priority_languages.clone();
        if p.is_empty() { vec!["en".to_string()] } else { p }
    };
    let manual_from = from.filter(|f| !f.is_empty() && f != "auto");
    let manual_to = to.filter(|t| !t.is_empty() && t != "auto");
    let (source, by) = match manual_from {
        Some(f) => (Some(f), "manual"),
        None => match lang::detect(&text, &pri) {
            Some(l) => (Some(l), "local"),
            None => (None, "api"),
        },
    };
    match source {
        Some(src) => {
            let target = manual_to.unwrap_or_else(|| lang::target_for(&src, &pri));
            let (out, _) = call(&text, Some(&src), &target).await?;
            Ok(Translation {
                text: out,
                source: src,
                target,
                detected_by: by.into(),
            })
        }
        None => {
            // let the API detect, then apply the priority rule
            let first = manual_to.clone().unwrap_or_else(|| pri[0].clone());
            let (out, src) = call(&text, None, &first).await?;
            if manual_to.is_none() && lang::same_lang(&src, &first) {
                let target = lang::target_for(&src, &pri);
                let (out2, _) = call(&text, Some(&src), &target).await?;
                return Ok(Translation {
                    text: out2,
                    source: src,
                    target,
                    detected_by: "api".into(),
                });
            }
            Ok(Translation {
                text: out,
                source: src,
                target: first,
                detected_by: "api".into(),
            })
        }
    }
}
