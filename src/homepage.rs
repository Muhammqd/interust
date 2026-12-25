//! Sites pinned to the home page (new tab), and fetching their logos.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const MAX_SITES: usize = 24;
/// All pictures are placed in the page's HTML, which WebView2 limits to 2 MB.
const MAX_IMG: usize = 30_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub url: String,
    /// "auto" (the site's logo), "text" (letter or emoji) or "img" (the user's picture)
    pub kind: String,
    pub text: String,
    pub color: String,
    /// data: URL
    pub img: String,
}

pub fn defaults() -> Vec<Site> {
    [
        ("GitHub", "https://github.com/"),
        ("YouTube", "https://www.youtube.com/"),
        ("Wikipedia", "https://www.wikipedia.org/"),
        ("Reddit", "https://www.reddit.com/"),
        ("crates.io", "https://crates.io/"),
    ]
    .iter()
    .map(|(n, u)| Site { name: n.to_string(), url: u.to_string(), kind: "auto".into(), ..Default::default() })
    .collect()
}

/// A list sent by the home page, cleaned up.
pub fn parse(raw: &str) -> Option<Vec<Site>> {
    let list: Vec<Site> = serde_json::from_str(raw).ok()?;
    Some(list.into_iter().filter_map(clean).take(MAX_SITES).collect())
}

fn clean(mut s: Site) -> Option<Site> {
    if !(s.url.starts_with("https://") || s.url.starts_with("http://")) || s.url.len() > 2000 {
        return None;
    }
    s.name = s.name.trim().chars().take(40).collect();
    s.text = s.text.trim().chars().take(8).collect();
    let hex = s.color.len() == 7 && s.color.starts_with('#') && s.color[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !hex {
        s.color.clear();
    }
    if !s.img.starts_with("data:image/") || s.img.len() > MAX_IMG {
        s.img.clear();
    }
    if !["auto", "text", "img"].contains(&s.kind.as_str()) || (s.kind == "img" && s.img.is_empty()) {
        s.kind = "auto".into();
    }
    Some(s)
}

/// The user's picture for the background, as the pages make it: a data: URL of at most 3 MB.
pub fn is_wallpaper(s: &str) -> bool {
    let body = ["webp", "jpeg", "png"].iter().find_map(|k| s.strip_prefix(&format!("data:image/{k};base64,")));
    s.len() <= 3_000_000 && body.is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c)))
}

fn get(url: &str, max: u64) -> Option<(String, Vec<u8>)> {
    let r = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .build()
        .get(url)
        .set("User-Agent", "Mozilla/5.0")
        .call()
        .ok()?;
    let at = r.get_url().to_string();
    let mut b = Vec::new();
    r.into_reader().take(max).read_to_end(&mut b).ok()?;
    Some((at, b))
}

fn mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if b.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.starts_with(&[0, 0, 1, 0]) {
        Some("image/x-icon")
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else if String::from_utf8_lossy(&b[..b.len().min(600)]).contains("<svg") {
        Some("image/svg+xml")
    } else {
        None
    }
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(name).map(|i| i + from) {
        from = i + name.len();
        let before = low[..i].chars().next_back();
        let rest = tag[from..].trim_start();
        if before.map_or(false, |c| c.is_whitespace() || c == '"' || c == '\'') && rest.starts_with('=') {
            let v = rest[1..].trim_start();
            return Some(match v.chars().next()? {
                q @ ('"' | '\'') => v[1..].split(q).next()?.to_string(),
                _ => v.split(|c: char| c.is_whitespace() || c == '>').next()?.to_string(),
            });
        }
    }
    None
}

fn join(base: &str, href: &str) -> Option<String> {
    let href = href.replace("&amp;", "&");
    if href.starts_with("https://") || href.starts_with("http://") {
        return Some(href);
    }
    let (scheme, rest) = base.split_once("://")?;
    if href.starts_with("//") {
        return Some(format!("{scheme}:{href}"));
    }
    if href.split(['/', '?']).next()?.contains(':') {
        return None; // data: and the like
    }
    let rest = rest.split(['?', '#']).next()?;
    let host = rest.split('/').next()?;
    if href.starts_with('/') {
        return Some(format!("{scheme}://{host}{href}"));
    }
    let dir = rest.rfind('/').map_or(format!("{host}/"), |i| rest[..=i].to_string());
    Some(format!("{scheme}://{dir}{href}"))
}

/// Logo addresses named by the page, larger kinds first, then the classic /favicon.ico.
fn candidates(base: &str, html: &str) -> Vec<String> {
    let (mut big, mut small) = (Vec::new(), Vec::new());
    for part in html.split('<').skip(1) {
        if !part.get(..5).map_or(false, |t| t.eq_ignore_ascii_case("link ")) {
            continue;
        }
        let tag = part.split('>').next().unwrap_or("");
        let rel = attr(tag, "rel").unwrap_or_default().to_ascii_lowercase();
        let Some(u) = attr(tag, "href").and_then(|h| join(base, &h)) else { continue };
        if rel.split_whitespace().any(|r| r.starts_with("apple-touch-icon")) {
            big.push(u);
        } else if rel.split_whitespace().any(|r| r == "icon") {
            small.push(u);
        }
    }
    big.truncate(2);
    small.truncate(4);
    big.extend(small);
    big.extend(join(base, "/favicon.ico"));
    big
}

/// The site's logo as a data: URL. Blocking; call from a worker thread.
pub fn fetch_logo(url: &str) -> Option<String> {
    let (base, html) = get(url, 600_000).unwrap_or_else(|| (url.to_string(), Vec::new()));
    candidates(&base, &String::from_utf8_lossy(&html)).iter().find_map(|u| {
        let (_, b) = get(u, 60_000)?;
        let s = format!("data:{};base64,{}", mime(&b)?, crate::webstore::base64(&b));
        (s.len() <= MAX_IMG).then_some(s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_logos() {
        let html = r#"<head><LINK rel="shortcut icon" href='/a.ico?x=1&amp;y=2'><link href=img/t.png rel=apple-touch-icon>
            <link rel="stylesheet" href="x.css"><link rel="icon" data-href="no" href="//cdn.x.com/i.svg"></head>"#;
        assert_eq!(
            candidates("https://s.com/dir/page?q", html),
            ["https://s.com/dir/img/t.png", "https://s.com/a.ico?x=1&y=2", "https://cdn.x.com/i.svg", "https://s.com/favicon.ico"]
        );
        assert_eq!(candidates("https://s.com", "é<é"), ["https://s.com/favicon.ico"]);
        assert_eq!(join("https://s.com/", "data:image/png,x"), None);
    }

    #[test]
    fn cleans_lists() {
        let l = parse(r##"[{"name":" A ","url":"https://a.com/","kind":"text","text":"🎮","color":"#ff0000"},
            {"url":"javascript:alert(1)"},{"url":"https://b.com","kind":"img","img":"https://evil/x"}]"##).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].name.as_str(), l[0].text.as_str(), l[0].color.as_str()), ("A", "🎮", "#ff0000"));
        assert_eq!((l[1].kind.as_str(), l[1].img.as_str()), ("auto", ""));
        assert!(parse("junk").is_none());
    }

    #[test]
    fn downloads_a_logo() {
        use std::io::Write;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut b = [0u8; 2048];
                let n = s.read(&mut b).unwrap();
                let body: &[u8] = if b[..n].starts_with(b"GET /i.png") { b"\x89PNGabc" } else { b"<link rel=icon href=/i.png>" };
                write!(s, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
                s.write_all(body).unwrap();
            }
        });
        assert_eq!(fetch_logo(&url).unwrap(), "data:image/png;base64,iVBOR2FiYw==");
    }
}
