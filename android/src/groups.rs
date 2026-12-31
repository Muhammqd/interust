//! Tabs that belong together: a group has a name and a colour, and can be folded up.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::app::{Act, App, Over, Sheet, BAR};
use crate::look::{spots, Spot};
use crate::pen::Rgb;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub color: usize,
    pub folded: bool,
}
/// Name, for dark, for light. The dark ones are those of Interust for Windows.
pub const COLORS: [(&str, Rgb, Rgb); 8] = [
    ("Blue", (0x8a, 0xb4, 0xf8), (0x1a, 0x66, 0xd6)),
    ("Red", (0xf2, 0x8b, 0x82), (0xd9, 0x30, 0x25)),
    ("Yellow", (0xfd, 0xd6, 0x63), (0xb5, 0x83, 0x00)),
    ("Green", (0x81, 0xc9, 0x95), (0x1e, 0x8e, 0x3e)),
    ("Violet", (0xc5, 0x8a, 0xf9), (0x84, 0x30, 0xce)),
    ("Cyan", (0x78, 0xd9, 0xec), (0x00, 0x7b, 0x83)),
    ("Pink", (0xff, 0x8b, 0xcb), (0xd0, 0x18, 0x84)),
    ("Orange", (0xfc, 0xad, 0x70), (0xc6, 0x5d, 0x00)),
];
impl Group {
    pub fn paint(&self, light: bool) -> Rgb {
        let c = COLORS[self.color % COLORS.len()];
        if light { c.2 } else { c.1 }
    }
}
/// A tab that is carried to another place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Drag {
    pub id: u64,
    /// where the finger is, and where it was when it began
    pub x: f32,
    pub y: f32,
    pub from: (f32, f32),
    pub moves: bool,
}
/// What happens to it when the finger lets go.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Aim {
    Nothing,
    /// to the end of this group
    Group(u64),
    /// next to this tab, and into its group; behind it?
    Beside(u64, bool),
    /// a new group of the two
    With(u64),
    /// out of its group
    Out,
}
/// The strip at the lower edge that says what will happen.
pub const STRIP: f32 = 68.0;

fn name(t: &str) -> String {
    let t: String = t.trim().chars().filter(|c| !c.is_control()).take(24).collect();
    if t.is_empty() { "Group".into() } else { t }
}

impl App {
    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }
    /// First the tabs without a group, then one group after the other; empty groups go. In this order the
    /// tabs are shown, and a swipe on the address bar goes through them.
    pub fn arrange(&mut self) {
        let front = self.tab().id;
        let tabs = &mut self.tabs;
        self.groups.retain(|g| g.id > 0 && tabs.iter().any(|t| t.group == g.id));
        let groups = &self.groups;
        let place = |g: u64| groups.iter().position(|x| x.id == g).map_or(0, |i| i + 1);
        for t in tabs.iter_mut().filter(|t| t.group > 0) {
            if place(t.group) == 0 {
                t.group = 0;
            }
        }
        if !tabs.is_sorted_by_key(|t| place(t.group)) {
            tabs.sort_by_key(|t| place(t.group));
            self.active = self.tabs.iter().position(|t| t.id == front).unwrap_or(0);
        }
    }
    fn group_mut(&mut self, id: u64) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }
    fn group_ask(&mut self, what: String, title: &str, now: &str) {
        self.act(json!({"a": "form", "id": format!("group:{what}"), "title": title, "l": [["Name", now]]}));
    }
    pub fn group_tap(&mut self, a: Act) {
        match a {
            Act::TabInto(t) => {
                let own = self.tabs.iter().find(|x| x.id == t).map_or(0, |x| x.group);
                if self.groups.iter().any(|g| g.id != own) {
                    self.sheet = Sheet::Into(t);
                } else {
                    self.group_tap(Act::GroupNew(t));
                }
            }
            Act::GroupPut(t, g) => {
                let front = self.tab().id;
                if let Some(i) = self.tabs.iter().position(|x| x.id == t) {
                    // it comes last there
                    let mut x = self.tabs.remove(i);
                    x.group = g;
                    self.tabs.push(x);
                    self.active = self.tabs.iter().position(|t| t.id == front).unwrap_or(0);
                }
            }
            Act::GroupNew(t) => self.group_ask(format!("new:{t}"), "New group", ""),
            Act::GroupFold(g) => {
                if let Some(g) = self.group_mut(g) {
                    g.folded = !g.folded;
                }
            }
            Act::GroupMenu(g) => self.sheet = Sheet::Group(g),
            Act::GroupTab(g) => {
                self.tap(Act::New);
                self.front().group = g;
                if let Some(g) = self.group_mut(g) {
                    g.folded = false;
                }
            }
            Act::GroupName(g) => {
                let now = self.group(g).map(|g| g.name.clone()).unwrap_or_default();
                self.group_ask(format!("name:{g}"), "Name of the group", &now);
            }
            Act::GroupTint(g) => self.sheet = Sheet::Tint(g),
            Act::GroupPaint(g, i) => {
                if let Some(g) = self.group_mut(g) {
                    g.color = i % COLORS.len();
                }
            }
            Act::GroupApart(g) => self.groups.retain(|x| x.id != g),
            Act::GroupClose(g) => {
                let l: Vec<_> = self.tabs.iter().filter(|t| t.group == g).map(|t| t.id).collect();
                l.into_iter().for_each(|t| self.shut(t));
            }
            _ => {}
        }
        self.arrange();
        self.settle();
    }
    /// What lies under the tab that is carried.
    pub fn aim(&self) -> Aim {
        let Some(d) = self.drag.filter(|d| d.moves) else { return Aim::Nothing };
        let Some(own) = self.tabs.iter().find(|t| t.id == d.id) else { return Aim::Nothing };
        if d.y > self.h - STRIP {
            return if own.group > 0 { Aim::Out } else { Aim::Nothing };
        }
        if d.y < BAR {
            return Aim::Nothing;
        }
        let (mut part, mut last) = (0, None);
        for (s, r) in spots(self).0 {
            let near = d.x >= r.x - 6.0 && d.x < r.x + r.w + 6.0 && d.y >= r.y - 6.0 && d.y < r.y + r.h + 6.0;
            match s {
                Spot::Group(g) => {
                    let id = self.groups[g].id;
                    if near {
                        return Aim::Group(id);
                    }
                    if d.y >= r.y {
                        part = id;
                    }
                }
                Spot::Tab(i) => {
                    let t = &self.tabs[i];
                    if t.group == 0 {
                        last = Some(t.id);
                    }
                    if !near {
                        continue;
                    }
                    let at = (d.x - r.x) / r.w;
                    return if t.id == d.id {
                        Aim::Nothing
                    } else if t.group == 0 && (0.25..0.75).contains(&at) {
                        Aim::With(t.id)
                    } else {
                        Aim::Beside(t.id, at >= 0.5)
                    };
                }
            }
        }
        // the free place behind the last tab of a group, or of those without one
        match (part, last) {
            (0, Some(t)) if t != d.id => Aim::Beside(t, true),
            (0, _) => Aim::Nothing,
            (g, _) => Aim::Group(g),
        }
    }
    /// The finger that carries a tab goes on, or lets go.
    pub fn dragged(&mut self, k: &str, x: f32, y: f32) -> bool {
        let Some(d) = &mut self.drag else { return false };
        match k {
            "move" => {
                (d.x, d.y) = (x, y);
                d.moves |= (x - d.from.0).abs() > 9.0 || (y - d.from.1).abs() > 9.0;
            }
            "up" if self.over == Over::Tabs => {
                let (d, aim) = (*d, self.aim());
                self.drag = None;
                if d.moves {
                    self.drop_tab(d.id, aim);
                } else if self.tabs.iter().any(|t| t.id == d.id) {
                    self.sheet = Sheet::Tab(d.id);
                }
            }
            _ => self.drag = None,
        }
        true
    }
    /// How fast the list has to roll, because a tab is held at its edge (dp per millisecond).
    pub fn drag_rolls(&self) -> f32 {
        let Some(d) = self.drag.filter(|d| d.moves && self.over == Over::Tabs) else { return 0.0 };
        let (up, down) = (BAR + 60.0 - d.y, d.y - (self.h - STRIP - 60.0));
        let out = d.y > self.h - STRIP && self.tabs.iter().any(|t| t.id == d.id && t.group > 0);
        if up > 0.0 && self.scroll > 0.0 {
            -(up / 60.0).min(1.0) * 0.7
        } else if down > 0.0 && !out && self.scroll < self.most.get() {
            (down / 60.0).min(1.0) * 0.7
        } else {
            0.0
        }
    }
    fn drop_tab(&mut self, id: u64, aim: Aim) {
        match aim {
            Aim::Nothing => {}
            Aim::Out => self.group_tap(Act::GroupPut(id, 0)),
            Aim::Group(g) => self.group_tap(Act::GroupPut(id, g)),
            Aim::Beside(to, behind) => {
                let front = self.tab().id;
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
                if !self.tabs.iter().any(|t| t.id == to) {
                    return;
                }
                let mut t = self.tabs.remove(i);
                let at = self.tabs.iter().position(|t| t.id == to).unwrap_or(0);
                t.group = self.tabs[at].group;
                self.tabs.insert(at + behind as usize, t);
                self.active = self.tabs.iter().position(|t| t.id == front).unwrap_or(0);
                self.arrange();
                self.settle();
            }
            Aim::With(to) => {
                self.group_form(&format!("new:{to}"), "");
                let g = self.tabs.iter().find(|t| t.id == to).map_or(0, |t| t.group);
                self.group_tap(Act::GroupPut(id, g));
                // the new group is in sight, and gets a name
                if let Some(r) = self.tabs.iter().position(|t| t.id == id).and_then(|i| crate::look::place(self, i)) {
                    if r.y + r.h > self.h || r.y < BAR {
                        self.scroll = (self.scroll + r.y + r.h + 24.0 - self.h).clamp(0.0, self.most.get());
                    }
                }
                self.group_ask(format!("name:{g}"), "Name of the new group", "");
            }
        }
    }
    /// The name was typed in.
    pub fn group_form(&mut self, what: &str, text: &str) {
        let (what, id) = what.split_once(':').unwrap_or((what, ""));
        let id: u64 = id.parse().unwrap_or(0);
        if what == "name" {
            if let Some(g) = self.group_mut(id).filter(|_| !text.trim().is_empty()) {
                g.name = name(text);
            }
        } else if self.tabs.iter().any(|t| t.id == id) {
            let new = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
            // a colour that no other one has
            let color = (0..COLORS.len()).find(|c| self.groups.iter().all(|g| g.color != *c)).unwrap_or(new as usize % COLORS.len());
            self.groups.push(Group { id: new, name: name(text), color, folded: false });
            self.group_tap(Act::GroupPut(id, new));
        }
    }
}
