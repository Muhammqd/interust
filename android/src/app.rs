//! The browser itself: tabs, lists, settings, downloads, and what a tap does. look.rs paints it.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::groups::{Drag, Group};
use crate::keys::Keys;
use crate::motion::{beyond, Motion};
use crate::news::News;
use crate::passwords::Vault;
use crate::pen::{Pen, Rgb, Theme, ACCENTS, PRESETS, R};
use crate::popups::{self, Say};
use crate::shared::*;
use crate::tint::Slide;
use crate::tongue::Tongue;
use crate::translate::LANGS;
use crate::values::{speed, LIMITS};
use crate::{guess, siteicon};

/// So many tabs keep their page in memory; the others are asleep and open again when they are looked at.
const AWAKE: usize = 3;
/// so long (seconds) a page may go on behind another one that is read
const ASIDE: u64 = 900;
pub const BAR: f32 = 56.0;
/// The row of buttons, or the only bar, at the lower edge.
pub const LOW: f32 = 50.0;
/// The address bar when it lies above that row.
pub const LOW_BAR: f32 = 48.0;
/// The round pieces of the layout "Compact".
pub const FLOAT: f32 = 60.0;
pub const LAYOUTS: [&str; 4] = ["Classic", "Compact", "Bottom", "Top"];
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
    /// when it was in front for the last time
    left: u64,
    /// opened by this tab: "back" closes it and returns there
    pub from: u64,
    /// opened by another app: "back" returns to that app
    visitor: bool,
    /// when its page last broke down
    broke: u64,
    pub desktop: bool,
    /// the page before Google translated it
    pub tr_from: String,
    /// the group it belongs to; 0: none
    pub group: u64,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    tabs: Vec<(String, String)>,
    active: usize,
    groups: Vec<Group>,
    /// the groups of the tabs above, and before which of them the home page lies
    of: Vec<u64>,
    home: Vec<bool>,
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
    /// where the bars are, see LAYOUTS
    pub layout: u8,
    /// load large files in several parts at once
    pub parts: bool,
    /// 60 pictures a second are enough
    pub spare: bool,
    /// cookies: 0 all, 1 only of the website itself, 2 none
    pub cookies: u8,
    /// scripts that may not run: 0 none, 1 those of other websites, 2 all
    pub scripts: u8,
    /// websites may not recognize the phone
    pub print: bool,
    /// forget the cookies when Interust is closed
    pub forget: bool,
    /// Google Safe Browsing
    pub safe: bool,
    /// the user's own colours: ground, text, main colour (`theme` 3)
    pub own: [Rgb; 3],
    /// where downloads go (empty: the Downloads folder), and what it is called
    pub dir: String,
    pub dir_name: String,
    /// the hours for "Download later", from and to
    pub night: (u8, u8),
}
impl Default for Settings {
    fn default() -> Settings {
        Settings { engine: 0, suggest: true, theme: 0, accent: 0, ads: true, trackers: true, popups: true, keys: true, off: Vec::new(), allowed: Vec::new(), zoom: 100, desktop: false, limit: 0, wall: 0, soft: true, updates: true, translate: 1, tongue: String::new(), tongue_key: false, layout: 0, parts: true, spare: false, cookies: 1, scripts: 0, print: true, forget: false, safe: true, own: [PRESETS[1].1, PRESETS[1].2, PRESETS[1].3], dir: String::new(), dir_name: String::new(), night: (1, 7) }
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
    /// for the hours the user has chosen
    Later,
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
    /// what is missing, from where to where, if it is not just all after `got`
    pub todo: Vec<(u64, u64)>,
    pub how: How,
    pub why: String,
    pub time: u64,
    /// only in those hours
    pub later: bool,
    /// the tab whose page has made this file itself; 0: it comes from a server
    #[serde(skip)]
    pub tab: u64,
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
    /// a tab; the group it goes into; a group; its colour
    Tab(u64),
    Into(u64),
    Group(u64),
    Tint(u64),
    Memory,
    /// one of the own colours
    Tint3(usize),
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
    Cookies,
    Scripts,
    Print,
    Clean,
    Safe,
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
    Folder,
    NightFrom,
    NightTo,
    Ready,
    OwnGround,
    OwnText,
    OwnMain,
    Parts,
    Spare,
    Layout,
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
    /// four small phones to choose from
    Layout,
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
    UsualYes,
    UsualNo,
    NewsStop,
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
    TabInto(u64),
    /// this tab goes into this group (0: into none)
    GroupPut(u64, u64),
    GroupNew(u64),
    GroupFold(u64),
    GroupMenu(u64),
    GroupTab(u64),
    GroupName(u64),
    GroupTint(u64),
    GroupPaint(u64, usize),
    GroupApart(u64),
    GroupClose(u64),
    LinkSave,
    Memory,
    Lean,
    SaveLater,
    DownLater(u64),
    Tint(usize),
    TintCode(usize),
    /// one of the slides of a colour
    Slide(usize),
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
    /// it moves the sheet
    pulls: bool,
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
    /// the keyboard is there
    kb: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub groups: Vec<Group>,
    /// the cookies of last time are being deleted; until then nothing opens
    wash: bool,
    seed: u32,
    next: u64,
    clock: u64,
    pub history: Vec<HistoryItem>,
    pub marks: Vec<Bookmark>,
    pub sites: Vec<Site>,
    pub set: Settings,
    pub downs: Vec<Down>,
    pub keys: Keys,
    pub news: News,
    pub usual: crate::usual::Usual,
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
    /// a tab that hangs on the finger
    pub drag: Option<Drag>,
    slide: Option<Slide>,
    /// the colour that is being chosen, as its slides say it
    pub tint: [f32; 3],
    pub motion: Motion,
    /// memory of Interust, free memory of the phone, in MB; requests stopped on this page
    pub mem: (u64, u64, u64),
    /// what the first of these consists of
    pub mem_of: Vec<(String, u64)>,
    /// seconds that the processor worked for Interust, and since when it is open
    pub cpu: (u64, u64),
    /// Interust is not in front; the web engine was started; which quiet moment it is, and what was the case before
    away: bool,
    woken: bool,
    quiet: (u64, bool, bool, bool),
    /// a list or a page was open: the window draws with the graphics chip
    chip: bool,
    /// it is said when pages behind others may go
    asides: bool,
    /// kinds of video without a part of the phone that plays them
    pub slow: Vec<String>,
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
            dir, private, w: 0.0, h: 0.0, kb: false, tabs: Vec::new(), active: 0, groups: Vec::new(), wash: false, seed: now() as u32 ^ std::process::id().rotate_left(16), next: 1, clock: 0, history: Vec::new(), marks: Vec::new(), sites: Vec::new(), set: Settings::default(), downs: Vec::new(), keys: Keys::default(), news: News::default(), usual: Default::default(), tr: Tongue::default(), lang: String::new(), closed: Vec::new(), hidden: Vec::new(), logos: HashSet::new(),
            over: Over::None, sheet: Sheet::None, typed: String::new(), rows: Vec::new(), query: String::new(), lines: Vec::new(), find: None, note: None, scroll: 0.0, speed: 0.0, frame: 0.0, most: Cell::new(0.0), touch: None, drag: None, slide: None, tint: [0.0; 3], motion: Motion::default(),
            mem: (0, 0, 0), mem_of: Vec::new(), cpu: (0, 0), away: false, woken: false, quiet: (0, false, false, true), chip: false, asides: false, slow: Vec::new(), dark: true, zone: 0, version: String::new(), changed: true, dirty: false, out: Vec::new(),
        };
        a.keys.vault = Vault::new(&a.dir);
        a.history = a.read("history.json");
        a.marks = a.read("bookmarks.json");
        a.set = a.read("settings.json");
        a.slow = a.read("slow.json");
        a.sites = a.read::<Sites>("home.json").0;
        a.sites.retain(|s| web(&s.url));
        if !private {
            a.downs = a.read("downloads.json");
            // Android has ended the program meanwhile
            a.downs.iter_mut().filter(|d| d.how == How::Runs).for_each(|d| d.how = if d.later { How::Later } else { How::Waits });
            let k: Kept = a.read("tabs.json");
            for (i, (url, title)) in k.tabs.into_iter().take(200).enumerate() {
                let there = web(&url);
                let t = a.fresh();
                t.home = !there || k.home.get(i) == Some(&true);
                if there {
                    (t.url, t.title) = (url, title);
                }
                t.group = k.of.get(i).copied().unwrap_or(0);
            }
            a.active = k.active.min(a.tabs.len().max(1) - 1);
            a.groups = k.groups;
        }
        if a.tabs.is_empty() {
            a.fresh();
        }
        a.arrange();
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
        let tabs = self.tabs.iter().map(|t| (t.url.clone(), t.title.clone())).collect();
        let of = self.tabs.iter().map(|t| t.group).collect();
        self.write("tabs.json", &Kept { tabs, active: self.active, groups: self.groups.clone(), of, home: self.tabs.iter().map(|t| t.home).collect() });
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
        if self.set.theme == 3 && !self.private {
            let [bg, text, acc] = self.set.own;
            return Theme::own(bg, text, acc);
        }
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
    /// There is no window, only work to do.
    pub fn asleep(&mut self, v: &Value) {
        self.zone = v["zone"].as_i64().unwrap_or(self.zone);
        if self.w == 0.0 {
            self.away = true;
        }
    }
    /// Android has closed the window and all pages with it.
    pub fn windows_gone(&mut self) {
        for t in &mut self.tabs {
            (t.awake, t.back, t.fwd, t.load) = (false, false, false, 100);
        }
        self.hidden.clear();
        (self.drag, self.slide) = (None, None);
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
        let was = self.scene();
        let mut more = json!({});
        match s("c") {
            "start" => {
                self.zone = v["zone"].as_i64().unwrap_or(0);
                self.motion.still = v["still"] == true;
                self.dark = v["dark"] != false;
                self.version = s("version").into();
                self.lang = s("lang").into();
                self.changed = true;
                // it was closed, and not just put aside by Android
                self.wash = v["fresh"] == true && self.set.forget && !self.private;
                if self.wash {
                    self.act(json!({"a": "wipe", "say": true}));
                }
                self.news_start();
                self.usual_start();
                self.night_go();
                self.logos = v["logos"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                self.want_logos();
            }
            "dark" => {
                self.dark = v["on"] == true;
                self.changed = true;
            }
            "size" => {
                (self.w, self.h, self.kb) = (f("w"), f("h"), v["kb"] == true);
                self.settle();
            }
            "touch" => {
                more["take"] = json!(self.touched(s("k"), f("x"), f("y"), v["t"].as_f64().unwrap_or(0.0)));
                more["hold"] = json!(self.touch.as_ref().is_some_and(|t| !t.off));
            }
            "hold" => self.held(),
            "frame" => self.glide(v["t"].as_f64().unwrap_or(0.0)),
            "later" if n("n") == 0 => self.news_later(),
            "aside" => self.sleep_aside(),
            // what the phone can only play by computing it: see guard.rs
            "slow" => {
                let l: Vec<String> = Vec::deserialize(&v["l"]).unwrap_or_default();
                if l != self.slow {
                    self.slow = l;
                    self.write("slow.json", &self.slow);
                    self.changed = true;
                }
            }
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
            "back" => {
                self.drag = None;
                self.back()
            }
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
                    self.news_time();
                }
                self.save();
            }
            "pw" => self.on_key(n("id"), s("url"), s("from"), s("m")),
            "tr" => self.on_tr(n("id"), s("url"), s("from"), s("m")),
            "trans" => self.tr_word(v),
            "news" => self.news_word(v),
            "usual" => self.usual_word(v["own"] == true, s("who")),
            "shared" => self.shared(s("t")),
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
                let (t0, away) = (now(), self.away);
                if let Some(t) = self.find_tab(&v["id"]) {
                    (t.awake, t.back, t.fwd, t.load) = (false, false, false, 100);
                    if away {
                        // Android took it away while nobody saw it
                    } else if t0 < t.broke + 20 {
                        t.home = true; // again and again: stay out of it
                    } else {
                        t.broke = t0;
                    }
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
            "night" => self.night_go(),
            "nightstop" => self.night_stop(),
            "dir" => self.folder(v),
            "washed" => self.wash = false,
            "say" => self.say(s("t"), None),
            // where a pasted link leads: to a page, or nowhere
            "nofile" => self.say(if v["page"] == true { "This link leads to a page, not to a file" } else { "Nothing could be found there" }, Some(("Open", Act::OpenTab(s("url").into())))),
            // ---- from the phone
            "visit" if web(s("url")) => self.visit(s("url"), v["app"] == true),
            "search" => self.search(s("t")),
            "newtab" => self.tap(Act::New),
            "mem" => {
                self.mem = (n("own"), n("free"), n("stopped"));
                self.cpu = (n("cpu"), n("since"));
                self.mem_of = Vec::deserialize(&v["of"]).unwrap_or_default();
            }
            // nobody has done anything for a while
            "idle" if n("n") == self.quiet.0 => self.rest(),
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
            "offer" if web(s("url")) || n("tab") > 0 => {
                let d = Down { url: s("url").into(), name: file_name(s("name")), kind: s("type").into(), page: s("page").into(), size: v["size"].as_u64().unwrap_or(0), tab: n("tab"), ..Default::default() };
                if self.over != Over::Downs {
                    self.over = Over::None;
                }
                // the tab was opened for the file alone: no page will come there
                let t = self.front();
                if !t.home && !t.back && t.title.is_empty() && t.url == d.url {
                    (t.home, t.awake, t.url) = (true, false, String::new());
                    let id = t.id;
                    self.act(json!({"a": "close", "id": id}));
                }
                self.sheet = Sheet::Save(d);
            }
            "got" | "saved" | "lost" => self.down_word(v),
            "pause" => {
                self.away = true;
                self.key_away(true);
                self.dirty = true;
                self.save();
                self.write("downloads.json", &self.downs);
            }
            "resume" => {
                self.away = false;
                self.motion.still = v["still"] == true;
                self.key_away(false);
                self.news_back();
                self.night_go();
            }
            // Android needs memory
            "trim" => self.sleep(1),
            _ => {}
        }
        self.key_tidy();
        self.news_tidy();
        self.arrange();
        self.wake();
        self.calms();
        self.stage(was);
        let t = self.tab();
        let page = !t.home && self.over == Over::None;
        more["web"] = json!(if page { t.id } else { self.page_under() });
        let (top, low) = self.edges();
        (more["top"], more["low"]) = (json!(top), json!(low));
        more["rim"] = json!(self.rims().map(android));
        if let Some((r, hint, text)) = self.field().filter(|_| self.sheet == Sheet::None) {
            more["edit"] = json!({"r": [r.x, r.y, r.w, r.h], "hint": hint, "text": text});
        }
        more["frame"] = json!(self.moves() || self.drag_rolls() != 0.0 || (self.speed != 0.0 && self.touch.is_none()) || self.rolled_out() || (self.news.drop < 1.0 && self.news_shown()) || (self.usual.drop < 1.0 && self.usual_shown()));
        if std::mem::take(&mut self.changed) {
            more["set"] = self.for_android();
        }
        more["acts"] = json!(std::mem::take(&mut self.out));
        more
    }
    fn for_android(&self) -> Value {
        let (s, t) = (&self.set, self.theme());
        let c = android;
        json!({"light": t.light, "bg": c(t.bg), "panel": c(t.panel), "text": c(t.text), "muted": c(t.muted), "acc": c(t.acc), "zoom": s.zoom, "limit": s.limit, "spare": s.spare, "wall": s.wall,
            "parts": s.parts, "cookies": s.cookies, "safe": s.safe, "early": crate::guard::script(s.print, s.scripts, &s.off, self.seed, &self.slow),
            "js": if s.ads { PHONE_JS } else { "" }, "off": s.off, "pw": if s.keys { crate::keys::script() } else { String::new() } + "\n" + &self.tr_script()})
    }
    fn seen(&mut self, url: &str, title: &str, new: bool) {
        // the name of a page often comes after the page
        if !self.private && (new || self.history.last().is_some_and(|h| h.url == url)) {
            self.dirty |= remember(&mut self.history, url, title);
        }
    }
    /// A link from outside. `app`: another app sent it, and "back" leads there.
    pub fn visit(&mut self, u: &str, app: bool) {
        self.closer();
        // an empty tab in front will do
        if !(self.tab().home && self.tab().url.is_empty()) {
            self.fresh();
            self.pick(self.tabs.len() - 1);
        }
        popups::wanted(self.tab().id, u);
        let t = self.front();
        (t.home, t.url, t.visitor) = (false, u.into(), app);
    }
    pub fn search(&mut self, t: &str) {
        self.closer();
        self.fresh();
        self.pick(self.tabs.len() - 1);
        self.go(t);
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
        let time = now();
        let t = &mut self.tabs[self.active];
        (t.seen, t.left) = (c, time);
        if !t.home && !t.awake {
            if web(&t.url) && (self.wash || self.away) {
                // in a moment, or when somebody looks at it
            } else if web(&t.url) {
                (t.awake, t.load) = (true, 0);
                let v = json!({"a": "open", "id": t.id, "url": t.url, "desktop": t.desktop});
                self.out.push(v);
            } else {
                t.home = true;
            }
        }
        self.sleep(AWAKE);
        let others = self.tabs.iter().enumerate().any(|(i, t)| t.awake && i != self.active);
        if others && !self.asides {
            self.asides = true;
            self.act(json!({"a": "aside", "ms": ASIDE * 1000}));
        }
    }
    /// Pages that lie behind another one go on working as if somebody read them. After a while they go to sleep.
    fn sleep_aside(&mut self) {
        self.asides = false; // (`wake` asks again if there are still some)
        let (front, old) = (self.tab().id, now().saturating_sub(ASIDE - 5));
        let l: Vec<_> = self.tabs.iter_mut().filter(|t| t.awake && t.id != front && t.left <= old).map(|t| {
            (t.awake, t.load) = (false, 100);
            t.id
        }).collect();
        for id in l {
            self.act(json!({"a": "sleep", "id": id}));
        }
    }
    /// Nothing is read any more, because the home page or another app is in front: soon the pages can go.
    fn calms(&mut self) {
        // lists roll, and on a website all moves with the graphics chip: then it has to be there before
        let list = !matches!(self.over, Over::None | Over::Typing);
        let awake = self.tabs.iter().any(|t| t.awake);
        if list && !awake && !self.chip {
            self.act(json!({"a": "chip"}));
        }
        self.chip |= list || awake;
        self.woken |= self.chip;
        let now = (self.away, self.tab().home, self.over == Over::None);
        if now == (self.quiet.1, self.quiet.2, self.quiet.3) {
            return;
        }
        self.quiet = (self.quiet.0 + 1, now.0, now.1, now.2);
        if self.woken && (now.0 || now.1) {
            // (somebody who only looks something up in another app finds all as it was)
            self.act(json!({"a": "idle", "n": self.quiet.0, "ms": if now.1 { 60_000 } else { 300_000 }}));
        }
    }
    /// The pages that nobody sees go to sleep. What the web engine holds beside them Android gives back only when
    /// the program ends, so it does that, as soon as nobody sees that either.
    fn rest(&mut self) {
        let (front, home) = (self.tab().id, self.tab().home);
        let l: Vec<_> = self.tabs.iter_mut().filter(|t| t.awake && (home || t.id != front)).map(|t| {
            (t.awake, t.load) = (false, 100);
            t.id
        }).collect();
        for id in l {
            self.act(json!({"a": "sleep", "id": id}));
        }
        if self.away && home && !self.private && self.downs.iter().all(|d| d.how != How::Runs) {
            self.save();
            self.act(json!({"a": "exit", "ids": self.tabs.iter().map(|t| t.id).collect::<Vec<_>>()}));
        } else {
            // the home page and the lists need no graphics chip: that has a lot of memory of its own
            let soft = home && !self.kb && self.over == Over::None && self.tabs.iter().all(|t| !t.awake);
            self.act(json!({"a": "lean", "soft": soft}));
            if soft {
                self.chip = false;
            }
            if home && !self.away && !soft {
                // somebody types or reads a list; a minute later, then
                self.act(json!({"a": "idle", "n": self.quiet.0, "ms": 60_000}));
            }
        }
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
                let group = self.tabs.iter().find(|t| t.id == from).map_or(0, |t| t.group);
                self.tabs.insert(at, Tab { id, from, group, awake: true, url: if web(url) { url.into() } else { String::new() }, desktop, ..Default::default() });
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
            self.act(json!({"a": "snap", "id": was, "plain": self.motion.plain}));
        }
    }
    pub fn shut(&mut self, id: u64) {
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
        if self.drag.is_some() {
            return self.dragged(k, x, y);
        }
        match k {
            "down" => {
                let hit = self.view().1.into_iter().rev().find(|h| h.0.has(x, y));
                self.slide = None;
                if let Some((r, Act::Slide(which))) = &hit {
                    let s = Slide { which: *which, at: r.inset(12.0) };
                    self.slide = Some(s);
                    self.slides(s, x);
                }
                let lit = hit.as_ref().map_or(R::new(0.0, 0.0, 0.0, 0.0), |h| h.0);
                let hit = hit.map(|h| h.1);
                // what nobody wants goes to the website below
                let ours = hit.is_some() || self.tab().home || !self.calm();
                let rolls = std::mem::take(&mut self.speed) != 0.0; // a tap on a moving list only stops it
                let head = if self.over == Over::Typing && self.types_low() { y > self.h - BAR } else { y < BAR };
                let drags = self.over != Over::None && self.sheet == Sheet::None && !head;
                let pulls = self.sheet != Sheet::None;
                self.touch = ours.then_some(Touch { act: hit.unwrap_or(Act::Nothing), x, y, drags, off: rolls, last: (y, t), aside: 0.0, pulls });
                (self.motion.lit, self.motion.press, self.motion.gone) = (lit, 0.0, 1.0);
                if self.motion.still {
                    self.motion.press = 1.0;
                }
                ours
            }
            "move" if self.slide.is_some() => {
                self.slides(self.slide.unwrap(), x);
                true
            }
            "up" | "cancel" if self.slide.take().is_some() => {
                self.touch = None;
                self.set_now();
                true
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
                } else if p.off && p.pulls {
                    let (by, dt) = (y - p.last.0, (t - p.last.1).max(1.0) as f32);
                    self.speed = if dt > 60.0 { 0.0 } else { self.speed * 0.4 + by / dt * 0.6 };
                    p.last = (y, t);
                    let far = y - p.y - SLOP;
                    self.pulled(far, 0.0, false);
                } else if p.off && p.drags {
                    let (dy, dt) = (p.last.0 - y, (t - p.last.1).max(1.0) as f32);
                    self.scroll = beyond(self.scroll, dy, most);
                    // a finger that rests gives no swing, and one odd report does not decide
                    self.speed = if dt > 60.0 { 0.0 } else { self.speed * 0.4 + dy / dt * 0.6 };
                    p.last = (y, t);
                }
                true
            }
            "up" => {
                let Some(p) = self.touch.take() else { return false };
                if p.off && p.pulls {
                    let speed = std::mem::take(&mut self.speed);
                    if self.pulled(y - p.y - SLOP, if t - p.last.1 > 60.0 { 0.0 } else { speed }, true) {
                        self.tap(Act::Close);
                    }
                } else if p.aside != 0.0 {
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
                self.motion.held = false;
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
        let back = if self.motion.swing.0 == id { self.motion.swing.1 } else { 0.0 };
        self.touch.as_ref().filter(|t| t.act == Act::Tab(id)).map_or(back, |t| t.aside)
    }
    /// Something was pushed to the side: a tab goes, on the address bar the next one comes.
    fn aside(&mut self, a: Act, dx: f32) {
        match a {
            Act::Tab(id) if dx.abs() > 80.0 => self.tap(Act::Shut(id)),
            Act::Tab(id) => self.motion.swing = (id, dx),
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
        if let (Act::Tab(id), Over::Tabs) = (&p.act, self.over) {
            // it can be carried now; if it is just let go, its menu comes
            self.drag = Some(Drag { id: *id, x: p.x, y: p.y, from: (p.x, p.y), moves: false });
            self.touch = None;
            return self.act(json!({"a": "buzz"}));
        }
        let to = match &p.act {
            Act::Site(i) => Sheet::Site(*i),
            Act::Open(u) if self.over == Over::Marks => Sheet::Mark(u.clone()),
            Act::Open(u) => Sheet::Link(u.clone(), String::new()),
            Act::DownGo(d) | Act::DownStop(d) | Act::DownOpen(d) => Sheet::Down(*d),
            Act::KeyMenu(s, u) => Sheet::Key(s.clone(), u.clone()),
            Act::GroupFold(g) => Sheet::Group(*g),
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
        self.move_on(dt);
        let mut falls = false;
        let (news, usual) = (self.news_shown(), self.usual_shown());
        for (drop, shown) in [(&mut self.news.drop, news), (&mut self.usual.drop, usual)] {
            if shown && *drop < 1.0 {
                *drop = (*drop + dt / 320.0).min(1.0);
                falls = true;
            }
        }
        let rolls = self.drag_rolls();
        if rolls != 0.0 {
            self.scroll = (self.scroll + rolls * dt).clamp(0.0, self.most.get());
        }
        if self.touch.is_none() {
            self.scroll += self.speed * dt;
            let most = self.most.get();
            let out = if self.scroll < 0.0 { self.scroll } else { (self.scroll - most).max(0.0) };
            // it slows down; beyond its end much faster, and comes back from there
            self.speed *= (-dt / if out != 0.0 { 28.0 } else { 325.0 }).exp();
            if self.speed.abs() < 0.03 || (out != 0.0 && self.motion.still) {
                self.speed = 0.0;
            }
            if out != 0.0 && (self.speed == 0.0 || self.speed * out < 0.0 || out.abs() > 60.0) {
                self.speed = 0.0;
                let left = if self.motion.still { 0.0 } else { out * (-dt / 75.0).exp() };
                self.scroll -= out - if left.abs() < 0.4 { 0.0 } else { left };
            }
        }
        self.frame = if rolls != 0.0 || falls || self.moves() || self.rolled_out() || self.speed != 0.0 { t } else { 0.0 };
    }
    /// The list is beyond its end, and nobody holds it there.
    fn rolled_out(&self) -> bool {
        self.touch.is_none() && self.over != Over::None && (self.scroll < 0.0 || self.scroll > self.most.get())
    }
    /// The list may be able to go less far now.
    pub fn settle(&mut self) {
        self.view();
        self.scroll = self.scroll.clamp(0.0, self.most.get());
    }

    pub fn tap(&mut self, a: Act) {
        let id = self.tab().id;
        if matches!(a, Act::Set(_) | Act::Shield) {
            let was = self.motion.knobs.borrow().iter().find(|k| k.0 == a).cloned();
            (self.motion.flip, self.motion.turn) = (was, 0.0);
        }
        // what is chosen in a sheet ends it
        let sheet = std::mem::replace(&mut self.sheet, Sheet::None);
        match a {
            Act::Nothing => self.sheet = sheet,
            Act::Address => self.start_typing(),
            Act::Home => {
                self.act(json!({"a": "snap", "id": id, "plain": self.motion.plain}));
                self.front().home = true;
                self.closer();
            }
            Act::Tabs => {
                self.act(json!({"a": "snap", "id": id, "plain": self.motion.plain}));
                self.find = None;
                self.over = Over::Tabs;
                self.scroll = 0.0;
                self.arrange();
                self.view();
                // the open one is in sight
                self.scroll = crate::look::place(self, self.active).map_or(0.0, |r| r.y - BAR - r.h * 0.6).clamp(0.0, self.most.get());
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
                    Sheet::Tab(id) => self.tabs.iter().find(|t| t.id == id).map(|t| t.url.clone()).unwrap_or_default(),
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
                    let group = self.tab().group;
                    self.open_tab(&u);
                    self.front().group = group; // it stays with the page it comes from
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
            a @ (Act::NewsGo | Act::NewsLater | Act::NewsStop | Act::NewsRead | Act::NewsLook) => self.news_tap(a),
            a @ (Act::UsualYes | Act::UsualNo) => self.usual_tap(a),
            a @ (Act::Translate | Act::TranslateNo) => self.tr_tap(a),
            a @ (Act::KeyFill(_) | Act::KeyOffer | Act::KeySave | Act::KeyNever | Act::KeyNo | Act::KeyShow(..) | Act::KeyCopy(..) | Act::KeyUser(..) | Act::KeyDrop(..) | Act::KeyAsk(_) | Act::KeyImport(_) | Act::KeyTrash) => self.key_tap(a),
            Act::DownMenu(d) => self.sheet = Sheet::Down(d),
            Act::DownGo(d) => {
                // now, and not only at night
                self.downs.iter_mut().filter(|x| x.id == d).for_each(|x| x.later = false);
                self.down_go(d);
            }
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
            Act::Save | Act::SaveLater => {
                if let Sheet::Save(mut d) = sheet {
                    d.id = self.downs.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                    d.time = now();
                    let id = d.id;
                    self.downs.push(d);
                    if a == Act::SaveLater {
                        return self.night_put(id);
                    }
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
            Act::Slide(_) => self.sheet = sheet,
            a @ (Act::Tint(_) | Act::TintCode(_)) => self.tint_tap(a, sheet),
            Act::DownLater(d) => self.night_put(d),
            Act::Memory => self.sheet = Sheet::Memory,
            Act::Lean => {
                self.sheet = Sheet::Memory;
                self.rest();
            }
            Act::LinkSave => self.act(json!({"a": "form", "id": "link", "title": "Download from a link", "yes": "Download", "l": [["Link to a file", ""]]})),
            a @ (Act::TabInto(_) | Act::GroupPut(..) | Act::GroupNew(_) | Act::GroupFold(_) | Act::GroupMenu(_) | Act::GroupTab(_) | Act::GroupName(_) | Act::GroupTint(_) | Act::GroupPaint(..) | Act::GroupApart(_) | Act::GroupClose(_)) => self.group_tap(a),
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
        if let Some(what) = id.strip_prefix("group:") {
            return self.group_form(what, &f(0));
        }
        if let Some(i) = id.strip_prefix("tint:") {
            return self.tint_form(i, &f(0));
        }
        if id == "link" {
            return self.link_save(&f(0));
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
    /// A link to a file that was typed in or pasted.
    fn link_save(&mut self, link: &str) {
        let u = normalize(link, "x:");
        if !web(&u) || link.contains(char::is_whitespace) {
            return self.say("That is not a link", None);
        }
        let h = host(&u);
        if ["youtube.com", "youtu.be"].iter().any(|y| h == *y || h.ends_with(&format!(".{y}"))) {
            return self.say("YouTube does not allow downloads", None);
        }
        self.say("Looking at the link…", None);
        self.act(json!({"a": "peek", "url": u}));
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
            Set::Parts => x.parts = !x.parts,
            Set::Spare => x.spare = !x.spare,
            Set::Print => x.print = !x.print,
            Set::Clean => x.forget = !x.forget,
            Set::Safe => x.safe = !x.safe,
            Set::WallOff => {
                x.wall = 0;
                self.act(json!({"a": "nowall"}));
            }
            Set::Wall => return self.act(json!({"a": "pickwall"})),
            Set::Default => return self.usual_tap(Act::UsualYes),
            Set::Updates => x.updates = !x.updates,
            Set::NewsLook => return self.news_tap(Act::NewsLook),
            Set::Tongue | Set::TongueHow | Set::TongueKey => return self.tr_set_tap(s),
            Set::OwnGround | Set::OwnText | Set::OwnMain => return self.tint_open(App::tint_of(s).unwrap_or(0)),
            Set::About => return self.open_tab("https://github.com/Muhammqd/interust"),
            Set::Forget => {
                (x.off, x.allowed) = (Vec::new(), Vec::new());
            }
            Set::ClearHistory | Set::ClearAll | Set::KeysClear => return self.sheet = Sheet::Sure(s),
            Set::Engine | Set::Theme | Set::Accent | Set::Zoom | Set::Limit | Set::Layout | Set::Cookies | Set::Scripts | Set::Folder | Set::NightFrom | Set::NightTo | Set::Ready => return self.sheet = Sheet::Pick(s),
        }
        self.set_now();
        self.relist();
    }
    /// The names to choose from, and which one it is now.
    pub fn choices(&self, s: Set) -> (Vec<String>, usize) {
        let x = &self.set;
        match s {
            Set::Engine => (ENGINES.iter().map(|e| e.0.into()).collect(), x.engine),
            Set::Theme => (["Like the phone", "Dark", "Light", "Your own colours"].map(String::from).to_vec(), x.theme as usize),
            Set::Accent => (ACCENTS.iter().map(|a| a.0.into()).collect(), x.accent),
            Set::Zoom => (ZOOMS.iter().map(|z| format!("{z}%")).collect(), ZOOMS.iter().position(|z| *z == x.zoom).unwrap_or(2)),
            Set::Limit => (LIMITS.iter().map(|k| speed(*k)).collect(), LIMITS.iter().position(|k| *k == x.limit).unwrap_or(0)),
            Set::Layout => (LAYOUTS.map(String::from).to_vec(), x.layout.min(3) as usize),
            Set::Ready => (PRESETS.iter().map(|p| p.0.into()).collect(), PRESETS.iter().position(|p| [p.1, p.2, p.3] == x.own).unwrap_or(usize::MAX)),
            Set::Folder => {
                let mut l = vec!["Downloads".to_string()];
                if !x.dir.is_empty() {
                    l.push(x.dir_name.clone());
                }
                l.push("Another folder\u{2026}".into());
                (l, !x.dir.is_empty() as usize)
            }
            Set::NightFrom | Set::NightTo => ((0..24).map(crate::night::clock).collect(), if s == Set::NightFrom { x.night.0 } else { x.night.1 } as usize % 24),
            Set::Cookies => (["Allow all", "Block those of other websites", "Block all"].map(String::from).to_vec(), x.cookies.min(2) as usize),
            Set::Scripts => (["Block none", "Block those of other websites", "Block all"].map(String::from).to_vec(), x.scripts.min(2) as usize),
            Set::Tongue => (LANGS.iter().map(|l| l.1.into()).collect(), LANGS.iter().position(|l| l.0 == self.tongue()).unwrap_or(0)),
            Set::TongueHow => (["Only when I tap Translate", "Offer it", "Always"].map(String::from).to_vec(), x.translate.min(2) as usize),
            _ => (Vec::new(), 0),
        }
    }
    fn choose(&mut self, s: Set, i: usize) {
        if i >= self.choices(s).0.len() {
            return;
        }
        if s == Set::Folder {
            if i > 0 && i + 1 == self.choices(s).0.len() {
                return self.act(json!({"a": "pickdir"}));
            } else if i == 0 {
                (self.set.dir, self.set.dir_name) = Default::default();
            }
        }
        let x = &mut self.set;
        match s {
            Set::Engine => x.engine = i,
            Set::Theme => x.theme = i as u8,
            Set::Accent => x.accent = i,
            Set::Zoom => x.zoom = ZOOMS[i],
            Set::Limit => x.limit = LIMITS[i],
            Set::Layout => x.layout = i as u8,
            Set::Cookies => x.cookies = i as u8,
            Set::Ready => x.own = [PRESETS[i].1, PRESETS[i].2, PRESETS[i].3],
            Set::NightFrom => x.night.0 = i as u8,
            Set::NightTo => x.night.1 = i as u8,
            Set::Scripts => x.scripts = i as u8,
            Set::Tongue => x.tongue = LANGS[i].0.into(),
            Set::TongueHow => x.translate = i as u8,
            _ => {}
        }
        self.set_now();
        if matches!(s, Set::NightFrom | Set::NightTo) {
            if !self.night() {
                self.night_stop();
            }
            self.night_go();
        }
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

    pub fn down_go(&mut self, id: u64) {
        let Some(d) = self.downs.iter_mut().find(|d| d.id == id) else { return };
        (d.how, d.why, d.speed) = (How::Runs, String::new(), 0);
        // (an update has to lie where the phone's own list of downloads shows it)
        let dir = if d.url.ends_with("/android-test/Interust.apk") { "" } else { &self.set.dir };
        if !web(&d.url) {
            // a page has made it, and only that page can give it
            self.out.push(json!({"a": "inside", "id": d.id, "tab": d.tab, "url": d.url, "js": crate::guard::take(&d.url, "__SECRET__"), "name": d.name, "type": d.kind, "size": d.size, "dir": dir}));
            self.write("downloads.json", &self.downs);
            return self.relist();
        }
        self.out.push(json!({"a": "fetch", "dir": dir, "id": d.id, "url": d.url, "name": d.name, "type": d.kind, "page": d.page, "file": d.file, "from": d.got, "size": d.size, "todo": d.todo}));
        self.write("downloads.json", &self.downs);
        self.relist();
    }
    fn down_word(&mut self, v: &Value) {
        let id = v["id"].as_u64().unwrap_or(0);
        if !self.night() && self.downs.iter().any(|d| d.id == id && d.later && d.how == How::Runs) && v["c"] == "got" {
            self.night_stop(); // the hours are over
        }
        let news = self.news_is(id);
        let Some(d) = self.downs.iter_mut().find(|d| d.id == id) else { return };
        let n = |k: &str| v[k].as_u64();
        (d.got, d.size, d.speed) = (n("got").unwrap_or(d.got), n("size").unwrap_or(d.size), n("speed").unwrap_or(0));
        if let Ok(l) = Vec::deserialize(&v["todo"]) {
            d.todo = l;
        }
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
                if !news {
                    self.say(text, Some(("Open", Act::DownOpen(id))));
                }
            }
            // it is tried again later in the night
            Some("lost") if d.how == How::Runs && d.later && v["why"] == "No connection" => {
                d.how = How::Later;
                self.act(json!({"a": "night", "ms": 900_000}));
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
        if v["why"] != "No connection" {
            self.night_go(); // the next one that waits
        }
        self.relist();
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
                    l.push(Line::Empty(if words.is_empty() { "Files you download will be listed here. Tap + to load one from a link." } else { "Nothing found" }));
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
                put("General", &[Set::Engine, Set::Suggest, Set::KeysOpen, Set::Default, Set::Spare]);
                put("Layout", &[Set::Layout]);
                let mut look = vec![Set::Theme];
                look.extend(if self.set.theme == 3 { vec![Set::Ready, Set::OwnGround, Set::OwnText, Set::OwnMain] } else { vec![Set::Accent] });
                look.extend(if self.set.wall > 0 { vec![Set::Wall, Set::Soft, Set::WallOff] } else { vec![Set::Wall] });
                put("Look", &look);
                put("Ads", if self.set.off.is_empty() && self.set.allowed.is_empty() { &[Set::Ads, Set::Trackers, Set::Popups] } else { &[Set::Ads, Set::Trackers, Set::Popups, Set::Forget] });
                put("Privacy", &[Set::Cookies, Set::Clean, Set::Print, Set::Scripts, Set::Safe, Set::ClearHistory, Set::ClearAll]);
                put("Websites", &[Set::Zoom, Set::Desktop]);
                put("Translation", &[Set::Tongue, Set::TongueHow, Set::TongueKey]);
                put("Downloads", &[Set::Folder, Set::Parts, Set::Limit, Set::NightFrom, Set::NightTo]);
                put("Interust", if can { &[Set::Updates, Set::NewsLook, Set::About] } else { &[Set::About] });
            }
            _ => {}
        }
        let mut y = 0.0;
        self.lines = l
            .into_iter()
            .map(|x| if x == Line::Set(Set::Layout) { Line::Layout } else { x })
            .map(|x| {
                let h = match x {
                    Line::Head(_) => 42.0,
                    Line::Layout => 158.0,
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
        crate::look::paint(self)
    }
    pub fn view(&self) -> (Pen, Vec<(R, Act)>) {
        crate::look::view(self)
    }
    /// The layout that holds now. A phone on its side is not high: there one bar has to do.
    pub fn layout(&self) -> u8 {
        match self.set.layout {
            2 if self.h < 420.0 => 1,
            3 if self.h < 420.0 => 0,
            l => l.min(3),
        }
    }
    /// How much of the window the bars take from a website, above and below.
    pub fn edges(&self) -> (f32, f32) {
        if self.find.is_some() {
            return (BAR, 0.0); // it is typed there
        }
        let top = if matches!(self.layout(), 0 | 3) { BAR } else { 0.0 };
        // while something is typed on a website, the room above the keyboard belongs to the website
        let low = match self.layout() {
            _ if self.kb && self.over == Over::None => 0.0,
            0 => 0.0,
            1 => FLOAT,
            2 => LOW + LOW_BAR,
            _ => LOW,
        };
        (top, low)
    }
    /// The address is typed where the address bar is.
    pub fn types_low(&self) -> bool {
        matches!(self.layout(), 1 | 2)
    }
    /// The colours of the edges of the phone, with the clock and with Android's own buttons: they go on with what
    /// lies beside them.
    fn rims(&self) -> [crate::pen::Rgb; 2] {
        let t = self.theme();
        match self.over {
            Over::Typing if self.types_low() => [t.bg, t.panel],
            Over::None if self.find.is_some() => [t.panel, t.bg],
            Over::None if self.tab().home => [t.bg, t.bg],
            Over::None => [if self.edges().0 > 0.0 { t.panel } else { t.bg }, if self.layout() > 1 { t.panel } else { t.bg }],
            _ => [t.panel, t.bg],
        }
    }
    /// What lies at the lower edge lies above the bars.
    pub fn low(&self) -> f32 {
        if self.over != Over::None {
            0.0
        } else {
            self.edges().1
        }
    }
    fn field(&self) -> Option<(R, &'static str, &str)> {
        crate::look::field(self)
    }
}

/// A colour as Android writes it.
fn android(c: crate::pen::Rgb) -> i32 {
    0xff00_0000u32 as i32 | (c.0 as i32) << 16 | (c.1 as i32) << 8 | c.2 as i32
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
