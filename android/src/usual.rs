//! The browser for links in other apps. Android opens them in one browser, the default one, and does not ask.
//! So Interust asks the user once whether it may be that one.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::shared::now;
use crate::app::{Act, App, Over, Sheet};

const DAY: u64 = 86400;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    /// how often the user said "Not now", and when it may ask again
    no: u32,
    until: u64,
}

#[derive(Default)]
pub struct Usual {
    /// is it Interust? (None: Android has not said so yet)
    pub own: Option<bool>,
    /// the name of the other one
    pub who: String,
    /// Android asks the user now; was it the banner that led there?
    asked: Option<bool>,
    kept: Kept,
    /// how far the banner has come down: 0 to 1
    pub drop: f32,
}

impl App {
    pub fn usual_start(&mut self) {
        if !self.private {
            self.usual.kept = self.read("usual.json");
        }
    }
    /// What Android says.
    pub fn usual_word(&mut self, own: bool, who: &str) {
        let u = &mut self.usual;
        (u.own, u.who) = (Some(own), who.chars().filter(|c| !c.is_control()).take(24).collect());
        match u.asked.take() {
            Some(_) if own => self.say("Links in other apps now open in Interust", None),
            Some(true) => self.usual_later(),
            _ => {}
        }
    }
    fn usual_later(&mut self) {
        let k = &mut self.usual.kept;
        (k.no, k.until) = (k.no + 1, now() + 14 * DAY);
        self.write("usual.json", &self.usual.kept);
    }
    /// The question at the top of the home page is there. Twice at most, and never together with a new version.
    pub fn usual_shown(&self) -> bool {
        let u = &self.usual;
        let wait = now() < u.kept.until && u.kept.until < now() + 15 * DAY;
        u.own == Some(false) && u.asked.is_none() && u.kept.no < 2 && !wait && !self.private && self.tab().home && self.over == Over::None && self.sheet == Sheet::None && self.find.is_none() && !self.news_shown()
    }
    pub fn usual_tap(&mut self, a: Act) {
        if a == Act::UsualNo {
            return self.usual_later();
        }
        if self.usual.own != Some(true) {
            self.usual.asked = Some(self.usual_shown());
        }
        self.act(json!({"a": "default"}));
    }
    /// For the line in the settings.
    pub fn usual_say(&self) -> String {
        match (self.usual.own, self.usual.who.as_str()) {
            (Some(true), _) => "Links in other apps open in Interust".into(),
            (Some(false), w) if !w.is_empty() => format!("Links in other apps open in {w}. Tap to change"),
            _ => "Tap to open links in other apps in Interust".into(),
        }
    }
    /// A text or a link that another app shares with Interust.
    pub fn shared(&mut self, t: &str) {
        let t: String = t.chars().take(4000).collect();
        let link = t.split_whitespace().find_map(|w| {
            let low = w.to_ascii_lowercase();
            let i = low.find("https://").or_else(|| low.find("http://"))?;
            let u = w[i..].trim_end_matches(['.', ',', ';', ':', '!', '?', '"', '\'', '>', '\u{201d}', '\u{2019}', '\u{bb}']);
            // a bracket belongs to the sentence unless it was opened in the link
            let u = if u.ends_with(')') && !u.contains('(') { &u[..u.len() - 1] } else { u };
            (u.len() > low[i..].find("://").unwrap_or(0) + 3).then(|| u.to_string())
        });
        if let Some(u) = link {
            self.visit(&u, true);
        } else {
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect::<String>();
            if !t.is_empty() {
                self.search(&t);
            }
        }
    }
}
