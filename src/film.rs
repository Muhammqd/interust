//! The player for moving wallpapers. No web engine and no video codec: a wallpaper is a row of JPEG
//! pictures in one file, made once from the chosen video (start.html). They are read one after the
//! other, so there is never more than one of them in memory, however long the film is.
//!
//! The file: for every picture its time in ms and its length (u32 each) and the JPEG; at the end the
//! number of pictures, the length of the film in ms (u32 each) and `MARK`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

pub const MARK: &[u8; 8] = b"IRFILM1\n";
/// Larger than any picture that is sent.
const ONE_MAX: u32 = 4 << 20;
/// All pictures of a film together.
pub const ALL_MAX: u64 = 400 << 20;

/// (pictures, length in ms), if the file is a whole film.
pub fn check(p: &Path) -> Option<(u32, u32)> {
    let mut f = File::open(p).ok()?;
    let mut end = [0u8; 16];
    f.seek(SeekFrom::End(-16)).ok()?;
    f.read_exact(&mut end).ok()?;
    let n = |i: usize| u32::from_le_bytes(end[i..i + 4].try_into().unwrap());
    (&end[8..] == MARK && n(0) > 0 && n(4) > 0).then(|| (n(0), n(4)))
}
/// What stands before each picture.
pub fn head(ms: u32, len: u32) -> [u8; 8] {
    let mut h = [0; 8];
    h[..4].copy_from_slice(&ms.to_le_bytes());
    h[4..].copy_from_slice(&len.to_le_bytes());
    h
}
pub fn tail(n: u32, ms: u32) -> [u8; 16] {
    let mut t = [0; 16];
    t[..4].copy_from_slice(&n.to_le_bytes());
    t[4..8].copy_from_slice(&ms.to_le_bytes());
    t[8..].copy_from_slice(MARK);
    t
}

/// One part of what lies over the film: heading, search box, sites. Such parts never lie over each other.
/// `own`: its colours; `through`: how much of the
/// film is still seen, for each colour of each point (255: all).
pub struct Over {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub own: Vec<u8>,
    pub through: Vec<u8>,
}

struct Want {
    quit: bool,
    play: bool,
    w: usize,
    h: usize,
    /// of 256
    dim: u32,
    /// blue, green, red
    bg: [u32; 3],
    over: Arc<Vec<Over>>,
    again: bool,
}
#[derive(Default)]
pub struct Shown {
    pub w: usize,
    pub h: usize,
    /// blue, green, red, nothing
    pub px: Vec<u8>,
}
struct Shared {
    want: Mutex<Want>,
    wake: Condvar,
    out: Mutex<Shown>,
}
pub struct Film(Arc<Shared>, Option<std::thread::JoinHandle<()>>);

impl Film {
    /// `told`: called from the player's thread when there is a new picture to show.
    pub fn start(file: &Path, told: impl Fn() + Send + 'static) -> Option<Film> {
        let (n, ms) = check(file)?;
        let f = File::open(file).ok()?;
        let s = Arc::new(Shared {
            want: Mutex::new(Want { quit: false, play: false, w: 0, h: 0, dim: 0, bg: [0; 3], over: Arc::default(), again: false }),
            wake: Condvar::new(),
            out: Mutex::default(),
        });
        let t = s.clone();
        let job = std::thread::Builder::new().name("wallpaper".into()).stack_size(512 * 1024).spawn(move || run(&t, f, n, ms, told)).ok()?;
        Some(Film(s, Some(job)))
    }
    fn change(&self, f: impl FnOnce(&mut Want) -> bool) {
        if let Ok(mut w) = self.0.want.lock() {
            if f(&mut w) {
                self.0.wake.notify_one();
            }
        }
    }
    pub fn play(&self, on: bool) {
        self.change(|w| std::mem::replace(&mut w.play, on) != on);
    }
    /// Size of the home page, veil (0 to 1) and its colour.
    pub fn look(&self, w: usize, h: usize, dim: f32, bg: crate::paint::Rgb) {
        self.change(|x| {
            let new = (w, h, (dim * 256.0) as u32, [bg.2 as u32, bg.1 as u32, bg.0 as u32]);
            if new == (x.w, x.h, x.dim, x.bg) {
                return false;
            }
            (x.w, x.h, x.dim, x.bg) = new;
            x.again = true;
            true
        });
    }
    pub fn over(&self, o: Vec<Over>) {
        self.change(|w| {
            w.over = Arc::new(o);
            w.again = true;
            true
        });
    }
    /// The picture as it is on the screen now.
    pub fn shown<T>(&self, f: impl FnOnce(&Shown) -> T) -> Option<T> {
        self.0.out.lock().ok().filter(|s| s.w > 0).map(|s| f(&s))
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        self.change(|w| {
            w.quit = true;
            true
        });
        // (so that the file is closed when a new one is to take its place)
        if let Some(j) = self.1.take() {
            let _ = j.join();
        }
    }
}

/// One picture, unpacked: blue, green, red, nothing.
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
impl Pic {
    pub fn none() -> Pic {
        Pic { w: 0, h: 0, px: Vec::new() }
    }
}
/// Half as wide and high; every point is the mean of four.
pub fn halve(p: &Pic, o: &mut Pic) {
    (o.w, o.h) = (p.w / 2, p.h / 2);
    o.px.resize(o.w * o.h * 4, 0);
    for (y, row) in o.px.chunks_exact_mut(o.w * 4).enumerate() {
        let (a, b) = (&p.px[y * 2 * p.w * 4..], &p.px[(y * 2 + 1) * p.w * 4..]);
        for ((d, a), b) in row.chunks_exact_mut(4).zip(a.chunks_exact(8)).zip(b.chunks_exact(8)) {
            for c in 0..4 {
                d[c] = ((a[c] as u16 + a[c + 4] as u16 + b[c] as u16 + b[c + 4] as u16 + 2) >> 2) as u8;
            }
        }
    }
}
/// The JPEG that is seen at that time, as it is in the file: the still picture of a moving wallpaper.
pub fn still(file: &Path, ms: u32) -> Option<Vec<u8>> {
    let (n, total) = check(file)?;
    let mut r = Reader::new(File::open(file).ok()?, n)?;
    let at = ms.min(total / 2);
    loop {
        let (len, here) = (r.next.1 as usize, r.f.stream_position().ok()?);
        r.step(None)?;
        if r.at >= n || r.next.0 > at {
            r.f.seek(SeekFrom::Start(here)).ok()?;
            let mut b = vec![0; len];
            r.f.read_exact(&mut b).ok()?;
            return Some(b);
        }
    }
}

struct Reader {
    f: File,
    n: u32,
    /// the picture that comes next, and what stands before it
    at: u32,
    next: (u32, u32),
    buf: Vec<u8>,
}
impl Reader {
    fn new(f: File, n: u32) -> Option<Reader> {
        let mut r = Reader { f, n, at: 0, next: (0, 0), buf: Vec::new() };
        r.rewind()?;
        Some(r)
    }
    fn rewind(&mut self) -> Option<()> {
        self.f.seek(SeekFrom::Start(0)).ok()?;
        self.at = 0;
        self.head()
    }
    fn head(&mut self) -> Option<()> {
        let mut h = [0u8; 8];
        self.f.read_exact(&mut h).ok()?;
        self.next = (u32::from_le_bytes(h[..4].try_into().unwrap()), u32::from_le_bytes(h[4..].try_into().unwrap()));
        (self.next.1 > 0 && self.next.1 <= ONE_MAX).then_some(())
    }
    /// On to the next one, with or without unpacking this one.
    fn step(&mut self, to: Option<&mut Pic>) -> Option<()> {
        let len = self.next.1;
        match to {
            Some(p) => {
                self.buf.resize(len as usize, 0);
                self.f.read_exact(&mut self.buf).ok()?;
                unpack(&self.buf, p);
            }
            None => drop(self.f.seek(SeekFrom::Current(len as i64)).ok()?),
        }
        self.at += 1;
        if self.at < self.n {
            self.head()?;
        }
        Some(())
    }
}

fn unpack(b: &[u8], p: &mut Pic) -> Option<()> {
    let o = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA).set_max_width(4096).set_max_height(4096);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(zune_jpeg::zune_core::bytestream::ZCursor::new(b), o);
    d.decode_headers().ok()?;
    let (w, h) = d.dimensions()?;
    if w == 0 || h == 0 {
        return None;
    }
    p.px.resize(w * h * 4, 0);
    d.decode_into(&mut p.px).ok()?;
    (p.w, p.h) = (w, h);
    Some(())
}

fn run(s: &Shared, f: File, n: u32, total: u32, told: impl Fn()) {
    let Some(mut r) = Reader::new(f, n) else { return };
    let mut pic = Pic { w: 0, h: 0, px: Vec::new() };
    let mut lines = Lines::default();
    // where in the film we are, and since when
    let (mut pos, mut since) = (0u64, Instant::now());
    let mut going = false;
    loop {
        // what is wanted now?
        let (size, dim, bg, over, again);
        {
            let Ok(mut w) = s.want.lock() else { return };
            loop {
                if w.quit {
                    return;
                }
                if w.play != going {
                    if going {
                        pos += since.elapsed().as_millis() as u64;
                    }
                    since = Instant::now();
                    going = w.play;
                }
                if w.w > 0 && (w.again || pic.w == 0) {
                    break;
                }
                if !going || w.w == 0 || n == 1 {
                    w = match s.wake.wait(w) {
                        Ok(w) => w,
                        Err(_) => return,
                    };
                    continue;
                }
                // the first picture of the next round comes at the end of this one
                let due = if r.at < n { r.next.0 } else { total } as u64;
                let now = pos + since.elapsed().as_millis() as u64;
                if now >= due {
                    break;
                }
                w = match s.wake.wait_timeout(w, Duration::from_millis(due - now)) {
                    Ok(w) => w.0,
                    Err(_) => return,
                };
            }
            again = std::mem::take(&mut w.again);
            (size, dim, bg, over) = ((w.w, w.h), w.dim, w.bg, w.over.clone());
        }
        let mut now = pos + if going { since.elapsed().as_millis() as u64 } else { 0 };
        if r.at >= n && now >= total as u64 {
            // from the beginning again; after a long pause of the computer not many rounds at once
            now = (now - total as u64) % total as u64;
            pos = now;
            since = Instant::now();
            if r.rewind().is_none() {
                return;
            }
        }
        let new = pic.w == 0 || (r.at < n && now >= r.next.0 as u64);
        if new && r.at < n {
            // those that are too late are left out
            while r.at + 1 < n {
                let (at, next) = (r.at, r.next);
                let here = r.f.stream_position().unwrap_or(0);
                if r.step(None).is_none() {
                    return;
                }
                if r.next.0 as u64 > now {
                    // that one is to come, so this one it is
                    if r.f.seek(SeekFrom::Start(here)).is_err() {
                        return;
                    }
                    (r.at, r.next) = (at, next);
                    break;
                }
            }
            if r.step(Some(&mut pic)).is_none() {
                return;
            }
        }
        if pic.w == 0 {
            return; // not a picture
        }
        if new || again {
            if let Ok(mut o) = s.out.lock() {
                compose(&pic, size, dim, bg, &over, &mut lines, &mut o);
            }
            told();
        }
    }
}

#[derive(Default)]
pub struct Lines {
    /// for which sizes
    key: (usize, usize, usize, usize),
    /// for every column: the first of its two points, and how much of the second (of 256)
    x: Vec<(u32, u32)>,
    a: Vec<u8>,
    b: Vec<u8>,
}

/// The picture so large that it covers everything, the veil over it, and what lies above.
pub fn compose(p: &Pic, (w, h): (usize, usize), dim: u32, bg: [u32; 3], over: &[Over], l: &mut Lines, o: &mut Shown) {
    o.px.resize(w * h * 4, 0);
    if o.px.capacity() > w * h * 8 {
        o.px.shrink_to_fit();
    }
    (o.w, o.h) = (w, h);
    let k = (w as f32 / p.w as f32).max(h as f32 / p.h as f32);
    let place = |d: usize, len: usize, n: usize| -> (u32, u32) {
        let v = ((d as f32 + 0.5 - (len as f32 - n as f32 * k) / 2.0) / k - 0.5).clamp(0.0, (n - 1) as f32);
        let i = (v as usize).min(n.saturating_sub(2));
        (i as u32, ((v - i as f32) * 256.0) as u32)
    };
    if l.key != (p.w, p.h, w, h) {
        l.key = (p.w, p.h, w, h);
        l.x = (0..w).map(|d| place(d, w, p.w)).collect();
        l.a.resize(w * 4, 0);
        l.b.resize(w * 4, 0);
    }
    let same = k == 1.0 && p.w == w;
    let across = |y: usize, xs: &[(u32, u32)], to: &mut [u8]| {
        let s = &p.px[y * p.w * 4..(y + 1) * p.w * 4];
        if same {
            to.copy_from_slice(s);
            return;
        }
        let last = p.w - 1;
        let get = |i: usize| u32::from_le_bytes(s[i * 4..i * 4 + 4].try_into().unwrap());
        const M: u32 = 0x00FF_00FF;
        for (d, (i, f)) in to.chunks_exact_mut(4).zip(xs) {
            let (a, b, f) = (get(*i as usize), get((*i as usize + 1).min(last)), *f);
            // two colours in one go
            let even = ((a & M) * (256 - f) + (b & M) * f) >> 8 & M;
            let odd = (a >> 8 & M) * (256 - f) + (b >> 8 & M) * f & !M;
            d.copy_from_slice(&(even | odd).to_le_bytes());
        }
    };
    // 16 bits are enough for all of this, and so the processor does many points at once
    let dim = dim.min(256);
    let keep = (256 - dim) as u16;
    let add: [u16; 16] = std::array::from_fn(|i| if i % 4 < 3 { (bg[i % 4] * dim) as u16 } else { 0 });
    let (mut ya, mut yb) = (usize::MAX, usize::MAX);
    for y in 0..h {
        let (i, f) = place(y, h, p.h);
        let (i, j) = (i as usize, (i as usize + 1).min(p.h - 1));
        if ya != i {
            if yb == i {
                std::mem::swap(&mut l.a, &mut l.b);
                yb = usize::MAX;
            } else {
                across(i, &l.x, &mut l.a);
            }
            ya = i;
        }
        if yb != j && f > 0 {
            across(j, &l.x, &mut l.b);
            yb = j;
        }
        let row = &mut o.px[y * w * 4..(y + 1) * w * 4];
        let (ka, kb) = ((256 - f) as u16, f as u16);
        if f == 0 {
            for (d, a) in row.chunks_mut(16).zip(l.a.chunks(16)) {
                for ((d, a), add) in d.iter_mut().zip(a).zip(&add) {
                    *d = ((*a as u16 * keep + add) >> 8) as u8;
                }
            }
        } else {
            for ((d, a), b) in row.chunks_mut(16).zip(l.a.chunks(16)).zip(l.b.chunks(16)) {
                for (((d, a), b), add) in d.iter_mut().zip(a).zip(b).zip(&add) {
                    let v = (*a as u16 * ka + *b as u16 * kb) >> 8;
                    *d = ((v * keep + add) >> 8) as u8;
                }
            }
        }
        for v in over.iter().filter(|v| y >= v.y && y < v.y + v.h && v.x < w) {
            let n = v.w.min(w - v.x) * 4;
            let s = (y - v.y) * v.w * 4;
            for ((d, own), t) in row[v.x * 4..v.x * 4 + n].iter_mut().zip(&v.own[s..s + n]).zip(&v.through[s..s + n]) {
                *d = (*own as u32 + (*d as u32 * *t as u32 + 127) / 255).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_film() {
        let p = std::env::temp_dir().join(format!("interust-film-{}", std::process::id()));
        std::fs::write(&p, b"short").unwrap();
        assert_eq!(check(&p), None);
        let mut b = head(0, 3).to_vec();
        b.extend(b"abc");
        std::fs::write(&p, &b).unwrap();
        assert_eq!(check(&p), None);
        b.extend(tail(1, 40));
        std::fs::write(&p, &b).unwrap();
        assert_eq!(check(&p), Some((1, 40)));
        // a film whose picture is none: the player gives up, it does not crash or hang
        let f = Film::start(&p, || panic!("nothing to show")).unwrap();
        f.look(100, 50, 0.3, (1, 2, 3));
        f.play(true);
        std::thread::sleep(Duration::from_millis(150));
        assert!(f.shown(|_| ()).is_none());
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn puts_pictures_together() {
        let (w, h) = (64, 36);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 4) as u8, (i / w * 7) as u8, 200, 255]).collect();
        let p = Pic { w, h, px };
        let mut o = Shown::default();
        // the same size without a veil: nothing changes
        compose(&p, (w, h), 0, [0; 3], &[], &mut Lines::default(), &mut o);
        assert!(o.px.chunks(4).zip(p.px.chunks(4)).all(|(a, b)| a[..3].iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 1)));
        // all sizes, wider and higher ones, with a box that hangs over the edge
        for (a, b) in [(1, 1), (640, 100), (100, 640), (1919, 987), (3, 500)] {
            let v = Over { x: a / 2, y: b / 2, w: 40, h: 20, own: vec![9; 40 * 20 * 4], through: vec![0; 40 * 20 * 4] };
            compose(&p, (a, b), 77, [10, 20, 30], &[v], &mut Lines::default(), &mut o);
            assert_eq!(o.px.len(), a * b * 4);
            assert_eq!(o.px[(b / 2 * a + a / 2) * 4], 9);
        }
        // all veil: only its colour
        compose(&p, (50, 50), 256, [10, 20, 30], &[], &mut Lines::default(), &mut o);
        assert!(o.px.chunks(4).all(|c| c[..3] == [10, 20, 30]));
    }
}
