//! What a page may say to the browser. Every website can send messages to the program it is shown
//! in, so a message counts only with the secret word of page.js for that tab, or, for the home
//! page, with the word that only the home page was given.

/// A new secret: 128 random bits.
pub fn secret() -> String {
    let mut b = [0u8; 16];
    // Windows' own generator; it does not fail in practice, and without it nothing may be trusted
    aws_lc_rs::rand::fill(&mut b).expect("no random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Longer than anything Interust sends itself (a wallpaper is at most 3 MB).
const MAX: usize = 5_000_000;

#[derive(Debug, PartialEq)]
pub enum Msg<'a> {
    /// the button of the Chrome Web Store
    Install,
    Vol(bool),
    Home(&'a str),
    Click,
    /// the links behind a click
    Link(&'a str),
    /// the answer to a question of ours, which is asked once (see grab.js)
    Links(&'a str),
    TrBack,
    TrAuto,
    TrPage(&'a str),
    Tr(&'a str),
    Key(&'a str),
    /// about signing in: what, and more (see page.js)
    Pw(&'a str, &'a str),
}

/// `source`: the page's address as the web engine gives it, not as the page says.
pub fn read<'a>(word: &str, home: &str, source: &str, m: &'a str) -> Option<Msg<'a>> {
    if m.len() > MAX {
        return None;
    }
    if let Some(l) = m.strip_prefix("links:") {
        return Some(Msg::Links(l));
    }
    if let Some(h) = m.strip_prefix("home:") {
        return h.strip_prefix(home).and_then(|h| h.strip_prefix(':')).map(Msg::Home);
    }
    let m = m.strip_prefix(word)?.strip_prefix(':')?;
    let (kind, rest) = m.split_once(':').unwrap_or((m, ""));
    Some(match kind {
        "crx" if m == "crx:install" && is_store(source) => Msg::Install,
        "vol" => Msg::Vol(rest == "ok"),
        "click" => Msg::Click,
        "link" => Msg::Link(rest),
        "trback" => Msg::TrBack,
        "trauto" => Msg::TrAuto,
        "trpage" => Msg::TrPage(rest),
        "tr" => Msg::Tr(rest),
        "key" => Msg::Key(rest),
        "pwask" | "pwbye" | "pwkey" | "pwuser" | "pwtry" | "pwok" | "pwno" if rest.len() < 10_000 => Msg::Pw(kind, rest),
        _ => return None,
    })
}

fn is_store(source: &str) -> bool {
    url::Url::parse(source).is_ok_and(|u| u.scheme() == "https" && u.host_str() == Some("chromewebstore.google.com") && u.port().is_none())
}

/// An address as it is shown: without a name in front, which can look like another website
/// (`https://www.paypal.com@evil.example/`).
pub fn shown(u: &str) -> String {
    if u.starts_with("data:") || u.starts_with("about:") || u.starts_with("chrome-error:") {
        return String::new();
    }
    let Some((scheme, rest)) = u.split_once("://") else { return u.into() };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
        None => u.into(),
    }
}

/// Whether what was typed is an address with a scheme that may be opened. `javascript://...`
/// would run in the page that is open.
pub fn may_open(u: &str) -> bool {
    let s = u.split_once("://").map(|x| x.0.to_ascii_lowercase()).unwrap_or_default();
    ["http", "https", "file", "chrome-extension", "edge"].contains(&s.as_str())
}

/// Whether a user script is meant for this address. `*` in the website part never reaches past
/// it, so `*://*.bank.com/*` does not fit `https://evil.com/?x://a.bank.com/`. page.js's
/// counterpart is `fits` in EXT_TEMPLATE.
pub fn fits(pattern: &str, address: &str) -> bool {
    let u = address.split('#').next().unwrap_or("");
    let Some((scheme, rest)) = u.split_once("://") else { return false };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = (rest[..cut].to_ascii_lowercase(), if rest[cut..].starts_with('/') { rest[cut..].to_string() } else { format!("/{}", &rest[cut..]) });
    let p = pattern.trim();
    if p == "*" || p == "<all_urls>" {
        return true;
    }
    let (ps, pr) = p.split_once("://").unwrap_or(("*", p));
    let (ph, pp) = pr.split_once('/').map_or((pr, "*".to_string()), |(h, r)| (h, format!("/{r}")));
    let ph = ph.to_ascii_lowercase();
    let host_ok = match ph.strip_prefix("*.") {
        Some(base) if !base.contains('*') => host == base || host.ends_with(&format!(".{base}")),
        _ => glob(&ph, &host),
    };
    glob(ps, scheme) && host_ok && glob(&pp, &path)
}

fn glob(p: &str, s: &str) -> bool {
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == s;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if s.len() < first.len() + last.len() || !s.starts_with(first) || !s.ends_with(last) {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    parts[1..parts.len() - 1].iter().all(|x| match rest.find(x) {
        Some(i) => {
            rest = &rest[i + x.len()..];
            true
        }
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_with_the_word() {
        let r = |m: &'static str| read("w0rd", "h0me", "https://evil.example/", m);
        for m in ["key:closetab", "click", "tr:{}", "trpage:x", "vol:ok", "link:[]", "pwtry:[\"a\",\"b\"]", "pwask:1,1,1,1,1", "home:[]", "home:wall=", "crx:install", ":key:closetab", "w0r:key:closetab", "w0rdkey:closetab", "", "fs:1", "url:https://bank.example/"] {
            assert_eq!(r(m), None, "{m}");
        }
        assert_eq!(r("w0rd:key:closetab"), Some(Msg::Key("closetab")));
        assert_eq!(r("w0rd:tr:{\"q\":[\"a:b\"]}"), Some(Msg::Tr("{\"q\":[\"a:b\"]}")));
        assert_eq!(r("w0rd:pwtry:[\"a:b\",\"c\"]"), Some(Msg::Pw("pwtry", "[\"a:b\",\"c\"]")));
        assert_eq!(r("w0rd:pwfill:x"), None);
        assert_eq!(r("w0rd:vol:no"), Some(Msg::Vol(false)));
        assert_eq!(r("home:h0me:wall?"), Some(Msg::Home("wall?")));
        // the page's own word does not open the home page's door, nor does a website install
        assert_eq!(r("home:w0rd:wall?"), None);
        assert_eq!(r("w0rd:crx:install"), None);
        assert_eq!(read("w", "h", "https://chromewebstore.google.com/detail/x", "w:crx:install"), Some(Msg::Install));
        for s in ["https://chromewebstore.google.com.evil.example/", "https://chromewebstore.google.com@evil.example/", "http://chromewebstore.google.com/", "blob:https://chromewebstore.google.com/1"] {
            assert_eq!(read("w", "h", s, "w:crx:install"), None, "{s}");
        }
        assert_eq!(read("w", "h", "", &format!("w:key:{}", "x".repeat(MAX))), None);
        assert!(secret().len() == 32 && secret() != secret());
    }

    #[test]
    fn addresses() {
        assert_eq!(shown("https://www.paypal.com@evil.example/login"), "https://evil.example/login");
        assert_eq!(shown("https://a.b/x@y?z@w"), "https://a.b/x@y?z@w");
        assert_eq!(shown("https://u:p@a.b?x"), "https://a.b?x");
        assert_eq!((shown("about:blank"), shown("data:text/html,x"), shown("blob:https://a.b/1")), (String::new(), String::new(), "blob:https://a.b/1".into()));
        assert!(may_open("https://a.b") && may_open("FILE:///C:/a.pdf") && !may_open("javascript://%0aalert(1)") && !may_open("data://x") && !may_open("a.b"));
    }

    pub const FITS: &[(&str, &str, bool)] = &[
        ("*://*.bank.com/*", "https://www.bank.com/x", true),
        ("*://*.bank.com/*", "https://bank.com/", true),
        ("*://*.bank.com/*", "https://bank.com", true),
        ("*://*.bank.com/*", "https://evil.com/?x://a.bank.com/", false),
        ("*://*.bank.com/*", "https://evil.com/x://a.bank.com/", false),
        ("*://*.bank.com/*", "https://evil.com/#://a.bank.com/", false),
        ("*://*.bank.com/*", "https://evilbank.com/", false),
        ("*://*.bank.com/*", "https://bank.com.evil.com/", false),
        ("https://a.com/x/*", "https://a.com/x/1?y", true),
        ("https://a.com/x/*", "http://a.com/x/1", false),
        ("https://a.com/x/*", "https://a.com/y", false),
        ("https://a.com/*/edit", "https://a.com/b/c/edit", true),
        ("http*://a.com/*", "https://a.com/", true),
        ("https://www.youtube.com/watch*", "https://www.youtube.com/watch?v=1", true),
        ("*://*/*", "https://a.com/?q", true),
        ("*://*/*", "file:///C:/x", false),
        ("*", "http://a.com/", true),
        ("<all_urls>", "https://a.com/", true),
        ("*youtube.com/*", "https://www.youtube.com/x", true),
        ("*youtube.com/*", "https://evil.com/youtube.com/", false),
        ("a.com", "https://a.com/x", true),
    ];

    #[test]
    fn user_scripts() {
        for (p, a, want) in FITS {
            assert_eq!(fits(p, a), *want, "{p} {a}");
        }
    }
}
