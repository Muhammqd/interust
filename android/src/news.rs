//! New versions of the app, from the releases of its GitHub page. A release holds Interust.apk and android.json
//! (version, what is new, size and SHA-256). It is only told; nothing is downloaded before the user wants it.
//! Java loads the file (Renew.java) and gives it to Android only if it is this app, signed with the same key.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::{Act, App, Over, Sheet};
use crate::shared::now;

const HOUR: u64 = 3600;
const MOST: u64 = 100 << 20;
/// Put in when GitHub builds it (.github/workflows/android.yml); a copy built at home asks nobody.
const REPO: &str = match option_env!("INTERUST_REPO") {
    Some(r) => r,
    None => "",
};
const OWN: &str = include_str!("../WHATSNEW.txt");

#[derive(Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Info {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    size: u64,
    sha256: String,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Step {
    #[default]
    Nothing,
    Looks,
    Newest,
    /// there is one
    Out,
    /// it is on its way, in percent
    Loads(u8),
    /// Android asks the user
    Asks,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    /// the version that ran last
    ran: String,
    looked: u64,
    /// "Later" was said to this version, until then
    later: String,
    until: u64,
}
#[derive(Default)]
pub struct News {
    pub base: String,
    pub info: Option<Info>,
    pub step: Step,
    /// the user asked; then it also says when there is nothing
    asked: bool,
    /// not again before, after it did not work
    next: u64,
    kept: Kept,
    /// how far the banner has come down: 0 to 1
    pub drop: f32,
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|x| x.parse().ok());
    let n = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(n)
}
fn newer(v: &str, than: &str) -> bool {
    matches!((number(v), number(than)), (Some(a), Some(b)) if a > b)
}
/// The lines about what is new, without their dashes.
pub fn lines(notes: &str) -> Vec<String> {
    notes.lines().map(|l| l.trim().trim_start_matches("- ").chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(220).collect::<String>()).filter(|l| !l.is_empty()).take(8).collect()
}
/// What is new in the version that runs now.
pub fn own() -> String {
    OWN.lines().skip(1).take_while(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}
pub fn base(repo: &str) -> String {
    match repo {
        "" => String::new(),
        r if r.contains("://") => r.into(), // (only in tests)
        r => format!("https://github.com/{r}/releases/download/android-test"),
    }
}

impl App {
    pub fn news_start(&mut self) {
        if self.private {
            return;
        }
        self.news.base = base(REPO);
        if matches!(self.news.step, Step::Loads(_) | Step::Asks | Step::Looks) {
            self.news.step = if self.news.info.is_some() { Step::Out } else { Step::Nothing }; // its window is gone
        }
        self.news.kept = self.read("update.json");
        let v = self.version.clone();
        let ran = std::mem::replace(&mut self.news.kept.ran, v.clone());
        if ran != v {
            self.write("update.json", &self.news.kept);
            self.act(json!({"a": "updateclean"}));
        }
        if newer(&v, &ran) {
            self.say(format!("Interust is now {v}"), Some(("What\u{2019}s new", Act::NewsRead)));
        }
        self.news_look(false, false);
    }
    /// Interust is in front again.
    pub fn news_back(&mut self) {
        if self.news.step == Step::Asks {
            // Android's question is gone. If nothing else comes, the user may try once more.
            self.act(json!({"a": "later", "ms": 1500, "n": 0}));
        }
        self.news_look(false, false);
    }
    pub fn news_later(&mut self) {
        if self.news.step == Step::Asks && !self.is_away() {
            self.news.step = Step::Out;
            self.news.drop = 0.0;
        }
    }
    pub fn news_possible(&self) -> bool {
        !self.news.base.is_empty() && !self.private
    }
    /// `asked`: say what comes of it; `at_once`: do not wait until it is time again.
    fn news_look(&mut self, asked: bool, at_once: bool) {
        let t = now();
        let n = &self.news;
        // (a clock that was set back must not stop it for ever)
        let due = self.set.updates && t > n.next && (t > n.kept.looked + 6 * HOUR || t < n.kept.looked);
        if !self.news_possible() || !matches!(n.step, Step::Nothing | Step::Newest | Step::Out) || !(at_once || due) {
            return;
        }
        if n.step != Step::Out {
            self.news.step = Step::Looks;
        }
        (self.news.asked, self.news.next) = (asked, t + HOUR);
        let url = format!("{}/android.json", self.news.base);
        // (when it starts there are better things to do first)
        self.act(json!({"a": "news", "url": url, "wait": if at_once { 0 } else { 2500 }}));
    }
    /// What Java says about it.
    pub fn news_word(&mut self, v: &Value) {
        let s = |k: &str| v[k].as_str().unwrap_or("");
        let asked = std::mem::take(&mut self.news.asked);
        match s("k") {
            "json" => {
                let i = serde_json::from_str::<Info>(s("t")).ok().filter(|i| number(&i.version).is_some() && i.size > 0 && i.size <= MOST && i.sha256.len() == 64 && i.sha256.bytes().all(|c| c.is_ascii_hexdigit()));
                let Some(i) = i else { return self.news_failed(asked, "The answer about new versions could not be read") };
                self.news.kept.looked = now();
                self.write("update.json", &self.news.kept);
                if !newer(&i.version, &self.version) {
                    (self.news.step, self.news.info) = (Step::Newest, None);
                    if asked {
                        self.say("You have the newest version", None);
                    }
                } else if !matches!(self.news.step, Step::Loads(_) | Step::Asks) {
                    if self.news.step != Step::Out || self.news.info.as_ref() != Some(&i) {
                        self.news.drop = 0.0;
                    }
                    (self.news.step, self.news.info) = (Step::Out, Some(i));
                    if asked {
                        self.news.kept.until = 0;
                        self.sheet = Sheet::News;
                    }
                }
            }
            "none" => self.news_failed(asked, "GitHub could not be reached"),
            "got" => {
                if let Step::Loads(p) = &mut self.news.step {
                    *p = v["p"].as_u64().unwrap_or(0).min(100) as u8;
                }
            }
            "asks" => self.news.step = Step::Asks,
            // the user said no to Android
            "no" => {
                self.news.step = Step::Out;
                self.news_not_now();
            }
            "failed" => {
                self.news.step = if self.news.info.is_some() { Step::Out } else { Step::Nothing };
                self.news_not_now();
                self.say(s("why"), Some(("Try again", Act::NewsGo)));
                self.news_look(false, true); // it may have been replaced by another one meanwhile
            }
            _ => {}
        }
        self.relist();
    }
    fn news_failed(&mut self, asked: bool, why: &str) {
        if self.news.step == Step::Looks {
            self.news.step = Step::Nothing;
        }
        if asked {
            self.say(why, None);
        }
        self.relist();
    }
    fn news_not_now(&mut self) {
        let k = &mut self.news.kept;
        (k.later, k.until) = (self.news.info.as_ref().map(|i| i.version.clone()).unwrap_or_default(), now() + 24 * HOUR);
        self.write("update.json", &self.news.kept);
    }
    /// The banner at the top is there.
    pub fn news_shown(&self) -> bool {
        let n = &self.news;
        let Some(i) = &n.info else { return false };
        let k = &n.kept;
        let snoozed = k.later == i.version && now() < k.until && k.until < now() + 25 * HOUR;
        self.over == Over::None && self.sheet == Sheet::None && self.find.is_none() && self.news_possible() && match n.step {
            Step::Out => !snoozed && self.set.updates,
            Step::Loads(_) => true,
            _ => false,
        }
    }
    pub fn news_tap(&mut self, a: Act) {
        match a {
            Act::NewsLook if matches!(self.news.step, Step::Out | Step::Loads(_) | Step::Asks) => {
                self.sheet = Sheet::News;
                self.news_look(false, true); // (there may be an even newer one)
            }
            Act::NewsLook => {
                self.news_look(true, true);
                self.relist();
            }
            Act::NewsLater => self.news_not_now(),
            Act::NewsRead => self.sheet = Sheet::News,
            Act::NewsGo => {
                let Some(i) = self.news.info.clone().filter(|_| matches!(self.news.step, Step::Out | Step::Asks)) else { return };
                self.news.step = Step::Loads(0);
                self.news.kept.until = 0;
                self.act(json!({"a": "update", "url": format!("{}/Interust.apk", self.news.base), "size": i.size, "sha": i.sha256.to_ascii_lowercase(), "v": i.version}));
                self.relist();
            }
            _ => {}
        }
    }
    /// For the line in the settings.
    pub fn news_say(&self) -> String {
        let v = self.news.info.as_ref().map(|i| i.version.as_str()).unwrap_or("");
        match self.news.step {
            Step::Nothing => format!("You have version {}", self.version),
            Step::Looks => "Looking\u{2026}".into(),
            Step::Newest => format!("You have the newest version, {}", self.version),
            Step::Out => format!("Version {v} is out. Tap to see it"),
            Step::Loads(p) => format!("Downloading version {v}  \u{b7}  {p}%"),
            Step::Asks => format!("Confirm version {v} in the window of Android"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_notes() {
        assert!(newer("0.10.0", "0.9.9") && !newer("0.4.0", "0.4.0") && !newer("0.4", "0.3.0") && !newer("x", "") && !newer("0.4.0", ""));
        assert_eq!(OWN.lines().next().unwrap().trim(), env!("CARGO_PKG_VERSION"), "WHATSNEW.txt must begin with the version");
        assert!(!lines(&own()).is_empty());
        assert_eq!(lines("- a\n\n b\u{202e}c\u{7} \n-\n"), ["a", "bc", "-"]);
        assert_eq!(base("a/b"), "https://github.com/a/b/releases/download/android-test");
    }
}
