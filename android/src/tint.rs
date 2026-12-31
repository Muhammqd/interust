//! The user's own colours: three of them, everything else is worked out from these.

use serde_json::json;

use crate::app::{Act, App, Set, Sheet};
use crate::pen::{code, from_code, hsv, rgb, Rgb, R};

pub const NAMES: [&str; 3] = ["Background", "Text", "Main colour"];
/// A finger on one of the three slides.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Slide {
    pub which: usize,
    pub at: R,
}

impl App {
    pub fn tint_open(&mut self, i: usize) {
        self.tint = hsv(self.set.own[i % 3]);
        self.sheet = Sheet::Tint3(i % 3);
    }
    fn tint_set(&mut self, i: usize, c: Rgb) {
        self.set.own[i % 3] = c;
    }
    /// The finger is at `x` of the slide.
    pub fn slides(&mut self, s: Slide, x: f32) {
        let Sheet::Tint3(i) = self.sheet else { return };
        let v = ((x - s.at.x) / s.at.w).clamp(0.0, 1.0);
        self.tint[s.which % 3] = if s.which == 0 { v * 359.9 } else { v };
        self.tint_set(i, rgb(self.tint));
    }
    pub fn tint_tap(&mut self, a: Act, sheet: Sheet) {
        match a {
            Act::Tint(i) => self.tint_open(i),
            Act::TintCode(i) => {
                self.sheet = sheet;
                self.act(json!({"a": "form", "id": format!("tint:{i}"), "title": NAMES[i % 3], "yes": "OK", "l": [["Code, like #7c5cff", code(self.set.own[i % 3])]]}));
            }
            _ => {}
        }
    }
    pub fn tint_form(&mut self, what: &str, text: &str) {
        let i = what.parse::<usize>().unwrap_or(0) % 3;
        let Some(c) = from_code(text) else { return self.say("That is not a code of a colour", None) };
        self.tint_set(i, c);
        self.tint = hsv(c);
        self.set_now();
    }
    /// The line of the settings that belongs to it.
    pub fn tint_of(s: Set) -> Option<usize> {
        [Set::OwnGround, Set::OwnText, Set::OwnMain].iter().position(|x| *x == s)
    }
}
