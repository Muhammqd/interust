//! The icons that Windows and Android share, drawn in a square of 24 x 24, and how to read them.

pub const DOTS: &str = "M10 6c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2zM10 12c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2zM10 18c0-1.1.9-2 2-2s2 .9 2 2-.9 2-2 2-2-.9-2-2z";
pub const BACK: &str = "M19 12H5M11 6 5 12 11 18";
pub const FORWARD: &str = "M5 12H19M13 6 19 12 13 18";
pub const RELOAD: &str = "M17.65 6.35C16.2 4.9 14.21 4 12 4c-4.42 0-7.99 3.58-7.99 8s3.57 8 7.99 8c3.73 0 6.84-2.55 7.73-6h-2.08c-.82 2.33-3.04 4-5.65 4-3.31 0-6-2.69-6-6s2.69-6 6-6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35z";
pub const STAR: &str = "M12 17.27 18.18 21l-1.64-7.03L22 9.24l-7.19-.61L12 2 9.19 8.63 2 9.24l5.46 4.73L5.82 21z";
pub const CROSS: &str = "M7 7 17 17M17 7 7 17";
pub const PLUS: &str = "M12 5V19M5 12H19";
pub const FIND: &str = "M16.5 10.5C16.5 13.8 13.8 16.5 10.5 16.5C7.2 16.5 4.5 13.8 4.5 10.5C4.5 7.2 7.2 4.5 10.5 4.5C13.8 4.5 16.5 7.2 16.5 10.5ZM15 15 19.5 19.5";
pub const CLOCK: &str = "M20 12C20 16.4 16.4 20 12 20C7.6 20 4 16.4 4 12C4 7.6 7.6 4 12 4C16.4 4 20 7.6 20 12ZM12 7.5V12L15 14";
pub const GLOBE: &str = "M20 12C20 16.4 16.4 20 12 20C7.6 20 4 16.4 4 12C4 7.6 7.6 4 12 4C16.4 4 20 7.6 20 12ZM4 12H20M12 4C9 6.5 8.5 9.5 8.5 12C8.5 14.5 9 17.5 12 20C15 17.5 15.5 14.5 15.5 12C15.5 9.5 15 6.5 12 4";

/// One step of a drawing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Move(f32, f32),
    Line(f32, f32),
    /// two points that pull, then the end
    Curve([f32; 6]),
    Close,
}

/// The path language of SVG, as far as the icons use it (all but arcs).
pub fn path(d: &str) -> Option<Vec<Step>> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut p = Vec::new();
    let (mut x, mut y, mut sx, mut sy, mut cx, mut cy) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    let mut cmd = b'M';
    let mut last = b' ';
    let num = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        let s = *i;
        let mut dot = false;
        while *i < b.len() {
            match b[*i] {
                b'0'..=b'9' => {}
                b'-' | b'+' if *i == s => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            *i += 1;
        }
        d[s..*i].parse().ok()
    };
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd | 32 == b'z' {
                p.push(Step::Close);
                (x, y) = (sx, sy);
                last = b'z';
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd | 32 {
            b'm' => {
                (x, y) = (ox + num(&mut i)?, oy + num(&mut i)?);
                (sx, sy) = (x, y);
                p.push(Step::Move(x, y));
                cmd = if rel { b'l' } else { b'L' };
            }
            b'l' => {
                (x, y) = (ox + num(&mut i)?, oy + num(&mut i)?);
                p.push(Step::Line(x, y));
            }
            b'h' => {
                x = ox + num(&mut i)?;
                p.push(Step::Line(x, y));
            }
            b'v' => {
                y = oy + num(&mut i)?;
                p.push(Step::Line(x, y));
            }
            b'c' | b's' => {
                let (x1, y1) = if cmd | 32 == b'c' {
                    (ox + num(&mut i)?, oy + num(&mut i)?)
                } else if last == b'c' {
                    (2.0 * x - cx, 2.0 * y - cy)
                } else {
                    (x, y)
                };
                (cx, cy) = (ox + num(&mut i)?, oy + num(&mut i)?);
                (x, y) = (ox + num(&mut i)?, oy + num(&mut i)?);
                p.push(Step::Curve([x1, y1, cx, cy, x, y]));
                last = b'c';
                continue;
            }
            _ => return None,
        }
        last = b' ';
    }
    Some(p)
}
