//! The list below a box for signing in: the saved users of this website. It never takes the keyboard, so
//! typing goes on in the page; the page sends the arrow keys here (page.js).

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::native::{x_of, y_of, Theme, KEY};
use crate::paint::{self, style, R};

/// More are found on the page "Passwords".
pub const MOST: usize = 6;

struct List {
    h: HWND,
    /// user, and where it was saved if that is another address
    rows: Vec<(String, String)>,
    /// the place of each, and of the line below them
    rects: Vec<R>,
    hot: Option<usize>,
    down: Option<usize>,
    /// where the mouse was; Windows also says that it moves when only the list does
    mouse: POINT,
    t: Theme,
    s: f32,
    w: f32,
    hh: f32,
    send: Rc<dyn Fn(String)>,
}
thread_local! {
    static L: RefCell<Option<List>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut List) -> T) -> Option<T> {
    L.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().map(f)))
}
pub fn is_open() -> bool {
    L.with(|l| l.try_borrow().map_or(true, |l| l.is_some()))
}
pub fn close() {
    let l = L.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.take()));
    if let Some(l) = l {
        let _ = unsafe { DestroyWindow(l.h) };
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
            lpszClassName: w!("InterustFill"),
            ..Default::default()
        };
        RegisterClassW(&c);
    });
    w!("InterustFill")
}

/// `at`: the box in the page, on the screen. The answer is `{"c":"pw_fill","i":..}` or `{"c":"pw_open"}`.
pub fn open(own: HWND, at: R, rows: Vec<(String, String)>, t: Theme, s: f32, send: Rc<dyn Fn(String)>) {
    close();
    let k = |v: f32| (v * s).round();
    let wide = rows.iter().map(|r| paint::width(&r.0, style(14.0 * s)).max(paint::width(&r.1, style(12.0 * s)))).fold(0.0, f32::max);
    let w = (wide + k(64.0)).max(at.w).clamp(k(220.0), k(420.0)).round();
    let (mut y, mut rects) = (k(6.0), Vec::new());
    for r in &rows {
        let h = k(if r.1.is_empty() { 36.0 } else { 50.0 });
        rects.push(R::new(k(6.0), y, w - k(12.0), h));
        y += h;
    }
    y += k(9.0);
    rects.push(R::new(k(6.0), y, w - k(12.0), k(32.0)));
    let hh = y + k(38.0);
    unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: at.x as i32, y: at.y as i32 }, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcWork;
        let x = (at.x as i32).min(m.right - w as i32).max(m.left);
        let below = (at.bottom() + k(2.0)) as i32;
        let y = if below + hh as i32 > m.bottom { (at.y - hh - k(2.0)) as i32 } else { below }.max(m.top);
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class(), w!(""), WS_POPUP, x, y, w as i32, hh as i32, own, None, GetModuleHandleW(None).unwrap_or_default(), None) else { return };
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        L.with(|l| *l.borrow_mut() = Some(List { h, rows, rects, hot: None, down: None, mouse, t, s, w, hh, send }));
        let _ = ShowWindow(h, SW_SHOWNA);
    }
}

/// A key that was pressed in the page.
pub fn key(k: &str) {
    let on = with(|l| {
        let n = l.rects.len();
        match k {
            "ArrowDown" => l.hot = Some(l.hot.map_or(0, |i| (i + 1) % n)),
            "ArrowUp" => l.hot = Some(l.hot.map_or(n - 1, |i| (i + n - 1) % n)),
            _ => {}
        }
        let _ = unsafe { InvalidateRect(l.h, None, false) };
        l.hot
    });
    match k {
        "Enter" => pick(on.flatten()),
        "Escape" => close(),
        _ => {}
    }
}
fn pick(i: Option<usize>) {
    let Some(i) = i else { return };
    let Some((send, n)) = with(|l| (l.send.clone(), l.rows.len())) else { return };
    close();
    send(if i < n { json!({"c": "pw_fill", "i": i}) } else { json!({"c": "pw_open"}) }.to_string());
}

impl List {
    fn draw(&self, c: &mut paint::Canvas) {
        let (t, s) = (&self.t, self.s);
        c.frame(R::new(0.0, 0.0, self.w, self.hh), 0.0, 1.0, t.line, None);
        for (i, r) in self.rects.iter().enumerate() {
            if self.hot == Some(i) {
                c.round(*r, 7.0 * s, t.panel2);
            }
            let Some((user, site)) = self.rows.get(i) else {
                c.fill(R::new(r.x, r.y - (5.0 * s).round(), r.w, s.max(1.0).round()), t.line);
                c.text("Saved passwords\u{2026}", R::new(r.x + 12.0 * s, r.y, r.w - 24.0 * s, r.h), style(13.0 * s), t.muted);
                continue;
            };
            let (x, w) = (r.x + 38.0 * s, r.w - 48.0 * s);
            c.icon(KEY, R::new(r.x + 10.0 * s, r.y + (r.h - 18.0 * s) / 2.0, 18.0 * s, 18.0 * s), t.muted, None);
            let user = if user.is_empty() { "(no user name)" } else { user };
            if site.is_empty() {
                c.text(user, R::new(x, r.y, w, r.h), style(14.0 * s), t.text);
            } else {
                c.text(user, R::new(x, r.y + 6.0 * s, w, 20.0 * s), style(14.0 * s), t.text);
                c.text(site, R::new(x, r.y + 26.0 * s, w, 17.0 * s), style(12.0 * s), t.muted);
            }
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
    let hit = |v: &List| v.rects.iter().position(|r| r.has(x, y));
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            let back = with(|v| v.t.panel).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|v| v.draw(c));
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let new = with(|v| {
                if m == WM_MOUSEMOVE && std::mem::replace(&mut v.mouse, p) == p {
                    return false;
                }
                let on = if m == WM_MOUSELEAVE { None } else { hit(v) };
                std::mem::replace(&mut v.hot, on) != on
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
            with(|v| v.down = hit(v));
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            pick(with(|v| v.down.take().filter(|d| hit(v) == Some(*d))).flatten());
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
