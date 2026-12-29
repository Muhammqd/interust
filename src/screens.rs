//! The big screens: Settings and the first setup (settings.rs), History, Bookmarks, Downloads, Add links,
//! Extensions, Memory and Statistics. One window fills the place of the page. Every screen is a list of parts
//! (`El`) one below the other, which are built anew when something changes; scrolling, keyboard, mouse and
//! painting are the same for all. What a screen shows is in memory only while it is
//! open; only a list of links stays until it is used or emptied.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use serde_json::{json, Value};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_GETLINECOUNT, EM_LINESCROLL, EM_SETLIMITTEXT, EM_SETPASSWORDCHAR, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::menu::text_of;
use crate::links;
use crate::native::{self, x_of, y_of, Theme};
use crate::paint::{self, mix, style, Canvas, Rgb, Style, R};
use crate::settings::{self, PRESETS};
use crate::values::{self, Range};
use crate::stats;

const CROSS: &str = "M7 7 17 17M17 7 7 17";
const TICK: &str = "M5 12.5 10 17.5 19 7.5";
/// the last quarter of a circle
const QUARTER: &str = "M12 12H24C24 18.6 18.6 24 12 24Z";
const RIGHT: &str = "M9.5 7 14.5 12 9.5 17z";
const OPEN: &str = "M7 9.5 12 14.5 17 9.5z";
/// "Free memory now" says "Done" for so long.
const DONE_MS: u32 = 4000;

// timers
const DONE: usize = 1;
const TIP: usize = 2;
const UNKNOWN: usize = 3;
// the text boxes
// (0 is the search)
const PASTE: usize = 1;
pub const KEY: usize = 2;
pub const REGION: usize = 3;
pub const FROM: usize = 4;
pub const TO: usize = 5;
/// a link of the Chrome Web Store
const STORE: usize = 6;
const BOXES: usize = 7;
/// The setting that is in a text box.
fn box_key(i: usize) -> &'static str {
    match i {
        KEY => "ms_key",
        REGION => "ms_region",
        FROM => "dl_from",
        TO => "dl_to",
        _ => "",
    }
}
const LINKS_SAY: &str = "One link per line. For numbered files, write photo[01-20].jpg";

/// Is this screen one of those here?
pub fn knows(name: &str) -> bool {
    matches!(name, "history" | "bookmarks" | "downloads" | "links" | "memory" | "stats" | "settings" | "setup" | "extensions" | "import" | "passwords")
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    None,
    Send(Value),
    /// sends it, and the button says "Done" for a while
    Once(Value),
    /// a slider
    Slide(Range),
    /// asks for that colour of the theme
    Color(&'static str),
    /// ends the first setup with the theme there was before
    Skip,
    /// asks first
    Ask(String, Value),
    /// adds the extension whose link is in the text box
    Store,
    Close,
    /// a text box: 0 the search, 1 the big one for links
    Focus(usize),
    /// opens a menu below it
    Menu(Vec<Value>),
    Links(Links),
}
/// What the buttons of "Download many links" do.
#[derive(Clone, PartialEq, Debug)]
pub enum Links {
    Add,
    /// true: later
    Go(bool),
    Empty,
    Kind(Option<&'static str>),
    /// all that are shown
    All(bool),
    Tick(usize),
}
pub enum K {
    Text(String, Style, Rgb),
    /// a button; false: it cannot be pressed just now
    Btn(String, bool),
    /// the most important one
    Pri(String, bool),
    /// one that opens a menu of choices
    /// (false: not just now)
    Select(String, bool),
    Toggle(bool),
    Slider(Range, i64),
    /// a ready-made theme: small, or as a card
    Dot(usize, bool),
    Preset(usize, bool),
    /// a colour that can be chosen
    Color(Rgb),
    /// a box around something important
    Note,
    /// one of several that say what is shown
    Chip(String, bool),
    /// a text box, and what it says while it is empty
    Edit(usize, String),
    /// a download, and where its buttons begin
    Card(Value, f32),
    CardBtn(String),
    /// a link that can be ticked: text, address, kind
    Link(bool, String, String, String),
    /// a line of a list
    Row { title: String, sub: String, right: String },
    /// a folder of the bookmarks: its name, how many are in it, and whether it is open
    Folder(String, usize, bool),
    /// an extension: its name, what is said about it, and where its buttons begin
    Ext(String, String, f32),
    X,
    /// a coloured bar, rounded at the right or at the top
    Bar([f32; 4]),
    Line,
    /// a day of the chart: how high of 1, and what it says
    Day(f32, String),
}
pub struct El {
    pub r: R,
    pub k: K,
    pub act: Act,
    /// for the middle button
    pub mid: Value,
    pub ctx: Vec<Value>,
    pub tip: String,
}
impl El {
    /// (for the tests) which setting it changes
    fn act_key(&self) -> String {
        if let Act::Send(v) = &self.act { v["k"].as_str().unwrap_or("").into() } else { String::new() }
    }
    fn works(&self) -> bool {
        self.act != Act::None && !matches!(self.k, K::Btn(_, false) | K::Pri(_, false) | K::Select(_, false))
    }
}

struct Screen {
    h: HWND,
    me: HWND,
    edits: [HWND; BOXES],
    /// what is saved of the text boxes in Settings
    vals: [String; BOXES],
    /// a slider that is being moved, and to where
    slide: Option<(Range, i64)>,
    /// what is known about updates, and the theme before the first setup
    up: Value,
    was: Value,
    send: Rc<dyn Fn(String)>,
    t: Theme,
    s: f32,
    w: f32,
    hh: f32,
    name: String,
    data: Value,
    /// what the screens need of the settings
    cfg: Value,
    links: links::List,
    /// said in the big text box while it is empty
    links_say: &'static str,
    els: Vec<El>,
    all: f32,
    scroll: f32,
    hot: Option<usize>,
    /// the x at the top right
    hot_x: bool,
    /// what was pressed (not its place: the list can change meanwhile)
    down: Option<Act>,
    down_x: bool,
    mouse: Option<(f32, f32)>,
    /// counts on while a download of unknown size is seen
    unk: u32,
    /// what the keyboard is on
    at: Option<usize>,
    /// the scroll bar is held: where in it
    held: Option<f32>,
    hot_bar: bool,
    /// what was pressed and says "Done" now
    done: Option<Value>,
    font: HFONT,
    mono: HFONT,
    brush: HBRUSH,
    zoomed: Option<Instant>,
}
thread_local! {
    static S: RefCell<Option<Screen>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Screen) -> T) -> Option<T> {
    S.with(|n| n.try_borrow_mut().ok().and_then(|mut n| n.as_mut().map(f)))
}

// ------------------------------------------------------------------ what the browser calls

pub fn start(me: isize, send: impl Fn(String) + 'static) {
    let me = HWND(me as _);
    unsafe {
        let ins = GetModuleHandleW(None).unwrap_or_default();
        let c = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc_),
            hInstance: ins.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("InterustScreen"),
            ..Default::default()
        };
        RegisterClassW(&c);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("InterustScreen"), w!(""), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 10, 10, me, None, ins, None).unwrap_or_default();
        let edit_ = |id: usize, more: i32| {
            let e = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), w!(""), WS_CHILD | WINDOW_STYLE(more as u32), 0, 0, 10, 10, h, None, ins, None).unwrap_or_default();
            let _ = SetWindowSubclass(e, Some(edit), id, 0);
            e
        };
        let edits = std::array::from_fn(|i| edit_(i, if i == PASTE { ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN } else if i == KEY { ES_AUTOHSCROLL | ES_PASSWORD } else { ES_AUTOHSCROLL }));
        SendMessageW(edits[KEY], EM_SETPASSWORDCHAR, WPARAM(0x25CF), LPARAM(0));
        // (whole lists of links are pasted into it)
        SendMessageW(edits[1], EM_SETLIMITTEXT, WPARAM(2_000_000), LPARAM(0));
        S.with(|n| {
            *n.borrow_mut() = Some(Screen {
                h, me, edits, vals: Default::default(), slide: None, up: Value::Null, was: Value::Null, send: Rc::new(send), t: Theme::default(), s: 0.0, w: 0.0, hh: 0.0, name: String::new(), data: Value::Null, cfg: Value::Null, links: Default::default(), links_say: LINKS_SAY, els: Vec::new(), all: 0.0, scroll: 0.0,
                hot: None, hot_x: false, down: None, down_x: false, mouse: None, unk: 0, at: None, held: None, hot_bar: false, done: None, font: HFONT::default(), mono: HFONT::default(), brush: HBRUSH::default(), zoomed: None,
            })
        });
    }
}

/// Shows the screen `name` at that place of the window (x, y, width, height), or none.
pub fn show(name: Option<&str>, (x, y, w, h): (i32, i32, i32, i32), scale: f32) {
    let name = name.filter(|n| knows(n)).unwrap_or("");
    // what was typed into Settings is kept, however it is left
    if with(|n| n.name != name && n.name == "settings") == Some(true) {
        (KEY..=TO).for_each(keep);
    }
    let Some((hwnd, edits, font, new)) = with(|n| {
        let new = n.name != name;
        if new {
            n.name = name.into();
            (n.data, n.els, n.links_say) = (Value::Null, Vec::new(), LINKS_SAY);
            (n.scroll, n.at, n.hot, n.down, n.held, n.done) = (0.0, None, None, None, None, None);
            (n.vals, n.slide, n.up, n.was) = (Default::default(), None, Value::Null, Value::Null);
        }
        let mut font = None;
        if n.s != scale {
            unsafe {
                let _ = DeleteObject(n.font);
                let _ = DeleteObject(n.mono);
            }
            n.s = scale;
            n.font = paint::font(13.0 * scale);
            n.mono = paint::font_of("Consolas", 13.0 * scale);
            font = Some((n.font, n.mono));
        }
        (n.w, n.hh) = (w as f32, h as f32);
        (n.h, n.edits, font, new)
    }) else {
        return;
    };
    unsafe {
        if let Some((f, mono)) = font {
            for (i, e) in edits.iter().enumerate() {
                SendMessageW(*e, WM_SETFONT, WPARAM(if i == PASTE { mono } else { f }.0 as usize), LPARAM(0));
            }
        }
        if new {
            for e in edits {
                let _ = SetWindowTextW(e, w!(""));
            }
            native::tip("");
            let _ = KillTimer(hwnd, TIP);
        }
        let on = if name.is_empty() || w <= 0 || h <= 0 { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW };
        let _ = SetWindowPos(hwnd, HWND_TOP, x, y, w.max(1), h.max(1), SWP_NOACTIVATE | on);
    }
    refresh();
}

/// `state` (for the colours) or what the open screen shows, by its name.
pub fn call(name: &str, v: &Value) {
    let new = with(|n| {
        if name == "state" {
            let t = Theme::read(&v["theme"]);
            let new = t != n.t;
            if new {
                unsafe {
                    let _ = DeleteObject(n.brush);
                    n.brush = CreateSolidBrush(paint::colorref(t.panel2));
                    for e in n.edits {
                        let _ = InvalidateRect(e, None, true);
                    }
                }
                n.t = t;
            }
            let g = &v["settings"];
            let cfg = json!({"after": v["after"], "dir": g["dl_dir"], "from": if g["dl_sched"] == true { g["dl_from"].clone() } else { Value::Null }});
            let other = cfg != n.cfg && matches!(n.name.as_str(), "downloads" | "links");
            n.cfg = cfg;
            if matches!(n.name.as_str(), "settings" | "setup") {
                if n.was.is_null() {
                    n.was = g["theme"].clone();
                }
                let d = json!({"s": g, "restart": v["restart"], "default": v["default"]});
                if n.data != d {
                    n.data = d;
                    return true;
                }
            }
            return new || other;
        }
        if name == "update" {
            let new = n.name == "settings" && n.up != *v;
            if new {
                n.up = v.clone();
            }
            return new;
        }
        if name == "downloads" && n.name == name && n.patch(v) {
            return false;
        }
        let new = n.name == name && n.data != *v;
        if new {
            n.data = v.clone();
        }
        new
    });
    if new == Some(true) {
        refresh();
    }
}

/// The links or pictures that were found on a page.
pub fn links_found(v: &Value) {
    with(|n| n.links = links::List::found(v));
    refresh_from_top();
    if with(|n| n.name == "links") == Some(true) {
        focus();
    }
}

/// What is in a text box of Settings is kept as soon as it is left, or with Enter.
fn keep(i: usize) {
    let Some((e, was)) = with(|n| (n.name == "settings" && !n.data.is_null() && (KEY..=TO).contains(&i)).then(|| (n.edits[i], n.vals[i].clone()))).flatten() else { return };
    let text = text_of(e).trim().to_string();
    if text == was {
        return;
    }
    let (show, v) = if i >= FROM {
        match values::minutes(&text) {
            Some(m) => (values::clock(m), json!(m)),
            None => (was.clone(), Value::Null),
        }
    } else {
        (text.clone(), json!(text))
    };
    if show != text {
        write(e, &show);
    }
    if show != was {
        with(|n| n.vals[i] = show);
        act(settings::set(box_key(i), v));
    }
}
fn write(e: HWND, t: &str) {
    let t: Vec<u16> = t.encode_utf16().chain([0]).collect();
    unsafe {
        let _ = SetWindowTextW(e, windows::core::PCWSTR(t.as_ptr()));
    }
}

/// The keyboard to the screen.
pub fn focus() {
    let box_ = |n: &Screen| match n.name.as_str() {
        "history" | "bookmarks" | "passwords" => n.edits[0],
        "links" if n.links.items.is_empty() => n.edits[1],
        "extensions" => n.edits[STORE],
        _ => n.h,
    };
    if let Some(h) = with(|n| box_(n)) {
        unsafe {
            let _ = SetFocus(h);
        }
    }
}

/// Builds the screen anew and paints it.
fn refresh() {
    let Some(find) = with(|n| n.edits[0]).map(text_of) else { return };
    with(|n| {
        if n.name.is_empty() {
            return;
        }
        let was = n.at.and_then(|a| n.els.get(a)).map(|e| e.act.clone());
        n.build(&find);
        n.hot = n.mouse.and_then(|(x, y)| n.hit(x, y));
        if let (Some(a), Some(was)) = (n.at, was) {
            // the same thing, also when it is somewhere else now; if it is gone, what took its place
            n.at = n.els.iter().position(|e| e.act == was).or_else(|| (0..=a.min(n.els.len().saturating_sub(1))).rev().find(|i| n.els.get(*i).is_some_and(El::works)));
        }
    });
    // what is saved comes into the boxes, but not over what is being typed
    let new = with(|n| {
        let mut l = Vec::new();
        for i in KEY..=TO {
            let v = &n.data["s"][box_key(i)];
            let v = if i >= FROM { v.as_u64().map(values::clock) } else { v.as_str().map(String::from) }.unwrap_or_default();
            if n.name == "settings" && v != n.vals[i] {
                l.push((n.edits[i], std::mem::replace(&mut n.vals[i], v.clone()), v));
            }
        }
        l
    });
    for (e, old, v) in new.into_iter().flatten() {
        if text_of(e) == old {
            write(e, &v);
        }
    }
    place();
}

/// The text boxes, and everything else, to where the scrolling has brought them.
fn place() {
    let Some((h, edits, at, s, hh)) = with(|n| {
        n.scroll = n.scroll.clamp(0.0, (n.all - n.hh).max(0.0));
        let mut at = [None; BOXES];
        for e in &n.els {
            if let K::Edit(i, _) = e.k {
                at[i] = Some(R::new(e.r.x, e.r.y - n.scroll, e.r.w, e.r.h));
            }
        }
        (n.h, n.edits, at, n.s, n.hh)
    }) else {
        return;
    };
    unsafe {
        for (i, (e, r)) in edits.into_iter().zip(at).enumerate() {
            match r {
                Some(r) if r.bottom() > 0.0 && r.y < hh => {
                    let (dx, high) = if i != PASTE { (14.0 * s, (19.0 * s).round()) } else { (12.0 * s, r.h - 20.0 * s) };
                    let _ = SetWindowPos(e, None, (r.x + dx) as i32, (r.y + (r.h - high) / 2.0).round() as i32, (r.w - 2.0 * dx) as i32, high as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                _ => {
                    // (hidden, it would keep the keyboard)
                    if GetFocus() == e {
                        let _ = SetFocus(h);
                    }
                    let _ = ShowWindow(e, SW_HIDE);
                }
            }
        }
        // a bar that moves although nobody knows how far it is
        if with(|n| n.els.iter().any(|e| matches!(&e.k, K::Card(x, _) if x["state"] == "downloading" && x["total"].as_i64().unwrap_or(0) <= 0))) == Some(true) {
            SetTimer(h, UNKNOWN, 500, None);
        }
        let _ = InvalidateRect(h, None, false);
    }
}

fn scroll_by(d: f32) {
    let moved = with(|n| {
        let to = (n.scroll + d).clamp(0.0, (n.all - n.hh).max(0.0)).round();
        std::mem::replace(&mut n.scroll, to) != to
    });
    if moved == Some(true) {
        place();
        // while the wheel turns, every step is to be seen
        if let Some(h) = with(|n| n.h) {
            let _ = unsafe { UpdateWindow(h) };
        }
    }
}

// ------------------------------------------------------------------ the screens

/// Puts one part below the other.
pub struct Build {
    pub v: Vec<El>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub s: f32,
}
impl Build {
    pub fn put(&mut self, r: R, k: K, act: Act) {
        self.v.push(El { r, k, act, mid: Value::Null, ctx: Vec::new(), tip: String::new() });
    }
    /// Text over the whole width, and `below` pixels after it.
    pub fn text(&mut self, t: &str, st: Style, c: Rgb, below: f32) {
        let st = Style { size: st.size * self.s, ..st }.wrap();
        let h = paint::measure(t, st, self.w).1.ceil();
        self.put(R::new(self.x, self.y, self.w, h), K::Text(t.into(), st, c), Act::None);
        self.y += h + (below * self.s).round();
    }
    fn button(&mut self, x: f32, y: f32, label: &str, on: bool, act: Act) -> f32 {
        let w = (paint::width(label, style(13.0 * self.s)) + 30.0 * self.s).round();
        self.put(R::new(x, y, w, (36.0 * self.s).round()), K::Btn(label.into(), on), act);
        x + w + (8.0 * self.s).round()
    }
    /// Puts them beside each other, and in a new line when there is no more room. `high`: of one.
    pub fn flow(&mut self, l: Vec<(K, Act)>, high: f32) {
        let s = self.s;
        let k = move |v: f32| (v * s).round();
        let (gap, mut x) = (k(8.0), self.x);
        let end = self.x + self.w;
        for (what, act) in l {
            let w = match &what {
                K::Btn(t, _) | K::Pri(t, _) => paint::width(t, style(13.0 * self.s)) + k(30.0),
                K::Select(t, _) => paint::width(t, style(13.0 * self.s)) + k(50.0),
                K::Color(_) => k(34.0),
                K::Chip(t, _) => paint::width(t, style(12.0 * self.s)) + k(26.0),
                K::Text(t, st, _) => paint::width(t, *st) + k(2.0),
                K::Edit(..) => k(200.0),
                _ => 0.0,
            }
            .ceil()
            .min(self.w);
            if x > self.x && x + w > end {
                x = self.x;
                self.y += k(high) + gap;
            }
            self.put(R::new(x, self.y, w, k(high)), what, act);
            x += w + gap;
        }
        self.y += k(high);
    }
    /// A website in a list, with an x to take it away.
    fn site(&mut self, title: &str, url: &str, right: String, del: Value) {
        let k = |v: f32| (v * self.s).round();
        let r = R::new(self.x, self.y, self.w, k(55.0));
        let x = R::new(r.right() - k(32.0), r.y + k(15.0), k(25.0), k(25.0));
        self.v.push(El { r, k: K::Row { title: if title.is_empty() { url } else { title }.into(), sub: url.into(), right }, act: Act::Send(json!({"c": "open", "url": url})), mid: json!({"c": "open_tab", "url": url}), ctx: Vec::new(), tip: String::new() });
        self.put(x, K::X, Act::Send(del));
        self.y += r.h;
    }
}

pub fn size(b: u64) -> String {
    native::fs(b as f64)
}
fn files(n: u64) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}
fn mb(b: u64) -> String {
    format!("{} MB", (b as f64 / 1_048_576.0).round())
}

/// What the parts of the memory are called.
fn part(k: &str) -> (&'static str, &'static str) {
    match k {
        "app" => ("Interust itself", "Window, toolbar, home page and downloads"),
        "core" => ("Web engine", "WebView2, the part of Windows that runs web pages"),
        "page" => ("Pages", "Your websites"),
        "ext" => ("Extensions", "Each one runs in a process of its own while it is awake"),
        "gpu" => ("Graphics", "Draws pages and video. More with a bigger window"),
        "net" => ("Network", "Loads everything from the internet"),
        "help" => ("Helpers", "Sound, storage and crash reports"),
        "download" => ("Download helper", "Only while something downloads"),
        "film" => ("Wallpaper", "Only while a new wallpaper is made ready"),
        _ => ("Other", ""),
    }
}

impl Screen {
    fn build(&mut self, find: &str) {
        let s = self.s;
        let t = self.t.clone();
        let k = |v: f32| (v * s).round();
        let mut b = Build { v: Vec::new(), x: k(36.0), y: k(28.0), w: (self.w - k(36.0) - k(72.0)).max(k(120.0)), s };
        let (ink, soft) = (t.text, t.muted);
        let title = move |b: &mut Build, a: &str, c: &str| {
            b.text(a, style(22.0).semi(), ink, 6.0);
            b.text(c, style(13.0), soft, 16.0);
        };
        let empty = move |b: &mut Build, a: &str| {
            b.y += k(30.0);
            b.text(a, style(14.0).center(), soft, 30.0);
        };
        let list = |v: &Value| v.as_array().map(Vec::len).unwrap_or(0);
        let st = |v: &Value, n: &str| v[n].as_str().unwrap_or("").to_string();
        match self.name.as_str() {
            "history" => {
                title(&mut b, "History", "Pages you visited in normal (non-incognito) tabs.");
                let clear = "Clear all history";
                let bw = paint::width(clear, style(13.0 * s)) + k(30.0);
                let y = b.y + k(6.0);
                // beside each other, or below each other in a small window
                let qw = k(420.0).min(b.w).min((b.w - bw - k(12.0)).max(k(200.0)));
                b.put(R::new(b.x, y, qw, k(36.0)), K::Edit(0, "Search history".into()), Act::Focus(0));
                let (bx, by) = if qw + k(12.0) + bw <= b.w { (b.x + qw + k(12.0), y) } else { (b.x, y + k(44.0)) };
                b.button(bx, by, clear, self.data["any"] == true, Act::Send(json!({"c": "history_clear"})));
                b.y = by + k(36.0) + k(14.0);
                for h in self.data["list"].as_array().into_iter().flatten() {
                    let u = st(h, "url");
                    b.site(&st(h, "title"), &u, stats::when(h["time"].as_u64().unwrap_or(0)), json!({"c": "history_del", "url": u, "time": h["time"]}));
                }
                if list(&self.data["list"]) == 0 && !self.data.is_null() {
                    empty(&mut b, if self.data["any"] == true { "Nothing found." } else { "Nothing here yet." });
                } else if self.data["more"] == true {
                    empty(&mut b, "There is more. Search to find older pages.");
                }
            }
            "bookmarks" => {
                title(&mut b, "Bookmarks", "Press Ctrl+D or the star in the address bar to add the current page.");
                let label = "Import\u{2026}";
                let bw = paint::width(label, style(13.0 * s)) + k(30.0);
                let y = b.y + k(6.0);
                let qw = k(420.0).min(b.w).min((b.w - bw - k(12.0)).max(k(200.0)));
                b.put(R::new(b.x, y, qw, k(36.0)), K::Edit(0, "Search bookmarks".into()), Act::Focus(0));
                let (bx, by) = if qw + k(12.0) + bw <= b.w { (b.x + qw + k(12.0), y) } else { (b.x, y + k(44.0)) };
                b.button(bx, by, label, true, Act::Send(json!({"c": "panel", "name": "import"})));
                b.y = by + k(36.0) + k(14.0);
                let mark = |b: &mut Build, h: &Value| {
                    let u = st(h, "url");
                    let right = if self.data["find"] == true { st(h, "folder") } else { String::new() };
                    b.site(&st(h, "title"), &u, right, json!({"c": "bookmark_del", "url": u}));
                };
                let (l, folders) = (self.data["list"].as_array().cloned().unwrap_or_default(), self.data["folders"].as_array().cloned().unwrap_or_default());
                if self.data["find"] == true {
                    l.iter().for_each(|h| mark(&mut b, h));
                } else {
                    l.iter().filter(|h| h["folder"].is_null()).for_each(|h| mark(&mut b, h));
                    for x in &folders {
                        let (name, many, open) = (x[0].as_str().unwrap_or(""), x[1].as_u64().unwrap_or(0) as usize, x[2] == true);
                        let r = R::new(b.x, b.y, b.w, k(44.0));
                        let del = R::new(r.right() - k(32.0), r.y + k(9.5), k(25.0), k(25.0));
                        let inner = format!("{name} / ");
                        let all: u64 = folders.iter().filter(|x| x[0] == name || x[0].as_str().is_some_and(|f| f.starts_with(&inner))).filter_map(|x| x[1].as_u64()).sum();
                        let what = format!("Delete the folder \u{201c}{name}\u{201d} with {} bookmark{}?", stats::thousands(all), if all == 1 { "" } else { "s" });
                        b.put(r, K::Folder(name.into(), many, open), Act::Send(json!({"c": "fold", "folder": name})));
                        b.put(del, K::X, Act::Ask(what, json!({"c": "folder_del", "folder": name})));
                        b.y += r.h;
                        if open {
                            // its bookmarks a little further in
                            (b.x, b.w) = (b.x + k(22.0), b.w - k(22.0));
                            l.iter().filter(|h| h["folder"] == name).for_each(|h| mark(&mut b, h));
                            (b.x, b.w) = (b.x - k(22.0), b.w + k(22.0));
                            b.y += k(8.0);
                        }
                    }
                }
                if self.data["any"] == false {
                    empty(&mut b, "No bookmarks yet.");
                } else if l.is_empty() && self.data["find"] == true {
                    empty(&mut b, "Nothing found.");
                } else if self.data["more"] == true {
                    empty(&mut b, "There are more. Search to find the others.");
                }
            }
            "passwords" if !self.data.is_null() => settings::passwords(&mut b, &t, &self.data),
            "import" if !self.data.is_null() => settings::import(&mut b, &t, &self.data),
            "downloads" => self.build_downloads(&mut b, &t, k, &title, &empty),
            "links" => self.build_links(&mut b, &t, k, &title, find),
            "memory" => {
                let l: Vec<(String, u64, u64)> = self.data.as_array().into_iter().flatten().map(|x| (x[0].as_str().unwrap_or("").into(), x[1].as_u64().unwrap_or(0), x[2].as_u64().unwrap_or(0))).collect();
                let sum: u64 = l.iter().map(|x| x.1).sum();
                let sub = if l.is_empty() { "Counting\u{2026}".to_string() } else { format!("{} in use right now, by everything that belongs to Interust. It changes every few seconds.", mb(sum)) };
                title(&mut b, "Memory", &sub);
                b.y += k(6.0);
                let w = b.w.min(k(720.0));
                let (nw, name_w) = (k(70.0), k(300.0).min((w - k(70.0) - k(36.0)) * 0.6));
                let most = l.first().map_or(1, |x| x.1).max(1) as f32;
                for (what, bytes, n) in &l {
                    let (a, c) = part(what);
                    let a = if *n > 1 { format!("{a} ({n})") } else { a.to_string() };
                    let y = b.y + k(9.0);
                    let small = style(12.0 * s).wrap();
                    let ch = paint::measure(c, small, name_w).1.ceil();
                    b.put(R::new(b.x, y, name_w, k(19.0)), K::Text(a, style(14.0 * s), t.text), Act::None);
                    b.put(R::new(b.x, y + k(21.0), name_w, ch), K::Text(c.into(), small, t.muted), Act::None);
                    let h = k(21.0) + ch;
                    let (bx, bw) = (b.x + name_w + k(18.0), w - name_w - nw - k(36.0));
                    b.put(R::new(bx, y + (h - k(8.0)) / 2.0, (bw * *bytes as f32 / most).max(2.0), k(8.0)), K::Bar([0.0, 4.0 * s, 4.0 * s, 0.0]), Act::None);
                    b.put(R::new(b.x + w - nw, y, nw, h), K::Text(mb(*bytes), style(14.0 * s).right(), t.text), Act::None);
                    b.y = y + h + k(9.0);
                }
                b.y += k(28.0);
                let x = b.button(b.x, b.y, if self.done.is_some() { "Done" } else { "Free memory now" }, self.done.is_none(), if self.done.is_some() { Act::None } else { Act::Once(json!({"c": "cleanup_now"})) });
                b.button(x, b.y, "Extensions", true, Act::Send(json!({"c": "panel", "name": "extensions"})));
                b.y += k(36.0);
            }
            "stats" => {
                title(&mut b, "Download statistics", "Kept only on this computer. Incognito downloads are not counted.");
                self.build_stats(&mut b, &t, k, &empty);
            }
            "extensions" if !self.data.is_null() => self.build_extensions(&mut b, &t, k, &title),
            "settings" if !self.data.is_null() => settings::settings(&mut b, &t, &self.data["s"], self.data["restart"] == true, self.data["default"].as_bool(), &self.up, &self.done),
            "setup" if !self.data.is_null() => settings::setup(&mut b, &t, &self.data["s"], self.w, self.hh),
            _ => {}
        }
        // (a slider that is held stays where the mouse is)
        if let Some((g, v)) = self.slide {
            for e in &mut b.v {
                if let K::Slider(h, now) = &mut e.k {
                    if *h == g {
                        *now = v;
                    }
                }
            }
        }
        self.all = b.y + k(28.0);
        self.els = b.v;
    }

    fn build_downloads(&self, b: &mut Build, t: &Theme, k: impl Fn(f32) -> f32, title: &dyn Fn(&mut Build, &str, &str), empty: &dyn Fn(&mut Build, &str)) {
        let s = self.s;
        let dir = self.cfg["dir"].as_str().unwrap_or("");
        title(b, "Downloads", &format!("New files are saved in {}.", if dir.is_empty() { "your Downloads folder" } else { dir }));
        let send = |v: Value| Act::Send(v);
        let btn = |t: &str| K::Btn(t.into(), true);
        let l = self.data.as_array();
        let any = l.is_some_and(|l| !l.is_empty());
        let mut v = vec![
            (K::Pri("Add links\u{2026}".into(), true), send(json!({"c": "panel", "name": "links"}))),
            (K::Btn("Pause all".into(), any), send(json!({"c": "dl_all", "a": "pause"}))),
            (K::Btn("Resume all".into(), any), send(json!({"c": "dl_all", "a": "resume"}))),
            (K::Btn("Clear list".into(), any), send(json!({"c": "dl_clear"}))),
            (btn("Statistics"), send(json!({"c": "panel", "name": "stats"}))),
        ];
        if !dir.is_empty() {
            v.push((btn("Use default"), send(json!({"c": "dl_dir_reset"}))));
        }
        v.push((btn("Change folder\u{2026}"), send(json!({"c": "dl_dir_pick"}))));
        b.flow(v, 36.0);
        b.y += k(8.0);
        let after = self.cfg["after"].as_u64().unwrap_or(0) as usize;
        let what = ["Do nothing", "Close Interust", "Shut down the computer"];
        let menu = what.iter().enumerate().map(|(i, w)| json!([w, {"c": "dl_after", "v": i}, i == after])).collect();
        b.flow(vec![(K::Text("When everything finishes".into(), style(12.0 * s), t.muted), Act::None), (K::Select(what[after.min(2)].into(), true), Act::Menu(menu))], 36.0);
        b.y += k(12.0);
        for x in l.into_iter().flatten() {
            let r = R::new(b.x, b.y, b.w, k(54.0));
            let mut bx = r.right() - k(6.0);
            let mut buttons = Vec::new();
            for (label, cmd) in native::card_buttons(x).into_iter().rev() {
                let w = (paint::width(label, style(12.0 * s)) + 18.0 * s).ceil();
                bx -= w;
                buttons.push((R::new(bx, r.y + k(12.0), w, k(28.0)), K::CardBtn(label.into()), Act::Send(cmd)));
            }
            let (name, note) = (x["name"].as_str().unwrap_or(""), x["note"].as_str().unwrap_or(""));
            b.v.push(El { r, k: K::Card(x.clone(), bx), act: Act::None, mid: Value::Null, ctx: native::card_ctx(x), tip: if note.is_empty() { name.into() } else { format!("{name}\n{note}") } });
            for (r, k, a) in buttons.into_iter().rev() {
                b.put(r, k, a);
            }
            b.y += r.h + k(8.0);
        }
        if l.is_some() && !any {
            empty(b, "No downloads yet.");
        }
    }

    /// New numbers for downloads that are all in the list already: only they are painted. False: more has changed.
    fn patch(&mut self, new: &Value) -> bool {
        let (Some(a), Some(b)) = (self.data.as_array(), new.as_array()) else { return false };
        // what decides about the buttons and the menu
        let same = |x: &Value, y: &Value| ["id", "state", "can_resume", "new_link", "engine", "limit", "free", "held", "limited", "stay", "later", "name", "note"].iter().all(|k| x[*k] == y[*k]);
        if a.len() != b.len() || !a.iter().zip(b).all(|(x, y)| same(x, y)) {
            return false;
        }
        let mut l = b.iter();
        for e in &mut self.els {
            let K::Card(x, _) = &mut e.k else { continue };
            let Some(y) = l.next() else { break };
            if x != y {
                *x = y.clone();
                let r = R::new(e.r.x, e.r.y - self.scroll, e.r.w, e.r.h).rect();
                let _ = unsafe { InvalidateRect(self.h, Some(&r), false) };
            }
        }
        self.data = new.clone();
        true
    }

    fn build_links(&self, b: &mut Build, t: &Theme, k: impl Fn(f32) -> f32, title: &dyn Fn(&mut Build, &str, &str), find: &str) {
        let (s, l) = (self.s, &self.links);
        let host = crate::host_of(&l.page);
        let sub = if l.page.is_empty() {
            "Paste links below, or right-click an empty part of a web page and choose \u{201c}Download links on this page\u{201d}.".to_string()
        } else {
            format!("{} found on {}. You can paste more below.", if l.images { "Pictures" } else { "Links" }, host.trim_start_matches("www."))
        };
        title(b, "Download many links", &sub);
        b.put(R::new(b.x, b.y, b.w, k(96.0)), K::Edit(1, self.links_say.into()), Act::Focus(1));
        b.y += k(96.0 + 10.0);
        let act = |a: Links| Act::Links(a);
        let mut v = vec![(K::Btn("Add to list".into(), true), act(Links::Add))];
        let n = l.ticked();
        if !l.items.is_empty() {
            v.push((K::Pri(format!("Download {n}"), n > 0), act(Links::Go(false))));
            v.push((K::Btn("Download later".into(), n > 0), act(Links::Go(true))));
            v.push((K::Btn("Empty the list".into(), true), act(Links::Empty)));
        }
        b.flow(v, 36.0);
        if l.items.is_empty() {
            return;
        }
        let tip = match self.cfg["from"].as_i64() {
            Some(m) => format!("Starts at {:02}:{:02} (change it in Settings)", m / 60, m % 60),
            None => "Waits until you press Start now".into(),
        };
        if let Some(e) = b.v.iter_mut().find(|e| e.act == Act::Links(Links::Go(true))) {
            e.tip = tip;
        }
        b.y += k(14.0);
        let mut v = vec![(K::Chip(format!("All {}", l.items.len()), l.kind.is_none()), act(Links::Kind(None)))];
        for (kind, n) in l.kinds() {
            v.push((K::Chip(format!("{kind} {n}"), l.kind == Some(kind)), act(Links::Kind(Some(kind)))));
        }
        b.flow(v, 30.0);
        b.y += k(8.0);
        b.flow(vec![(K::Edit(0, "Search in the list".into()), Act::Focus(0)), (K::Btn("Tick all shown".into(), true), act(Links::All(true))), (K::Btn("Untick all shown".into(), true), act(Links::All(false)))], 36.0);
        b.y += k(10.0);
        let shown = l.shown(find);
        if shown.is_empty() {
            b.y += k(20.0);
            b.text("Nothing found.", style(14.0).center(), t.muted, 20.0);
        }
        for i in shown {
            let x = &l.items[i];
            let kind = if x.hint == "image" && x.width > 0 && x.width < 9999 { format!("{} {}px", x.kind, x.width) } else { x.kind.to_string() };
            let r = R::new(b.x, b.y, b.w, (31.0 * s).round());
            b.v.push(El { r, k: K::Link(x.on, if x.text.is_empty() { &x.name } else { &x.text }.clone(), x.url.clone(), kind), act: act(Links::Tick(i)), mid: Value::Null, ctx: Vec::new(), tip: x.url.clone() });
            b.y += r.h;
        }
    }

    fn build_extensions(&self, b: &mut Build, t: &Theme, k: impl Fn(f32) -> f32, title: &dyn Fn(&mut Build, &str, &str)) {
        let send = |v: Value| Act::Send(v);
        let btn = |t: &str| K::Btn(t.into(), true);
        let head = |b: &mut Build, a: &str| b.text(a, style(16.0).semi(), t.text, 4.0);
        let none = |b: &mut Build, a: &str| {
            b.y += k(18.0);
            b.text(a, style(13.0), t.muted, 18.0);
        };
        title(b, "Extensions", "Extensions are scripts and style sheets that change how websites look or work. Turning one off takes effect after you reload the page.");
        b.y += k(6.0);
        head(b, "Chrome Web Store");
        b.text("Open an extension in the store and press \u{201c}Add to Interust\u{201d}, or paste its link here. Not every Chrome extension works: there are no toolbar icons, so use Open for an extension\u{2019}s own page.", style(13.0), t.muted, 12.0);
        let busy = self.data["busy"] == true;
        let w = k(420.0).min(b.w);
        b.put(R::new(b.x, b.y, w, k(36.0)), K::Edit(STORE, "Store link or extension ID".into()), Act::Focus(STORE));
        // the buttons beside it, or below when there is no room
        let l = vec![(K::Btn(if busy { "Adding\u{2026}" } else { "Install" }.into(), !busy), if busy { Act::None } else { Act::Store }), (btn("Open Chrome Web Store"), send(json!({"c": "crx_store"})))];
        let (x, whole) = (b.x, b.w);
        if whole - w >= k(300.0) {
            (b.x, b.w) = (x + w + k(8.0), whole - w - k(8.0));
        } else {
            b.y += k(44.0);
        }
        b.flow(l, 36.0);
        (b.x, b.w) = (x, whole);
        b.y += k(10.0);
        let store = self.data["chrome"].as_array();
        for x in store.into_iter().flatten() {
            let id = x["id"].as_str().unwrap_or("");
            let open = (x["page"] == true && x["enabled"] == true).then(|| json!({"c": "crx_open", "id": id}));
            self.extension(b, x, id, open, "crx_toggle", "crx_remove");
        }
        if store.is_none_or(|l| l.is_empty()) {
            none(b, "No store extensions yet.");
        }
        b.y += k(26.0);
        head(b, "Scripts and styles");
        b.y += k(8.0);
        let l = [("Add folder\u{2026}", "ext_add_folder"), ("Add script or style file\u{2026}", "ext_add_file"), ("Open extensions folder", "ext_open_dir"), ("Reload list", "ext_reload")];
        b.flow(l.map(|(t, c)| (btn(t), send(json!({"c": c})))).into(), 36.0);
        b.y += k(10.0);
        let own = self.data["extensions"].as_array();
        for x in own.into_iter().flatten() {
            let what = match x["description"].as_str() {
                Some(d) if !d.is_empty() => d.to_string(),
                _ => x["matches"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            };
            self.extension(b, x, &what, None, "ext_toggle", "ext_remove");
        }
        if own.is_none_or(|l| l.is_empty()) {
            none(b, "No extensions installed.");
        }
    }
    /// One extension: its name and what is said about it, Open, a switch and an x.
    fn extension(&self, b: &mut Build, x: &Value, what: &str, open: Option<Value>, toggle: &str, remove: &str) {
        let k = |v: f32| (v * self.s).round();
        let (id, name, on) = (&x["id"], x["name"].as_str().unwrap_or(""), x["enabled"] == true);
        let r = R::new(b.x, b.y, b.w, k(56.0));
        let del = Act::Ask(format!("Remove {name}?"), json!({"c": remove, "id": id}));
        let mut end = r.right() - k(8.0) - k(25.0);
        let cross = R::new(end, r.y + k(15.0), k(25.0), k(25.0));
        end -= k(14.0) + k(42.0);
        let switch = R::new(end, r.y + k(16.0), k(42.0), k(24.0));
        let button = open.map(|c| {
            let w = paint::width("Open", style(13.0 * self.s)).ceil() + k(30.0);
            end -= k(14.0) + w;
            (R::new(end, r.y + k(11.0), w, k(34.0)), c)
        });
        let title = match x["version"].as_str() {
            Some(v) if !v.is_empty() => format!("{name}   v{v}"),
            _ => name.into(),
        };
        b.v.push(El { r, k: K::Ext(title, what.into(), end - k(14.0)), act: Act::None, mid: Value::Null, ctx: Vec::new(), tip: if what.is_empty() { name.into() } else { format!("{name}\n{what}") } });
        if let Some((r, c)) = button {
            b.put(r, K::Btn("Open".into(), true), Act::Send(c));
        }
        b.put(switch, K::Toggle(on), Act::Send(json!({"c": toggle, "id": id, "on": !on})));
        b.put(cross, K::X, del);
        if let Some(e) = b.v.last_mut() {
            e.tip = "Remove".into();
        }
        b.put(R::new(r.x, r.bottom(), r.w, self.s.max(1.0).round()), K::Line, Act::None);
        b.y += r.h + self.s.max(1.0).round();
    }

    fn build_stats(&self, b: &mut Build, t: &Theme, k: impl Fn(f32) -> f32, empty: &dyn Fn(&mut Build, &str)) {
        let (s, d) = (self.s, &self.data);
        if d.is_null() {
            return;
        }
        let sum = |v: &Value| (v["bytes"].as_u64().unwrap_or(0), v["files"].as_u64().unwrap_or(0));
        let (all, failed) = (sum(&d["all"]), d["failed"].as_u64().unwrap_or(0));
        if all.1 == 0 && failed == 0 {
            return empty(b, "Nothing downloaded yet.");
        }
        let days: Vec<(stats::Day, (u64, u64))> = stats::last_days(&crate::system::local_now().0, 14).into_iter().map(|x| { let v = sum(&d["days"][&x.key]); (x, v) }).collect();
        let today = days.last().map_or((0, 0), |x| x.1);
        let week = days.iter().rev().take(7).fold((0, 0), |a, x| (a.0 + x.1 .0, a.1 + x.1 .1));
        let mut lines = vec![
            ("Today", format!("{} in {}", size(today.0), files(today.1))),
            ("Last 7 days", format!("{} in {}", size(week.0), files(week.1))),
            ("In all", format!("{} in {}, since {}", size(all.0), files(all.1), stats::long_date(d["since"].as_str().unwrap_or("")))),
        ];
        let secs = d["secs"].as_f64().unwrap_or(0.0);
        if secs > 0.0 {
            lines.push(("Average speed", format!("{}/s", size((d["moved"].as_f64().unwrap_or(0.0) / secs).round() as u64))));
        }
        lines.push(("Finished", format!("{}% ({failed} failed)", (100.0 * all.1 as f64 / (all.1 + failed) as f64).round())));
        b.y += k(6.0);
        let first = lines.iter().map(|l| paint::width(l.0, style(14.0 * s))).fold(0.0, f32::max).ceil();
        for (a, v) in lines {
            b.put(R::new(b.x, b.y, first + 2.0, k(19.0)), K::Text(a.into(), style(14.0 * s), t.muted), Act::None);
            b.put(R::new(b.x + first + k(28.0), b.y, (b.w - first - k(28.0)).max(1.0), k(19.0)), K::Text(v, style(14.0 * s), t.text), Act::None);
            b.y += k(27.0);
        }
        b.y += k(18.0);
        // the chart
        let w = b.w.min(k(720.0));
        b.text("Downloaded each day, last 14 days", style(14.0).semi(), t.text, 22.0);
        let most = days.iter().map(|x| x.1 .0).max().unwrap_or(0).max(1) as f32;
        let (h, each) = (k(150.0), w / days.len() as f32);
        for (i, (x, v)) in days.iter().enumerate() {
            let r = R::new((b.x + i as f32 * each).round(), b.y, (each - 2.0 * s).round(), h);
            let high = if v.0 == 0 { 0.0 } else { (0.88 * v.0 as f32 / most).max(0.02) };
            b.put(r, K::Day(high, format!("{}: {}, {}", x.label, size(v.0), files(v.1))), Act::None);
            if i % 2 == 1 {
                let l = if i == 1 || x.day <= 2 { format!("{} {}", x.month, x.day) } else { x.day.to_string() };
                b.put(R::new(r.x - each * 0.4, b.y + h + k(6.0), r.w + each * 0.8, k(16.0)), K::Text(l, style(11.0 * s).center(), t.muted), Act::None);
            }
        }
        b.put(R::new(b.x, b.y + h, w, s.max(1.0).round()), K::Line, Act::None);
        b.y += h + k(50.0);
        // where from
        let mut sites: Vec<(String, (u64, u64))> = d["sites"].as_object().into_iter().flatten().map(|(n, v)| (n.clone(), sum(v))).collect();
        sites.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0.cmp(&b.0)));
        if let Some(most) = sites.first().map(|x| x.1 .0.max(1) as f32) {
            b.text("Websites", style(14.0).semi(), t.text, 12.0);
            let (n1, n2) = (k(90.0), k(80.0));
            let name = k(220.0).min((w - n1 - n2 - k(42.0)) * 0.6).max(k(60.0));
            for (n, v) in sites.into_iter().take(10) {
                let y = b.y + k(6.0);
                let h = k(18.0);
                b.put(R::new(b.x, y, name, h), K::Text(if n.is_empty() { "Unknown".into() } else { n }, style(13.0 * s), t.text), Act::None);
                let bw = (w - name - n1 - n2 - k(42.0)).max(2.0);
                b.put(R::new(b.x + name + k(14.0), y + (h - k(8.0)) / 2.0, (bw * v.0 as f32 / most).max(2.0), k(8.0)), K::Bar([0.0, 4.0 * s, 4.0 * s, 0.0]), Act::None);
                b.put(R::new(b.x + w - n2 - k(14.0) - n1, y, n1, h), K::Text(size(v.0), style(13.0 * s).right(), t.muted), Act::None);
                b.put(R::new(b.x + w - n2, y, n2, h), K::Text(files(v.1), style(13.0 * s).right(), t.muted), Act::None);
                b.y = y + h + k(6.0);
            }
        }
        b.y += k(26.0);
        b.button(b.x, b.y, "Clear statistics", true, Act::Ask("Clear the download statistics?".into(), json!({"c": "stats_clear"})));
        b.y += k(36.0);
    }

    // ---------------------------------------------------------------- where things are

    /// The x that closes the screen; it does not scroll.
    fn close_at(&self) -> R {
        let k = |v: f32| (v * self.s).round();
        if self.name == "setup" {
            return R::new(-1.0, -1.0, 0.0, 0.0); // it has none
        }
        R::new(self.w - k(60.0), k(22.0), k(34.0), k(34.0))
    }
    /// The place of the scroll bar, and of the handle in it.
    fn bar(&self) -> Option<(R, R)> {
        if self.all <= self.hh + 1.0 {
            return None;
        }
        let w = (12.0 * self.s).round();
        let track = R::new(self.w - w, 0.0, w, self.hh);
        let h = (self.hh * self.hh / self.all).max(34.0 * self.s).min(self.hh);
        let y = self.scroll / (self.all - self.hh) * (self.hh - h);
        Some((track, R::new(track.x, y, w, h)))
    }
    /// The last one, because the x of a line lies on it.
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let y = y + self.scroll;
        self.els.iter().rposition(|e| (e.act != Act::None || matches!(e.k, K::Day(..) | K::Card(..) | K::Ext(..))) && e.r.has(x, y))
    }

    fn draw(&self, c: &mut Canvas) {
        let (t, s) = (&self.t, self.s);
        if self.name != "setup" {
            c.fill(R::new(0.0, 0.0, self.w, s.max(1.0).round()), t.line);
        }
        let kbd = unsafe { GetFocus() } == self.h;
        for (i, e) in self.els.iter().enumerate() {
            let r = R::new(e.r.x, e.r.y - self.scroll, e.r.w, e.r.h);
            if !c.sees(r) {
                continue;
            }
            let hot = self.hot == Some(i);
            let at = kbd && self.at == Some(i);
            match &e.k {
                K::Text(x, st, col) => c.text(x, r, *st, *col),
                K::Btn(x, on) => {
                    c.round(r, 8.0 * s, t.panel2);
                    c.frame(r, 8.0 * s, s, if (hot || at) && *on { t.acc } else { t.line }, None);
                    c.text(x, r, style(13.0 * s).center(), if *on { t.text } else { t.muted });
                }
                K::Pri(x, on) => {
                    c.round(r, 8.0 * s, if *on { t.acc } else { t.panel2 });
                    if hot && *on || at {
                        c.frame(r, 8.0 * s, s, t.text, None);
                    }
                    c.text(x, r, style(13.0 * s).semi().center(), if *on { t.acct } else { t.muted });
                }
                K::Select(x, on) => {
                    c.round(r, 8.0 * s, t.panel2);
                    c.frame(r, 8.0 * s, s, if (hot || at) && *on { t.acc } else { t.line }, None);
                    c.text(x, R::new(r.x + 14.0 * s, r.y, r.w - 34.0 * s, r.h), style(13.0 * s), if *on { t.text } else { t.muted });
                    c.icon(OPEN, R::new(r.right() - 28.0 * s, r.y + (r.h - 20.0 * s) / 2.0, 20.0 * s, 20.0 * s), t.muted, None);
                }
                K::Chip(x, on) => {
                    if *on {
                        c.round(r, 15.0 * s, t.panel2);
                    }
                    c.frame(r, 15.0 * s, s, if *on || at { t.acc } else { t.line }, None);
                    c.text(x, r, style(12.0 * s).center(), if *on || hot { t.text } else { t.muted });
                }
                K::Toggle(on) => {
                    let h = r.h / 2.0;
                    c.round(r, h, if *on { t.acc } else { t.panel2 });
                    if at {
                        c.frame(r, h, 2.0 * s, t.text, None);
                    } else if !on {
                        c.frame(r, h, s, if hot { t.muted } else { t.line }, None);
                    }
                    let d = 16.0 * s;
                    let x = if *on { r.right() - 4.0 * s - d } else { r.x + 4.0 * s };
                    c.round(R::new(x, r.y + (r.h - d) / 2.0, d, d), d / 2.0, if *on { t.acct } else { t.muted });
                }
                K::Slider(g, v) => {
                    let (track, x) = slider(r, g.part(*v), s);
                    c.round(track, 3.0 * s, t.panel2);
                    c.round(R::new(track.x, track.y, x - track.x, track.h), 3.0 * s, t.acc);
                    let held = self.slide.is_some_and(|x| x.0 == *g);
                    let mut knob = |d: f32, col: Rgb| c.round(R::new(x - d * s, r.y + r.h / 2.0 - d * s, 2.0 * d * s, 2.0 * d * s), d * s, col);
                    if held || at {
                        knob(13.0, mix(t.panel, t.acc, 0.3));
                    }
                    let big = if hot || held { 1.0 } else { 0.0 };
                    knob(10.0 + big, t.acc);
                    knob(9.0 + big, t.panel);
                    knob(7.0 + big, t.acc);
                    c.text(&g.say(*v), r, style(13.0 * s).semi().right(), t.acc);
                }
                K::Dot(i, on) => {
                    let p = PRESETS[*i];
                    let col = |x: &str| paint::hex(x).unwrap_or_default();
                    let round = r.w / 2.0;
                    c.round(r, round, if hot || at { t.text } else if *on { t.acc } else { t.line });
                    let b = r.inset(2.0 * s);
                    c.round(b, b.w / 2.0, col(p.1));
                    c.icon(QUARTER, b, col(p.3), None);
                }
                K::Preset(i, on) => {
                    let p = PRESETS[*i];
                    let col = |x: &str| paint::hex(x).unwrap_or_default();
                    let round = 12.0 * s;
                    c.round(r, round, t.panel);
                    let b = r.inset(1.0 * s);
                    let top = R::new(b.x, b.y, b.w, 71.0 * s);
                    c.round4(top, [round, round, 0.0, 0.0], col(p.1), 1.0);
                    for (n, (w, x, a)) in [(1.0, p.3, 1.0), (0.75, p.2, 0.75), (0.5, p.2, 0.35)].into_iter().enumerate() {
                        c.round4(R::new(r.x + 14.0 * s, r.y + (14.0 + 14.0 * n as f32) * s, (r.w - 28.0 * s) * w, 7.0 * s), [3.5 * s; 4], col(x), a);
                    }
                    c.text(p.0, R::new(r.x + 14.0 * s, top.bottom(), r.w - 28.0 * s, r.bottom() - top.bottom() - 2.0 * s), style(13.0 * s), t.text);
                    c.frame(r, round, 2.0 * s, if *on { t.acc } else if hot || at { t.muted } else { t.line }, None);
                    if at && *on {
                        c.frame(r.inset(-3.0 * s), round + 3.0 * s, 1.0 * s, t.acc, None);
                    }
                }
                K::Color(x) => {
                    c.round(r, 6.0 * s, *x);
                    c.frame(r, 6.0 * s, s, if hot || at { t.acc } else { t.muted }, None);
                }
                K::Note => {
                    let red = native::red(t);
                    c.round(r, 10.0 * s, mix(t.panel, red, 0.13));
                    c.frame(r, 10.0 * s, s, mix(t.panel, red, 0.4), None);
                }
                K::Edit(n, _) => {
                    let round = if *n != PASTE { 8.0 } else { 10.0 } * s;
                    c.round(r, round, t.panel2);
                    c.frame(r, round, s, if unsafe { GetFocus() } == self.edits[*n] { t.acc } else { t.line }, None);
                }
                K::Card(x, end) => native::draw_card(c, r, *end, x, self.cfg["from"].as_i64(), t, s, self.unk),
                K::CardBtn(x) => {
                    if hot || at {
                        c.round(r, 7.0 * s, t.line);
                    }
                    if at {
                        c.frame(r, 7.0 * s, s, t.acc, None);
                    }
                    c.text(x, r, style(12.0 * s).center(), t.text);
                }
                K::Link(on, text, url, kind) => {
                    if hot || at {
                        c.round(r, 8.0 * s, t.panel2);
                    }
                    if at {
                        c.frame(r, 8.0 * s, s, t.acc, None);
                    }
                    let k = |v: f32| (v * s).round();
                    let tick = R::new(r.x + k(9.0), r.y + ((r.h - k(16.0)) / 2.0).round(), k(16.0), k(16.0));
                    if *on {
                        c.round(tick, 4.0 * s, t.acc);
                        c.icon(TICK, tick.inset(k(1.0)), t.acct, Some(3.2));
                    } else {
                        c.frame(tick, 4.0 * s, 1.4 * s, t.muted, None);
                    }
                    // two parts for the text, three for the address, and the kind at the end
                    let (x, kw) = (tick.right() + k(12.0), k(110.0));
                    let room = (r.right() - k(8.0) - kw - k(20.0) - x).max(2.0);
                    let tw = (room * 0.4).round();
                    c.text(text, R::new(x, r.y, tw, r.h), style(13.0 * s), t.text);
                    c.text(url, R::new(x + tw + k(10.0), r.y, room - tw, r.h), style(12.0 * s), t.muted);
                    c.text(kind, R::new(r.right() - k(8.0) - kw, r.y, kw, r.h), style(12.0 * s), t.muted);
                }
                K::Row { title, sub, right } => {
                    let on_x = self.hot == Some(i + 1);
                    if hot || on_x || at {
                        c.round(r, 9.0 * s, t.panel2);
                    }
                    if at {
                        c.frame(r, 9.0 * s, s, t.acc, None);
                    }
                    let rw = if right.is_empty() { 0.0 } else { paint::width(right, style(11.0 * s)).ceil() + 2.0 };
                    let end = r.right() - (44.0 * s).round();
                    let tw = (end - rw - (if rw > 0.0 { 12.0 * s } else { 0.0 }) - r.x - 8.0 * s).max(1.0);
                    c.text(title, R::new(r.x + 8.0 * s, r.y + 9.0 * s, tw, 20.0 * s), style(14.0 * s), t.text);
                    c.text(sub, R::new(r.x + 8.0 * s, r.y + 29.0 * s, tw, 17.0 * s), style(12.0 * s), t.muted);
                    c.text(right, R::new(end - rw, r.y, rw, r.h), style(11.0 * s), t.muted);
                }
                K::Folder(name, many, open) => {
                    if hot || at || self.hot == Some(i + 1) {
                        c.round(r, 9.0 * s, t.panel2);
                    }
                    if at {
                        c.frame(r, 9.0 * s, s, t.acc, None);
                    }
                    c.icon(if *open { OPEN } else { RIGHT }, R::new(r.x + 4.0 * s, r.y + (r.h - 20.0 * s) / 2.0, 20.0 * s, 20.0 * s), t.muted, None);
                    let n = stats::thousands(*many as u64);
                    let nw = paint::width(&n, style(12.0 * s)).ceil() + 2.0;
                    let end = r.right() - (44.0 * s).round();
                    c.text(name, R::new(r.x + 30.0 * s, r.y, (end - nw - 42.0 * s - r.x).max(1.0), r.h), style(14.0 * s).semi(), t.text);
                    c.text(&n, R::new(end - nw, r.y, nw, r.h), style(12.0 * s), t.muted);
                }
                K::Ext(name, what, end) => {
                    let w = (end - r.x).max(1.0);
                    c.text(name, R::new(r.x, r.y + 9.0 * s, w, 20.0 * s), style(14.0 * s), t.text);
                    c.text(what, R::new(r.x, r.y + 29.0 * s, w, 17.0 * s), style(12.0 * s), t.muted);
                }
                K::X => {
                    if hot || at {
                        c.round(r, 6.0 * s, mix(t.panel2, t.text, 0.12));
                    }
                    if at {
                        c.frame(r, 6.0 * s, s, t.acc, None);
                    }
                    c.icon(CROSS, r.inset(5.0 * s), if hot { t.text } else { t.muted }, Some(2.4));
                }
                K::Bar(round) => c.round4(r, *round, t.acc, 1.0),
                K::Line => c.fill(r, t.line),
                K::Day(high, _) => {
                    if hot {
                        c.round4(r, [4.0 * s, 4.0 * s, 0.0, 0.0], t.panel2, 1.0);
                    }
                    if *high > 0.0 {
                        let (w, h) = ((r.w * 0.6).min(24.0 * s).round(), (r.h * high).round());
                        c.round4(R::new((r.x + (r.w - w) / 2.0).round(), r.bottom() - h, w, h), [4.0 * s, 4.0 * s, 0.0, 0.0], t.acc, 1.0);
                    }
                }
            }
        }
        // what the day under the mouse says
        if let Some((e, K::Day(high, x))) = self.hot.and_then(|i| self.els.get(i)).map(|e| (e, &e.k)) {
            let w = paint::width(x, style(12.0 * s)).ceil() + 22.0 * s;
            let (left, right) = (36.0 * s, (self.w - 72.0 * s).max(36.0 * s + w));
            let r = R::new((e.r.x + e.r.w / 2.0 - w / 2.0).clamp(left, right - w), e.r.bottom() - e.r.h * high - self.scroll - 34.0 * s, w, 28.0 * s);
            c.round(r, 8.0 * s, t.bg);
            c.frame(r, 8.0 * s, s, t.line, None);
            c.text(x, r, style(12.0 * s).center(), t.text);
        }
        let x = self.close_at();
        if x.w > 0.0 {
            c.round(x, x.w / 2.0, if self.hot_x { mix(t.panel2, t.text, 0.12) } else { t.panel2 });
            c.icon(CROSS, x.inset(8.0 * s), if self.hot_x { t.text } else { t.muted }, Some(2.0));
        }
        if let Some((_, h)) = self.bar() {
            c.round(h.inset(3.0 * s), 3.0 * s, mix(t.panel, t.text, if self.held.is_some() || self.hot_bar { 0.42 } else { 0.24 }));
        }
    }

    // ---------------------------------------------------------------- the keyboard

    /// What the right mouse button offers. (For websites it is put together only now: 500 lines are many.)
    fn ctx(&self, i: usize) -> Vec<Value> {
        let e = &self.els[i];
        let (K::Row { .. }, Act::Send(open), Some(Act::Send(del))) = (&e.k, &e.act, self.els.get(i + 1).map(|x| &x.act)) else { return e.ctx.clone() };
        let url = &open["url"];
        let mut v = vec![json!(["Open in new tab", {"c": "open_tab", "url": url}]), json!(["Open in incognito tab", {"c": "open_tab", "url": url, "incog": true}]), json!("-")];
        let folders = self.data["folders"].as_array().map(Vec::as_slice).unwrap_or_default();
        if !folders.is_empty() {
            let at = self.data["list"].as_array().into_iter().flatten().find(|h| h["url"] == *url).and_then(|h| h["folder"].as_str()).unwrap_or("");
            let to = |n: &str, folder: &str| json!([n, {"c": "bookmark_move", "url": url, "folder": folder}, folder == at]);
            let mut l = vec![to("No folder", "")];
            l.extend(folders.iter().take(25).filter_map(|x| x[0].as_str()).map(|x| to(x, x)));
            v.push(json!(["Move to", l]));
        }
        v.push(json!(["Delete", del]));
        v
    }

    /// To the next thing that can be pressed; `rows`: only lines of a list.
    fn step(&mut self, back: bool, rows: bool) -> bool {
        let ok = |e: &El| e.works() && (!rows || matches!(e.k, K::Row { .. } | K::Folder(..) | K::Link(..)));
        let n = self.els.len();
        let to = match (self.at, back) {
            (Some(a), true) => (0..a.min(n)).rev().find(|i| ok(&self.els[*i])),
            (Some(a), false) => (a + 1..n).find(|i| ok(&self.els[*i])),
            (None, true) => (0..n).rev().find(|i| ok(&self.els[*i])),
            (None, false) => (0..n).find(|i| ok(&self.els[*i])),
        };
        if to.is_some() {
            self.at = to;
        }
        if let Some(r) = to.map(|i| self.els[i].r) {
            let edge = 12.0 * self.s;
            if r.y - edge < self.scroll {
                self.scroll = r.y - edge;
            } else if r.bottom() + edge > self.scroll + self.hh {
                self.scroll = r.bottom() + edge - self.hh;
            }
        }
        to.is_some()
    }
}

/// The line of a slider, and where its knob is.
fn slider(r: R, part: f32, s: f32) -> (R, f32) {
    let track = R::new(r.x, r.y + (r.h - 6.0 * s) / 2.0, 240.0 * s, 6.0 * s);
    (track, track.x + 9.0 * s + (track.w - 18.0 * s) * part)
}
/// Moves the slider that is held to the mouse; only that is painted.
fn slide_to(x: f32) {
    with(|n| {
        let Some((g, v)) = n.slide else { return };
        let Some(e) = n.els.iter_mut().find(|e| matches!(e.k, K::Slider(h, _) if h == g)) else { return };
        let to = g.at((x - e.r.x - 9.0 * n.s) / (222.0 * n.s));
        if to != v {
            n.slide = Some((g, to));
            e.k = K::Slider(g, to);
        }
        let r = R::new(e.r.x, e.r.y - n.scroll, e.r.w, e.r.h).inset(-3.0 * n.s).rect();
        let _ = unsafe { InvalidateRect(n.h, Some(&r), false) };
    });
}
/// The slider is let go: what it says is kept.
fn slide_end(take: bool) {
    let Some(Some((g, v))) = with(|n| n.slide.take()) else { return };
    if take && with(|n| n.data["s"][g.key].as_i64() != Some(v)) == Some(true) {
        act(settings::set(g.key, json!(v)));
    }
    refresh();
}

fn act(a: Act) {
    let send = |v: Value| {
        if let Some(s) = with(|n| n.send.clone()) {
            s(v.to_string());
        }
    };
    match a {
        Act::None => {}
        Act::Send(v) => send(v),
        Act::Close => {
            if let Some(n) = with(|n| n.name.clone()) {
                send(json!({"c": "panel", "name": n}));
            }
        }
        Act::Once(v) => {
            send(v.clone());
            if let Some(h) = with(|n| {
                n.done = Some(v);
                n.h
            }) {
                unsafe { SetTimer(h, DONE, DONE_MS, None) };
            }
            refresh();
        }
        Act::Slide(_) => {}
        Act::Color(k) => {
            let Some((me, mut v)) = with(|n| (n.me, n.data["s"]["theme"].clone())) else { return };
            let now = v[k].as_str().and_then(paint::hex).unwrap_or_default();
            if let Some(c) = crate::form::ask_color(me, now) {
                v[k] = json!(format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2));
                send(json!({"c": "set", "k": "theme", "v": v}));
            }
        }
        Act::Skip => {
            if let Some(v) = with(|n| (n.data["s"]["theme"] != n.was).then(|| n.was.clone())).flatten() {
                send(json!({"c": "set", "k": "theme", "v": v}));
            }
            send(json!({"c": "setup_done"}));
        }
        Act::Focus(i) => {
            if let Some(e) = with(|n| n.edits[i]) {
                unsafe {
                    let _ = SetFocus(e);
                }
            }
        }
        Act::Menu(items) => {
            // below its button
            let Some((h, p)) = with(|n| {
                let r = n.els.iter().find(|e| matches!(&e.act, Act::Menu(m) if *m == items)).map(|e| e.r).unwrap_or(R::new(0.0, 0.0, 0.0, 0.0));
                (n.h, POINT { x: r.x as i32, y: (r.bottom() - n.scroll + 4.0 * n.s) as i32 })
            }) else {
                return;
            };
            let mut p = p;
            let _ = unsafe { ClientToScreen(h, &mut p) };
            native::popup(items, Some(p), h);
        }
        Act::Links(l) => links_do(l),
        Act::Ask(what, cmd) => {
            let Some(me) = with(|n| n.me) else { return };
            let t: Vec<u16> = what.encode_utf16().chain([0]).collect();
            let yes = unsafe { MessageBoxW(me, windows::core::PCWSTR(t.as_ptr()), w!("Interust"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) } == IDYES;
            if yes {
                send(cmd);
            }
        }
        Act::Store => {
            let Some(e) = with(|n| n.edits[STORE]) else { return };
            let t = text_of(e);
            if t.trim().is_empty() {
                unsafe {
                    let _ = SetFocus(e);
                }
                return;
            }
            // (what is no link stays, so that it can be corrected)
            if crate::webstore::parse_id(&t).is_some() {
                write(e, "");
            }
            send(json!({"c": "crx_install", "q": t}));
        }
    }
}

fn links_do(l: Links) {
    let Some((edits, h)) = with(|n| (n.edits, n.h)) else { return };
    match l {
        Links::Add => {
            let text = text_of(edits[1]);
            let new = with(|n| {
                let new = n.links.add(&text);
                n.links_say = if new > 0 { LINKS_SAY } else { "No new links in that text. A link starts with https://" };
                new
            });
            unsafe {
                let _ = SetWindowTextW(edits[1], w!(""));
                if new > Some(0) {
                    // the whole new list is to be seen
                    let _ = SetWindowTextW(edits[0], w!(""));
                } else {
                    let _ = SetFocus(edits[1]);
                }
                let _ = InvalidateRect(edits[1], None, true);
            }
        }
        Links::Go(later) => {
            let v = with(|n| {
                let urls: Vec<Value> = n.links.items.iter().filter(|x| x.on).map(|x| json!([x.url, x.hint])).collect();
                let v = json!({"c": "grab_add", "later": later, "page": n.links.page, "urls": urls});
                (!urls.is_empty()).then(|| {
                    n.links = Default::default();
                    v
                })
            })
            .flatten();
            if let Some(v) = v {
                act(Act::Send(v));
            }
        }
        Links::Empty => {
            with(|n| (n.links, n.links_say) = (Default::default(), LINKS_SAY));
            unsafe {
                let _ = InvalidateRect(edits[1], None, true);
                let _ = SetFocus(edits[1]);
            }
        }
        Links::Kind(k) => drop(with(|n| n.links.kind = k)),
        Links::All(on) => {
            let find = text_of(edits[0]);
            with(|n| {
                for i in n.links.shown(&find) {
                    n.links.items[i].on = on;
                }
            });
        }
        Links::Tick(i) => drop(with(|n| {
            if let Some(x) = n.links.items.get_mut(i) {
                x.on = !x.on;
            }
        })),
    }
    let _ = h;
    refresh();
}

/// Keys that mean the same everywhere on a screen; `typing`: in which text box. True: done.
fn key(k: VIRTUAL_KEY, typing: Option<usize>) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    if native::key(k) {
        return true;
    }
    let Some((h, hh, s, listed)) = with(|n| (n.h, n.hh, n.s, matches!(n.name.as_str(), "history" | "bookmarks" | "links"))) else { return false };
    if typing == Some(1) && k == VK_RETURN && ctrl {
        act(Act::Links(Links::Add));
        return true;
    }
    if ctrl {
        return false;
    }
    if typing == Some(STORE) && k == VK_RETURN {
        act(Act::Store);
        return true;
    }
    if let Some(i) = typing.filter(|i| (KEY..=TO).contains(i)) {
        match k {
            VK_RETURN => {
                keep(i);
                return true;
            }
            // half an hour more or less
            VK_UP | VK_DOWN if i >= FROM => {
                if let Some((e, m)) = with(|n| n.edits[i]).and_then(|e| Some((e, values::minutes(&text_of(e))?))) {
                    write(e, &values::clock((m + if k == VK_UP { 30 } else { 1410 }) % 1440));
                    unsafe { SendMessageW(e, EM_SETSEL, WPARAM(0), LPARAM(-1)) };
                }
                return true;
            }
            _ => {}
        }
    }
    // the keyboard to what `at` says
    let go = || {
        place();
        match with(|n| n.at.and_then(|i| n.els.get(i)).map(|e| e.act.clone())).flatten() {
            Some(Act::Focus(i)) => {
                act(Act::Focus(i));
                if let Some(e) = with(|n| n.edits[i]).filter(|_| i != PASTE) {
                    unsafe { SendMessageW(e, EM_SETSEL, WPARAM(0), LPARAM(-1)) };
                }
            }
            _ => unsafe {
                let _ = SetFocus(h);
            },
        }
        place();
    };
    if let Some(t) = typing {
        with(|n| n.at = n.els.iter().position(|e| matches!(e.k, K::Edit(i, _) if i == t)));
    }
    match k {
        VK_TAB => {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            // round and round
            if with(|n| n.step(back, false)) != Some(true) {
                with(|n| {
                    n.at = None;
                    n.step(back, false)
                });
            }
            go();
        }
        // in the big box the other keys are for the text
        _ if typing == Some(1) => return false,
        VK_DOWN | VK_UP if listed => {
            let up = k == VK_UP;
            if up && typing.is_some() {
                return true;
            }
            if with(|n| n.step(up, true)) == Some(true) {
                go();
            } else if up {
                // above the list there is the search box
                with(|n| {
                    if let Some(i) = n.els.iter().position(|e| matches!(e.k, K::Edit(0, _))) {
                        n.at = Some(i);
                        n.scroll = n.scroll.min((n.els[i].r.y - 12.0 * n.s).max(0.0));
                    } else {
                        n.scroll = 0.0;
                    }
                });
                go();
            }
        }
        VK_LEFT | VK_RIGHT if typing.is_none() => {
            let v = with(|n| {
                let e = n.at.and_then(|i| n.els.get_mut(i))?;
                let K::Slider(g, v) = &mut e.k else { return None };
                let to = g.next(*v, k == VK_RIGHT);
                (std::mem::replace(v, to) != to).then_some((*g, to))
            })
            .flatten();
            if let Some((g, v)) = v {
                act(settings::set(g.key, json!(v)));
            }
        }
        VK_DOWN => scroll_by(60.0 * s),
        VK_UP => scroll_by(-60.0 * s),
        VK_NEXT => scroll_by(hh * 0.9),
        VK_PRIOR => scroll_by(-hh * 0.9),
        VK_END if typing.is_none() => scroll_by(1e9),
        VK_HOME if typing.is_none() => scroll_by(-1e9),
        VK_SPACE if typing.is_none() && with(|n| n.at.is_none()) == Some(true) => scroll_by(hh * 0.9),
        VK_RETURN | VK_SPACE if typing.is_none() => {
            let a = with(|n| n.at.and_then(|i| n.els.get(i)).filter(|e| e.works()).map(|e| e.act.clone())).flatten();
            act(a.unwrap_or(Act::None));
        }
        VK_DELETE if typing.is_none() => {
            // the x beside the line
            let a = with(|n| n.at.filter(|i| matches!(n.els.get(*i).map(|e| &e.k), Some(K::Row { .. } | K::Folder(..)))).and_then(|i| n.els.get(i + 1)).map(|e| e.act.clone())).flatten();
            act(a.unwrap_or(Act::None));
        }
        VK_RETURN => {}
        _ => return false,
    }
    true
}

unsafe extern "system" fn edit(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    let changed = || {
        if id == 0 && with(|n| matches!(n.name.as_str(), "history" | "bookmarks" | "passwords")) == Some(true) {
            // the browser looks, so that the whole list is there only once
            with(|n| (n.scroll, n.at) = (0.0, None));
            act(Act::Send(json!({"c": "find", "q": text_of(h)})));
        } else if id == 0 {
            refresh_from_top();
        } else if GetWindowTextLengthW(h) < 2 {
            let _ = InvalidateRect(h, None, true); // (what is said while it is empty)
        }
    };
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let k = VIRTUAL_KEY(w.0 as u16);
            if key(k, Some(id)) {
                return LRESULT(0);
            }
            if native::word_back(h, k) {
                changed();
                return LRESULT(0);
            }
        }
        WM_CHAR if [1, 9, 10, 27, 127].contains(&w.0) || (w.0 == 13 && id != PASTE) => {
            if w.0 == 1 {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            // a long text scrolls by itself, a short one leaves it to the screen
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let lines = SendMessageW(h, EM_GETLINECOUNT, WPARAM(0), LPARAM(0)).0 as f32;
            if id != PASTE || w.0 & 8 != 0 || lines * 15.0 * with(|n| n.s).unwrap_or(1.0) <= r.bottom as f32 {
                return SendMessageW(GetParent(h).unwrap_or_default(), m, w, l);
            }
            SendMessageW(h, EM_LINESCROLL, WPARAM(0), LPARAM(if (w.0 >> 16) as u16 as i16 > 0 { -3 } else { 3 }));
            return LRESULT(0);
        }
        WM_CONTEXTMENU => {
            native::edit_menu(h, 0, l);
            return LRESULT(0);
        }
        _ => {}
    }
    let r = DefSubclassProc(h, m, w, l);
    match m {
        WM_CHAR | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO => changed(),
        WM_KEYDOWN if w.0 as u16 == VK_DELETE.0 => changed(),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let _ = InvalidateRect(GetParent(h).unwrap_or_default(), None, false);
            let _ = InvalidateRect(h, None, true);
            if m == WM_KILLFOCUS {
                keep(id);
            }
        }
        WM_PAINT if GetWindowTextLengthW(h) == 0 => {
            let say = with(|n| n.els.iter().find_map(|e| if let K::Edit(i, t) = &e.k { (*i == id).then(|| t.clone()) } else { None }).map(|t| (t, n.t.muted, n.font))).flatten();
            if let Some((t, c, f)) = say {
                native::hint(h, &t, c, f);
            }
        }
        _ => {}
    }
    r
}
fn refresh_from_top() {
    with(|n| (n.scroll, n.at) = (0.0, None));
    refresh();
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
    let again = || {
        let _ = InvalidateRect(h, None, false);
    };
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST if native::at_edge(x_of(l), y_of(l)) => return LRESULT(HTTRANSPARENT as isize),
        WM_PAINT => {
            let back = with(|n| if n.name == "setup" { n.t.bg } else { n.t.panel }).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|n| n.draw(c));
            });
            return LRESULT(0);
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            again();
            return LRESULT(0);
        }
        WM_GETDLGCODE => return LRESULT(DLGC_WANTALLKEYS as isize),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if key(VIRTUAL_KEY(w.0 as u16), None) {
                return LRESULT(0);
            }
        }
        // whoever types wants to search, also far down in the list
        WM_CHAR if w.0 > 32 && w.0 != 127 => {
            let q = with(|n| n.els.iter().find(|e| matches!(e.k, K::Edit(0, _))).map(|e| (n.edits[0], (e.r.y - 12.0 * n.s).max(0.0)))).flatten();
            if let Some((q, y)) = q {
                with(|n| (n.scroll, n.at) = (n.scroll.min(y), None));
                place();
                let _ = SetFocus(q);
                SendMessageW(q, EM_SETSEL, WPARAM(0xFFFF), LPARAM(0xFFFF));
                SendMessageW(q, WM_CHAR, w, l);
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            match w.0 {
                TIP => {
                    let _ = KillTimer(h, TIP);
                    let t = with(|n| n.hot.and_then(|i| n.els.get(i)).map(|e| e.tip.clone())).flatten();
                    native::tip(&t.unwrap_or_default());
                }
                UNKNOWN => {
                    let l = with(|n| {
                        n.unk += 1;
                        n.els.iter().filter(|e| matches!(&e.k, K::Card(x, _) if x["state"] == "downloading" && x["total"].as_i64().unwrap_or(0) <= 0)).map(|e| R::new(e.r.x, e.r.y - n.scroll, e.r.w, e.r.h).rect()).collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                    if l.is_empty() {
                        let _ = KillTimer(h, UNKNOWN);
                    }
                    for r in l {
                        let _ = InvalidateRect(h, Some(&r), false);
                    }
                }
                _ => {
                    let _ = KillTimer(h, DONE);
                    with(|n| n.done = None);
                    refresh();
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let d = (w.0 >> 16) as u16 as i16 as f32 / 120.0;
            if w.0 & 8 != 0 {
                // with Ctrl: the zoom of the page, as everywhere
                let send = with(|n| {
                    let ok = n.zoomed.is_none_or(|z| z.elapsed().as_millis() > 90);
                    if ok {
                        n.zoomed = Some(Instant::now());
                    }
                    ok.then(|| n.send.clone())
                })
                .flatten();
                if let Some(s) = send {
                    s(json!({"c": "key", "k": if d > 0.0 { "zoomin" } else { "zoomout" }}).to_string());
                }
                return LRESULT(0);
            }
            let s = with(|n| n.s).unwrap_or(1.0);
            scroll_by(-d * 100.0 * s);
            // what is under the mouse now?
            let mut p = POINT { x: x_of(l), y: y_of(l) };
            let _ = ScreenToClient(h, &mut p);
            with(|n| {
                n.mouse = Some((p.x as f32, p.y as f32));
                n.hot = n.hit(p.x as f32, p.y as f32);
            });
            native::tip("");
            again();
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let gone = m == WM_MOUSELEAVE;
            let held = with(|n| {
                let from = n.held?;
                let (_, b) = n.bar()?;
                Some((y - from) / (n.hh - b.h).max(1.0) * (n.all - n.hh) - n.scroll)
            })
            .flatten();
            if !gone && with(|n| n.slide.is_some()) == Some(true) {
                slide_to(x);
                return LRESULT(0);
            }
            if let Some(d) = held.filter(|_| !gone) {
                scroll_by(d);
                return LRESULT(0);
            }
            if !gone {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            let new = with(|n| {
                let on_x = !gone && n.close_at().has(x, y);
                let bar = !gone && n.bar().is_some_and(|b| b.0.has(x, y));
                let hot = if gone || on_x || bar { None } else { n.hit(x, y) };
                n.mouse = (!gone && !on_x && !bar).then_some((x, y));
                let old = (n.hot, n.hot_x, n.hot_bar);
                (n.hot, n.hot_x, n.hot_bar) = (hot, on_x, bar);
                (old != (hot, on_x, bar)).then(|| (old.0 != hot, hot.and_then(|i| n.els.get(i)).is_some_and(|e| !e.tip.is_empty())))
            })
            .flatten();
            if let Some((other, tip)) = new {
                again();
                if other {
                    native::tip("");
                    if tip {
                        SetTimer(h, TIP, 600, None);
                    } else {
                        let _ = KillTimer(h, TIP);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            native::tip("");
            let _ = KillTimer(h, TIP);
            // beside the letters of a text box is in it too
            let edit = with(|n| n.hit(x, y).map(|i| n.els[i].act.clone())).flatten();
            if let Some(Act::Focus(i)) = edit {
                act(Act::Focus(i));
                return LRESULT(0);
            }
            let _ = SetFocus(h);
            // (looked up again: leaving a text box can have changed the screen)
            let g = with(|n| {
                let e = &n.els[n.hit(x, y).filter(|_| !n.close_at().has(x, y) && !n.bar().is_some_and(|b| b.0.has(x, y)))?];
                let K::Slider(g, v) = e.k else { return None };
                (x < e.r.x + 250.0 * n.s).then(|| {
                    n.slide = Some((g, v));
                    n.at = None;
                })
            })
            .flatten();
            if g.is_some() {
                SetCapture(h);
                slide_to(x);
                return LRESULT(0);
            }
            let page = with(|n| {
                if let Some((track, b)) = n.bar().filter(|b| b.0.has(x, y)) {
                    let _ = track;
                    if b.has(x, y) {
                        n.held = Some(y - b.y);
                        SetCapture(h);
                        return 0.0;
                    }
                    return if y < b.y { -n.hh * 0.9 } else { n.hh * 0.9 };
                }
                n.down_x = n.close_at().has(x, y);
                n.down = if n.down_x { None } else { n.hit(x, y).map(|i| n.els[i].act.clone()) };
                n.at = None;
                0.0
            })
            .unwrap_or(0.0);
            if page != 0.0 {
                scroll_by(page);
            }
            again();
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if with(|n| n.slide.is_some()) == Some(true) {
                slide_end(true);
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            let held = with(|n| n.held.take().is_some()) == Some(true);
            if held {
                let _ = ReleaseCapture();
                again();
                return LRESULT(0);
            }
            let a = with(|n| {
                if std::mem::take(&mut n.down_x) {
                    return if n.close_at().has(x, y) { Act::Close } else { Act::None };
                }
                match (n.down.take(), n.hit(x, y)) {
                    (Some(a), Some(b)) if a == n.els[b].act && n.els[b].works() => a,
                    _ => Act::None,
                }
            });
            act(a.unwrap_or(Act::None));
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with(|n| n.held = None);
            slide_end(false);
            return LRESULT(0);
        }
        WM_MBUTTONUP => {
            let v = with(|n| n.hit(x, y).map(|i| n.els[i].mid.clone())).flatten().unwrap_or(Value::Null);
            if !v.is_null() {
                act(Act::Send(v));
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            // on the x and the buttons too, it is the line or the file that is meant
            let v = with(|n| n.hit(x, y).and_then(|i| n.els[..=i].iter().rposition(|e| !matches!(e.k, K::X | K::CardBtn(_)))).map(|i| n.ctx(i))).flatten().unwrap_or_default();
            if !v.is_empty() {
                native::tip("");
                native::popup(v, None, h);
            }
            return LRESULT(0);
        }
        WM_SETCURSOR if x_of(l) as u32 == HTCLIENT => {
            let hand = with(|n| n.hot_x || n.hot.and_then(|i| n.els.get(i)).is_some_and(El::works)) == Some(true);
            let _ = SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).unwrap_or_default());
            return LRESULT(1);
        }
        WM_CTLCOLOREDIT => {
            if let Some((t, p, b)) = with(|n| (n.t.text, n.t.panel2, n.brush)) {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, paint::colorref(t));
                SetBkColor(dc, paint::colorref(p));
                return LRESULT(b.0 as isize);
            }
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

/// For the tests: where everything is.
#[allow(dead_code)]
pub fn dump() -> String {
    with(|n| {
        let mut o = format!("name {} all {} high {} scroll {} at {:?}\n", n.name, n.all, n.hh, n.scroll, n.at);
        let one = |k: &str, r: R, t: &str| format!("{k}\t{}\t{}\t{}\t{}\t{}\n", r.x, r.y - n.scroll, r.w, r.h, t.replace(['\n', '\t'], " "));
        o += &one("Close", n.close_at(), "");
        if let Some((_, b)) = n.bar() {
            o += &one("Handle", R::new(b.x, b.y + n.scroll, b.w, b.h), "");
        }
        for e in &n.els {
            let (k, t) = match &e.k {
                K::Text(t, ..) => ("Text", t.clone()),
                K::Btn(t, on) => (if *on { "Btn" } else { "BtnOff" }, t.clone()),
                K::Pri(t, on) => (if *on { "Pri" } else { "PriOff" }, t.clone()),
                K::Select(t, on) => (if *on { "Select" } else { "SelectOff" }, t.clone()),
                K::Toggle(on) => (if *on { "On" } else { "Off" }, e.act_key()),
                K::Slider(g, v) => ("Slider", format!("{} {}", g.key, g.say(*v))),
                K::Dot(i, on) | K::Preset(i, on) => (if *on { "ThemeOn" } else { "Theme" }, PRESETS[*i].0.into()),
                K::Color(c) => ("Color", format!("{} {c:?}", e.tip)),
                K::Note => ("Note", String::new()),
                K::Chip(t, on) => (if *on { "ChipOn" } else { "Chip" }, t.clone()),
                K::Edit(i, t) => (["Find", "Box", "Key", "Region", "From", "To", "Store"][*i], t.clone()),
                K::Card(x, _) => ("Card", format!("{} | {}", x["name"].as_str().unwrap_or(""), native::card_text(x, n.cfg["from"].as_i64()))),
                K::CardBtn(t) => ("CardBtn", t.clone()),
                K::Link(on, a, b, c) => (if *on { "LinkOn" } else { "Link" }, format!("{a} | {b} | {c}")),
                K::Row { title, sub, right } => ("Row", format!("{title} | {sub} | {right}")),
                K::Folder(n, m, on) => (if *on { "FolderOpen" } else { "Folder" }, format!("{n} | {m}")),
                K::X => ("X", String::new()),
                K::Ext(a, b, _) => ("Ext", format!("{a} | {b}")),
                K::Bar(_) => ("Bar", String::new()),
                K::Line => ("Line", String::new()),
                K::Day(h, t) => ("Day", format!("{h} {t}")),
            };
            o += &one(k, e.r, &t);
        }
        o
    })
    .unwrap_or_default()
}
