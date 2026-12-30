//! Which pictures a website names as its logo. Used by Windows and Android.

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
pub fn candidates(base: &str, html: &str) -> Vec<String> {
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
}
