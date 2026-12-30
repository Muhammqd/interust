//! Page translation, two ways:
//! - without a key, the page is opened through Google's public website translator;
//! - with the user's own Microsoft Translator key, the text is translated in place.
//!
//! Windows and Android both use this file.

use serde_json::{json, Value};

pub const LANGS: [(&str, &str); 16] = [
    ("en", "English"), ("ar", "Arabic"), ("ckb", "Kurdish (Sorani)"), ("ku", "Kurdish (Kurmanji)"), ("fa", "Persian"), ("tr", "Turkish"), ("fr", "French"), ("es", "Spanish"),
    ("de", "German"), ("ru", "Russian"), ("hi", "Hindi"), ("pt", "Portuguese"), ("it", "Italian"), ("ja", "Japanese"), ("ko", "Korean"), ("zh-CN", "Chinese"),
];

const MAX_ITEMS: usize = 100;
const MAX_CHARS: usize = 12_000;

/// A request from the page: `{"r": "<request id>", "q": ["text", ...]}`.
pub fn parse_request(raw: &str) -> Option<(String, Vec<String>)> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let r = v["r"].as_str().filter(|r| r.len() < 64)?.to_string();
    let q: Vec<String> = v["q"].as_array()?.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    let chars: usize = q.iter().map(|s| s.chars().count()).sum();
    (!q.is_empty() && q.len() <= MAX_ITEMS && chars <= MAX_CHARS).then_some((r, q))
}

const MS_URL: &str = "https://api.cognitive.microsofttranslator.com/translate";

/// Microsoft's names for the languages where they differ from Google's.
fn ms_code(lang: &str) -> &str {
    match lang {
        "ckb" => "ku",
        "ku" => "kmr",
        "zh-CN" => "zh-Hans",
        x => x,
    }
}

/// Asks Microsoft with the user's own key (official API, v3.0): address and body.
pub fn ms_request(to: &str, q: &[String]) -> (String, String) {
    (format!("{MS_URL}?api-version=3.0&to={}", ms_code(to)), Value::Array(q.iter().map(|s| json!({ "Text": s })).collect()).to_string())
}
/// What it answered. Status 0: it could not be reached.
pub fn ms_answer(status: u16, body: &str, n: usize) -> Result<Vec<String>, String> {
    match status {
        200 => {}
        0 => return Err("Could not reach Microsoft Translator. Check the internet connection.".into()),
        401 => return Err("Microsoft did not accept the key or region. Check both in Settings.".into()),
        403 => return Err("Microsoft says the free monthly amount is used up, or the key has no access.".into()),
        429 => return Err("Microsoft is receiving requests too quickly. Wait a minute.".into()),
        c => return Err(format!("Microsoft Translator answered with error {c}.")),
    }
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.as_array()?.iter().map(|x| x["translations"][0]["text"].as_str().map(str::to_string)).collect::<Option<Vec<_>>>())
        .filter(|v| v.len() == n)
        .ok_or_else(|| "Microsoft Translator sent an answer the browser does not understand.".to_string())
}

// ---- Google's public website translator (no key): the page is opened through translate.goog ----

pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn google_page(url: &str, to: &str) -> String {
    format!("https://translate.google.com/translate?sl=auto&tl={to}&u={}", encode(url))
}

/// For selected text, on pages Google cannot open itself (e.g. behind a login).
pub fn google_text(text: &str, to: &str) -> String {
    format!("https://translate.google.com/?sl=auto&tl={to}&op=translate&text={}", encode(text))
}

/// The real address behind a translated page: `my--site-com.translate.goog` is `my-site.com`.
pub fn original(url: &str) -> Option<String> {
    let (host, rest) = url.strip_prefix("https://")?.split_once(|c| c == '/' || c == '?').map_or_else(
        || (url.trim_start_matches("https://"), String::new()),
        |(h, _)| (h, url["https://".len() + h.len()..].to_string()),
    );
    let host = host.strip_suffix(".translate.goog")?;
    if host.starts_with("0-") {
        return None; // specially encoded name; the caller remembers the address instead
    }
    let host = host.replace("--", "\0").replace('-', ".").replace('\0', "-");
    let (rest, hash) = rest.split_once('#').map_or((rest.as_str(), String::new()), |(r, h)| (r, format!("#{h}")));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let http = query.split('&').any(|p| p == "_x_tr_sch=http");
    let query: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !p.starts_with("_x_tr_")).collect();
    let query = if query.is_empty() { String::new() } else { format!("?{}", query.join("&")) };
    let path = if path.is_empty() { "/" } else { path };
    Some(format!("{}://{host}{path}{query}{hash}", if http { "http" } else { "https" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        assert!(parse_request(r#"{"r":"x1","q":["hi"]}"#).is_some());
        assert!(parse_request(r#"{"r":"x1","q":[]}"#).is_none());
        assert!(parse_request("junk").is_none());
    }

    #[test]
    fn google_addresses() {
        assert_eq!(
            google_page("https://a.com/x?y=1&z=2", "ckb"),
            "https://translate.google.com/translate?sl=auto&tl=ckb&u=https%3A%2F%2Fa.com%2Fx%3Fy%3D1%26z%3D2"
        );
        let o = |s: &str| original(s).unwrap();
        // address seen on Google's real site
        assert_eq!(
            o("https://en-wikipedia-org.translate.goog/wiki/Cell_(biology)?action=view&_x_tr_sl=auto&_x_tr_tl=ckb&_x_tr_hl=ar#History"),
            "https://en.wikipedia.org/wiki/Cell_(biology)?action=view#History"
        );
        assert_eq!(o("https://rust--lang-org.translate.goog/?_x_tr_sl=auto&_x_tr_tl=ar"), "https://rust-lang.org/");
        assert_eq!(o("https://a-com.translate.goog/?_x_tr_sch=http"), "http://a.com/");
        assert_eq!(original("https://example.com/"), None);
    }

    #[test]
    fn microsoft_answers() {
        let (u, b) = ms_request("ckb", &["ä\"".into()]);
        assert!(u.starts_with("https://") && u.ends_with("&to=ku") && b == r#"[{"Text":"ä\""}]"#, "{u} {b}");
        assert_eq!(ms_answer(200, r#"[{"translations":[{"text":"x"}]}]"#, 1).unwrap(), ["x"]);
        for (c, b, n) in [(200, r#"[{"translations":[{"text":"x"}]}]"#, 2), (200, "junk", 1), (0, "", 1), (401, "", 1), (500, "", 1)] {
            assert!(ms_answer(c, b, n).is_err());
        }
    }
}
