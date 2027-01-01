//! What is to be painted, as a list that Paper.java works off. Sizes are Android's "dp", so that all
//! phones look alike; Paper.java makes real pixels of them.

use crate::icons::{self, Step};

pub type Rgb = (u8, u8, u8);

/// The colours of all that is painted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub light: bool,
    pub bg: Rgb,
    pub panel: Rgb,
    pub panel2: Rgb,
    pub line: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub acc: Rgb,
    /// what is written on `acc`
    pub ink: Rgb,
}
pub fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round() as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}
/// How bright it looks: 0 to 1.
fn bright(c: Rgb) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
}
/// How well one can be read on the other: 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (bright(a), bright(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
const BLACK: Rgb = (0x12, 0x13, 0x15);
const WHITE: Rgb = (255, 255, 255);
/// The one of the two that can be read on this ground.
fn on(c: Rgb) -> Rgb {
    if contrast(WHITE, c) >= contrast(BLACK, c) { WHITE } else { BLACK }
}
/// Ready-made ones, the same as in Interust for Windows: name, ground, text, main colour.
pub const PRESETS: [(&str, Rgb, Rgb, Rgb); 7] = [
    ("Chrome Grey", (0x20, 0x21, 0x24), (0xe8, 0xea, 0xed), (0x8a, 0xb4, 0xf8)),
    ("Midnight", (0x0f, 0x12, 0x22), (0xe6, 0xe9, 0xff), (0x7c, 0x5c, 0xff)),
    ("Ocean", (0x0e, 0x1a, 0x24), (0xe0, 0xf0, 0xff), (0x38, 0xbd, 0xf8)),
    ("Forest", (0x14, 0x20, 0x1a), (0xe3, 0xf0, 0xe7), (0x5f, 0xd1, 0x8a)),
    ("Sunset", (0x23, 0x1a, 0x1a), (0xf5, 0xe6, 0xe0), (0xff, 0x8a, 0x5b)),
    ("Rose", (0x24, 0x15, 0x20), (0xf7, 0xe4, 0xee), (0xff, 0x6f, 0xa8)),
    ("Light", (0xf6, 0xf7, 0xf9), (0x1f, 0x23, 0x28), (0x1a, 0x73, 0xe8)),
];
/// Hue (0 to 360), saturation and brightness (0 to 1), the way one chooses a colour.
pub fn hsv(c: Rgb) -> [f32; 3] {
    let (r, g, b) = (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [h * 60.0, if max == 0.0 { 0.0 } else { d / max }, max]
}
pub fn rgb(v: [f32; 3]) -> Rgb {
    let f = |n: f32| {
        let k = (n + v[0] / 60.0).rem_euclid(6.0);
        ((v[2] - v[2] * v[1] * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    (f(5.0), f(3.0), f(1.0))
}
pub fn code(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}
pub fn from_code(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    match s.len() {
        6 => Some(((n >> 16) as u8, (n >> 8) as u8, n as u8)),
        3 => Some((((n >> 8 & 15) * 17) as u8, ((n >> 4 & 15) * 17) as u8, ((n & 15) * 17) as u8)),
        _ => None,
    }
}
pub const RED: Rgb = (0xe5, 0x6b, 0x62);
/// Name, for dark, for light.
pub const ACCENTS: [(&str, Rgb, Rgb); 6] = [
    ("Blue", (0x8a, 0xb4, 0xf8), (0x1a, 0x66, 0xd6)),
    ("Green", (0x81, 0xc9, 0x95), (0x1e, 0x8e, 0x3e)),
    ("Violet", (0xc5, 0x8a, 0xf9), (0x84, 0x30, 0xce)),
    ("Rose", (0xf2, 0x8b, 0x9d), (0xd0, 0x18, 0x59)),
    ("Orange", (0xfc, 0xad, 0x70), (0xc6, 0x5d, 0x00)),
    ("Teal", (0x78, 0xd9, 0xd0), (0x00, 0x79, 0x6b)),
];
impl Theme {
    pub fn new(light: bool, accent: usize, private: bool) -> Theme {
        let a = ACCENTS[accent % ACCENTS.len()];
        if private {
            return Theme { light: false, bg: (0x1b, 0x18, 0x24), panel: (0x26, 0x22, 0x32), panel2: (0x33, 0x2e, 0x43), line: (0x4a, 0x44, 0x5c), text: (0xed, 0xea, 0xf4), muted: (0xa7, 0xa0, 0xb8), acc: (0xb7, 0x9c, 0xf5), ink: (0x1b, 0x18, 0x24) };
        }
        if light {
            Theme { light, bg: (0xf6, 0xf7, 0xf9), panel: (0xff, 0xff, 0xff), panel2: (0xe9, 0xeb, 0xee), line: (0xd3, 0xd6, 0xdb), text: (0x1f, 0x20, 0x23), muted: (0x65, 0x69, 0x70), acc: a.2, ink: WHITE }
        } else {
            Theme { light, bg: (0x20, 0x21, 0x24), panel: (0x2a, 0x2b, 0x2e), panel2: (0x36, 0x37, 0x3a), line: (0x4a, 0x4b, 0x4f), text: (0xe8, 0xea, 0xed), muted: (0x9a, 0x9c, 0x9f), acc: a.1, ink: (0x20, 0x21, 0x24) }
        }
    }
    /// From three colours of the user. What could not be read is not taken as it is: nobody may lock himself out.
    pub fn own(bg: Rgb, text: Rgb, acc: Rgb) -> Theme {
        let light = bright(bg) > 0.35;
        let text = if contrast(text, bg) < 3.0 { on(bg) } else { text };
        let acc = if contrast(acc, bg) < 1.8 { mix(acc, text, 0.55) } else { acc };
        let (panel, panel2, line) = if light { (mix(bg, WHITE, 0.7), mix(bg, text, 0.07), mix(bg, text, 0.17)) } else { (mix(bg, text, 0.05), mix(bg, text, 0.11), mix(bg, text, 0.21)) };
        Theme { light, bg, panel, panel2, line, text, muted: mix(bg, text, 0.62), acc, ink: on(acc) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> R {
        R::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    /// A square of this size in its middle.
    pub fn middle(&self, d: f32) -> R {
        R::new(self.x + (self.w - d) / 2.0, self.y + (self.h - d) / 2.0, d, d)
    }
}

#[derive(Clone, Copy)]
pub enum Side {
    Left = 0,
    Center = 1,
}

#[derive(Default)]
pub struct Pen(Vec<u8>);
impl Pen {
    /// What was painted before, once more.
    pub fn again(&mut self, list: &[u8]) {
        self.0.extend_from_slice(list);
    }
    /// All that follows up to `free` is paler, each thing by itself. (No picture is needed for that in between.)
    pub fn faint(&mut self, a: f32) {
        self.op(14, &[a]);
    }
    /// All that follows up to `free` is larger or smaller, seen from this point.
    pub fn grow(&mut self, by: f32, x: f32, y: f32) {
        self.op(13, &[by, x, y]);
    }
    pub fn done(self) -> Vec<u8> {
        self.0
    }
    fn op(&mut self, n: u8, f: &[f32]) {
        self.0.push(n);
        for v in f {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
    }
    fn rgb(&mut self, c: Rgb, a: f32) {
        self.0.extend_from_slice(&[c.2, c.1, c.0, (a.clamp(0.0, 1.0) * 255.0).round() as u8]);
    }
    fn say(&mut self, s: &str) {
        // so long is no line on a phone; and a title must not turn the writing of the others around
        let s: String = s.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(200).collect();
        self.0.extend_from_slice(&(s.len() as u16).to_le_bytes());
        self.0.extend_from_slice(s.as_bytes());
    }
    pub fn round(&mut self, r: R, corner: f32, c: Rgb, a: f32) {
        self.op(1, &[r.x, r.y, r.w, r.h, corner]);
        self.rgb(c, a);
    }
    pub fn fill(&mut self, r: R, c: Rgb) {
        self.round(r, 0.0, c, 1.0);
    }
    pub fn frame(&mut self, r: R, corner: f32, line: f32, c: Rgb) {
        self.op(2, &[r.x, r.y, r.w, r.h, corner, line]);
        self.rgb(c, 1.0);
    }
    /// One line of text, in the middle of the height of `r`, cut off with "…" where `r` ends.
    pub fn text(&mut self, s: &str, r: R, size: f32, bold: bool, side: Side, c: Rgb) {
        self.op(3, &[r.x, r.y, r.w, r.h, size]);
        self.rgb(c, 1.0);
        self.0.push(side as u8 | (bold as u8) << 2);
        self.say(s);
    }
    /// Two words of two colours next to each other, both together in the middle of `r`.
    pub fn pair(&mut self, a: (&str, Rgb), b: (&str, Rgb), r: R, size: f32) {
        self.op(4, &[r.x, r.y, r.w, r.h, size]);
        for (s, c) in [a, b] {
            self.rgb(c, 1.0);
            self.say(s);
        }
    }
    /// `line`: its width when it is drawn with a line; 0: filled.
    pub fn icon(&mut self, d: &str, r: R, c: Rgb, line: f32) {
        let Some(steps) = icons::path(d) else { return };
        self.op(5, &[r.x, r.y, r.w / 24.0, line]);
        self.rgb(c, 1.0);
        self.0.extend_from_slice(&(steps.len() as u16).to_le_bytes());
        for s in steps {
            match s {
                Step::Move(x, y) => self.op(b'M', &[x, y]),
                Step::Line(x, y) => self.op(b'L', &[x, y]),
                Step::Curve(p) => self.op(b'C', &p),
                Step::Close => self.op(b'Z', &[]),
            }
        }
    }
    /// The ground of the home page with two soft lights: each around (x, y), gone at the distance `far`.
    pub fn glow(&mut self, r: R, bg: Rgb, l: [(f32, f32, f32, Rgb, f32); 2]) {
        self.op(6, &[r.x, r.y, r.w, r.h]);
        self.rgb(bg, 1.0);
        for (x, y, far, c, a) in l {
            for v in [x, y, far] {
                self.0.extend_from_slice(&v.to_le_bytes());
            }
            self.rgb(c, a);
        }
    }
    /// Text in one or two lines from the top of `r` on.
    pub fn para(&mut self, s: &str, r: R, size: f32, c: Rgb) {
        self.op(9, &[r.x, r.y, r.w, r.h, size]);
        self.rgb(c, 1.0);
        self.say(s);
    }
    /// A picture that Android keeps, filling `r`; nothing if there is none of this name.
    pub fn image(&mut self, name: &str, r: R, corner: f32, a: f32) {
        self.op(11, &[r.x, r.y, r.w, r.h, corner, a]);
        self.say(name);
    }
    /// All that follows is painted a bit away from its place, until `free`.
    pub fn shift(&mut self, x: f32, y: f32) {
        self.op(12, &[x, y]);
    }
    /// From here on nothing is painted outside `r`, until `free`.
    pub fn clip(&mut self, r: R) {
        self.op(7, &[r.x, r.y, r.w, r.h]);
    }
    pub fn free(&mut self) {
        self.op(8, &[]);
    }
}
