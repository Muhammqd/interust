//! Where everything on the home page is: what the user has moved, taken away and written.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What can be taken away and brought back.
pub const PARTS: [&str; 4] = ["title", "search", "add", "custom"];
pub const MAX_TEXTS: usize = 12;

/// The place of something, in pixels of a screen at 100 %. In the middle part of the page it keeps its
/// distance from the middle, near an edge its distance from that edge. So things that belong together stay
/// together when the window gets another size.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Place {
    /// -1: from the left, 0: the middle, 1: from the right
    pub ax: i8,
    pub ay: i8,
    pub x: f32,
    pub y: f32,
}
impl Place {
    /// `aw`, `ah`: the size of the page.
    pub fn of(x: f32, y: f32, w: f32, h: f32, aw: f32, ah: f32) -> Place {
        let side = |mid: f32, all: f32, near: f32| if (mid - all / 2.0).abs() <= near { 0 } else if mid < all / 2.0 { -1 } else { 1 };
        let off = |a: i8, p: f32, size: f32, all: f32| {
            let v = match a {
                -1 => p,
                1 => all - p - size,
                _ => p + size / 2.0 - all / 2.0,
            };
            (v * 10.0).round() / 10.0
        };
        let (ax, ay) = (side(x + w / 2.0, aw, 400.0), side(y + h / 2.0, ah, 240.0));
        Place { ax, ay, x: off(ax, x, w, aw), y: off(ay, y, h, ah) }
    }
    /// The top left corner of something of that size; always on the page.
    pub fn spot(&self, w: f32, h: f32, aw: f32, ah: f32) -> (f32, f32) {
        let at = |a: i8, v: f32, size: f32, all: f32| {
            let p = match a {
                -1 => v,
                1 => all - v - size,
                _ => all / 2.0 + v - size / 2.0,
            };
            p.min(all - size - 4.0).max(4.0)
        };
        (at(self.ax, self.x, w, aw), at(self.ay, self.y, h, ah))
    }
    pub fn clean(self) -> Option<Place> {
        let ok = |v: f32| v.is_finite() && v.abs() < 20_000.0;
        (ok(self.x) && ok(self.y) && (-1..=1).contains(&self.ax) && (-1..=1).contains(&self.ay)).then_some(self)
    }
}

/// Something that the user has written on the page.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Words {
    pub id: u32,
    pub text: String,
    pub size: u32,
    pub bold: bool,
    /// empty: the colour of the theme's text
    pub color: String,
    pub at: Option<Place>,
}
impl Words {
    /// The name at the top as it comes.
    pub fn name() -> Words {
        Words { text: "Interust".into(), size: 52, bold: true, ..Default::default() }
    }
    pub fn clean(mut self) -> Option<Words> {
        let t: String = self.text.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).take(300).collect();
        self.text = t.trim().lines().take(8).collect::<Vec<_>>().join("\n");
        self.size = self.size.clamp(10, 120);
        if crate::paint::hex(&self.color).is_none() || self.color.len() != 7 {
            self.color.clear();
        }
        self.at = self.at.and_then(Place::clean);
        (!self.text.is_empty()).then_some(self)
    }
}

/// home-look.json
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Look {
    pub hidden: Vec<String>,
    /// what was moved: one of PARTS, or "sites" for all sites that are in the row
    pub at: BTreeMap<String, Place>,
    /// the name at the top, when it is not "Interust"
    pub title: Option<Words>,
    pub texts: Vec<Words>,
}
impl Look {
    pub fn parse(raw: &str) -> Option<Look> {
        serde_json::from_str::<Look>(raw).ok().map(Look::clean)
    }
    pub fn clean(mut self) -> Look {
        let known = |k: &str| PARTS.contains(&k);
        self.hidden.retain(|k| known(k));
        self.hidden.sort();
        self.hidden.dedup();
        self.at.retain(|k, p| (known(k) || k == "sites") && p.clean().is_some());
        self.title = self.title.and_then(Words::clean);
        self.texts = self.texts.into_iter().filter_map(Words::clean).take(MAX_TEXTS).collect();
        self
    }
    pub fn shows(&self, part: &str) -> bool {
        !self.hidden.iter().any(|h| h == part)
    }
    /// Writes a text anew (`id`: the one it takes the place of), or changes the name ("title").
    pub fn write(&mut self, id: &str, w: Words) -> bool {
        let Some(mut w) = w.clean() else { return false };
        if id == "title" {
            w.at = None; // (that is in `at`)
            self.title = (w != Words::name()).then_some(w);
            return true;
        }
        let old = id.parse::<u32>().ok().and_then(|n| self.texts.iter().position(|t| t.id == n));
        match old {
            Some(i) => self.texts[i] = Words { id: self.texts[i].id, at: self.texts[i].at, ..w },
            None if self.texts.len() < MAX_TEXTS => {
                w.id = self.texts.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                self.texts.push(w);
            }
            None => return false,
        }
        true
    }
    /// Moves something; None: back to where it usually is.
    pub fn place(&mut self, what: &str, at: Option<Place>) {
        let at = at.and_then(Place::clean);
        if let Some(t) = what.strip_prefix("t:").and_then(|n| n.parse::<u32>().ok()).and_then(|n| self.texts.iter_mut().find(|t| t.id == n)) {
            t.at = at;
        } else if let Some(p) = at {
            if what == "sites" || PARTS.contains(&what) {
                self.at.insert(what.into(), p);
            }
        } else {
            self.at.remove(what);
        }
    }
    pub fn hide(&mut self, what: &str) {
        if let Some(n) = what.strip_prefix("t:").and_then(|n| n.parse::<u32>().ok()) {
            self.texts.retain(|t| t.id != n);
        } else if PARTS.contains(&what) && self.shows(what) {
            self.hidden.push(what.into());
            self.at.remove(what); // it comes back to its usual place
        }
    }
    pub fn show(&mut self, what: &str) {
        self.hidden.retain(|h| h != what);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        // back to the very same spot in a window of the same size, wherever it is
        for (aw, ah) in [(1280.0, 710.0), (600.0, 300.0), (2560.0, 1300.0)] {
            for x in (4..(aw as i32 - 96)).step_by(37) {
                for y in (4..(ah as i32 - 98)).step_by(41) {
                    let p = Place::of(x as f32, y as f32, 92.0, 94.0, aw, ah);
                    let (a, b) = p.spot(92.0, 94.0, aw, ah);
                    assert!((a - x as f32).abs() < 0.11 && (b - y as f32).abs() < 0.11, "{x} {y} {p:?} {a} {b}");
                    assert_eq!(p.clean(), Some(p));
                }
            }
        }
        // corners stay corners, and two in the middle keep their distance
        let c = Place::of(1180.0, 20.0, 92.0, 94.0, 1280.0, 710.0);
        assert_eq!((c.ax, c.ay, c.spot(92.0, 94.0, 1920.0, 1000.0)), (1, -1, (1820.0, 20.0)));
        let (a, b) = (Place::of(500.0, 300.0, 92.0, 94.0, 1280.0, 710.0), Place::of(606.0, 300.0, 92.0, 94.0, 1280.0, 710.0));
        for w in [700.0, 1280.0, 2000.0] {
            assert_eq!(b.spot(92.0, 94.0, w, 600.0).0 - a.spot(92.0, 94.0, w, 600.0).0, 106.0);
        }
        // never outside
        let far = Place { ax: -1, ay: 1, x: 5000.0, y: -900.0 };
        assert_eq!(far.spot(92.0, 94.0, 600.0, 400.0), (504.0, 302.0));
        assert_eq!(far.spot(900.0, 900.0, 600.0, 400.0), (4.0, 4.0));
        assert_eq!(Place { x: f32::NAN, ..far }.clean(), None);
        assert_eq!(Place { ax: 7, ..far }.clean(), None);
    }
    #[test]
    fn looks() {
        let mut l = Look::default();
        assert!(l.shows("title"));
        l.place("title", Some(Place { x: 5.0, ..Default::default() }));
        l.hide("title");
        l.hide("title");
        l.hide("nonsense");
        assert_eq!((l.hidden.len(), l.at.len(), l.shows("title")), (1, 0, false));
        l.show("title");
        assert_eq!(l, Look::default());
        let w = |t: &str| Words { text: t.into(), size: 20, ..Default::default() };
        assert!(l.write("", w(" Hello \r\n you ")) && l.write("", w("Two")) && !l.write("", w(" \n ")));
        assert_eq!(l.texts.iter().map(|t| (t.id, t.text.as_str())).collect::<Vec<_>>(), [(1, "Hello \n you"), (2, "Two")]);
        l.place("t:2", Some(Place { ax: 1, ..Default::default() }));
        assert!(l.write("2", w("Zwei")));
        assert_eq!((l.texts[1].text.as_str(), l.texts[1].at.unwrap().ax), ("Zwei", 1));
        l.hide("t:1");
        assert!(l.texts.len() == 1 && l.write("", w("Three")) && l.texts[1].id == 3);
        assert!(l.write("title", Words { text: "My page".into(), size: 52, bold: true, ..Default::default() }) && l.title.is_some());
        assert!(l.write("title", Words::name()) && l.title.is_none());
        for _ in 0..30 {
            l.write("", w("x"));
        }
        assert_eq!(l.texts.len(), MAX_TEXTS);
        // what is kept is read again as it was, and nonsense does no harm
        l.place("sites", Some(Place { ay: -1, y: 9.0, ..Default::default() }));
        assert_eq!(Look::parse(&serde_json::to_string(&l).unwrap()), Some(l));
        assert_eq!(Look::parse("{}"), Some(Look::default()));
        assert_eq!(Look::parse("junk"), None);
        let odd = Look::parse(r#"{"hidden":["title","title","x"],"at":{"x":{"x":1},"add":{"x":1e30}},"texts":[{"text":"a","size":5000,"color":"red"},{"text":""}]}"#).unwrap();
        assert_eq!((odd.hidden, odd.at.len(), odd.texts.len(), odd.texts[0].size, odd.texts[0].color.as_str()), (vec!["title".to_string()], 0, 1, 120, ""));
    }
}
