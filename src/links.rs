//! The list of "Download many links": what is pasted or was found on a page, and what is ticked.

use serde_json::Value;

use crate::sorting;

/// Most that a list holds.
pub const MAX: usize = 2000;
/// Most files that one `[01-20]` stands for.
const RANGE: u64 = 500;
pub const PAGES: &str = "Web pages";

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub url: String,
    pub text: String,
    /// `link`, `image`, `video`, `audio` or nothing
    pub hint: String,
    pub name: String,
    pub kind: &'static str,
    /// of a picture on the page; 9999: the page only links to it
    pub width: u64,
    pub on: bool,
}
impl Link {
    pub fn new(url: &str, text: &str, hint: &str, width: u64) -> Link {
        let name = sorting::name_in(url);
        let kind = sorting::kind_of(&name, hint).unwrap_or(PAGES);
        // small pictures are signs and buttons, and most links lead to pages
        let on = if hint == "image" { width == 0 || width >= 200 } else { kind != PAGES };
        Link { url: url.into(), text: text.into(), hint: hint.into(), name, kind, width, on }
    }
}

#[derive(Clone, Default, Debug)]
pub struct List {
    /// where they were found
    pub page: String,
    pub images: bool,
    pub items: Vec<Link>,
    /// only this kind is shown
    pub kind: Option<&'static str>,
}
impl List {
    /// From `{"page":..,"what":"links","items":[[url, text, hint, width],..]}`.
    pub fn found(v: &Value) -> List {
        let s = |x: &Value| x.as_str().unwrap_or("").to_string();
        List {
            page: s(&v["page"]),
            images: v["what"] == "images",
            items: v["items"].as_array().into_iter().flatten().take(MAX).map(|x| Link::new(&s(&x[0]), &s(&x[1]), &s(&x[2]), x[3].as_u64().unwrap_or(0))).collect(),
            kind: None,
        }
    }
    /// Puts pasted addresses in front, ticked. How many were new?
    pub fn add(&mut self, text: &str) -> usize {
        let mut have: std::collections::HashSet<String> = self.items.iter().map(|x| x.url.clone()).collect();
        let new: Vec<Link> = read(text).into_iter().filter(|u| have.insert(u.clone())).map(|u| Link { on: true, ..Link::new(&u, "", "", 0) }).collect();
        let n = new.len();
        self.items.splice(0..0, new);
        self.items.truncate(MAX);
        self.kind = None;
        n
    }
    /// Which ones are shown, by their place in `items`.
    pub fn shown(&self, find: &str) -> Vec<usize> {
        let f = find.trim().to_lowercase();
        (0..self.items.len())
            .filter(|&i| {
                let x = &self.items[i];
                self.kind.is_none_or(|k| x.kind == k) && (f.is_empty() || x.url.to_lowercase().contains(&f) || x.text.to_lowercase().contains(&f))
            })
            .collect()
    }
    /// The kinds in the list, and how many of each.
    pub fn kinds(&self) -> Vec<(&'static str, usize)> {
        let mut m = std::collections::BTreeMap::new();
        for x in &self.items {
            *m.entry(x.kind).or_insert(0) += 1;
        }
        m.into_iter().collect()
    }
    pub fn ticked(&self) -> usize {
        self.items.iter().filter(|x| x.on).count()
    }
}

/// `example.com/a`, but not `word` or `a@b.com`
fn bare(s: &str) -> bool {
    let host = s.split('/').next().unwrap_or("");
    let mut n = 0;
    host.split('.').all(|p| {
        n += 1;
        !p.is_empty() && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) && n > 1
}

/// The addresses in a text, in their order. `file[01-20].jpg` stands for file01.jpg to file20.jpg.
pub fn read(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split_whitespace() {
        let low = w.get(..8).unwrap_or(w).to_ascii_lowercase();
        let u = if low.starts_with("http://") || low.starts_with("https://") {
            // (the scheme in small letters, as everything else here expects it)
            let n = w.find("://").unwrap_or(0);
            format!("{}{}", w[..n].to_ascii_lowercase(), &w[n..])
        } else if bare(w) {
            format!("https://{w}")
        } else {
            continue;
        };
        match range(&u) {
            Some((a, from, to, wide, b)) => out.extend((from..=to).take(RANGE as usize).map(|i| format!("{a}{i:0wide$}{b}"))),
            None => out.push(u),
        }
        if out.len() > MAX {
            break;
        }
    }
    out.truncate(MAX);
    out
}
/// `a[01-20]b`: a, 1, 20, 2 digits, b
fn range(u: &str) -> Option<(&str, u64, u64, usize, &str)> {
    for (i, _) in u.match_indices('[') {
        let Some(len) = u[i..].find(']') else { return None };
        let Some((x, y)) = u[i + 1..i + len].split_once('-') else { continue };
        let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.bytes().all(|c| c.is_ascii_digit());
        if digits(x) && digits(y) {
            return Some((&u[..i], x.parse().ok()?, y.parse().ok()?, x.len(), &u[i + len + 1..]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_is_pasted() {
        assert_eq!(read("https://a.com/x.zip\n  HTTP://B.com/Y  b.com/c word a@b.com ftp://x.y/z .com a..b"), ["https://a.com/x.zip", "http://B.com/Y", "https://b.com/c"]);
        assert_eq!(read("https://a.com/p[08-11].jpg"), ["https://a.com/p08.jpg", "https://a.com/p09.jpg", "https://a.com/p10.jpg", "https://a.com/p11.jpg"]);
        assert_eq!(read("a.com/[9-10]"), ["https://a.com/9", "https://a.com/10"]);
        assert_eq!(read("https://a.com/[1-100000]").len(), 500);
        assert_eq!(read("https://a.com/x[5-2]"), Vec::<String>::new());
        assert_eq!(read("https://[::1]/a https://a.com/?q[]=1"), ["https://[::1]/a", "https://a.com/?q[]=1"]);
        assert_eq!(read(&"https://a.com/[1-500] ".repeat(9)).len(), MAX);
        assert!(read("").is_empty() && read("\u{645}\u{631}\u{62d}\u{628}\u{627} é").is_empty());
    }

    #[test]
    fn ticks_what_is_meant() {
        let v = json!({"page": "https://s.com/", "what": "links", "items": [["https://s.com/a.pdf", "Notes", "link"], ["https://s.com/about", "About", "link"], ["https://s.com/i.png", "", "image", 40], ["https://s.com/j", "", "image", 800], ["https://s.com/v", "", "video"]]});
        let mut l = List::found(&v);
        assert_eq!(l.items.iter().map(|x| (x.kind, x.on)).collect::<Vec<_>>(), [("Documents", true), (PAGES, false), ("Pictures", false), ("Pictures", true), ("Videos", true)]);
        assert_eq!((l.ticked(), l.kinds()), (3, vec![("Documents", 1), ("Pictures", 2), ("Videos", 1), (PAGES, 1)]));
        assert_eq!((l.shown("NOTES"), l.shown("s.com").len()), (vec![0], 5));
        l.kind = Some("Pictures");
        assert_eq!(l.shown(""), [2, 3]);
        assert_eq!(l.add("s.com/about https://s.com/about new.com/x new.com/x"), 1);
        assert_eq!((l.items[0].url.as_str(), l.items[0].on, l.kind, l.items.len()), ("https://new.com/x", true, None, 6));
    }
}
