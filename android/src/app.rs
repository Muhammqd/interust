//! The browser itself: tabs, lists, settings, downloads, and what a tap does. look.rs paints it.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::keys::Keys;
use crate::news::News;
use crate::passwords::Vault;
use crate::pen::{Pen, Theme, ACCENTS, R};
use crate::popups::{self, Say};
use crate::shared::*;
use crate::tongue::Tongue;
use crate::translate::LANGS;
use crate::values::{speed, LIMITS};
use crate::{guess, siteicon};

/// So many tabs keep their page in memory; the others are asleep and open again when they are looked at.
const AWAKE: usize = 3;
pub const BAR: f32 = 56.0;
pub const ROW: f32 = 60.0;
/// The finger may tremble so far and it is still a tap.
const SLOP: f32 = 9.0;
/// More sites do not fit on the home page.
pub const MOST_SITES: usize = 12;
pub const ZOOMS: [u16; 7] = [75, 90, 100, 110, 125, 150, 175];
const PHONE_JS: &str = include_str!("phone.js");

#[derive(Default, Clone)]
pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    /// the home page is in front; a page may still wait behind it
    pub home: bool,
    /// Android has a page for it
    pub awake: bool,
    pub back: bool,
    pub fwd: bool,
    /// how far it is loaded, in percent; 100: done
    pub load: u8,
    /// counts up; the smallest was not looked at for longest
    seen: u64,
    /// opened by this tab: "back" closes it and returns there
    pub from: u64,
    /// opened by another app: "back" returns to that app
    visitor: bool,
    /// when its page last broke down
    broke: u64,
    pub desktop: bool,
    /// the page before Google translated it
    pub tr_from: String,
}
#[derive(Serialize, Deserialize, Default)]
struct Kept {
    tabs: Vec<(String, String)>,
    active: usize,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub engine: usize,
    pub suggest: bool,
    /// 0: like the phone, 1: dark, 2: light
    pub theme: u8,
    pub accent: usize,
    pub ads: bool,
    pub trackers: bool,
    pub popups: bool,
    /// save passwords and fill them in
    pub keys: bool,
    /// websites where no ads are blocked
    pub off: Vec<String>,
    /// websites that may open windows
    pub allowed: Vec<String>,
    /// size of the text on websites, in percent
    pub zoom: u16,
    pub desktop: bool,
    /// for downloads, KB/s; 0: none
    pub limit: u64,
    /// counts the wallpapers, so that a new one gets a new name; 0: none
    pub wall: u32,
    pub soft: bool,
    /// tell about new versions
    pub updates: bool,
    /// translate pages: 0 only when asked, 1 offer it, 2 always; into which language (empty: that of the phone);
    /// is there a key for Microsoft Translator?
    pub translate: u8,
    pub tongue: String,
    pub tongue_key: bool,
}
impl Default for Settings {
    fn default() -> Settings {
        Settings { engine: 0, suggest: true, theme: 0, accent: 0, ads: true, trackers: true, popups: true, keys: true, off: Vec::new(), allowed: Vec::new(), zoom: 100, desktop: false, limit: 0, wall: 0, soft: true, updates: true, translate: 1, tongue: String::new(), tongue_key: false }
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Site {
    pub name: String,
    pub url: String,
}
#[derive(Serialize, Deserialize)]
struct Sites(Vec<Site>);
impl Default for Sites {
    fn default() -> Sites {
        let s = |n: &str, u: &str| Site { name: n.into(), url: u.into() };
        Sites(vec![s("YouTube", "https://www.youtube.com/"), s("Wikipedia", "https://www.wikipedia.org/"), s("GitHub", "https://github.com/"), s("Reddit", "https://www.reddit.com/")])
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum How {
    Runs,
    #[default]
    Waits,
    Done,
    Failed,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Down {
    pub id: u64,
    pub url: String,
    pub name: String,
    pub kind: String,
    /// the website it comes from
    pub page: String,
    /// where Android put it
    pub file: String,
    pub got: u64,
    /// 0: the server does not say
    pub size: u64,
    pub how: How,
    pub why: String,
    pub time: u64,
    #[serde(skip)]
    pub speed: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Over {
    None,
    Typing,
    Tabs,
    Marks,
    History,
    Downs,
    Keys,
    Settings,
}
/// What lies in front of the screen at the lower edge.
#[derive(Clone, PartialEq, Debug)]
pub enum Sheet {
    None,
    Menu,
    /// a page wants to open another app with this address
    Ask(String),
    /// a finger rested on a link, on a picture, or on both
    Link(String, String),
    Pick(Set),
    Sure(Set),
    Site(usize),
    Mark(String),
    Down(u64),
    Save(Down),
    /// a window that was not opened, and the website that wanted it
    Popup(String, String),
    /// passwords: the ones that fit to this page; one of them (website, user); a file with some; how many came
    Keys,
    Key(String, String),
    Import,
    Imported(usize),
    /// what is new in the version that is out, or in this one
    News,
}
/// One line of the settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Set {
    Engine,
    Suggest,
    Default,
    Theme,
    Accent,
    Wall,
    WallOff,
    Soft,
    Ads,
    Trackers,
    Popups,
    Forget,
    ClearHistory,
    ClearAll,
    Keys,
    KeysOpen,
    KeysImport,
    KeysClear,
    Zoom,
    Desktop,
    Limit,
    Tongue,
    TongueHow,
    TongueKey,
    Updates,
    NewsLook,
    About,
}
/// What the lists (bookmarks, history, downloads, settings) consist of.
#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    Head(String),
    Mark(usize),
    Visit(usize),
    Down(u64),
    Key(usize),
    Never(String),
    Set(Set),
    Empty(&'static str),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Nothing,
    Address,
    Home,
    Tabs,
    Menu,
    Close,
    Empty,
    Site(usize),
    AddSite,
    EditSite(usize),
    MoveSite(usize, isize),
    DropSite(usize),
    Row(usize),
    Tab(u64),
    Shut(u64),
    ShutAll,
    Reopen,
    New,
    Private,
    Back,
    Fwd,
    Reload,
    Star,
    Share,
    Copy,
    Yes,
    LinkTab,
    LinkPrivate,
    SaveImage,
    OpenImage,
    Go(Over),
    Open(String),
    OpenTab(String),
    /// the three dots of a bookmark or a download
    MarkMenu(String),
    EditMark(String),
    DropMark(String),
    DropVisit(usize),
    DownMenu(u64),
    DownGo(u64),
    DownStop(u64),
    DownOpen(u64),
    DownDrop(u64, bool),
    DownCancel(u64),
    KeyMenu(String, String),
    KeyFill(usize),
    KeyOffer,
    KeySave,
    KeyNever,
    KeyNo,
    KeyShow(String, String),
    KeyCopy(String, String),
    KeyUser(String, String),
    KeyDrop(String, String),
    KeyAsk(String),
    KeyImport(bool),
    KeyTrash,
    NewsGo,
    NewsLater,
    NewsRead,
    NewsLook,
    Translate,
    TranslateNo,
    Save,
    Find,
    FindNext(bool),
    Desktop,
    Shield,
    Set(Set),
    Choose(Set, usize),
    PopupOpen,
    PopupAlways,
    ShowPopup(String, String),
}

struct Touch {
    act: Act,
    x: f32,
    y: f32,
    /// the finger moves the list
    drags: bool,
    /// it moved too far for a tap
    off: bool,
    last: (f32, f64),
    /// a tab that is pushed aside, or the address bar
    aside: f32,
}
/// A short message at the lower edge, with one thing to tap.
pub struct Note {
    pub text: String,
    pub more: Option<(&'static str, Act)>,
    n: u64,
}

pub struct App {
    dir: PathBuf,
    /// incognito: an app of its own beside the normal one, that writes nothing down
    pub private: bool,
    pub w: f32,
    pub h: f32,
    pub tabs: Vec<Tab>,
    pub active: usize,
    next: u64,
    clock: u64,
    pub history: Vec<HistoryItem>,
    pub marks: Vec<Bookmark>,
    pub sites: Vec<Site>,
    pub set: Settings,
    pub downs: Vec<Down>,
    pub keys: Keys,
    pub news: News,
    pub tr: Tongue,
    /// the language of the phone
    pub lang: String,
    closed: Vec<(String, String)>,
    /// windows that pages opened and that are not shown before it is clear where they lead: id, tab, address
    hidden: Vec<(u64, u64, String)>,
    pub logos: HashSet<String>,
    pub over: Over,
    pub sheet: Sheet,
    pub typed: String,
    pub rows: Vec<Value>,
    /// what is searched for in a list, and its lines: where they begin, how high they are
    pub query: String,
    pub lines: Vec<(f32, f32, Line)>,
    /// text searched for on the page, which place, how many
    pub find: Option<(String, u32, u32)>,
    pub note: Option<Note>,
    pub scroll: f32,
    /// dp per millisecond
    speed: f32,
    frame: f64,
    /// how far the list can go; worked out while painting
    pub most: Cell<f32>,
    touch: Option<Touch>,
    /// a screen or a sheet comes up: 0 to 1
    pub show: f32,
    pub rise: f32,
    /// memory of Interust, free memory of the phone, in MB; requests stopped on this page
    pub mem: (u64, u64, u64),
    dark: bool,
    /// minutes that the clock here is ahead of the one in London
    pub zone: i64,
    pub version: String,
    /// Android has to hear the settings again
    changed: bool,
    dirty: bool,
    out: Vec<Value>,
}

pub fn web(u: &str) -> bool {
    let u = u.get(..8).unwrap_or(u).to_ascii_lowercase();
    u.starts_with("https://") || u.starts_with("http://")
}
/// The website without "www.", as people say it.
pub fn host(u: &str) -> String {
    let h = host_of(u);
    h.strip_prefix("www.").map(String::from).unwrap_or(h)
}
/// A name that every phone can store.
fn file_name(n: &str) -> String {
    let n: String = n.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '_' } else { c }).collect();
    let n = n.trim().trim_start_matches('.').trim();
    // the end says what it is; the middle can go
    let (a, b) = match n.rsplit_once('.') {
        Some((a, b)) if b.len() < 12 => (a, format!(".{b}")),
        _ => (n, String::new()),
    };
    let a: String = a.chars().take(100).collect();
    if a.is_empty() { format!("download{b}") } else { a + &b }
}

impl App {
    pub fn new(dir: PathBuf, private: bool) -> App {
        let mut a = App {
            dir, private, w: 0.0, h: 0.0, tabs: Vec::new(), active: 0, next: 1, clock: 0, history: Vec::new(), marks: Vec::new(), sites: Vec::new(), set: Settings::default(), downs: Vec::new(), keys: Keys::default(), news: News::default(), tr: Tongue::default(), lang: String::new(), closed: Vec::new(), hidden: Vec::new(), logos: HashSet::new(),
            over: Over::None, sheet: Sheet::None, typed: String::new(), rows: Vec::new(), query: String::new(), lines: Vec::new(), find: None, note: None, scroll: 0.0, speed: 0.0, frame: 0.0, most: Cell::new(0.0), touch: None, show: 1.0, rise: 1.0,
            mem: (0, 0, 0), dark: true, zone: 0, version: String::new(), changed: true, dirty: false, out: Vec::new(),
        };
        a.keys.vault = Vault::new(&a.dir);
        a.history = a.read("history.json");
        a.marks = a.read("bookmarks.json");
        a.set = a.read("settings.json");
        a.sites = a.read::<Sites>("home.json").0;
        a.sites.retain(|s| web(&s.url));
        if !private {
            a.downs = a.read("downloads.json");
            // Android has ended the program meanwhile
            a.downs.iter_mut().filter(|d| d.how == How::Runs).for_each(|d| d.how = How::Waits);
            let k: Kept = a.read("tabs.json");
            for (url, title) in k.tabs.into_iter().take(200) {
                let home = !web(&url);
                let t = a.fresh();
                (t.home, t.url, t.title) = (home, if home { String::new() } else { url }, title);
            }
            a.active = k.active.min(a.tabs.len().max(1) - 1);
        }
        if a.tabs.is_empty() {
            a.fresh();
        }
        a.apply();
        a
    }
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
    pub fn read<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        fs::read(self.dir.join(name)).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default()
    }
    /// First beside it, then in its place: the battery may go empty in the middle.
    pub fn write<T: Serialize + ?Sized>(&self, name: &str, v: &T) {
        if self.private {
            return;
        }
        let new = self.dir.join(format!("{name}.new"));
        if serde_json::to_vec(v).ok().and_then(|s| fs::write(&new, s).ok()).is_some() {
            let _ = fs::rename(&new, self.dir.join(name));
        }
    }
    fn save(&mut self) {
        let tabs = self.tabs.iter().map(|t| if t.home { Default::default() } else { (t.url.clone(), t.title.clone()) }).collect();
        self.write("tabs.json", &Kept { tabs, active: self.active });
        if std::mem::take(&mut self.dirty) {
            self.write("history.json", &self.history);
        }
    }
    /// The settings hold from now on, and are kept.
    fn apply(&mut self) {
        let s = &self.set;
        crate::set_block(s.ads, s.trackers, s.off.clone());
        popups::set(s.popups, &s.off, &s.allowed);
        self.changed = true;
    }
    pub fn set_now(&mut self) {
        self.apply();
        self.write("settings.json", &self.set);
    }
    pub fn theme(&self) -> Theme {
        let light = match self.set.theme {
            1 => false,
            2 => true,
            _ => !self.dark,
        };
        Theme::new(light, self.set.accent, self.private)
    }
    fn fresh(&mut self) -> &mut Tab {
        let id = self.next;
        self.next += 1;
        let desktop = self.set.desktop;
        self.tabs.push(Tab { id, home: true, load: 100, desktop, ..Default::default() });
        self.tabs.last_mut().unwrap()
    }
    /// Android has closed the window and all pages with it.
    pub fn windows_gone(&mut self) {
        for t in &mut self.tabs {
            (t.awake, t.back, t.fwd, t.load) = (false, false, false, 100);
        }
        self.hidden.clear();
        (self.over, self.sheet, self.touch, self.find, self.note) = (Over::None, Sheet::None, None, None, None);
        self.changed = true;
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn front(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    fn find_tab(&mut self, id: &Value) -> Option<&mut Tab> {
        let id = id.as_u64()?;
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    pub fn act(&mut self, v: Value) {
        self.out.push(v);
    }
    pub fn say(&mut self, text: impl Into<String>, more: Option<(&'static str, Act)>) {
        self.clock += 1;
        self.note = Some(Note { text: text.into(), more, n: self.clock });
        let n = self.clock;
        self.act(json!({"a": "later", "ms": 5000, "n": n}));
    }
    pub fn starred(&self) -> bool {
        let u = &self.tab().url;
        self.marks.iter().any(|m| guess::bare(&m.url) == guess::bare(u))
    }

    // ---------------------------------------------------------------- what happens

    pub fn event(&mut self, v: &Value) -> Value {
        let s = |k: &str| v[k].as_str().unwrap_or("");
        let f = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let was = (self.over, self.sheet != Sheet::None);
        let mut more = json!({});
        match s("c") {
            "start" => {
                self.zone = v["zone"].as_i64().unwrap_or(0);
                self.dark = v["dark"] != false;
                self.version = s("version").into();
                self.lang = s("lang").into();
                self.changed = true;
                self.news_start();
                self.logos = v["logos"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                self.want_logos();
            }
            "dark" => {
                self.dark = v["on"] == true;
                self.changed = true;
            }
            "size" => {
                (self.w, self.h) = (f("w"), f("h"));
                self.settle();
            }
            "touch" => {
                more["take"] = json!(self.touched(s("k"), f("x"), f("y"), v["t"].as_f64().unwrap_or(0.0)));
                more["hold"] = json!(s("k") == "down" && self.touch.as_ref().is_some_and(|t| !t.off));
            }
            "hold" => self.held(),
            "frame" => self.glide(v["t"].as_f64().unwrap_or(0.0)),
            "later" if n("n") == 0 => self.news_later(),
            "later" if self.note.as_ref().is_some_and(|x| x.n == n("n")) => self.note = None,
            "typed" => match self.over {
                Over::Typing => self.type_(s("t")),
                Over::None => {
                    if let Some(f) = &mut self.find {
                        *f = (s("t").into(), 0, 0);
                        let id = self.tab().id;
                        self.act(json!({"a": "find", "id": id, "t": s("t")}));
                    }
                }
                _ => {
                    self.query = s("t").into();
                    (self.scroll, self.speed) = (0.0, 0.0);
                    self.relist();
                }
            },
            "go" => match self.over {
                Over::Typing => self.go(s("t")),
                Over::None if self.find.is_some() => self.tap(Act::FindNext(true)),
                _ => self.act(json!({"a": "nokeys"})),
            },
            "back" => self.back(),
            // ---- from the pages
            "url" => {
                let u = s("url").to_string();
                if web(&u) {
                    popups::navigation(n("id"), &u); // only to know where it is
                }
                if let Some(t) = self.find_tab(&v["id"]) {
                    if web(&u) && t.url != u {
                        let same = host_of(&t.url) == host_of(&u);
                        (t.url, t.title) = (u, String::new());
                        if !same && self.keys.list.as_ref().is_some_and(|l| Some(l.0) == v["id"].as_u64()) {
                            self.keys.list = None;
                        }
                    }
                }
                if let Some(t) = self.find_tab(&v["id"]) {
                    (t.back, t.fwd) = (v["back"] == true, v["fwd"] == true);
                }
            }
            "title" => {
                let title = s("t").to_string();
                let page = self.find_tab(&v["id"]).filter(|t| t.awake && web(&t.url)).map(|t| {
                    t.title = title;
                    (t.url.clone(), t.title.clone())
                });
                if let Some((u, t)) = page {
                    self.seen(&u, &t, false);
                }
            }
            "load" => {
                let p = n("p").min(100) as u8;
                if let Some(t) = self.find_tab(&v["id"]) {
                    t.load = p;
                }
            }
            "done" => {
                let page = self.find_tab(&v["id"]).map(|t| {
                    t.load = 100;
                    (t.url.clone(), t.title.clone())
                });
                if let Some((u, t)) = page.filter(|p| web(&p.0)) {
                    self.seen(&u, &t, true);
                    self.key_loaded(n("id"), &u);
                }
                self.save();
            }
            "pw" => self.on_key(n("id"), s("url"), s("from"), s("m")),
            "tr" => self.on_tr(n("id"), s("url"), s("from"), s("m")),
            "trans" => self.tr_word(v),
            "news" => self.news_word(v),
            "owner" => self.key_owner(v["ok"] == true, v["none"] == true),
            // may the page go there by itself? `link`: the link that was tapped, if it was one
            "nav" => more["stop"] = json!(!self.may_go(n("id"), s("url"), s("link"))),
            // a page opens a window; where it leads is not known yet
            "popup" => {
                let id = self.next;
                self.next += 1;
                let page = self.find_tab(&v["id"]).map(|t| t.url.clone()).unwrap_or_default();
                if web(s("link")) {
                    popups::clicked(n("id"), &json!([s("link")]).to_string());
                }
                self.hidden.push((id, n("id"), page));
                more["id"] = json!(id);
            }
            // now it is (or, without an address, it takes too long)
            "leads" => {
                if let Some(h) = self.hidden.iter().find(|h| h.0 == n("id")).filter(|_| web(s("link"))) {
                    popups::clicked(h.1, &json!([s("link")]).to_string());
                }
                self.leads(n("id"), s("url"));
            }
            "close" => self.shut(n("id")),
            // its page needed too much memory or broke down
            "gone" => {
                let t0 = now();
                if let Some(t) = self.find_tab(&v["id"]) {
                    (t.awake, t.back, t.fwd, t.load) = (false, false, false, 100);
                    if t0 < t.broke + 20 {
                        t.home = true; // again and again: stay out of it
                    }
                    t.broke = t0;
                }
            }
            "outside" if self.calm() => self.sheet = Sheet::Ask(s("url").into()),
            "link" if self.calm() && !self.tab().home => {
                let of = |u: &str| if web(u) { u.to_string() } else { String::new() };
                let (l, i) = (of(s("url")), of(s("img")));
                if !(l.is_empty() && i.is_empty()) {
                    self.sheet = Sheet::Link(l, i);
                }
            }
            "found" => {
                if let Some(f) = &mut self.find {
                    (f.1, f.2) = (n("i") as u32, n("n") as u32);
                }
            }
            "say" => self.say(s("t"), None),
            // ---- from the phone
            "visit" if web(s("url")) => {
                self.closer();
                let u = s("url").to_string();
                // an empty tab in front will do
                if !(self.tab().home && self.tab().url.is_empty()) {
                    self.fresh();
                    self.pick(self.tabs.len() - 1);
                }
                popups::wanted(self.tab().id, &u);
                let t = self.front();
                (t.home, t.url, t.visitor) = (false, u, v["app"] == true);
            }
            "search" => {
                self.closer();
                self.fresh();
                self.pick(self.tabs.len() - 1);
                self.go(s("t"));
            }
            "newtab" => self.tap(Act::New),
            "mem" => self.mem = (n("own"), n("free"), n("stopped")),
            "form" => self.form(s("id"), &v["v"]),
            "wall" => {
                self.set.wall = self.set.wall.wrapping_add(1).max(1);
                self.set_now();
                self.relist();
            }
            "logo" => {
                self.logos.insert(s("host").into());
            }
            // the first page of a site: which pictures does it name?
            "html" => {
                let l = siteicon::candidates(s("url"), s("html"));
                self.act(json!({"a": "icon", "host": s("host"), "urls": l}));
            }
            // ---- downloads
            "offer" if web(s("url")) => {
                let d = Down { url: s("url").into(), name: file_name(s("name")), kind: s("type").into(), page: s("page").into(), size: v["size"].as_u64().unwrap_or(0), ..Default::default() };
                self.over = Over::None;
                self.sheet = Sheet::Save(d);
            }
            "got" | "saved" | "lost" => self.down_word(v),
            "pause" => {
                self.key_away(true);
                self.dirty = true;
                self.save();
                self.write("downloads.json", &self.downs);
            }
            "resume" => {
                self.key_away(false);
                self.news_back();
            }
            // Android needs memory
            "trim" => self.sleep(1),
            _ => {}
        }
        if was.0 != self.over && self.over != Over::None {
            self.show = 0.0;
        }
        if !was.1 && self.sheet != Sheet::None {
            self.rise = 0.0;
        }
        self.key_tidy();
        self.wake();
        let t = self.tab();
        let page = !t.home && self.over == Over::None;
        more["web"] = json!(if page { t.id } else { 0 });
        more["top"] = json!(BAR);
        if let Some((r, hint, text)) = self.field().filter(|_| self.sheet == Sheet::None) {
            more["edit"] = json!({"r": [r.x, r.y, r.w, r.h], "hint": hint, "text": text});
        }
        more["frame"] = json!((self.speed != 0.0 && self.touch.is_none()) || self.show < 1.0 || self.rise < 1.0 || (self.news.drop < 1.0 && self.news_shown()));
        if std::mem::take(&mut self.changed) {
            more["set"] = self.for_android();
        }
        more["acts"] = json!(std::mem::take(&mut self.out));
        more
    }
    fn for_android(&self) -> Value {
        let (s, t) = (&self.set, self.theme());
        let c = |c: crate::pen::Rgb| 0xff00_0000u32 as i32 | (c.0 as i32) << 16 | (c.1 as i32) << 8 | c.2 as i32;
        json!({"light": t.light, "bg": c(t.bg), "panel": c(t.panel), "text": c(t.text), "muted": c(t.muted), "acc": c(t.acc), "zoom": s.zoom, "limit": s.limit, "wall": s.wall,
            "js": if s.ads { PHONE_JS } else { "" }, "off": s.off, "pw": if s.keys { crate::keys::script() } else { String::new() } + "\n" + &self.tr_script()})
    }
    fn seen(&mut self, url: &str, title: &str, new: bool) {
        // the name of a page often comes after the page
        if !self.private && (new || self.history.last().is_some_and(|h| h.url == url)) {
            self.dirty |= remember(&mut self.history, url, title);
        }
    }
    /// Nothing lies over the page.
    fn calm(&self) -> bool {
        self.over == Over::None && self.sheet == Sheet::None
    }
    fn closer(&mut self) {
        (self.over, self.sheet, self.find) = (Over::None, Sheet::None, None);
    }
    /// The page of the tab in front is there; too many others go to sleep.
    fn wake(&mut self) {
        self.clock += 1;
        let c = self.clock;
        let t = &mut self.tabs[self.active];
        t.seen = c;
        if !t.home && !t.awake {
            if web(&t.url) {
                (t.awake, t.load) = (true, 0);
                let v = json!({"a": "open", "id": t.id, "url": t.url, "desktop": t.desktop});
                self.out.push(v);
            } else {
                t.home = true;
            }
        }
        self.sleep(AWAKE);
    }
    fn sleep(&mut self, keep: usize) {
        loop {
            let front = self.tab().id;
            let awake: Vec<_> = self.tabs.iter().filter(|t| t.awake).map(|t| (t.seen, t.id)).collect();
            let Some(old) = awake.iter().filter(|t| t.1 != front).min().filter(|_| awake.len() > keep) else { return };
            let id = old.1;
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                (t.awake, t.load) = (false, 100);
            }
            self.act(json!({"a": "sleep", "id": id}));
        }
    }

    // ---------------------------------------------------------------- ads that open windows

    fn may_go(&mut self, tab: u64, url: &str, link: &str) -> bool {
        if self.hidden.iter().any(|h| h.0 == tab) {
            return true; // `leads` decides
        }
        if web(link) {
            popups::clicked(tab, &json!([link, url]).to_string());
        }
        let ok = popups::navigation(tab, url);
        if !ok {
            let page = self.find_tab(&json!(tab)).map(|t| t.url.clone()).unwrap_or_default();
            self.say("An ad wanted to take you away", Some(("Show", Act::ShowPopup(url.into(), host_of(&page)))));
        }
        ok
    }
    fn leads(&mut self, id: u64, url: &str) {
        let Some(i) = self.hidden.iter().position(|h| h.0 == id) else { return };
        let (_, from, page) = self.hidden.remove(i);
        let say = if web(url) { popups::popup(from, &page, url) } else { Say::Open(true) };
        match say {
            Say::Link | Say::Open(_) => {
                popups::fresh(id, &page, say == Say::Open(true));
                let desktop = self.set.desktop;
                let at = self.tabs.iter().position(|t| t.id == from).map_or(self.tabs.len(), |i| i + 1);
                let front = self.tab().id == from;
                self.tabs.insert(at, Tab { id, from, awake: true, url: if web(url) { url.into() } else { String::new() }, desktop, ..Default::default() });
                if front {
                    self.closer();
                    self.pick(at);
                } else if at <= self.active {
                    self.active += 1;
                }
            }
            Say::Ad | Say::Wait => {
                self.act(json!({"a": "close", "id": id}));
                self.say("Popup blocked", Some(("Show", Act::ShowPopup(url.into(), host_of(&page)))));
            }
        }
    }

    // ---------------------------------------------------------------- opening, tabs

    fn go(&mut self, typed: &str) {
        if typed.trim().is_empty() {
            return;
        }
        let engine = ENGINES[self.set.engine.min(ENGINES.len() - 1)].1;
        let u = normalize(typed, engine);
        // file:// and the like are for computers
        let u = if web(&u) { u } else { normalize(&typed.replace("://", " "), engine) };
        self.open(&u);
    }
    pub fn open(&mut self, url: &str) {
        self.closer();
        popups::wanted(self.tab().id, url);
        let t = self.front();
        (t.home, t.url, t.title, t.load) = (false, url.into(), String::new(), 5);
        if t.awake {
            let v = json!({"a": "load", "id": t.id, "url": url});
            self.act(v);
        }
    }
    pub fn open_tab(&mut self, url: &str) {
        self.closer();
        popups::wanted(self.next, url);
        let id = self.tab().id;
        let t = self.fresh();
        (t.home, t.url, t.from) = (false, url.into(), id);
        self.pick(self.tabs.len() - 1);
    }
    fn type_(&mut self, t: &str) {
        self.typed = t.into();
        let home = self.sites.iter().map(|s| (s.url.as_str(), s.name.as_str()));
        self.rows = if t.trim().is_empty() || !self.set.suggest { Vec::new() } else { guess::rows(t, self.set.engine, &self.history, home, &self.marks) };
        (self.scroll, self.speed) = (0.0, 0.0);
    }
    fn start_typing(&mut self) {
        self.find = None;
        self.over = Over::Typing;
        let t = self.tab();
        let u = if t.home { String::new() } else { t.url.clone() };
        self.type_("");
        self.typed = u;
        self.act(json!({"a": "type"}));
    }
    fn pick(&mut self, i: usize) {
        self.closer();
        let was = self.tab().id;
        self.active = i;
        if self.tab().id != was {
            self.act(json!({"a": "snap", "id": was}));
        }
    }
    fn shut(&mut self, id: u64) {
        if let Some(i) = self.hidden.iter().position(|h| h.0 == id) {
            self.hidden.remove(i);
            self.act(json!({"a": "close", "id": id}));
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let was = self.tab().id;
        let t = self.tabs.remove(i);
        popups::closed(id);
        self.act(json!({"a": "close", "id": id}));
        if web(&t.url) {
            self.closed.push((t.url, t.title));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if self.tabs.is_empty() {
            if self.private {
                self.act(json!({"a": "end"}));
            }
            self.fresh();
            self.closer();
        }
        // back to the tab it came from, else to its neighbour
        let to = if was == id { t.from } else { was };
        self.active = self.tabs.iter().position(|t| t.id == to).unwrap_or(i.min(self.tabs.len() - 1));
    }
    fn back(&mut self) {
        if self.sheet != Sheet::None {
            self.sheet = Sheet::None;
            return;
        }
        if self.over != Over::None {
            self.over = Over::None;
            return;
        }
        if self.find.is_some() {
            return self.end_find();
        }
        let t = self.tab();
        let (id, from) = (t.id, t.from);
        if t.home && web(&t.url) {
            self.front().home = false; // the page behind the home page
        } else if !t.home && t.back {
            self.act(json!({"a": "back", "id": id}));
        } else if t.visitor {
            self.act(json!({"a": "leave"}));
            self.shut(id);
        } else if from != 0 && self.tabs.iter().any(|t| t.id == from) {
            self.shut(id);
        } else if !t.home {
            let t = self.front();
            // the first page of this tab: it is over
            (t.home, t.awake, t.url, t.title) = (true, false, String::new(), String::new());
            self.act(json!({"a": "close", "id": id}));
        } else {
            self.act(json!({"a": "leave"}));
        }
    }
    fn end_find(&mut self) {
        self.find = None;
        let id = self.tab().id;
        self.act(json!({"a": "find", "id": id, "t": ""}));
    }

    // ---------------------------------------------------------------- the finger

    fn touched(&mut self, k: &str, x: f32, y: f32, t: f64) -> bool {
        match k {
            "down" => {
                let hit = self.view().1.into_iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1);
                // what nobody wants goes to the website below
                let ours = hit.is_some() || self.tab().home || !self.calm();
                let rolls = std::mem::take(&mut self.speed) != 0.0; // a tap on a moving list only stops it
                let drags = self.over != Over::None && self.sheet == Sheet::None && y > BAR;
                self.touch = ours.then_some(Touch { act: hit.unwrap_or(Act::Nothing), x, y, drags, off: rolls, last: (y, t), aside: 0.0 });
                ours
            }
            "move" => {
                let most = self.most.get();
                let Some(p) = &mut self.touch else { return false };
                let (dx, dy) = (x - p.x, y - p.y);
                if !p.off && (dx.abs() > SLOP || dy.abs() > SLOP) {
                    p.off = true;
                    p.last = (y, t);
                    if dx.abs() > dy.abs() * 1.4 && matches!(p.act, Act::Tab(_) | Act::Address) {
                        p.drags = false;
                        p.aside = dx;
                    }
                }
                if p.aside != 0.0 {
                    p.aside = if dx == 0.0 { 0.01 } else { dx };
                } else if p.off && p.drags {
                    let (dy, dt) = (p.last.0 - y, (t - p.last.1).max(1.0) as f32);
                    self.scroll = (self.scroll + dy).clamp(0.0, most);
                    // a finger that rests gives no swing, and one odd report does not decide
                    self.speed = if dt > 60.0 { 0.0 } else { self.speed * 0.4 + dy / dt * 0.6 };
                    p.last = (y, t);
                }
                true
            }
            "up" => {
                let Some(p) = self.touch.take() else { return false };
                if p.aside != 0.0 {
                    self.speed = 0.0;
                    self.aside(p.act, p.aside);
                } else if !p.off {
                    self.speed = 0.0;
                    self.tap(p.act);
                } else if t - p.last.1 > 60.0 || self.speed.abs() < 0.1 || !p.drags {
                    self.speed = 0.0;
                } else {
                    self.speed = self.speed.clamp(-8.0, 8.0);
                }
                self.frame = 0.0;
                true
            }
            _ => {
                self.speed = 0.0;
                self.touch.take().is_some()
            }
        }
    }
    /// What the finger is on, while it is down.
    pub fn pressed(&self) -> Option<&Act> {
        self.touch.as_ref().filter(|t| !t.off).map(|t| &t.act)
    }
    /// How far this tab is pushed aside.
    pub fn pushed(&self, id: u64) -> f32 {
        self.touch.as_ref().filter(|t| t.act == Act::Tab(id)).map_or(0.0, |t| t.aside)
    }
    /// Something was pushed to the side: a tab goes, on the address bar the next one comes.
    fn aside(&mut self, a: Act, dx: f32) {
        match a {
            Act::Tab(id) if dx.abs() > 80.0 => self.tap(Act::Shut(id)),
            Act::Address if dx.abs() > 60.0 => {
                let to = if dx < 0.0 { self.active + 1 } else { self.active.wrapping_sub(1) };
                if to < self.tabs.len() {
                    self.pick(to);
                }
            }
            _ => {}
        }
    }
    /// The finger rested.
    fn held(&mut self) {
        let Some(p) = self.touch.as_ref().filter(|t| !t.off) else { return };
        let to = match &p.act {
            Act::Site(i) => Sheet::Site(*i),
            Act::Open(u) if self.over == Over::Marks => Sheet::Mark(u.clone()),
            Act::Open(u) => Sheet::Link(u.clone(), String::new()),
            Act::DownGo(d) | Act::DownStop(d) | Act::DownOpen(d) => Sheet::Down(*d),
            Act::KeyMenu(s, u) => Sheet::Key(s.clone(), u.clone()),
            Act::Address if !self.tab().home => {
                self.touch = None;
                self.act(json!({"a": "buzz"}));
                return self.tap(Act::Copy);
            }
            _ => return,
        };
        self.touch = None;
        self.sheet = to;
        self.act(json!({"a": "buzz"}));
    }
    /// The list goes on by itself and comes to rest; screens come up.
    fn glide(&mut self, t: f64) {
        let dt = if self.frame == 0.0 { 8.0 } else { (t - self.frame).clamp(0.0, 50.0) } as f32;
        self.show = (self.show + dt / 170.0).min(1.0);
        self.rise = (self.rise + dt / 190.0).min(1.0);
        let falls = self.news.drop < 1.0 && self.news_shown();
        if falls {
            self.news.drop = (self.news.drop + dt / 320.0).min(1.0);
        }
        self.frame = if falls || self.show < 1.0 || self.rise < 1.0 || self.speed != 0.0 { t } else { 0.0 };
        if self.touch.is_some() || self.speed == 0.0 {
            return;
        }
        let to = self.scroll + self.speed * dt;
        self.scroll = to.clamp(0.0, self.most.get());
        self.speed *= (-dt / 325.0).exp();
        if self.speed.abs() < 0.03 || to != self.scroll {
            self.speed = 0.0;
        }
    }
    /// The list may be able to go less far now.
    fn settle(&mut self) {
        self.view();
        self.scroll = self.scroll.min(self.most.get());
    }

    pub fn tap(&mut self, a: Act) {
        let id = self.tab().id;
        // what is chosen in a sheet ends it
        let sheet = std::mem::replace(&mut self.sheet, Sheet::None);
        match a {
            Act::Nothing => self.sheet = sheet,
            Act::Address => self.start_typing(),
            Act::Home => {
                self.act(json!({"a": "snap", "id": id}));
                self.front().home = true;
                self.closer();
            }
            Act::Tabs => {
                self.act(json!({"a": "snap", "id": id}));
                self.find = None;
                self.over = Over::Tabs;
                self.scroll = 0.0;
                self.view();
                // the open one is in sight
                self.scroll = self.card(self.active).map_or(0.0, |r| r.y - BAR - r.h * 0.6).clamp(0.0, self.most.get());
            }
            Act::Menu => {
                self.find = None;
                self.sheet = Sheet::Menu;
                self.act(json!({"a": "mem", "id": id}));
            }
            Act::Close => {
                if sheet == Sheet::None {
                    if self.over == Over::None && self.find.is_some() {
                        self.end_find();
                    }
                    self.over = Over::None;
                }
            }
            Act::Empty => {
                self.type_("");
                self.act(json!({"a": "type"}));
            }
            Act::Site(i) => {
                if let Some(s) = self.sites.get(i) {
                    self.open(&s.url.clone());
                }
            }
            Act::AddSite => self.ask("site:", "Add to the home page", "", ""),
            Act::EditSite(i) => {
                if let Some(s) = self.sites.get(i).cloned() {
                    self.ask(&format!("site:{i}"), "Change this site", &s.name, &s.url);
                }
            }
            Act::MoveSite(i, by) => {
                let to = i.wrapping_add_signed(by);
                if i < self.sites.len() && to < self.sites.len() {
                    self.sites.swap(i, to);
                    self.sheet = Sheet::Site(to);
                    self.write("home.json", &self.sites);
                }
            }
            Act::DropSite(i) => {
                if i < self.sites.len() {
                    self.sites.remove(i);
                    self.write("home.json", &self.sites);
                }
            }
            Act::Row(i) => {
                let go = self.rows.get(i).and_then(|r| r["go"].as_str()).unwrap_or("").to_string();
                self.go(&go);
            }
            Act::Tab(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    self.pick(i);
                }
            }
            Act::Shut(id) => {
                self.shut(id);
                self.settle();
            }
            Act::ShutAll => {
                for t in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
                    self.shut(t);
                }
            }
            Act::Reopen => {
                if let Some((u, _)) = self.closed.pop() {
                    self.open_tab(&u);
                    self.front().from = 0;
                }
            }
            Act::New => {
                self.fresh();
                self.pick(self.tabs.len() - 1);
            }
            Act::Private => self.act(json!({"a": "private", "url": ""})),
            Act::Back => {
                self.closer();
                self.back();
            }
            Act::Fwd => self.act(json!({"a": "fwd", "id": id})),
            Act::Reload => {
                let stop = self.tab().load < 100;
                self.act(json!({"a": if stop { "stop" } else { "reload" }, "id": id}));
                if stop {
                    self.front().load = 100;
                }
            }
            Act::Star if self.private => {}
            Act::Star => {
                let (u, t) = (self.tab().url.clone(), self.tab().title.clone());
                if self.starred() {
                    self.marks.retain(|m| guess::bare(&m.url) != guess::bare(&u));
                    self.say("Bookmark removed", None);
                } else if web(&u) {
                    self.marks.push(Bookmark { title: if t.is_empty() { host(&u) } else { t }, url: u.clone(), folder: String::new() });
                    self.say("Bookmark saved", Some(("Edit", Act::EditMark(u))));
                }
                self.write("bookmarks.json", &self.marks);
            }
            Act::Share | Act::Copy => {
                let u = match sheet {
                    Sheet::Link(l, i) => if l.is_empty() { i } else { l },
                    Sheet::Mark(u) => u,
                    Sheet::Down(d) => self.downs.iter().find(|x| x.id == d).map(|x| x.url.clone()).unwrap_or_default(),
                    _ => self.tab().url.clone(),
                };
                self.act(json!({"a": if a == Act::Share { "share" } else { "copy" }, "url": u}));
                if a == Act::Copy {
                    self.say("Copied", None);
                }
            }
            Act::Yes => match sheet {
                Sheet::Ask(u) => self.act(json!({"a": "outside", "url": u})),
                Sheet::Sure(s) => self.sure(s),
                _ => {}
            },
            Act::LinkTab => {
                if let Sheet::Link(u, _) = sheet {
                    self.open_tab(&u);
                }
            }
            Act::LinkPrivate => {
                if let Sheet::Link(u, _) | Sheet::Mark(u) = sheet {
                    self.act(json!({"a": "private", "url": u}));
                }
            }
            Act::OpenImage => {
                if let Sheet::Link(_, u) = sheet {
                    self.open_tab(&u);
                }
            }
            Act::SaveImage => {
                if let Sheet::Link(_, u) = sheet {
                    // Android knows better what to call it, and asks for it as a download
                    self.act(json!({"a": "offer", "url": u, "page": self.tab().url}));
                }
            }
            Act::Go(o) => {
                self.find = None;
                self.over = o;
                self.query.clear();
                (self.scroll, self.speed) = (0.0, 0.0);
                self.relist();
            }
            Act::Open(u) => self.open(&u),
            Act::OpenTab(u) => self.open_tab(&u),
            Act::MarkMenu(u) => self.sheet = Sheet::Mark(u),
            Act::EditMark(u) => {
                if let Some(m) = self.marks.iter().find(|m| m.url == u).cloned() {
                    self.act(json!({"a": "form", "id": format!("mark:{u}"), "title": "Change this bookmark", "l": [["Name", m.title], ["Address", m.url], ["Folder", m.folder]]}));
                }
            }
            Act::DropMark(u) => {
                self.marks.retain(|m| m.url != u);
                self.write("bookmarks.json", &self.marks);
                self.relist();
            }
            Act::DropVisit(i) => {
                if i < self.history.len() {
                    self.history.remove(i);
                    self.dirty = true;
                    self.save();
                    self.relist();
                }
            }
            Act::DownCancel(d) => {
                self.tap(Act::DownDrop(d, true));
                self.say("Download cancelled", None);
            }
            Act::KeyMenu(s, u) => self.sheet = Sheet::Key(s, u),
            a @ (Act::NewsGo | Act::NewsLater | Act::NewsRead | Act::NewsLook) => self.news_tap(a),
            a @ (Act::Translate | Act::TranslateNo) => self.tr_tap(a),
            a @ (Act::KeyFill(_) | Act::KeyOffer | Act::KeySave | Act::KeyNever | Act::KeyNo | Act::KeyShow(..) | Act::KeyCopy(..) | Act::KeyUser(..) | Act::KeyDrop(..) | Act::KeyAsk(_) | Act::KeyImport(_) | Act::KeyTrash) => self.key_tap(a),
            Act::DownMenu(d) => self.sheet = Sheet::Down(d),
            Act::DownGo(d) => self.down_go(d),
            Act::DownStop(d) => {
                if let Some(x) = self.downs.iter_mut().find(|x| x.id == d) {
                    (x.how, x.speed) = (How::Waits, 0);
                }
                self.act(json!({"a": "hold", "id": d}));
                self.write("downloads.json", &self.downs);
            }
            Act::DownOpen(d) => {
                if let Some(x) = self.downs.iter().find(|x| x.id == d) {
                    self.out.push(json!({"a": "openfile", "file": x.file, "type": x.kind, "name": x.name}));
                }
            }
            Act::DownDrop(d, file) => {
                if let Some(i) = self.downs.iter().position(|x| x.id == d) {
                    let x = self.downs.remove(i);
                    if x.how == How::Runs {
                        self.act(json!({"a": "hold", "id": d}));
                    }
                    if file || x.how != How::Done {
                        self.act(json!({"a": "trash", "id": d, "file": x.file}));
                    }
                    self.write("downloads.json", &self.downs);
                    self.relist();
                }
            }
            Act::Save => {
                if let Sheet::Save(mut d) = sheet {
                    d.id = self.downs.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                    d.time = now();
                    let id = d.id;
                    self.downs.push(d);
                    self.down_go(id);
                    self.say("Download started", Some(("Show", Act::Go(Over::Downs))));
                }
            }
            Act::Find => {
                self.over = Over::None;
                self.find = Some(Default::default());
                self.act(json!({"a": "type"}));
            }
            Act::FindNext(on) => self.act(json!({"a": "findnext", "id": id, "on": on})),
            Act::Desktop => {
                let t = self.front();
                t.desktop = !t.desktop;
                let on = t.desktop;
                self.act(json!({"a": "desktop", "id": id, "on": on}));
            }
            Act::Shield => {
                let h = host_of(&self.tab().url);
                if self.set.off.contains(&h) {
                    self.set.off.retain(|x| *x != h);
                } else {
                    self.set.off.push(h);
                }
                self.set_now();
                self.act(json!({"a": "reload", "id": id}));
            }
            Act::Set(s) => self.tap_set(s),
            Act::Choose(s, i) => self.choose(s, i),
            Act::ShowPopup(u, h) => self.sheet = Sheet::Popup(u, h),
            Act::PopupOpen => {
                if let Sheet::Popup(u, _) = sheet {
                    self.open_tab(&u);
                }
            }
            Act::PopupAlways => {
                if let Sheet::Popup(u, h) = sheet {
                    let s = popups::site(&h).to_string();
                    if !self.set.allowed.contains(&s) {
                        self.set.allowed.push(s);
                    }
                    self.set_now();
                    self.open_tab(&u);
                }
            }
        }
        // a message is over once something else is done
        if self.note.as_ref().is_some_and(|n| n.n + 1 < self.clock) {
            self.note = None;
        }
    }

    // ---------------------------------------------------------------- forms, settings

    fn ask(&mut self, id: &str, title: &str, name: &str, url: &str) {
        self.act(json!({"a": "form", "id": id, "title": title, "l": [["Name", name], ["Address", url]]}));
    }
    /// What was filled in.
    fn form(&mut self, id: &str, v: &Value) {
        let f = |i: usize| v[i].as_str().unwrap_or("").trim().chars().take(2000).collect::<String>();
        if id == "trkey" {
            return self.tr_key(&f(0), &f(1));
        }
        let url = normalize(&f(1), "x:");
        if !web(&url) {
            return self.say("That is not an address of a website", None);
        }
        let name = |old: String| if old.is_empty() { host(&url) } else { old };
        if let Some(i) = id.strip_prefix("site:") {
            let s = Site { name: name(f(0)), url: url.clone() };
            match i.parse::<usize>() {
                Ok(i) if i < self.sites.len() => self.sites[i] = s,
                _ if self.sites.len() < MOST_SITES => self.sites.push(s),
                _ => {}
            }
            self.write("home.json", &self.sites);
            self.want_logos();
        } else if let Some(u) = id.strip_prefix("mark:") {
            let folder = f(2).split('/').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" / ");
            if let Some(m) = self.marks.iter_mut().find(|m| m.url == u) {
                *m = Bookmark { title: name(f(0)), url: url.clone(), folder };
            }
            self.write("bookmarks.json", &self.marks);
            self.relist();
        }
    }
    fn want_logos(&mut self) {
        if self.private {
            return;
        }
        for s in &self.sites {
            let h = host(&s.url);
            if !self.logos.contains(&h) {
                self.out.push(json!({"a": "logo", "host": h, "url": s.url}));
            }
        }
    }
    fn tap_set(&mut self, s: Set) {
        let x = &mut self.set;
        match s {
            Set::Suggest => x.suggest = !x.suggest,
            Set::Ads => x.ads = !x.ads,
            Set::Trackers => x.trackers = !x.trackers,
            Set::Popups => x.popups = !x.popups,
            Set::Keys => x.keys = !x.keys,
            Set::KeysOpen => return self.tap(Act::Go(Over::Keys)),
            Set::KeysImport => return self.key_set(s),
            Set::Desktop => x.desktop = !x.desktop,
            Set::Soft => x.soft = !x.soft,
            Set::WallOff => {
                x.wall = 0;
                self.act(json!({"a": "nowall"}));
            }
            Set::Wall => return self.act(json!({"a": "pickwall"})),
            Set::Default => return self.act(json!({"a": "default"})),
            Set::Updates => x.updates = !x.updates,
            Set::NewsLook => return self.news_tap(Act::NewsLook),
            Set::Tongue | Set::TongueHow | Set::TongueKey => return self.tr_set_tap(s),
            Set::About => return self.open_tab("https://github.com/Muhammqd/interust"),
            Set::Forget => {
                (x.off, x.allowed) = (Vec::new(), Vec::new());
            }
            Set::ClearHistory | Set::ClearAll | Set::KeysClear => return self.sheet = Sheet::Sure(s),
            Set::Engine | Set::Theme | Set::Accent | Set::Zoom | Set::Limit => return self.sheet = Sheet::Pick(s),
        }
        self.set_now();
        self.relist();
    }
    /// The names to choose from, and which one it is now.
    pub fn choices(&self, s: Set) -> (Vec<String>, usize) {
        let x = &self.set;
        match s {
            Set::Engine => (ENGINES.iter().map(|e| e.0.into()).collect(), x.engine),
            Set::Theme => (["Like the phone", "Dark", "Light"].map(String::from).to_vec(), x.theme as usize),
            Set::Accent => (ACCENTS.iter().map(|a| a.0.into()).collect(), x.accent),
            Set::Zoom => (ZOOMS.iter().map(|z| format!("{z}%")).collect(), ZOOMS.iter().position(|z| *z == x.zoom).unwrap_or(2)),
            Set::Limit => (LIMITS.iter().map(|k| speed(*k)).collect(), LIMITS.iter().position(|k| *k == x.limit).unwrap_or(0)),
            Set::Tongue => (LANGS.iter().map(|l| l.1.into()).collect(), LANGS.iter().position(|l| l.0 == self.tongue()).unwrap_or(0)),
            Set::TongueHow => (["Only when I tap Translate", "Offer it", "Always"].map(String::from).to_vec(), x.translate.min(2) as usize),
            _ => (Vec::new(), 0),
        }
    }
    fn choose(&mut self, s: Set, i: usize) {
        if i >= self.choices(s).0.len() {
            return;
        }
        let x = &mut self.set;
        match s {
            Set::Engine => x.engine = i,
            Set::Theme => x.theme = i as u8,
            Set::Accent => x.accent = i,
            Set::Zoom => x.zoom = ZOOMS[i],
            Set::Limit => x.limit = LIMITS[i],
            Set::Tongue => x.tongue = LANGS[i].0.into(),
            Set::TongueHow => x.translate = i as u8,
            _ => {}
        }
        self.set_now();
        self.relist();
    }
    fn sure(&mut self, s: Set) {
        if s == Set::KeysClear {
            return self.key_set(s);
        }
        self.history.clear();
        self.closed.clear();
        self.dirty = true;
        self.save();
        // the logos would tell where the user was
        let keep: HashSet<String> = self.sites.iter().map(|s| host(&s.url)).chain(self.marks.iter().map(|m| host(&m.url))).collect();
        self.logos.retain(|l| keep.contains(l));
        self.act(json!({"a": "logos", "keep": self.logos}));
        if s == Set::ClearAll {
            self.act(json!({"a": "wipe"}));
        }
        self.relist();
        self.say("Deleted", None);
    }

    // ---------------------------------------------------------------- downloads

    fn down_go(&mut self, id: u64) {
        let Some(d) = self.downs.iter_mut().find(|d| d.id == id) else { return };
        (d.how, d.why, d.speed) = (How::Runs, String::new(), 0);
        self.out.push(json!({"a": "fetch", "id": d.id, "url": d.url, "name": d.name, "type": d.kind, "page": d.page, "file": d.file, "from": d.got, "size": d.size}));
        self.write("downloads.json", &self.downs);
        self.relist();
    }
    fn down_word(&mut self, v: &Value) {
        let id = v["id"].as_u64().unwrap_or(0);
        let Some(d) = self.downs.iter_mut().find(|d| d.id == id) else { return };
        let n = |k: &str| v[k].as_u64();
        (d.got, d.size, d.speed) = (n("got").unwrap_or(d.got), n("size").unwrap_or(d.size), n("speed").unwrap_or(0));
        if let Some(f) = v["file"].as_str() {
            d.file = f.into();
        }
        if let Some(x) = v["name"].as_str() {
            d.name = file_name(x);
        }
        match v["c"].as_str() {
            Some("saved") => {
                (d.how, d.size) = (How::Done, d.got);
                let text = format!("{} is downloaded", d.name);
                self.say(text, Some(("Open", Act::DownOpen(id))));
            }
            // a paused one says that, too
            Some("lost") if d.how == How::Runs => {
                (d.how, d.why) = (How::Failed, v["why"].as_str().unwrap_or("").into());
                let text = format!("{} stopped: {}", d.name, d.why);
                self.say(text, Some(("Show", Act::Go(Over::Downs))));
            }
            _ => return,
        }
        self.write("downloads.json", &self.downs);
    }

    // ---------------------------------------------------------------- lists

    /// Works out the lines of the open list.
    pub fn relist(&mut self) {
        let q = self.query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let fits = |a: &str, b: &str| {
            let (a, b) = (a.to_lowercase(), b.to_lowercase());
            words.iter().all(|w| a.contains(w) || b.contains(w))
        };
        let mut l = Vec::new();
        match self.over {
            Over::Marks => {
                let mut folders: Vec<&str> = self.marks.iter().map(|m| m.folder.as_str()).collect();
                folders.sort();
                folders.dedup();
                for f in folders {
                    let own: Vec<_> = self.marks.iter().enumerate().filter(|(_, m)| m.folder == f && (words.is_empty() || fits(&m.title, &m.url) || fits(f, ""))).map(|(i, _)| Line::Mark(i)).collect();
                    if !own.is_empty() && !f.is_empty() {
                        l.push(Line::Head(f.into()));
                    }
                    l.extend(own);
                }
                if l.is_empty() {
                    l.push(Line::Empty(if words.is_empty() { "No bookmarks yet. Open a page and tap the star in the menu." } else { "Nothing found" }));
                }
            }
            Over::History => {
                let mut day = i64::MIN;
                let today = self.day(now());
                for (i, h) in self.history.iter().enumerate().rev() {
                    if !words.is_empty() && !fits(&h.title, &h.url) {
                        continue;
                    }
                    let d = self.day(h.time);
                    if d != day {
                        day = d;
                        l.push(Line::Head(day_name(d, today)));
                    }
                    l.push(Line::Visit(i));
                }
                if l.is_empty() {
                    l.push(Line::Empty(if words.is_empty() { "Pages you open will be listed here." } else { "Nothing found" }));
                }
            }
            Over::Downs => {
                l.extend(self.downs.iter().rev().filter(|d| words.is_empty() || fits(&d.name, &d.page)).map(|d| Line::Down(d.id)));
                if l.is_empty() {
                    l.push(Line::Empty(if words.is_empty() { "Files you download will be listed here." } else { "Nothing found" }));
                }
            }
            Over::Keys => {
                if words.is_empty() {
                    l.extend([Line::Set(Set::Keys), Line::Set(Set::KeysImport)]);
                }
                self.keys.vault.again();
                let own: Vec<_> = self.keys.vault.all().iter().enumerate().filter(|(_, k)| words.is_empty() || fits(&k.0, &k.1)).map(|(i, _)| Line::Key(i)).collect();
                if own.is_empty() {
                    l.push(Line::Empty(if self.keys.vault.is_locked() { "Your phone does not open the saved passwords. Try again later." } else if words.is_empty() { "No passwords yet. Interust asks after you sign in on a website." } else { "Nothing found" }));
                } else {
                    l.push(Line::Head(if own.len() == 1 { "1 password".into() } else { format!("{} passwords", own.len()) }));
                    l.extend(own);
                }
                if words.is_empty() {
                    if !self.keys.vault.never().is_empty() {
                        l.push(Line::Head("Never asked on".into()));
                        l.extend(self.keys.vault.never().iter().map(|n| Line::Never(n.clone())));
                    }
                    if !self.keys.vault.all().is_empty() {
                        l.push(Line::Set(Set::KeysClear));
                    }
                }
            }
            Over::Settings => {
                let can = self.news_possible();
                let mut put = |h: &str, s: &[Set]| {
                    l.push(Line::Head(h.into()));
                    l.extend(s.iter().map(|s| Line::Set(*s)));
                };
                put("General", &[Set::Engine, Set::Suggest, Set::KeysOpen, Set::Default]);
                put("Look", if self.set.wall > 0 { &[Set::Theme, Set::Accent, Set::Wall, Set::Soft, Set::WallOff] } else { &[Set::Theme, Set::Accent, Set::Wall] });
                put("Ads and privacy", if self.set.off.is_empty() && self.set.allowed.is_empty() { &[Set::Ads, Set::Trackers, Set::Popups, Set::ClearHistory, Set::ClearAll] } else { &[Set::Ads, Set::Trackers, Set::Popups, Set::Forget, Set::ClearHistory, Set::ClearAll] });
                put("Websites", &[Set::Zoom, Set::Desktop]);
                put("Translation", &[Set::Tongue, Set::TongueHow, Set::TongueKey]);
                put("Downloads", &[Set::Limit]);
                put("Interust", if can { &[Set::Updates, Set::NewsLook, Set::About] } else { &[Set::About] });
            }
            _ => {}
        }
        let mut y = 0.0;
        self.lines = l
            .into_iter()
            .map(|x| {
                let h = match x {
                    Line::Head(_) => 42.0,
                    Line::Set(_) => 72.0,
                    Line::Never(_) => 52.0,
                    Line::Down(_) => 74.0,
                    Line::Empty(_) => 120.0,
                    _ => ROW,
                };
                y += h;
                (y - h, h, x)
            })
            .collect();
        self.settle();
    }
    fn day(&self, t: u64) -> i64 {
        (t as i64 + self.zone * 60).div_euclid(86_400)
    }
    pub fn clock_of(&self, t: u64) -> String {
        let m = (t as i64 / 60 + self.zone).rem_euclid(1440);
        format!("{}:{:02}", m / 60, m % 60)
    }
    pub fn draw(&self) -> Vec<u8> {
        self.view().0.done()
    }
    pub fn view(&self) -> (Pen, Vec<(R, Act)>) {
        crate::look::view(self)
    }
    fn card(&self, i: usize) -> Option<R> {
        crate::look::card(self, i)
    }
    fn field(&self) -> Option<(R, &'static str, &str)> {
        crate::look::field(self)
    }
}

pub fn day_name(d: i64, today: i64) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let ((y, m, n), (y0, ..)) = (date_of(d), date_of(today));
    match today - d {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if y == y0 => format!("{n} {}", MONTHS[m as usize - 1]),
        _ => format!("{n} {} {y}", MONTHS[m as usize - 1]),
    }
}

#[cfg(test)]
mod tests;
