//! Ads that open when something is clicked: which popups and redirects a website gets.
//!
//! A browser cannot see from a new window alone whether it is an ad, so the page says which link
//! was really under the mouse (`link:` in page.js). A window that leads to another website and
//! belongs to no such link is an ad until the user says otherwise, and so is a page that jumps to
//! another website right after a popup or after a click on nothing at all.

use crate::{host_of, lists};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// HaGeZi's Pop-Up Ads list (GPL-3.0): sorted, one domain in each line. It stays inside the
/// program file and is searched there, so it takes next to no memory.
const LIST: &str = include_str!("../assets/popup-domains.txt");

/// Sign-in, payment and other large sites that popups lead to for good reasons.
const GOOD: &[&str] = &[
    "google.com", "youtube.com", "youtu.be", "apple.com", "icloud.com", "microsoft.com", "live.com", "office.com",
    "microsoftonline.com", "facebook.com", "messenger.com", "instagram.com", "whatsapp.com", "x.com", "twitter.com",
    "github.com", "gitlab.com", "linkedin.com", "discord.com", "telegram.org", "reddit.com", "pinterest.com",
    "tiktok.com", "twitch.tv", "steampowered.com", "steamcommunity.com", "spotify.com", "yahoo.com", "vk.com",
    "wikipedia.org", "canva.com", "dropbox.com", "zoom.us", "notion.so", "paypal.com", "stripe.com", "adyen.com",
    "klarna.com", "okta.com", "auth0.com", "onelogin.com", "duosecurity.com",
];

const SECOND: [&str; 11] = ["co", "com", "org", "net", "gov", "edu", "ac", "gob", "or", "ne", "go"];
/// Places where every customer has a name of their own in front.
const SHARED: &[&str] = &[
    "blogspot.com", "github.io", "gitlab.io", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "netlify.app",
    "vercel.app", "herokuapp.com", "onrender.com", "weebly.com", "wordpress.com", "wixsite.com", "cloudfront.net",
    "amazonaws.com", "azurewebsites.net", "translate.goog", "r2.dev", "b-cdn.net",
];

const LINK_TIME: Duration = Duration::from_secs(4);
/// how long after a popup, or a click on nothing, a jump to another site is taken for an ad
const JUMP_TIME: Duration = Duration::from_secs(3);
const FRESH_TIME: Duration = Duration::from_secs(8);

pub fn suffixes(host: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(host);
    std::iter::from_fn(move || {
        let now = rest?;
        rest = now.split_once('.').map(|x| x.1);
        now.contains('.').then_some(now)
    })
}

fn in_list(d: &str) -> bool {
    sorted_has(LIST, d)
}
/// Is there a line `d` in this sorted text?
pub fn sorted_has(list: &str, d: &str) -> bool {
    let b = list.as_bytes();
    let (mut lo, mut hi) = (0, b.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        let from = b[..mid].iter().rposition(|c| *c == b'\n').map_or(0, |p| p + 1);
        let to = b[mid..].iter().position(|c| *c == b'\n').map_or(b.len(), |p| mid + p);
        match b[from..to].cmp(d.as_bytes()) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => lo = to + 1,
            std::cmp::Ordering::Greater => hi = from,
        }
    }
    false
}

/// A server that is known for ads. The ones that are left out of the network block are reached on
/// purpose too (sponsored results), so they are not counted here either.
pub fn listed(host: &str) -> bool {
    suffixes(host).any(|d| (lists::AD_DOMAINS.contains(&d) && !lists::NO_DNS_BLOCK.contains(&d)) || in_list(d))
}

/// Is that a name under which everybody can get one of their own (github.io, co.uk)?
pub fn shared(host: &str) -> bool {
    let (a, b) = host.split_once('.').unwrap_or((host, ""));
    SHARED.contains(&host) || (b.len() == 2 && SECOND.contains(&a))
}

/// example.co.uk for www.shop.example.co.uk
pub fn site(host: &str) -> &str {
    let dots: Vec<usize> = host.rmatch_indices('.').map(|x| x.0).collect();
    if host.parse::<std::net::IpAddr>().is_ok() || dots.len() < 2 {
        return host;
    }
    let two = &host[dots[1] + 1..];
    let (second, last) = two.split_once('.').unwrap_or((two, ""));
    let deep = SHARED.contains(&two)
        || (last.len() == 2 && SECOND.contains(&second));
    match (deep, dots.get(2)) {
        (false, _) => two,
        (true, Some(d)) => &host[d + 1..],
        (true, None) => host,
    }
}

fn good(host: &str) -> bool {
    suffixes(host).any(|d| GOOD.contains(&d))
}

#[derive(Default)]
struct Guard {
    on: bool,
    /// hosts with the shields turned off
    off: Vec<String>,
    /// sites whose popups the user allows
    allowed: Vec<String>,
    /// listed hosts the user went to on purpose, until the browser closes
    wanted: Vec<String>,
    /// real links that were just clicked, by tab
    links: Vec<(u64, Instant, Vec<String>)>,
    /// tabs that just opened their own next page in a new window (the old trick: the wanted page
    /// comes in the new tab, and this one turns into an ad), or where nothing at all was clicked
    odd: HashMap<u64, Instant>,
    /// the host each tab is at
    at: HashMap<u64, String>,
    /// tabs a website opened: when, from which site, and whether no link was behind it
    fresh: HashMap<u64, (Instant, String, bool)>,
}

thread_local!(static G: RefCell<Guard> = RefCell::new(Guard::default()));

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Say {
    /// a real link, opened by one click
    Link,
    /// open it; `true`: but it may not lead on to another site by itself
    Open(bool),
    /// the word about the clicked link may still be on its way
    Wait,
    Ad,
}

impl Guard {
    fn free(&self, host: &str) -> bool {
        !self.on || self.off.iter().any(|h| h == host) || self.allowed.iter().any(|s| s == site(host))
    }

    fn link(&self, tab: u64, url: &str) -> Option<usize> {
        let host = host_of(url);
        self.links.iter().position(|(t, at, l)| {
            *t == tab && at.elapsed() < LINK_TIME && l.iter().any(|x| x == url || host_of(x) == host)
        })
    }

    fn popup(&mut self, tab: u64, page: &str, url: &str) -> Say {
        let (from, to) = (host_of(page), host_of(url));
        if from.is_empty() || !page.starts_with("http") || self.free(&from) {
            return Say::Open(false);
        }
        if listed(&to) && !self.wanted.contains(&to) {
            return Say::Ad;
        }
        if let Some(i) = self.link(tab, url) {
            self.links.remove(i);
            return Say::Link;
        }
        if good(&from) || good(&to) {
            return Say::Open(false);
        }
        if site(&from) == site(&to) {
            return Say::Open(true);
        }
        Say::Wait
    }

    fn navigation(&mut self, tab: u64, url: &str) -> bool {
        if !url.starts_with("http") {
            return true;
        }
        let to = host_of(url);
        let from = self.at.get(&tab).cloned().unwrap_or_default();
        let fresh = self.fresh.get(&tab).filter(|f| f.0.elapsed() < FRESH_TIME).cloned();
        let home = fresh.as_ref().map(|f| f.1.clone()).unwrap_or_default(); // the site that opened this tab
        let same = !from.is_empty() && site(&from) == site(&to);
        if !same && !self.wanted.contains(&to) && self.on && !self.free(&from) && !(fresh.is_some() && self.free(&home)) {
            if listed(&to) {
                return false;
            }
            if !good(&to) && !good(&from) && self.link(tab, url).is_none() {
                let odd = self.odd.get(&tab).is_some_and(|t| t.elapsed() < JUMP_TIME);
                if odd && !from.is_empty() {
                    return false;
                }
                if fresh.is_some_and(|f| f.2 && f.1 != site(&to)) {
                    return false;
                }
            }
        }
        self.at.insert(tab, to);
        true
    }
}

pub fn set(on: bool, off: &[String], allowed: &[String]) {
    G.with(|g| {
        let mut g = g.borrow_mut();
        g.on = on;
        g.off = off.to_vec();
        g.allowed = allowed.to_vec();
    });
}

/// The page's word about a click: the addresses behind it, or an empty list for a click on nothing.
pub fn clicked(tab: u64, json: &str) {
    let Ok(l) = serde_json::from_str::<Vec<String>>(json) else { return };
    G.with(|g| {
        let mut g = g.borrow_mut();
        g.links.retain(|x| x.1.elapsed() < LINK_TIME);
        g.fresh.remove(&tab); // the user is at work in it now
        if l.is_empty() {
            g.odd.insert(tab, Instant::now());
        } else if g.links.len() < 40 {
            g.links.push((tab, Instant::now(), l.into_iter().take(8).collect()));
        }
    });
}

/// A page asked for a new window (called at once, before the page can go on).
pub fn asked(tab: u64, url: &str) {
    G.with(|g| {
        let mut g = g.borrow_mut();
        let own = g.at.get(&tab).is_some_and(|h| site(h) == site(&host_of(url)));
        if own || g.link(tab, url).is_some() {
            g.odd.insert(tab, Instant::now());
        }
    });
}

pub fn popup(tab: u64, page: &str, url: &str) -> Say {
    G.with(|g| g.borrow_mut().popup(tab, page, url))
}

/// Is it sure at once that this window will not open? (`popup` says the same then.)
pub fn never(tab: u64, url: &str) -> bool {
    G.with(|g| {
        let g = g.borrow();
        let (from, to) = (g.at.get(&tab).map(String::as_str).unwrap_or_default(), host_of(url));
        !from.is_empty() && !g.free(from) && listed(&to) && !g.wanted.contains(&to)
    })
}

/// Is there a link to `url` that was just clicked in this tab?
pub fn has_link(tab: u64, url: &str) -> bool {
    G.with(|g| g.borrow().link(tab, url).is_some())
}

/// May this tab go there?
pub fn navigation(tab: u64, url: &str) -> bool {
    G.with(|g| g.borrow_mut().navigation(tab, url))
}

/// The user, not a page, sends this tab there.
pub fn wanted(tab: u64, url: &str) {
    let host = host_of(url);
    G.with(|g| {
        let mut g = g.borrow_mut();
        g.odd.remove(&tab);
        g.at.remove(&tab);
        g.fresh.remove(&tab);
        if listed(&host) && !g.wanted.contains(&host) {
            g.wanted.push(host);
        }
    });
}

/// Tab `id` is about to be opened by a page.
pub fn fresh(id: u64, page: &str, strict: bool) {
    let from = site(&host_of(page)).to_string();
    G.with(|g| g.borrow_mut().fresh.insert(id, (Instant::now(), from, strict)));
}

pub fn is_fresh(id: u64) -> bool {
    G.with(|g| g.borrow().fresh.get(&id).is_some_and(|f| f.0.elapsed() < FRESH_TIME))
}

pub fn closed(id: u64) {
    G.with(|g| {
        let mut g = g.borrow_mut();
        g.odd.remove(&id);
        g.at.remove(&id);
        g.fresh.remove(&id);
        g.links.retain(|x| x.0 != id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "https://movies.example/watch/1";

    fn guard() -> Guard {
        let mut g = Guard { on: true, ..Default::default() };
        assert!(g.navigation(1, P));
        g
    }
    fn link(g: &mut Guard, u: &str) {
        g.links.push((1, Instant::now(), vec![u.into()]));
    }

    #[test]
    fn list_is_sorted_and_found() {
        let v: Vec<&str> = LIST.lines().collect();
        assert!(v.len() > 50_000 && v.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
        for d in v.iter().step_by(97).chain([&v[0], &v[v.len() - 1]]) {
            assert!(in_list(d), "{d}");
        }
        assert!(listed("popads.net") && listed("a.b.effectivegatecpm.com") && listed("serve.popads.net"));
        for d in ["google.com", "www.youtube.com", "wikipedia.org", "com", "net", "", "notpopads.net", "googleadservices.com"] {
            assert!(!listed(d), "{d}");
        }
        for d in GOOD {
            assert!(!listed(d), "{d}");
        }
    }

    #[test]
    fn sites() {
        assert_eq!(site("www.shop.example.co.uk"), "example.co.uk");
        assert_eq!(site("a.b.example.com"), "example.com");
        assert_eq!(site("me.github.io"), "me.github.io");
        assert_eq!(site("x.me.github.io"), "me.github.io");
        assert_eq!(site("moh.gov.iq"), "moh.gov.iq");
        assert_eq!(site("192.168.1.5"), "192.168.1.5");
        assert_eq!(site("localhost"), "localhost");
    }

    #[test]
    fn popups() {
        let mut g = guard();
        assert_eq!(g.popup(1, P, "https://unknown-ad.example.net/x"), Say::Wait);
        assert_eq!(g.popup(1, P, "https://popads.net/x"), Say::Ad);
        assert_eq!(g.popup(1, P, "https://accounts.google.com/o/oauth2"), Say::Open(false));
        assert_eq!(g.popup(1, P, "https://movies.example/player"), Say::Open(true));
        link(&mut g, "https://news.example.org/a");
        // the ad of the same click is not the link
        assert_eq!(g.popup(1, P, "https://unknown-ad.example.net/x"), Say::Wait);
        assert_eq!(g.popup(1, P, "https://news.example.org/a"), Say::Link);
        // and one click opens one window
        assert_eq!(g.popup(1, P, "https://news.example.org/a"), Say::Wait);
        // a real link to a known ad server is still an ad
        link(&mut g, "https://popads.net/x");
        assert_eq!(g.popup(1, P, "https://popads.net/x"), Say::Ad);
        g.allowed.push("movies.example".into());
        assert_eq!(g.popup(1, "https://www.movies.example/", "https://popads.net/x"), Say::Open(false));
        g.allowed.clear();
        g.on = false;
        assert_eq!(g.popup(1, P, "https://popads.net/x"), Say::Open(false));
    }

    #[test]
    fn redirects() {
        let mut g = guard();
        // ordinary jumps to other sites work: log-in pages, payment pages, link shorteners
        assert!(g.navigation(1, "https://login.other-company.example.net/"));
        assert!(g.navigation(1, P));
        assert!(!g.navigation(1, "https://serve.popads.net/go"));
        // the page moves itself to an ad while the wanted page opens in a new tab
        g.odd.insert(1, Instant::now());
        assert!(!g.navigation(1, "https://casino.example.net/"));
        assert!(g.navigation(1, "https://movies.example/watch/2"));
        assert!(g.navigation(1, "https://www.paypal.com/pay"));
        g.at.insert(1, "movies.example".into());
        link(&mut g, "https://casino.example.net/");
        assert!(g.navigation(1, "https://casino.example.net/"));
    }

    #[test]
    fn popup_that_turns_into_an_ad() {
        let mut g = guard();
        g.fresh.insert(2, (Instant::now(), "movies.example".into(), true));
        assert!(g.navigation(2, "https://movies.example/out"));
        assert!(!g.navigation(2, "https://casino.example.net/"));
        // but a link such as movies.example/out/123 may lead away
        g.fresh.insert(3, (Instant::now(), "movies.example".into(), false));
        assert!(g.navigation(3, "https://movies.example/out"));
        assert!(g.navigation(3, "https://imdb.example.net/"));
        assert!(!g.navigation(3, "https://popads.net/"));
    }

    #[test]
    fn surely_no_window() {
        let ad = LIST.lines().nth(5).unwrap();
        set(true, &[], &[]);
        let url = format!("https://{ad}/x");
        assert!(!never(901, &url), "nothing is known of this tab");
        assert!(navigation(901, "https://news.example/"));
        assert!(never(901, &url) && !never(901, "https://accounts.google.com/gsi/select") && !never(901, "about:blank"));
        assert_eq!(popup(901, "https://news.example/", &url), Say::Ad);
        set(true, &[], &["news.example".into()]);
        assert!(!never(901, &url), "the user allows this site's popups");
        set(false, &[], &[]);
        assert!(!never(901, &url));
        set(true, &[], &[]);
        wanted(902, &url);
        assert!(!never(901, &url), "the user went there on purpose");
        closed(901);
    }
}
