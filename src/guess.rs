//! What the address bar suggests while something is typed: pages from the history, the bookmarks and
//! the home page. All of it is worked out here on the computer; nothing that is typed is sent anywhere,
//! and nothing is kept in memory for it.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::shared::{host_of, may_open, normalize, now, Bookmark, HistoryItem, ENGINES};

/// So many are shown at most.
pub const MOST: usize = 7;
/// Of one website first come so many; the rest only if there is room.
const SAME: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Seen,
    Home,
    Mark,
}

#[derive(PartialEq, Debug)]
pub struct Guess {
    pub url: String,
    pub title: String,
    pub kind: Kind,
    /// a page of the history and nothing else, so it can be taken out of there
    pub seen: bool,
}

/// The address without what is the same everywhere: `youtube.com/feed` for `https://www.youtube.com/feed/`.
pub fn bare(u: &str) -> &str {
    let u = u.trim();
    let cut = |u, p: &str| match str::get(u, ..p.len()) {
        Some(x) if x.eq_ignore_ascii_case(p) => &u[p.len()..],
        _ => u,
    };
    let u = cut(cut(cut(u, "https://"), "http://"), "www.");
    u.strip_suffix('/').unwrap_or(u)
}

/// How well one word fits a page. `at`: its address, `title`: its name, both in small letters.
fn fit(word: &str, at: &str, title: &str) -> Option<f32> {
    let host = &at[..at.find(['/', '?', '#']).unwrap_or(at.len())];
    // does it stand where a word begins?
    let begins = |s: &str| s.match_indices(word).any(|(i, _)| !s[..i].ends_with(char::is_alphanumeric));
    Some(if at.starts_with(word) {
        100.0
    } else if begins(host) {
        70.0
    } else if title.starts_with(word) {
        65.0
    } else if begins(title) {
        55.0
    } else if word.chars().count() < 2 {
        return None;
    } else if begins(at) {
        30.0
    } else if word.chars().count() > 2 && (title.contains(word) || at.contains(word)) {
        12.0
    } else {
        return None;
    })
}

struct Found<'a> {
    url: &'a str,
    title: &'a str,
    kind: Kind,
    fit: f32,
    visits: u32,
    time: u64,
}

/// `pages`: address, title, time (0 for what is no visit) and where from, the oldest visit first.
pub fn best<'a>(typed: &str, pages: impl Iterator<Item = (&'a str, &'a str, u64, Kind)>, now: u64) -> Vec<Guess> {
    let typed = typed.trim().to_lowercase();
    let mut words: Vec<&str> = bare(&typed).split_whitespace().take(8).collect();
    words.dedup();
    if words.is_empty() || typed.len() > 300 {
        return Vec::new();
    }
    let mut found: HashMap<&str, Found> = HashMap::new();
    // websites whose name begins with it: "you" is youtube.com, even if only videos were visited
    let mut sites: HashMap<&str, (&str, u32, u64)> = HashMap::new();
    for (url, title, time, kind) in pages {
        let Some((scheme, rest)) = url.split_once("://") else { continue };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        // (nobody wants to see user names and passwords there)
        if !matches!(scheme, "http" | "https") || rest[..end].contains('@') {
            continue;
        }
        let key = bare(url);
        let (at, name) = (key.to_lowercase(), title.to_lowercase());
        if words.len() == 1 && time > 0 && at.starts_with(words[0]) {
            let front = &url[..scheme.len() + 3 + end];
            let s = sites.entry(bare(front)).or_insert((front, 0, 0));
            *s = (front, s.1 + 1, s.2.max(time));
        }
        let Some(all) = words.iter().map(|w| fit(w, &at, &name)).sum::<Option<f32>>() else { continue };
        let f = found.entry(key).or_insert(Found { url, title: "", kind, fit: 0.0, visits: 0, time: 0 });
        f.fit = f.fit.max(all / words.len() as f32);
        // the newest name, but the one the user gave it before all
        let own = |k| k != Kind::Seen;
        if !title.is_empty() && (own(kind) || !own(f.kind) || f.title.is_empty()) {
            f.title = title;
        }
        if own(kind) {
            f.kind = kind;
        }
        if time > 0 {
            f.visits += 1;
            if time >= f.time && f.kind == Kind::Seen {
                f.url = url;
            }
            f.time = f.time.max(time);
        }
    }
    let mut all: Vec<(f32, u64, Guess)> = Vec::new();
    for (site, (front, visits, time)) in sites {
        // its front page stands for all visits to it
        match found.get_mut(site) {
            Some(f) => (f.visits, f.time) = (visits, time),
            None => {
                let g = Guess { url: format!("{front}/"), title: String::new(), kind: Kind::Seen, seen: false };
                all.push((score(100.0, visits, time, now, Kind::Seen, true), time, g));
            }
        }
    }
    for (key, f) in found {
        let n = score(f.fit, f.visits, f.time, now, f.kind, !key.contains(['/', '?', '#']));
        let g = Guess { url: f.url.into(), title: f.title.into(), kind: f.kind, seen: f.kind == Kind::Seen };
        all.push((n, f.time, g));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then_with(|| a.2.url.cmp(&b.2.url)));
    let mut hosts: HashMap<String, usize> = HashMap::new();
    let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().map(|x| x.2).partition(|g| {
        let n = hosts.entry(host_of(&g.url)).or_default();
        *n += 1;
        *n <= SAME
    });
    first.into_iter().chain(rest).take(MOST).collect()
}

/// The lines to show for what was typed; the first one is what Enter opens. `home`: address and name.
pub fn rows<'a>(q: &str, engine: usize, history: &'a [HistoryItem], home: impl Iterator<Item = (&'a str, &'a str)>, marks: &'a [Bookmark]) -> Vec<Value> {
    let typed = q.trim();
    use Kind::*;
    let pages = history.iter().map(|h| (h.url.as_str(), h.title.as_str(), h.time, Seen));
    let pages = pages.chain(home.map(|h| (h.0, h.1, 0, Home)));
    let pages = pages.chain(marks.iter().map(|b| (b.url.as_str(), b.title.as_str(), 0, Mark)));
    let engine = ENGINES[engine.min(3)];
    let to = normalize(typed, engine.1);
    let mut rows = vec![if to.starts_with(engine.1) && !may_open(typed) {
        json!({"go": q, "text": typed, "more": format!("Search with {}", engine.0), "kind": "find"})
    } else {
        json!({"go": q, "text": bare(&to), "kind": "go"})
    }];
    let short = |s: &str| s.chars().take(200).collect::<String>();
    for g in best(typed, pages, now()) {
        let at = bare(&g.url);
        if at == bare(&to) {
            // that is what was typed
            if rows[0]["kind"] == "go" {
                rows[0]["more"] = json!(short(&g.title));
            }
            continue;
        }
        let kind = match g.kind {
            Seen => "seen",
            Home => "home",
            Mark => "mark",
        };
        let (text, more) = if g.title.is_empty() { (at, "") } else { (g.title.as_str(), at) };
        rows.push(json!({"go": g.url, "text": short(text), "more": short(more), "kind": kind, "seen": g.seen}));
    }
    rows
}

fn score(fit: f32, visits: u32, time: u64, now: u64, kind: Kind, front: bool) -> f32 {
    let days = now.saturating_sub(time) as f32 / 86400.0;
    let fresh = if time == 0 { 0.0 } else { 12.0 / (1.0 + days / 7.0) };
    let often = (12.0 * (visits as f32 + 1.0).ln()).min(60.0);
    let own = match kind {
        Kind::Seen => 0.0,
        Kind::Mark => 20.0,
        Kind::Home => 25.0,
    };
    fit + often + fresh + own + if front { 25.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1_800_000_000;
    fn go(q: &str, l: &[(&str, &str, u64, Kind)]) -> Vec<String> {
        best(q, l.iter().map(|x| (x.0, x.1, if x.2 == 0 { 0 } else { NOW - x.2 }, x.3)), NOW).into_iter().map(|g| g.url).collect()
    }
    use Kind::*;

    #[test]
    fn short() {
        for (a, b) in [("https://www.a.b/", "a.b"), ("HTTP://a.b/c/", "a.b/c"), ("www.a", "a"), ("é://x", "é://x"), ("", ""), ("https://", "")] {
            assert_eq!(bare(a), b, "{a}");
        }
    }
    #[test]
    fn a_site_comes_before_its_pages() {
        let v = "https://www.youtube.com/watch?v=";
        let l: Vec<(String, u64)> = (0..9).map(|i| (format!("{v}{i}"), 900 - i * 100 + 1)).collect();
        let l: Vec<_> = l.iter().map(|x| (x.0.as_str(), "A song - YouTube", x.1, Seen)).chain([("https://yours.org/x", "Yours", 5000, Seen)]).collect();
        let g = go("you", &l);
        assert_eq!(g[0], "https://www.youtube.com/");
        assert!(g[..4].iter().any(|u| u.contains("yours")), "{g:?}"); // not only videos
        assert_eq!(g.len(), MOST);
        // the site itself is no line of the history
        assert!(!best("you", l.iter().copied(), NOW)[0].seen);
    }
    #[test]
    fn what_is_visited_often_comes_first() {
        let l = [("https://gitlab.com/", "GitLab", 100, Seen), ("https://github.com/", "GitHub", 90000, Seen), ("https://github.com/", "GitHub", 80000, Seen), ("https://github.com/", "GitHub", 70000, Seen), ("https://github.com/", "GitHub", 60000, Seen)];
        assert_eq!(go("git", &l), ["https://github.com/", "https://gitlab.com/"]);
    }
    #[test]
    fn titles_and_several_words() {
        let l = [("https://a.org/1", "Cell biology lecture", 10, Seen), ("https://b.org/2", "Biology of the cell", 20, Mark), ("https://c.org/3", "History", 30, Seen), ("https://d.org/x", "زانکۆی کۆیە", 40, Seen)];
        assert_eq!(go("biology cell", &l), ["https://b.org/2", "https://a.org/1"]);
        assert_eq!(go("کۆیە", &l), ["https://d.org/x"]);
        assert_eq!(go("b", &l), ["https://b.org/", "https://b.org/2", "https://a.org/1"]);
        assert_eq!(go("ology", &l).len(), 2); // in the middle of a word
        assert!(go("lo", &l).is_empty()); // but not with two letters
        assert!(go("zzz", &l).is_empty() && go("  ", &l).is_empty() && go("https://", &l).is_empty());
    }
    #[test]
    fn the_same_page_once() {
        let l = [("http://a.com", "Old", 900, Seen), ("https://www.a.com/", "New", 100, Seen), ("https://a.com/", "Mine", 0, Mark), ("https://a.com/", "Tile", 0, Home)];
        let g = best("https://www.a", l.iter().map(|x| (x.0, x.1, if x.2 == 0 { 0 } else { NOW - x.2 }, x.3)), NOW);
        assert_eq!((g.len(), g[0].title.as_str(), g[0].kind, g[0].seen), (1, "Tile", Home, false));
    }
    #[test]
    fn what_never_shows() {
        let l = [("https://me:secret@a.com/", "A", 9, Seen), ("javascript:alert(1)", "a", 9, Mark), ("file:///a", "a", 9, Mark), ("a", "a", 9, Mark)];
        assert!(go("a", &l).is_empty());
        assert!(go(&"a".repeat(301), &[("https://a.com/", "a", 9, Seen)]).is_empty());
    }
    #[test]
    fn odd_letters() {
        // small letters can be longer than large ones; nothing may be cut in the middle
        for q in ["İ", "ß", "é/", "\u{202e}a", "%", "?", "a?b", "//", "://", "www.", "http://é"] {
            go(q, &[("https://İ.com/İ?é#ß", "İİ ßẞ é", 9, Seen), ("https://?", "", 9, Seen), ("https:///", "é", 9, Seen), ("https://é", "\u{202e}a", 0, Mark)]);
        }
    }
    #[test]
    fn fast_enough() {
        let l: Vec<_> = (0..10_000u64).map(|i| (format!("https://site{}.example.com/some/long/path/to/a/page/{i}?with=things&and=more", i % 700), format!("A page with a rather long title, number {i}"), i + 1)).collect();
        let t = std::time::Instant::now();
        for q in ["s", "si", "page", "title number"] {
            best(q, l.iter().map(|x| (x.0.as_str(), x.1.as_str(), x.2, Seen)), NOW);
        }
        println!("{:?} for each letter", t.elapsed() / 4);
        assert!(t.elapsed().as_millis() < 2000);
    }
}
