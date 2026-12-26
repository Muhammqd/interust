//! The toolbar, the bar of downloads and the home page, drawn by Interust itself. They used to be web
//! pages, which kept a whole web engine running even with no website open.
//!
//! The browser calls `call("state", ...)` when something changed,
//! and gets the same commands back (`{"c":"newtab"}` ...). So all that a button does is in main.rs.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_skia::Pixmap;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::form;
use crate::menu;
use crate::paint::{self, hex, mix, style, Canvas, Rgb, R};
use crate::pics;

const SHIELD: &str = "M12 2 4 5v6c0 5 3.4 9.7 8 11 4.6-1.3 8-6 8-11V5l-8-3z";
const TRANSLATE: &str = "M12.87 15.07l-2.54-2.51.03-.03C12.07 10.62 13.31 8.41 14.07 6H17V4h-7V2H8v2H1v2h11.17C11.5 7.92 10.44 9.75 9 11.35 8.07 10.32 7.3 9.19 6.69 8h-2c.73 1.63 1.73 3.17 2.98 4.56l-5.09 5.02L4 19l5-5 3.11 3.11.76-2.04zM18.5 10h-2L12 22h2l1.12-3h4.75L21 22h2l-4.5-12zm-2.62 7l1.62-4.33L19.12 17h-3.24z";
const DOTS: &str = "M10 6c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2zM10 12c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2zM10 18c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2z";
// The signs are drawn, not written: so they look the same whatever fonts there are.
const BACK: &str = "M19 12H5M11 6 5 12 11 18";
const FORWARD: &str = "M5 12H19M13 6 19 12 13 18";
const RELOAD: &str = "M17.65 6.35C16.2 4.9 14.21 4 12 4c-4.42 0-7.99 3.58-7.99 8s3.57 8 7.99 8c3.73 0 6.84-2.55 7.73-6h-2.08c-.82 2.33-3.04 4-5.65 4-3.31 0-6-2.69-6-6s2.69-6 6-6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35z";
const STAR: &str = "M12 17.27 18.18 21l-1.64-7.03L22 9.24l-7.19-.61L12 2 9.19 8.63 2 9.24l5.46 4.73L5.82 21z";
const UP: &str = "M6 15.5 12 8.5 18 15.5z";
const DOWN: &str = "M6 8.5 12 15.5 18 8.5z";
const SOUND: &str = "M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z";
const CROSS: &str = "M7 7 17 17M17 7 7 17";
const DASH: &str = "M6 12H18";
const SQUARE: &str = "M7 7H17V17H7Z";
const LINES: &str = "M5 5H19V19H5ZM5 9.7H19M5 14.3H19";
const PLUS: &str = "M12 5V19M5 12H19";
const GLASSES: &str = "M1.5 7.5H22.5V9.5H1.5ZM2 9h8.7v2.6c0 2.6-1.9 4.6-4.4 4.6S2 14.2 2 11.6zM13.3 9H22v2.6c0 2.6-1.9 4.6-4.3 4.6s-4.4-2-4.4-4.6z";
const OPEN: &str = "M7 9.5 12 14.5 17 9.5z";
const SHUT: &str = "M9.5 7 14.5 12 9.5 17z";
const MUTED: &str = "M11 5 6 9H3v6h3l5 4zM16 9.5l5 5M21 9.5l-5 5";

#[derive(Clone, Default, PartialEq)]
pub struct Theme {
    pub bg: Rgb,
    pub text: Rgb,
    pub acc: Rgb,
    pub acct: Rgb,
    pub panel: Rgb,
    pub panel2: Rgb,
    pub line: Rgb,
    pub muted: Rgb,
}
impl Theme {
    pub fn read(v: &Value) -> Theme {
        let g = |k: &str| v[k].as_str().and_then(hex).unwrap_or((128, 128, 128));
        Theme { bg: g("bg"), text: g("text"), acc: g("acc"), acct: g("acct"), panel: g("panel"), panel2: g("panel2"), line: g("line"), muted: g("muted") }
    }
}

/// The red of what went wrong, so that it can be read on the theme.
pub fn red(t: &Theme) -> Rgb {
    let light = t.bg.0 as u32 * 3 + t.bg.1 as u32 * 6 + t.bg.2 as u32 > 1280;
    if light { (0xc5, 0x22, 0x1f) } else { (0xf2, 0x8b, 0x82) }
}

/// How the window is filled just now; sizes in real pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    /// a page or F11 fills the screen
    pub full: bool,
    pub note: bool,
    pub mini: bool,
    pub menu: bool,
    pub setup: bool,
    pub shelf: bool,
    pub home: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Bar,
    Home,
    Shelf,
}

#[derive(Clone, PartialEq, Debug)]
enum What {
    Tab(usize),
    TabGroup(usize),
    TabClose(usize),
    Head(usize),
    HeadClose(usize),
    New,
    Incog,
    Min,
    Max,
    Close,
    /// a round button with a sign: its path, and whether it is a line
    Sign(&'static str, bool),
    Icon(&'static str),
    Shield,
    Star,
    Zoom,
    Vol,
    Slider,
    Dots,
    Mem,
    Url,
    Menu(&'static str, &'static str),
    Pin,
    PopOpen,
    PopAlways,
    UpdNow,
    UpdLater,
    Strip,
    Site(usize),
    /// the x of a site while the home page is changed
    Rm(usize),
    Add,
    Cust,
    WallSet,
    WallDel,
    Search,
    Card(usize),
    CardBtn(usize, String),
    More,
    ShelfClose,
    PowerStop,
    /// moves the window
    Drag,
}
struct Item {
    r: R,
    what: What,
    cmd: Value,
    tip: String,
    /// for the middle button
    mid: Value,
    ctx: Vec<Value>,
}

#[derive(Default, Clone)]
struct TabV {
    id: u64,
    title: String,
    letter: String,
    incog: bool,
    group: u64,
    asleep: bool,
    muted: bool,
}
#[derive(Default, Clone)]
struct GroupV {
    id: u64,
    name: String,
    color: Rgb,
    collapsed: bool,
    n: usize,
}
struct Site {
    name: String,
    url: String,
    pic: Option<Pixmap>,
    letter: String,
    color: Option<Rgb>,
}
#[derive(Default)]
struct Flags {
    active: u64,
    url: String,
    incog: bool,
    starred: bool,
    zoom: i64,
    vol: i64,
    vol_no: bool,
    shield: bool,
    restart: bool,
    panel: String,
    menu: bool,
    pinned: bool,
    can_pin: bool,
    dl_active: bool,
    after: i64,
    limit: u64,
    sched: bool,
    sched_from: i64,
    wallpaper: bool,
}

/// Things to do once nobody holds the state: they make Windows call us again.
enum Do {
    Send(Value),
    Menu(Vec<Value>, Option<menu::Ask>, POINT, HWND),
    Focus(HWND),
    Text(HWND, String),
    DragWindow,
    /// the box for a site of the home page; -1: a new one
    Form(i64),
}

struct Native {
    me: HWND,
    bar: HWND,
    home: HWND,
    shelf: HWND,
    url: HWND,
    q: HWND,
    tip: HWND,
    tip_text: String,
    send: Rc<dyn Fn(String)>,
    look: Look,
    t: Theme,
    tabs: Vec<TabV>,
    groups: Vec<GroupV>,
    f: Flags,
    mem: u64,
    items: [Vec<Item>; 3],
    hot: Option<(Part, What)>,
    down: Option<(Part, What)>,
    scroll: f32,
    scroll_max: f32,
    /// left and right end of the tab in front, also when it is out of sight
    front: (f32, f32),
    vol_open: bool,
    vol_drag: bool,
    vol_at: Instant,
    pop: Option<(Value, Instant, u64)>,
    upd: Option<(String, String)>,
    upd_later: String,
    fs_note: String,
    cards: Vec<Value>,
    cards_n: usize,
    power: Option<Instant>,
    sites: Vec<Site>,
    sites_raw: Value,
    wall: Option<pics::Raw>,
    wall_fit: Option<Pixmap>,
    /// the moving wallpaper
    film: Option<crate::film::Film>,
    dim: f32,
    home_scroll: f32,
    home_h: f32,
    /// "Customize" is on
    editing: bool,
    /// a site being dragged: which, where it was taken hold of, where the mouse is, and whether it has moved
    drag: Option<(usize, (f32, f32), (f32, f32), bool)>,
    /// what went wrong with a wallpaper
    home_err: String,
    /// how far a new one is
    home_note: String,
    font: HFONT,
    font_q: HFONT,
    brush: HBRUSH,
    brush_q: HBRUSH,
    leave: Option<Part>,
    /// the box that had the keyboard when another program came to the front
    was: HWND,
    unk: u32,
}
thread_local! {
    static N: RefCell<Option<Native>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Native) -> T) -> Option<T> {
    N.with(|n| n.try_borrow_mut().ok().and_then(|mut n| n.as_mut().map(f)))
}

pub fn x_of(l: LPARAM) -> i32 {
    (l.0 & 0xFFFF) as i16 as i32
}
pub fn y_of(l: LPARAM) -> i32 {
    ((l.0 >> 16) & 0xFFFF) as i16 as i32
}
fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
pub fn fs(b: f64) -> String {
    if b < 1e3 {
        format!("{} B", b.round())
    } else if b < 1e6 {
        format!("{} KB", (b / 1e3).round())
    } else if b < 1e9 {
        format!("{:.1} MB", b / 1e6)
    } else {
        format!("{:.2} GB", b / 1e9)
    }
}
fn left(s: f64) -> String {
    if s < 60.0 {
        format!("{} s left", s.round().max(1.0))
    } else if s < 3600.0 {
        format!("{} min left", (s / 60.0).round())
    } else {
        format!("{:.1} h left", s / 3600.0)
    }
}
fn host(u: &str) -> String {
    let h = crate::host_of(u);
    h.strip_prefix("www.").map(str::to_string).unwrap_or(h)
}

// ------------------------------------------------------------------ what the browser calls

fn register() {
    unsafe {
        let c = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(part_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("InterustPart"),
            ..Default::default()
        };
        RegisterClassW(&c);
    }
}

/// Makes the windows inside the browser's window. `send` gets the commands.
pub fn start(me: isize, send: impl Fn(String) + 'static) {
    register();
    let me = HWND(me as _);
    unsafe {
        let ins = GetModuleHandleW(None).unwrap_or_default();
        let part = |n: u8| CreateWindowExW(WINDOW_EX_STYLE(0), w!("InterustPart"), w!(""), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 10, 10, me, None, ins, Some(n as *const core::ffi::c_void)).unwrap_or_default();
        let (bar, home, shelf) = (part(1), part(2), part(3));
        let edit = |p: HWND, id: usize| {
            let e = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 10, 10, p, None, ins, None).unwrap_or_default();
            let _ = SetWindowSubclass(e, Some(edit_proc), id, 0);
            e
        };
        let (url, q) = (edit(bar, 1), edit(home, 2));
        let tip = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("InterustPart"), w!(""), WS_POPUP, 0, 0, 10, 10, me, None, ins, Some(4 as *const core::ffi::c_void)).unwrap_or_default();
        N.with(|n| {
            *n.borrow_mut() = Some(Native {
                me, bar, home, shelf, url, q, tip,
                tip_text: String::new(),
                send: Rc::new(send),
                look: Look { w: 0, h: 0, scale: 0.0, full: false, note: false, mini: false, menu: false, setup: false, shelf: false, home: false },
                t: Theme::default(), tabs: Vec::new(), groups: Vec::new(), f: Flags { zoom: 100, vol: 100, ..Default::default() },
                mem: 0, items: Default::default(), hot: None, down: None, scroll: 0.0, scroll_max: 0.0, front: (0.0, 0.0),
                vol_open: false, vol_drag: false, vol_at: Instant::now(), pop: None, upd: None, upd_later: String::new(), fs_note: String::new(),
                cards: Vec::new(), cards_n: 0, power: None, sites: Vec::new(), sites_raw: Value::Null, wall: None, wall_fit: None, film: None, dim: 0.3,
                home_scroll: 0.0, home_h: 0.0, editing: false, drag: None, home_err: String::new(), home_note: String::new(), font: HFONT::default(), font_q: HFONT::default(), brush: HBRUSH::default(), brush_q: HBRUSH::default(),
                leave: None, was: HWND::default(), unk: 0,
            })
        });
    }
}

/// What is new: `name` says of what.
pub fn call(name: &str, v: &Value) {
    let todo = with(|n| n.call(name, v)).unwrap_or_default();
    run(todo);
}

fn run(todo: Vec<Do>) {
    for d in todo {
        match d {
            Do::Send(v) => {
                let s = with(|n| n.send.clone());
                if let Some(s) = s {
                    s(v.to_string())
                }
            }
            Do::Menu(items, ask, at, back) => {
                hide_tip();
                let Some((bar, t, s, send)) = with(|n| (n.me, n.t.clone(), n.look.scale, n.send.clone())) else { continue };
                // the address box has its own commands
                let send: Rc<dyn Fn(String)> = Rc::new(move |m| {
                    if !edit_cmd(&m) {
                        send(m)
                    }
                });
                menu::open(bar, at, items, ask, &t, s, back, send);
            }
            Do::Focus(h) => unsafe {
                let _ = SetFocus(h);
            },
            Do::Text(h, s) => unsafe {
                if menu::text_of(h) != s {
                    let _ = SetWindowTextW(h, &HSTRING::from(s));
                }
            },
            Do::Form(i) => {
                hide_tip();
                let Some((me, t, s, send, site)) = with(|n| (n.me, n.t.clone(), n.look.scale, n.send.clone(), usize::try_from(i).map_or(Value::Null, |i| n.sites_raw[i].clone()))) else { continue };
                if i < 0 || !site.is_null() {
                    form::open(me, i, site, &t, s, send);
                }
            }
            Do::DragWindow => unsafe {
                let me = with(|n| n.me);
                if let Some(me) = me {
                    let _ = ReleaseCapture();
                    let _ = PostMessageW(me, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                }
            },
        }
    }
}

/// Room at the top that the parts here need, for the pages below. In real pixels.
pub fn top(l: &Look) -> i32 {
    let s = l.scale;
    (if l.note {
        38.0
    } else if l.full {
        0.0
    } else if l.mini {
        14.0
    } else if l.setup {
        42.0
    } else if l.menu {
        136.0
    } else {
        90.0
    } * s)
        .round() as i32
}
pub fn bottom(l: &Look) -> i32 {
    if l.shelf && !l.full && !l.setup {
        (60.0 * l.scale).round() as i32
    } else {
        0
    }
}

/// Puts the parts where they belong.
pub fn layout(l: Look) {
    let Some(old) = with(|n| {
        let old = n.look;
        n.look = l;
        if !l.home {
            n.leave_edit();
        }
        if old.scale != l.scale {
            unsafe {
                let _ = DeleteObject(n.font);
                let _ = DeleteObject(n.font_q);
            }
            n.font = paint::font(14.0 * l.scale);
            n.font_q = paint::font(17.0 * l.scale);
            n.sites_pics();
        }
        if !l.home {
            // nobody sees it: what it takes is given back
            n.wall_fit = None;
        }
        old
    }) else {
        return;
    };
    let Some((bar, home, shelf, url, q, f, fq)) = with(|n| (n.bar, n.home, n.shelf, n.url, n.q, n.font, n.font_q)) else { return };
    let (t, b) = (top(&l), bottom(&l));
    unsafe {
        if old.scale != l.scale {
            SendMessageW(url, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
            SendMessageW(q, WM_SETFONT, WPARAM(fq.0 as usize), LPARAM(1));
        }
        let put = |h: HWND, x: i32, y: i32, w: i32, hh: i32, on: bool| {
            let show = if on && w > 0 && hh > 0 { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            let _ = SetWindowPos(h, HWND_TOP, x, y, w.max(1), hh.max(1), SWP_NOACTIVATE | show);
        };
        put(home, 0, t, l.w, l.h - t - b, l.home && !l.setup);
        put(shelf, 0, l.h - b, l.w, b, b > 0);
        put(bar, 0, 0, l.w, t, t > 0);
    }
    refresh();
}

/// Works out again where everything is, and paints it.
fn refresh() {
    let Some(p) = with(|n| {
        n.arrange();
        n.edits()
    }) else {
        return;
    };
    unsafe {
        for (h, r, on) in p {
            let show = if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            let _ = SetWindowPos(h, None, r.x.round() as i32, r.y.round() as i32, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32, SWP_NOZORDER | SWP_NOACTIVATE | show);
            let _ = InvalidateRect(h, None, false);
        }
        if let Some((a, b, c)) = with(|n| (n.bar, n.home, n.shelf)) {
            for h in [a, b, c] {
                let _ = InvalidateRect(h, None, false);
            }
        }
    }
}

pub fn focus_url() {
    if let Some(h) = with(|n| n.url) {
        unsafe {
            let _ = SetFocus(h);
            SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
        }
    }
}
/// The keyboard to the search box of the home page.
pub fn focus_home() {
    if let Some(h) = with(|n| n.q) {
        unsafe {
            let _ = SetFocus(h);
        }
    }
}
/// Has the window itself the keyboard, and none of the things in it? If not, what is remembered is void.
pub fn nobody() -> bool {
    with(|n| {
        let yes = unsafe { GetFocus() } == n.me;
        if !yes {
            n.was = HWND::default();
        }
        yes
    })
    .unwrap_or(false)
}
/// To the box that had the keyboard before another program came to the front.
pub fn focus_again() -> bool {
    let h = with(|n| std::mem::take(&mut n.was)).unwrap_or_default();
    let ok = unsafe { !h.is_invalid() && IsWindowVisible(h).as_bool() };
    if ok {
        run(vec![Do::Focus(h)]);
    }
    ok
}
pub fn copy(s: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let t: Vec<u16> = s.encode_utf16().chain([0]).collect();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2) {
            let p = GlobalLock(m) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(13, windows::Win32::Foundation::HANDLE(m.0));
            }
        }
        let _ = CloseClipboard();
    }
}
/// Does the user type into the toolbar?
pub fn in_url() -> bool {
    with(|n| unsafe { GetFocus() == n.url }).unwrap_or(false)
}
pub fn clear_search() {
    if let Some(h) = with(|n| n.q) {
        run(vec![Do::Text(h, String::new())]);
    }
}

/// A new picture of the moving wallpaper is ready.
const FILM: u32 = WM_APP + 5;

/// A moving wallpaper for the home page. False: the file is not one.
pub fn film(file: &std::path::Path, dim: u8, play: bool) -> bool {
    let Some(h) = with(|n| n.home.0 as isize) else { return false };
    let f = crate::film::Film::start(file, move || unsafe {
        let _ = PostMessageW(HWND(h as _), FILM, WPARAM(0), LPARAM(0));
    });
    let ok = f.is_some();
    with(|n| {
        n.dim = dim as f32 / 100.0;
        (n.wall, n.wall_fit) = (None, None);
        n.film = f;
        n.film_look();
        if let Some(f) = &n.film {
            f.play(play);
        }
    });
    refresh();
    ok
}
pub fn film_play(on: bool) {
    with(|n| {
        if let Some(f) = &n.film {
            f.play(on);
        }
    });
}

/// The background of the home page. None: no wallpaper.
pub fn wallpaper(file: Option<&std::path::Path>, dim: u8) {
    let pic = file.and_then(pics::wallpaper);
    with(|n| {
        n.dim = dim as f32 / 100.0;
        n.film = None;
        n.wall = pic;
        n.wall_fit = None;
    });
    refresh();
}
pub fn dim(d: u8) {
    with(|n| {
        n.dim = d as f32 / 100.0;
        n.wall_fit = None;
    });
    refresh();
}

/// Grey words in an empty box.
pub fn hint(h: HWND, s: &str, c: Rgb, f: HFONT) {
    unsafe {
        let dc = GetDC(h);
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, paint::colorref(c));
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        r.left += 1;
        let mut t: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(dc, &mut t, &mut r, DT_SINGLELINE | DT_LEFT | DT_TOP | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
    }
}

// ------------------------------------------------------------------ state

impl Native {
    fn sc(&self, v: f32) -> f32 {
        v * self.look.scale
    }

    fn call(&mut self, name: &str, v: &Value) -> Vec<Do> {
        let mut out = Vec::new();
        match name {
            "state" => {
                self.read_state(v);
                let focus = unsafe { GetFocus() };
                if focus != self.url {
                    out.push(Do::Text(self.url, self.f.url.clone()));
                }
                if self.pop.as_ref().is_some_and(|p| p.2 != self.f.active) {
                    self.pop = None;
                }
            }
            "mem" => self.mem = v.as_u64().unwrap_or(0),
            "fs" => self.fs_note = v.as_str().map(|s| format!("{} is now full screen. Press Esc to leave.", if s.is_empty() { "This page" } else { s })).unwrap_or_default(),
            "blocked" => {
                self.pop = Some((v.clone(), Instant::now(), self.f.active));
                unsafe { SetTimer(self.bar, 2, 1000, None) };
            }
            "update" => {
                self.upd = (v["s"] == "ready").then(|| (v["v"].as_str().unwrap_or("").to_string(), v["n"].as_str().unwrap_or("").to_string()));
            }
            "dl" => {
                self.cards = v[0].as_array().cloned().unwrap_or_default();
                self.cards_n = v[1].as_u64().unwrap_or(0) as usize;
                if self.cards.iter().any(|c| c["state"] == "downloading" && c["total"].as_i64().unwrap_or(0) <= 0) {
                    unsafe { SetTimer(self.shelf, 4, 500, None) };
                }
            }
            "sites" => {
                if *v != self.sites_raw {
                    self.sites_raw = v.clone();
                    self.sites_pics();
                }
            }
            "home_err" => self.home_err = v.as_str().unwrap_or("").into(),
            "home_note" => self.home_note = v.as_str().unwrap_or("").into(),
            "ask" => {
                let g = v["g"].as_u64().unwrap_or(0);
                let old = self.groups.iter().find(|x| x.id == g).cloned();
                let ask = match old {
                    Some(o) => menu::Ask { title: "Rename group".into(), place: String::new(), value: o.name, button: "Rename".into(), cmd: json!({"c": "group_rename", "g": g}) },
                    None => menu::Ask { title: "Name of the new group".into(), place: "Group".into(), value: String::new(), button: "Create".into(), cmd: json!({"c": "group_new", "tab": v["tab"]}) },
                };
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                out.push(Do::Menu(Vec::new(), Some(ask), p, self.url));
            }
            _ => {}
        }
        // (the window is painted later, by Windows, when nothing else is to be done)
        self.arrange();
        unsafe {
            match name {
                "mem" => {
                    if let Some(i) = self.items[0].iter().find(|i| i.what == What::Mem) {
                        let _ = InvalidateRect(self.bar, Some(&i.r.rect()), false);
                    }
                }
                "dl" => {
                    let _ = InvalidateRect(self.shelf, None, false);
                }
                "sites" | "home_err" | "home_note" => {
                    let _ = InvalidateRect(self.home, None, false);
                }
                _ => {
                    for h in [self.bar, self.home, self.shelf] {
                        let _ = InvalidateRect(h, None, false);
                    }
                }
            }
        }
        if name != "mem" && name != "dl" {
            out.extend(self.edits_do());
        }
        out
    }

    fn read_state(&mut self, v: &Value) {
        let s = |x: &Value| x.as_str().unwrap_or("").to_string();
        let st = &v["settings"];
        self.t = Theme::read(&v["theme"]);
        unsafe {
            let _ = DeleteObject(self.brush);
            let _ = DeleteObject(self.brush_q);
            self.brush = CreateSolidBrush(paint::colorref(self.t.panel2));
            self.brush_q = CreateSolidBrush(paint::colorref(self.t.bg));
        }
        self.tabs = v["tabs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                let (title, url) = (s(&t["title"]), s(&t["url"]));
                let h = host(&url);
                TabV {
                    id: t["id"].as_u64().unwrap_or(0),
                    letter: { h.chars().next().unwrap_or('n').to_uppercase().collect() },
                    title: if !title.is_empty() { title } else if !h.is_empty() { h } else { "New Tab".into() },
                    incog: t["incog"] == true,
                    group: t["group"].as_u64().unwrap_or(0),
                    asleep: t["discarded"] == true,
                    muted: t["muted"] == true,
                }
            })
            .collect();
        self.groups = v["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| {
                let id = g["id"].as_u64().unwrap_or(0);
                GroupV { id, name: s(&g["name"]), color: g["color"].as_str().and_then(hex).unwrap_or(self.t.acc), collapsed: g["collapsed"] == true, n: self.tabs.iter().filter(|t| t.group == id).count() }
            })
            .collect();
        // a tab whose group is gone belongs to none
        for t in &mut self.tabs {
            if !self.groups.iter().any(|g| g.id == t.group) {
                t.group = 0;
            }
        }
        let old = self.f.active;
        self.f = Flags {
            active: v["active"].as_u64().unwrap_or(0),
            url: s(&v["url"]),
            incog: v["incog"] == true,
            starred: v["starred"] == true,
            zoom: v["zoom"].as_i64().unwrap_or(100),
            vol: v["vol"].as_i64().unwrap_or(100),
            vol_no: v["vol_no"] == true,
            shield: st["shields"] == true && v["shield_off"] != true,
            restart: v["restart"] == true,
            panel: s(&v["panel"]),
            menu: v["menu"] == true,
            pinned: v["pinned"] == true,
            can_pin: v["can_pin"] == true,
            dl_active: v["dl_active"].as_u64().unwrap_or(0) > 0,
            after: v["after"].as_i64().unwrap_or(0),
            limit: st["ram_limit_mb"].as_u64().unwrap_or(0),
            sched: st["dl_sched"] == true,
            sched_from: st["dl_from"].as_i64().unwrap_or(0),
            wallpaper: st["wallpaper"] == true,
        };
        match v["power"].as_u64() {
            Some(left) if self.power.is_none() => {
                self.power = Some(Instant::now() + Duration::from_secs(left));
                unsafe { SetTimer(self.shelf, 3, 500, None) };
            }
            None => self.power = None,
            _ => {}
        }
        if old != self.f.active {
            self.leave_edit();
            self.arrange();
            self.show_tab();
            self.hot = None;
        }
    }

    fn leave_edit(&mut self) {
        self.editing = false;
        self.drag = None;
        self.home_err.clear();
    }

    /// Scrolls the tabs so that the one in front is seen.
    fn show_tab(&mut self) {
        let (l, r) = self.front;
        let (a, b) = (self.sc(8.0), self.tabs_end());
        if l < a {
            self.scroll -= a - l;
        } else if r > b {
            self.scroll += r - b;
        }
        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
    }

    fn sites_pics(&mut self) {
        let z = (38.0 * self.look.scale).round().max(1.0) as u32;
        let list = self.sites_raw.as_array().cloned().unwrap_or_default();
        self.sites = list
            .iter()
            .map(|v| {
                let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
                let (name, url, text) = (s("name"), s("url"), s("text"));
                let own = v["kind"] == "text";
                let name = if name.is_empty() { host(&url) } else { name };
                Site {
                    pic: if own { None } else { pics::data_url(&s("img"), z) },
                    letter: if own && !text.is_empty() { text } else { name.chars().next().map_or("?".into(), |c| c.to_uppercase().collect()) },
                    color: if own { hex(&s("color")) } else { None },
                    name,
                    url,
                }
            })
            .collect();
    }

    // -------------------------------------------------------------- where things are

    fn tabs_end(&self) -> f32 {
        let l = &self.look;
        // the window's buttons, a piece to take hold of the window, and the two buttons beside the tabs
        l.w as f32 - self.sc(138.0 + 6.0 + 30.0 + 6.0 + 32.0 + 6.0 + 32.0 + 6.0)
    }

    fn arrange(&mut self) {
        let s = self.look.scale;
        if s <= 0.0 {
            return;
        }
        let mut v: Vec<Item> = Vec::new();
        let add = |v: &mut Vec<Item>, r: R, what: What, cmd: Value, tip: &str| {
            v.push(Item { r, what, cmd, tip: tip.into(), mid: Value::Null, ctx: Vec::new() });
        };
        let w = self.look.w as f32;
        let l = self.look;
        if l.note || l.full {
            self.items[0] = v;
        } else if l.mini {
            add(&mut v, R::new(w - 90.0 * s, 0.0, 30.0 * s, 14.0 * s), What::Min, json!({"c": "win", "a": "min"}), "Minimize");
            add(&mut v, R::new(w - 60.0 * s, 0.0, 30.0 * s, 14.0 * s), What::Max, json!({"c": "win", "a": "max"}), "Maximize");
            add(&mut v, R::new(w - 30.0 * s, 0.0, 30.0 * s, 14.0 * s), What::Close, json!({"c": "win", "a": "close"}), "Close");
            add(&mut v, R::new(w / 2.0 - 45.0 * s, 0.0, 90.0 * s, 14.0 * s), What::Strip, json!({"c": "hide"}), "Show toolbar");
            add(&mut v, R::new(0.0, 0.0, w, 14.0 * s), What::Drag, Value::Null, "");
            self.items[0] = v;
        } else {
            for (i, (what, a, tip)) in [(What::Min, "min", "Minimize"), (What::Max, "max", "Maximize"), (What::Close, "close", "Close")].into_iter().enumerate() {
                add(&mut v, R::new(w - (138.0 - 46.0 * i as f32) * s, 0.0, 46.0 * s, 32.0 * s), what, json!({"c": "win", "a": a}), tip);
            }
            if !l.setup {
                self.arrange_tabs(&mut v);
                self.arrange_top(&mut v);
                if l.menu {
                    self.arrange_menu(&mut v);
                }
            }
            v.push(Item { r: R::new(0.0, 0.0, w, 42.0 * s), what: What::Drag, cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() });
            self.items[0] = v;
        }
        self.arrange_home();
        self.arrange_shelf();
    }

    fn arrange_tabs(&mut self, v: &mut Vec<Item>) {
        let s = self.look.scale;
        let (x0, x1) = (8.0 * s, self.tabs_end());
        let gap = 3.0 * s;
        let head_w = |g: &GroupV| paint::width(&head_text(g), style(12.0 * s).bold()) + (22.0 + 6.0 + 16.0 + 4.0) * s;
        // first the tabs without a group, then group after group
        let mut order: Vec<(Option<usize>, Option<usize>)> = (0..self.tabs.len()).filter(|i| self.tabs[*i].group == 0).map(|i| (Some(i), None)).collect();
        for (gi, g) in self.groups.iter().enumerate() {
            order.push((None, Some(gi)));
            if !g.collapsed {
                order.extend((0..self.tabs.len()).filter(|i| self.tabs[*i].group == g.id).map(|i| (Some(i), Some(gi))));
            }
        }
        let n = order.iter().filter(|o| o.0.is_some()).count() as f32;
        let heads: f32 = order.iter().filter(|o| o.0.is_none()).map(|o| head_w(&self.groups[o.1.unwrap()]) + 6.0 * s).sum();
        let room = x1 - x0 - heads - gap * (order.len().saturating_sub(1)) as f32;
        let tw = if n > 0.0 { (room / n).clamp(100.0 * s, 200.0 * s).floor() } else { 0.0 };
        let all = tw * n + heads + gap * (order.len().saturating_sub(1)) as f32;
        self.scroll_max = (all - (x1 - x0)).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
        let mut x = x0 - self.scroll;
        let mut front = (x0, x0);
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        let vis: Vec<u64> = order.iter().filter_map(|o| o.0).map(|i| self.tabs[i].id).collect();
        for (ti, gi) in &order {
            match (ti, gi) {
                (Some(i), _) => {
                    let t = &self.tabs[*i];
                    let r = R::new(x, 8.0 * s, tw, 34.0 * s);
                    if t.id == self.f.active {
                        front = (r.x, r.right());
                    }
                    let ctx = self.tab_ctx(t, &ids, &vis);
                    let btn = |k: f32| R::new(r.right() - (6.0 + 20.0 * k + 8.0 * (k - 1.0)) * s, r.y + 7.0 * s, 20.0 * s, 20.0 * s);
                    let mid = json!({"c": "close", "id": t.id});
                    v.push(Item { r: btn(1.0), what: What::TabClose(*i), cmd: mid.clone(), tip: "Close tab (Ctrl+W)".into(), mid: mid.clone(), ctx: ctx.clone() });
                    // (on a narrow tab it would leave no place for the title; the right-click menu has it too)
                    let wide = tw >= 130.0 * s;
                    v.push(Item { r: if wide { btn(2.0) } else { R::default() }, what: What::TabGroup(*i), cmd: Value::Null, tip: "Tab group".into(), mid: mid.clone(), ctx: ctx.clone() });
                    v.push(Item { r, what: What::Tab(*i), cmd: json!({"c": "switch", "id": t.id}), tip: t.title.clone(), mid, ctx });
                    x += tw + gap;
                }
                (None, Some(g)) => {
                    let gv = &self.groups[*g];
                    let hw = head_w(gv);
                    let r = R::new(x + 3.0 * s, 12.0 * s, hw, 24.0 * s);
                    let close = json!({"c": "group_close", "g": gv.id});
                    let ctx = vec![
                        json!([if gv.collapsed { "Expand group" } else { "Collapse group" }, {"c": "group_toggle", "g": gv.id}]),
                        json!(["Rename group\u{2026}", {"c": "group_ask", "g": gv.id}]),
                        json!("-"),
                        json!(["Close group", close]),
                    ];
                    v.push(Item { r: R::new(r.right() - 20.0 * s, r.y + 4.0 * s, 16.0 * s, 16.0 * s), what: What::HeadClose(*g), cmd: close, tip: "Close all tabs in this group".into(), mid: Value::Null, ctx: ctx.clone() });
                    v.push(Item { r, what: What::Head(*g), cmd: json!({"c": "group_toggle", "g": gv.id}), tip: String::new(), mid: Value::Null, ctx });
                    x += hw + 6.0 * s + gap;
                }
                _ => {}
            }
        }
        self.front = front;
        // what has been scrolled away cannot be clicked
        for i in v.iter_mut() {
            if matches!(i.what, What::Tab(_) | What::TabClose(_) | What::TabGroup(_) | What::Head(_) | What::HeadClose(_)) {
                let (a, b) = (i.r.x.max(x0 - 0.5), i.r.right().min(x1 + 0.5));
                if b <= a {
                    i.r = R::default();
                }
            }
        }
        let bx = (x0 + all).min(x1) + 6.0 * s;
        v.push(Item { r: R::new(bx, 9.0 * s, 32.0 * s, 30.0 * s), what: What::New, cmd: json!({"c": "newtab"}), tip: "New tab (Ctrl+T)".into(), mid: Value::Null, ctx: Vec::new() });
        v.push(Item { r: R::new(bx + 38.0 * s, 9.0 * s, 32.0 * s, 30.0 * s), what: What::Incog, cmd: json!({"c": "incog"}), tip: "New incognito tab (Ctrl+Shift+N)".into(), mid: Value::Null, ctx: Vec::new() });
    }

    fn tab_ctx(&self, t: &TabV, ids: &[u64], vis: &[u64]) -> Vec<Value> {
        let others: Vec<u64> = ids.iter().copied().filter(|i| *i != t.id).collect();
        let right: Vec<u64> = vis.iter().position(|i| *i == t.id).map(|p| vis[p + 1..].to_vec()).unwrap_or_default();
        let mut m = vec![
            json!(["New tab", {"c": "newtab"}]),
            json!(["Reload", {"c": "tab_reload", "id": t.id}]),
            json!(["Duplicate", {"c": "tab_dup", "id": t.id}]),
            json!([if t.muted { "Unmute tab" } else { "Mute tab" }, {"c": "tab_mute", "id": t.id}]),
            json!("-"),
        ];
        let mut g: Vec<Value> = self.groups.iter().filter(|g| g.id != t.group).map(|g| json!([g.name, {"c": "group_add", "tab": t.id, "g": g.id}])).collect();
        if !g.is_empty() {
            g.push(json!("-"));
        }
        g.push(json!(["New group\u{2026}", {"c": "group_ask", "tab": t.id}]));
        m.push(json!(["Add to group", g]));
        if t.group > 0 {
            m.push(json!(["Remove from group", {"c": "group_remove", "tab": t.id}]));
        }
        m.push(json!("-"));
        m.push(json!(["Close", {"c": "close", "id": t.id}]));
        if !others.is_empty() {
            m.push(json!(["Close other tabs", {"c": "tabs_close", "ids": others}]));
        }
        if !right.is_empty() {
            m.push(json!(["Close tabs to the right", {"c": "tabs_close", "ids": right}]));
        }
        m.push(json!(["Reopen closed tab", {"c": "key", "k": "reopen"}]));
        m
    }

    fn arrange_top(&mut self, v: &mut Vec<Item>) {
        let s = self.look.scale;
        let y = 42.0 * s;
        let g = 6.0 * s;
        let round = |x: f32| R::new(x, y + 6.5 * s, 34.0 * s, 34.0 * s);
        let mut put = |r: R, what: What, cmd: Value, tip: &str| v.push(Item { r, what, cmd, tip: tip.into(), mid: Value::Null, ctx: Vec::new() });
        let mut x = 12.0 * s;
        for (c, sign, tip) in [("back", What::Sign(BACK, true), "Back"), ("forward", What::Sign(FORWARD, true), "Forward"), ("reload", What::Sign(RELOAD, false), "Reload")] {
            put(round(x), sign, json!({"c": c}), tip);
            x += 34.0 * s + g;
        }
        // from the right end inwards
        let mut e = self.look.w as f32 - 12.0 * s;
        let mut from_right = |w: f32| {
            e -= w;
            let r = R::new(e, y + 6.5 * s, w, 34.0 * s);
            e -= g;
            r
        };
        put(from_right(34.0 * s), What::Dots, json!({"c": "menu"}), "Menu");
        put(from_right(34.0 * s), What::Sign(UP, false), json!({"c": "hide"}), "Hide toolbar");
        // (in a very narrow window there is no room for it)
        if self.mem > 0 && self.look.w as f32 / s >= 590.0 {
            let (n, u) = mem_text(self.mem);
            let w = (paint::width(&n, style(13.0 * s)) + paint::width(u, style(11.0 * s)) + 25.0 * s).max(74.0 * s);
            let r = from_right(w);
            let lim = if self.f.limit > 0 { format!(" (limit {} MB)", self.f.limit) } else { String::new() };
            put(R::new(r.x, y + 7.5 * s, w, 32.0 * s), What::Mem, json!({"c": "panel", "name": "memory"}), &format!("Memory used by Interust: {} MB{lim}", self.mem));
        }
        // a note, with its buttons
        let st = style(13.0 * s);
        let small = self.look.w as f32 / s < 900.0;
        if let Some((p, _, _)) = &self.pop {
            if p["from"].as_str().is_some_and(|f| !f.is_empty()) && !small {
                let r = from_right(paint::width("Always allow here", st) + 20.0 * s);
                put(R::new(r.x, r.y + 3.0 * s, r.w, 28.0 * s), What::PopAlways, json!({"c": "popup_open", "always": true}), &format!("Never block popups on {}", p["from"].as_str().unwrap_or("")));
            }
            let r = from_right(paint::width("Open", st) + 20.0 * s);
            put(R::new(r.x, r.y + 3.0 * s, r.w, 28.0 * s), What::PopOpen, json!({"c": "popup_open"}), &format!("Open {} after all", p["to"].as_str().unwrap_or("")));
        } else if let Some((ver, _)) = self.upd.as_ref().filter(|u| u.0 != self.upd_later) {
            let _ = ver;
            let r = from_right(paint::width("Later", st) + 20.0 * s);
            put(R::new(r.x, r.y + 3.0 * s, r.w, 28.0 * s), What::UpdLater, Value::Null, "It is installed when you close Interust");
            let r = from_right(paint::width("Restart now", st) + 20.0 * s);
            put(R::new(r.x, r.y + 3.0 * s, r.w, 28.0 * s), What::UpdNow, json!({"c": "restart"}), "");
        }
        let note_w = self.note().map_or(0.0, |t| paint::width(&t, st).min(230.0 * s) + g);
        // what stands behind the address
        let vol_on = self.vol_open || self.f.vol > 100;
        let mut behind: Vec<(f32, What, Value, String)> = vec![
            (34.0 * s, What::Shield, json!({"c": "shield_site"}), if self.f.shield { "Shields are ON for this site (click to turn off)" } else { "Shields are OFF for this site (click to turn on)" }.into()),
            (34.0 * s, What::Star, json!({"c": "bookmark_toggle"}), "Bookmark this page (Ctrl+D)".into()),
        ];
        if self.f.zoom != 100 && self.f.zoom != 0 {
            behind.push((paint::width(&format!("{}%", self.f.zoom), style(12.0 * s).bold()) + 20.0 * s, What::Zoom, json!({"c": "key", "k": "zoomreset"}), "Page zoom - click to reset (Ctrl+0)".into()));
        }
        behind.push((34.0 * s, What::Icon(TRANSLATE), json!({"c": "translate"}), "Translate this page / show original".into()));
        behind.push((34.0 * s, What::Vol, Value::Null, "Volume boost for this tab".into()));
        if vol_on {
            behind.push(((130.0 + 8.0) * s + paint::width(&self.vol_text(), style(12.0 * s).bold()), What::Slider, Value::Null, String::new()));
        }
        let badge = if self.f.incog { paint::width("Incognito", style(11.0 * s).semi()) + 20.0 * s + g } else { 0.0 };
        let ux = x + badge;
        while behind.len() > 2 && ux + 120.0 * s + g + note_w + behind.iter().map(|b| b.0 + g).sum::<f32>() > e {
            behind.pop();
        }
        let bw: f32 = behind.iter().map(|b| b.0 + g).sum();
        let uw = (e - note_w - bw - ux).clamp(120.0 * s, 620.0 * s);
        put(R::new(ux, y + 6.5 * s, uw, 34.0 * s), What::Url, Value::Null, "");
        let mut x = ux + uw + g;
        for (w, what, cmd, tip) in behind {
            let h = if what == What::Zoom { 28.0 * s } else { 34.0 * s };
            put(R::new(x, y + 6.5 * s + (34.0 * s - h) / 2.0, w, h), what, cmd, &tip);
            x += w + g;
        }
    }

    fn note(&self) -> Option<String> {
        if let Some((p, _, _)) = &self.pop {
            return Some(format!("{}{}", if p["popup"] == true { "Popup blocked: " } else { "Redirect blocked: " }, p["to"].as_str().unwrap_or("")));
        }
        self.upd.as_ref().filter(|u| u.0 != self.upd_later).map(|u| format!("Interust {} is ready", u.0))
    }
    fn vol_text(&self) -> String {
        if self.f.vol_no && self.f.vol > 100 {
            "Not possible on this site".into()
        } else {
            format!("{}%", self.f.vol)
        }
    }

    fn arrange_menu(&mut self, v: &mut Vec<Item>) {
        let s = self.look.scale;
        let st = style(13.0 * s);
        let pin = if self.f.pinned { "On the home page" } else { "Add to home page" };
        let list = [
            (What::Menu("bookmarks", "Bookmarks"), "Bookmarks", "Ctrl+B"),
            (What::Menu("history", "History"), "History", "Ctrl+H"),
            (What::Menu("downloads", "Downloads"), "Downloads", "Ctrl+J"),
            (What::Menu("extensions", "Extensions"), "Extensions", ""),
            (What::Menu("settings", "Settings"), "Settings", "Ctrl+,"),
            (What::Pin, pin, ""),
        ];
        let dot = |w: &What| match w {
            What::Menu("settings", _) => self.f.restart,
            What::Menu("downloads", _) => self.f.dl_active,
            _ => false,
        };
        let ws: Vec<f32> = list.iter().map(|(w, t, _)| paint::width(t, st) + 24.0 * s + if dot(w) { 16.0 * s } else { 0.0 }).collect();
        let all: f32 = ws.iter().sum::<f32>() + 4.0 * s * 5.0 + 8.0 * s;
        let w = self.look.w as f32;
        let mut x = if w / s <= 800.0 { 10.0 * s } else { w - 10.0 * s - all };
        for ((what, _, tip), bw) in list.into_iter().zip(ws) {
            let cmd = match &what {
                What::Menu(p, _) => json!({"c": "panel", "name": p}),
                _ if self.f.pinned || !self.f.can_pin => Value::Null,
                _ => {
                    json!({"c": "home_add"})
                }
            };
            if what == What::Pin {
                x += 8.0 * s;
            }
            v.push(Item { r: R::new(x, 96.0 * s, bw, 34.0 * s), what, cmd, tip: tip.into(), mid: Value::Null, ctx: Vec::new() });
            x += bw + 4.0 * s;
        }
    }

    /// Where the lines of the home page begin: heading, note, search, sites, button.
    fn arrange_home(&mut self) {
        let mut v = Vec::new();
        let s = self.look.scale;
        let (w, h) = (self.look.w as f32, (self.look.h - top(&self.look) - bottom(&self.look)) as f32);
        if !self.look.home {
            self.items[1] = v;
            return;
        }
        let per = (((760.0f32.min(w / s - 48.0)) + 14.0) / (92.0 + 14.0)).floor().max(1.0) as usize;
        let n = self.sites.len() + (self.sites.len() < crate::homepage::MAX_SITES) as usize;
        let rows = n.div_ceil(per);
        let (h1, note) = (69.0, if self.f.incog { 42.0 + 16.0 } else { 0.0 });
        let tiles = rows as f32 * 94.0 + rows.saturating_sub(1) as f32 * 14.0;
        // while it is changed: what to do, the buttons for the wallpaper, and what went wrong
        let err = if self.editing && !self.home_err.is_empty() { 30.0 } else { 0.0 };
        let more = if self.editing { 28.0 + 16.0 + 33.0 + 18.0 + err } else { 0.0 };
        let all = 24.0 + h1 + note + 26.0 + 54.0 + 32.0 + tiles + 18.0 + more + 33.0 + 24.0;
        self.home_h = all * s;
        self.home_scroll = self.home_scroll.clamp(0.0, (self.home_h - h).max(0.0));
        let mut y = ((h - all * s) / 2.0).max(0.0) - self.home_scroll + 24.0 * s + (h1 + note + 26.0) * s;
        let qw = (600.0 * s).min(w - 48.0 * s);
        v.push(Item { r: R::new((w - qw) / 2.0, y, qw, 54.0 * s), what: What::Search, cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() });
        y += (54.0 + 32.0) * s;
        for i in 0..n {
            let (row, colm) = (i / per, i % per);
            let in_row = if row + 1 == rows { n - row * per } else { per };
            let rw = in_row as f32 * 92.0 + (in_row - 1) as f32 * 14.0;
            let r = R::new((w - rw * s) / 2.0 + colm as f32 * 106.0 * s, y + row as f32 * 108.0 * s, 92.0 * s, 94.0 * s);
            if self.editing && i < self.sites.len() {
                // (before the site, on which it lies)
                v.push(Item { r: R::new(r.right() - 14.0 * s, r.y - 8.0 * s, 22.0 * s, 22.0 * s), what: What::Rm(i), cmd: json!({"c": "home_del", "i": i}), tip: "Remove".into(), mid: Value::Null, ctx: Vec::new() });
                v.push(Item { r, what: What::Site(i), cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() });
                continue;
            }
            match self.sites.get(i) {
                Some(t) => v.push(Item {
                    r,
                    what: What::Site(i),
                    cmd: json!({"c": "nav", "q": t.url}),
                    tip: t.url.clone(),
                    mid: json!({"c": "open_behind", "url": t.url}),
                    ctx: vec![
                        json!(["Open in new tab", {"c": "open_tab", "url": t.url, "incog": self.f.incog}]),
                        json!(["Open in incognito tab", {"c": "open_tab", "url": t.url, "incog": true}]),
                        json!("-"),
                        json!(["Copy address", {"c": "copy", "text": t.url}]),
                        json!(["Change\u{2026}", {"form": i}]),
                        json!(["Remove from home page", {"c": "home_del", "i": i}]),
                    ],
                }),
                None => v.push(Item { r, what: What::Add, cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() }),
            }
        }
        y += (tiles + 18.0) * s;
        if self.editing {
            y += (28.0 + 16.0) * s;
            let mut b = vec![(What::WallSet, if self.f.wallpaper { "Change wallpaper" } else { "Choose wallpaper" }, "wall_choose")];
            if self.f.wallpaper {
                b.push((What::WallDel, "Remove wallpaper", "wallpaper"));
            }
            let ws: Vec<f32> = b.iter().map(|b| paint::width(b.1, style(13.0 * s)) + 28.0 * s).collect();
            let mut x = (w - ws.iter().sum::<f32>() - (ws.len() - 1) as f32 * 8.0 * s) / 2.0;
            for ((what, _, c), bw) in b.into_iter().zip(ws) {
                v.push(Item { r: R::new(x, y, bw, 33.0 * s), what, cmd: json!({"c": c}), tip: String::new(), mid: Value::Null, ctx: Vec::new() });
                x += bw + 8.0 * s;
            }
            y += (33.0 + 18.0 + err) * s;
        }
        let cw = paint::width(if self.editing { "Done" } else { "Customize" }, style(13.0 * s)) + 28.0 * s;
        v.push(Item { r: R::new((w - cw) / 2.0, y, cw, 33.0 * s), what: What::Cust, cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() });
        self.items[1] = v;
    }

    fn arrange_shelf(&mut self) {
        let mut v = Vec::new();
        let s = self.look.scale;
        let w = self.look.w as f32;
        let mut x = 10.0 * s;
        let mut e = w - 10.0 * s;
        if self.power.is_some() {
            let bw = paint::width("Cancel", style(13.0 * s)) + 30.0 * s;
            let tw = paint::width(&self.power_text(), style(13.0 * s));
            v.push(Item { r: R::new(x + 6.0 * s + tw + 12.0 * s, 12.0 * s, bw, 36.0 * s), what: What::PowerStop, cmd: json!({"c": "dl_after", "v": 0}), tip: String::new(), mid: Value::Null, ctx: Vec::new() });
            x += 6.0 * s + tw + 12.0 * s + bw + 14.0 * s;
        } else {
            e -= 34.0 * s;
            v.push(Item { r: R::new(e, 13.0 * s, 34.0 * s, 34.0 * s), what: What::ShelfClose, cmd: json!({"c": "dl_shelf_close"}), tip: "Hide".into(), mid: Value::Null, ctx: Vec::new() });
            e -= 8.0 * s;
        }
        let max = if w / s < 900.0 { 2 } else { 3 };
        let n = self.cards.len().min(max);
        let extra = self.cards_n.saturating_sub(self.cards_n.min(max));
        if extra > 0 {
            let mw = paint::width(&format!("+{extra} more"), style(12.0 * s)) + 16.0 * s;
            e -= mw;
            v.push(Item { r: R::new(e, 15.0 * s, mw, 30.0 * s), what: What::More, cmd: if self.f.panel == "downloads" { Value::Null } else { json!({"c": "panel", "name": "downloads"}) }, tip: String::new(), mid: Value::Null, ctx: Vec::new() });
            e -= 8.0 * s;
        }
        if n > 0 {
            let cw = ((e - x - 8.0 * s * (n - 1) as f32) / n as f32).min(440.0 * s);
            for i in 0..n {
                let c = &self.cards[i];
                let r = R::new(x, 8.0 * s, cw, 44.0 * s);
                let ctx = card_ctx(c);
                let mut bx = r.right() - 6.0 * s;
                for (label, cmd) in card_buttons(c).into_iter().rev() {
                    let bw = paint::width(label, style(12.0 * s)) + 18.0 * s;
                    bx -= bw;
                    v.push(Item { r: R::new(bx, r.y + 6.0 * s, bw, 28.0 * s), what: What::CardBtn(i, label.into()), cmd, tip: String::new(), mid: Value::Null, ctx: ctx.clone() });
                }
                let note = c["note"].as_str().unwrap_or("");
                let name = c["name"].as_str().unwrap_or("");
                v.push(Item { r, what: What::Card(i), cmd: Value::Null, tip: if note.is_empty() { name.into() } else { format!("{name}\n{note}") }, mid: Value::Null, ctx });
                x += cw + 8.0 * s;
            }
        }
        self.items[2] = v;
    }

    fn power_text(&self) -> String {
        let left = self.power.map_or(0, |p| p.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32);
        format!("{}{left} s", if self.f.after == 2 { "Everything is finished. Shutting down the computer in " } else { "Everything is finished. Closing Interust in " })
    }

    /// Places of the two text boxes.
    fn edits(&self) -> Vec<(HWND, R, bool)> {
        let s = self.look.scale;
        let find = |p: usize, w: What| self.items[p].iter().find(|i| i.what == w).map(|i| i.r);
        let (u, q) = (find(0, What::Url), find(1, What::Search));
        let fit = |r: R, px: f32, pad: f32| {
            let h = (px * 1.36 * s).ceil();
            R::new(r.x + pad * s, r.y + ((r.h - h) / 2.0).floor(), r.w - 2.0 * pad * s, h)
        };
        vec![(self.url, u.map_or(R::default(), |r| fit(r, 14.0, 18.0)), u.is_some()), (self.q, q.map_or(R::default(), |r| fit(r, 17.0, 26.0)), q.is_some())]
    }
    fn edits_do(&self) -> Vec<Do> {
        for (h, r, on) in self.edits() {
            unsafe {
                let mut old = RECT::default();
                let _ = GetWindowRect(h, &mut old);
                let mut p = [POINT { x: old.left, y: old.top }];
                if let Ok(par) = GetParent(h) {
                    MapWindowPoints(None, par, &mut p);
                }
                let new = (r.x.round() as i32, r.y.round() as i32, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32);
                if (p[0].x, p[0].y, old.right - old.left, old.bottom - old.top) != new || IsWindowVisible(h).as_bool() != on {
                    let _ = SetWindowPos(h, None, new.0, new.1, new.2, new.3, SWP_NOZORDER | SWP_NOACTIVATE | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW });
                }
                let _ = InvalidateRect(h, None, false);
            }
        }
        Vec::new()
    }

    // -------------------------------------------------------------- the mouse

    fn at(&self, p: Part, x: f32, y: f32) -> Option<usize> {
        self.items[p as usize].iter().position(|i| i.r.has(x, y))
    }

    fn site_at(&self, x: f32, y: f32) -> Option<usize> {
        self.items[1].iter().find_map(|i| if let What::Site(n) = i.what { i.r.has(x, y).then_some(n) } else { None })
    }

    fn hover(&mut self, p: Part, x: f32, y: f32) {
        let i = self.at(p, x, y);
        let new = i.map(|i| (p, self.items[p as usize][i].what.clone()));
        if new == self.hot {
            return;
        }
        let old = std::mem::replace(&mut self.hot, new);
        for (p, w) in [old, self.hot.clone()].into_iter().flatten() {
            self.repaint(p, &w);
        }
        let h = self.win(p);
        self.tip_text = i.map(|i| self.items[p as usize][i].tip.clone()).unwrap_or_default();
        unsafe {
            let _ = ShowWindow(self.tip, SW_HIDE);
            if self.tip_text.is_empty() {
                let _ = KillTimer(h, 1);
            } else {
                SetTimer(h, 1, 600, None);
            }
        }
    }
    fn win(&self, p: Part) -> HWND {
        match p {
            Part::Bar => self.bar,
            Part::Home => self.home,
            Part::Shelf => self.shelf,
        }
    }
    fn repaint(&self, p: Part, w: &What) {
        if p == Part::Home && self.editing {
            unsafe {
                let _ = InvalidateRect(self.home, None, false);
            }
            return;
        }
        // a tab and the buttons on it change together
        let many = |a: &What| match (a, w) {
            (What::Tab(i) | What::TabClose(i) | What::TabGroup(i), What::Tab(j) | What::TabClose(j) | What::TabGroup(j)) => i == j,
            (What::Head(i) | What::HeadClose(i), What::Head(j) | What::HeadClose(j)) => i == j,
            _ => a == w,
        };
        for i in self.items[p as usize].iter().filter(|i| many(&i.what)) {
            let r = R::new(i.r.x - self.sc(2.0), i.r.y - self.sc(5.0), i.r.w + self.sc(4.0), i.r.h + self.sc(8.0));
            unsafe {
                let _ = InvalidateRect(self.win(p), Some(&r.rect()), false);
            }
        }
    }

    fn press(&mut self, p: Part, x: f32, y: f32, twice: bool) -> Vec<Do> {
        unsafe {
            let _ = ShowWindow(self.tip, SW_HIDE);
            let _ = KillTimer(self.win(p), 1);
        }
        let Some(i) = self.at(p, x, y) else { return Vec::new() };
        let what = self.items[p as usize][i].what.clone();
        match what {
            What::Drag if twice => return vec![Do::Send(json!({"c": "win", "a": "max"}))],
            What::Drag => return vec![Do::DragWindow],
            What::Url => return vec![Do::Focus(self.url)],
            What::Search => return vec![Do::Focus(self.q)],
            What::Slider => {
                unsafe { SetCapture(self.bar) };
                self.vol_drag = true;
                return self.slide(x, true);
            }
            _ => {}
        }
        if let (What::Site(n), true) = (&what, self.editing) {
            unsafe { SetCapture(self.home) };
            self.drag = Some((*n, (x, y), (x, y), false));
        }
        self.down = Some((p, what.clone()));
        self.repaint(p, &what);
        Vec::new()
    }

    fn slide(&mut self, x: f32, now: bool) -> Vec<Do> {
        let Some(r) = self.items[0].iter().find(|i| i.what == What::Slider).map(|i| i.r) else { return Vec::new() };
        let k = ((x - r.x - self.sc(9.0)) / self.sc(112.0)).clamp(0.0, 1.0);
        let v = 100 + ((k * 50.0).round() as i64) * 10;
        if v == self.f.vol && !now {
            return Vec::new();
        }
        self.f.vol = v;
        self.f.vol_no = false;
        self.arrange();
        unsafe {
            let _ = InvalidateRect(self.bar, None, false);
        }
        // not more often than the page can follow
        if !now && self.vol_at.elapsed() < Duration::from_millis(60) {
            return Vec::new();
        }
        self.vol_at = Instant::now();
        vec![Do::Send(json!({"c": "vol", "v": v}))]
    }

    fn release(&mut self, p: Part, x: f32, y: f32) -> Vec<Do> {
        if self.vol_drag {
            self.vol_drag = false;
            unsafe {
                let _ = ReleaseCapture();
            }
            return vec![Do::Send(json!({"c": "vol", "v": self.f.vol}))];
        }
        let d = self.down.take();
        if let Some((from, _, _, moved)) = self.drag.take() {
            unsafe {
                let _ = ReleaseCapture();
                let _ = InvalidateRect(self.home, None, false);
            }
            if moved {
                return match self.site_at(x, y) {
                    Some(to) if to != from => vec![Do::Send(json!({"c": "home_move", "from": from, "to": to}))],
                    _ => Vec::new(),
                };
            }
        }
        if let Some((p, w)) = &d {
            self.repaint(*p, w);
        }
        let Some(i) = self.at(p, x, y) else { return Vec::new() };
        let it = &self.items[p as usize][i];
        if d != Some((p, it.what.clone())) {
            return Vec::new();
        }
        let (r, cmd) = (it.r, it.cmd.clone());
        match it.what.clone() {
            What::TabGroup(t) => {
                let t = self.tabs[t].clone();
                let mut items: Vec<Value> = self
                    .groups
                    .iter()
                    .map(|g| json!([g.name, {"c": "group_add", "tab": t.id, "g": g.id}, format!("#{:02x}{:02x}{:02x}", g.color.0, g.color.1, g.color.2)]))
                    .collect();
                if t.group > 0 {
                    items.push(json!(["Remove from group", {"c": "group_remove", "tab": t.id}]));
                }
                let ask = menu::Ask { title: String::new(), place: "New group name".into(), value: String::new(), button: "Create".into(), cmd: json!({"c": "group_new", "tab": t.id}) };
                let mut pt = POINT { x: r.x as i32, y: (r.bottom() + self.sc(6.0)) as i32 };
                unsafe {
                    let _ = ClientToScreen(self.bar, &mut pt);
                }
                return vec![Do::Menu(items, Some(ask), pt, HWND::default())];
            }
            What::Vol => {
                // the first click opens the slider, one while it is open goes back to 100% and closes it
                let open = self.vol_open || self.f.vol > 100;
                self.vol_open = !open;
                let mut out = Vec::new();
                if open {
                    self.f.vol = 100;
                    out.push(Do::Send(json!({"c": "vol", "v": 100})));
                }
                self.arrange();
                self.edits_do();
                unsafe {
                    let _ = InvalidateRect(self.bar, None, false);
                }
                return out;
            }
            What::UpdLater => {
                self.upd_later = self.upd.as_ref().map(|u| u.0.clone()).unwrap_or_default();
                self.arrange();
                self.edits_do();
                unsafe {
                    let _ = InvalidateRect(self.bar, None, false);
                }
                return Vec::new();
            }
            What::PopOpen | What::PopAlways => self.pop = None,
            What::Site(n) if self.editing => return vec![Do::Form(n as i64)],
            What::Add => return vec![Do::Form(-1)],
            What::Cust => {
                let on = !self.editing;
                self.leave_edit();
                self.editing = on;
                self.hot = None;
                self.arrange();
                unsafe {
                    let _ = InvalidateRect(self.home, None, false);
                }
                return self.edits_do();
            }
            What::Site(_) if down(VK_CONTROL) => {
                let mid = it.mid.clone();
                return vec![Do::Send(mid)];
            }
            _ => {}
        }
        if cmd.is_null() {
            Vec::new()
        } else {
            vec![Do::Send(cmd)]
        }
    }

    // -------------------------------------------------------------- painting

    fn is_hot(&self, p: Part, w: &What) -> bool {
        self.hot.as_ref().is_some_and(|h| h.0 == p && h.1 == *w)
    }

    fn draw_bar(&self, c: &mut Canvas) {
        let (t, s, l) = (&self.t, self.look.scale, &self.look);
        let w = l.w as f32;
        if l.note {
            c.fill(R::new(0.0, 0.0, w, l.h as f32), t.panel);
            c.text(&self.fs_note, R::new(20.0 * s, 0.0, w - 40.0 * s, 38.0 * s), style(14.0 * s).center(), t.text);
            return;
        }
        if l.mini {
            c.fill(R::new(0.0, 0.0, w, 14.0 * s), t.panel);
            c.fill(R::new(0.0, 14.0 * s - 1.0, w, 1.0), t.line);
            for i in &self.items[0] {
                let (sign, line) = match i.what {
                    What::Min => (DASH, Some(2.0)),
                    What::Max => (SQUARE, Some(2.0)),
                    What::Close => (CROSS, Some(2.0)),
                    What::Strip => (DOWN, None),
                    _ => continue,
                };
                let z = 12.0 * s;
                c.icon(sign, R::new(i.r.x + (i.r.w - z) / 2.0, i.r.y + (i.r.h - z) / 2.0, z, z), if self.is_hot(Part::Bar, &i.what) { t.text } else { t.muted }, line);
            }
            return;
        }
        c.fill(R::new(0.0, 0.0, w, 42.0 * s), t.bg);
        if !l.setup {
            c.fill(R::new(0.0, 42.0 * s, w, 48.0 * s), t.panel);
            c.fill(R::new(0.0, (90.0 * s).round() - 1.0, w, 1.0), t.line);
            if l.menu {
                c.fill(R::new(0.0, 90.0 * s, w, 46.0 * s), t.panel);
                c.fill(R::new(0.0, (136.0 * s).round() - 1.0, w, 1.0), t.line);
            }
        }
        // from the last to the first: buttons lie on their tab
        for i in self.items[0].iter().rev() {
            self.draw_item(c, i);
        }
        if self.scroll_max > 0.0 {
            // the ends of tabs that go on beyond the edge
            c.fill(R::new(0.0, 0.0, 8.0 * s, 42.0 * s), t.bg);
        }
        if let (Some(n), Some(first)) = (self.note(), self.items[0].iter().filter(|i| matches!(i.what, What::PopOpen | What::UpdNow)).map(|i| i.r).next()) {
            let nw = paint::width(&n, style(13.0 * s)).min(230.0 * s);
            c.text(&n, R::new(first.x - 6.0 * s - nw, first.y, nw, first.h), style(13.0 * s), t.muted);
        }
        if self.f.incog && !l.setup {
            if let Some(u) = self.items[0].iter().find(|i| i.what == What::Url) {
                let bw = paint::width("Incognito", style(11.0 * s).semi()) + 20.0 * s;
                let r = R::new(u.r.x - 6.0 * s - bw, u.r.y + 5.0 * s, bw, 24.0 * s);
                c.round(r, 12.0 * s, (0x5b, 0x3d, 0x9a));
                c.text("Incognito", r, style(11.0 * s).semi().center(), (255, 255, 255));
            }
        }
    }

    fn draw_item(&self, c: &mut Canvas, i: &Item) {
        let (t, s) = (&self.t, self.look.scale);
        let r = i.r;
        if r.w <= 0.0 || !c.sees(r) {
            return;
        }
        let hot = self.is_hot(Part::Bar, &i.what);
        // (the round buttons)
        let back = |c: &mut Canvas| {
            if hot {
                c.round(r, 17.0 * s, t.panel2)
            }
        };
        let fore = if hot { t.text } else { t.muted };
        let mid = |z: f32| R::new(r.x + (r.w - z * s) / 2.0, r.y + (r.h - z * s) / 2.0, z * s, z * s);
        match &i.what {
            What::Tab(n) => self.draw_tab(c, *n, r),
            What::TabClose(n) | What::TabGroup(n) => {
                let on = self.tabs[*n].id == self.f.active || self.tab_hot(*n);
                if on {
                    if hot {
                        c.round(r, 6.0 * s, mix(t.panel2, t.text, 0.12));
                    }
                    let close = matches!(i.what, What::TabClose(_));
                    c.icon(if close { CROSS } else { LINES }, mid(if close { 14.0 } else { 12.0 }), fore, Some(if close { 1.8 } else { 1.6 }));
                }
            }
            What::Head(n) => {
                let g = &self.groups[*n];
                c.round(r, 12.0 * s, g.color);
                let dark = (0x20, 0x21, 0x24);
                c.icon(if g.collapsed { SHUT } else { OPEN }, R::new(r.x + 6.0 * s, r.y + 5.0 * s, 14.0 * s, 14.0 * s), dark, None);
                c.text(&head_text(g), R::new(r.x + 22.0 * s, r.y, r.w - 44.0 * s, r.h), style(12.0 * s).bold(), dark);
            }
            What::HeadClose(n) => {
                if hot {
                    c.round(r, 6.0 * s, mix(self.groups[*n].color, (0, 0, 0), 0.13));
                }
                c.icon(CROSS, mid(13.0), if hot { (0, 0, 0) } else { mix((0x20, 0x21, 0x24), self.groups[*n].color, 0.3) }, Some(2.0));
            }
            What::New | What::Incog => {
                if hot {
                    c.round(r, 8.0 * s, t.panel2);
                }
                if i.what == What::New {
                    c.icon(PLUS, mid(17.0), if hot { t.text } else { t.acc }, Some(2.0));
                } else {
                    c.icon(GLASSES, mid(18.0), fore, None);
                }
            }
            What::Min | What::Max | What::Close => {
                if hot {
                    c.fill(r, if i.what == What::Close { (0xe8, 0x11, 0x23) } else { t.panel2 });
                }
                let sign = match i.what {
                    What::Min => DASH,
                    What::Max => SQUARE,
                    _ => CROSS,
                };
                c.icon(sign, mid(18.0), if hot && i.what == What::Close { (255, 255, 255) } else { fore }, Some(1.4));
            }
            What::Sign(g, line) => {
                back(c);
                c.icon(g, mid(18.0), fore, line.then_some(1.9));
            }
            What::Icon(d) => {
                back(c);
                c.icon(d, mid(18.0), fore, None);
            }
            What::Shield => {
                back(c);
                c.icon(SHIELD, mid(18.0), if hot { t.text } else if self.f.shield { t.acc } else { mix(t.muted, t.panel, 0.4) }, None);
            }
            What::Star => {
                back(c);
                c.icon(STAR, mid(18.0), if self.f.starred { t.acc } else { fore }, (!self.f.starred).then_some(1.7));
            }
            What::Zoom => {
                c.round(r, 14.0 * s, t.panel2);
                c.text(&format!("{}%", self.f.zoom), r, style(12.0 * s).bold().center(), t.acc);
            }
            What::Vol => {
                back(c);
                c.icon(SOUND, mid(18.0), if self.f.vol > 100 { t.acc } else { fore }, None);
            }
            What::Slider => {
                let k = (self.f.vol - 100) as f32 / 500.0;
                let bar = R::new(r.x, r.y + r.h / 2.0 - 3.0 * s, 130.0 * s, 6.0 * s);
                c.round(bar, 3.0 * s, t.line);
                let x = r.x + 9.0 * s + k * 112.0 * s;
                c.round(R::new(bar.x, bar.y, x - bar.x, bar.h), 3.0 * s, t.acc);
                c.round(R::new(x - 10.0 * s, r.y + r.h / 2.0 - 10.0 * s, 20.0 * s, 20.0 * s), 10.0 * s, t.acc);
                c.frame(R::new(x - 9.0 * s, r.y + r.h / 2.0 - 9.0 * s, 18.0 * s, 18.0 * s), 9.0 * s, 2.0 * s, t.panel, None);
                c.text(&self.vol_text(), R::new(r.x + 138.0 * s, r.y, r.w - 136.0 * s, r.h), style(12.0 * s).bold(), t.acc);
            }
            What::Dots => {
                back(c);
                let on = !self.f.panel.is_empty() || self.f.menu;
                c.icon(DOTS, mid(20.0), if hot { t.text } else if on { t.acc } else { t.muted }, None);
                if self.f.restart || self.f.dl_active {
                    c.round(R::new(r.right() - 12.0 * s, r.y + 4.0 * s, 8.0 * s, 8.0 * s), 4.0 * s, red(t));
                }
            }
            What::Mem => {
                if hot {
                    c.round(r, 9.0 * s, t.panel2);
                }
                let (n, u) = mem_text(self.mem);
                let uw = paint::width(u, style(11.0 * s));
                c.text(u, R::new(r.right() - 10.0 * s - uw, r.y + 1.0 * s, uw + 1.0, r.h), style(11.0 * s), t.muted);
                c.text(&n, R::new(r.x, r.y, r.w - 15.0 * s - uw, r.h), style(13.0 * s).right(), t.text);
            }
            What::Url => {
                let on = unsafe { GetFocus() } == self.url;
                c.round(r, 17.0 * s, if on { t.bg } else { t.panel2 });
                if on {
                    c.frame(r, 17.0 * s, 1.0 * s, t.acc, None);
                }
            }
            What::Menu(p, label) => {
                if hot {
                    c.round(r, 9.0 * s, t.panel2);
                }
                let dot = (*p == "settings" && self.f.restart) || (*p == "downloads" && self.f.dl_active);
                c.text(label, R::new(r.x + 12.0 * s, r.y, r.w, r.h), style(13.0 * s), if self.f.panel == *p { t.acc } else { t.text });
                if dot {
                    c.round(R::new(r.right() - 20.0 * s, r.y + r.h / 2.0 - 4.0 * s, 8.0 * s, 8.0 * s), 4.0 * s, red(t));
                }
            }
            What::Pin => {
                let off = i.cmd.is_null();
                if hot && !off {
                    c.round(r, 9.0 * s, t.panel2);
                }
                c.text(if self.f.pinned { "On the home page" } else { "Add to home page" }, r, style(13.0 * s).center(), if off { mix(t.text, t.panel, 0.55) } else { t.text });
            }
            What::PopOpen | What::PopAlways | What::UpdNow | What::UpdLater => {
                let label = match i.what {
                    What::PopOpen => "Open",
                    What::PopAlways => "Always allow here",
                    What::UpdNow => "Restart now",
                    _ => "Later",
                };
                c.round(r, 8.0 * s, t.panel2);
                c.text(label, r, style(13.0 * s).center(), if hot { t.acc } else { t.text });
            }
            _ => {}
        }
    }

    fn tab_hot(&self, n: usize) -> bool {
        matches!(&self.hot, Some((Part::Bar, What::Tab(i) | What::TabClose(i) | What::TabGroup(i))) if *i == n)
    }

    fn draw_tab(&self, c: &mut Canvas, n: usize, r: R) {
        let (t, s) = (&self.t, self.look.scale);
        let tab = &self.tabs[n];
        let (on, hot) = (tab.id == self.f.active, self.tab_hot(n));
        if on || hot {
            c.round4(r, [9.0 * s, 9.0 * s, 0.0, 0.0], if on { t.panel } else { t.panel2 }, 1.0);
        }
        if let Some(g) = self.groups.iter().find(|g| g.id == tab.group) {
            c.fill(R::new(r.x, r.bottom() - 3.0 * s, r.w, 3.0 * s), g.color);
        }
        let ic = R::new(r.x + 10.0 * s, r.y + 7.0 * s, 20.0 * s, 20.0 * s);
        let (b, f) = if tab.incog { ((0x5b, 0x3d, 0x9a), (255, 255, 255)) } else if on { (t.acc, t.acct) } else { (t.panel2, t.acc) };
        c.round(ic, 6.0 * s, b);
        if tab.incog {
            c.icon(GLASSES, ic.inset(3.0 * s), f, None);
        } else {
            c.text(&tab.letter, ic, style(11.0 * s).bold().center(), f);
        }
        // the buttons are there only under the mouse and in front; otherwise the title has their place
        let mut e = r.right() - if !(on || hot) { 8.0 } else if r.w >= 130.0 * s { 6.0 + 48.0 + 8.0 } else { 6.0 + 20.0 + 4.0 } * s;
        if tab.muted {
            c.icon(MUTED, R::new(e - 14.0 * s, r.y + 10.0 * s, 14.0 * s, 14.0 * s), t.muted, Some(2.0));
            e -= 22.0 * s;
        }
        let x = ic.right() + 8.0 * s;
        let fore = if on || hot { t.text } else { t.muted };
        let mut st = style(13.0 * s);
        if tab.asleep {
            st = st.italic();
        }
        c.text(&tab.title, R::new(x, r.y, e - x, r.h), st, if tab.asleep { mix(fore, t.bg, 0.45) } else { fore });
    }

    /// Tells the player how large the home page is.
    fn film_look(&self) {
        if let Some(f) = self.film.as_ref().filter(|_| self.look.home) {
            f.look(self.look.w.max(1) as usize, (self.look.h - top(&self.look) - bottom(&self.look)).max(1) as usize, self.dim, self.t.bg);
        }
    }
    /// The part of the home page where something lies over the wallpaper.
    fn over_area(&self) -> RECT {
        let s = self.look.scale;
        let (w, h) = (self.look.w, self.look.h - top(&self.look) - bottom(&self.look));
        let mut a = R::new(w as f32 / 2.0 - 280.0 * s, h as f32, 560.0 * s, 0.0);
        if self.drag.is_some_and(|d| d.3) {
            return RECT { left: 0, top: 0, right: w, bottom: h };
        }
        if let Some(n) = self.note_at() {
            a = R::new(a.x.min(n.x), n.y, a.right().max(n.right()) - a.x.min(n.x), n.h);
        }
        for i in &self.items[1] {
            let (x, y) = (a.x.min(i.r.x), a.y.min(i.r.y - 170.0 * s * (i.what == What::Search) as u8 as f32));
            a = R::new(x, y, a.right().max(i.r.right()) - x, a.bottom().max(i.r.bottom()) - y);
        }
        let a = R::new(a.x - 6.0 * s, a.y - 6.0 * s, a.w + 12.0 * s, a.h + 12.0 * s).rect();
        RECT { left: a.left.clamp(0, w), top: a.top.clamp(0, h), right: a.right.clamp(0, w), bottom: a.bottom.clamp(0, h) }
    }
    /// What lies over the film has changed.
    fn film_over(&self) {
        if let Some(f) = &self.film {
            if let Some(o) = paint::over(self.over_area(), |c| self.draw_home_top(c)) {
                f.over(o);
            }
        }
    }

    fn draw_home(&mut self, c: &mut Canvas) {
        let (w, h) = (self.look.w as f32, (self.look.h - top(&self.look) - bottom(&self.look)) as f32);
        if let Some(raw) = self.wall.as_ref() {
            let (pw, ph) = (w.max(1.0) as u32, h.max(1.0) as u32);
            if self.wall_fit.as_ref().map(|p| (p.width(), p.height())) != Some((pw, ph)) {
                let mut p = paint::picture(&raw.rgba, raw.w, raw.h, pw, ph, true);
                if let Some(p) = &mut p {
                    // a veil of the theme's background, so that the text is easy to read
                    let (k, b) = ((self.dim * 256.0) as u32, [self.t.bg.2 as u32, self.t.bg.1 as u32, self.t.bg.0 as u32]);
                    for px in p.data_mut().chunks_exact_mut(4) {
                        for (v, b) in px.iter_mut().zip(b) {
                            *v = ((*v as u32 * (256 - k) + b * k) >> 8) as u8;
                        }
                        px[3] = 255;
                    }
                }
                self.wall_fit = p;
            }
        }
        let t = &self.t;
        match &self.wall_fit {
            Some(p) if self.wall.is_some() => c.image(p, 0.0, 0.0, 0.0),
            _ => {
                let lights = [(w, h, w * 0.42, h * 0.62, turn(t.acc, -45.0), 0.34), (0.0, 0.0, w * 0.52, h * 0.34, t.acc, 0.22), (0.0, h * 0.3, w * 0.34, h * 0.95, t.acc, 0.34)];
                c.lights(t.bg, &lights);
            }
        }
        self.draw_home_top(c);
    }

    fn draw_home_top(&self, c: &mut Canvas) {
        let (t, s) = (&self.t, self.look.scale);
        let w = self.look.w as f32;
        let walled = self.wall.is_some() || self.film.is_some();
        let Some(q) = self.items[1].iter().find(|i| i.what == What::Search).map(|i| i.r) else { return };
        let mut y = q.y - 26.0 * s;
        if self.f.incog {
            let st = style(14.0 * s).center().wrap();
            let r = R::new((w - 520.0 * s) / 2.0, y - 42.0 * s, 520.0 * s, 42.0 * s);
            if walled {
                c.round4(R::new(r.x - 14.0 * s, r.y - 6.0 * s, r.w + 28.0 * s, r.h + 12.0 * s), [14.0 * s; 4], t.panel, 0.85);
            }
            c.text("You are in an incognito tab. Pages you visit here are not saved to history, and their cookies are discarded when the last incognito tab closes.", r, st, if walled { t.text } else { t.muted });
            y -= 58.0 * s;
        }
        let st = style(52.0 * s).bold().space(-1.0 * s);
        let (a, b) = (paint::width("Inte", st), paint::width("rust", st));
        let hr = R::new((w - a - b) / 2.0, y - 69.0 * s, a + 4.0 * s, 69.0 * s);
        if walled {
            c.glow(w / 2.0, hr.y + hr.h / 2.0, (a + b) * 0.8, hr.h * 0.85, t.bg, 0.28);
        }
        c.text("Inte", hr, st, t.text);
        c.text("rust", R::new(hr.x + a, hr.y, b + 4.0 * s, hr.h), st, t.acc);

        let on = unsafe { GetFocus() } == self.q;
        c.round(q, 27.0 * s, if on { t.panel } else { t.panel2 });
        if on {
            c.frame(q, 27.0 * s, 1.0 * s, t.acc, None);
        }
        let held = self.drag.filter(|d| d.3);
        let over = held.and_then(|(n, from, now, _)| self.items[1].iter().find(|i| i.what == What::Site(n)).map(|i| (n, R::new(i.r.x + now.0 - from.0, i.r.y + now.1 - from.1, i.r.w, i.r.h))));
        c.cover = over.map(|o| o.1);
        for i in &self.items[1] {
            let hot = self.is_hot(Part::Home, &i.what);
            let mut r = i.r;
            if !c.sees(R::new(r.x, r.y - 4.0 * s, r.w, r.h + 4.0 * s)) {
                continue;
            }
            // the round buttons with words
            let button = |c: &mut Canvas, l: &str, on: bool| {
                if on {
                    c.round(r, 14.0 * s, t.acc);
                } else if hot || walled || self.editing {
                    c.round(r, 14.0 * s, t.panel2);
                }
                let f = if on { t.acct } else if hot && self.editing { t.acc } else if hot || walled || self.editing { t.text } else { t.muted };
                c.text(l, r, style(13.0 * s).center(), f);
            };
            match &i.what {
                What::Site(n) => {
                    let gone = held.is_some_and(|d| d.0 == *n);
                    if hot && !self.editing {
                        r.y -= 3.0 * s;
                    }
                    let to = held.is_some_and(|d| d.0 != *n && r.has(d.2 .0, d.2 .1));
                    if gone {
                        c.frame(r, 16.0 * s, 1.0 * s, t.muted, Some(3.0 * s));
                    } else {
                        self.draw_site(c, *n, r, hot || to || self.editing, self.editing && !to);
                    }
                }
                What::Add => {
                    if hot {
                        r.y -= 3.0 * s;
                    }
                    c.round(r, 16.0 * s, t.panel);
                    c.frame(r, 16.0 * s, 1.0 * s, if hot { t.acc } else { t.line }, None);
                    let p = R::new(r.x + (r.w - 38.0 * s) / 2.0, r.y + 15.0 * s, 38.0 * s, 38.0 * s);
                    c.frame(p, 12.0 * s, 1.0 * s, t.muted, Some(3.0 * s));
                    c.icon(PLUS, p.inset(10.0 * s), t.muted, Some(2.0));
                    c.text("Add site", R::new(r.x + 7.0 * s, p.bottom() + 7.0 * s, r.w - 14.0 * s, 18.0 * s), style(12.0 * s).center(), t.muted);
                }
                What::WallSet => button(c, if self.f.wallpaper { "Change wallpaper" } else { "Choose wallpaper" }, false),
                What::WallDel => button(c, "Remove wallpaper", false),
                What::Cust => button(c, if self.editing { "Done" } else { "Customize" }, self.editing),
                _ => {}
            }
        }
        if self.editing {
            for i in self.items[1].iter().filter(|i| matches!(i.what, What::Rm(n) if held.is_none_or(|d| d.0 != n))) {
                let hot = self.is_hot(Part::Home, &i.what);
                c.round(i.r, 11.0 * s, if hot { (0xea, 0x43, 0x35) } else { (0xd9, 0x30, 0x25) });
                c.icon(CROSS, i.r.inset(4.0 * s), (255, 255, 255), Some(2.4));
            }
            let words = |c: &mut Canvas, l: &str, y: f32, f: Rgb| {
                let tw = paint::width(l, style(12.0 * s)) + 28.0 * s;
                let r = R::new((w - tw) / 2.0, y, tw, 28.0 * s);
                if walled {
                    c.round4(r, [14.0 * s; 4], t.panel, 0.9);
                }
                c.text(l, r, style(12.0 * s).center(), f);
            };
            if let Some(b) = self.items[1].iter().find(|i| i.what == What::WallSet) {
                words(c, "Click a site to change it. Drag to reorder.", b.r.y - 44.0 * s, if walled { t.text } else { t.muted });
                if !self.home_err.is_empty() {
                    words(c, &self.home_err, b.r.bottom() + 12.0 * s, red(t));
                }
            }
        }
        if let Some(r) = self.note_at() {
            c.round4(r, [14.0 * s; 4], t.panel, 0.9);
            c.text(&self.home_note, r, style(12.0 * s).center(), t.muted);
        }
        c.cover = None;
        if let Some((n, r)) = over {
            self.draw_site(c, n, r, true, false);
        }
    }

    fn draw_site(&self, c: &mut Canvas, n: usize, r: R, on: bool, dash: bool) {
        let (t, s) = (&self.t, self.look.scale);
        let Some(x) = self.sites.get(n) else { return };
        c.round(r, 16.0 * s, t.panel);
        c.frame(r, 16.0 * s, 1.0 * s, if on { t.acc } else { t.line }, dash.then_some(3.0 * s));
        let p = R::new(r.x + (r.w - 38.0 * s) / 2.0, r.y + 15.0 * s, 38.0 * s, 38.0 * s);
        match &x.pic {
            Some(m) => c.image(m, p.x.round(), p.y.round(), 12.0 * s),
            None => form::letter(c, p, &x.letter, x.color, t, s),
        }
        c.text(&x.name, R::new(r.x + 7.0 * s, p.bottom() + 7.0 * s, r.w - 14.0 * s, 18.0 * s), style(12.0 * s).center(), t.muted);
    }

    /// Where the note at the bottom of the home page is, if there is one.
    fn note_at(&self) -> Option<R> {
        if self.home_note.is_empty() {
            return None;
        }
        let s = self.look.scale;
        let tw = paint::width(&self.home_note, style(12.0 * s)) + 28.0 * s;
        let h = (self.look.h - top(&self.look) - bottom(&self.look)) as f32;
        Some(R::new((self.look.w as f32 - tw) / 2.0, h - 18.0 * s - 28.0 * s, tw, 28.0 * s))
    }

    fn draw_shelf(&self, c: &mut Canvas) {
        let (t, s) = (&self.t, self.look.scale);
        let w = self.look.w as f32;
        c.fill(R::new(0.0, 0.0, w, 1.0), t.line);
        if self.power.is_some() {
            c.text(&self.power_text(), R::new(16.0 * s, 12.0 * s, w, 36.0 * s), style(13.0 * s), t.text);
        }
        for i in self.items[2].iter().rev() {
            let hot = self.is_hot(Part::Shelf, &i.what);
            let r = i.r;
            match &i.what {
                What::ShelfClose => {
                    if hot {
                        c.round(r, 17.0 * s, t.panel2);
                    }
                    c.icon(CROSS, r.inset(8.0 * s), if hot { t.text } else { t.muted }, Some(1.8));
                }
                What::PowerStop => {
                    c.round(r, 8.0 * s, t.panel2);
                    c.frame(r, 8.0 * s, 1.0 * s, if hot { t.acc } else { t.line }, None);
                    c.text("Cancel", r, style(13.0 * s).center(), t.text);
                }
                What::More => c.text(&format!("+{} more", self.cards_n - self.cards_n.min(if w / s < 900.0 { 2 } else { 3 })), r, style(12.0 * s).center(), if hot { t.text } else { t.muted }),
                What::CardBtn(_, label) => {
                    if hot {
                        c.round(r, 7.0 * s, t.line);
                    }
                    c.text(label, r, style(12.0 * s).center(), t.text);
                }
                What::Card(n) => {
                    let end = self.items[2].iter().filter(|b| matches!(&b.what, What::CardBtn(m, _) if m == n)).map(|b| b.r.x).fold(r.right(), f32::min);
                    draw_card(c, r, end, &self.cards[*n], self.f.sched.then_some(self.f.sched_from), t, s, self.unk);
                }
                _ => {}
            }
        }
    }

}

fn mem_text(mb: u64) -> (String, &'static str) {
    if mb >= 1000 {
        (format!("{:.1}", mb as f64 / 1024.0), "GB")
    } else {
        (mb.to_string(), "MB")
    }
}
fn head_text(g: &GroupV) -> String {
    format!("{} ({})", g.name, g.n)
}
/// What a download says about itself. `sched`: the minute of the day when those saved for later begin.
pub fn card_text(x: &Value, sched: Option<i64>) -> String {
    let n = |k: &str| x[k].as_f64().unwrap_or(0.0);
    let (got, total, speed) = (n("got"), n("total"), n("speed"));
    let known = total > 0.0;
    let amount = if known { format!("{} of {}", fs(got), fs(total)) } else { fs(got) };
    let note = x["note"].as_str().unwrap_or("");
    match x["state"].as_str().unwrap_or("") {
        "done" => format!("{} \u{b7} Done", fs(total.max(got))),
        "paused" => format!("Paused \u{b7} {amount}"),
        "queued" if x["later"] == true => {
            if let Some(m) = sched {
                format!("Saved for {:02}:{:02}", m / 60, m % 60)
            } else {
                "Saved for later".into()
            }
        }
        "queued" => "Waiting for its turn".into(),
        "waiting" => format!("Connection lost, trying again \u{b7} {amount}"),
        "failed" if x["new_link"] == true && !note.starts_with("Start") && !note.starts_with("That") => "Link expired or refused".into(),
        "failed" => if note.is_empty() { "Download failed".into() } else { note.into() },
        _ => {
            let mut t = amount;
            if speed > 0.0 {
                t += &format!(" \u{b7} {}/s", fs(speed.round()));
                if known {
                    t += &format!(" \u{b7} {}", left((total - got) / speed));
                }
            }
            if n("limit") > 0.0 {
                t += " \u{b7} limited";
            }
            t
        }
    }
}

/// A download: its name, how far it is, and a bar below. `end`: where its buttons begin; `unk`: counts on
/// while the size is not known, which moves the bar.
#[allow(clippy::too_many_arguments)]
pub fn draw_card(c: &mut Canvas, r: R, end: f32, x: &Value, sched: Option<i64>, t: &Theme, s: f32, unk: u32) {
    c.round(r, 10.0 * s, t.panel2);
    let st = x["state"].as_str().unwrap_or("");
    // (in the list there is a little more room than in the bar)
    let more = r.h / s - 44.0;
    let tr = R::new(r.x + (12.0 + more * 0.4) * s, r.y + (3.0 + more / 2.0) * s, end - r.x - (22.0 + more * 0.4) * s, 18.0 * s);
    c.text(x["name"].as_str().unwrap_or(""), tr, style(13.0 * s), t.text);
    c.text(&card_text(x, sched), R::new(tr.x, tr.bottom(), tr.w, 16.0 * s), style(11.0 * s), if st == "failed" { red(t) } else { t.muted });
    if ["done", "failed", "queued"].contains(&st) {
        return;
    }
    let b = R::new(r.x + 4.0 * s, r.bottom() - 3.0 * s, r.w - 8.0 * s, 3.0 * s);
    c.round(b, 1.5 * s, t.line);
    let (got, total) = (x["got"].as_f64().unwrap_or(0.0), x["total"].as_f64().unwrap_or(0.0));
    let col = if st == "downloading" { t.acc } else { t.muted };
    if total > 0.0 {
        c.round(R::new(b.x, b.y, b.w * (got / total).min(1.0) as f32, b.h), 1.5 * s, col);
    } else if st == "downloading" {
        let k = (unk % 8) as f32 / 8.0;
        c.round(R::new(b.x + b.w * 0.8 * k, b.y, b.w * 0.2, b.h), 1.5 * s, col);
    }
}
pub fn card_buttons(x: &Value) -> Vec<(&'static str, Value)> {
    let id = x["id"].clone();
    let go = |a: &str| json!({"c": "dl_do", "a": a, "id": id});
    match x["state"].as_str().unwrap_or("") {
        "downloading" | "waiting" => vec![("Pause", go("pause")), ("Cancel", go("cancel"))],
        "paused" => vec![("Resume", go("resume")), ("Cancel", go("cancel"))],
        "queued" => vec![("Start now", go("now")), ("Remove", go("cancel"))],
        "done" => vec![("Open", json!({"c": "dl_open", "id": id})), ("Show in folder", json!({"c": "dl_show", "id": id}))],
        _ => {
            let mut v = Vec::new();
            if x["new_link"] == true && x["engine"] == true {
                v.push(("Get new link", go("newlink")));
            }
            if x["can_resume"] == true {
                v.push(("Try again", go("resume")));
            }
            v.push(("Remove", go("cancel")));
            v
        }
    }
}
pub fn card_ctx(x: &Value) -> Vec<Value> {
    let id = x["id"].clone();
    let go = |a: &str, n: u64| json!({"c": "dl_do", "id": id, "a": a, "n": n});
    let st = x["state"].as_str().unwrap_or("");
    if st == "done" {
        return vec![json!(["Open", {"c": "dl_open", "id": id}]), json!(["Show in folder", {"c": "dl_show", "id": id}])];
    }
    let mut m = Vec::new();
    match st {
        "downloading" | "waiting" => m.push(json!(["Pause", go("pause", 0)])),
        "queued" => m.push(json!(["Start now", go("now", 0)])),
        _ if x["can_resume"] == true => m.push(json!(["Resume", go("resume", 0)])),
        _ => {}
    }
    if x["engine"] == true {
        let now = x["limit"].as_u64().unwrap_or(0);
        let l: Vec<Value> = [(0, "No limit"), (500_000, "500 KB/s"), (1_000_000, "1 MB/s"), (2_000_000, "2 MB/s"), (5_000_000, "5 MB/s"), (10_000_000, "10 MB/s")]
            .iter()
            .map(|(v, t)| json!([t, go("limit", *v), *v == now]))
            .collect();
        m.push(json!(["Speed limit", l]));
        if !(x["later"] == true && st == "queued") {
            m.push(json!(["Download later", go("later", 0)]));
        }
        if st == "failed" || st == "paused" {
            m.push(json!(["Get new link", go("newlink", 0)]));
        }
    }
    m.push(json!("-"));
    m.push(json!(["Cancel and delete", go("cancel", 0)]));
    m
}

/// The colour beside `c` on the colour wheel (as CSS's oklch).
fn turn(c: Rgb, by: f32) -> Rgb {
    let lin = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    let out = |v: f32| ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b) = (lin(c.0), lin(c.1), lin(c.2));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let (ll, a, bb) = (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
    let (ch, h) = (a.hypot(bb), bb.atan2(a) + by.to_radians());
    let (a, bb) = (ch * h.cos(), ch * h.sin());
    let l = (ll + 0.396_337_78 * a + 0.215_803_76 * bb).powi(3);
    let m = (ll - 0.105_561_346 * a - 0.063_854_17 * bb).powi(3);
    let s = (ll - 0.089_484_18 * a - 1.291_485_5 * bb).powi(3);
    (out(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s), out(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s), out(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s))
}

// ------------------------------------------------------------------ the keyboard

/// The browser's shortcuts.
fn shortcut(k: VIRTUAL_KEY) -> Option<String> {
    let (c, a, sh) = (down(VK_CONTROL), down(VK_MENU), down(VK_SHIFT));
    let s = |x: &str| Some(x.to_string());
    match k {
        VK_F11 => return s("fullscreen"),
        VK_F12 => return s("devtools"),
        VK_F6 => return s("url"),
        VK_F5 => return s("reload"),
        VK_LEFT if a && !c => return s("back"),
        VK_RIGHT if a && !c => return s("forward"),
        VK_D if a && !c => return s("url"),
        _ => {}
    }
    if !c || a {
        return None; // (Ctrl+Alt is AltGr, which types letters)
    }
    match k {
        VK_TAB => return s(if sh { "prevtab" } else { "nexttab" }),
        VK_NEXT => return s("nexttab"),
        VK_PRIOR => return s("prevtab"),
        VK_I if sh => return s("devtools"),
        VK_R => return s("reload"),
        VK_T if sh => return s("reopen"),
        VK_N if sh => return s("incog"),
        VK_O if sh => return s("bookmarks"),
        VK_OEM_PLUS | VK_ADD => return s("zoomin"),
        VK_OEM_MINUS | VK_SUBTRACT => return s("zoomout"),
        VK_0 | VK_NUMPAD0 if !sh => return s("zoomreset"),
        _ => {}
    }
    if sh {
        return None;
    }
    if (VK_1.0..=VK_9.0).contains(&k.0) {
        return Some(format!("tab{}", k.0 - VK_0.0));
    }
    s(match k {
        VK_T => "newtab",
        VK_W | VK_F4 => "closetab",
        VK_L => "url",
        VK_H => "history",
        VK_J => "downloads",
        VK_D => "bookmark",
        VK_B => "bookmarks",
        VK_OEM_COMMA => "settings",
        _ => return None,
    })
}

/// True: the key was for the browser.
pub fn key(k: VIRTUAL_KEY) -> bool {
    if k == VK_ESCAPE {
        // out of "Customize"
        let left = with(|n| {
            let on = n.look.home && n.editing && !n.f.menu;
            if on {
                n.leave_edit();
            }
            on
        });
        if left == Some(true) {
            refresh();
            return true;
        }
        let cmd = with(|n| if n.f.menu { json!({"c": "menu_close"}) } else if !n.f.panel.is_empty() { json!({"c": "panel", "name": n.f.panel}) } else { Value::Null });
        return match cmd {
            Some(v) if !v.is_null() => {
                run(vec![Do::Send(v)]);
                true
            }
            _ => false,
        };
    }
    match shortcut(k) {
        Some(x) => {
            run(vec![Do::Send(json!({"c": "key", "k": x}))]);
            true
        }
        None => false,
    }
}

/// Commands that the address box carries out itself.
fn edit_cmd(m: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(m) else { return false };
    if let Some(i) = v["form"].as_i64() {
        run(vec![Do::Form(i)]);
        return true;
    }
    let Some(what) = v["edit"].as_str() else { return false };
    let h = HWND(v["h"].as_i64().unwrap_or(0) as isize as _);
    unsafe {
        let _ = SetFocus(h);
        match what {
            "undo" => {
                SendMessageW(h, WM_UNDO, WPARAM(0), LPARAM(0));
            }
            "cut" => {
                SendMessageW(h, WM_CUT, WPARAM(0), LPARAM(0));
            }
            "copy" => {
                SendMessageW(h, WM_COPY, WPARAM(0), LPARAM(0));
            }
            "del" => {
                SendMessageW(h, WM_CLEAR, WPARAM(0), LPARAM(0));
            }
            "all" => {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            "paste" | "go" => {
                if what == "go" {
                    SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
                }
                SendMessageW(h, WM_PASTE, WPARAM(0), LPARAM(0));
                if what == "go" {
                    enter(h);
                }
            }
            _ => {}
        }
    }
    true
}

fn enter(h: HWND) {
    let t = menu::text_of(h).trim().to_string();
    if !t.is_empty() {
        run(vec![Do::Send(json!({"c": "nav", "q": t}))]);
    }
}

/// Ctrl+Backspace takes away the word before the caret. True: that was it.
pub fn word_back(h: HWND, k: VIRTUAL_KEY) -> bool {
    if k != VK_BACK || !down(VK_CONTROL) {
        return false;
    }
    unsafe {
        // the word before the caret
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL_, WPARAM(&mut a as *mut _ as usize), LPARAM(&mut b as *mut _ as isize));
        if a == b {
            let t: Vec<u16> = menu::text_of(h).encode_utf16().collect();
            let word = |c: u16| char::from_u32(c as u32).map_or(true, |c| c.is_alphanumeric());
            let mut i = a as usize;
            while i > 0 && !word(t[i - 1]) {
                i -= 1;
            }
            while i > 0 && word(t[i - 1]) {
                i -= 1;
            }
            SendMessageW(h, EM_SETSEL, WPARAM(i), LPARAM(b as isize));
        }
        SendMessageW(h, WM_CLEAR, WPARAM(0), LPARAM(0));
    }
    true
}

/// The menu of a text box. `id`: 1 the address, 2 the search of the home page, 0 another one.
pub fn edit_menu(h: HWND, id: usize, l: LPARAM) {
    unsafe {
        let mut p = POINT { x: x_of(l), y: y_of(l) };
        if l.0 == -1 {
            p = POINT { x: 10, y: 20 };
            let _ = ClientToScreen(h, &mut p);
        }
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL_, WPARAM(&mut a as *mut _ as usize), LPARAM(&mut b as *mut _ as isize));
        let hh = h.0 as i64;
        let e = |label: &str, what: &str| json!([label, {"edit": what, "h": hh}]);
        let mut items = Vec::new();
        if SendMessageW(h, EM_CANUNDO_, WPARAM(0), LPARAM(0)).0 != 0 {
            items.extend([e("Undo", "undo"), json!("-")]);
        }
        if a != b {
            items.extend([e("Cut", "cut"), e("Copy", "copy")]);
        }
        if IsClipboardFormatAvailable_(13) {
            items.push(e("Paste", "paste"));
            if id > 0 {
                items.push(e(if id == 1 { "Paste and go" } else { "Paste and search" }, "go"));
            }
        }
        if a != b {
            items.push(e("Delete", "del"));
        }
        if GetWindowTextLengthW(h) > 0 {
            if !items.is_empty() {
                items.push(json!("-"));
            }
            items.push(e("Select all", "all"));
        }
        run(vec![Do::Menu(items, None, p, h)]);
    }
}

/// A menu where the mouse is, or at `at` on the screen; afterwards the keyboard goes back to `back`.
pub fn popup(items: Vec<Value>, at: Option<POINT>, back: HWND) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    run(vec![Do::Menu(items, None, at.unwrap_or(p), back)]);
}

/// Explains what the mouse is on; "": nothing any more.
pub fn tip(text: &str) {
    with(|n| n.tip_text = text.into());
    if text.is_empty() {
        hide_tip();
    } else {
        show_tip();
    }
}

/// The edges belong to the window: there it is made larger or smaller. `x`, `y`: on the screen.
pub fn at_edge(x: i32, y: i32) -> bool {
    let Some((me, s, full)) = with(|n| (n.me, n.look.scale, n.look.full)) else { return false };
    unsafe {
        if full || IsZoomed(me).as_bool() {
            return false;
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(me, &mut r);
        let d = (5.0 * s).ceil() as i32;
        x < r.left + d || x >= r.right - d || y < r.top + d || y >= r.bottom - d
    }
}

unsafe extern "system" fn edit_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let k = VIRTUAL_KEY(w.0 as u16);
            if k == VK_RETURN {
                enter(h);
                return LRESULT(0);
            }
            if key(k) {
                return LRESULT(0);
            }
            if k == VK_ESCAPE {
                if id == 1 {
                    // back to the page's own address
                    if let Some(u) = with(|n| n.f.url.clone()) {
                        run(vec![Do::Text(h, u)]);
                        SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
                    }
                }
                return LRESULT(0);
            }
            if word_back(h, k) {
                return LRESULT(0);
            }
        }
        // the letters of shortcuts, Enter and Esc, which a text box answers with a sound
        WM_CHAR if w.0 < 32 && ![3, 8, 22, 24, 26].contains(&w.0) => {
            if w.0 == 1 {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            return LRESULT(0);
        }
        WM_CHAR if w.0 == 127 => return LRESULT(0),
        WM_SYSCHAR => return LRESULT(0),
        WM_LBUTTONDOWN if id == 1 && GetFocus() != h => {
            let _ = SetFocus(h);
            SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            return SendMessageW(GetParent(h).unwrap_or_default(), m, w, l);
        }
        WM_CONTEXTMENU => {
            edit_menu(h, id, l);
            return LRESULT(0);
        }
        _ => {}
    }
    let r = DefSubclassProc(h, m, w, l);
    match m {
        WM_SETFOCUS | WM_KILLFOCUS => {
            if id == 1 && m == WM_SETFOCUS {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            if let Ok(p) = GetParent(h) {
                let _ = InvalidateRect(p, None, false);
            }
            let _ = InvalidateRect(h, None, true);
            if m == WM_KILLFOCUS && w.0 == 0 && !menu::is_open() {
                with(|n| n.was = h);
            } else if m == WM_KILLFOCUS && id == 1 && !menu::is_open() {
                if let Some(u) = with(|n| n.f.url.clone()) {
                    run(vec![Do::Text(h, u)]);
                }
            }
        }
        WM_PAINT | WM_CHAR | WM_KEYDOWN | WM_SETTEXT | WM_PASTE | WM_CLEAR | WM_CUT | WM_UNDO if GetWindowTextLengthW(h) == 0 => {
            if let Some((c, f)) = with(|n| (n.t.muted, if id == 1 { n.font } else { n.font_q })) {
                hint(h, if id == 1 { "Search or enter address" } else { "Search the web or enter an address" }, c, f);
            }
        }
        _ => {}
    }
    r
}
#[allow(non_upper_case_globals)]
const EM_GETSEL_: u32 = 0x00B0;
#[allow(non_upper_case_globals)]
const EM_CANUNDO_: u32 = 0x00C6;
#[allow(non_snake_case)]
unsafe fn IsClipboardFormatAvailable_(f: u32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn IsClipboardFormatAvailable(f: u32) -> i32;
    }
    IsClipboardFormatAvailable(f) != 0
}

// ------------------------------------------------------------------ windows

fn part_of(h: HWND) -> Option<Part> {
    match unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } {
        1 => Some(Part::Bar),
        2 => Some(Part::Home),
        3 => Some(Part::Shelf),
        _ => None,
    }
}

fn hide_tip() {
    if let Some(h) = with(|n| n.tip) {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

fn show_tip() {
    let Some((h, t, s)) = with(|n| (n.tip, n.tip_text.clone(), n.look.scale)) else { return };
    if t.is_empty() || menu::is_open() {
        return;
    }
    let (w, hh) = paint::measure(&t, style(12.0 * s).wrap(), 420.0 * s);
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let (w, hh) = (w as i32 + (18.0 * s) as i32, hh.ceil() as i32 + (10.0 * s) as i32);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
        let y = p.y + (20.0 * s) as i32;
        let y = if y + hh > mi.rcWork.bottom { p.y - hh - (6.0 * s) as i32 } else { y };
        let _ = SetWindowPos(h, HWND_TOPMOST, (p.x).min(mi.rcWork.right - w).max(mi.rcWork.left), y, w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(h, None, false);
    }
}

unsafe extern "system" fn part_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        let c = &*(l.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, c.lpCreateParams as isize);
        return DefWindowProcW(h, m, w, l);
    }
    if m == WM_ERASEBKGND {
        return LRESULT(1);
    }
    let Some(p) = part_of(h) else {
        if m == WM_PAINT {
            let Some((t, s, text)) = with(|n| (n.t.clone(), n.look.scale, n.tip_text.clone())) else { return DefWindowProcW(h, m, w, l) };
            paint::painting(h, t.panel2, |c| {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let r = R::new(0.0, 0.0, r.right as f32, r.bottom as f32);
                c.frame(r, 0.0, 1.0, t.line, None);
                c.text(&text, R::new(9.0 * s, 0.0, r.w - 16.0 * s, r.h), style(12.0 * s).wrap(), t.text);
            });
            return LRESULT(0);
        }
        return DefWindowProcW(h, m, w, l);
    };
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
    match m {
        FILM => {
            with(|n| {
                let Some(f) = &n.film else { return };
                f.shown(|s| {
                    let dc = GetDC(h);
                    paint::film(dc, s);
                    ReleaseDC(h, dc);
                });
            });
            LRESULT(0)
        }
        WM_PAINT if p == Part::Home && with(|n| n.film.is_some()) == Some(true) => {
            with(|n| {
                n.film_look();
                n.film_over();
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                if n.film.as_ref().and_then(|f| f.shown(|s| paint::film(dc, s))).is_none() {
                    let b = CreateSolidBrush(paint::colorref(n.t.bg));
                    FillRect(dc, &ps.rcPaint, b);
                    let _ = DeleteObject(b);
                }
                let _ = EndPaint(h, &ps);
            });
            LRESULT(0)
        }
        WM_PAINT => {
            let back = with(|n| if p == Part::Shelf { n.t.panel } else { n.t.bg }).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|n| match p {
                    Part::Bar => n.draw_bar(c),
                    Part::Home => n.draw_home(c),
                    Part::Shelf => n.draw_shelf(c),
                });
            });
            LRESULT(0)
        }
        WM_NCHITTEST => {
            if at_edge(x_of(l), y_of(l)) {
                return LRESULT(HTTRANSPARENT as isize);
            }
            DefWindowProcW(h, m, w, l)
        }
        WM_MOUSEMOVE => {
            let todo = with(|n| {
                if n.vol_drag {
                    return n.slide(x, false);
                }
                if let Some(d) = n.drag.as_mut().filter(|_| p == Part::Home) {
                    d.2 = (x, y);
                    d.3 |= (x - d.1 .0).abs() + (y - d.1 .1).abs() > 5.0 * n.look.scale;
                    let _ = InvalidateRect(h, None, false);
                    return Vec::new();
                }
                if n.leave != Some(p) {
                    n.leave = Some(p);
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                n.hover(p, x, y);
                Vec::new()
            });
            run(todo.unwrap_or_default());
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // taken away in the middle of dragging a site
            if with(|n| n.drag.take().is_some()) == Some(true) {
                let _ = InvalidateRect(h, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(|n| {
                n.leave = None;
                n.hover(p, -1.0, -1.0);
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let todo = with(|n| n.press(p, x, y, m == WM_LBUTTONDBLCLK)).unwrap_or_default();
            run(todo);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let todo = with(|n| n.release(p, x, y)).unwrap_or_default();
            run(todo);
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let cmd = with(|n| n.at(p, x, y).map(|i| n.items[p as usize][i].mid.clone())).flatten();
            if let Some(c) = cmd.filter(|c| !c.is_null()) {
                run(vec![Do::Send(c)]);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let items = with(|n| n.at(p, x, y).map(|i| n.items[p as usize][i].ctx.clone())).flatten().unwrap_or_default();
            if !items.is_empty() {
                let mut pt = POINT { x: x as i32, y: y as i32 };
                let _ = ClientToScreen(h, &mut pt);
                run(vec![Do::Menu(items, None, pt, GetFocus())]);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let up = (w.0 >> 16) as i16 as f32 / 120.0;
            if w.0 & 8 != 0 {
                run(vec![Do::Send(json!({"c": "key", "k": if up > 0.0 { "zoomin" } else { "zoomout" }}))]);
                return LRESULT(0);
            }
            let moved = with(|n| match p {
                Part::Bar => {
                    let old = n.scroll;
                    n.scroll = (n.scroll - up * n.sc(100.0)).clamp(0.0, n.scroll_max);
                    old != n.scroll
                }
                Part::Home => {
                    let old = n.home_scroll;
                    n.home_scroll -= up * n.sc(80.0);
                    n.arrange_home();
                    old != n.home_scroll
                }
                _ => false,
            });
            if moved == Some(true) {
                refresh();
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match w.0 {
                1 => {
                    let _ = KillTimer(h, 1);
                    show_tip();
                }
                2 => {
                    // a note about a blocked popup stays for 12 seconds
                    let gone = with(|n| n.pop.as_ref().is_none_or(|p| p.1.elapsed() > Duration::from_secs(12)));
                    if gone == Some(true) {
                        let _ = KillTimer(h, 2);
                        with(|n| n.pop = None);
                        refresh();
                    }
                }
                3 => {
                    if with(|n| n.power.is_none()) == Some(true) {
                        let _ = KillTimer(h, 3);
                    }
                    with(|n| n.arrange_shelf());
                    let _ = InvalidateRect(h, None, false);
                }
                4 => {
                    let on = with(|n| {
                        n.unk += 1;
                        n.cards.iter().any(|c| c["state"] == "downloading" && c["total"].as_i64().unwrap_or(0) <= 0)
                    });
                    if on != Some(true) {
                        let _ = KillTimer(h, 4);
                    }
                    let _ = InvalidateRect(h, None, false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let r = with(|n| {
                let on = GetFocus() == HWND(l.0 as _);
                let (c, b) = match (p, on) {
                    (Part::Bar, true) => (n.t.bg, n.brush_q),
                    (Part::Home, true) => (n.t.panel, HBRUSH::default()),
                    _ => (n.t.panel2, n.brush),
                };
                (n.t.text, c, b)
            });
            if let Some((t, c, b)) = r {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, paint::colorref(t));
                SetBkColor(dc, paint::colorref(c));
                if b.is_invalid() {
                    SetDCBrushColor(dc, paint::colorref(c));
                    return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
                }
                return LRESULT(b.0 as isize);
            }
            DefWindowProcW(h, m, w, l)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if key(VIRTUAL_KEY(w.0 as u16)) => LRESULT(0),
        WM_SETCURSOR => {
            let hand = with(|n| matches!(&n.hot, Some((q, a)) if *q == p && !matches!(a, What::Drag | What::Tab(_) | What::Card(_) | What::Url | What::Search | What::Min | What::Max | What::Close)));
            if x_of(l) as u32 == HTCLIENT {
                let _ = SetCursor(LoadCursorW(None, if hand == Some(true) { IDC_HAND } else { IDC_ARROW }).unwrap_or_default());
                return LRESULT(1);
            }
            DefWindowProcW(h, m, w, l)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

#[allow(dead_code)]
fn unused(_: PCWSTR) {}
