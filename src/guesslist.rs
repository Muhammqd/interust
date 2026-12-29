//! The list below the address bar, or below the search box of the home page: what was typed, and the
//! pages that fit (guess.rs). It never takes the keyboard; native.rs passes on the arrow keys.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{json, Value};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::native::{x_of, y_of, Theme, CROSS, STAR};
use crate::paint::{self, style, R};

const FIND: &str = "M16.5 10.5C16.5 13.8 13.8 16.5 10.5 16.5C7.2 16.5 4.5 13.8 4.5 10.5C4.5 7.2 7.2 4.5 10.5 4.5C13.8 4.5 16.5 7.2 16.5 10.5ZM15 15 19.5 19.5";
const CLOCK: &str = "M20 12C20 16.4 16.4 20 12 20C7.6 20 4 16.4 4 12C4 7.6 7.6 4 12 4C16.4 4 20 7.6 20 12ZM12 7.5V12L15 14";
const GLOBE: &str = "M20 12C20 16.4 16.4 20 12 20C7.6 20 4 16.4 4 12C4 7.6 7.6 4 12 4C16.4 4 20 7.6 20 12ZM4 12H20M12 4C9 6.5 8.5 9.5 8.5 12C8.5 14.5 9 17.5 12 20C15 17.5 15.5 14.5 15.5 12C15.5 9.5 15 6.5 12 4";

#[derive(Clone, Debug)]
pub struct Row {
    /// what the box says when it is chosen, and what is opened
    pub go: String,
    pub text: String,
    /// in grey behind it
    pub more: String,
    /// "find", "go", "mark", "home" or "seen"
    pub kind: String,
    /// can be taken out of the history
    pub seen: bool,
}
impl Row {
    pub fn read(v: &Value) -> Row {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Row { go: s("go"), text: s("text"), more: s("more"), kind: s("kind"), seen: v["seen"] == true }
    }
}

struct List {
    h: HWND,
    rows: Vec<Row>,
    rects: Vec<R>,
    /// chosen with the keys; Enter opens it
    sel: usize,
    /// under the mouse, and whether that is its cross
    hot: Option<(usize, bool)>,
    down: Option<(usize, bool)>,
    /// where the mouse was; Windows also says that it moves when only the list does
    mouse: POINT,
    t: Theme,
    s: f32,
    size: (f32, f32),
    send: Rc<dyn Fn(String)>,
}
thread_local! {
    static L: RefCell<Option<List>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut List) -> T) -> Option<T> {
    L.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().map(f)))
}
pub fn is_open() -> bool {
    with(|_| ()).is_some()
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
            lpszClassName: w!("InterustGuess"),
            ..Default::default()
        };
        RegisterClassW(&c);
    });
    w!("InterustGuess")
}

/// `at`: the box, on the screen. The first row is what was typed. The answer of the mouse is
/// `{"c":"nav","q":..}` or `{"c":"guess_del","url":..}`.
pub fn show(own: HWND, at: R, mut rows: Vec<Row>, t: Theme, s: f32, send: Rc<dyn Fn(String)>) {
    let k = |v: f32| (v * s).round();
    unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: at.x as i32, y: at.y as i32 }, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcWork;
        let (w, y) = (at.w.max(k(300.0)).min((m.right - m.left) as f32), at.bottom() + k(4.0));
        // no more than there is room for below the box
        rows.truncate(((m.bottom as f32 - y - k(12.0)) / k(38.0)).max(2.0) as usize);
        let rects: Vec<R> = (0..rows.len()).map(|i| R::new(k(6.0), k(6.0) + i as f32 * k(38.0), w - k(12.0), k(38.0))).collect();
        let size = (w, k(12.0) + rows.len() as f32 * k(38.0));
        let x = (at.x as i32).min(m.right - w as i32).max(m.left);
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        // while typing goes on the same window stays, or it would flicker
        let old = with(|l| l.h);
        let h = match old {
            Some(h) => h,
            None => match CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class(), w!(""), WS_POPUP, x, y as i32, w as i32, size.1 as i32, own, None, GetModuleHandleW(None).unwrap_or_default(), None) {
                Ok(h) => h,
                Err(_) => return,
            },
        };
        L.with(|l| *l.borrow_mut() = Some(List { h, rows, rects, sel: 0, hot: None, down: None, mouse, t, s, size, send }));
        let _ = SetWindowPos(h, None, x, y as i32, w as i32, size.1 as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(h, None, false);
    }
}

/// An arrow key. The answer is what the box has to say now.
pub fn step(by: i32) -> Option<String> {
    with(|l| {
        let n = l.rows.len() as i32;
        l.sel = (l.sel as i32 + by).rem_euclid(n) as usize;
        let _ = unsafe { InvalidateRect(l.h, None, false) };
        l.rows[l.sel].go.clone()
    })
}
/// Back to what was typed.
pub fn first() {
    with(|l| {
        l.sel = 0;
        let _ = unsafe { InvalidateRect(l.h, None, false) };
    });
}
/// The chosen page, if it can be taken out of the history.
pub fn chosen_seen() -> Option<String> {
    with(|l| l.rows.get(l.sel).filter(|r| r.seen).map(|r| r.go.clone())).flatten()
}

impl List {
    fn cross(&self, r: R) -> R {
        let d = (26.0 * self.s).round();
        R::new(r.right() - d - (6.0 * self.s).round(), r.y + ((r.h - d) / 2.0).round(), d, d)
    }
    fn hit(&self, x: f32, y: f32) -> Option<(usize, bool)> {
        let i = self.rects.iter().position(|r| r.has(x, y))?;
        Some((i, self.rows[i].seen && self.cross(self.rects[i]).has(x, y)))
    }
    fn draw(&self, c: &mut paint::Canvas) {
        let (t, s) = (&self.t, self.s);
        c.frame(R::new(0.0, 0.0, self.size.0, self.size.1), 0.0, 1.0, t.line, None);
        for (i, (row, r)) in self.rows.iter().zip(&self.rects).enumerate() {
            let hot = self.hot.is_some_and(|h| h.0 == i);
            if self.sel == i || hot {
                c.round4(*r, [7.0 * s; 4], t.panel2, if self.sel == i { 1.0 } else { 0.6 });
            }
            let (sign, line) = match row.kind.as_str() {
                "find" => (FIND, Some(1.8)),
                "mark" => (STAR, None),
                "seen" => (CLOCK, Some(1.8)),
                _ => (GLOBE, Some(1.6)),
            };
            let d = (18.0 * s).round();
            c.icon(sign, R::new(r.x + (12.0 * s).round(), r.y + ((r.h - d) / 2.0).round(), d, d), t.muted, line);
            let x = r.x + (42.0 * s).round();
            let mut room = r.right() - x - (14.0 * s).round();
            if hot && row.seen {
                let b = self.cross(*r);
                if self.hot == Some((i, true)) {
                    c.round(b, b.w / 2.0, t.line);
                }
                c.icon(CROSS, b.inset((4.0 * s).round()), t.muted, Some(1.8));
                room = b.x - x - (6.0 * s).round();
            }
            // the name may take most of the row, the address gets the rest
            let (a, b) = (style(14.0 * s), style(13.0 * s));
            let w = paint::width(&row.text, a) + 2.0;
            let gap = (12.0 * s).round();
            let more = if row.more.is_empty() { 0.0 } else { (paint::width(&row.more, b) + 2.0).min(room * 0.4) + gap };
            let w = w.min(room - more);
            c.text(&row.text, R::new(x, r.y, w, r.h), a, t.text);
            if more > 0.0 {
                c.text(&row.more, R::new(x + w + gap, r.y, room - w - gap, r.h), b, t.muted);
            }
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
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
                let on = if m == WM_MOUSELEAVE { None } else { v.hit(x, y) };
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
            with(|v| v.down = v.hit(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let todo = with(|v| {
                let (i, cross) = v.down.take().filter(|d| v.hit(x, y) == Some(*d))?;
                let go = &v.rows[i].go;
                Some((v.send.clone(), if cross { json!({"c": "guess_del", "url": go}) } else { json!({"c": "nav", "q": go}) }, cross))
            });
            if let Some((send, v, cross)) = todo.flatten() {
                if !cross {
                    crate::native::guess_end();
                }
                send(v.to_string());
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
