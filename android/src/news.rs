//! New versions of the app, from the releases of its GitHub page. A release holds Interust.apk and android.json
//! (version, what is new, size and SHA-256). Interust downloads the file like any other one, checks it, and opens the
//! folder with it; the user taps it there. Android takes it only if it is signed with the same key. The last step
//! cannot be Interust's: that needs the right to install apps, and Google Play Protect blocks apps from outside the
//! Play Store that have it (0.5.1 was).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::{Act, App, Down, How, Over, Sheet};
use crate::shared::now;

const HOUR: u64 = 3600;
/// While it is open it looks again after this time. (It is one small file.)
const AGAIN: u64 = 15 * 60;
/// Put in when GitHub builds it (.github/workflows/android.yml); a copy built at home asks nobody.
/// The tests run with that, too, so they must not depend on it: they put in an address of their own.
const REPO: &str = match option_env!("INTERUST_REPO") {
    Some(r) if !cfg!(test) => r,
    _ => "",
};
const OWN: &str = include_str!("../WHATSNEW.txt");

#[derive(Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Info {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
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
    /// it is being downloaded
    Loads,
    /// is it whole?
    Checks,
    /// it lies in the Downloads folder and can be installed
    Here,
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
    /// how often it did not work
    bad: u32,
    kept: Kept,
    /// its number in the list of downloads; has it been there before; was it found without a tap?
    down: u64,
    old: bool,
    found: bool,
    /// how far the banner has come down: 0 to 1
    pub drop: f32,
}

#[cfg(test)]
impl News {
    pub fn kept_from(&mut self, dir: &std::path::Path) {
        self.kept = serde_json::from_slice(&std::fs::read(dir.join("update.json")).unwrap()).unwrap();
        assert!(self.kept.looked > 0);
    }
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
        if matches!(self.news.step, Step::Checks | Step::Looks) {
            self.news.step = if self.news.info.is_some() { Step::Out } else { Step::Nothing }; // its window is gone
        }
        self.news.kept = self.read("update.json");
        let v = self.version.clone();
        let ran = std::mem::replace(&mut self.news.kept.ran, v.clone());
        if ran != v {
            self.write("update.json", &self.news.kept);
            self.act(json!({"a": "updateclean"}));
            self.news_cleared();
        }
        if newer(&v, &ran) {
            self.say(format!("Interust is now {v}"), Some(("What\u{2019}s new", Act::NewsRead)));
        }
        self.news_opened();
    }
    /// The file of this version has done its work.
    pub fn news_cleared(&mut self) {
        let l: Vec<_> = self.downs.iter().filter(|d| self.news_file(d)).map(|d| d.id).collect();
        l.into_iter().for_each(|d| self.news_drop(d));
    }
    /// Each time: who opens it wants to know now, not hours later.
    pub fn news_opened(&mut self) {
        (self.news.kept.looked, self.news.next, self.news.bad) = (0, 0, 0);
        self.news_look(false, false);
    }
    #[cfg(test)]
    pub fn news_ago(&mut self, s: u64) {
        (self.news.kept.looked, self.news.next) = (self.news.kept.looked.saturating_sub(s), self.news.next.saturating_sub(s));
    }
    /// Something is going on, so perhaps it is time again.
    pub fn news_time(&mut self) {
        self.news_look(false, false);
    }
    /// Interust is in front again.
    pub fn news_back(&mut self) {
        self.news_look(false, false);
    }
    pub fn news_later(&mut self) {
        self.news_look(false, false);
    }
    pub fn news_possible(&self) -> bool {
        !self.news.base.is_empty() && !self.private
    }
    /// `asked`: say what comes of it; `at_once`: do not wait until it is time again.
    fn news_look(&mut self, asked: bool, at_once: bool) {
        let t = now();
        let n = &self.news;
        // (a clock that was set back must not stop it for ever)
        let due = self.set.updates && t >= n.next && (t >= n.kept.looked + AGAIN || t < n.kept.looked);
        if !self.news_possible() || !matches!(n.step, Step::Nothing | Step::Newest | Step::Out | Step::Here) || !(at_once || due) {
            return;
        }
        if !matches!(n.step, Step::Out | Step::Here) {
            self.news.step = Step::Looks;
        }
        (self.news.asked, self.news.next) = (asked, t + AGAIN);
        let url = format!("{}/android.json", self.news.base);
        // (when it starts there are better things to do first)
        self.act(json!({"a": "news", "url": url, "wait": if at_once { 0 } else { 1500 }}));
    }
    /// What Java says about it.
    pub fn news_word(&mut self, v: &Value) {
        let s = |k: &str| v[k].as_str().unwrap_or("");
        let asked = std::mem::take(&mut self.news.asked);
        match s("k") {
            "json" => {
                let i = serde_json::from_str::<Info>(s("t")).ok().filter(|i| number(&i.version).is_some());
                let Some(i) = i else { return self.news_failed(asked, "The answer about new versions could not be read") };
                (self.news.kept.looked, self.news.bad) = (now(), 0);
                self.write("update.json", &self.news.kept);
                if !newer(&i.version, &self.version) {
                    (self.news.step, self.news.info) = (Step::Newest, None);
                    if asked {
                        self.say("You have the newest version", None);
                    }
                } else if matches!(self.news.step, Step::Loads | Step::Checks) || self.news.step == Step::Here && self.news.info.as_ref() == Some(&i) {
                    // first things first
                } else {
                    if self.news.step != Step::Out || self.news.info.as_ref() != Some(&i) {
                        self.news.drop = 0.0;
                    }
                    (self.news.step, self.news.info) = (Step::Out, Some(i));
                    // it was downloaded earlier, and not installed yet
                    let name = self.news_name();
                    if let Some(id) = self.downs.iter().find(|d| self.news_file(d) && d.name == name && d.how == How::Done).map(|d| d.id) {
                        (self.news.down, self.news.found) = (id, true);
                        self.news_check();
                    }
                    if asked {
                        self.news.kept.until = 0;
                        self.sheet = Sheet::News;
                    }
                }
            }
            "none" => self.news_failed(asked, "GitHub could not be reached"),
            "checked" if self.news.step == Step::Checks => {
                if v["ok"] == true {
                    (self.news.step, self.news.drop) = (Step::Here, 0.0);
                    if !self.news.found {
                        self.news.kept.until = 0;
                    }
                } else {
                    self.news.step = Step::Out;
                    self.news_drop(self.news.down);
                    if self.news.found {
                        // the user knows nothing of it
                    } else if std::mem::take(&mut self.news.old) {
                        self.news_load(); // it was changed or deleted meanwhile
                    } else {
                        self.news.kept.looked = 0; // (perhaps an even newer one came out in this moment)
                        self.news.next = 0;
                        self.say("The download was damaged. Try again", None);
                    }
                }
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
        // the internet is often not there yet when it is opened: soon once more, a few times
        self.news.bad += 1;
        self.news.next = now() + 20;
        self.news.kept.looked = 0;
        if self.news.bad <= 4 {
            self.act(json!({"a": "later", "ms": 21_000 * self.news.bad, "n": 0}));
        }
        self.relist();
    }
    fn news_link(&self) -> String {
        format!("{}/Interust.apk", self.news.base)
    }
    fn news_name(&self) -> String {
        format!("Interust {}.apk", self.news.info.as_ref().map_or("", |i| &i.version))
    }
    /// Is this download one of ours?
    fn news_file(&self, d: &Down) -> bool {
        !self.news.base.is_empty() && d.url == self.news_link() && d.name.starts_with("Interust ")
    }
    /// Out of the list, with the file.
    fn news_drop(&mut self, id: u64) {
        let sheet = std::mem::replace(&mut self.sheet, Sheet::None);
        self.tap(Act::DownDrop(id, true));
        self.sheet = sheet;
    }
    /// Loads the new version like any other file; goes on if a part of it is there.
    fn news_load(&mut self) {
        let Some(i) = self.news.info.clone() else { return };
        let name = self.news_name();
        // those of versions in between
        let l: Vec<_> = self.downs.iter().filter(|d| self.news_file(d) && (d.name != name || i.size > 0 && d.size > 0 && d.size != i.size)).map(|d| d.id).collect();
        l.into_iter().for_each(|d| self.news_drop(d));
        (self.news.drop, self.news.found) = (1.0, false);
        let there = self.downs.iter().find(|d| self.news_file(d)).map(|d| (d.id, d.how));
        self.news.old = there.is_some();
        if let Some((id, How::Done)) = there {
            self.news.down = id;
            return self.news_check();
        }
        let id = there.map_or_else(
            || {
                let id = self.downs.iter().map(|d| d.id).max().unwrap_or(0) + 1;
                self.downs.push(Down { id, url: self.news_link(), name, kind: "application/vnd.android.package-archive".into(), page: "https://github.com/".into(), size: i.size, time: now(), ..Default::default() });
                id
            },
            |d| d.0,
        );
        (self.news.down, self.news.step) = (id, Step::Loads);
        if !matches!(there, Some((_, How::Runs))) {
            self.down_go(id);
        }
    }
    fn news_check(&mut self) {
        let Some(d) = self.downs.iter().find(|d| d.id == self.news.down) else { return };
        let i = self.news.info.clone().unwrap_or_default();
        self.news.step = Step::Checks;
        self.act(json!({"a": "check", "file": d.file, "size": i.size, "sha": i.sha256}));
    }
    /// After each event: what became of the download?
    pub fn news_tidy(&mut self) {
        if !matches!(self.news.step, Step::Loads | Step::Here) {
            return;
        }
        let how = self.downs.iter().find(|d| d.id == self.news.down).map(|d| d.how);
        match (self.news.step, how) {
            (Step::Loads, Some(How::Done)) => self.news_check(),
            (Step::Loads, Some(How::Runs)) | (Step::Here, Some(How::Done)) => {}
            // paused, stopped, or taken out of the list
            _ => self.news.step = Step::Out,
        }
    }
    /// Is this the download of the new version? Its end needs no other message than the banner.
    pub fn news_is(&self, id: u64) -> bool {
        self.news.step == Step::Loads && self.news.down == id
    }
    /// How much is there, and how much it will be.
    pub fn news_far(&self) -> (u64, u64) {
        self.downs.iter().find(|d| d.id == self.news.down).map_or((0, 0), |d| (d.got, d.size))
    }
    fn news_not_now(&mut self, s: u64) {
        let k = &mut self.news.kept;
        (k.later, k.until) = (self.news.info.as_ref().map(|i| i.version.clone()).unwrap_or_default(), now() + s);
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
            Step::Here => !snoozed,
            Step::Loads => true,
            Step::Checks => !n.found,
            _ => false,
        }
    }
    pub fn news_tap(&mut self, a: Act) {
        match a {
            Act::NewsLook if matches!(self.news.step, Step::Out | Step::Here) => {
                self.sheet = Sheet::News;
                self.news_look(false, true); // (there may be an even newer one)
            }
            Act::NewsLook if matches!(self.news.step, Step::Loads | Step::Checks) => self.tap(Act::Go(Over::Downs)),
            Act::NewsLook => {
                self.news_look(true, true);
                self.relist();
            }
            Act::NewsLater => self.news_not_now(24 * HOUR),
            Act::NewsRead => self.sheet = Sheet::News,
            Act::NewsGo if self.news.step == Step::Out => {
                self.news.kept.until = 0; // "Later" is over
                self.news_load();
                // it is seen at the top how far it is
                self.over = Over::None;
                self.find = None;
            }
            Act::NewsGo if self.news.step == Step::Here => {
                let file = self.downs.iter().find(|d| d.id == self.news.down).map(|d| d.file.clone()).unwrap_or_default();
                self.act(json!({"a": "install", "file": file, "name": self.news_name(), "url": self.news_link()}));
            }
            Act::NewsStop => {
                self.news_drop(self.news.down);
                self.news.step = Step::Out;
                self.news_not_now(24 * HOUR);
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
            Step::Loads | Step::Checks => format!("Version {v} is being downloaded"),
            Step::Here => format!("Version {v} is downloaded. Tap to install it"),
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
