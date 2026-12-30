//! "A new version is ready": a small window that comes down from the toolbar, in front of the page, with what
//! is new, "Later" and "Update". It never takes the keyboard. It follows the window of Interust, and is away
//! while a video fills the screen. Without a new version it does not exist, so it needs no memory.

use std::cell::RefCell;
use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::native::{x_of, y_of, Theme};
use crate::paint::{self, colorref, style, R};

const ARROW: &str = "M12 4V15.5M7 10.5L12 15.5L17 10.5M5 20H19";
/// how long it takes to come and to go, in milliseconds
const COMES: f32 = 320.0;
const GOES: f32 = 160.0;

struct Banner {
    h: HWND,
    own: HWND,
    /// the toolbar that it comes out of
    bar: HWND,
    version: String,
    notes: Vec<(String, R)>,
    later: R,
    now: R,
    hot: Option<bool>,
    down: Option<bool>,
    t: Theme,
    s: f32,
    size: (f32, f32),
    /// Windows makes the corners round and draws the edge
    round: bool,
    since: Instant,
    goes: bool,
    /// what is done at the end: true "Update", false "Later"
    said: fn(bool),
}
thread_local! {
    static B: RefCell<Option<Banner>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Banner) -> T) -> Option<T> {
    B.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().map(f)))
}
fn destroy() {
    let b = B.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.take()));
    if let Some(b) = b {
        let _ = unsafe { DestroyWindow(b.h) };
    }
}
/// It goes up again.
pub fn close() {
    with(|b| {
        if !b.goes {
            (b.goes, b.since) = (true, Instant::now());
            unsafe { SetTimer(b.h, 1, 10, None) };
        }
    });
}

fn class() -> windows::core::PCWSTR {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let c = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc_),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("InterustBanner"),
            ..Default::default()
        };
        RegisterClassW(&c);
    });
    w!("InterustBanner")
}

/// There is a new version. If it is said already, only its colours and its size are brought up to date.
pub fn show(own: HWND, bar: HWND, version: &str, notes: &str, t: Theme, s: f32, said: fn(bool)) {
    if with(|b| !b.goes && b.version == version && b.s == s && b.bar == bar) == Some(true) {
        with(|b| {
            if b.t != t {
                b.t = t;
                b.edge();
                let _ = unsafe { InvalidateRect(b.h, None, false) };
            }
        });
        return follow();
    }
    let came = with(|b| !b.goes) == Some(true); // (only the size has changed: it does not come down once more)
    destroy();
    let k = |v: f32| (v * s).round();
    let w = k(420.0);
    let (x, wide) = (k(56.0), w - k(56.0) - k(22.0));
    let mut y = k(46.0);
    let st = style(13.0 * s).wrap();
    let mut list = Vec::new();
    for l in notes.lines().map(|l| l.trim().trim_start_matches("- ")).filter(|l| !l.is_empty()).take(3) {
        let l: String = l.chars().take(220).collect();
        let h = paint::measure(&l, st, wide - k(14.0)).1.ceil() + 2.0;
        list.push((l, R::new(x + k(14.0), y, wide - k(14.0), h)));
        y += h + k(6.0);
    }
    y += k(if list.is_empty() { 0.0 } else { 9.0 });
    let bw = k(110.0);
    let now = R::new(w - k(18.0) - bw, y, bw, k(34.0));
    let later = R::new(now.x - k(8.0) - bw, y, bw, k(34.0));
    let size = (w, y + k(34.0) + k(16.0));
    unsafe {
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, class(), w!("Interust"), WS_POPUP, 0, 0, size.0 as i32, size.1 as i32, own, None, GetModuleHandleW(None).unwrap_or_default(), None) else { return };
        // (since Windows 11)
        let c = DWMWCP_ROUND;
        let round = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &c as *const _ as _, size_of_val(&c) as u32).is_ok();
        let since = if came { Instant::now() - std::time::Duration::from_secs(1) } else { Instant::now() };
        B.with(|l| *l.borrow_mut() = Some(Banner { h, own, bar, version: version.into(), notes: list, later, now, hot: None, down: None, t, s, size, round, since, goes: false, said }));
        with(|b| b.edge());
        SetTimer(h, 1, 10, None);
        SetTimer(h, 2, 400, None);
    }
    follow();
}

/// To its place below the toolbar, wherever that is now.
pub fn follow() {
    let Some((h, own, bar, size, s, at)) = with(|b| (b.h, b.own, b.bar, b.size, b.s, b.at())) else { return };
    unsafe {
        let mut r = RECT::default();
        let there = IsWindowVisible(own).as_bool() && !IsIconic(own).as_bool() && IsWindowVisible(bar).as_bool() && GetWindowRect(bar, &mut r).is_ok();
        if !there {
            let _ = ShowWindow(h, SW_HIDE);
            return;
        }
        let x = r.left + ((r.right - r.left) - size.0 as i32) / 2;
        let y = r.bottom as f32 + 10.0 * s - (1.0 - at) * 70.0 * s;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), (at * 255.0).round() as u8, LWA_ALPHA);
        let _ = SetWindowPos(h, None, x, y.round() as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

impl Banner {
    /// How far it is down: 0 to 1.
    fn at(&self) -> f32 {
        let ms = self.since.elapsed().as_secs_f32() * 1000.0;
        if self.goes {
            1.0 - (ms / GOES).min(1.0)
        } else {
            1.0 - (1.0 - (ms / COMES).min(1.0)).powi(3)
        }
    }
    fn edge(&self) {
        if self.round {
            let c = colorref(self.t.line);
            let _ = unsafe { DwmSetWindowAttribute(self.h, DWMWA_BORDER_COLOR, &c as *const _ as _, size_of_val(&c) as u32) };
        }
    }
    fn hit(&self, x: f32, y: f32) -> Option<bool> {
        [(self.now, true), (self.later, false)].into_iter().find(|b| b.0.has(x, y)).map(|b| b.1)
    }
    fn draw(&self, c: &mut paint::Canvas) {
        let (t, s) = (&self.t, self.s);
        let k = |v: f32| (v * s).round();
        if !self.round {
            c.frame(R::new(0.0, 0.0, self.size.0, self.size.1), 0.0, 1.0, t.line, None);
        }
        c.icon(ARROW, R::new(k(19.0), k(16.0), k(22.0), k(22.0)), t.acc, Some(1.8));
        c.text(&format!("Interust {} is ready", self.version), R::new(k(56.0), k(14.0), self.size.0 - k(74.0), k(26.0)), style(15.0 * s).semi(), t.text);
        for (l, r) in &self.notes {
            c.round(R::new(r.x - k(14.0), r.y + k(7.0), k(4.0), k(4.0)), k(2.0), t.acc);
            c.text(l, *r, style(13.0 * s).wrap(), t.muted);
        }
        for (r, yes, label) in [(self.later, false, "Later"), (self.now, true, "Update")] {
            let hot = self.hot == Some(yes);
            let ground = if yes { t.acc } else { t.panel2 };
            c.round(r, 8.0 * s, if hot { paint::mix(ground, if yes { t.text } else { t.line }, if yes { 0.18 } else { 0.7 }) } else { ground });
            c.text(label, r, style(13.0 * s).semi().center(), if yes { t.acct } else { t.text });
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (x_of(l) as f32, y_of(l) as f32);
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => {
            let (at, goes) = with(|b| (b.at(), b.goes)).unwrap_or((1.0, false));
            if w.0 == 1 && goes && at <= 0.0 {
                destroy();
                return LRESULT(0);
            }
            if w.0 == 1 && !goes && at >= 1.0 {
                let _ = KillTimer(h, 1);
            }
            follow();
            return LRESULT(0);
        }
        WM_PAINT => {
            let back = with(|v| v.t.panel).unwrap_or_default();
            paint::painting(h, back, |c| {
                with(|v| v.draw(c));
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let new = with(|v| {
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
            // (while it goes it hears nothing more)
            let yes = with(|v| v.down.take().filter(|d| v.hit(x, y) == Some(*d) && !v.goes).map(|d| (d, v.said))).flatten();
            if let Some((yes, said)) = yes {
                close();
                said(yes);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
