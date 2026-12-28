//! Menus and small questions in the colours of the theme: what a right-click on a tab, a group, a
//! download or the address opens. An item is `[label, command]`, `[label, [items]]` or `"-"`;
//! a third part is the colour of a dot, or whether it is the chosen one.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{json, Value};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::native::{x_of, y_of, Theme};
use crate::paint::{self, style, R};

/// A line to type in, at the end of the menu.
#[derive(Clone)]
pub struct Ask {
    pub title: String,
    pub place: String,
    pub value: String,
    pub button: String,
    /// sent with the text as "name"
    pub cmd: Value,
}

struct Win {
    h: HWND,
    items: Vec<Value>,
    rects: Vec<R>,
    hot: Option<usize>,
    w: f32,
}
struct Open {
    wins: Vec<Win>,
    ask: Option<(Ask, HWND, R, R)>,
    title: Option<R>,
    theme: Theme,
    s: f32,
    send: Rc<dyn Fn(String)>,
    back: HWND,
    font: HFONT,
    brush: HBRUSH,
    at: std::time::Instant,
}
thread_local! {
    static M: RefCell<Option<Open>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&mut Open) -> T) -> Option<T> {
    M.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.as_mut().map(f)))
}

pub fn is_open() -> bool {
    M.with(|m| m.try_borrow().map_or(true, |m| m.is_some()))
}

/// `back`: where the keyboard goes afterwards.
pub fn close(focus_back: bool) {
    let Some(o) = M.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.take())) else { return };
    unsafe {
        for x in o.wins.iter().rev() {
            let _ = DestroyWindow(x.h);
        }
        let _ = DeleteObject(o.font);
        let _ = DeleteObject(o.brush);
        if focus_back && !o.back.is_invalid() {
            let _ = SetFocus(o.back);
        }
    }
}

fn class() -> windows::core::PCWSTR {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let c = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc_),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("InterustMenu"),
            ..Default::default()
        };
        RegisterClassW(&c);
    });
    w!("InterustMenu")
}

fn label(v: &Value) -> &str {
    v[0].as_str().unwrap_or("")
}

/// How much room the tick of a chosen one needs in front. (`true` or `false` at the third place: it can have one.)
fn ticks(items: &[Value]) -> f32 {
    if items.iter().any(|i| i[2].is_boolean()) { 22.0 } else { 0.0 }
}

/// Where everything goes: the rows, how wide and how high.
fn arrange(items: &[Value], s: f32, least: f32) -> (Vec<R>, f32, f32) {
    let st = style(13.0 * s);
    let wide = items.iter().filter(|i| !i.is_string()).map(|i| paint::width(label(i), st) + if i[2].is_string() { 18.0 * s } else { 0.0 } + if i[1].is_array() { 22.0 * s } else { 0.0 }).fold(0.0f32, f32::max) + ticks(items) * s;
    let w = (wide + 40.0 * s).clamp(least, 420.0 * s).ceil();
    let mut y = 6.0 * s;
    let mut out = Vec::new();
    for i in items {
        let h = if i.is_string() { 9.0 * s } else { 30.0 * s };
        out.push(R::new(6.0 * s, y, w - 12.0 * s, h));
        y += h;
    }
    (out, w, y + 6.0 * s)
}

unsafe fn window(own: HWND, x: i32, y: i32, w: i32, h: i32) -> HWND {
    CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class(), w!(""), WS_POPUP | WS_CLIPCHILDREN, x, y, w, h, own, None, GetModuleHandleW(None).unwrap_or_default(), None).unwrap_or_default()
}

/// Keeps it on the screen it was asked for on. `alt`: the left edge to use when there is no room on the right.
unsafe fn place(x: i32, y: i32, w: i32, h: i32, alt: Option<i32>, up: Option<i32>) -> (i32, i32) {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut mi);
    let r = mi.rcWork;
    let x = if x + w > r.right { alt.unwrap_or(r.right - w) } else { x };
    let y = if y + h > r.bottom { up.map_or(r.bottom - h, |u| u - h) } else { y };
    (x.max(r.left), y.max(r.top))
}

/// `at`: on the screen.
pub fn open(own: HWND, at: POINT, items: Vec<Value>, ask: Option<Ask>, theme: &Theme, s: f32, back: HWND, send: Rc<dyn Fn(String)>) {
    close(false);
    if items.is_empty() && ask.is_none() {
        return;
    }
    let least = if ask.is_some() { 230.0 * s } else { 150.0 * s };
    let (mut rects, w, mut h) = arrange(&items, s, least);
    let mut title = None;
    let mut boxes = None;
    if let Some(a) = &ask {
        let mut y = h - 6.0 * s;
        if !a.title.is_empty() {
            title = Some(R::new(14.0 * s, y, w - 28.0 * s, 28.0 * s));
            y += 30.0 * s;
        }
        let bw = paint::width(&a.button, style(12.0 * s).semi()) + 20.0 * s;
        let e = R::new(8.0 * s, y + 6.0 * s, w - 22.0 * s - bw, 30.0 * s);
        boxes = Some((e, R::new(e.right() + 6.0 * s, e.y, bw, e.h)));
        h = e.bottom() + 8.0 * s;
    }
    rects.iter_mut().for_each(|r| *r = R::new(r.x.round(), r.y.round(), r.w.round(), r.h.round()));
    unsafe {
        let (x, y) = place(at.x, at.y, w as i32, h.ceil() as i32, None, Some(at.y));
        let root = window(own, x, y, w as i32, h.ceil() as i32);
        let font = paint::font(13.0 * s);
        let brush = CreateSolidBrush(paint::colorref(theme.panel2));
        let ask = ask.zip(boxes).map(|(a, (e, b))| {
            let fh = (19.0 * s).round();
            let ed = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &HSTRING::from(a.value.as_str()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                (e.x + 8.0 * s) as i32,
                (e.y + (e.h - fh) / 2.0).round() as i32,
                (e.w - 16.0 * s) as i32,
                fh as i32,
                root,
                None,
                GetModuleHandleW(None).unwrap_or_default(),
                None,
            )
            .unwrap_or_default();
            SendMessageW(ed, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(0));
            SendMessageW(ed, EM_SETSEL, WPARAM(0), LPARAM(-1));
            let _ = SetWindowSubclass(ed, Some(edit), 81, 0);
            (a, ed, e, b)
        });
        let ed = ask.as_ref().map(|a| a.1);
        M.with(|m| *m.borrow_mut() = Some(Open { wins: vec![Win { h: root, items, rects, hot: None, w }], ask, title, theme: theme.clone(), s, send, back, font, brush, at: std::time::Instant::now() }));
        let _ = ShowWindow(root, SW_SHOW);
        let _ = SetForegroundWindow(root);
        let _ = SetFocus(ed.unwrap_or(root));
    }
}

/// The command of a row, or its submenu.
fn pick(win: usize, i: usize) {
    let Some(it) = with(|o| o.wins.get(win).and_then(|w| w.items.get(i).cloned())).flatten() else { return };
    if it.is_string() {
        return;
    }
    if it[1].is_array() {
        return sub(win, i, true);
    }
    let send = with(|o| o.send.clone());
    close(true);
    if let Some(s) = send {
        s(it[1].to_string());
    }
}

/// Opens the submenu of a row; those of its neighbours close.
fn sub(win: usize, i: usize, key: bool) {
    let plan = with(|o| {
        let gone: Vec<HWND> = o.wins.drain((win + 1).min(o.wins.len())..).map(|w| w.h).collect();
        let w = &o.wins[win];
        let list = w.items.get(i).and_then(|v| v[1].as_array().cloned());
        (gone, list, w.h, w.rects.get(i).copied().unwrap_or_default(), w.w, o.s)
    });
    let Some((gone, list, h, r, ww, s)) = plan else { return };
    unsafe {
        gone.iter().for_each(|h| drop(DestroyWindow(*h)));
        let Some(items) = list else { return };
        let (rects, w, hh) = arrange(&items, s, 150.0 * s);
        let mut p = POINT { x: ww as i32 - (4.0 * s) as i32, y: (r.y - 6.0 * s) as i32 };
        let _ = ClientToScreen(h, &mut p);
        let left = p.x - ww as i32 + (8.0 * s) as i32 - w as i32;
        let (x, y) = place(p.x, p.y, w as i32, hh.ceil() as i32, Some(left), None);
        let n = window(h, x, y, w as i32, hh.ceil() as i32);
        let hot = if key { items.iter().position(|i| !i.is_string()) } else { None };
        with(|o| o.wins.push(Win { h: n, items, rects, hot, w }));
        let _ = SetWindowPos(n, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

fn answer() {
    let Some((ed, cmd, send)) = with(|o| o.ask.as_ref().map(|a| (a.1, a.0.cmd.clone(), o.send.clone()))).flatten() else { return };
    let name = text_of(ed);
    close(true);
    let mut c = cmd;
    c["name"] = json!(name);
    send(c.to_string());
}

pub fn text_of(h: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut b);
        String::from_utf16_lossy(&b[..n as usize])
    }
}

fn hover(h: HWND, x: f32, y: f32) {
    let r = with(|o| {
        let wi = o.wins.iter().position(|w| w.h == h)?;
        let w = &mut o.wins[wi];
        let hit = w.rects.iter().position(|r| r.has(x, y)).filter(|i| !w.items[*i].is_string());
        if hit == w.hot {
            return None;
        }
        w.hot = hit;
        // a row without a submenu closes one that is open beside it
        let i = hit?;
        Some((wi, i, w.items[i][1].is_array() || o.wins.len() > wi + 1))
    });
    unsafe {
        let _ = InvalidateRect(h, None, false);
    }
    if let Some(Some((wi, i, true))) = r {
        sub(wi, i, false);
    }
}

fn keys(k: VIRTUAL_KEY) -> bool {
    let go = |d: i32| {
        with(|o| {
            let w = o.wins.last_mut().unwrap();
            let n = w.items.len() as i32;
            if n > 0 {
                let mut i = w.hot.map_or(if d > 0 { -1 } else { n }, |i| i as i32);
                for _ in 0..n {
                    i = (i + d).rem_euclid(n);
                    if !w.items[i as usize].is_string() {
                        break;
                    }
                }
                w.hot = Some(i as usize);
            }
            w.h
        })
    };
    let last = || with(|o| (o.wins.len() - 1, o.wins.last().unwrap().hot, o.wins.last().unwrap().h));
    unsafe {
        match k {
            VK_ESCAPE => close(true),
            VK_DOWN | VK_UP => {
                if let Some(h) = go(if k == VK_DOWN { 1 } else { -1 }) {
                    let _ = InvalidateRect(h, None, false);
                }
            }
            VK_RIGHT => {
                if let Some((w, Some(i), _)) = last() {
                    if with(|o| o.wins[w].items[i][1].is_array()) == Some(true) {
                        sub(w, i, true);
                    }
                }
            }
            VK_LEFT => {
                let h = with(|o| if o.wins.len() > 1 { o.wins.pop().map(|w| w.h) } else { None }).flatten();
                if let Some(h) = h {
                    let _ = DestroyWindow(h);
                }
            }
            VK_RETURN => {
                if let Some((w, Some(i), _)) = last() {
                    pick(w, i);
                }
            }
            _ => return false,
        }
    }
    true
}

unsafe extern "system" fn edit(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    match m {
        WM_KEYDOWN if w.0 as u16 == VK_RETURN.0 => {
            answer();
            return LRESULT(0);
        }
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => {
            close(true);
            return LRESULT(0);
        }
        WM_CHAR if [1, 13, 27].contains(&w.0) => {
            if w.0 == 1 {
                SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            }
            return LRESULT(0);
        }
        _ => {}
    }
    let r = DefSubclassProc(h, m, w, l);
    if m == WM_PAINT && GetWindowTextLengthW(h) == 0 {
        if let Some((place, c, f)) = with(|o| o.ask.as_ref().map(|a| (a.0.place.clone(), o.theme.muted, o.font))).flatten() {
            crate::native::hint(h, &place, c, f);
        }
    }
    r
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => {
            let _ = KillTimer(h, 7);
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(with(|o| o.ask.as_ref().map(|a| a.1)).flatten().unwrap_or(h));
            return LRESULT(0);
        }
        WM_PAINT => {
            let back = with(|o| o.theme.panel).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|o| draw(o, h, c));
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            hover(h, x_of(l) as f32, y_of(l) as f32);
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = (x_of(l) as f32, y_of(l) as f32);
            let hit = with(|o| {
                let wi = o.wins.iter().position(|w| w.h == h)?;
                if wi == 0 && o.ask.as_ref().is_some_and(|a| a.3.has(x, y)) {
                    return Some((wi, usize::MAX));
                }
                o.wins[wi].rects.iter().position(|r| r.has(x, y)).map(|i| (wi, i))
            });
            match hit.flatten() {
                Some((_, usize::MAX)) => answer(),
                Some((wi, i)) => pick(wi, i),
                None => {}
            }
            return LRESULT(0);
        }
        WM_KEYDOWN if keys(VIRTUAL_KEY(w.0 as u16)) => return LRESULT(0),
        WM_CTLCOLOREDIT => {
            if let Some((t, p, b)) = with(|o| (o.theme.text, o.theme.panel2, o.brush)) {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, paint::colorref(t));
                SetBkColor(dc, paint::colorref(p));
                return LRESULT(b.0 as isize);
            }
        }
        // the first menu keeps the keyboard: one beside it closes at the click, and nobody would have it then
        WM_MOUSEACTIVATE if with(|o| o.wins[0].h != h) == Some(true) => return LRESULT(MA_NOACTIVATE as isize),
        WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
            let other = HWND(l.0 as _);
            let mine = with(|o| o.wins.iter().any(|x| x.h == other));
            // the window below may still be coming to the front when the menu before this one closed
            if with(|o| o.wins[0].h == h && o.at.elapsed().as_millis() < 250) == Some(true) && other == GetWindow(h, GW_OWNER).unwrap_or_default() {
                SetTimer(h, 7, 30, None);
                return LRESULT(0);
            }
            if mine == Some(false) {
                close(false);
            }
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn draw(o: &mut Open, h: HWND, c: &mut paint::Canvas) {
    let (t, s) = (&o.theme, o.s);
    let Some(wi) = o.wins.iter().position(|w| w.h == h) else { return };
    let w = &o.wins[wi];
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(h, &mut r) };
    c.frame(R::new(0.0, 0.0, r.right as f32, r.bottom as f32), 0.0, 1.0, t.line, None);
    for (i, (it, b)) in w.items.iter().zip(&w.rects).enumerate() {
        if it.is_string() {
            c.fill(R::new(b.x, b.y + b.h / 2.0, b.w, 1.0), t.line);
            continue;
        }
        if w.hot == Some(i) {
            c.round(*b, 6.0 * s, t.panel2);
        }
        let mut x = b.x + 10.0 * s;
        if let Some(col) = it[2].as_str().and_then(paint::hex) {
            c.round(R::new(x, b.y + b.h / 2.0 - 5.0 * s, 10.0 * s, 10.0 * s), 5.0 * s, col);
            x += 18.0 * s;
        }
        if it[2] == true {
            c.icon("M5 12.5 10 17.5 19 7.5", R::new(x - 2.0 * s, b.y + b.h / 2.0 - 8.0 * s, 16.0 * s, 16.0 * s), t.acc, Some(2.4));
        }
        x += ticks(&w.items) * s;
        c.text(label(it), R::new(x, b.y, b.right() - x - 8.0 * s, b.h), style(13.0 * s), t.text);
        if it[1].is_array() {
            let q = R::new(b.right() - 20.0 * s, b.y + b.h / 2.0 - 7.0 * s, 14.0 * s, 14.0 * s);
            c.icon("M9 6 15 12 9 18", q, t.muted, Some(2.0));
        }
    }
    if let (0, Some((a, _, e, b))) = (wi, &o.ask) {
        if let Some(r) = o.title {
            c.text(&a.title, r, style(13.0 * s).semi(), t.text);
        }
        c.round(*e, 7.0 * s, t.panel2);
        c.frame(*e, 7.0 * s, 1.0 * s, t.line, None);
        c.round(*b, 7.0 * s, t.acc);
        c.text(&a.button, *b, style(12.0 * s).semi().center(), t.acct);
    }
}
