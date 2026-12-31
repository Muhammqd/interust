//! "Download later": files that wait for the hours the user has chosen. Android wakes the program then (Night.java),
//! also when no window is open.

use serde_json::{json, Value};

use crate::app::{Act, App, How, Over};
use crate::shared::now;

/// So many of them at the same time.
const AT_ONCE: usize = 3;
const QUARTER: u64 = 15 * 60_000;

pub fn clock(h: u8) -> String {
    format!("{}:00", h % 24)
}

impl App {
    /// The time of the day here, in milliseconds.
    fn day_ms(&self) -> u64 {
        (now() as i64 + self.zone * 60).rem_euclid(86_400) as u64 * 1000
    }
    /// Are these the hours? The same hour twice: always.
    pub fn night(&self) -> bool {
        let (a, b, t) = (self.set.night.0 as u64 % 24, self.set.night.1 as u64 % 24, self.day_ms() / 3_600_000);
        if a < b { t >= a && t < b } else { a == b || t >= a || t < b }
    }
    /// How long until they begin.
    fn night_wait(&self) -> u64 {
        if self.night() { 0 } else { (self.set.night.0 as u64 % 24 * 3_600_000 + 86_400_000 - self.day_ms()) % 86_400_000 }
    }
    /// Starts what waits if it is time, and tells Android when to wake us if not.
    pub fn night_go(&mut self) {
        if self.private || !self.downs.iter().any(|d| d.how == How::Later) {
            return;
        }
        if self.night() {
            loop {
                let runs = self.downs.iter().filter(|d| d.later && d.how == How::Runs).count();
                let Some(id) = self.downs.iter().find(|d| d.how == How::Later).map(|d| d.id).filter(|_| runs < AT_ONCE) else { break };
                self.down_go(id);
            }
        }
        // (while they run it looks again: Android ends such work after some minutes)
        let ms = self.night_wait().max(if self.night() { QUARTER } else { 0 });
        self.act(json!({"a": "night", "ms": ms}));
    }
    /// The hours are over, or Android wants the program to rest.
    pub fn night_stop(&mut self) {
        let l: Vec<_> = self.downs.iter_mut().filter(|d| d.later && d.how == How::Runs).map(|d| {
            (d.how, d.speed) = (How::Later, 0);
            d.id
        }).collect();
        if l.is_empty() {
            return;
        }
        for id in l {
            self.act(json!({"a": "hold", "id": id}));
        }
        self.write("downloads.json", &self.downs);
        let ms = if self.night() { 60_000 } else { self.night_wait() };
        self.act(json!({"a": "night", "ms": ms}));
        self.relist();
    }
    /// This one waits.
    pub fn night_put(&mut self, id: u64) {
        let Some(d) = self.downs.iter_mut().find(|d| d.id == id) else { return };
        let runs = d.how == How::Runs;
        (d.how, d.later, d.speed, d.why) = (How::Later, true, 0, String::new());
        if runs {
            self.act(json!({"a": "hold", "id": id}));
        }
        self.night_go();
        self.write("downloads.json", &self.downs);
        self.relist();
        let text = if self.night() { "Download started".into() } else { format!("It will be downloaded at {}", clock(self.set.night.0)) };
        self.say(text, if self.over == Over::Downs { None } else { Some(("Show", Act::Go(Over::Downs))) });
    }
    /// The folder that was chosen for downloads.
    pub fn folder(&mut self, v: &Value) {
        let s = |k: &str| v[k].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect::<String>();
        let (uri, name) = (s("uri"), s("name"));
        if uri.starts_with("content://") {
            // "primary:Music/New", "1A2B-3C4D:Films"
            let (disk, path) = name.split_once(':').unwrap_or(("", &name));
            let path = if path.is_empty() { "The whole disk" } else { path };
            self.set.dir_name = if disk == "primary" || disk.is_empty() { path.into() } else { format!("Memory card, {path}") };
            self.set.dir = uri;
            self.set_now();
            self.relist();
        }
    }
}
