//! Translating pages. As on Windows: through Google's website translator, or, with the user's own key for
//! Microsoft Translator, in the page itself. What happens in the page is the part of page.js that Windows uses.
//!
//! A page can speak like that part of page.js. So it may only ask for things here that do no harm, and the
//! key is used only after the user tapped "Translate", or chose "Always".

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::app::{web, Act, App, Over, Set, Sheet};
use crate::shared::{host_of, now};
use crate::translate::{google_page, google_text, ms_answer, ms_request, original, parse_request, LANGS};
use crate::{passwords, popups};

/// So many letters of one website, then the user has to tap again: the free amount of a month is 2 million.
const MOST: usize = 300_000;

#[derive(Default)]
pub struct Tongue {
    /// "Translate this page?": tab, website, its language
    pub offer: Option<(u64, String, String)>,
    /// websites where the user does not want it now
    no: HashSet<String>,
    /// the user tapped "Translate" on this tab and website: how many letters may still go to Microsoft
    on: Option<(u64, String, usize)>,
    asked: u64,
    /// pages that "Always" has translated already
    seen: HashSet<String>,
    /// key and region, once they were needed
    key: Option<(String, String)>,
    /// requests on their way: number, tab, its own name for it, how many texts
    way: Vec<(u64, u64, String, usize)>,
    n: u64,
}

pub fn script(c: &Value) -> String {
    const PAGE: &str = include_str!("../../assets/page.js");
    let from = PAGE.find("  // ---- translation: with").unwrap_or(0);
    let to = PAGE.rfind("})();").unwrap_or(from);
    let part = PAGE[from..to]
        // the message in the page is as wide as a phone, and readable on pages made for computers
        .replace("position:fixed;top:12px;right:12px;", "position:fixed;top:8px;left:8px;right:8px;")
        .replace("'display:flex;gap:10px;align-items:center;max-width:460px;", "'display:flex;flex-wrap:wrap;gap:8px;align-items:center;zoom:' + Math.max(1, innerWidth / (screen.width || innerWidth)) + ';")
        .replace("font:13px Segoe UI,system-ui,sans-serif", "font:14px system-ui,sans-serif");
    // the question whether to translate is asked by Interust itself
    let (a, b) = (part.find("      showBar('Translate this page'").unwrap_or(0), part.rfind("      ]);\n    };").unwrap_or(0));
    let part = if a < b { format!("{}      send('troffer:' + l);\n    {}", &part[..a], &part[b + "      ]);\n    ".len()..]) } else { part };
    format!(
        "(function () {{\n  if (window.__interustTr || window.top !== window || !/^https?:$/.test(location.protocol)) return;\n  try {{ Object.defineProperty(window, '__interustTr', {{ value: 1 }}); }} catch (e) {{ return; }}\n  var isTop = true, host = location.hostname, isYT = /(^|\\.)youtube\\.com$/.test(host), say = window.prompt, C = {c};\n  function send(m) {{ try {{ say.call(window, 'interust:tr', m); }} catch (e) {{}} }}\n  function open_(name, f) {{ try {{ Object.defineProperty(window, name, {{ value: f }}); }} catch (e) {{}} }}\n  open_('__interustTrC', function (c) {{ C = c; }});\n{part}}})();"
    )
}
fn known(l: &str) -> Option<&'static str> {
    LANGS.iter().find(|x| x.0 == l || (l == "zh" && x.0 == "zh-CN")).map(|x| x.1)
}
fn turned(url: &str) -> bool {
    host_of(url).ends_with(".translate.goog")
}

impl App {
    /// The language that pages are translated into: the chosen one, or that of the phone.
    pub fn tongue(&self) -> &'static str {
        let l = if self.set.tongue.is_empty() { &self.lang } else { &self.set.tongue };
        LANGS.iter().find(|x| x.0 == l.as_str() || (l == "zh" && x.0 == "zh-CN")).map_or("en", |x| x.0)
    }
    pub fn tr_script(&self) -> String {
        script(&self.tr_set())
    }
    fn tr_set(&self) -> Value {
        json!({"tr": if self.private { self.set.translate.min(1) } else { self.set.translate }, "tl": self.tongue(), "tk": self.set.tongue_key})
    }
    /// Is the page in front one that Google has translated?
    pub fn tr_is(&self) -> bool {
        !self.tab().home && turned(&self.tab().url)
    }
    pub fn tr_offer(&self) -> Option<(&'static str, &'static str)> {
        let o = self.tr.offer.as_ref().filter(|o| self.front_page(o.0) && host_of(&self.tab().url) == o.1)?;
        Some((known(&o.2).unwrap_or(""), known(self.tongue())?))
    }
    pub fn on_tr(&mut self, id: u64, url: &str, from: &str, word: &str) {
        let h = host_of(url);
        if !web(url) || h.is_empty() || host_of(from) != h {
            return;
        }
        let (kind, body) = word.split_once(':').unwrap_or((word, ""));
        let front = self.front_page(id);
        // the user tapped "Translate" on this very website a moment ago
        let here = self.tr.on.as_ref().is_some_and(|o| o.0 == id && o.1 == h);
        let always = self.set.translate == 2 && !self.private;
        match kind {
            "troffer" if front && self.set.translate == 1 && !self.tr.no.contains(&h) && !turned(url) => {
                let l: String = body.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(8).collect();
                self.tr.offer = Some((id, h, l));
            }
            "trauto" if front && always && !turned(url) => {
                if self.tr.seen.len() > 5000 {
                    self.tr.seen.clear();
                }
                if self.tr.seen.insert(url.into()) {
                    self.tr_page(url);
                }
            }
            "trpage" if front && !turned(url) => {
                let text = body.trim();
                if text.is_empty() {
                    self.tr_page(url);
                } else if here && now() < self.tr.asked + 10 {
                    // (a page may not open tabs by saying so)
                    self.tr.asked = 0;
                    let u = google_text(&text.chars().take(1500).collect::<String>(), self.tongue());
                    self.open_tab(&u);
                }
            }
            "trback" if front => {
                self.tr_back();
            }
            "key" if front && here && now() < self.tr.asked + 5 * 60 => {
                self.tr.asked = 0;
                self.tap(Act::Go(Over::Settings));
            }
            "tr" => self.tr_ask(id, &h, body, always),
            _ => {}
        }
    }
    /// Texts for Microsoft.
    fn tr_ask(&mut self, id: u64, h: &str, body: &str, always: bool) {
        let Some((r, q)) = parse_request(body).filter(|_| self.set.tongue_key) else { return };
        let n: usize = q.iter().map(|s| s.chars().count()).sum();
        if always && self.tr.on.as_ref().map_or(true, |o| (o.0, o.1.as_str()) != (id, h)) {
            self.tr.on = Some((id, h.into(), MOST));
        }
        let Some(o) = self.tr.on.as_mut().filter(|o| o.0 == id && o.1 == h) else { return };
        if self.tr.way.len() >= 8 {
            return self.tr_reply(id, &r, Err("busy".into()));
        }
        if o.2 < n {
            return self.tr_reply(id, &r, Err("This is a very long page. Tap Translate again to go on.".into()));
        }
        o.2 -= n;
        if self.tr.key.is_none() {
            let k = std::fs::read(self.file("translator.bin")).ok().and_then(|b| passwords::unlock(&b)).and_then(|s| serde_json::from_str(&s).ok());
            self.tr.key = k;
        }
        let Some((key, region)) = self.tr.key.clone() else { return self.tr_reply(id, &r, Err("Your key could not be read. Put it into the settings again.".into())) };
        self.tr.n += 1;
        let (url, text) = ms_request(self.tongue(), &q);
        self.act(json!({"a": "tongue", "n": self.tr.n, "url": url, "key": key, "region": region, "body": text}));
        self.tr.way.push((self.tr.n, id, r, q.len()));
    }
    /// Microsoft has answered.
    pub fn tr_word(&mut self, v: &Value) {
        let Some(i) = self.tr.way.iter().position(|w| Some(w.0) == v["n"].as_u64()) else { return };
        let (_, id, r, n) = self.tr.way.remove(i);
        let a = ms_answer(v["code"].as_u64().unwrap_or(0) as u16, v["body"].as_str().unwrap_or(""), n);
        self.tr_reply(id, &r, a);
    }
    fn tr_reply(&mut self, id: u64, r: &str, a: Result<Vec<String>, String>) {
        let (out, err) = match a {
            Ok(v) => (json!(v), Value::Null),
            Err(e) => (Value::Null, json!(e)),
        };
        self.run(id, &format!("window.__rbTrDone&&window.__rbTrDone({},{out},{err})", json!(r)));
    }
    fn tr_page(&mut self, url: &str) {
        let u = google_page(url, self.tongue());
        let id = self.tab().id;
        popups::wanted(id, &u);
        (self.tr.offer, self.tr.asked) = (None, 0);
        self.front().tr_from = url.into();
        self.act(json!({"a": "load", "id": id, "url": u}));
    }
    fn tr_back(&mut self) -> bool {
        let t = self.tab();
        if !turned(&t.url) {
            return false;
        }
        let u = original(&t.url).unwrap_or_else(|| t.tr_from.clone());
        if !web(&u) {
            return false;
        }
        self.tr.seen.insert(u.clone());
        self.tr.no.insert(host_of(&u));
        self.open(&u);
        true
    }
    pub fn tr_tap(&mut self, a: Act) {
        match a {
            Act::Translate => {
                if self.tr_back() {
                    return;
                }
                let t = self.tab();
                if t.home || !web(&t.url) {
                    return;
                }
                let (id, h) = (t.id, host_of(&t.url));
                (self.tr.asked, self.tr.on, self.tr.offer) = (now(), Some((id, h.clone(), MOST)), None);
                self.tr.no.remove(&h);
                let js = format!("window.__interustTrC&&window.__interustTrC({});window.__rbTr&&window.__rbTr()", self.tr_set());
                self.run(id, &js);
            }
            Act::TranslateNo => {
                if let Some(o) = self.tr.offer.take() {
                    self.tr.no.insert(o.1);
                }
            }
            _ => {}
        }
    }
    /// The user's own key; empty: none any more.
    pub fn tr_key(&mut self, key: &str, region: &str) {
        let ok = |s: &str, n: usize| s.len() <= n && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
        let file = self.file("translator.bin");
        self.tr.key = None;
        if key.is_empty() {
            let _ = std::fs::remove_file(file);
            self.set.tongue_key = false;
        } else if !ok(key, 200) || !ok(region, 40) {
            return self.say("That does not look like a key", None);
        } else if passwords::lock(&json!([key, region]).to_string()).and_then(|b| std::fs::write(file, b).ok()).is_none() {
            return self.say("The key could not be saved", None);
        } else {
            self.set.tongue_key = true;
        }
        self.set_now();
        self.relist();
        self.say(if self.set.tongue_key { "Key saved" } else { "Key removed" }, None);
    }
    pub fn tr_set_tap(&mut self, s: Set) {
        match s {
            Set::TongueKey => self.act(json!({"a": "form", "id": "trkey", "title": "Your key for Microsoft Translator (empty: none)", "l": [["Key", ""], ["Region, like westeurope", ""]]})),
            _ => self.sheet = Sheet::Pick(s),
        }
    }
}
