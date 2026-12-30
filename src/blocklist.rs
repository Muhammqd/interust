//! Ads and trackers inside of websites: which servers a page may not talk to.
//! Used by Android; made so that Windows can use it too.

use crate::popups::{site, sorted_has, suffixes};
use crate::{host_of, lists};

/// HaGeZi's list "Multi light" (GPL-3.0): ads, trackers and the like, sorted, one domain in each line,
/// without its comments. It is searched where it lies in the program file and takes next to no memory.
const LIST: &str = include_str!("../assets/ad-domains.txt");

/// On these sites the player or the whole page stops when an ad server cannot be reached.
/// Their ads are skipped inside the page instead.
const ALONE: [&str; 3] = ["youtube.com", "youtube-nocookie.com", "google.com"];

/// May a page of `page` (an address) not load anything from the address `url`?
pub fn stops(url: &str, page: &str, ads: bool, trackers: bool) -> bool {
    if !(ads || trackers) {
        return false;
    }
    let (to, from) = (host_of(url), host_of(page));
    // a website's own server is its own business
    if to.is_empty() || from.is_empty() || site(&to) == site(&from) || ALONE.contains(&site(&from)) {
        return false;
    }
    let found = suffixes(&to).any(|d| (ads && lists::AD_DOMAINS.contains(&d)) || (trackers && lists::TRACKER_DOMAINS.contains(&d)) || sorted_has(LIST, d));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_sorted() {
        let v: Vec<&str> = LIST.lines().collect();
        assert!(v.len() > 90_000 && v.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
        assert!(v.iter().step_by(89).chain([&v[0], &v[v.len() - 1]]).all(|d| sorted_has(LIST, d)));
        assert!(v.iter().all(|d| d.contains('.') && !d.contains(['*', '#', ' '])));
    }
    #[test]
    fn what_is_stopped() {
        let p = "https://news.example/a";
        for u in ["https://securepubads.g.doubleclick.net/tag/js/gpt.js", "https://ib.adnxs.com/x", "https://cdn.taboola.com/libtrc/x.js", "https://www.googletagmanager.com/gtm.js", "https://a.b.criteo.com/", "wss://x.hotjar.com/ws"] {
            assert!(stops(u, p, true, true), "{u}");
        }
        for u in ["https://news.example/ad.js", "https://cdn.news.example/x", "https://fonts.gstatic.com/x", "https://cdn.jsdelivr.net/x", "https://code.jquery.com/x", "https://www.youtube.com/embed/1", "https://i.ytimg.com/x", "https://www.google.com/recaptcha/api.js", "https://js.stripe.com/v3", "https://www.paypal.com/sdk/js", "https://challenges.cloudflare.com/x", "https://upload.wikimedia.org/x", "https://ajax.googleapis.com/x", "https://static.cdninstagram.com/x", "https://accounts.google.com/gsi/client", "data:x", "", "https://"] {
            assert!(!stops(u, p, true, true), "{u}");
        }
        // YouTube's player waits for its ad servers
        assert!(!stops("https://googleads.g.doubleclick.net/pagead/id", "https://m.youtube.com/watch?v=1", true, true));
        assert!(!stops("https://ib.adnxs.com/x", p, false, false) && !stops("https://ib.adnxs.com/x", "https://www.adnxs.com/", true, true));
    }
    #[test]
    fn fast_enough() {
        let t = std::time::Instant::now();
        for i in 0..20_000 {
            std::hint::black_box(stops(&format!("https://a{i}.b.c.example{}.com/x", i % 97), "https://news.example/", true, true));
        }
        println!("{:?} for each request", t.elapsed() / 20_000);
        assert!(t.elapsed().as_secs() < 10);
    }
}
