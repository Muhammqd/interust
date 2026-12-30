//! Saved passwords. They are in one file, passwords.bin, which Windows locks for this user of this computer
//! (DPAPI): copied to another computer it is of no use. In memory there are only the addresses and the user
//! names; a password is read when it is needed, and wiped afterwards.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MOST: usize = 10_000;
/// No real one is longer; a page must not fill the file.
const USER: usize = 320;
const PASS: usize = 1000;

/// A text that is wiped from memory when it is no longer needed, and that is never printed.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);
impl Secret {
    pub fn new(s: String) -> Self {
        Secret(s)
    }
    pub fn text(&self) -> &str {
        &self.0
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        wipe(unsafe { self.0.as_bytes_mut() });
    }
}
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("(hidden)")
    }
}
pub fn wipe(b: &mut [u8]) {
    for x in b {
        // (the compiler may not leave this out)
        unsafe { std::ptr::write_volatile(x, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Entry {
    /// "https://example.com", as `origin` gives it
    #[serde(rename = "o")]
    pub site: String,
    #[serde(rename = "u")]
    pub user: String,
    #[serde(rename = "p")]
    pub pass: Secret,
    /// when it was saved, in seconds since 1970
    #[serde(rename = "t", default)]
    pub time: u64,
}
#[derive(Serialize, Deserialize, Default)]
struct Book {
    #[serde(default)]
    list: Vec<Entry>,
    /// sites where the question "Save password?" is not wanted
    #[serde(default)]
    never: Vec<String>,
}

/// Where a password belongs: scheme, host and port. Only for websites.
pub fn origin(address: &str) -> Option<String> {
    let low = address.get(..8).unwrap_or(address).to_ascii_lowercase();
    if !low.starts_with("http://") && !low.starts_with("https://") {
        return None;
    }
    let u = url::Url::parse(address).ok()?;
    u.host_str().filter(|h| !h.is_empty())?;
    Some(u.origin().ascii_serialization())
}
/// "example.com" of "https://www.example.com"; http stays to be seen.
pub fn name(site: &str) -> &str {
    let s = site.strip_prefix("https://").unwrap_or(site);
    s.strip_prefix("www.").unwrap_or(s)
}

/// The website it is part of: "example.com" of "https://login.example.com:8443".
fn whole(site: &str) -> &str {
    let h = site.split_once("://").map_or(site, |x| x.1);
    crate::popups::site(h.rsplit_once(':').map_or(h, |x| x.0))
}

/// May a password of `saved` be offered on `page`? The same address, or the usual other names of one website
/// (www.example.com and login.example.com). Others that share an ending can belong to other people.
pub fn fits(saved: &str, page: &str) -> bool {
    if saved == page {
        return true;
    }
    // what was saved without encryption may be used with it, but never the other way round
    let (Some(p), Some(s)) = (page.strip_prefix("https://"), saved.strip_prefix("https://").or(saved.strip_prefix("http://"))) else { return false };
    if p == s {
        return true;
    }
    match (saved.starts_with("https://"), main_part(s), main_part(p)) {
        (true, Some(a), Some(b)) => a == b,
        _ => false,
    }
}
/// "example.com" of "login.example.com"; none if what is in front is not one of the usual names.
fn main_part(host: &str) -> Option<&str> {
    const USUAL: [&str; 24] = ["www", "m", "mobile", "web", "touch", "login", "signin", "signup", "accounts", "account", "auth", "id", "sso", "secure", "my", "app", "en", "ar", "de", "fr", "es", "tr", "idmsa", "passport"];
    if host.contains(':') || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    match host.split_once('.') {
        // (on a service where everybody gets a name, two names are two people)
        Some((first, rest)) if USUAL.contains(&first) && rest.contains('.') => (!crate::popups::shared(rest)).then_some(rest),
        // "co.uk" or "com" is no website
        _ if host.contains('.') => Some(host),
        _ => None,
    }
}

#[derive(PartialEq, Debug)]
pub enum Known {
    /// exactly this one is there
    Same,
    /// the user is there with another password
    Other,
    No,
}
#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub struct Count {
    pub new: usize,
    /// changed, or with another password in the file
    pub other: usize,
    pub same: usize,
    /// lines that are not for a website
    pub left: usize,
}

#[derive(Default)]
pub struct Vault {
    file: PathBuf,
    /// address and user of each, sorted
    keys: Vec<(String, String)>,
    never: Vec<String>,
    read: bool,
    /// the file is there, but Windows does not open it
    locked: bool,
}
impl Vault {
    pub fn new(dir: &Path) -> Self {
        Vault { file: dir.join("passwords.bin"), ..Default::default() }
    }
    fn book(&self) -> Result<Book, String> {
        let raw = match std::fs::read(&self.file) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Book::default()),
            Err(e) => return Err(format!("The file with the passwords could not be read ({e}).")),
        };
        let mut open = imp::open(&raw).ok_or("Windows does not open the saved passwords. They can only be read by the Windows account that saved them.")?;
        let b = serde_json::from_slice(&open).map_err(|_| "The file with the passwords is damaged.".to_string());
        wipe(&mut open);
        b
    }
    fn keep(&mut self, mut b: Book) -> Result<(), String> {
        // (all names of one website together)
        b.list.sort_by(|a, c| (whole(&a.site), &a.site, &a.user).cmp(&(whole(&c.site), &c.site, &c.user)));
        let bad = || "The passwords could not be saved.".to_string();
        // (big enough from the start, or pieces of it would stay behind when it grows)
        let mut plain = Vec::with_capacity(b.list.iter().map(|e| 80 + 6 * (e.site.len() + e.user.len() + e.pass.0.len())).sum::<usize>() + b.never.iter().map(|n| 8 + n.len()).sum::<usize>() + 100);
        serde_json::to_writer(&mut plain, &b).map_err(|_| bad())?;
        let shut = imp::shut(&plain);
        wipe(&mut plain);
        let shut = shut.ok_or_else(bad)?;
        if self.locked {
            // what Windows does not open now may be of use again one day
            let _ = std::fs::rename(&self.file, self.file.with_extension("old"));
        }
        // written beside it first: whatever happens, one of the two is whole
        let new = self.file.with_extension("new");
        let put = || -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&new)?;
            f.write_all(&shut)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&new, &self.file)
        };
        put().map_err(|e| format!("The passwords could not be saved ({e})."))?;
        self.locked = false;
        self.learn(&b);
        Ok(())
    }
    fn learn(&mut self, b: &Book) {
        self.keys = b.list.iter().map(|e| (e.site.clone(), e.user.clone())).collect();
        self.never = b.never.clone();
        self.read = true;
    }
    /// Reads once which ones there are.
    fn look(&mut self) {
        if !self.read {
            match self.book() {
                Ok(b) => self.learn(&b),
                Err(_) => (self.locked, self.read) = (true, true),
            }
        }
    }
    fn change<T>(&mut self, f: impl FnOnce(&mut Book) -> T) -> Result<T, String> {
        self.look();
        // (it may have been only for a moment that it did not open)
        let mut b = match self.book() {
            Ok(b) => {
                self.locked = false;
                b
            }
            Err(_) if self.locked => Book::default(),
            Err(e) => return Err(e),
        };
        let r = f(&mut b);
        self.keep(b)?;
        Ok(r)
    }

    pub fn is_locked(&mut self) -> bool {
        self.look();
        self.locked
    }
    /// Tries once more, if they did not open.
    #[allow(dead_code)]
    pub fn again(&mut self) {
        if self.is_locked() {
            (self.locked, self.read) = (false, false);
            self.look();
        }
    }
    /// All of them: address and user.
    pub fn all(&mut self) -> &[(String, String)] {
        self.look();
        &self.keys
    }
    /// The same, if they were read already.
    #[allow(dead_code)]
    pub fn keys(&self) -> &[(String, String)] {
        &self.keys
    }
    pub fn never(&mut self) -> &[String] {
        self.look();
        &self.never
    }
    /// What can be offered on this page: those of exactly this address first.
    pub fn fitting(&mut self, page: &str) -> Vec<(String, String)> {
        self.look();
        let mut v: Vec<_> = self.keys.iter().filter(|k| fits(&k.0, page)).cloned().collect();
        v.sort_by_key(|k| (k.0 != page, name(&k.0).len()));
        // the same person at another name of the website only once
        let mut seen: Vec<String> = Vec::new();
        v.retain(|k| k.0 == page || !seen.contains(&k.1) && { seen.push(k.1.clone()); true });
        let own: Vec<String> = v.iter().filter(|k| k.0 == page).map(|k| k.1.clone()).collect();
        v.retain(|k| k.0 == page || !own.contains(&k.1));
        v
    }
    pub fn get(&self, site: &str, user: &str) -> Option<Secret> {
        self.book().ok()?.list.iter().find(|e| e.site == site && e.user == user).map(|e| e.pass.clone())
    }
    /// Is what was typed on that page known?
    pub fn known(&mut self, page: &str, user: &str, pass: &Secret) -> Known {
        let fit = self.fitting(page);
        if fit.is_empty() {
            return Known::No;
        }
        let Ok(b) = self.book() else { return Known::No };
        let l: Vec<&Entry> = b.list.iter().filter(|e| fits(&e.site, page) && (e.user == user || user.is_empty())).collect();
        if l.iter().any(|e| e.pass == *pass) {
            Known::Same
        } else if user.is_empty() || l.is_empty() {
            Known::No
        } else {
            Known::Other
        }
    }
    /// Keeps it; the one that this user has there is replaced.
    pub fn save(&mut self, page: &str, user: &str, pass: Secret, time: u64) -> Result<(), String> {
        let (page, user) = (page.to_string(), user.to_string());
        self.change(|b| {
            b.never.retain(|n| *n != page);
            // where it was offered from is where it is changed
            let at = b.list.iter().position(|e| e.site == page && e.user == user).or_else(|| b.list.iter().position(|e| e.user == user && fits(&e.site, &page)));
            match at {
                Some(i) => (b.list[i].pass, b.list[i].time) = (pass, time),
                None if b.list.len() < MOST => b.list.push(Entry { site: page, user, pass, time }),
                None => {}
            }
        })
    }
    pub fn remove(&mut self, site: &str, user: &str) -> Result<(), String> {
        self.change(|b| b.list.retain(|e| !(e.site == site && e.user == user)))
    }
    pub fn clear(&mut self) -> Result<(), String> {
        self.change(|b| b.list.clear())
    }
    pub fn set_never(&mut self, site: &str, on: bool) -> Result<(), String> {
        self.change(|b| {
            b.never.retain(|n| n != site);
            if on && b.never.len() < MOST {
                b.never.push(site.into());
            }
        })
    }
    /// What would change if these came in.
    pub fn compare(&self, l: &[Entry]) -> Result<Count, String> {
        let b = if self.locked { Book::default() } else { self.book()? };
        let have: std::collections::HashMap<_, _> = b.list.iter().map(|e| ((&e.site, &e.user), &e.pass)).collect();
        let mut c = Count::default();
        for e in l {
            match have.get(&(&e.site, &e.user)) {
                Some(p) if **p == e.pass => c.same += 1,
                Some(_) => c.other += 1,
                None => c.new += 1,
            }
        }
        Ok(c)
    }
    /// `replace`: the password in the file counts when the user is there with another one.
    pub fn add_all(&mut self, l: Vec<Entry>, replace: bool) -> Result<(), String> {
        self.change(|b| {
            let mut at: std::collections::HashMap<(String, String), usize> = b.list.iter().enumerate().map(|(i, e)| ((e.site.clone(), e.user.clone()), i)).collect();
            for e in l {
                match at.get(&(e.site.clone(), e.user.clone())) {
                    Some(i) if replace => b.list[*i] = e,
                    Some(_) => {}
                    None if b.list.len() < MOST => {
                        at.insert((e.site.clone(), e.user.clone()), b.list.len());
                        b.list.push(e);
                    }
                    None => {}
                }
            }
        })
    }
    /// All of them as a file that other browsers read.
    pub fn table(&self) -> Result<Vec<u8>, String> {
        let b = self.book()?;
        let mut out = Vec::with_capacity(b.list.iter().map(|e| 40 + 2 * (3 * e.site.len() + e.user.len() + e.pass.0.len())).sum::<usize>() + 60);
        out.extend_from_slice(b"name,url,username,password\r\n");
        for e in &b.list {
            for (i, x) in [name(&e.site), &format!("{}/", e.site), &e.user, e.pass.text()].into_iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                out.push(b'"');
                for c in x.bytes() {
                    if c == b'"' {
                        out.push(c);
                    }
                    out.push(c);
                }
                out.push(b'"');
            }
            out.extend_from_slice(b"\r\n");
        }
        Ok(out)
    }
}

/// Is that something a page may give us to keep?
pub fn sound(user: &str, pass: &str) -> bool {
    !pass.is_empty() && pass.chars().count() <= PASS && user.chars().count() <= USER && !user.chars().any(char::is_control) && !pass.contains(['\0', '\n', '\r'])
}

/// The file that another browser or password program has written.
pub fn read_table(raw: &[u8]) -> Result<(Vec<Entry>, usize), String> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let text = std::str::from_utf8(raw).map_err(|_| "This file was changed by another program. Export the passwords again and choose the new file.")?;
    let first = text.lines().next().unwrap_or("");
    // (Excel writes ; in many countries)
    let sep = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let mut rows = rows(text, sep).into_iter();
    let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.text().trim().to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let url = find(&["url", "login_uri", "website", "web site", "login url", "urls", "uri", "website address"]);
    let user = find(&["username", "login_username", "user name", "login", "user", "login name", "email"]);
    let pass = find(&["password", "login_password", "pass"]);
    let (Some(url), Some(pass)) = (url, pass) else {
        return Err("There are no passwords in this file. Choose the CSV file that the other browser saved with \u{201c}Export passwords\u{201d}.".into());
    };
    let (mut l, mut left): (Vec<Entry>, usize) = (Vec::new(), 0);
    let mut at = std::collections::HashMap::new();
    let get = |r: &Vec<Secret>, i: Option<usize>| i.and_then(|i| r.get(i)).cloned().unwrap_or_default();
    for r in rows {
        if r.iter().all(|x| x.text().is_empty()) {
            continue;
        }
        let (a, u, p) = (get(&r, Some(url)), get(&r, user), get(&r, Some(pass)));
        let a = a.text().trim();
        let a = if a.contains("://") { origin(a) } else if a.contains('.') && !a.contains(char::is_whitespace) { origin(&format!("https://{a}")) } else { None };
        let u = u.text().trim().to_string();
        let Some(site) = a.filter(|_| sound(&u, p.text())) else {
            left += 1;
            continue;
        };
        // the same twice: the later line
        let e = Entry { site, user: u, pass: p, time: 0 };
        match at.get(&(e.site.clone(), e.user.clone())) {
            Some(i) => l[*i] = e,
            None if l.len() < MOST => {
                at.insert((e.site.clone(), e.user.clone()), l.len());
                l.push(e);
            }
            None => left += 1,
        }
    }
    Ok((l, left))
}

fn rows(text: &str, sep: char) -> Vec<Vec<Secret>> {
    let (mut all, mut row, mut x) = (Vec::new(), Vec::new(), String::new());
    let mut c = text.chars().peekable();
    let mut quoted = false;
    let mut any = false;
    while let Some(k) = c.next() {
        if quoted {
            match k {
                '"' if c.peek() == Some(&'"') => {
                    c.next();
                    x.push('"');
                }
                '"' => quoted = false,
                _ => x.push(k),
            }
            continue;
        }
        match k {
            // (only at the start of a field: a password can have one in it)
            '"' if x.is_empty() => {
                quoted = true;
                any = true;
            }
            _ if k == sep => {
                row.push(Secret(std::mem::take(&mut x)));
                any = true;
            }
            '\r' if c.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(Secret(std::mem::take(&mut x)));
                all.push(std::mem::take(&mut row));
                any = false;
            }
            _ => {
                x.push(k);
                any = true;
            }
        }
    }
    if any || !row.is_empty() {
        row.push(Secret(x));
        all.push(row);
    }
    all
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::*;

    /// Together with it Windows opens the file; so another program does not do it by mistake.
    const WORD: &[u8] = b"Interust passwords 1";

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }
    fn take(o: CRYPT_INTEGER_BLOB) -> Option<Vec<u8>> {
        if o.pbData.is_null() {
            return None;
        }
        unsafe {
            let s = std::slice::from_raw_parts_mut(o.pbData, o.cbData as usize);
            let v = s.to_vec();
            super::wipe(s);
            let _ = LocalFree(HLOCAL(o.pbData as _));
            Some(v)
        }
    }
    pub fn shut(b: &[u8]) -> Option<Vec<u8>> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptProtectData(&blob(b), None, Some(&blob(WORD)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) }.ok()?;
        take(o)
    }
    pub fn open(b: &[u8]) -> Option<Vec<u8>> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&blob(b), None, Some(&blob(WORD)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) }.ok()?;
        take(o)
    }
}
#[cfg(not(windows))]
pub type Turn = fn(&[u8]) -> Option<Vec<u8>>;
/// On Android: what locks the file, and what opens it. Without it nothing is saved (except in tests).
#[cfg(not(windows))]
pub static LOCK: std::sync::OnceLock<(Turn, Turn)> = std::sync::OnceLock::new();
/// Something else that is short and secret (on Android: the user's key for the translator).
#[allow(dead_code)]
pub fn lock(s: &str) -> Option<Vec<u8>> {
    imp::shut(s.as_bytes())
}
#[allow(dead_code)]
pub fn unlock(b: &[u8]) -> Option<String> {
    String::from_utf8(imp::open(b)?).ok()
}
#[cfg(not(windows))]
mod imp {
    pub fn shut(b: &[u8]) -> Option<Vec<u8>> {
        match super::LOCK.get() {
            Some(l) => (l.0)(b),
            None => cfg!(test).then(|| [b"LOCK", b].concat()),
        }
    }
    pub fn open(b: &[u8]) -> Option<Vec<u8>> {
        match super::LOCK.get() {
            Some(l) => (l.1)(b),
            None if cfg!(test) => b.strip_prefix(b"LOCK").map(<[u8]>::to_vec),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> Secret {
        Secret::new(x.into())
    }
    fn vault(n: &str) -> Vault {
        let d = std::env::temp_dir().join(format!("interust-pw-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Vault::new(&d)
    }

    #[test]
    fn addresses() {
        let o = |a: &str| origin(a);
        assert_eq!(o("https://WWW.Example.com:443/login?x#y").as_deref(), Some("https://www.example.com"));
        assert_eq!(o("http://192.168.1.1:8080/").as_deref(), Some("http://192.168.1.1:8080"));
        assert_eq!(o("https://bank.com@evil.example/").as_deref(), Some("https://evil.example"));
        assert_eq!(o("https://b\u{fc}cher.example/").as_deref(), Some("https://xn--bcher-kva.example"));
        for a in ["", "blob:https://a.com/1", "data:text/html,x", "about:blank", "file:///C:/a", "chrome-extension://abc/", "android://x@com.app/", "https://", "javascript:1", "h\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"] {
            assert_eq!(o(a), None, "{a}");
        }
    }

    #[test]
    fn only_where_it_belongs() {
        for (saved, page, want) in [
            ("https://a.com", "https://a.com", true),
            ("https://www.a.com", "https://a.com", true),
            ("https://a.com", "https://login.a.com", true),
            ("https://www.facebook.com", "https://m.facebook.com", true),
            ("https://a.com", "http://a.com", false),
            ("https://www.a.com", "http://a.com", false),
            ("http://a.com", "https://a.com", true),
            ("http://www.a.com", "https://a.com", false),
            ("http://a.com", "http://www.a.com", false),
            ("https://a.com", "https://a.com:8443", false),
            ("https://a.com", "https://a.com.evil.com", false),
            ("https://a.com", "https://evil-a.com", false),
            ("https://a.com", "https://user.a.com", false),
            ("https://me.github.io", "https://evil.github.io", false),
            ("https://me.github.io", "https://login.github.io", false),
            ("https://a.co.uk", "https://b.co.uk", false),
            ("https://my.github.io", "https://login.github.io", false),
            ("https://github.io", "https://login.github.io", false),
            ("https://my.co.uk", "https://login.co.uk", false),
            ("https://login.com", "https://www.com", false),
            ("https://id.com", "https://my.com", false),
            ("https://192.168.1.1", "https://192.168.1.2", false),
            ("https://localhost", "https://localhost", true),
        ] {
            assert_eq!(fits(saved, page), want, "{saved} on {page}");
        }
    }

    #[test]
    fn kept_and_found() {
        let mut v = vault("keep");
        assert!(v.all().is_empty() && v.fitting("https://a.com").is_empty() && !v.is_locked());
        v.save("https://a.com", "me", s("one"), 1).unwrap();
        v.save("https://a.com", "you", s("two"), 1).unwrap();
        v.save("https://www.a.com", "me", s("three"), 2).unwrap(); // the same website: changed, not twice
        assert_eq!(v.all(), [("https://a.com".into(), "me".into()), ("https://a.com".into(), "you".into())]);
        assert_eq!(v.get("https://a.com", "me"), Some(s("three")));
        let raw = std::fs::read(&v.file).unwrap();
        assert!(raw.starts_with(b"LOCK"));
        let mut v = Vault { file: v.file.clone(), ..Default::default() };
        assert_eq!(v.fitting("https://login.a.com").len(), 2);
        assert_eq!(v.known("https://a.com", "me", &s("three")), Known::Same);
        assert_eq!(v.known("https://a.com", "", &s("three")), Known::Same);
        assert_eq!(v.known("https://a.com", "", &s("four")), Known::No);
        assert_eq!(v.known("https://a.com", "me", &s("four")), Known::Other);
        assert_eq!(v.known("https://a.com", "new", &s("four")), Known::No);
        assert_eq!(v.known("http://a.com", "me", &s("three")), Known::No);
        v.set_never("https://b.com", true).unwrap();
        v.set_never("https://b.com", true).unwrap();
        assert_eq!(v.never(), ["https://b.com"]);
        v.save("https://b.com", "x", s("y"), 0).unwrap();
        assert!(v.never().is_empty());
        v.remove("https://a.com", "me").unwrap();
        assert_eq!(v.get("https://a.com", "me"), None);
        assert_eq!(format!("{:?}", Entry { site: "a".into(), user: "b".into(), pass: s("topsecret"), time: 0 }).find("topsecret"), None);
        v.clear().unwrap();
        assert!(v.all().is_empty());
    }

    #[test]
    fn a_file_that_does_not_open() {
        let mut v = vault("lock");
        std::fs::write(&v.file, b"of another computer").unwrap();
        assert!(v.is_locked() && v.all().is_empty() && v.get("https://a.com", "me").is_none());
        assert_eq!(std::fs::read(&v.file).unwrap(), b"of another computer"); // only looking changes nothing
        v.save("https://a.com", "me", s("one"), 1).unwrap();
        assert!(!v.is_locked() && v.all().len() == 1);
        assert_eq!(std::fs::read(v.file.with_extension("old")).unwrap(), b"of another computer");
        v.save("https://a.com", "you", s("one"), 1).unwrap();
        assert_eq!(v.all().len(), 2);
        // it does not open only for a moment: nothing is lost
        let good = std::fs::read(&v.file).unwrap();
        for again in [false, true] {
            let mut w = Vault { file: v.file.clone(), ..Default::default() };
            std::fs::write(&w.file, b"not now").unwrap();
            assert!(w.is_locked());
            std::fs::write(&w.file, &good).unwrap();
            if again {
                w.again();
                assert_eq!((w.is_locked(), w.all().len()), (false, 2));
            } else {
                w.save("https://a.com", "you", s("two"), 1).unwrap();
                assert_eq!((w.is_locked(), w.all().len()), (false, 2));
            }
        }
    }

    #[test]
    fn tables() {
        let t = "\u{feff}name,url,username,password,note\r\na.com,https://a.com/login,me@a.com,\"p,\"\"w\"\" 1\",\r\n,https://b.com/,,x\"y,\"two\nlines\"\nApp,android://k@com.app/,u,p,\n,https://c.com,u,,\n,https://a.com/other,me@a.com,later,\n\n,https://d.com, spaced , p w ,";
        let (l, left) = read_table(t.as_bytes()).unwrap();
        let e = |a: &str, u: &str, p: &str| Entry { site: a.into(), user: u.into(), pass: s(p), time: 0 };
        assert_eq!(l, [e("https://a.com", "me@a.com", "later"), e("https://b.com", "", "x\"y"), e("https://d.com", "spaced", " p w ")]);
        assert_eq!(left, 2);
        let ff = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\"\r\n\"https://x.org\",\"\u{645}\u{62d}\u{645}\u{62f}\",\"\u{67e}\u{e4}\u{1f511}\",,\"https://x.org\",\"{1}\",\"1\"\r\n";
        assert_eq!(read_table(ff.as_bytes()).unwrap().0, [e("https://x.org", "\u{645}\u{62d}\u{645}\u{62f}", "\u{67e}\u{e4}\u{1f511}")]);
        assert_eq!(read_table(b"url;username;password\nshop.example;a;b\n").unwrap().0, [e("https://shop.example", "a", "b")]);
        for bad in ["", "a,b\n1,2", "url,username\nx,y", "%PDF-1.4"] {
            assert!(read_table(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(read_table(b"url,username,password\nhttps://a.com,J\xfcrgen,x").is_err());
        // out and in again: the same
        let mut v = vault("table");
        v.add_all(l.clone(), false).unwrap();
        v.save("https://q.com", "a\"b,c", s("=1+1,\"\"; '\u{e9}"), 5).unwrap();
        let back = read_table(&v.table().unwrap()).unwrap();
        assert_eq!((back.0.len(), back.1), (4, 0));
        assert_eq!(v.compare(&back.0).unwrap(), Count { same: 4, ..Default::default() });
        let l = vec![e("https://a.com", "me@a.com", "newer"), e("https://z.com", "z", "z")];
        assert_eq!(v.compare(&l).unwrap(), Count { new: 1, other: 1, ..Default::default() });
        v.add_all(l.clone(), false).unwrap();
        assert_eq!(v.get("https://a.com", "me@a.com"), Some(s("later")));
        v.add_all(l, true).unwrap();
        assert_eq!((v.get("https://a.com", "me@a.com"), v.all().len()), (Some(s("newer")), 5));
    }

    #[test]
    fn sound_ones() {
        assert!(sound("", "x") && sound("me", " p ") && !sound("me", "") && !sound("a\nb", "x") && !sound("a", "x\0") && !sound(&"u".repeat(400), "x") && !sound("a", &"x".repeat(2000)));
    }
}
