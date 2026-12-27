//! The box for adding or changing a site or a text of the home page.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{json, Value};
use tiny_skia::Pixmap;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::homelook::Words;
use crate::menu::text_of;
use crate::native::{x_of, y_of, Theme};
use crate::paint::{self, hex, style, Rgb, R};
use crate::pics;

const KINDS: [(&str, &str); 3] = [("auto", "Website logo"), ("text", "Letter or emoji"), ("img", "My picture")];
const PLACES: [&str; 3] = ["", "example.com", "A"];
/// The sizes of a text, from one press of the button to the next.
const SIZES: [u32; 18] = [10, 12, 14, 16, 18, 20, 24, 28, 32, 36, 42, 48, 52, 60, 72, 84, 96, 120];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Kind(usize),
    Color,
    /// of a text: smaller, larger, bold, and the colour of the theme
    Less,
    More,
    Bold,
    Plain,
    File,
    Cancel,
    Save,
}
struct Form {
    h: HWND,
    own: HWND,
    back: HWND,
    theme: Theme,
    s: f32,
    /// its place on the home page; -1: a new one
    i: i64,
    old: Value,
    kind: usize,
    /// the box is for a text of the page: its name and what it is like
    words: Option<(String, Words)>,
    color: Rgb,
    /// the picture as a data: address
    img: String,
    pic: Option<Pixmap>,
    /// name, address, letter
    edits: [HWND; 3],
    boxes: [R; 3],
    acts: Vec<(Act, R)>,
    hot: Option<Act>,
    down: Option<Act>,
    err: String,
    font: HFONT,
    brush: HBRUSH,
    send: Rc<dyn Fn(String)>,
}
thread_local! {
    static F: RefCell<Option<Form>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Form) -> T) -> Option<T> {
    F.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.as_mut().map(f)))
}
pub fn is_open() -> bool {
    F.with(|m| m.try_borrow().map_or(true, |m| m.is_some()))
}

fn class() -> windows::core::PCWSTR {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let c = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc_),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("InterustForm"),
            ..Default::default()
        };
        RegisterClassW(&c);
    });
    w!("InterustForm")
}

/// `site`: as in home.json, or null for a new one. The answer is `{"c":"home_set","i":..,"site":{..}}`.
pub fn open(own: HWND, i: i64, site: Value, theme: &Theme, s: f32, send: Rc<dyn Fn(String)>) {
    open_box(own, i, site, None, theme, s, send)
}
/// `id`: which text, "title" or "" (a new one). The answer is `{"c":"home_words","id":..,"words":{..}}`.
pub fn open_words(own: HWND, id: String, w: Words, theme: &Theme, s: f32, send: Rc<dyn Fn(String)>) {
    let site = json!({"name": w.text.replace('\n', "\r\n"), "color": w.color});
    open_box(own, 0, site, Some((id, w)), theme, s, send)
}
fn open_box(own: HWND, i: i64, site: Value, words: Option<(String, Words)>, theme: &Theme, s: f32, send: Rc<dyn Fn(String)>) {
    if is_open() {
        return;
    }
    let st = |k: &str| site[k].as_str().unwrap_or("").to_string();
    let kind = KINDS.iter().position(|k| k.0 == st("kind")).unwrap_or(0);
    let (w, h) = ((400.0 * s) as i32, (398.0 * s) as i32);
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(own, &mut r);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcWork;
        let x = ((r.left + r.right - w) / 2).min(m.right - w).max(m.left);
        let y = ((r.top + r.bottom - h) / 2).min(m.bottom - h).max(m.top);
        let ins = GetModuleHandleW(None).unwrap_or_default();
        let Ok(me) = CreateWindowExW(WS_EX_TOOLWINDOW, class(), w!("Interust"), WS_POPUP | WS_CLIPCHILDREN, x, y, w, h, own, None, ins, None) else { return };
        let font = paint::font(14.0 * s);
        let k = |v: f32| (v * s).round();
        let lines = words.is_some();
        let boxes = [R::new(k(22.0), k(77.0), k(356.0), k(if lines { 78.0 } else { 38.0 })), R::new(k(22.0), k(148.0), k(356.0), k(38.0)), R::new(k(70.0), k(266.0), k(100.0), k(38.0))];
        let mut edits = [HWND::default(); 3];
        for (n, (b, t)) in boxes.iter().zip([st("name"), st("url"), st("text")]).enumerate().take(if lines { 1 } else { 3 }) {
            let fh = k(if lines { 62.0 } else { 20.0 });
            let e = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), &HSTRING::from(t), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(if lines { ES_MULTILINE | ES_AUTOVSCROLL } else { ES_AUTOHSCROLL } as u32), (b.x + k(12.0)) as i32, (b.y + (b.h - fh) / 2.0) as i32, (b.w - k(24.0)) as i32, fh as i32, me, None, ins, None).unwrap_or_default();
            SendMessageW(e, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(0));
            SendMessageW(e, EM_SETLIMITTEXT, WPARAM(if lines { 300 } else { [40, 2000, 8][n] }), LPARAM(0));
            let _ = SetWindowSubclass(e, Some(edit), n, 0);
            edits[n] = e;
        }
        let mut f = Form {
            h: me, own, back: GetFocus(), theme: theme.clone(), s, i, kind, words, color: hex(&st("color")).unwrap_or(if lines { theme.text } else { theme.acc }), img: st("img"), pic: None, edits, boxes, acts: Vec::new(), hot: None, down: None, err: String::new(), font,
            old: site,
            brush: CreateSolidBrush(paint::colorref(theme.panel2)),
            send,
        };
        f.unpack();
        f.arrange();
        F.with(|m| *m.borrow_mut() = Some(f));
        show_edits();
        let _ = EnableWindow(own, false);
        let _ = ShowWindow(me, SW_SHOW);
        let _ = SetForegroundWindow(me);
        let _ = SetFocus(edits[0]);
        SendMessageW(edits[0], EM_SETSEL, WPARAM(0), LPARAM(-1));
    }
}

pub fn close() {
    let Some(f) = F.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.take())) else { return };
    unsafe {
        // first, or another program would come to the front
        let _ = EnableWindow(f.own, true);
        let _ = DestroyWindow(f.h);
        let _ = DeleteObject(f.font);
        let _ = DeleteObject(f.brush);
        let _ = SetForegroundWindow(f.own);
        if !f.back.is_invalid() {
            let _ = SetFocus(f.back);
        }
    }
}

fn show_edits() {
    if let Some((e, on, h)) = with(|f| (f.edits[2], f.kind == 1, f.h)) {
        unsafe {
            if !e.is_invalid() {
                let _ = ShowWindow(e, if on { SW_SHOW } else { SW_HIDE });
            }
            let _ = InvalidateRect(h, None, false);
        }
    }
}

impl Form {
    /// How many boxes to type into there are.
    fn boxes_n(&self) -> usize {
        match (&self.words, self.kind) {
            (Some(_), _) => 1,
            (_, 1) => 3,
            _ => 2,
        }
    }
    fn unpack(&mut self) {
        self.pic = if self.kind == 1 { None } else { pics::data_url(&self.img, (38.0 * self.s).round() as u32) };
    }
    fn arrange(&mut self) {
        let k = |v: f32| (v * self.s).round();
        let mut v = Vec::new();
        if self.words.is_some() {
            v.push((Act::Less, R::new(k(22.0), k(186.0), k(34.0), k(34.0))));
            v.push((Act::More, R::new(k(100.0), k(186.0), k(34.0), k(34.0))));
            v.push((Act::Bold, R::new(k(144.0), k(186.0), k(64.0), k(34.0))));
            v.push((Act::Color, R::new(k(218.0), k(186.0), k(42.0), k(34.0))));
            v.push((Act::Plain, R::new(k(268.0), k(186.0), k(110.0), k(34.0))));
            v.push((Act::Cancel, R::new(k(218.0), k(342.0), k(80.0), k(36.0))));
            v.push((Act::Save, R::new(k(306.0), k(342.0), k(72.0), k(36.0))));
            self.acts = v;
            return;
        }
        let mut x = 22.0;
        for (n, w) in [112.0, 122.0, 106.0].into_iter().enumerate() {
            v.push((Act::Kind(n), R::new(k(x), k(218.0), k(w), k(34.0))));
            x += w + 8.0;
        }
        match self.kind {
            1 => v.push((Act::Color, R::new(k(180.0), k(266.0), k(42.0), k(38.0)))),
            2 => v.push((Act::File, R::new(k(70.0), k(267.0), k(130.0), k(36.0)))),
            _ => {}
        }
        v.push((Act::Cancel, R::new(k(218.0), k(342.0), k(80.0), k(36.0))));
        v.push((Act::Save, R::new(k(306.0), k(342.0), k(72.0), k(36.0))));
        self.acts = v;
    }
    fn draw(&self, c: &mut paint::Canvas) {
        let (t, s) = (&self.theme, self.s);
        let k = |v: f32| (v * s).round();
        c.frame(R::new(0.0, 0.0, k(400.0), k(398.0)), 0.0, 1.0, t.line, None);
        let title = match (&self.words, self.i < 0) {
            (Some((id, _)), _) if id.is_empty() => "Add a text",
            (Some(_), _) => "Change this text",
            (None, true) => "Add a site",
            _ => "Change this site",
        };
        c.text(title, R::new(k(22.0), k(18.0), k(356.0), k(28.0)), style(18.0 * s).semi(), t.text);
        let labels: &[(f32, &str)] = if self.words.is_some() { &[(57.0, "Text (Shift+Enter for a new line)"), (165.0, "Size and colour")] } else { &[(57.0, "Name"), (128.0, "Address"), (199.0, "Icon")] };
        for &(y, l) in labels {
            c.text(l, R::new(k(22.0), k(y), k(356.0), k(16.0)), style(12.0 * s), t.muted);
        }
        let focus = unsafe { GetFocus() };
        for (n, b) in self.boxes.iter().enumerate().take(self.boxes_n()) {
            c.round(*b, 9.0 * s, t.panel2);
            c.frame(*b, 9.0 * s, 1.0 * s, if self.edits[n] == focus { t.acc } else { t.line }, None);
        }
        if let Some((_, w)) = &self.words {
            c.text(&w.size.to_string(), R::new(k(56.0), k(186.0), k(44.0), k(34.0)), style(14.0 * s).center(), t.text);
            // how it will look, if it fits
            let r = R::new(k(22.0), k(232.0), k(356.0), k(78.0));
            c.round(r, 9.0 * s, t.bg);
            let st = style((w.size as f32).min(44.0) * s).center().wrap();
            let st = if w.bold { st.bold() } else { st };
            let text = text_of(self.edits[0]);
            let first = text.trim().lines().next().unwrap_or("").chars().take(60).collect::<String>();
            let mut size = st;
            while size.size > 12.0 * s && paint::width(&first, size) > r.w - 16.0 * s {
                size.size -= s;
            }
            size.wrap = false;
            c.text(&first, r.inset(4.0 * s), size, hex(&w.color).unwrap_or(t.text));
        } else {
            self.draw_icon(c);
        }
        for (a, r) in &self.acts {
            let hot = self.hot == Some(*a);
            let (label, on) = match a {
                Act::Kind(n) => (KINDS[*n].1, self.kind == *n),
                Act::Less | Act::More => {
                    c.round(*r, 9.0 * s, t.panel2);
                    c.icon(if *a == Act::More { "M12 5V19M5 12H19" } else { "M5 12H19" }, R::new(r.x + r.w / 2.0 - 8.0 * s, r.y + r.h / 2.0 - 8.0 * s, 16.0 * s, 16.0 * s), if hot { t.acc } else { t.text }, Some(2.0));
                    continue;
                }
                Act::Bold => ("Bold", self.words.as_ref().is_some_and(|w| w.1.bold)),
                Act::Plain => ("Theme colour", self.words.as_ref().is_some_and(|w| w.1.color.is_empty())),
                Act::Color => {
                    c.round(*r, 9.0 * s, self.color);
                    c.frame(*r, 9.0 * s, 1.0 * s, if hot { t.text } else { t.line }, None);
                    continue;
                }
                Act::File => ("Choose picture", false),
                Act::Cancel => ("Cancel", false),
                Act::Save => ("Save", true),
            };
            c.round(*r, 9.0 * s, if on { t.acc } else { t.panel2 });
            let st = style(if matches!(a, Act::Kind(_)) { 12.0 } else { 13.0 } * s).center();
            c.text(label, *r, if *a == Act::Save { st.semi() } else { st }, if on { t.acct } else if hot { t.acc } else { t.text });
        }
        c.text(&self.err, R::new(k(22.0), k(314.0), k(356.0), k(18.0)), style(12.0 * s), crate::native::red(t));
    }
    fn draw_icon(&self, c: &mut paint::Canvas) {
        let (t, s) = (&self.theme, self.s);
        let k = |v: f32| (v * s).round();
        // how it will look
        let p = R::new(k(22.0), k(266.0), k(38.0), k(38.0));
        match (&self.pic, self.kind) {
            (Some(m), 0 | 2) => c.image(m, p.x, p.y, 12.0 * s),
            _ => {
                let (name, url, text) = (text_of(self.edits[0]), text_of(self.edits[1]), text_of(self.edits[2]));
                let l = if self.kind == 1 && !text.trim().is_empty() { text.trim().to_string() } else { [name.trim(), crate::host_of(&url).trim_start_matches("www."), "?"].iter().find_map(|x| x.chars().next()).unwrap_or('?').to_uppercase().collect() };
                letter(c, p, &l, (self.kind == 1).then_some(self.color), t, s);
            }
        }
        if self.kind == 0 {
            c.text("Interust gets the logo from the website.", R::new(k(70.0), k(266.0), k(300.0), k(38.0)), style(12.0 * s), t.muted);
        }
    }
}

/// Windows' own colour box. The colours that are put aside in it stay until Interust ends.
pub fn ask_color(own: HWND, now: Rgb) -> Option<Rgb> {
    thread_local!(static MINE: RefCell<[COLORREF; 16]> = const { RefCell::new([COLORREF(0x00FF_FFFF); 16]) });
    let mut mine = MINE.with(|m| *m.borrow());
    let mut cc = CHOOSECOLORW { lStructSize: size_of::<CHOOSECOLORW>() as u32, hwndOwner: own, rgbResult: paint::colorref(now), lpCustColors: mine.as_mut_ptr(), Flags: CC_RGBINIT | CC_FULLOPEN, ..Default::default() };
    let ok = unsafe { ChooseColorW(&mut cc) }.as_bool();
    MINE.with(|m| *m.borrow_mut() = mine);
    let v = cc.rgbResult.0;
    ok.then_some((v as u8, (v >> 8) as u8, (v >> 16) as u8))
}

/// The square with a letter, for sites without a picture.
pub fn letter(c: &mut paint::Canvas, p: R, l: &str, color: Option<Rgb>, t: &Theme, s: f32) {
    let b = color.unwrap_or(t.acc);
    let light = 0.299 * b.0 as f32 + 0.587 * b.1 as f32 + 0.114 * b.2 as f32 > 150.0;
    c.round(p, 12.0 * s, b);
    c.text(l, p, style(16.0 * s).bold().center(), if color.is_none() { t.acct } else if light { (0x11, 0x11, 0x11) } else { (255, 255, 255) });
}

fn act(a: Act) {
    match a {
        Act::Kind(n) => {
            with(|f| {
                if f.kind != n {
                    f.kind = n;
                    // each kind has its own picture; the one from before comes back with its kind
                    f.img = if f.old["kind"] == KINDS[n].0 { f.old["img"].as_str().unwrap_or("").into() } else { String::new() };
                    f.err.clear();
                    f.unpack();
                    f.arrange();
                }
            });
            show_edits();
            if n == 1 {
                if let Some(e) = with(|f| f.edits[2]) {
                    let _ = unsafe { SetFocus(e) };
                }
            }
        }
        Act::Color => {
            let Some((h, c)) = with(|f| (f.h, f.color)) else { return };
            if let Some(new) = ask_color(h, c) {
                with(|f| {
                    f.color = new;
                    if let Some((_, w)) = &mut f.words {
                        w.color = format!("#{:02x}{:02x}{:02x}", new.0, new.1, new.2);
                    }
                });
            }
            show_edits();
        }
        Act::Less | Act::More | Act::Bold | Act::Plain => {
            with(|f| {
                let Some((_, w)) = &mut f.words else { return };
                match a {
                    Act::Less => w.size = SIZES.iter().rev().find(|x| **x < w.size).copied().unwrap_or(w.size),
                    Act::More => w.size = SIZES.iter().find(|x| **x > w.size).copied().unwrap_or(w.size),
                    Act::Bold => w.bold = !w.bold,
                    _ => {
                        w.color.clear();
                        f.color = f.theme.text;
                    }
                }
            });
            show_edits();
        }
        Act::File => {
            let Some(h) = with(|f| f.h) else { return };
            unsafe {
                let _ = EnableWindow(h, false);
            }
            let file = rfd::FileDialog::new().set_title("Choose a picture").add_filter("Pictures", pics::KINDS).add_filter("All files", &["*"]).pick_file();
            unsafe {
                let _ = EnableWindow(h, true);
                let _ = SetForegroundWindow(h);
            }
            let Some(file) = file else { return };
            let img = pics::square(&file);
            with(|f| match img {
                Some(u) => {
                    f.img = u;
                    f.err.clear();
                    f.unpack();
                }
                None => f.err = "That file is not a picture Interust can open.".into(),
            });
            show_edits();
        }
        Act::Cancel => close(),
        Act::Save => save(),
    }
}

fn save() {
    if let Some(Some((id, mut w, e, send))) = with(|f| f.words.clone().map(|(id, w)| (id, w, f.edits[0], f.send.clone()))) {
        w.text = text_of(e);
        if w.text.trim().is_empty() {
            with(|f| f.err = "Write something first.".into());
            show_edits();
            let _ = unsafe { SetFocus(e) };
            return;
        }
        close();
        return send(json!({"c": "home_words", "id": id, "words": w}).to_string());
    }
    let Some((i, old, kind, color, img, e, send)) = with(|f| (f.i, f.old.clone(), KINDS[f.kind].0, f.color, f.img.clone(), f.edits, f.send.clone())) else { return };
    let (name, url, text) = (text_of(e[0]).trim().to_string(), crate::homepage::address(&text_of(e[1])), text_of(e[2]).trim().to_string());
    let wrong = match &url {
        None => "Enter a website address, such as example.com.",
        Some(_) if kind == "img" && img.is_empty() => "Choose a picture first.",
        _ => "",
    };
    if !wrong.is_empty() {
        with(|f| f.err = wrong.into());
        show_edits();
        if url.is_none() {
            let _ = unsafe { SetFocus(e[1]) };
        }
        return;
    }
    let url = url.unwrap_or_default();
    let same = old["kind"] == "auto" && old["url"] == url.as_str();
    let host = crate::host_of(&url);
    let site = json!({
        "name": if name.is_empty() { host.trim_start_matches("www.").to_string() } else { name },
        "url": url,
        "kind": kind,
        "text": text,
        "color": format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2),
        // the logo is fetched again for another address
        "img": if kind == "img" || (kind == "auto" && same) { img } else { String::new() },
    });
    close();
    send(json!({"c": "home_set", "i": i, "site": site}).to_string());
}

/// Enter, Esc and Tab; true: done.
fn keys(k: VIRTUAL_KEY, at: usize) -> bool {
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match k {
        VK_RETURN if shift && with(|f| f.words.is_some()) == Some(true) => return false,
        VK_RETURN => save(),
        VK_ESCAPE => close(),
        VK_TAB => {
            let back = shift;
            if let Some((e, n)) = with(|f| (f.edits, f.boxes_n())) {
                let to = e[(at.min(n - 1) + if back { n - 1 } else { 1 }) % n];
                unsafe {
                    let _ = SetFocus(to);
                    SendMessageW(to, EM_SETSEL, WPARAM(0), LPARAM(-1));
                }
            }
        }
        _ => return false,
    }
    true
}

unsafe extern "system" fn edit(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    match m {
        WM_KEYDOWN if keys(VIRTUAL_KEY(w.0 as u16), id) => return LRESULT(0),
        WM_CHAR if [1, 9, 13, 27].contains(&w.0) && !(w.0 == 13 && GetKeyState(VK_SHIFT.0 as i32) < 0 && with(|f| f.words.is_some()) == Some(true)) => {
            if w.0 == 1 {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            return LRESULT(0);
        }
        _ => {}
    }
    let r = DefSubclassProc(h, m, w, l);
    match m {
        WM_SETFOCUS | WM_KILLFOCUS | WM_CHAR | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO => {
            if m == WM_CHAR || m == WM_PASTE {
                with(|f| f.err.clear()); // it is being put right
            }
            // the frame, and the letter in the preview
            if let Ok(p) = GetParent(h) {
                let _ = InvalidateRect(p, None, false);
            }
            let _ = InvalidateRect(h, None, true);
        }
        WM_KEYDOWN if w.0 as u16 == VK_DELETE.0 => {
            let _ = InvalidateRect(GetParent(h).unwrap_or_default(), None, false);
        }
        _ => {}
    }
    if m == WM_KEYDOWN && w.0 as u16 == VK_RETURN.0 {
        let _ = InvalidateRect(GetParent(h).unwrap_or_default(), None, false);
    }
    if m == WM_PAINT && GetWindowTextLengthW(h) == 0 && !PLACES[id].is_empty() {
        if let Some((c, f)) = with(|f| (f.theme.muted, f.font)) {
            crate::native::hint(h, PLACES[id], c, f);
        }
    }
    r
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let back = with(|f| f.theme.panel).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|f| f.draw(c));
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let new = with(|f| {
                let hit = if m == WM_MOUSELEAVE { None } else { f.acts.iter().find(|a| a.1.has(x, y)).map(|a| a.0) };
                std::mem::replace(&mut f.hot, hit) != hit
            });
            if m == WM_MOUSEMOVE {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            if new == Some(true) {
                let _ = InvalidateRect(h, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let hit = with(|f| {
                f.down = f.acts.iter().find(|a| a.1.has(x, y)).map(|a| a.0);
                // a click beside the letters of a box is one on the box
                f.boxes.iter().enumerate().take(f.boxes_n()).find(|(_, b)| b.has(x, y)).map(|(n, _)| f.edits[n])
            });
            if let Some(Some(e)) = hit {
                let _ = SetFocus(e);
            } else if y < 50.0 * with(|f| f.s).unwrap_or(1.0) {
                // the top moves the box
                let _ = ReleaseCapture();
                let _ = PostMessageW(h, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let a = with(|f| f.down.take().filter(|d| f.acts.iter().any(|a| a.0 == *d && a.1.has(x, y)))).flatten();
            if let Some(a) = a {
                act(a);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN if keys(VIRTUAL_KEY(w.0 as u16), 0) => return LRESULT(0),
        WM_SETCURSOR if x_of(l) as u32 == HTCLIENT => {
            let hand = with(|f| f.hot.is_some()) == Some(true);
            let _ = SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).unwrap_or_default());
            return LRESULT(1);
        }
        WM_CTLCOLOREDIT => {
            if let Some((t, p, b)) = with(|f| (f.theme.text, f.theme.panel2, f.brush)) {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, paint::colorref(t));
                SetBkColor(dc, paint::colorref(p));
                return LRESULT(b.0 as isize);
            }
        }
        WM_CLOSE => {
            close();
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
