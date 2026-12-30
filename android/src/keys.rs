//! Passwords: what the page tells about its boxes for signing in, the question "Save the password?", filling
//! in, and the list of all. The passwords themselves are in passwords.rs, which Windows uses, too; Android
//! locks their file (Safe.java). Nothing is ever kept from incognito.

use serde_json::{json, Value};

use crate::app::{host, Act, App, Over, Set, Sheet};
use crate::passwords::{self, name, origin, Count, Entry, Known, Secret, Vault};
use crate::shared::now;

const MINUTE: u64 = 60;

pub struct Typed {
    pub tab: u64,
    pub page: String,
    pub user: String,
    pass: Secret,
    at: u64,
    /// the box for the password was there again: it did not work
    bad: bool,
    /// it is known with another password
    pub change: bool,
}
#[derive(Default)]
pub struct Keys {
    pub vault: Vault,
    /// what is offered: tab, page, and the ones to choose from
    pub list: Option<(u64, String, Vec<(String, String)>)>,
    /// the user name of a website that asks for the password on its next page
    name: Option<(u64, String, String, u64)>,
    typed: Option<Typed>,
    /// "Save the password?"
    pub ask: Option<Typed>,
    /// a password that can be read on the screen: website, user, password
    pub shown: Option<(String, String, Secret, u64)>,
    /// no pictures of the screen; it stays so until Interust is in front again without a password on it, because
    /// Android takes a picture for the list of open apps while we go
    guard: bool,
    away: bool,
    /// when the phone said last that it is the owner, and what waits for it
    sure: u64,
    want: Option<Act>,
    /// from a file, before the user has said yes
    pub import: Option<(Vec<Entry>, Count)>,
}

/// The part of page.js that is about passwords, with a way to talk that Android has.
pub fn script() -> String {
    const PAGE: &str = include_str!("../../assets/page.js");
    let from = PAGE.find("  // ---- passwords ----").unwrap_or(0);
    let to = PAGE.find("  // ---- Chrome Web Store").unwrap_or(from);
    // On a phone the keyboard comes up after the tap and moves the page: that must not end the offer.
    // And one goes from box to box with the keyboard, without a tap.
    let part = PAGE[from..to].replace("['scroll', 'resize', 'blur', 'pagehide', 'wheel']", "['pagehide']").replace(
        // (putting the text in moves from box to box, too)
        "    open_('__rbPw', function (user, pass) {\n      open = false;",
        "    open_('__rbPw', function (user, pass) {\n      open = false; busy = true; setTimeout(function () { busy = false; }, 400);",
    ).replace(
        "    function bye() {",
        "    var busy = false;\n    window.addEventListener('focusin', function (e) {\n      var el = e.composedPath()[0];\n      if (!busy && e.isTrusted && el && el.nodeType === 1 && el !== at && wanted(el)) ask(el);\n    }, true);\n    function bye() {",
    );
    format!(
        "(function () {{\n  if (window.__interustPw) return;\n  try {{ Object.defineProperty(window, '__interustPw', {{ value: 1 }}); }} catch (e) {{ return; }}\n  var isTop = window.top === window, say = window.prompt;\n  function send(m) {{ try {{ say.call(window, 'interust:pw', m); }} catch (e) {{}} }}\n  function open_(name, f) {{ try {{ Object.defineProperty(window, name, {{ value: f }}); }} catch (e) {{}} }}\n{part}}})();"
    )
}

impl App {
    pub fn run(&mut self, id: u64, js: &str) {
        self.act(json!({"a": "run", "id": id, "js": js}));
    }
    pub fn front_page(&self, id: u64) -> bool {
        let t = self.tab();
        t.id == id && !t.home && self.over == Over::None
    }

    // ---------------------------------------------------------------- on websites

    /// `page`: where Android says that the page is; `from`: the part of it that spoke.
    pub fn on_key(&mut self, id: u64, page: &str, from: &str, word: &str) {
        let Some(page) = origin(page).filter(|p| self.set.keys && origin(from).as_ref() == Some(p)) else { return };
        let (kind, body) = word.split_once(':').unwrap_or((word, ""));
        let front = self.front_page(id);
        let k = &mut self.keys;
        match kind {
            "pwask" if front => {
                let rows: Vec<_> = k.vault.fitting(&page).into_iter().take(20).collect();
                k.list = (!rows.is_empty()).then_some((id, page, rows));
                if k.list.is_some() {
                    self.run(id, "window.__rbPwList&&window.__rbPwList(1)");
                }
            }
            "pwbye" if k.list.as_ref().is_some_and(|l| l.0 == id) && self.sheet != Sheet::Keys => k.list = None,
            "pwuser" if passwords::sound(body, "x") => k.name = Some((id, page, body.into(), now())),
            "pwtry" if !self.private => {
                let Ok([user, pass]) = serde_json::from_str::<[Secret; 2]>(body) else { return };
                let mut user = user.text().trim().to_string();
                if !passwords::sound(&user, pass.text()) {
                    return;
                }
                if let Some((t, p, u, at)) = &k.name {
                    if user.is_empty() && *t == id && passwords::fits(p, &page) && now() < at + 5 * MINUTE {
                        user = u.clone();
                    }
                }
                if k.vault.never().contains(&page) {
                    return;
                }
                let known = k.vault.known(&page, &user, &pass);
                k.typed = (known != Known::Same).then(|| Typed { tab: id, page, user, pass, at: now(), bad: false, change: known == Known::Other });
            }
            "pwok" if k.typed.as_ref().is_some_and(|t| t.tab == id) => {
                if let Some(mut t) = k.typed.take().filter(|t| !t.bad && now() < t.at + 2 * MINUTE) {
                    t.at = now();
                    k.ask = Some(t);
                    k.list = None;
                }
            }
            "pwno" => {
                // (not the page with the box itself, which only now has come to its end)
                if let Some(t) = k.typed.as_mut().filter(|t| t.tab == id && now() > t.at + 2) {
                    t.bad = true;
                }
            }
            _ => {}
        }
    }
    /// A page is there: does it know passwords, and did signing in work?
    pub fn key_loaded(&mut self, id: u64, url: &str) {
        if !self.set.keys {
            return;
        }
        if origin(url).is_some_and(|p| !self.keys.vault.fitting(&p).is_empty()) {
            self.run(id, "window.__rbPwHere&&window.__rbPwHere()");
        }
        if self.keys.typed.as_ref().is_some_and(|t| t.tab == id) {
            self.run(id, "window.__rbPwSee&&window.__rbPwSee()");
        }
    }
    /// Gives the chosen one to the page, if the page is still the one it was chosen for.
    fn key_fill(&mut self, n: usize) {
        let Some((id, page, rows)) = self.keys.list.take() else { return };
        let Some((site, user)) = rows.get(n) else { return };
        if !self.front_page(id) || origin(&self.tab().url).as_ref() != Some(&page) || !passwords::fits(site, &page) {
            return;
        }
        let Some(pass) = self.keys.vault.get(site, user) else { return self.say("The password could not be read", None) };
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
        // (Android looks at the address once more, and the page itself, too)
        let js = format!("location.origin==={}&&window.__rbPw&&window.__rbPw({},{})", q(&page), q(user), q(pass.text()));
        self.act(json!({"a": "run", "id": id, "js": js, "at": page}));
        // the page after this one may ask for the password only
        self.keys.name = Some((id, page, user.clone(), now()));
    }
    /// One line of the list: website and user.
    pub fn key(&self, i: usize) -> Option<&(String, String)> {
        self.keys.vault.keys().get(i)
    }
    /// The question or the offer in front, if they belong to this page.
    pub fn key_ask(&self) -> Option<&Typed> {
        self.keys.ask.as_ref().filter(|a| self.front_page(a.tab) && now() < a.at + 3 * MINUTE)
    }
    pub fn key_offer(&self) -> Option<&(u64, String, Vec<(String, String)>)> {
        self.keys.list.as_ref().filter(|l| self.front_page(l.0) && origin(&self.tab().url).as_ref() == Some(&l.1))
    }
    pub fn is_away(&self) -> bool {
        self.keys.away
    }
    /// Interust is not in front any more, or is again.
    pub fn key_away(&mut self, away: bool) {
        self.keys.away = away;
    }
    /// What is not needed any more goes.
    pub fn key_tidy(&mut self) {
        let away = self.keys.away;
        let (t, k) = (now(), &mut self.keys);
        let seen = matches!(self.sheet, Sheet::Key(..));
        if k.shown.as_ref().is_some_and(|s| away || !seen || t > s.3 + MINUTE) {
            k.shown = None;
        }
        if k.guard && !away && k.shown.is_none() {
            k.guard = false;
            self.act(json!({"a": "guard", "on": false}));
        }
        let k = &mut self.keys;
        if away {
            k.sure = 0;
        }
        if k.typed.as_ref().is_some_and(|x| t > x.at + 2 * MINUTE) {
            k.typed = None;
        }
        if k.ask.as_ref().is_some_and(|x| t > x.at + 3 * MINUTE) {
            k.ask = None;
        }
        if k.name.as_ref().is_some_and(|x| t > x.3 + 5 * MINUTE) {
            k.name = None;
        }
        if k.import.is_some() && self.sheet != Sheet::Import {
            k.import = None;
            self.act(json!({"a": "forgetdoc"}));
        }
    }

    // ---------------------------------------------------------------- what is tapped

    pub fn key_tap(&mut self, a: Act) {
        match a {
            Act::KeyFill(n) => self.key_fill(n),
            Act::KeyOffer => self.sheet = Sheet::Keys,
            Act::KeySave | Act::KeyNever | Act::KeyNo => {
                let Some(t) = self.keys.ask.take() else { return };
                let (v, r) = match a {
                    Act::KeySave => (true, self.keys.vault.save(&t.page, &t.user, t.pass.clone(), now())),
                    Act::KeyNever => (false, self.keys.vault.set_never(&t.page, true)),
                    _ => return,
                };
                match r {
                    Err(_) => self.say("The password could not be locked, so it was not saved", None),
                    Ok(()) if v => self.say("Password saved", Some(("Show", Act::Go(Over::Keys)))),
                    Ok(()) => {}
                }
            }
            Act::KeyShow(..) | Act::KeyCopy(..) => {
                if now() < self.keys.sure + 2 * MINUTE {
                    return self.key_sure(a);
                }
                self.keys.want = Some(a.clone());
                let (Act::KeyShow(s, u) | Act::KeyCopy(s, u)) = a else { return };
                self.sheet = Sheet::Key(s, u);
                self.act(json!({"a": "owner"}));
            }
            Act::KeyUser(_, user) => {
                self.act(json!({"a": "copy", "url": user}));
                self.say("User name copied", None);
            }
            Act::KeyDrop(site, user) => {
                let _ = self.keys.vault.remove(&site, &user);
                self.relist();
                self.say("Password deleted", None);
            }
            Act::KeyAsk(site) => {
                let _ = self.keys.vault.set_never(&site, false);
                self.relist();
            }
            Act::KeyImport(replace) => {
                let Some((l, c)) = self.keys.import.take() else { return };
                let n = c.new + if replace { c.other } else { 0 };
                match self.keys.vault.add_all(l, replace) {
                    Ok(()) => self.sheet = Sheet::Imported(n),
                    Err(_) => self.say("They could not be locked, so none was saved", None),
                }
                self.relist();
            }
            Act::KeyTrash => self.act(json!({"a": "trashdoc"})),
            _ => {}
        }
    }
    /// What the phone says to "is it the owner?". `none`: it has no lock at all.
    pub fn key_owner(&mut self, ok: bool, none: bool) {
        self.key_away(false); // (its answer comes just before "resume")
        let Some(a) = self.keys.want.take() else { return };
        if none {
            self.sheet = Sheet::None; // (a note does not show below it)
            return self.say("Set a screen lock on your phone first", None);
        }
        if ok {
            self.keys.sure = now();
            self.key_sure(a);
        }
    }
    fn key_sure(&mut self, a: Act) {
        let (Act::KeyShow(site, user) | Act::KeyCopy(site, user)) = &a else { return };
        let Some(pass) = self.keys.vault.get(site, user) else { return self.say("The password could not be read", None) };
        if matches!(a, Act::KeyCopy(..)) {
            self.sheet = Sheet::None;
            self.act(json!({"a": "copykey", "t": pass.text()}));
            self.say("Copied for one minute", None);
        } else {
            self.sheet = Sheet::Key(site.clone(), user.clone());
            self.act(json!({"a": "guard", "on": true}));
            self.keys.guard = true;
            self.keys.shown = Some((site.clone(), user.clone(), pass, now()));
            self.act(json!({"a": "later", "ms": 61_000, "n": 0}));
        }
    }
    /// A file with passwords that another browser, or Interust on the computer, has written.
    pub fn keys_file(&mut self, raw: &[u8]) -> Value {
        match passwords::read_table(raw) {
            Ok((l, left)) if !l.is_empty() => match self.keys.vault.compare(&l) {
                Ok(mut c) => {
                    if c.new + c.other == 0 {
                        self.say("All of these passwords are here already", None);
                        return self.event(&json!({}));
                    }
                    c.left = left;
                    self.keys.import = Some((l, c));
                    self.sheet = Sheet::Import;
                }
                Err(_) => self.say("The saved passwords could not be read", None),
            },
            _ => self.say("No passwords in this file. It has to be a .csv file", None),
        }
        self.event(&json!({}))
    }
    pub fn key_set(&mut self, s: Set) {
        match s {
            Set::KeysImport => self.act(json!({"a": "pickkeys"})),
            Set::KeysClear => {
                let _ = self.keys.vault.clear();
                self.relist();
                self.say("All passwords deleted", None);
            }
            _ => {}
        }
    }
}

/// "example.com", and "http://example.com" where it is not protected.
pub fn site_name(site: &str) -> String {
    if site.starts_with("https://") { name(site).into() } else { format!("{} (not protected)", host(site)) }
}
