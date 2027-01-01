//! What moves on the screen and how. A screen or a sheet that goes is painted on for a moment the way it was
//! painted last; so nothing in `App` has to know that it is still to be seen. Everything here comes to rest within
//! half a second, and then nothing is painted any more: that is what saves the battery.

use std::cell::{Cell, RefCell};

use crate::app::{web, Act, App, Over, Sheet};
use crate::look::{spots, Spot};
use crate::pen::R;

/// Quick at first, then calm.
pub fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}
/// What lies at the bottom of the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Page(u64),
    Home,
    List(Over),
}
/// A card on the screen with the tabs: that of a tab, or the line of a group.
type Card = (bool, u64, R);

/// How it was before something happened.
pub struct Scene {
    place: Place,
    sheet: Option<std::mem::Discriminant<Sheet>>,
    cards: Vec<Card>,
    pressed: bool,
}

pub struct Motion {
    /// the phone is set to do without animations
    pub still: bool,
    /// what was painted last: the screen, and the sheet on it
    pub last: RefCell<(Vec<u8>, Vec<u8>)>,
    /// then nothing lay over the website
    pub plain: bool,
    /// how high that sheet is, and the switches, as they were painted last
    pub tall: Cell<f32>,
    pub knobs: RefCell<Vec<(Act, bool)>>,
    /// a screen comes up over this one: 0 to 1
    pub under: Vec<u8>,
    pub show: f32,
    /// the page that is still to be seen meanwhile; 0: none
    page: u64,
    /// this screen goes
    pub above: Vec<u8>,
    pub out: f32,
    /// a sheet comes up, another one goes down
    pub rise: f32,
    pub sheet: Vec<u8>,
    pub down: f32,
    /// how far the finger has pulled the sheet down
    pub pull: f32,
    pub held: bool,
    /// where the finger is, and how far that has become brighter; the same after it has gone
    pub lit: R,
    pub press: f32,
    pub gone: f32,
    /// a switch that was tapped, and what it said before
    pub flip: Option<(Act, bool)>,
    pub turn: f32,
    /// the cards come from here
    pub cards: Vec<Card>,
    pub slip: f32,
    /// a card that was pushed aside, not far enough
    pub swing: (u64, f32),
    /// how far the line under the address has come, and how pale it is at its end
    pub bar: f32,
    pub fade: f32,
}
impl Default for Motion {
    fn default() -> Motion {
        let none = R::new(0.0, 0.0, 0.0, 0.0);
        Motion {
            still: false, last: Default::default(), plain: false, tall: Cell::new(0.0), knobs: Default::default(), under: Vec::new(), show: 1.0, page: 0, above: Vec::new(), out: 1.0, rise: 1.0, sheet: Vec::new(), down: 1.0,
            pull: 0.0, held: false, lit: none, press: 1.0, gone: 1.0, flip: None, turn: 1.0, cards: Vec::new(), slip: 1.0, swing: (0, 0.0), bar: 100.0, fade: 0.0,
        }
    }
}
impl Motion {
    /// One step of `dt` milliseconds.
    fn step(&mut self, dt: f32) {
        for (at, ms) in [(&mut self.show, 230.0), (&mut self.out, 190.0), (&mut self.rise, 260.0), (&mut self.down, 210.0), (&mut self.press, 90.0), (&mut self.gone, 220.0), (&mut self.turn, 200.0), (&mut self.slip, 260.0)] {
            *at = (*at + dt / ms).min(1.0);
        }
        if !self.held {
            self.pull *= (-dt / 55.0).exp();
        }
        self.swing.1 *= (-dt / 60.0).exp();
        self.clear();
    }
    /// What has come to its end is not kept.
    fn clear(&mut self) {
        if self.show >= 1.0 {
            (self.under, self.page) = (Vec::new(), 0);
        }
        if self.out >= 1.0 {
            self.above = Vec::new();
        }
        if self.down >= 1.0 {
            self.sheet = Vec::new();
        }
        if self.slip >= 1.0 {
            self.cards = Vec::new();
        }
        if self.turn >= 1.0 {
            self.flip = None;
        }
        if self.pull < 0.5 && !self.held {
            self.pull = 0.0;
        }
        if self.swing.1.abs() < 0.5 {
            self.swing = (0, 0.0);
        }
    }
    fn end(&mut self) {
        (self.show, self.out, self.rise, self.down, self.press, self.gone, self.turn, self.slip) = (1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        (self.swing, self.fade) = ((0, 0.0), 0.0);
        if !self.held {
            self.pull = 0.0;
        }
        self.clear();
    }
    fn moves(&self) -> bool {
        let steps = [self.show, self.out, self.rise, self.down, self.press, self.gone, self.turn, self.slip];
        steps.iter().any(|s| *s < 1.0) || (self.pull > 0.0 && !self.held) || self.swing.0 != 0
    }
    /// Where this card comes from, as seen from where it belongs; None: it is new.
    pub fn from(&self, tab: bool, id: u64, r: R) -> Option<(f32, f32)> {
        if self.slip >= 1.0 {
            return Some((0.0, 0.0));
        }
        let was = self.cards.iter().find(|c| (c.0, c.1) == (tab, id))?.2;
        let left = 1.0 - ease(self.slip);
        Some(((was.x - r.x) * left, (was.y - r.y) * left))
    }
}

impl App {
    fn place_now(&self) -> Place {
        match (self.over, self.tab()) {
            (Over::None, t) if t.home => Place::Home,
            (Over::None, t) => Place::Page(t.id),
            (o, _) => Place::List(o),
        }
    }
    fn cards(&self) -> Vec<Card> {
        if self.over != Over::Tabs {
            return Vec::new();
        }
        let l = spots(self).0.into_iter().map(|(s, r)| match s {
            Spot::Tab(i) => (true, self.tabs[i].id, r),
            Spot::Group(g) => (false, self.groups[g].id, r),
        });
        // one that was carried comes from the finger
        l.map(|c| match self.drag.filter(|d| d.moves && c.0 && d.id == c.1) {
            Some(d) => (c.0, c.1, R::new(d.x - c.2.w / 2.0, d.y - c.2.h / 2.0 - 40.0, c.2.w, c.2.h)),
            None => c,
        }).collect()
    }
    pub fn scene(&self) -> Scene {
        Scene { place: self.place_now(), sheet: (self.sheet != Sheet::None).then(|| std::mem::discriminant(&self.sheet)), cards: self.cards(), pressed: self.pressed().is_some() }
    }
    /// Something has happened: what has to move now?
    pub fn stage(&mut self, was: Scene) {
        let place = self.place_now();
        let sheet = (self.sheet != Sheet::None).then(|| std::mem::discriminant(&self.sheet));
        let cards = self.cards();
        let screen = if was.place != place { self.motion.last.borrow().0.clone() } else { Vec::new() };
        let m = &mut self.motion;
        if was.place != place {
            match (was.place, place) {
                // from website to website: it is there at once
                (Place::Page(_), Place::Page(_)) => (m.show, m.out) = (1.0, 1.0),
                (_, Place::List(_)) | (Place::Page(_), Place::Home) => {
                    (m.under, m.show, m.out) = (screen, 0.0, 1.0);
                    m.page = if let Place::Page(p) = was.place { p } else { 0 };
                }
                _ => (m.above, m.out, m.show) = (screen, 0.0, 1.0),
            }
            m.gone = 1.0;
        }
        match (was.sheet, sheet) {
            (None, Some(_)) => (m.rise, m.pull, m.held) = (0.0, 0.0, false),
            (Some(_), None) => (m.sheet, m.down, m.held) = (m.last.borrow().1.clone(), 0.0, false),
            // another one in its place
            (Some(a), Some(b)) if a != b => (m.rise, m.pull) = (0.7, 0.0),
            _ => {}
        }
        let ids = |l: &[Card]| l.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>();
        if !was.cards.is_empty() && !cards.is_empty() && ids(&was.cards) != ids(&cards) {
            (m.cards, m.slip) = (was.cards, 0.0);
        }
        if was.pressed && self.pressed().is_none() && was.place == place && was.sheet == sheet {
            self.motion.gone = 0.0;
        }
        self.load_bar(0.0);
        if self.motion.still || self.is_away() {
            self.motion.end();
        }
        let free = self.over == Over::None && self.sheet == Sheet::None && self.note.is_none() && self.key_ask().is_none() && self.key_offer().is_none() && self.tr_offer().is_none();
        let m = &mut self.motion;
        m.plain = free && m.show >= 1.0 && m.out >= 1.0 && m.down >= 1.0;
    }
    /// The page that stays in sight while a screen comes up over it.
    pub fn page_under(&self) -> u64 {
        let p = self.motion.page;
        if self.motion.show < 1.0 && self.tabs.iter().any(|t| t.id == p && t.awake) { p } else { 0 }
    }
    /// The line under the address follows how far the page is, without jumps. True: it still moves.
    fn load_bar(&mut self, dt: f32) -> bool {
        let t = self.tab();
        let (to, shows) = (t.load as f32, self.over == Over::None && !t.home && web(&t.url));
        let still = self.motion.still;
        let m = &mut self.motion;
        if !shows || still {
            (m.bar, m.fade) = (to, 0.0);
            return false;
        }
        if to < m.bar - 1.0 {
            // a new page
            (m.bar, m.fade) = (to.min(4.0), 0.0);
        }
        if to < 100.0 || m.bar < 100.0 {
            m.fade = 1.0;
            m.bar += (to - m.bar) * (1.0 - (-dt / 110.0).exp());
            if to - m.bar < 0.5 {
                m.bar = to;
            }
            return m.bar != to || to >= 100.0;
        }
        m.fade = (m.fade - dt / 220.0).max(0.0);
        m.fade > 0.0
    }
    /// All goes on by `dt` milliseconds.
    pub fn move_on(&mut self, dt: f32) {
        self.motion.step(dt);
        self.load_bar(dt);
        if self.motion.still {
            self.motion.end();
        }
    }
    pub fn moves(&mut self) -> bool {
        self.motion.moves() || self.load_bar(0.0)
    }
    /// A finger pulls the sheet down, or lets it go. `speed`: dp per millisecond, downwards. True: it goes.
    pub fn pulled(&mut self, far: f32, speed: f32, up: bool) -> bool {
        let m = &mut self.motion;
        (m.pull, m.held) = (far.max(0.0), !up);
        up && (far > (m.tall.get() * 0.4).clamp(70.0, 160.0) || speed > 0.5 && far > 12.0)
    }
}

/// The list may be pulled a bit further than it goes; it comes back by itself.
pub fn beyond(at: f32, by: f32, most: f32) -> f32 {
    const MOST: f32 = 90.0;
    let to = at + by;
    let over = if to < 0.0 { to.min(0.0) } else { (to - most).max(0.0) };
    if over == 0.0 {
        return to;
    }
    // the further, the harder
    let out = if at < 0.0 { -at } else { (at - most).max(0.0) };
    let inside = by - by.signum() * over.abs().min(by.abs());
    let soft = (by - inside) * 0.45 * (1.0 - (out / MOST).min(1.0));
    let away = (by < 0.0) == (to < 0.0);
    if away { (at + inside + soft).clamp(-MOST, most + MOST) } else { to }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_gives_way_at_its_ends() {
        assert_eq!(beyond(50.0, 20.0, 100.0), 70.0);
        assert!((-12.0..-5.0).contains(&beyond(0.0, -20.0, 100.0)));
        assert!(beyond(95.0, 20.0, 100.0) > 100.0 && beyond(95.0, 20.0, 100.0) < 110.0);
        // back again it goes as far as the finger
        assert_eq!(beyond(-30.0, 10.0, 100.0), -20.0);
        assert_eq!(beyond(130.0, -10.0, 100.0), 120.0);
        let (mut a, mut b) = (0.0, 100.0);
        for _ in 0..500 {
            (a, b) = (beyond(a, -30.0, 100.0), beyond(b, 30.0, 100.0));
        }
        assert!((-90.0..-60.0).contains(&a) && (160.0..=190.0).contains(&b), "{a} {b}");
    }
}
