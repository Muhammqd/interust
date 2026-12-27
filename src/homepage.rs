//! Sites pinned to the home page (new tab), and fetching their logos.

use std::io::{Read, Seek};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::homelook::Place;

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
    /// where the user has put it; None: in the row with the others
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Place>,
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
    s.at = s.at.and_then(Place::clean);
    Some(s)
}

/// The user's picture for the background, as the pages make it: a data: URL of at most 3 MB.
pub fn is_wallpaper(s: &str) -> bool {
    let body = ["webp", "jpeg", "png"].iter().find_map(|k| s.strip_prefix(&format!("data:image/{k};base64,")));
    s.len() <= 3_000_000 && body.is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c)))
}

/// A moving wallpaper is kept in one file and goes to the page in pieces of this size.
pub const PIECE: u64 = 3_000_000;
pub const MOVE_MAX: u64 = 40 << 20;

/// The player asks for the video in parts; it gets at most this much at once.
const PART: u64 = 1 << 20;
/// Home pages read the wallpaper at http://interust-wall.localhost/<secret>/still and /move.
pub const WALL: &str = "interust-wall";

type Answer = wry::http::Response<std::borrow::Cow<'static, [u8]>>;

/// Answers such a request, from the files in `dir`. Every website could ask too, so without the secret
/// there is nothing here.
pub fn wall_file(dir: &std::path::Path, secret: &str, path: &str, range: Option<&str>) -> Answer {
    let none = |code: u16| wry::http::Response::builder().status(code).body(Vec::new().into()).unwrap_or_default();
    let what = path.strip_prefix('/').and_then(|p| p.strip_prefix(secret)).and_then(|p| p.strip_prefix('/')).filter(|_| !secret.is_empty());
    let ok = |code: u16, kind: &str, b: Vec<u8>| {
        wry::http::Response::builder().status(code).header("Content-Type", kind).header("Cache-Control", if kind.starts_with("video") { "no-store" } else { "private, max-age=3600" }).header("X-Content-Type-Options", "nosniff").header("Content-Length", b.len()).body(b)
    };
    match what {
        Some("still") => {
            let Some(s) = std::fs::read_to_string(dir.join("wallpaper.txt")).ok().filter(|s| is_wallpaper(s)) else { return none(404) };
            let (head, b) = s.split_once(";base64,").unwrap_or_default();
            let b = crate::webstore::unbase64(b).unwrap_or_default();
            ok(200, head.trim_start_matches("data:"), b).map(|r| r.map(Into::into)).unwrap_or_else(|_| none(500))
        }
        Some("move") => {
            let mut head = [0u8; 16];
            let file = std::fs::File::open(dir.join("wallpaper.bin")).and_then(|mut f| f.read_exact(&mut head).map(|_| f));
            let (Ok(mut f), Some(kind)) = (file, ["video/mp4", "video/webm", "image/gif", "image/webp"].iter().find(|k| is_moving(k, &head))) else { return none(404) };
            let len = f.metadata().map_or(0, |m| m.len());
            // "bytes=a-b" or "bytes=a-"; anything else gets the whole file
            let want = range.and_then(|r| r.trim().strip_prefix("bytes=")).and_then(|r| r.split_once('-')).and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().unwrap_or(u64::MAX))));
            let (from, to) = match want {
                Some((a, b)) if a < len && b >= a => (a, b.min(len - 1).min(a + PART - 1)),
                Some(_) => return none(416),
                None if len <= MOVE_MAX => (0, len.saturating_sub(1)),
                None => return none(404),
            };
            let mut b = Vec::with_capacity((to - from + 1) as usize);
            if f.seek(std::io::SeekFrom::Start(from)).and_then(|_| f.take(to - from + 1).read_to_end(&mut b)).is_err() {
                return none(500);
            }
            let mut r = match ok(if want.is_some() { 206 } else { 200 }, kind, b) {
                Ok(r) => r.map(std::borrow::Cow::from),
                Err(_) => return none(500),
            };
            let h = r.headers_mut();
            h.insert("Accept-Ranges", wry::http::HeaderValue::from_static("bytes"));
            // the home page has no address of its own, and has to read the pictures to make them smaller
            h.insert("Access-Control-Allow-Origin", wry::http::HeaderValue::from_static("*"));
            if want.is_some() {
                if let Ok(v) = format!("bytes {from}-{to}/{len}").parse() {
                    h.insert("Content-Range", v);
                }
            }
            r
        }
        _ => none(404),
    }
}

/// The address as typed, in full; None: not one of a website.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim();
    let named = s.split_once("://").is_some_and(|(a, _)| a.starts_with(|c: char| c.is_ascii_alphabetic()) && a.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)));
    let u = url::Url::parse(&if named { s.to_string() } else { format!("https://{s}") }).ok()?;
    let h = u.host_str()?;
    (matches!(u.scheme(), "http" | "https") && !s.contains(char::is_whitespace) && (h.contains(['.', ':']) || h == "localhost")).then(|| u.to_string())
}

/// What a chosen file is, if it moves; `head`: its first few KB.
pub fn moving_kind(head: &[u8]) -> Option<&'static str> {
    let has = |b: &[u8]| head.windows(b.len()).any(|w| w == b);
    // pictures from phones (HEIC, AVIF) begin like an MP4
    let photo = head.get(8..12).is_some_and(|b| [b"avi", b"hei", b"hev", b"mif", b"msf"].iter().any(|k| b.starts_with(*k)));
    ["video/mp4", "video/webm", "image/gif", "image/webp"].into_iter().find(|k| is_moving(k, head) && match *k {
        "video/mp4" => !photo,
        "image/webp" => has(b"ANIM"),
        _ => true,
    })
}

/// Is the file what the page says it is?
pub fn is_moving(kind: &str, head: &[u8]) -> bool {
    match kind {
        "video/mp4" => head.get(4..8) == Some(b"ftyp".as_slice()),
        "video/webm" => head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "image/gif" => head.starts_with(b"GIF8"),
        "image/webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()),
        _ => false,
    }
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
    fn hands_out_the_wallpaper() {
        let dir = std::env::temp_dir().join(format!("interust-wall-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ask = |p: &str, r: Option<&str>| {
            let a = wall_file(&dir, "s3cret", p, r);
            let h = |k: &str| a.headers().get(k).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
            (a.status().as_u16(), h("content-range"), h("content-type"), a.body().to_vec())
        };
        assert_eq!(ask("/s3cret/still", None).0, 404);
        assert_eq!(ask("/s3cret/move", None).0, 404);
        std::fs::write(dir.join("wallpaper.txt"), "data:image/webp;base64,UklGRg==").unwrap();
        let mut film = vec![0x1a, 0x45, 0xdf, 0xa3];
        film.extend((0..2_500_000u32).map(|i| (i % 251) as u8));
        std::fs::write(dir.join("wallpaper.bin"), &film).unwrap();
        // without the secret there is nothing
        for p in ["/still", "/move", "/", "", "//move", "/s3cre/move", "/s3cret", "/s3cret/", "/s3cretmove", "/s3cret/../move", "/s3cret/wallpaper.bin", "/s3cret/move/", "/S3CRET/move"] {
            assert_eq!(ask(p, None).0, 404, "{p}");
        }
        assert_eq!(wall_file(&dir, "", "//move", None).status(), 404);
        assert_eq!(ask("/s3cret/still", None), (200, String::new(), "image/webp".into(), b"RIFF".to_vec()));
        // the way a player asks: from here to the end, again and again
        let (mut got, mut n) = (Vec::new(), 0);
        while got.len() < film.len() {
            let from = got.len();
            let (code, range, kind, b) = ask("/s3cret/move", Some(&format!("bytes={from}-")));
            assert_eq!((code, kind.as_str()), (206, "video/webm"));
            assert_eq!(range, format!("bytes {from}-{}/{}", from + b.len() - 1, film.len()));
            assert!(b.len() as u64 <= PART);
            got.extend(b);
            n += 1;
        }
        assert!(got == film && n == 3);
        assert_eq!(ask("/s3cret/move", Some("bytes=1-3")).3, [0x45, 0xdf, 0xa3]);
        let last = film.len() - 1;
        assert_eq!(ask("/s3cret/move", Some(&format!("bytes={last}-99999999999"))).3.len(), 1);
        for r in [format!("bytes={}-", film.len()), "bytes=9-3".into(), "bytes=18446744073709551615-".into()] {
            assert_eq!(ask("/s3cret/move", Some(&r)).0, 416, "{r}");
        }
        for r in ["bytes=-5", "bytes=a-b", "x", "", "bytes=-", "bytes=0-1,5-6é"] {
            assert!([200, 206].contains(&ask("/s3cret/move", Some(r)).0), "{r}");
        }
        std::fs::write(dir.join("wallpaper.bin"), "<html>").unwrap();
        assert_eq!(ask("/s3cret/move", None).0, 404);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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

    #[test]
    fn addresses_as_typed() {
        for (a, b) in [("example.com", "https://example.com/"), (" http://a.b/c?d=e#f ", "http://a.b/c?d=e#f"), ("localhost:3000", "https://localhost:3000/"), ("[::1]", "https://[::1]/"), ("Exämple.com", "https://xn--exmple-cua.com/")] {
            assert_eq!(address(a).as_deref(), Some(b), "{a}");
        }
        for a in ["", "nonsense", "javascript:alert(1)", "file:///c:/x", "a b.com", "https://", "data:text/html,x", "edge://settings", "ftp://a.b/"] {
            assert_eq!(address(a), None, "{a}");
        }
    }

    #[test]
    fn what_a_file_is() {
        let f = |b: &[u8]| moving_kind(b);
        assert_eq!(f(b"\0\0\0\x20ftypisom...."), Some("video/mp4"));
        assert_eq!(f(b"\0\0\0\x20ftypheic...."), None);
        assert_eq!(f(b"\0\0\0\x20ftypavif...."), None);
        assert_eq!(f(b"RIFF....WEBPVP8X....ANIM"), Some("image/webp"));
        assert_eq!(f(b"RIFF....WEBPVP8 ........"), None);
        assert_eq!(f(b"GIF89a"), Some("image/gif"));
        assert_eq!(f(b""), None);
        assert_eq!(f(b"\xFF\xD8\xFF\xE0"), None);
    }

    #[test]
    fn moving_wallpapers() {
        assert!(is_moving("video/mp4", b"\0\0\0\x20ftypisom....") && is_moving("video/webm", b"\x1a\x45\xdf\xa3x") && is_moving("image/gif", b"GIF89a") && is_moving("image/webp", b"RIFF....WEBPVP8X"));
        let bad: [(&str, &[u8]); 4] = [("video/mp4", b"MZ\x90\0\0\0\0\0\0"), ("image/gif", b"<html><script>"), ("text/html", b"GIF89a...."), ("", b"GIF89a....")];
        for (k, h) in bad {
            assert!(!is_moving(k, h), "{k}");
        }
        assert!(!is_moving("video/mp4", b""));
    }
}
