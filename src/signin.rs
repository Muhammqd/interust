//! Signing in to websites with saved passwords: what page.js tells about the boxes on a page, the question
//! "Save password?", filling in, and what the page "Passwords" does. The passwords themselves: passwords.rs.

use std::cell::RefCell;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::fillbox;
use crate::native;
use crate::owner::{self, Answer};
use crate::paint::R;
use crate::passwords::{self, name, origin, Known, Secret, Vault};
use crate::screens;
use crate::{message_box, now, Browser, Home, UserEvent, LINES};

const MINUTE: Duration = Duration::from_secs(60);

/// What was typed into a page.
struct Typed {
    tab: u64,
    page: String,
    user: String,
    pass: Secret,
    at: Instant,
    /// the box for the password was there again: it did not work
    bad: bool,
    /// it is known with another password
    change: bool,
}
pub struct SignIn {
    vault: RefCell<Vault>,
    /// what is offered: tab, page, and the ones to choose from
    list: Option<(u64, String, Vec<(String, String)>)>,
    /// the user name of a website that asks for the password on its next page
    name: Option<(u64, String, String, Instant)>,
    typed: Option<Typed>,
    /// "Save password?"
    ask: Option<Typed>,
    /// a password that can be read on the screen
    shown: Option<(String, String, Secret, Instant)>,
    /// when Windows said last that it is the owner, and what waits for it
    sure: Option<Instant>,
    want: Option<Value>,
    asking: bool,
    /// a password is in the clipboard: its number
    clip: Option<(u32, Instant)>,
    said: String,
    err: String,
}
impl SignIn {
    pub fn new(dir: &Path) -> Self {
        SignIn { vault: RefCell::new(Vault::new(dir)), list: None, name: None, typed: None, ask: None, shown: None, sure: None, want: None, asking: false, clip: None, said: String::new(), err: String::new() }
    }
    /// Interust ends.
    pub fn end(&mut self) {
        if let Some((n, _)) = self.clip.take() {
            owner::forget(n);
        }
    }
}

impl Browser {
    // ------------------------------------------------------------ on websites

    /// How many there are for the website in front, and the question about it, for the toolbar.
    pub fn pw_state(&self) -> (usize, Value) {
        let Some(t) = self.tabs.get(self.active).filter(|t| self.settings.pw_on && t.home == Home::No && self.panel.is_none()) else { return (0, Value::Null) };
        let n = origin(&t.url).map_or(0, |p| self.signin.vault.borrow_mut().fitting(&p).len());
        let ask = self.signin.ask.as_ref().filter(|a| a.tab == t.id).map(|a| json!([a.user, name(&a.page), a.change]));
        (n, ask.unwrap_or_default())
    }

    /// `source`: the address of the page as the web engine gives it.
    pub fn on_pw(&mut self, id: u64, source: &str, kind: &str, body: Secret) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let Some(page) = origin(source).filter(|_| self.settings.pw_on) else { return };
        let front = i == self.active && self.panel.is_none() && self.tabs[i].home == Home::No;
        let (b, s) = (self.content_bounds(), self.window.scale_factor());
        let x = &mut self.signin;
        match kind {
            "pwask" if front => {
                let l: Vec<f32> = body.text().split(',').filter_map(|v| v.parse().ok()).filter(|v: &f32| v.is_finite()).collect();
                let rows: Vec<_> = x.vault.borrow_mut().fitting(&page).into_iter().take(fillbox::MOST).collect();
                let (&[left, top, w, h, z], false) = (l.as_slice(), rows.is_empty()) else { return self.pw_close() };
                // from the page's place in the window, and never outside of it
                let (p, size) = (b.position.to_physical::<f32>(s), b.size.to_physical::<f32>(s));
                let z = z.clamp(0.1, 20.0);
                let at = |v: f32, most: f32| (v * z).clamp(0.0, most.max(0.0));
                let r = R::new(p.x + at(left, size.width - 40.0), p.y + at(top, size.height), at(w, size.width), at(h, size.height / 2.0));
                let text = rows.iter().map(|(site, user)| (user.clone(), if *site == page { String::new() } else { format!("Saved for {}", name(site)) })).collect();
                x.list = Some((id, page, rows));
                native::fill_list(r, text);
                let _ = self.tabs[i].webview.evaluate_script("window.__rbPwList&&window.__rbPwList(1)");
            }
            "pwbye" if x.list.as_ref().is_some_and(|l| l.0 == id) => fillbox::close(),
            "pwkey" if front => fillbox::key(body.text()),
            "pwuser" if passwords::sound(body.text(), "x") => x.name = Some((id, page, body.text().to_string(), Instant::now())),
            "pwtry" => {
                // nothing is kept from an incognito tab
                if self.tabs[i].incognito {
                    return;
                }
                let Ok([user, pass]) = serde_json::from_str::<[Secret; 2]>(body.text()) else { return };
                let mut user = user.text().trim().to_string();
                if !passwords::sound(&user, pass.text()) {
                    return;
                }
                if let Some((t, p, u, at)) = &x.name {
                    if user.is_empty() && *t == id && passwords::fits(p, &page) && at.elapsed() < 5 * MINUTE {
                        user = u.clone();
                    }
                }
                let mut v = x.vault.borrow_mut();
                if v.never().contains(&page) {
                    return;
                }
                let known = v.known(&page, &user, &pass);
                x.typed = (known != Known::Same).then(|| Typed { tab: id, page, user, pass, at: Instant::now(), bad: false, change: known == Known::Other });
            }
            "pwok" if x.typed.as_ref().is_some_and(|t| t.tab == id) => {
                let t = x.typed.take().filter(|t| !t.bad && t.at.elapsed() < 2 * MINUTE);
                if let Some(mut t) = t {
                    t.at = Instant::now();
                    x.ask = Some(t);
                    self.push_state();
                }
            }
            "pwno" => {
                // (not the page with the box itself, which only now has come to its end)
                if let Some(t) = x.typed.as_mut().filter(|t| t.tab == id && t.at.elapsed() > Duration::from_secs(2)) {
                    t.bad = true;
                }
            }
            _ => {}
        }
    }
    /// A page is there: did signing in work?
    pub fn pw_loaded(&self, i: usize) {
        let t = &self.tabs[i];
        if self.settings.pw_on && origin(&t.url).is_some_and(|p| !self.signin.vault.borrow_mut().fitting(&p).is_empty()) {
            let _ = t.webview.evaluate_script("window.__rbPwHere&&window.__rbPwHere()");
        }
        if self.signin.typed.as_ref().is_some_and(|t| t.tab == self.tabs[i].id) {
            let _ = self.tabs[i].webview.evaluate_script("window.__rbPwSee&&window.__rbPwSee()");
        }
    }
    pub fn pw_close(&mut self) {
        crate::native::guess_end();
        if self.signin.list.is_some() && fillbox::is_open() {
            fillbox::close();
        }
    }

    /// Gives the chosen one to the page, if the page is still the one it was chosen for.
    fn pw_fill(&mut self, n: usize) {
        let Some((id, page, rows)) = self.signin.list.take() else { return };
        let (Some(t), Some((site, user))) = (self.tabs.get(self.active).filter(|t| t.id == id), rows.get(n)) else { return };
        // where the engine is now, not where it was, and the page looks once more itself
        if t.webview.url().ok().and_then(|u| origin(&u)) != Some(page.clone()) || !passwords::fits(site, &page) {
            return;
        }
        let Some(pass) = self.signin.vault.borrow().get(site, user) else { return message_box("Passwords", "The password could not be read. It may belong to another Windows account.") };
        let q = |s: &str| Secret::new(serde_json::to_string(s).unwrap_or_default());
        let (a, b, c) = (q(&page), q(user), q(pass.text()));
        let mut js = String::with_capacity(a.text().len() + b.text().len() + c.text().len() + 80);
        for x in ["location.origin===", a.text(), "&&window.__rbPw&&window.__rbPw(", b.text(), ",", c.text(), ")"] {
            js.push_str(x);
        }
        let js = Secret::new(js);
        let _ = t.webview.evaluate_script(js.text());
        // the page after this one may ask for the password only
        self.signin.name = Some((id, page, user.clone(), Instant::now()));
        self.focus_page();
    }

    /// Now and then: what is not needed any more goes.
    pub fn pw_tick(&mut self) {
        let here = self.panel.as_deref() == Some("passwords");
        let x = &mut self.signin;
        if x.typed.as_ref().is_some_and(|t| t.at.elapsed() > 2 * MINUTE) {
            x.typed = None;
        }
        if x.name.as_ref().is_some_and(|t| t.3.elapsed() > 5 * MINUTE) {
            x.name = None;
        }
        if let Some((n, _)) = x.clip.filter(|c| c.1.elapsed() > MINUTE) {
            x.clip = None;
            owner::forget(n);
        }
        if x.shown.as_ref().is_some_and(|s| !here || s.3.elapsed() > MINUTE) {
            x.shown = None;
            self.push_lists();
        }
        let x = &mut self.signin;
        if !here && !x.asking {
            (x.said, x.err) = Default::default();
        }
        let over = x.ask.as_ref().is_some_and(|a| a.at.elapsed() > 3 * MINUTE || !self.tabs.iter().any(|t| t.id == a.tab));
        if over {
            x.ask = None;
            self.push_state();
        }
    }

    // ------------------------------------------------------------ commands

    /// `{"c": "pw_..."}`; true: it was one of them.
    pub fn pw_do(&mut self, c: &str, v: &Value) {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        match c {
            "pw_fill" => self.pw_fill(v["i"].as_u64().unwrap_or(u64::MAX) as usize),
            "pw_menu" => {
                let Some((id, page)) = self.tabs.get(self.active).and_then(|t| Some((t.id, origin(&t.url)?))) else { return };
                let rows: Vec<_> = self.signin.vault.borrow_mut().fitting(&page).into_iter().take(20).collect();
                let mut l: Vec<Value> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, (site, user))| {
                        let who = if user.is_empty() { "(no user name)" } else { user };
                        json!([if *site == page { who.to_string() } else { format!("{who}  ({})", name(site)) }, {"c": "pw_fill", "i": i}])
                    })
                    .collect();
                l.push(json!("-"));
                l.push(json!(["Saved passwords\u{2026}", {"c": "pw_open"}]));
                self.signin.list = Some((id, page, rows));
                native::menu_below_key(l);
            }
            "pw_open" => {
                if self.panel.as_deref() != Some("passwords") {
                    self.toggle_panel("passwords");
                }
            }
            "pw_save" | "pw_never" | "pw_no" => {
                if let Some(a) = self.signin.ask.take() {
                    let mut vault = self.signin.vault.borrow_mut();
                    let r = match c {
                        "pw_save" => vault.save(&a.page, &a.user, a.pass.clone(), now()),
                        "pw_never" => vault.set_never(&a.page, true),
                        _ => Ok(()),
                    };
                    drop(vault);
                    if let Err(e) = r {
                        message_box("Passwords", &e);
                    }
                }
                self.push_state();
                self.focus_page();
            }
            "pw_hide" => {
                self.signin.shown = None;
                self.push_lists();
            }
            "pw_show" | "pw_copy" | "pw_export" => {
                if self.signin.sure.is_some_and(|t| t.elapsed() < 2 * MINUTE) {
                    return self.pw_sure(c, v);
                }
                self.signin.want = Some(v.clone());
                if !std::mem::replace(&mut self.signin.asking, true) {
                    let proxy = self.proxy.clone();
                    let why = if c == "pw_export" { "Interust: write all saved passwords into a file" } else { "Interust: show a saved password" };
                    owner::ask(self.hwnd(), why, move |a| {
                        let _ = proxy.send_event(UserEvent::PwOwner(a));
                    });
                }
            }
            "pw_del" => self.pw_change(|x| x.remove(&s("site"), &s("user")), "Deleted."),
            "pw_del_all" => self.pw_change(Vault::clear, "All saved passwords were deleted."),
            "pw_ask_again" => self.pw_change(|x| x.set_never(&s("site"), false), ""),
            "pw_import" => self.pw_import(),
            _ => {}
        }
    }
    fn pw_change(&mut self, f: impl FnOnce(&mut Vault) -> Result<(), String>, said: &str) {
        let r = f(&mut self.signin.vault.borrow_mut());
        self.pw_say(r.map(|()| said.to_string()));
        self.signin.shown = None;
        self.push_lists();
        self.push_state();
    }
    fn pw_say(&mut self, r: Result<String, String>) {
        let x = &mut self.signin;
        (x.said, x.err) = match r {
            Ok(s) => (s, String::new()),
            Err(e) => (String::new(), e),
        };
    }

    pub fn pw_owner(&mut self, a: Answer) {
        self.signin.asking = false;
        let Some(v) = self.signin.want.take() else { return };
        let ok = match a {
            Answer::Yes => true,
            Answer::No => {
                self.pw_say(Err("Windows did not confirm that it is you, so nothing was shown.".into()));
                false
            }
            // there is nothing Windows could ask for
            Answer::Cannot => owner::yes(self.hwnd(), "Windows has no PIN, fingerprint or face set up on this computer. Without one, anybody who uses this computer can see your passwords here.\n\nGo on?"),
        };
        if ok {
            self.signin.sure = Some(Instant::now());
            self.pw_sure(v["c"].as_str().unwrap_or(""), &v);
        } else {
            self.push_lists();
        }
    }
    /// It is the owner.
    fn pw_sure(&mut self, c: &str, v: &Value) {
        let (site, user) = (v["site"].as_str().unwrap_or("").to_string(), v["user"].as_str().unwrap_or("").to_string());
        if c == "pw_export" {
            return self.pw_export();
        }
        let pass = self.signin.vault.borrow().get(&site, &user);
        let r = match pass {
            None => Err("The password could not be read.".to_string()),
            Some(p) if c == "pw_copy" => match owner::copy(p.text()) {
                Some(n) => {
                    self.signin.clip = Some((n, Instant::now()));
                    Ok("Copied. It leaves the clipboard again after a minute.".into())
                }
                None => Err("The clipboard is in use by another program. Try again.".into()),
            },
            Some(p) if self.panel.as_deref() == Some("passwords") => {
                self.signin.shown = Some((site, user, p, Instant::now()));
                Ok(String::new())
            }
            Some(_) => return,
        };
        self.pw_say(r);
        self.push_lists();
    }

    fn pw_import(&mut self) {
        let Some(file) = rfd::FileDialog::new().set_title("Choose the file with the exported passwords").add_filter("CSV files", &["csv"]).add_filter("All files", &["*"]).pick_file() else { return };
        let r = self.pw_read(&file);
        let fine = r.is_ok();
        self.pw_say(r);
        self.pw_shut_others();
        if fine {
            let what = format!("The file \u{201c}{}\u{201d} contains your passwords, and everybody who opens it can read them.\n\nInterust does not need it any more. Delete it now?", file.file_name().unwrap_or_default().to_string_lossy());
            if owner::yes(self.hwnd(), &what) {
                match std::fs::remove_file(&file) {
                    Ok(()) => self.signin.said.push_str(" The file was deleted."),
                    Err(e) => self.signin.err = format!("The file could not be deleted ({e}). Delete it yourself: {}", file.display()),
                }
            }
        }
        self.push_lists();
        self.push_state();
    }
    /// To the page "Passwords", with what there is to say.
    fn pw_shut_others(&mut self) {
        if self.panel.as_deref() != Some("passwords") {
            self.toggle_panel("passwords");
        } else {
            self.push_lists();
        }
    }
    fn pw_read(&mut self, file: &Path) -> Result<String, String> {
        let bad = |e: std::io::Error| format!("The file could not be read ({e}).");
        if std::fs::metadata(file).map_err(bad)?.len() > 20_000_000 {
            return Err("This file is too big to be a list of passwords.".into());
        }
        let mut raw = std::fs::read(file).map_err(bad)?;
        let got = passwords::read_table(&raw);
        passwords::wipe(&mut raw);
        let (mut l, left) = got?;
        l.iter_mut().for_each(|e| e.time = now());
        let mut vault = self.signin.vault.borrow_mut();
        vault.all();
        let c = vault.compare(&l)?;
        let n = |n: usize, one: &str, many: &str| format!("{} {}", crate::stats::thousands(n as u64), if n == 1 { one } else { many });
        let mut change = false;
        if c.other > 0 {
            drop(vault);
            let what = format!("{} already in Interust with another password.\n\nYes: take the password from the file\nNo: keep the one in Interust", n(c.other, "sign-in of the file is", "sign-ins of the file are"));
            change = owner::yes(self.hwnd(), &what);
            vault = self.signin.vault.borrow_mut();
        }
        if c.new > 0 || change {
            vault.add_all(l, change)?;
        }
        let mut said = format!("{} added.", n(c.new, "password was", "passwords were"));
        let mut more = |k: usize, one: &str, many: &str| {
            if k > 0 {
                said += &format!(" {}.", n(k, one, many));
            }
        };
        if change {
            more(c.other, "was changed", "were changed");
        } else {
            more(c.other, "was kept as it is", "were kept as they are");
        }
        more(c.same, "was there already", "were there already");
        more(left, "line of the file is not for a website", "lines of the file are not for websites");
        Ok(said)
    }
    fn pw_export(&mut self) {
        let what = "Everybody who opens the exported file can read all your passwords. Use it only to move to another browser or computer, and delete it afterwards.\n\nGo on?";
        if !owner::yes(self.hwnd(), what) {
            return;
        }
        let Some(file) = rfd::FileDialog::new().set_title("Export passwords").set_file_name("Interust passwords.csv").add_filter("CSV files", &["csv"]).save_file() else { return };
        let r = self.signin.vault.borrow().table().and_then(|mut t| {
            let r = std::fs::write(&file, &t).map_err(|e| format!("The file could not be written ({e})."));
            passwords::wipe(&mut t);
            r
        });
        self.pw_say(r.map(|()| "Exported. Delete the file as soon as you do not need it any more.".into()));
        self.push_lists();
    }

    pub fn push_passwords(&self) {
        let x = &self.signin;
        let mut vault = x.vault.borrow_mut();
        let all = vault.all();
        let any = all.len();
        let mut l: Vec<Value> = all
            .iter()
            .filter(|(site, user)| self.finds(user, site))
            .take(LINES + 1)
            .map(|(site, user)| {
                let shown = x.shown.as_ref().filter(|s| s.0 == *site && s.1 == *user).map(|s| s.2.text());
                json!({"site": site, "name": name(site), "user": user, "shown": shown})
            })
            .collect();
        let more = l.len() > LINES;
        l.truncate(LINES);
        let locked = vault.is_locked();
        screens::call("passwords", &json!({"list": l, "any": any, "more": more, "locked": locked, "never": vault.never(), "said": x.said, "err": x.err, "on": self.settings.pw_on}));
    }
}
