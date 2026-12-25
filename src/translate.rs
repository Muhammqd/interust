//! Page translation, two ways:
//! - without a key, the page is opened through Google's public website translator;
//! - with the user's own Microsoft Translator key, the text is translated in place.

use std::time::Duration;

use serde_json::{json, Value};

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

/// Translate with the user's own Microsoft Translator key (official API, v3.0).
pub fn translate(key: &str, region: &str, to: &str, q: &[String]) -> Result<Vec<String>, String> {
    ask(MS_URL, key, region, to, q)
}

fn ask(url: &str, key: &str, region: &str, to: &str, q: &[String]) -> Result<Vec<String>, String> {
    let body = Value::Array(q.iter().map(|s| json!({ "Text": s })).collect()).to_string();
    let mut req = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .https_only(!cfg!(test)) // the user's key goes with it
        .build()
        .post(&format!("{url}?api-version=3.0&to={}", ms_code(to)))
        .set("Content-Type", "application/json; charset=UTF-8")
        .set("Ocp-Apim-Subscription-Key", key);
    if !region.is_empty() {
        req = req.set("Ocp-Apim-Subscription-Region", region);
    }
    let res = req.send_string(&body).map_err(|e| match e {
        ureq::Error::Status(401, _) => "Microsoft did not accept the key or region. Check both in Settings.".to_string(),
        ureq::Error::Status(403, _) => "Microsoft says the free monthly amount is used up, or the key has no access.".to_string(),
        ureq::Error::Status(429, _) => "Microsoft is receiving requests too quickly. Wait a minute.".to_string(),
        ureq::Error::Status(c, _) => format!("Microsoft Translator answered with error {c}."),
        ureq::Error::Transport(_) => "Could not reach Microsoft Translator. Check the internet connection.".to_string(),
    })?;
    res.into_string()
        .ok()
        .and_then(|b| serde_json::from_str::<Value>(&b).ok())
        .and_then(|v| {
            v.as_array()?
                .iter()
                .map(|x| x["translations"][0]["text"].as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        })
        .filter(|v| v.len() == q.len())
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
    fn microsoft_request() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/translate", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = String::new();
            let mut b = [0u8; 4096];
            while !got.contains("}]") {
                let n = s.read(&mut b).unwrap();
                got.push_str(&String::from_utf8_lossy(&b[..n]));
            }
            let body = r#"[{"translations":[{"text":"سڵاو","to":"ku"}]},{"translations":[{"text":"B","to":"ku"}]}]"#;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
            got
        });
        let r = ask(&url, "KEY", "westeurope", "ckb", &["ä".into(), "b".into()]).unwrap();
        assert_eq!(r, ["سڵاو", "B"]);
        let got = h.join().unwrap();
        assert!(got.contains("to=ku") && got.contains("Ocp-Apim-Subscription-Region: westeurope"), "{got}");
        assert!(got.contains(r#"[{"Text":"ä"},{"Text":"b"}]"#), "{got}");
    }
}
