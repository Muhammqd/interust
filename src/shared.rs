//! What Interust for Windows (this folder) and Interust for Android (../android) have in common: nothing
//! in here, in guess.rs or in lists.rs knows about Windows or Android.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const ENGINES: [(&str, &str); 4] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
];

#[derive(Serialize, Deserialize, Clone)]
pub struct HistoryItem {
    pub url: String,
    pub title: String,
    pub time: u64,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// "School / Biology"; empty: in none
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}
/// So many pages are remembered; then the oldest 500 go.
pub const HISTORY: usize = 5000;
/// Notes a visit; the same page twice in a row is one visit. False: nothing to note.
pub fn remember(history: &mut Vec<HistoryItem>, url: &str, title: &str) -> bool {
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 4000 {
        return false;
    }
    let t = now();
    match history.last_mut() {
        Some(last) if last.url == url => {
            last.title = title.to_string();
            last.time = t;
        }
        _ => history.push(HistoryItem { url: url.into(), title: title.into(), time: t }),
    }
    if history.len() > HISTORY {
        history.drain(0..500);
    }
    true
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether what was typed is an address with a scheme that may be opened. `javascript://...`
/// would run in the page that is open.
pub fn may_open(u: &str) -> bool {
    let s = u.split_once("://").map(|x| x.0.to_ascii_lowercase()).unwrap_or_default();
    ["http", "https", "file", "chrome-extension", "edge"].contains(&s.as_str())
}

/// What Enter opens: the address that was typed, or a search for it.
pub fn normalize(input: &str, search: &str) -> String {
    let s = input.trim();
    if may_open(s) {
        s.to_string()
    } else if s.contains('.') && !s.contains(' ') {
        format!("https://{s}")
    } else {
        let q: String = s
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
                b' ' => "+".to_string(),
                _ => format!("%{:02X}", b),
            })
            .collect();
        format!("{search}{q}")
    }
}

/// The website of an address, in small letters, without its port.
pub fn host_of(u: &str) -> String {
    let rest = match u.split_once("://") {
        Some((_, r)) => r,
        None => return String::new(),
    };
    let end = rest.find(|c: char| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    let auth = &rest[..end];
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    let port = auth.rfind(']').unwrap_or(0); // the colons of [::1] are not a port's
    auth[..auth[port..].find(':').map_or(auth.len(), |i| port + i)].to_lowercase()
}

/// Days since 1970-01-01, and back.
pub fn day_no(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
pub fn date_of(n: i64) -> (i64, i64, i64) {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed() {
        let s = ENGINES[0].1;
        for (a, b) in [("example.com", "https://example.com"), (" https://a.b/c ", "https://a.b/c"), ("two words.", "https://duckduckgo.com/?q=two+words."), ("a&b=c", "https://duckduckgo.com/?q=a%26b%3Dc"), ("javascript://%0aalert(1)", "https://duckduckgo.com/?q=javascript%3A%2F%2F%250aalert%281%29"), ("ک", "https://duckduckgo.com/?q=%DA%A9")] {
            assert_eq!(normalize(a, s), b);
        }
    }
    #[test]
    fn schemes() {
        assert!(may_open("https://a.b") && may_open("FILE:///C:/a.pdf") && !may_open("javascript://%0aalert(1)") && !may_open("data://x") && !may_open("a.b"));
    }
    #[test]
    fn visits() {
        let mut h = Vec::new();
        assert!(remember(&mut h, "https://a.b/", "") && remember(&mut h, "https://a.b/", "A") && remember(&mut h, "https://c.d/", "C") && !remember(&mut h, "about:blank", ""));
        assert_eq!(h.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["A", "C"]);
        for i in 0..HISTORY {
            remember(&mut h, &format!("https://a.b/{i}"), "");
        }
        assert!(h.len() <= HISTORY && h.last().unwrap().url.ends_with(&format!("/{}", HISTORY - 1)));
    }
}
