//! How it all looks: paints what is in `App`, and says what can be tapped where.

use crate::app::{host, web, Act, App, Down, How, Line, Over, Set, Sheet, BAR, LAYOUTS, LOW, MOST_SITES, ROW};
use crate::groups::{Aim, COLORS, STRIP};
use crate::guess;
use crate::icons::*;
use crate::keys::site_name;
use crate::motion::ease;
use crate::news::{self, Step};
use crate::pen::{code, mix, rgb, Pen, Rgb, Side, Theme, ACCENTS, PRESETS, R, RED};
use crate::tint;
use crate::shared::host_of;
use crate::values::speed;

const SHARE: &str = "M12 15V4M8 7.5 12 3.5 16 7.5M6 11H5V20H19V11H18";
const COPY: &str = "M9 9H19V20H9ZM15 9V5H5V16H9";
const WARN: &str = "M12 4 21 19.5H3ZM12 10V14.5M12 17V17.1";
const HOUSE: &str = "M4.5 11 12 4.5 19.5 11M6.5 9.5V19.5H17.5V9.5";
const STAR_LINE: &str = "M12 4 14.4 9 19.9 9.7 15.9 13.5 16.9 18.9 12 16.3 7.1 18.9 8.1 13.5 4.1 9.7 9.6 9Z";
const BOOK: &str = "M7 4H17V20L12 16.2 7 20Z";
const LOAD: &str = "M12 4V15M7.5 10.8 12 15.3 16.5 10.8M5 19.5H19";
const GEAR: &str = "M4 7H11M17 7H20M4 17H7M13 17H20M17 7C17 8.7 15.7 10 14 10C12.3 10 11 8.7 11 7C11 5.3 12.3 4 14 4C15.7 4 17 5.3 17 7ZM13 17C13 18.7 11.7 20 10 20C8.3 20 7 18.7 7 17C7 15.3 8.3 14 10 14C11.7 14 13 15.3 13 17Z";
const SCREEN: &str = "M4 5H20V16H4ZM9 20H15M12 16V20";
const GLASSES: &str = "M3 11H21M6 11 7.5 5H16.5L18 11M10.5 15.5C10.5 17.4 9 19 7 19C5 19 3.5 17.4 3.5 15.5C3.5 13.6 5 12 7 12C9 12 10.5 13.6 10.5 15.5ZM20.5 15.5C20.5 17.4 19 19 17 19C15 19 13.5 17.4 13.5 15.5C13.5 13.6 15 12 17 12C19 12 20.5 13.6 20.5 15.5ZM10.5 15H13.5";
const SHIELD: &str = "M12 3.5 5 6V11.5C5 16 8 19.3 12 20.5C16 19.3 19 16 19 11.5V6Z";
const PEN: &str = "M5 19 5.8 15.2 15.8 5.2 18.8 8.2 8.8 18.2ZM13.8 7.2 16.8 10.2";
const BIN: &str = "M5 7H19M9.5 7V4.5H14.5V7M7 7 8 20H16L17 7";
const PAUSE: &str = "M9 6V18M15 6V18";
const PLAY: &str = "M8 5.5 18 12 8 18.5Z";
const UP: &str = "M6 14.5 12 8.5 18 14.5";
const DOWN: &str = "M6 9.5 12 15.5 18 9.5";
const TICK: &str = "M5 12.5 10 17.5 19 7.5";
const UNDO: &str = "M8.5 5 4.5 9 8.5 13M4.5 9H14C17.5 9 19.5 11.3 19.5 14C19.5 16.7 17.5 19 14 19H9";
const LEFT: &str = "M14.5 6 8.5 12 14.5 18";
const RIGHT: &str = "M9.5 6 15.5 12 9.5 18";
const PICTURE: &str = "M4 5H20V19H4ZM4 16 9 11 13 15 16 12 20 16M16 8.8V8.9";
const KEY: &str = "M12.5 12H21M18 12V15.5M15 12V14.5M12.5 12C12.5 14.5 10.5 16.5 8 16.5C5.5 16.5 3.5 14.5 3.5 12C3.5 9.5 5.5 7.5 8 7.5C10.5 7.5 12.5 9.5 12.5 12Z";
const EYE: &str = "M2.5 12C5 7.8 8.3 5.8 12 5.8C15.7 5.8 19 7.8 21.5 12C19 16.2 15.7 18.2 12 18.2C8.3 18.2 5 16.2 2.5 12ZM15 12C15 13.7 13.7 15 12 15C10.3 15 9 13.7 9 12C9 10.3 10.3 9 12 9C13.7 9 15 10.3 15 12Z";
const TONGUE: &str = "M3 6H13M8 3.5V6M10.8 6C10.2 9.6 7.6 12.6 3.8 14.2M5.4 9C6.6 11.4 8.8 13.2 11.4 14.2M11.5 20.5L16 10L20.5 20.5M13 17.2H19";
const GROUP: &str = "M4 4H10.5V10.5H4ZM13.5 4H20V10.5H13.5ZM4 13.5H10.5V20H4ZM13.5 13.5H20V20H13.5Z";
const DROP: &str = "M12 3.5C9 7.5 6 10.6 6 14C6 17.4 8.7 20 12 20C15.3 20 18 17.4 18 14C18 10.6 15 7.5 12 3.5Z";
const MOON: &str = "M19.5 14.5C15 16 9 12.5 9.5 4.5C5.5 6 3.5 10 4.5 14C5.8 19 10.5 21 14.5 19.8C17 19 18.7 17 19.5 14.5Z";
const PERSON: &str = "M16 8.5C16 10.7 14.2 12.5 12 12.5C9.8 12.5 8 10.7 8 8.5C8 6.3 9.8 4.5 12 4.5C14.2 4.5 16 6.3 16 8.5ZM4.5 20C5 16.8 8 15 12 15C16 15 19 16.8 19.5 20";
const WHITE: Rgb = (255, 255, 255);

type Hits = Vec<(R, Act)>;

fn name_of(site: &str) -> &str {
    crate::passwords::name(site)
}
fn color(h: &str, t: &Theme) -> Rgb {
    let i = h.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % ACCENTS.len();
    if t.light { ACCENTS[i].2 } else { ACCENTS[i].1 }
}
fn title(t: &crate::app::Tab) -> String {
    if t.home || t.url.is_empty() { "Home page".into() } else if t.title.is_empty() { host(&t.url) } else { t.title.clone() }
}
fn letter(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map_or("•".into(), |c| c.to_uppercase().collect())
}
pub fn size(b: u64) -> String {
    match b as f64 {
        b if b < 1e3 => format!("{b} B"),
        b if b < 1e6 => format!("{:.0} KB", b / 1e3),
        b if b < 1e9 => format!("{:.1} MB", b / 1e6),
        b => format!("{:.2} GB", b / 1e9),
    }
}

/// Where the text is typed, what stands there when it is empty, and what is typed.
pub fn field(a: &App) -> Option<(R, &'static str, &str)> {
    match a.over {
        Over::Typing => Some((R::new(52.0, if a.types_low() { a.h - BAR + 8.0 } else { 8.0 }, a.w - 100.0, 40.0), "Search or enter an address", &a.typed)),
        Over::None => a.find.as_ref().map(|f| (R::new(8.0, 8.0, a.w - 212.0, 40.0), "Find on this page", f.0.as_str())),
        Over::Marks | Over::History | Over::Downs | Over::Keys => Some((R::new(16.0, BAR + 8.0, a.w - 32.0, 42.0), "Search", &a.query)),
        _ => None,
    }
}
/// What the screen with the tabs consists of: the card of a tab, or the line above a group (both by their number).
#[derive(Clone, Copy, PartialEq)]
pub enum Spot {
    Tab(usize),
    Group(usize),
}
/// Where they are, and where it all ends.
pub fn spots(a: &App) -> (Vec<(Spot, R)>, f32) {
    let n = if a.w > 600.0 { 4 } else { 2 };
    let w = (a.w - 12.0 * (n + 1) as f32) / n as f32;
    let h = (w * 1.2).min(a.h * 0.6).max(110.0) + 38.0;
    let (mut l, mut y) = (Vec::new(), BAR + 12.0 - a.scroll);
    for g in 0..=a.groups.len() {
        let own = if g == 0 { None } else { Some(&a.groups[g - 1]) };
        if own.is_some() {
            l.push((Spot::Group(g - 1), R::new(12.0, y, a.w - 24.0, 46.0)));
            y += 46.0 + 12.0;
        }
        if own.is_some_and(|g| g.folded) {
            continue;
        }
        let mut k = 0usize;
        for (i, _) in a.tabs.iter().enumerate().filter(|t| t.1.group == own.map_or(0, |g| g.id)) {
            l.push((Spot::Tab(i), R::new(12.0 + (k % n) as f32 * (w + 12.0), y + (k / n) as f32 * (h + 12.0), w, h)));
            k += 1;
        }
        y += k.div_ceil(n) as f32 * (h + 12.0);
    }
    (l, y - 12.0)
}
/// Where the card of this tab is, or the line of its group, if that is folded up.
pub fn place(a: &App, i: usize) -> Option<R> {
    let l = spots(a).0;
    let own = a.tabs.get(i)?.group;
    l.iter().find(|s| s.0 == Spot::Tab(i)).or_else(|| l.iter().find(|s| matches!(s.0, Spot::Group(g) if a.groups[g].id == own))).map(|s| s.1)
}

/// Paints all, and says what can be tapped where; later ones lie above earlier ones.
/// What is at the right end of the address bar.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Nothing,
    Reload,
    Tabs,
}

pub fn view(a: &App) -> (Pen, Hits) {
    let (screen, sheet, hits) = parts(a);
    (whole(a, &screen, &sheet), hits)
}
/// The same for Android. What was painted is kept: when a screen or a sheet goes, it is still seen for a moment.
pub fn paint(a: &App) -> Vec<u8> {
    a.motion.knobs.borrow_mut().clear();
    let (screen, sheet, _) = parts(a);
    let all = whole(a, &screen, &sheet).done();
    *a.motion.last.borrow_mut() = (screen, sheet);
    all
}
/// Puts the screen and the sheet together, with all that is just coming or going.
fn whole(a: &App, screen: &[u8], sheet: &[u8]) -> Pen {
    let (m, mut p) = (&a.motion, Pen::default());
    let all = R::new(0.0, 0.0, a.w, a.h);
    let (x, y) = (a.w / 2.0, a.h * 0.42);
    let e = ease(m.show);
    if e < 1.0 {
        p.again(&m.under);
        // it comes out of what was there
        p.faint(e);
        p.grow(0.965 + 0.035 * e, x, y);
        p.again(screen);
        p.free();
        p.free();
    } else {
        p.again(screen);
    }
    let e = ease(m.out);
    if e < 1.0 && !m.above.is_empty() {
        p.faint((1.0 - m.out).powi(2));
        p.grow(1.0 - 0.03 * e, x, y);
        p.again(&m.above);
        p.free();
        p.free();
    }
    // what the finger has just left grows dark again
    let glow = |p: &mut Pen| {
        if m.gone < 1.0 && m.lit.w > 0.0 {
            p.round(m.lit, corner(m.lit), a.theme().text, LIT * m.press.max(0.6) * (1.0 - m.gone));
        }
    };
    if a.sheet == Sheet::None {
        glow(&mut p);
    }
    let dark = |p: &mut Pen, by: f32| {
        if by > 0.003 {
            p.round(all, 0.0, (0, 0, 0), 0.5 * by);
        }
    };
    let high = m.tall.get().max(1.0);
    if m.down < 1.0 && !m.sheet.is_empty() {
        let e = ease(m.down);
        if a.sheet == Sheet::None {
            dark(&mut p, (1.0 - e) * (1.0 - m.pull / high).max(0.0));
        }
        p.shift(0.0, m.pull + (high + 12.0 - m.pull).max(0.0) * e);
        p.again(&m.sheet);
        p.free();
    }
    if a.sheet != Sheet::None {
        dark(&mut p, ease(m.rise) * (1.0 - m.pull / high).max(0.0));
        p.shift(0.0, m.pull);
        p.again(sheet);
        glow(&mut p);
        p.free();
    }
    p
}
/// How much brighter that is what a finger is on.
const LIT: f32 = 0.1;
fn corner(r: R) -> f32 {
    if r.w == r.h { r.h / 2.0 } else { (r.h / 2.0).min(14.0) }
}

/// The screen, the sheet on it, and what can be tapped.
fn parts(a: &App) -> (Vec<u8>, Vec<u8>, Hits) {
    let mut v = View { a, t: a.theme(), p: Pen::default(), hits: Vec::new() };
    a.most.set(0.0);
    if a.w < 1.0 {
        return (Vec::new(), Vec::new(), v.hits);
    }
    if a.over == Over::None {
        if a.tab().home {
            v.home();
        }
        v.bar();
        if a.sheet == Sheet::None && a.note.is_none() && !v.keys() {
            v.offer();
        }
        if a.news_shown() {
            v.news();
        } else if a.usual_shown() {
            v.usual();
        }
    } else {
        // (wider than the screen: it is a bit smaller while it comes)
        v.p.fill(R::new(-30.0, -60.0, a.w + 60.0, a.h + 120.0), v.t.bg);
        match a.over {
            Over::Typing => v.typing(),
            Over::Tabs => v.tabs(),
            _ => v.list(),
        }
    }
    if a.sheet == Sheet::None {
        v.note();
    }
    if a.sheet == Sheet::None {
        v.press();
    }
    let screen = std::mem::take(&mut v.p).done();
    if a.sheet != Sheet::None {
        v.sheet();
        v.press();
    }
    (screen, v.p.done(), v.hits)
}

struct View<'a> {
    a: &'a App,
    t: Theme,
    p: Pen,
    hits: Hits,
}

impl View<'_> {
    fn hit(&mut self, r: R, act: Act) {
        self.hits.push((r, act));
    }
    /// What the finger is on looks a little different.
    fn press(&mut self) {
        let Some(act) = self.a.pressed() else { return };
        if matches!(act, Act::Nothing | Act::Close) && self.a.sheet != Sheet::None || *act == Act::Nothing {
            return;
        }
        if let Some((r, _)) = self.hits.iter().rev().find(|h| h.1 == *act) {
            self.p.round(*r, corner(*r), self.t.text, LIT * self.a.motion.press);
        }
    }
    fn icon(&mut self, icon: &str, r: R, c: Rgb) {
        let filled = [DOTS, RELOAD, STAR].contains(&icon);
        self.p.icon(icon, r, c, if filled { 0.0 } else { 1.8 });
    }
    fn button(&mut self, r: R, icon: &str, act: Act) {
        self.icon(icon, r.middle(24.0), self.t.text);
        self.hit(r, act);
    }
    fn left(&mut self, s: &str, r: R, size: f32, c: Rgb) {
        self.p.text(s, r, size, false, Side::Left, c);
    }
    /// Two lines of text in the middle of `r`, or one.
    fn two(&mut self, a: &str, b: &str, r: R, ink: Rgb) {
        if b.is_empty() {
            return self.left(a, r, 16.0, ink);
        }
        let y = r.y + r.h / 2.0;
        self.left(a, R::new(r.x, y - 21.0, r.w, 22.0), 16.0, ink);
        self.left(b, R::new(r.x, y + 1.0, r.w, 20.0), 13.0, self.t.muted);
    }
    /// The logo of a website, or the first letter of its name.
    fn logo(&mut self, h: &str, name: &str, r: R, ground: Rgb) {
        self.p.round(r, r.h / 2.0, ground, 1.0);
        if self.a.logos.contains(h) {
            let i = r.middle(r.h * 0.6);
            self.p.image(&format!("logo:{h}"), i, i.h * 0.2, 1.0);
        } else {
            self.p.text(&letter(name), r, r.h * 0.42, true, Side::Center, color(h, &self.t));
        }
    }
    /// A switch. `act` is what turns it: then it is known how it was before.
    fn toggle(&mut self, x: f32, y: f32, on: bool, act: &Act) {
        let m = &self.a.motion;
        let to = on as u8 as f32;
        let at = match &m.flip {
            Some((a, was)) if a == act && *was != on => (1.0 - to) + (2.0 * to - 1.0) * ease(m.turn),
            _ => to,
        };
        m.knobs.borrow_mut().push((act.clone(), on));
        let (t, r) = (self.t, R::new(x - 44.0, y - 12.0, 44.0, 24.0));
        self.p.round(r, 12.0, mix(t.line, t.acc, at), 1.0);
        self.p.round(R::new(r.x + 2.0 + 20.0 * at, r.y + 2.0, 20.0, 20.0), 10.0, mix(WHITE, if t.light { WHITE } else { t.bg }, at), 1.0);
    }

    // ---------------------------------------------------------------- page and home page

    fn bar(&mut self) {
        let (w, t, home) = (self.a.w, self.t, self.a.tab().home);
        let tab = self.a.tab();
        let all = R::new(0.0, 0.0, w, BAR);
        // (on a website nothing may lie there when its bars are at the lower edge)
        if self.a.edges().0 > 0.0 {
            if !home {
                self.p.fill(all, t.panel);
            }
            self.hit(all, Act::Nothing);
        }
        if let Some(f) = &self.a.find {
            self.p.round(R::new(8.0, 8.0, w - 212.0, 40.0), 20.0, t.panel2, 1.0);
            let say = if f.0.is_empty() { String::new() } else if f.2 == 0 { "0".into() } else { format!("{}/{}", f.1, f.2) };
            self.p.text(&say, R::new(w - 204.0, 0.0, 56.0, BAR), 13.0, false, Side::Center, t.muted);
            self.button(R::new(w - 146.0, 4.0, 48.0, 48.0), UP, Act::FindNext(false));
            self.button(R::new(w - 98.0, 4.0, 48.0, 48.0), DOWN, Act::FindNext(true));
            return self.button(R::new(w - 50.0, 4.0, 48.0, 48.0), CROSS, Act::Close);
        }
        let ink = if home && self.a.set.wall > 0 && !self.a.private { WHITE } else { t.text };
        let (_, low) = self.a.edges();
        let h = self.a.h;
        // (behind the home page there may still be a page)
        let back = if home { web(&tab.url) } else { true };
        match self.a.layout() {
            // one bar at the top
            0 => {
                let x = if home { 12.0 } else { 52.0 };
                if !home {
                    self.button(R::new(2.0, 4.0, 48.0, 48.0), HOUSE, Act::Home);
                }
                self.address(R::new(x, 8.0, w - x - 96.0, 40.0), Beside::Nothing);
                self.loads(BAR - 2.5);
                self.count(R::new(w - 96.0, 4.0, 48.0, 48.0), 21.0, ink);
                self.dots(R::new(w - 48.0, 4.0, 48.0, 48.0), ink);
            }
            // two round buttons and the address between them
            1 if low > 0.0 => {
                let y = h - low;
                self.hit(R::new(0.0, y, w, low), Act::Nothing);
                if !home {
                    self.p.fill(R::new(0.0, y, w, low), t.bg);
                    self.loads(y);
                }
                // (on its side, or on a tablet, it stays a small group in the middle)
                let all = w.min(560.0);
                let (x, y) = ((w - all) / 2.0, y + 7.0);
                let (l, r) = (R::new(x + 10.0, y, 46.0, 46.0), R::new(x + all - 56.0, y, 46.0, 46.0));
                for c in [l, r] {
                    self.glass(c);
                }
                self.icon(BACK, l.middle(23.0), if back { t.text } else { t.line });
                self.hit(l.inset(-5.0), if back { Act::Back } else { Act::Nothing });
                self.address(R::new(x + 64.0, y, all - 128.0, 46.0), Beside::Tabs);
                self.dots(r, t.text);
            }
            l => {
                if l == 3 {
                    self.address(R::new(12.0, 8.0, w - 24.0, 40.0), Beside::Reload);
                    self.loads(BAR - 2.5);
                }
                if l == 1 || low == 0.0 {
                    return; // the keyboard is there
                }
                let y = h - LOW;
                self.hit(R::new(0.0, h - low, w, low), Act::Nothing);
                if !home {
                    self.p.fill(R::new(0.0, h - low, w, low), t.panel);
                    if t.light {
                        self.p.fill(R::new(0.0, h - low, w, 1.0), t.line);
                    }
                }
                if l == 2 {
                    self.address(R::new(12.0, h - low + 7.0, w - 24.0, 40.0), Beside::Reload);
                    self.loads(h - low);
                }
                let b = |i: usize| R::new(w / 5.0 * i as f32, y, w / 5.0, LOW);
                let fwd = !home && tab.fwd;
                for (i, icon, can, act) in [(0, BACK, back, Act::Back), (1, FORWARD, fwd, Act::Fwd), (2, if home { PLUS } else { HOUSE }, true, if home { Act::New } else { Act::Home })] {
                    self.icon(icon, b(i).middle(24.0), if can { ink } else if home { t.muted } else { t.line });
                    self.hit(b(i), if can { act } else { Act::Nothing });
                }
                self.count(b(3), 21.0, ink);
                self.dots(b(4), ink);
            }
        }
    }
    /// The ground of what lies free on the home page or on a dark edge.
    fn glass(&mut self, r: R) {
        let t = self.t;
        self.p.round(r, r.h / 2.0, if t.light { t.panel } else { t.panel2 }, 0.94);
        if t.light {
            self.p.frame(r.inset(0.5), r.h / 2.0, 1.0, t.line);
        }
    }
    /// The address of the page. On the home page it is there to search.
    fn address(&mut self, b: R, beside: Beside) {
        let (t, tab) = (self.t, self.a.tab());
        if tab.home || beside == Beside::Tabs {
            self.glass(b);
        } else {
            self.p.round(b, b.h / 2.0, if t.light { t.panel2 } else { t.bg }, 1.0);
        }
        let safe = tab.home || !tab.url.starts_with("http://");
        let i = R::new(b.x + 13.0, b.y + (b.h - 18.0) / 2.0, 18.0, 18.0);
        let sign = if self.a.private { GLASSES } else if tab.home { FIND } else if safe { GLOBE } else { WARN };
        self.p.icon(sign, i, if safe { t.muted } else { RED }, 1.8);
        let right = if beside == Beside::Nothing || (tab.home && beside == Beside::Reload) { 14.0 } else { 46.0 };
        let r = R::new(b.x + 39.0, b.y, b.w - 39.0 - right, b.h);
        if tab.home {
            self.left(if r.w > 196.0 { "Search or enter an address" } else { "Search" }, r, 15.0, t.muted);
        } else {
            self.left(&host(&tab.url), r, 15.0, t.text);
        }
        self.hit(b, Act::Address);
        let r = R::new(b.x + b.w - 46.0, b.y - 4.0, 46.0, b.h + 8.0);
        match beside {
            Beside::Tabs => self.count(r, 20.0, t.text),
            // load again, or stop
            Beside::Reload if !tab.home => {
                self.icon(if tab.load < 100 { CROSS } else { RELOAD }, r.middle(20.0), t.muted);
                self.hit(r, Act::Reload);
            }
            _ => {}
        }
    }
    /// How far the page is loaded.
    fn loads(&mut self, y: f32) {
        let (w, t, tab) = (self.a.w, self.t, self.a.tab());
        if tab.home {
            return;
        }
        let m = &self.a.motion;
        if tab.load < 100 || m.fade > 0.0 {
            let (at, e) = if m.still { (tab.load as f32, 1.0) } else { (m.bar, m.fade.max((tab.load < 100) as u8 as f32)) };
            self.p.round(R::new(0.0, y, w, 2.5), 0.0, t.line, e);
            self.p.round(R::new(0.0, y, w * at.max(5.0) / 100.0, 2.5), 0.0, t.acc, e);
        } else if t.light && y < BAR {
            self.p.fill(R::new(0.0, y + 1.5, w, 1.0), t.line);
        }
    }
    /// The number of tabs.
    fn count(&mut self, r: R, size: f32, ink: Rgb) {
        self.p.frame(r.middle(size), 6.0, 1.9, ink);
        let n = self.a.tabs.len();
        self.p.text(&if n > 99 { ":D".into() } else { n.to_string() }, r, 12.0, true, Side::Center, ink);
        self.hit(r, Act::Tabs);
    }
    fn dots(&mut self, r: R, ink: Rgb) {
        self.icon(DOTS, r.middle(24.0), ink);
        self.hit(r, Act::Menu);
    }
    fn home(&mut self) {
        let (a, t) = (self.a, self.t);
        let (w, h) = (a.w, a.h);
        let wall = a.set.wall > 0 && !a.private;
        if wall {
            self.p.fill(R::new(0.0, 0.0, w, h), t.bg);
            self.p.image(&format!("wall:{}", a.set.wall), R::new(0.0, 0.0, w, h), 0.0, 1.0);
            self.p.round(R::new(0.0, 0.0, w, h), 0.0, (0, 0, 0), if a.set.soft { 0.38 } else { 0.1 });
        } else {
            let s = if t.light { 0.6 } else { 1.0 };
            let second = if a.private { (0x6a, 0x3c, 0x9a) } else if a.set.theme == 3 { t.acc } else { (0x3c, 0x9a, 0x9a) };
            self.p.glow(R::new(0.0, 0.0, w, h), t.bg, [(0.0, h * 0.16, w * 1.05, t.acc, 0.22 * s), (w, h * 0.92, w, second, 0.2 * s)]);
        }
        let ink = if wall { WHITE } else { t.text };
        // on its side a phone is not high
        let low = h < 420.0;
        let (over, under) = a.edges();
        let y = if low {
            over - 2.0
        } else {
            // many websites on a small phone: they begin higher, so that no bar lies on them
            let n = if w > 600.0 { 6 } else { 4 };
            let rows = if a.private { 1 } else { (a.sites.len() + (a.sites.len() < MOST_SITES) as usize).div_ceil(n) };
            (h * 0.17).min(h - under - 174.0 - rows as f32 * 100.0).max(over + 12.0)
        };
        let head = R::new(0.0, y, w, 56.0);
        if a.private {
            self.p.text("Incognito", head, 34.0, true, Side::Center, ink);
        } else {
            self.p.pair(("Inte", ink), ("rust", if wall && t.light { ACCENTS[a.set.accent % ACCENTS.len()].1 } else { t.acc }), head, 42.0);
        }
        let bw = (w - 40.0).min(560.0);
        let b = R::new((w - bw) / 2.0, y + if low { 56.0 } else { 84.0 }, bw, 54.0);
        self.p.round(b, 27.0, if t.light { t.panel } else { t.panel2 }, if wall { 0.88 } else { 1.0 });
        if t.light && !wall {
            self.p.frame(b, 27.0, 1.0, t.line);
        }
        self.icon(FIND, R::new(b.x + 17.0, b.y + 16.0, 22.0, 22.0), t.muted);
        self.left("Search or enter an address", R::new(b.x + 50.0, b.y, b.w - 66.0, b.h), 16.0, t.muted);
        self.hit(b, Act::Address);
        let top = b.y + b.h + if low { 12.0 } else { 30.0 };
        if a.private {
            let r = R::new(b.x + 6.0, top, bw - 12.0, 50.0);
            self.p.para("Pages are not kept in the history. Cookies go when you close all incognito tabs.", r, 14.0, t.muted);
            let r = R::new(r.x, top + 56.0, r.w, 50.0);
            return self.p.para("Websites, your provider and the owner of your network can still see what you do.", r, 14.0, t.muted);
        }
        let n = if w > 600.0 { 6 } else { 4 };
        let cw = bw / n as f32;
        let more = (a.sites.len() < MOST_SITES) as usize;
        for i in 0..a.sites.len() + more {
            let r = R::new(b.x + cw * (i % n) as f32, top + (i / n) as f32 * 100.0, cw, 94.0);
            let c = R::new(r.x + (cw - 56.0) / 2.0, r.y + 4.0, 56.0, 56.0);
            let ground = if t.light { t.panel } else { t.panel2 };
            let name = R::new(r.x + 2.0, r.y + 64.0, cw - 4.0, 22.0);
            if let Some(s) = a.sites.get(i) {
                self.logo(&host(&s.url), &s.name, c, ground);
                self.p.text(&s.name, name, 13.0, false, Side::Center, ink);
                self.hit(r, Act::Site(i));
            } else {
                self.p.round(c, 28.0, ground, if wall { 0.6 } else { 0.5 });
                self.icon(PLUS, c.middle(24.0), t.muted);
                self.p.text("Add", name, 13.0, false, Side::Center, if wall { WHITE } else { t.muted });
                self.hit(r, Act::AddSite);
            }
        }
    }
    fn note(&mut self) {
        let Some(n) = &self.a.note else { return };
        let (w, h, t) = (self.a.w, self.a.h, self.t);
        let nw = (w - 24.0).min(520.0);
        let r = R::new((w - nw) / 2.0, h - self.a.low() - 66.0, nw, 52.0);
        let (ground, ink) = if t.light { ((0x2f, 0x31, 0x35), WHITE) } else { (t.panel2, t.text) };
        self.p.round(r, 14.0, ground, 1.0);
        self.hit(r, Act::Nothing);
        let more = if n.more.is_some() { 76.0 } else { 0.0 };
        self.left(&n.text, R::new(r.x + 16.0, r.y, nw - 28.0 - more, r.h), 14.0, ink);
        if let Some((name, act)) = &n.more {
            let b = R::new(r.x + nw - 82.0, r.y + 4.0, 76.0, 44.0);
            self.p.text(name, b, 14.0, true, Side::Center, if t.light { ACCENTS[self.a.set.accent % ACCENTS.len()].1 } else { t.acc });
            self.hit(r, act.clone());
        }
    }

    /// At the lower edge, above the keyboard: "Save the password?", or the ones that fit to the page.
    fn keys(&mut self) -> bool {
        let (a, t) = (self.a, self.t);
        let ground = if t.light { t.panel } else { t.panel2 };
        let w = (a.w - 16.0).min(520.0);
        if let Some(k) = a.key_ask() {
            let r = R::new((a.w - w) / 2.0, a.h - a.low() - 128.0, w, 120.0);
            self.p.round(r, 18.0, ground, 1.0);
            self.p.frame(r.inset(0.5), 18.0, 1.0, t.line);
            self.hit(r, Act::Nothing);
            self.icon(KEY, R::new(r.x + 18.0, r.y + 21.0, 24.0, 24.0), t.acc);
            let ask = if k.change { "Change the saved password?" } else { "Save the password?" };
            let who = if k.user.is_empty() { site_name(&k.page) } else { format!("{}  ·  {}", k.user, site_name(&k.page)) };
            self.two(ask, &who, R::new(r.x + 56.0, r.y + 8.0, w - 56.0 - 52.0, 50.0), t.text);
            let x = R::new(r.x + w - 50.0, r.y + 6.0, 44.0, 44.0);
            self.icon(CROSS, x.middle(20.0), t.muted);
            self.hit(x, Act::KeyNo);
            let bw = (w - 48.0) / 2.0;
            let (n, y) = (R::new(r.x + 16.0, r.y + 66.0, bw, 42.0), R::new(r.x + 32.0 + bw, r.y + 66.0, bw, 42.0));
            self.p.frame(n.inset(0.5), 21.0, 1.0, t.line);
            self.p.text("Never here", n, 15.0, false, Side::Center, t.text);
            self.hit(n, Act::KeyNever);
            self.p.round(y, 21.0, t.acc, 1.0);
            self.p.text(if k.change { "Change" } else { "Save" }, y, 15.0, true, Side::Center, t.ink);
            self.hit(y, Act::KeySave);
        } else if let Some((_, page, rows)) = a.key_offer() {
            let r = R::new((a.w - w) / 2.0, a.h - a.low() - 62.0, w, 54.0);
            self.p.round(r, 27.0, ground, 1.0);
            self.p.frame(r.inset(0.5), 27.0, 1.0, t.line);
            self.icon(KEY, R::new(r.x + 18.0, r.y + 15.0, 24.0, 24.0), t.acc);
            let (site, user) = &rows[0];
            let (a1, b1) = if rows.len() > 1 { (format!("{} passwords", rows.len()), site_name(page)) } else { (if user.is_empty() { "Fill in the password".into() } else { user.clone() }, site_name(site)) };
            self.two(&a1, &b1, R::new(r.x + 56.0, r.y, w - 56.0 - 92.0, r.h), t.text);
            let b = R::new(r.x + w - 90.0, r.y + 6.0, 80.0, 42.0);
            self.p.round(b, 21.0, t.acc, 1.0);
            self.p.text(if rows.len() > 1 { "Choose" } else { "Fill in" }, b, 14.0, true, Side::Center, t.ink);
            self.hit(r, if rows.len() > 1 { Act::KeyOffer } else { Act::KeyFill(0) });
        } else {
            return false;
        }
        true
    }
    /// "Translate this page?"
    fn offer(&mut self) {
        let (a, t) = (self.a, self.t);
        let Some((from, to)) = a.tr_offer() else { return };
        let w = (a.w - 16.0).min(520.0);
        let r = R::new((a.w - w) / 2.0, a.h - a.low() - 62.0, w, 54.0);
        self.p.round(r, 27.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        self.p.frame(r.inset(0.5), 27.0, 1.0, t.line);
        self.hit(r, Act::Nothing);
        self.icon(TONGUE, R::new(r.x + 18.0, r.y + 15.0, 24.0, 24.0), t.acc);
        let say = if from.is_empty() { format!("Into {to}") } else { format!("{from} to {to}") };
        self.two("Translate this page?", &say, R::new(r.x + 54.0, r.y, w - 54.0 - 136.0, r.h), t.text);
        let b = R::new(r.x + w - 134.0, r.y + 6.0, 88.0, 42.0);
        self.p.round(b, 21.0, t.acc, 1.0);
        self.p.text("Translate", b, 14.0, true, Side::Center, t.ink);
        self.hit(b, Act::Translate);
        let x = R::new(r.x + w - 46.0, r.y + 5.0, 44.0, 44.0);
        self.icon(CROSS, x.middle(20.0), t.muted);
        self.hit(x, Act::TranslateNo);
    }
    /// It comes down from the top: there is a new version.
    fn news(&mut self) {
        let (a, t) = (self.a, self.t);
        let Some(i) = &a.news.info else { return };
        let loads = matches!(a.news.step, Step::Loads | Step::Checks);
        let here = a.news.step == Step::Here;
        let h = if loads { 84.0 } else { 134.0 };
        let r = self.banner(h, a.news.drop);
        let w = r.w;
        self.hit(r, Act::NewsRead);
        self.icon(LOAD, R::new(r.x + 18.0, r.y + 22.0, 24.0, 24.0), t.acc);
        let text = R::new(r.x + 58.0, r.y + 9.0, w - 58.0 - 18.0, 50.0);
        if loads {
            // no question any more, only how far it is
            let (got, all) = a.news_far();
            let say = if a.news.step == Step::Checks { "Checking the file".into() } else if all > 0 { format!("{} of {}", size(got), size(all)) } else { size(got) };
            self.two(&format!("Downloading Interust {}", i.version), &say, R::new(text.x, text.y, text.w - 34.0, text.h), t.text);
            let b = R::new(r.x + 18.0, r.y + 68.0, w - 36.0, 4.0);
            self.p.round(b, 2.0, t.line, 1.0);
            let part = if all > 0 { (got as f32 / all as f32).clamp(0.0, 1.0) } else { 0.0 };
            if part > 0.0 {
                self.p.round(R::new(b.x, b.y, (b.w * part).max(4.0), 4.0), 2.0, t.acc, 1.0);
            }
            let x = R::new(r.x + w - 50.0, r.y + 6.0, 44.0, 44.0);
            self.icon(CROSS, x.middle(20.0), t.muted);
            self.hit(x, Act::NewsStop);
            self.p.free();
            self.p.free();
            return;
        }
        let l = news::lines(&i.notes);
        let mut say = l.first().map_or("Tap to read what is new", |x| x.trim_start_matches("New: ")).to_string();
        if let Some(c) = say.get(..1).map(str::to_uppercase) {
            say.replace_range(..1, &c);
        }
        if here {
            say = format!("Tap Install, then tap Interust {}.apk", i.version);
        }
        self.two(&format!("Interust {} is {}", i.version, if here { "downloaded" } else { "out" }), &say, text, t.text);
        self.choice(r, ("Later", Act::NewsLater), (if here { "Install" } else { "Update" }, Act::NewsGo));
    }
    /// The ground of what comes down from the top. `p.free()` twice when it is full, or `choice`.
    fn banner(&mut self, h: f32, drop: f32) -> R {
        let (a, t) = (self.a, self.t);
        let w = (a.w - 16.0).min(480.0);
        // below the bar, or from the very top if there is none
        let (bar, home) = (a.edges().0, a.tab().home);
        let r = R::new((a.w - w) / 2.0, bar + 8.0, w, h);
        self.p.clip(R::new(0.0, if home { 0.0 } else { bar }, a.w, a.h));
        self.p.shift(0.0, (ease(drop) - 1.0) * (h + 8.0 + if home { bar } else { 0.0 }));
        self.p.round(r, 18.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        self.p.frame(r.inset(0.5), 18.0, 1.0, t.line);
        r
    }
    /// The two answers at the end of a banner.
    fn choice(&mut self, r: R, no: (&str, Act), yes: (&str, Act)) {
        let t = self.t;
        let bw = (r.w - 48.0) / 2.0;
        let (n, y) = (R::new(r.x + 16.0, r.y + 78.0, bw, 42.0), R::new(r.x + 32.0 + bw, r.y + 78.0, bw, 42.0));
        self.p.frame(n.inset(0.5), 21.0, 1.0, t.line);
        self.p.text(no.0, n, 15.0, false, Side::Center, t.text);
        self.hit(n, no.1);
        self.p.round(y, 21.0, t.acc, 1.0);
        self.p.text(yes.0, y, 15.0, true, Side::Center, t.ink);
        self.hit(y, yes.1);
        self.p.free();
        self.p.free();
    }
    /// May Interust open the links of other apps?
    fn usual(&mut self) {
        let (a, t) = (self.a, self.t);
        let r = self.banner(134.0, a.usual.drop);
        self.hit(r, Act::Nothing);
        self.icon(GLOBE, R::new(r.x + 18.0, r.y + 22.0, 24.0, 24.0), t.acc);
        let say = if a.usual.who.is_empty() { "Your phone uses another browser now".into() } else { format!("Your phone uses {} now", a.usual.who) };
        self.two("Open links in Interust?", &say, R::new(r.x + 58.0, r.y + 9.0, r.w - 76.0, 50.0), t.text);
        self.choice(r, ("Not now", Act::UsualNo), ("Yes", Act::UsualYes));
    }
    /// All that is new, to read.
    fn read_news(&mut self, e: f32) {
        let (a, t) = (self.a, self.t);
        let out = a.news.info.as_ref();
        let own = news::own();
        let l = news::lines(out.map_or(own.as_str(), |i| &i.notes));
        let head = 58.0;
        let most = ((a.h - head - 80.0) / 46.0).max(1.0) as usize;
        let l = &l[..l.len().min(most)];
        let r = self.ground(head + l.len() as f32 * 46.0 + 70.0, e);
        let title = out.map_or(format!("New in Interust {}", a.version), |i| format!("Interust {} is out", i.version));
        self.p.text(&title, R::new(r.x + 22.0, r.y + 12.0, r.w - 44.0, 34.0), 17.0, true, Side::Left, t.text);
        for (i, x) in l.iter().enumerate() {
            let y = r.y + head + i as f32 * 46.0;
            self.p.round(R::new(r.x + 23.0, y + 7.0, 5.0, 5.0), 2.5, t.acc, 1.0);
            self.p.para(x, R::new(r.x + 40.0, y, r.w - 62.0, 42.0), 14.0, t.text);
        }
        let y = r.y + r.h - 58.0;
        let bw = (r.w - 48.0) / 2.0;
        let (n, b) = (R::new(r.x + 16.0, y, bw, 42.0), R::new(r.x + 32.0 + bw, y, bw, 42.0));
        let here = a.news.step == Step::Here;
        let go = out.is_some() && (here || a.news.step == Step::Out);
        self.p.frame(n.inset(0.5), 21.0, 1.0, t.line);
        self.p.text(if go { "Later" } else { "Close" }, n, 15.0, false, Side::Center, t.text);
        self.hit(n, if go { Act::NewsLater } else { Act::Close });
        if go {
            self.p.round(b, 21.0, t.acc, 1.0);
            self.p.text(if here { "Install" } else { "Update" }, b, 15.0, true, Side::Center, t.ink);
            self.hit(b, Act::NewsGo);
        }
        self.p.free();
    }

    // ---------------------------------------------------------------- screens

    fn head(&mut self, title: &str) {
        let bar = R::new(0.0, 0.0, self.a.w, BAR);
        self.p.fill(bar, self.t.panel);
        self.hit(bar, Act::Nothing);
        self.button(R::new(2.0, 4.0, 48.0, 48.0), BACK, Act::Close);
        self.p.text(title, R::new(60.0, 0.0, self.a.w - 200.0, BAR), 18.0, true, Side::Left, self.t.text);
    }
    fn typing(&mut self) {
        let (a, t) = (self.a, self.t);
        let (w, h) = (a.w, a.h);
        // where one types, and where the list begins
        let (y0, top) = if a.types_low() { (h - BAR, 0.0) } else { (0.0, BAR) };
        let all = a.rows.len() as f32 * ROW + 16.0;
        a.most.set((all - (h - BAR)).max(0.0));
        // (few of them lie right above the bar, near the thumb)
        let gap = if a.types_low() { (h - BAR - all).max(0.0) } else { 0.0 };
        self.p.clip(R::new(0.0, top, w, h - BAR));
        for (i, r) in a.rows.iter().enumerate() {
            let s = |k: &str| r[k].as_str().unwrap_or("");
            let b = R::new(0.0, top + gap + 8.0 + i as f32 * ROW - a.scroll, w, ROW);
            if b.y > top + h - BAR || b.y + ROW < top {
                continue;
            }
            let go = host(s("go"));
            let c = R::new(12.0, b.y + 13.0, 34.0, 34.0);
            if s("kind") != "find" && a.logos.contains(&go) {
                self.logo(&go, "", c, t.panel2);
            } else {
                let icon = match s("kind") {
                    "find" => FIND,
                    "seen" => CLOCK,
                    "mark" => BOOK,
                    _ => GLOBE,
                };
                self.icon(icon, c.middle(22.0), t.muted);
            }
            self.two(s("text"), s("more"), R::new(58.0, b.y, w - 76.0, ROW), t.text);
            self.hit(b, Act::Row(i));
        }
        self.p.free();
        let bar = R::new(0.0, y0, w, BAR);
        self.p.fill(bar, t.panel);
        self.hit(bar, Act::Nothing);
        self.button(R::new(2.0, y0 + 4.0, 48.0, 48.0), BACK, Act::Close);
        self.p.round(R::new(52.0, y0 + 8.0, w - 100.0, 40.0), 20.0, if t.light { t.panel2 } else { t.bg }, 1.0);
        if !a.typed.is_empty() {
            self.button(R::new(w - 48.0, y0 + 4.0, 48.0, 48.0), CROSS, Act::Empty);
        }
    }
    fn tabs(&mut self) {
        let (a, t) = (self.a, self.t);
        let (w, h) = (a.w, a.h);
        self.p.clip(R::new(0.0, BAR, w, h - BAR));
        let (l, last) = spots(a);
        let aim = a.aim();
        // what belongs together has a line of its colour at its side
        let mut at = None;
        for (s, r) in l.iter().chain([&(Spot::Group(usize::MAX), R::new(0.0, last + 12.0, 0.0, 0.0))]) {
            if let Spot::Group(g) = *s {
                if let Some((c, y)) = at.take() {
                    self.p.round(R::new(4.0, y, 3.0, r.y - 12.0 - y), 1.5, c, 1.0);
                }
                at = a.groups.get(g).map(|g| (g.paint(t.light), r.y));
            }
        }
        // (below the cards: one that is on its way may pass over it)
        let hint = a.tabs.len() > 1;
        let y = last + 14.0;
        if hint {
            self.p.text("Hold a tab, then drag it onto a group or another tab", R::new(12.0, y + 56.0, w - 24.0, 24.0), 13.0, false, Side::Center, t.muted);
        }
        let (bw, two) = ((w - 36.0) / 2.0, [("Close all", BIN, Act::ShutAll), ("Reopen closed", UNDO, Act::Reopen)]);
        for (i, (name, icon, act)) in two.into_iter().enumerate() {
            let r = R::new(12.0 + i as f32 * (bw + 12.0), y, bw, 46.0);
            self.p.frame(r.inset(0.5), 23.0, 1.0, t.line);
            self.icon(icon, R::new(r.x + 16.0, r.y + 13.0, 20.0, 20.0), t.muted);
            self.left(name, R::new(r.x + 44.0, r.y, r.w - 54.0, r.h), 14.0, t.text);
            self.hit(r, act);
        }
        for (s, r) in l {
            // it may still be on its way to this place
            let (is, id) = match s {
                Spot::Tab(i) => (true, a.tabs[i].id),
                Spot::Group(g) => (false, a.groups[g].id),
            };
            let from = a.motion.from(is, id, r);
            let (dx, dy) = from.unwrap_or_default();
            if r.y + dy.min(0.0) >= h || r.y + r.h + dy.max(0.0) <= BAR {
                continue;
            }
            match from {
                Some((0.0, 0.0)) => {}
                Some(_) => self.p.shift(dx, dy),
                None => self.p.faint(ease(a.motion.slip)),
            }
            let moved = from != Some((0.0, 0.0));
            let i = match s {
                Spot::Tab(i) => i,
                Spot::Group(g) => {
                    self.group(g, r);
                    if moved {
                        self.p.free();
                    }
                    if aim == Aim::Group(a.groups[g].id) {
                        self.p.frame(R::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), 17.0, 3.0, a.groups[g].paint(t.light));
                    }
                    continue;
                }
            };
            let tab = &a.tabs[i];
            let push = a.pushed(tab.id);
            if push != 0.0 {
                self.p.faint((1.0 - push.abs() / 260.0).max(0.15));
                self.p.shift(push, 0.0);
            }
            match a.drag.filter(|d| d.id == tab.id) {
                // it hangs on the finger; here is where it was
                Some(d) if d.moves => self.p.frame(r.inset(1.0), 15.0, 1.5, t.line),
                Some(_) => {
                    self.tab(i, r.inset(5.0), true);
                    self.p.frame(r.inset(1.0), 18.0, 2.5, t.acc);
                }
                None => self.tab(i, r, true),
            }
            match aim {
                Aim::With(to) if to == tab.id => self.p.frame(R::new(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0), 20.0, 3.0, t.acc),
                Aim::Beside(to, behind) if to == tab.id => self.p.round(R::new(if behind { r.x + r.w + 4.0 } else { r.x - 8.0 }, r.y + 6.0, 4.0, r.h - 12.0), 2.0, t.acc, 1.0),
                _ => {}
            }
            let x = R::new(r.x + r.w - 40.0, r.y, 40.0, 40.0);
            if push != 0.0 {
                self.p.free();
                self.p.free();
            }
            if moved {
                self.p.free();
            }
            self.hit(r, Act::Tab(tab.id));
            self.hit(x, Act::Shut(tab.id));
        }
        // (while a tab is carried there has to be room above the strip)
        let more = if a.drag.is_some() { STRIP } else { 0.0 };
        a.most.set((last + a.scroll + if hint { 112.0 } else { 78.0 } + more - h).max(0.0));
        self.p.free();
        let n = a.tabs.len();
        self.head(&if n == 1 { "1 tab".into() } else { format!("{n} tabs") });
        if !a.private {
            self.button(R::new(w - 104.0, 4.0, 48.0, 48.0), GLASSES, Act::Private);
        }
        self.button(R::new(w - 52.0, 4.0, 48.0, 48.0), PLUS, Act::New);
        // the same as holding the tab that is in front, for those who do not find that
        self.button(R::new(w - if a.private { 104.0 } else { 156.0 }, 4.0, 48.0, 48.0), GROUP, Act::TabInto(a.tab().id));
        if let Some((d, i)) = a.drag.filter(|d| d.moves).and_then(|d| Some((d, a.tabs.iter().position(|t| t.id == d.id)?))) {
            // what will happen
            let own = a.tabs[i].group;
            let name = |id: u64| a.group(id).map_or("", |g| &g.name);
            let title = |id: u64| a.tabs.iter().find(|t| t.id == id).map(title).unwrap_or_default();
            let say = match aim {
                Aim::Out => "Let go to take it out of the group".to_string(),
                Aim::Group(g) => format!("Into the group {}", name(g)),
                Aim::With(t) => format!("New group with {}", title(t)),
                Aim::Beside(t, _) => match a.tabs.iter().find(|x| x.id == t).map_or(0, |t| t.group) {
                    g if g == own => "Move it here".into(),
                    0 => "Out of the group, to this place".into(),
                    g => format!("Into the group {}", name(g)),
                },
                Aim::Nothing if own > 0 => "Drop it here to take it out of the group".into(),
                Aim::Nothing => "Drop it on a group or on another tab".into(),
            };
            let b = R::new(12.0, h - STRIP + 6.0, w - 24.0, STRIP - 18.0);
            let on = aim != Aim::Nothing;
            self.p.fill(R::new(0.0, h - STRIP, w, STRIP), t.bg);
            self.p.round(b, 16.0, if on { t.acc } else if t.light { t.panel } else { t.panel2 }, 1.0);
            self.p.frame(b.inset(0.5), 16.0, 1.0, if on { t.acc } else { t.line });
            self.p.text(&say, R::new(b.x + 14.0, b.y, b.w - 28.0, b.h), 14.0, on, Side::Center, if on { t.ink } else { t.text });
            // small, and a bit above the finger, so that one sees where it goes
            let c = R::new((d.x - 56.0).clamp(4.0, w - 116.0), (d.y - 128.0).clamp(4.0, (h - STRIP - 134.0).max(4.0)), 112.0, 132.0);
            self.p.round(R::new(c.x - 2.0, c.y - 2.0, c.w + 4.0, c.h + 4.0), 18.0, t.acc, 1.0);
            self.tab(i, c, false);
        }
    }
    /// A tab as a small picture of its page. `whole`: with the cross and the mark of the one in front.
    fn tab(&mut self, i: usize, r: R, whole: bool) {
        let (a, t) = (self.a, self.t);
        let tab = &a.tabs[i];
        self.p.round(r, 16.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        let hs = host(&tab.url);
        let c = R::new(r.x + 9.0, r.y + 8.0, 24.0, 24.0);
        if tab.home {
            self.icon(HOUSE, c.middle(18.0), t.muted);
        } else {
            self.logo(&hs, &hs, c, t.bg);
        }
        self.left(&title(tab), R::new(r.x + 40.0, r.y, r.w - 40.0 - if whole { 40.0 } else { 8.0 }, 40.0), 13.0, t.text);
        let b = R::new(r.x + 5.0, r.y + 38.0, r.w - 10.0, r.h - 43.0);
        self.p.round(b, 12.0, t.bg, 1.0);
        if tab.home {
            self.p.pair(("Inte", t.text), ("rust", t.acc), b, 20.0);
        } else {
            self.p.text(&letter(&hs), b, 40.0, true, Side::Center, color(&hs, &t));
            self.p.image(&format!("tab:{}", tab.id), b, 12.0, 1.0);
        }
        if whole {
            if i == a.active {
                self.p.frame(r.inset(1.0), 15.0, 2.0, t.acc);
            }
            self.icon(CROSS, R::new(r.x + r.w - 40.0, r.y, 40.0, 40.0).middle(20.0), t.muted);
        }
    }
    /// The line above the tabs of a group.
    fn group(&mut self, g: usize, r: R) {
        let (a, t) = (self.a, self.t);
        let g = &a.groups[g];
        let c = g.paint(t.light);
        self.p.round(r, 14.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        if g.folded && a.tab().group == g.id {
            self.p.frame(r.inset(1.0), 13.0, 2.0, t.acc);
        }
        self.p.round(R::new(r.x + 16.0, r.y + 16.0, 14.0, 14.0), 7.0, c, 1.0);
        let n = a.tabs.iter().filter(|t| t.group == g.id).count();
        self.left(&g.name, R::new(r.x + 42.0, r.y, r.w - 42.0 - 168.0, r.h), 15.0, t.text);
        self.p.text(&if n == 1 { "1 tab".into() } else { format!("{n} tabs") }, R::new(r.x + r.w - 164.0, r.y, 66.0, r.h), 13.0, false, Side::Center, t.muted);
        self.icon(if g.folded { DOWN } else { UP }, R::new(r.x + r.w - 88.0, r.y + 13.0, 20.0, 20.0), t.muted);
        self.hit(r, Act::GroupFold(g.id));
        let d = R::new(r.x + r.w - 48.0, r.y - 1.0, 48.0, 48.0);
        self.icon(DOTS, d.middle(22.0), t.muted);
        self.hit(d, Act::GroupMenu(g.id));
    }
    fn list(&mut self) {
        let (a, t) = (self.a, self.t);
        let (w, h) = (a.w, a.h);
        let top = if a.over == Over::Settings { BAR } else { BAR + 58.0 };
        let end = a.lines.last().map_or(0.0, |l| l.0 + l.1);
        a.most.set((end + 24.0 - (h - top)).max(0.0));
        self.p.clip(R::new(0.0, top, w, h - top));
        let first = a.lines.partition_point(|l| l.0 + l.1 < a.scroll);
        for (y, lh, line) in a.lines[first..].iter().take_while(|l| l.0 < a.scroll + h - top) {
            let r = R::new(0.0, top + y - a.scroll, w, *lh);
            self.line(line, r);
        }
        self.p.free();
        if top > BAR {
            self.p.fill(R::new(0.0, BAR, w, 58.0), t.bg);
            self.p.round(R::new(16.0, BAR + 8.0, w - 32.0, 42.0), 21.0, if t.light { t.panel } else { t.panel2 }, 1.0);
            self.hit(R::new(0.0, BAR, w, 58.0), Act::Nothing);
        }
        self.head(match a.over {
            Over::Marks => "Bookmarks",
            Over::History => "History",
            Over::Downs => "Downloads",
            Over::Keys => "Passwords",
            _ => "Settings",
        });
        if a.over == Over::Downs {
            self.button(R::new(w - 52.0, 4.0, 48.0, 48.0), PLUS, Act::LinkSave);
        }
        if a.over == Over::History && !a.history.is_empty() {
            self.button(R::new(w - 52.0, 4.0, 48.0, 48.0), BIN, Act::Set(Set::ClearHistory));
        }
    }
    fn line(&mut self, line: &Line, r: R) {
        let (a, t) = (self.a, self.t);
        let at = R::new(66.0, r.y, r.w - 66.0 - 52.0, r.h);
        let end = R::new(r.w - 52.0, r.y + (r.h - 48.0) / 2.0, 48.0, 48.0);
        let c = R::new(16.0, r.y + (r.h - 36.0) / 2.0, 36.0, 36.0);
        let ground = if t.light { t.panel } else { t.panel2 };
        match line {
            Line::Head(s) => self.p.text(s, R::new(18.0, r.y + 10.0, r.w - 36.0, 28.0), 13.0, true, Side::Left, t.acc),
            Line::Empty(s) => self.p.para(s, R::new(28.0, r.y + 40.0, r.w - 56.0, 60.0), 15.0, t.muted),
            Line::Mark(i) => {
                let Some(m) = a.marks.get(*i) else { return };
                let h = host(&m.url);
                self.logo(&h, &m.title, c, ground);
                self.two(&m.title, guess::bare(&m.url), at, t.text);
                self.hit(r, Act::Open(m.url.clone()));
                self.icon(DOTS, end.middle(22.0), t.muted);
                self.hit(end, Act::MarkMenu(m.url.clone()));
            }
            Line::Visit(i) => {
                let Some(v) = a.history.get(*i) else { return };
                let h = host(&v.url);
                self.logo(&h, &h, c, ground);
                let name = if v.title.is_empty() { guess::bare(&v.url) } else { &v.title };
                self.two(name, &format!("{}  ·  {}", a.clock_of(v.time), guess::bare(&v.url)), at, t.text);
                self.hit(r, Act::Open(v.url.clone()));
                self.icon(CROSS, end.middle(20.0), t.muted);
                self.hit(end, Act::DropVisit(*i));
            }
            Line::Down(id) => {
                if let Some(d) = a.downs.iter().find(|d| d.id == *id) {
                    self.down(d, r);
                }
            }
            Line::Key(i) => {
                let Some((site, user)) = a.key(*i) else { return };
                self.logo(&host(site), name_of(site), c, ground);
                self.two(&site_name(site), if user.is_empty() { "(no user name)" } else { user }, at, t.text);
                self.hit(r, Act::KeyMenu(site.clone(), user.clone()));
                self.icon(DOTS, end.middle(22.0), t.muted);
            }
            Line::Never(s) => {
                self.left(&site_name(s), R::new(20.0, r.y, r.w - 80.0, r.h), 15.0, t.text);
                self.icon(CROSS, end.middle(20.0), t.muted);
                self.hit(end, Act::KeyAsk(s.clone()));
            }
            Line::Layout => self.layouts(r),
            Line::Set(s) => self.setting(*s, r),
        }
    }
    fn down(&mut self, d: &Down, r: R) {
        let t = self.t;
        let c = R::new(16.0, r.y + 18.0, 38.0, 38.0);
        self.p.round(c, 10.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        let kind: String = d.name.rsplit_once('.').map_or("FILE", |x| x.1).chars().take(4).collect();
        self.p.text(&kind.to_uppercase(), c, 11.0, true, Side::Center, color(&kind, &t));
        let of = if d.size > 0 { format!("{} of {}", size(d.got), size(d.size)) } else { size(d.got) };
        let (say, icon, act) = match d.how {
            How::Runs => (if d.speed > 0 { format!("{of}  ·  {}/s", size(d.speed)) } else { format!("{of}  ·  Starting") }, PAUSE, Act::DownStop(d.id)),
            How::Waits => (format!("{of}  ·  Paused"), PLAY, Act::DownGo(d.id)),
            How::Later => (format!("{}  ·  At {}", if d.got > 0 { of } else if d.size > 0 { size(d.size) } else { "Later".into() }, crate::night::clock(self.a.set.night.0)), PLAY, Act::DownGo(d.id)),
            How::Failed => (if d.why.is_empty() { "Stopped".into() } else { d.why.clone() }, RELOAD, Act::DownGo(d.id)),
            How::Done => (format!("{}  ·  {}", size(d.got), host(&d.page)), DOTS, Act::DownMenu(d.id)),
        };
        let bar = d.how != How::Done;
        let x = R::new(68.0, r.y, r.w - 68.0 - if bar { 104.0 } else { 56.0 }, r.h);
        self.left(&d.name, R::new(x.x, r.y + if bar { 9.0 } else { 15.0 }, x.w, 22.0), 15.0, t.text);
        self.left(&say, R::new(x.x, r.y + if bar { 31.0 } else { 37.0 }, x.w, 20.0), 13.0, if d.how == How::Failed { RED } else { t.muted });
        if bar {
            let b = R::new(x.x, r.y + 58.0, x.w, 4.0);
            self.p.round(b, 2.0, t.line, 1.0);
            let part = if d.size > 0 { (d.got as f32 / d.size as f32).clamp(0.0, 1.0) } else { 0.0 };
            if part > 0.0 {
                self.p.round(R::new(b.x, b.y, (b.w * part).max(4.0), 4.0), 2.0, if d.how == How::Runs { t.acc } else { t.muted }, 1.0);
            }
        }
        self.hit(r, if d.how == How::Done { Act::DownOpen(d.id) } else { act.clone() });
        let mut e = R::new(r.w - 54.0, r.y + 13.0, 48.0, 48.0);
        if bar {
            // it can be given up at any time
            self.icon(CROSS, e.middle(24.0), t.text);
            self.hit(e, Act::DownCancel(d.id));
            e.x -= 48.0;
        }
        // (what a page hands over itself cannot be paused)
        if web(&d.url) || !bar {
            self.icon(icon, e.middle(24.0), t.text);
            self.hit(e, act);
        }
    }
    /// Four small phones that show where the bars are.
    fn layouts(&mut self, r: R) {
        let (t, now) = (self.t, self.a.set.layout.min(3) as usize);
        let own = R::new(12.0, r.y, (r.w - 24.0).min(560.0), r.h - 8.0);
        self.p.round(own, 16.0, if t.light { t.panel } else { t.panel2 }, 1.0);
        let w = own.w / 4.0;
        for (i, name) in LAYOUTS.iter().enumerate() {
            let c = R::new(own.x + w * i as f32, own.y, w, own.h);
            let on = i == now;
            let ink = if on { t.acc } else { t.muted };
            let p = R::new(c.x + (w - 36.0) / 2.0, c.y + 14.0, 36.0, 66.0);
            self.p.frame(p, 7.0, 1.8, ink);
            let (x, pw, end) = (p.x + 5.0, p.w - 10.0, p.y + p.h - 5.0);
            let mut bar = |x: f32, y: f32, w: f32, h: f32| self.p.round(R::new(x, y, w, h), h.min(w) / 2.0, ink, 1.0);
            match i {
                0 => bar(x, p.y + 5.0, pw, 6.0),
                1 => {
                    bar(x, end - 5.0, 4.0, 4.0);
                    bar(x + 6.5, end - 5.0, pw - 13.0, 4.0);
                    bar(x + pw - 4.0, end - 5.0, 4.0, 4.0);
                }
                2 => {
                    bar(x, end - 13.0, pw, 6.0);
                    bar(x, end - 4.0, pw, 3.5);
                }
                _ => {
                    bar(x, p.y + 5.0, pw, 6.0);
                    bar(x, end - 4.0, pw, 3.5);
                }
            }
            self.p.text(name, R::new(c.x, c.y + 86.0, w, 22.0), 14.0, on, Side::Center, t.text);
            let o = R::new(c.x + (w - 20.0) / 2.0, c.y + 114.0, 20.0, 20.0);
            if on {
                self.p.round(o, 10.0, t.acc, 1.0);
                self.p.icon(TICK, o.middle(14.0), t.ink, 2.4);
            } else {
                self.p.frame(o, 10.0, 1.5, t.muted);
            }
            self.hit(c, Act::Choose(Set::Layout, i));
        }
    }
    fn setting(&mut self, s: Set, r: R) {
        let (a, t) = (self.a, self.t);
        let x = &a.set;
        let own;
        let (name, say, on) = match s {
            Set::Engine | Set::Theme | Set::Accent | Set::Zoom | Set::Limit | Set::Layout | Set::Tongue | Set::TongueHow | Set::Cookies | Set::Scripts | Set::Folder | Set::NightFrom | Set::NightTo | Set::Ready => {
                let (l, i) = a.choices(s);
                own = l.get(i).cloned().unwrap_or("Your own".into());
                let name = match s {
                    Set::Engine => "Search engine",
                    Set::Theme => "Light or dark",
                    Set::Accent => "Colour",
                    Set::Zoom => "Size of the text",
                    Set::Layout => "Layout",
                    Set::Cookies => "Cookies",
                    Set::Scripts => "Scripts",
                    Set::Folder => "Download folder",
                    Set::NightFrom => "Download later begins at",
                    Set::NightTo => "Download later ends at",
                    Set::Ready => "Ready-made colours",
                    Set::Tongue => "Translate into",
                    Set::TongueHow => "Pages in another language",
                    _ => "Speed limit",
                };
                (name, own.as_str(), None)
            }
            Set::OwnGround | Set::OwnText | Set::OwnMain => {
                let i = App::tint_of(s).unwrap_or(0);
                own = code(x.own[i]);
                (tint::NAMES[i], own.as_str(), None)
            }
            Set::Suggest => ("Suggestions while you type", "From your own history and bookmarks", Some(x.suggest)),
            Set::Default => {
                own = a.usual_say();
                ("Default browser", own.as_str(), None)
            }
            Set::Wall => ("Wallpaper", if x.wall > 0 { "Choose another picture" } else { "Choose a picture for the home page" }, None),
            Set::WallOff => ("Remove the wallpaper", "", None),
            Set::Soft => ("Soften the wallpaper", "Darker, so all is easy to read", Some(x.soft)),
            Set::Ads => ("Block ads", "More than 100,000 known ad servers", Some(x.ads)),
            Set::Trackers => ("Block trackers", "Servers that watch what you do on websites", Some(x.trackers)),
            Set::Popups => ("Block popups", "And pages that take you to an ad", Some(x.popups)),
            Set::Print => ("Block fingerprinting", "Makes it hard to tell your phone from others", Some(x.print)),
            Set::Clean => ("Forget cookies when closed", "Signs you out when you swipe Interust away", Some(x.forget)),
            Set::Safe => ("Warn about dangerous websites", "Google Safe Browsing, the same as in Chrome", Some(x.safe)),
            Set::Spare => ("Save battery", "Websites move at most 60 times a second", Some(x.spare)),
            Set::Parts => ("Faster downloads", "Loads large files in up to 4 parts at once", Some(x.parts)),
            Set::Keys => ("Save and fill in passwords", "Locked by your phone, never from incognito", Some(x.keys)),
            Set::KeysOpen => ("Passwords", "See, search and bring in passwords", None),
            Set::KeysImport => ("Bring in passwords", "From a .csv file of Chrome or Interust on the PC", None),
            Set::KeysClear => ("Delete all passwords", "", None),
            Set::Forget => {
                own = format!("{} websites", x.off.len() + x.allowed.len());
                ("Forget the exceptions", own.as_str(), None)
            }
            Set::ClearHistory => ("Delete the history", "", None),
            Set::ClearAll => ("Delete all browsing data", "You will be signed out everywhere", None),
            Set::Desktop => ("Desktop websites", "Always ask for the version for computers", Some(x.desktop)),
            Set::TongueKey => ("Microsoft Translator key", if x.tongue_key { "Saved. Pages are translated in place" } else { "Optional. Without it Google translates" }, None),
            Set::Updates => ("Tell me about new versions", "Looks at GitHub when you open Interust", Some(x.updates)),
            Set::NewsLook => {
                own = a.news_say();
                ("Look for a new version", own.as_str(), None)
            }
            Set::About => {
                own = format!("Version {}. Free, used at your own risk", a.version);
                ("Interust for Android", own.as_str(), None)
            }
        };
        let end = if on.is_some() { 80.0 } else { 20.0 };
        let red = matches!(s, Set::ClearAll | Set::ClearHistory | Set::WallOff | Set::KeysClear);
        self.two(name, say, R::new(20.0, r.y, r.w - 20.0 - end, r.h), if red { RED } else { t.text });
        if let Some(on) = on {
            self.toggle(r.w - 20.0, r.y + r.h / 2.0, on, &Act::Set(s));
        }
        if let Some(i) = App::tint_of(s) {
            let c = R::new(r.w - 50.0, r.y + (r.h - 30.0) / 2.0, 30.0, 30.0);
            self.p.round(c, 15.0, x.own[i], 1.0);
            self.p.frame(c.inset(0.5), 15.0, 1.0, t.line);
        }
        self.hit(r, Act::Set(s));
    }

    // ---------------------------------------------------------------- sheets

    fn sheet(&mut self) {
        let a = self.a;
        let e = ease(a.motion.rise);
        self.hit(R::new(0.0, 0.0, a.w, a.h), Act::Close);
        let l = |s: &str, i: &'static str, act: Act| (s.to_string(), i, act);
        match &a.sheet {
            Sheet::None => {}
            Sheet::Menu => self.menu(e),
            Sheet::Ask(u) => self.choose("Open another app?", u, vec![l("Open", SHARE, Act::Yes), l("Stay here", CROSS, Act::Close)], e),
            Sheet::Link(u, i) => {
                let mut v = Vec::new();
                if !u.is_empty() {
                    v.push(l("Open in a new tab", PLUS, Act::LinkTab));
                    if !a.private {
                        v.push(l("Open in incognito", GLASSES, Act::LinkPrivate));
                    }
                }
                v.extend([l("Copy the address", COPY, Act::Copy), l("Share", SHARE, Act::Share)]);
                if !i.is_empty() {
                    v.extend([l("Open the picture", PICTURE, Act::OpenImage), l("Save the picture", LOAD, Act::SaveImage)]);
                }
                self.choose(guess::bare(if u.is_empty() { i } else { u }), "", v, e);
            }
            Sheet::Site(i) => {
                let Some(s) = a.sites.get(*i) else { return };
                let mut v = vec![l("Open in a new tab", PLUS, Act::OpenTab(s.url.clone())), l("Change", PEN, Act::EditSite(*i))];
                if *i > 0 {
                    v.push(l("Move to the left", LEFT, Act::MoveSite(*i, -1)));
                }
                if i + 1 < a.sites.len() {
                    v.push(l("Move to the right", RIGHT, Act::MoveSite(*i, 1)));
                }
                v.push(l("Remove", BIN, Act::DropSite(*i)));
                self.choose(&s.name, guess::bare(&s.url), v, e);
            }
            Sheet::Mark(u) => {
                let Some(m) = a.marks.iter().find(|m| m.url == *u) else { return };
                let u = || u.clone();
                let mut v = vec![l("Open in a new tab", PLUS, Act::OpenTab(u()))];
                if !a.private {
                    v.push(l("Open in incognito", GLASSES, Act::LinkPrivate));
                }
                v.extend([l("Copy the address", COPY, Act::Copy), l("Share", SHARE, Act::Share)]);
                if !a.private {
                    v.extend([l("Change", PEN, Act::EditMark(u())), l("Remove", BIN, Act::DropMark(u()))]);
                }
                self.choose(&m.title, guess::bare(&m.url), v, e);
            }
            Sheet::Down(id) => {
                let Some(d) = a.downs.iter().find(|d| d.id == *id) else { return };
                let done = d.how == How::Done;
                let mut v = Vec::new();
                if done {
                    v.push(l("Open", PICTURE, Act::DownOpen(*id)));
                }
                let server = web(&d.url);
                if server {
                    v.extend([l("Copy the address", COPY, Act::Copy), l("Download again", RELOAD, Act::OpenTab(d.url.clone()))]);
                    if !done && !a.private && d.how != How::Later {
                        v.push((format!("Download later, from {}", crate::night::clock(a.set.night.0)), MOON, Act::DownLater(*id)));
                    }
                }
                v.extend([if done { l("Remove from this list", CROSS, Act::DownDrop(*id, false)) } else { l("Cancel the download", CROSS, Act::DownCancel(*id)) }]);
                if done {
                    v.push(l("Delete the file", BIN, Act::DownDrop(*id, true)));
                }
                self.choose(&d.name, &size(d.got), v, e);
            }
            Sheet::Save(d) => {
                let say = format!("{}from {}", if d.size > 0 { format!("{}  ·  ", size(d.size)) } else { String::new() }, host(if web(&d.page) { &d.page } else { &d.url }));
                let mut v = vec![l("Download", LOAD, Act::Save), l("Cancel", CROSS, Act::Close)];
                if !a.private && d.tab == 0 {
                    v.insert(1, (format!("Download later, from {}", crate::night::clock(a.set.night.0)), MOON, Act::SaveLater));
                }
                if a.set.limit > 0 {
                    v[0].0 = format!("Download, at most {}", speed(a.set.limit));
                }
                self.choose(&d.name, &say, v, e);
            }
            Sheet::Popup(u, h) => {
                let s = crate::popups::site(h).to_string();
                self.choose("This window was not opened", guess::bare(u), vec![l("Open it", PLUS, Act::PopupOpen), (format!("Always allow on {s}"), TICK, Act::PopupAlways), l("Keep it blocked", SHIELD, Act::Close)], e);
            }
            Sheet::Sure(s) => {
                let (q, say) = if *s == Set::KeysClear { ("Delete all saved passwords?", "They cannot be brought back.") } else if *s == Set::ClearAll { ("Delete all browsing data?", "Bookmarks, passwords, downloads and settings stay.") } else { ("Delete the whole history?", "Bookmarks and open tabs stay.") };
                self.choose(q, say, vec![l("Delete", BIN, Act::Yes), l("Cancel", CROSS, Act::Close)], e);
            }
            Sheet::Keys => {
                let Some((_, page, rows)) = a.key_offer() else { return };
                let v = rows.iter().enumerate().map(|(i, (site, user))| {
                    let who = if user.is_empty() { "(no user name)" } else { user };
                    (if site == page { who.to_string() } else { format!("{who}  ({})", site_name(site)) }, PERSON, Act::KeyFill(i))
                }).collect();
                self.choose("Sign in as", &site_name(page), v, e);
            }
            Sheet::Key(site, user) => {
                let own = || (site.clone(), user.clone());
                let shown = a.keys.shown.as_ref().filter(|s| s.0 == *site && s.1 == *user).map(|s| s.2.text());
                let mut v = Vec::new();
                if shown.is_none() {
                    v.push(l("Show the password", EYE, Act::KeyShow(own().0, own().1)));
                }
                v.push(l("Copy the password", COPY, Act::KeyCopy(own().0, own().1)));
                if !user.is_empty() {
                    v.push(l("Copy the user name", PERSON, Act::KeyUser(own().0, own().1)));
                }
                v.extend([l("Open the website", GLOBE, Act::OpenTab(format!("{site}/"))), l("Delete", BIN, Act::KeyDrop(own().0, own().1))]);
                let who = if user.is_empty() { site_name(site) } else { format!("{user}  ·  {}", site_name(site)) };
                match shown {
                    Some(p) => self.choose(p, &who, v, e),
                    None => self.choose(&site_name(site), if user.is_empty() { "(no user name)" } else { user }, v, e),
                }
            }
            Sheet::Import => {
                let Some((_, c)) = &a.keys.import else { return };
                let mut say = vec![format!("{} new", c.new)];
                for (n, what) in [(c.other, "with another password"), (c.same, "already here"), (c.left, "not for websites")] {
                    if n > 0 {
                        say.push(format!("{n} {what}"));
                    }
                }
                let mut v = Vec::new();
                if c.new > 0 {
                    v.push((if c.new == 1 { "Add the new one".into() } else { format!("Add the {} new ones", c.new) }, PLUS, Act::KeyImport(false)));
                }
                if c.other > 0 {
                    let both = if c.new > 0 { "Add, and change" } else { "Change" };
                    v.push((if c.other == 1 { format!("{both} the other one") } else { format!("{both} the {} others", c.other) }, PEN, Act::KeyImport(true)));
                }
                v.push(l("Cancel", CROSS, Act::Close));
                self.choose("Bring in these passwords?", &say.join("  ·  "), v, e);
            }
            Sheet::Imported(n) => self.choose(&if *n == 1 { "1 password is here now".into() } else { format!("{n} passwords are here now") }, "Delete the file: anybody who has it can read them", vec![l("Delete the file", BIN, Act::KeyTrash), l("Not now", CROSS, Act::Close)], e),
            Sheet::News => self.read_news(e),
            Sheet::Memory => self.memory(e),
            Sheet::Tint3(i) => self.tint(*i, e),
            Sheet::Tab(id) => {
                let Some(tab) = a.tabs.iter().find(|t| t.id == *id) else { return };
                let mut v = vec![l(if tab.group == 0 { "Put into a group" } else { "Put into another group" }, GROUP, Act::TabInto(*id))];
                if tab.group > 0 {
                    v.push(l("Take out of the group", UNDO, Act::GroupPut(*id, 0)));
                }
                if web(&tab.url) {
                    v.extend([l("Copy the address", COPY, Act::Copy), l("Share", SHARE, Act::Share)]);
                }
                v.push(l("Close the tab", CROSS, Act::Shut(*id)));
                self.choose(&title(tab), if tab.home { "" } else { guess::bare(&tab.url) }, v, e);
            }
            Sheet::Into(id) => {
                let own = a.tabs.iter().find(|t| t.id == *id).map_or(0, |t| t.group);
                let mut v: Vec<_> = a.groups.iter().filter(|g| g.id != own).map(|g| (g.name.clone(), "", Act::GroupPut(*id, g.id))).collect();
                v.push(l("New group", PLUS, Act::GroupNew(*id)));
                self.choose("Into which group?", "", v, e);
            }
            Sheet::Group(id) => {
                let Some(g) = a.group(*id) else { return };
                let v = vec![l("New tab in this group", PLUS, Act::GroupTab(*id)), l("Change the name", PEN, Act::GroupName(*id)), l("Change the colour", DROP, Act::GroupTint(*id)), l("Take the group apart", UNDO, Act::GroupApart(*id)), l("Close all its tabs", CROSS, Act::GroupClose(*id))];
                self.choose(&g.name, "", v, e);
            }
            Sheet::Tint(id) => {
                let Some(g) = a.group(*id) else { return };
                let v = COLORS.iter().enumerate().map(|(i, c)| (c.0.to_string(), if i == g.color { TICK } else { "" }, Act::GroupPaint(*id, i))).collect();
                self.choose("Colour of the group", "", v, e);
            }
            Sheet::Pick(s) => {
                let (names, now) = a.choices(*s);
                let v = names.into_iter().enumerate().map(|(i, n)| (n, if i == now { TICK } else { "" }, Act::Choose(*s, i))).collect();
                let title = match s {
                    Set::Engine => "Search engine",
                    Set::Theme => "Light or dark",
                    Set::Accent => "Colour",
                    Set::Zoom => "Size of the text on websites",
                    Set::Tongue => "Translate into",
                    Set::TongueHow => "Pages in another language",
                    Set::Cookies => "Cookies",
                    Set::Scripts => "Scripts on websites",
                    Set::Folder => "Where downloads go",
                    Set::NightFrom => "Download later begins at",
                    Set::NightTo => "Download later ends at",
                    Set::Ready => "Ready-made colours",
                    _ => "Speed limit for all downloads",
                };
                let more = match s {
                    Set::Cookies => "Without any you cannot sign in anywhere",
                    Set::Scripts => "Without any most websites do not work",
                    Set::NightFrom | Set::NightTo => "Works best while the phone is charging",
                    _ => "",
                };
                self.choose(title, more, v, e);
            }
        }
    }
    /// One of the own colours: three slides, and how it looks.
    fn tint(&mut self, which: usize, e: f32) {
        let (a, t) = (self.a, self.t);
        let r = self.ground(62.0 + 3.0 * 62.0 + 66.0, e);
        self.p.text(tint::NAMES[which], R::new(r.x + 22.0, r.y + 12.0, r.w - 140.0, 34.0), 17.0, true, Side::Left, t.text);
        // the code of it; it can be typed, too
        let c = R::new(r.x + r.w - 126.0, r.y + 10.0, 110.0, 38.0);
        self.p.frame(c.inset(0.5), 19.0, 1.0, t.line);
        self.p.round(R::new(c.x + 9.0, c.y + 10.0, 18.0, 18.0), 9.0, a.set.own[which], 1.0);
        self.p.text(&code(a.set.own[which]), R::new(c.x + 28.0, c.y, c.w - 32.0, c.h), 13.0, false, Side::Center, t.text);
        self.hit(c, Act::TintCode(which));
        for (i, name) in ["Colour", "Strength", "Brightness"].into_iter().enumerate() {
            let y = r.y + 60.0 + i as f32 * 62.0;
            self.p.text(name, R::new(r.x + 22.0, y, r.w - 44.0, 20.0), 13.0, false, Side::Left, t.muted);
            let s = R::new(r.x + 24.0, y + 26.0, r.w - 48.0, 16.0);
            const N: usize = 40;
            let mut last = a.tint;
            last[i] = if i == 0 { 359.9 } else { 1.0 };
            if i == 0 {
                (last[1], last[2]) = (1.0, 1.0);
            }
            self.p.frame(R::new(s.x - 1.5, s.y - 1.5, s.w + 3.0, s.h + 3.0), 9.5, 1.0, t.line);
            for k in 0..N {
                let mut v = a.tint;
                let at = k as f32 / (N - 1) as f32;
                (v[i], v[1], v[2]) = if i == 0 { (at * 359.9, 1.0, 1.0) } else { (at, if i == 1 { at } else { v[1] }, if i == 2 { at } else { v[2] }) };
                let w = s.w / N as f32;
                match k {
                    // round at both ends; what comes later lies over the inner half of them
                    0 => self.p.round(R::new(s.x, s.y, 4.0 * w, s.h), 8.0, rgb(v), 1.0),
                    1 => self.p.round(R::new(s.x + s.w - 4.0 * w, s.y, 4.0 * w, s.h), 8.0, rgb(last), 1.0),
                    _ if k + 2 < N => self.p.fill(R::new(s.x + k as f32 * w, s.y, w + 0.6, s.h), rgb(v)),
                    _ => {}
                }
            }
            let at = if i == 0 { a.tint[0] / 359.9 } else { a.tint[i] };
            let k = R::new(s.x + at * s.w - 13.0, s.y - 5.0, 26.0, 26.0);
            self.p.round(k, 13.0, WHITE, 1.0);
            self.p.frame(k.inset(0.5), 13.0, 1.0, (0x80, 0x82, 0x86));
            self.p.round(k.inset(4.0), 9.0, if i == 0 { rgb([a.tint[0], 1.0, 1.0]) } else { rgb(a.tint) }, 1.0);
            self.hit(R::new(s.x - 12.0, y + 12.0, s.w + 24.0, 46.0), Act::Slide(i));
        }
        let b = R::new(r.x + 16.0, r.y + r.h - 56.0, r.w - 32.0, 42.0);
        self.p.round(b, 21.0, t.acc, 1.0);
        self.p.text("Done", b, 15.0, true, Side::Center, t.ink);
        self.hit(b, Act::Close);
        self.p.free();
    }
    /// What the memory is used for, as Android counts it.
    fn memory(&mut self, e: f32) {
        let (a, t) = (self.a, self.t);
        let r = self.ground(78.0 + a.mem_of.len() as f32 * 34.0 + 40.0 + 86.0, e);
        self.p.text("Memory", R::new(r.x + 22.0, r.y + 12.0, r.w - 44.0, 34.0), 17.0, true, Side::Left, t.text);
        self.left(&format!("Interust uses {} MB, without the websites", a.mem.0), R::new(r.x + 22.0, r.y + 43.0, r.w - 44.0, 22.0), 13.0, t.muted);
        for (i, (name, mb)) in a.mem_of.iter().enumerate() {
            let y = r.y + 76.0 + i as f32 * 34.0;
            self.left(name, R::new(r.x + 22.0, y, r.w - 120.0, 34.0), 15.0, t.text);
            self.p.text(&format!("{mb} MB"), R::new(r.x + r.w - 94.0, y, 80.0, 34.0), 15.0, false, Side::Center, t.text);
        }
        // what costs the battery
        let y = r.y + 82.0 + a.mem_of.len() as f32 * 34.0;
        self.p.fill(R::new(r.x + 22.0, y - 3.0, r.w - 44.0, 1.0), t.line);
        let time = |s: u64| if s < 100 { format!("{s} s") } else { format!("{} min", (s + 30) / 60) };
        self.left("Processor time", R::new(r.x + 22.0, y, r.w - 180.0, 34.0), 15.0, t.text);
        self.p.text(&format!("{} in {}", time(a.cpu.0), time(a.cpu.1)), R::new(r.x + r.w - 154.0, y, 140.0, 34.0), 15.0, false, Side::Center, t.text);
        let y = r.y + r.h - 58.0;
        let bw = (r.w - 48.0) / 2.0;
        let (n, b) = (R::new(r.x + 16.0, y, bw, 42.0), R::new(r.x + 32.0 + bw, y, bw, 42.0));
        self.p.frame(n.inset(0.5), 21.0, 1.0, t.line);
        self.p.text("Close", n, 15.0, false, Side::Center, t.text);
        self.hit(n, Act::Close);
        self.p.round(b, 21.0, t.acc, 1.0);
        self.p.text("Free memory", b, 15.0, true, Side::Center, t.ink);
        self.hit(b, Act::Lean);
        self.p.free();
    }
    /// The ground of a sheet of this height; the place on it.
    fn ground(&mut self, h: f32, e: f32) -> R {
        let (w, sh) = (self.a.w, self.a.h);
        let sw = (w - 12.0).min(520.0);
        let r = R::new((w - sw) / 2.0, (sh - h - 6.0).max(4.0), sw, h);
        self.a.motion.tall.set(h + 6.0);
        self.p.shift(0.0, (1.0 - e) * (h + 6.0));
        self.p.round(r, 22.0, if self.t.light { self.t.panel } else { self.t.panel2 }, 1.0);
        self.hit(r, Act::Nothing);
        r
    }
    fn choose(&mut self, title: &str, more: &str, l: Vec<(String, &'static str, Act)>, e: f32) {
        let t = self.t;
        let head = if more.is_empty() { 56.0 } else { 76.0 };
        // many short ones go next to each other, and all fit on a phone that lies on its side
        let one = 52.0f32;
        let cols = if l.len() > 7 || head + l.len() as f32 * one + 20.0 > self.a.h { 2 } else { 1 };
        let lines = l.len().div_ceil(cols);
        let step = one.min((self.a.h - head - 24.0) / lines as f32);
        let r = self.ground(head + lines as f32 * step + 12.0, e);
        if title.chars().count() > 27 && matches!(self.a.sheet, Sheet::Key(..)) {
            // a long password has to be read to its end
            self.p.para(title, R::new(r.x + 22.0, r.y + 7.0, r.w - 44.0, 38.0), 14.0, t.text);
        } else {
            self.p.text(title, R::new(r.x + 22.0, r.y + 12.0, r.w - 44.0, 34.0), 17.0, true, Side::Left, t.text);
        }
        if !more.is_empty() {
            self.left(more, R::new(r.x + 22.0, r.y + 43.0, r.w - 44.0, 22.0), 13.0, t.muted);
        }
        let w = r.w / cols as f32;
        for (i, (name, icon, act)) in l.into_iter().enumerate() {
            let b = R::new(r.x + (i % cols) as f32 * w, r.y + head + (i / cols) as f32 * step, w, step);
            let pick = |c: (&str, Rgb, Rgb)| Some(if t.light { c.2 } else { c.1 });
            let dot = match act {
                Act::Choose(Set::Accent, i) => pick(ACCENTS[i]),
                Act::GroupPaint(_, i) => pick(COLORS[i]),
                Act::Choose(Set::Ready, i) => Some(PRESETS[i].3),
                Act::GroupPut(_, g) => self.a.group(g).map(|g| g.paint(t.light)),
                _ => None,
            };
            if let Some(c) = dot {
                self.p.round(R::new(b.x + 24.0, b.y + (step - 18.0) / 2.0, 18.0, 18.0), 9.0, c, 1.0);
            } else if !icon.is_empty() {
                self.icon(icon, R::new(b.x + 22.0, b.y + (step - 22.0) / 2.0, 22.0, 22.0), if icon == TICK { t.acc } else { t.muted });
            }
            let (x, size) = if cols > 1 { (50.0, 15.0) } else { (60.0, 16.0) };
            self.p.text(&name, R::new(b.x + x, b.y, w - x - 8.0, step), size, icon == TICK, Side::Left, t.text);
            self.hit(b, act);
        }
        self.p.free();
    }
    fn menu(&mut self, e: f32) {
        let (a, t) = (self.a, self.t);
        let tab = a.tab();
        let page = !tab.home;
        let mut l: Vec<(&str, &str, Act)> = vec![("New tab", PLUS, Act::New)];
        if !a.private {
            l.push(("Incognito", GLASSES, Act::Private));
        }
        l.extend([("Bookmarks", BOOK, Act::Go(Over::Marks)), ("History", CLOCK, Act::Go(Over::History)), ("Downloads", LOAD, Act::Go(Over::Downs))]);
        if page {
            l.extend([("Find on page", FIND, Act::Find), ("Desktop site", SCREEN, Act::Desktop), ("Share", SHARE, Act::Share), (if a.tr_is() { "Original" } else { "Translate" }, TONGUE, Act::Translate)]);
        }
        if page && a.layout() == 1 {
            // (the one bar has no room for it)
            l.insert(1, ("Home page", HOUSE, Act::Home));
        }
        if a.private {
            l.retain(|x| x.0 != "History");
        } else {
            l.extend([("Passwords", KEY, Act::Go(Over::Keys)), ("Settings", GEAR, Act::Go(Over::Settings))]);
        }
        let n = if a.w > 600.0 { 6 } else if l.len() > 8 && l.len() < 11 { 5 } else { 4 };
        let lines = l.len().div_ceil(n) as f32;
        let (top, shield) = if page { (62.0, if web(&tab.url) { 60.0 } else { 0.0 }) } else { (12.0, 0.0) };
        let step = 78.0f32.min((a.h - top - shield - 54.0) / lines);
        let r = self.ground(top + lines * step + shield + 44.0, e);
        if page {
            let on = a.starred();
            let b = [(BACK, tab.back || tab.from != 0, Act::Back), (FORWARD, tab.fwd, Act::Fwd), (if on { STAR } else { STAR_LINE }, true, Act::Star), (COPY, true, Act::Copy), (if tab.load < 100 { CROSS } else { RELOAD }, true, Act::Reload)];
            // (incognito writes nothing down, so it cannot keep a bookmark)
            let b: Vec<_> = b.into_iter().filter(|x| !(a.private && x.2 == Act::Star)).collect();
            let bw = (r.w - 16.0) / b.len() as f32;
            for (i, (icon, can, act)) in b.into_iter().enumerate() {
                let b = R::new(r.x + 8.0 + i as f32 * bw, r.y + 7.0, bw, 48.0);
                self.icon(icon, b.middle(24.0), if icon == STAR { t.acc } else if can { t.text } else { t.line });
                self.hit(b, if can { act } else { Act::Nothing });
            }
            self.p.fill(R::new(r.x + 16.0, r.y + top - 2.0, r.w - 32.0, 1.0), t.line);
        }
        let w = (r.w - 12.0) / n as f32;
        for (i, (name, icon, act)) in l.into_iter().enumerate() {
            let b = R::new(r.x + 6.0 + (i % n) as f32 * w, r.y + top + (i / n) as f32 * step, w, step);
            let on = act == Act::Desktop && tab.desktop;
            let c = R::new(b.x + (w - 40.0) / 2.0, b.y + (step - 62.0) / 2.0, 40.0, 40.0);
            self.p.round(c, 20.0, if on { t.acc } else if t.light { t.panel2 } else { t.bg }, 1.0);
            self.icon(icon, c.middle(22.0), if on { t.bg } else { t.text });
            self.p.text(name, R::new(b.x, c.y + 42.0, w, 20.0), 12.0, false, Side::Center, t.text);
            self.hit(b, act);
        }
        let mut y = r.y + top + lines * step + 4.0;
        if shield > 0.0 {
            let b = R::new(r.x, y, r.w, shield - 4.0);
            self.p.fill(R::new(r.x + 16.0, y, r.w - 32.0, 1.0), t.line);
            let on = !a.set.off.contains(&host_of(&tab.url)) && (a.set.ads || a.set.trackers);
            self.icon(SHIELD, R::new(b.x + 20.0, b.y + 17.0, 24.0, 24.0), if on { t.acc } else { t.muted });
            let say = if on { format!("{} ads and trackers stopped here", a.mem.2) } else { "Nothing is blocked here".into() };
            self.two("Blocking on this website", &say, R::new(b.x + 58.0, b.y + 1.0, b.w - 130.0, b.h), t.text);
            self.toggle(b.x + b.w - 18.0, b.y + b.h / 2.0, on, &Act::Shield);
            self.hit(b, if a.set.ads || a.set.trackers { Act::Shield } else { Act::Go(Over::Settings) });
            y += shield;
        }
        let (own, free, _) = a.mem;
        if own > 0 {
            let say = format!("Interust uses {own} MB (without the websites)  ·  {:.1} GB free", free as f32 / 1024.0);
            let b = R::new(r.x + 10.0, y, r.w - 20.0, 26.0);
            self.p.text(&say, b, 12.0, false, Side::Center, t.muted);
            self.hit(R::new(r.x, y - 4.0, r.w, 44.0), Act::Memory);
        }
        self.p.free();
    }
}
