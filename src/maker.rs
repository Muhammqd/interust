//! Turns a video or a moving picture into the film that `film.rs` plays, once for every wallpaper:
//! `interust --make-film <file> <kind> <short side> <pictures a second> <background> <film>`. It is a process
//! of its own, so what Windows needs for unpacking a video is given back at the end, and a broken file
//! cannot take the browser with it. It writes how far it is, in percent, and "ok" or "no: why" at the end.

use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::film::{self, Lines, Pic, Shown};

pub const ARG: &str = "--make-film";
/// Longest film, in seconds.
const LONGEST: f64 = 600.0;
/// Without a word for so long, something hangs.
const PATIENCE: Duration = Duration::from_secs(30);

type Res<T> = Result<T, String>;
fn e<E: std::fmt::Debug>(what: &'static str) -> impl Fn(E) -> String {
    move |x| format!("{what}: {x:?}")
}

#[derive(Debug)]
pub enum Word {
    Part(u32),
    Over(bool),
}
pub struct Job<'a> {
    pub file: &'a Path,
    pub kind: &'a str,
    pub q: u32,
    pub fps: u32,
    pub bg: String,
    pub to: &'a Path,
}

/// Starts the process. `tell` is called from another thread.
pub fn start(j: Job, tell: impl Fn(Word) + Send + 'static) -> std::io::Result<Child> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(ARG).arg(j.file).arg(j.kind).arg(j.q.to_string()).arg(j.fps.to_string()).arg(j.bg).arg(j.to);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000); // no console window; after everything else
    }
    let mut p = c.spawn()?;
    let out = p.stdout.take();
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out.unwrap()).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let ok = loop {
            match rx.recv_timeout(PATIENCE) {
                Ok(l) if l == "ok" => break true,
                Ok(l) => match l.parse() {
                    Ok(n) => tell(Word::Part(n)),
                    Err(_) => break false,
                },
                Err(_) => break false, // it hangs, or has ended without a word
            }
        };
        tell(Word::Over(ok));
    });
    Ok(p)
}

/// The process itself.
pub fn run() {
    let a: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
    let end = if let [file, kind, q, fps, bg, to] = &a[..] {
        let s = |x: &std::ffi::OsString| x.to_string_lossy().into_owned();
        make(Path::new(file), &s(kind), s(q).parse().unwrap_or(1080), s(fps).parse().unwrap_or(30), &s(bg), Path::new(to))
    } else {
        Err("arguments".into())
    };
    say(&match end {
        Ok(()) => "ok".into(),
        Err(x) => format!("no: {}", x.replace(['\r', '\n'], " ")),
    });
}
fn say(s: &str) {
    let mut o = std::io::stdout().lock();
    if writeln!(o, "{s}").and_then(|_| o.flush()).is_err() {
        std::process::exit(0); // the browser is gone
    }
}

fn make(file: &Path, kind: &str, q: u32, fps: u32, bg: &str, to: &Path) -> Res<()> {
    let bg = crate::paint::hex(bg).unwrap_or((0, 0, 0));
    let mut o = Out::new(to, q.clamp(120, 2160), fps.clamp(1, 60))?;
    let secs = match kind {
        "image/gif" => gif_(file, bg, &mut o)?,
        "image/webp" => webp(file, bg, &mut o)?,
        _ => video(file, &mut o)?,
    };
    o.end(secs)
}

/// The film being written.
struct Out {
    f: BufWriter<File>,
    path: PathBuf,
    q: u32,
    fps: f64,
    secs: f64,
    n: u32,
    last: u32,
    next: f64,
    said: u32,
    /// bytes for one picture
    room: usize,
    quality: u8,
    size: (usize, usize),
    lines: Lines,
    small: Shown,
    half: Pic,
    jpeg: Vec<u8>,
}
impl Out {
    fn new(path: &Path, q: u32, fps: u32) -> Res<Out> {
        let f = BufWriter::new(File::create(path).map_err(e("file"))?);
        Ok(Out { f, path: path.into(), q, fps: fps as f64, secs: 0.0, n: 0, last: 0, next: 0.0, said: 0, room: 0, quality: 82, size: (0, 0), lines: Lines::default(), small: Shown::default(), half: Pic::none(), jpeg: Vec::new() })
    }
    /// Size of the pictures and length of the film, before the first one.
    fn begin(&mut self, w: usize, h: usize, secs: f64) -> Res<()> {
        if w < 2 || h < 2 || w > 8192 || h > 8192 || !(secs > 0.0 && secs <= LONGEST) {
            return Err(format!("{w} x {h}, {secs} s"));
        }
        self.secs = secs;
        self.room = (film::ALL_MAX as f64 * 0.9 / (secs * self.fps).max(1.0)) as usize;
        let z = (self.q as f64 / w.min(h) as f64).min((self.room as f64 / 0.05 / (w * h) as f64).sqrt()).min(1.0);
        let even = |n: usize| ((n as f64 * z / 2.0).round() as usize * 2).max(2);
        self.size = (even(w), even(h));
        Ok(())
    }
    /// Is the picture of this moment needed?
    fn wants(&self, at: f64) -> bool {
        at >= self.next - 0.008
    }
    fn put(&mut self, p: &Pic, at: f64) -> Res<()> {
        self.next = (self.next + 1.0 / self.fps).max(at);
        let ms = (at.max(0.0) * 1000.0).round() as u32;
        if self.n > 0 && ms <= self.last {
            return Ok(());
        }
        let far = p.w >= self.size.0 * 2 && p.h >= self.size.1 * 2;
        if far {
            film::halve(p, &mut self.half);
        }
        film::compose(if far { &self.half } else { p }, self.size, 0, [0; 3], None, &mut self.lines, &mut self.small);
        self.jpeg.clear();
        let mut c = jpeg_encoder::Encoder::new(&mut self.jpeg, self.quality);
        c.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
        c.encode(&self.small.px, self.size.0 as u16, self.size.1 as u16, jpeg_encoder::ColorType::Bgra).map_err(e("jpeg"))?;
        self.quality = if self.jpeg.len() > self.room { self.quality.saturating_sub(5).max(40) } else { (self.quality + 1).min(82) };
        self.f.write_all(&film::head(ms, self.jpeg.len() as u32)).and_then(|_| self.f.write_all(&self.jpeg)).map_err(e("write"))?;
        self.n += 1;
        self.last = ms;
        let part = (at * 100.0 / self.secs).clamp(0.0, 99.0) as u32;
        if part != self.said {
            self.said = part;
            say(&part.to_string());
        }
        Ok(())
    }
    fn end(mut self, secs: f64) -> Res<()> {
        if self.n == 0 {
            return Err("no pictures".into());
        }
        let ms = ((secs * 1000.0).round() as u32).max(self.last + 20);
        self.f.write_all(&film::tail(self.n, ms)).and_then(|_| self.f.flush()).map_err(e("write"))?;
        film::check(&self.path).map(|_| ()).ok_or_else(|| "check".into())
    }
}

/// Red, green, blue, alpha on the background, as blue, green, red.
fn lay(rgba: &[u8], bg: crate::paint::Rgb, to: &mut Vec<u8>) {
    to.resize(rgba.len(), 255);
    let b = [bg.2 as u32, bg.1 as u32, bg.0 as u32];
    for (d, s) in to.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        let a = s[3] as u32;
        for (i, c) in [s[2], s[1], s[0]].into_iter().enumerate() {
            d[i] = ((c as u32 * a + b[i] * (255 - a) + 127) / 255) as u8;
        }
    }
}

fn gif_(file: &Path, bg: crate::paint::Rgb, o: &mut Out) -> Res<f64> {
    let open = |skip: bool| {
        let mut d = gif::DecodeOptions::new();
        d.set_color_output(gif::ColorOutput::RGBA);
        d.skip_frame_decoding(skip);
        d.set_memory_limit(gif::MemoryLimit::Bytes(std::num::NonZeroU64::new(400 << 20).unwrap()));
        d.read_info(BufReader::new(File::open(file).map_err(e("file"))?)).map_err(e("gif"))
    };
    // browsers show pictures without a time for a tenth of a second
    let time = |d: u16| if d <= 1 { 0.1 } else { d as f64 / 100.0 };
    let mut secs = 0.0;
    let mut d = open(true)?;
    while let Ok(Some(f)) = d.next_frame_info() {
        secs += time(f.delay);
    }
    let mut d = open(false)?;
    let (w, h) = (d.width() as usize, d.height() as usize);
    o.begin(w, h, secs)?;
    let mut all = vec![0u8; w * h * 4];
    let mut kept = Vec::new();
    let mut pic = Pic { w, h, px: Vec::new() };
    let mut at = 0.0;
    loop {
        let f = match d.read_next_frame() {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(_) if at > 0.0 => break, // cut off: what there is
            Err(x) => return Err(format!("gif: {x}")),
        };
        if f.dispose == gif::DisposalMethod::Previous {
            kept.clone_from(&all);
        }
        let (x0, y0, fw, mut fh) = (f.left as usize, f.top as usize, f.width as usize, f.height as usize);
        if x0 >= w {
            fh = 0; // all of it is outside
        }
        let cols = fw.min(w.saturating_sub(x0));
        for (y, row) in f.buffer.chunks_exact((fw * 4).max(4)).enumerate().take(h.saturating_sub(y0).min(fh)) {
            let to = &mut all[((y0 + y) * w + x0) * 4..][..cols * 4];
            for (d, s) in to.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                if s[3] > 0 {
                    d.copy_from_slice(s);
                }
            }
        }
        if o.wants(at) {
            lay(&all, bg, &mut pic.px);
            o.put(&pic, at)?;
        }
        at += time(f.delay);
        match f.dispose {
            gif::DisposalMethod::Background => {
                for y in y0..(y0 + fh).min(h) {
                    all[(y * w + x0) * 4..][..cols * 4].fill(0);
                }
            }
            gif::DisposalMethod::Previous => all.clone_from(&kept),
            _ => {}
        }
    }
    Ok(at)
}

fn webp(file: &Path, bg: crate::paint::Rgb, o: &mut Out) -> Res<f64> {
    let mut d = image_webp::WebPDecoder::new(BufReader::new(File::open(file).map_err(e("file"))?)).map_err(e("webp"))?;
    d.set_memory_limit(400 << 20);
    let (w, h) = d.dimensions();
    let secs = d.loop_duration() as f64 / 1000.0;
    if !d.is_animated() {
        return Err("does not move".into());
    }
    o.begin(w as usize, h as usize, secs)?;
    let mut b = vec![0; d.output_buffer_size().ok_or("size")?];
    let alpha = d.has_alpha();
    let mut pic = Pic { w: w as usize, h: h as usize, px: Vec::new() };
    let mut at = 0.0;
    for _ in 0..d.num_frames() {
        let ms = match d.read_frame(&mut b) {
            Ok(ms) => ms,
            Err(_) if at > 0.0 => break,
            Err(x) => return Err(format!("webp: {x}")),
        };
        if o.wants(at) {
            if alpha {
                lay(&b, bg, &mut pic.px);
            } else {
                pic.px.resize(b.len() / 3 * 4, 255);
                for (d, s) in pic.px.chunks_exact_mut(4).zip(b.chunks_exact(3)) {
                    d[..3].copy_from_slice(&[s[2], s[1], s[0]]);
                }
            }
            o.put(&pic, at)?;
        }
        at += ms as f64 / 1000.0;
    }
    Ok(at)
}

/// Brightness and colour of videos to blue, green, red, in 1/8192.
struct Yuv {
    y0: i32,
    y: i32,
    rv: i32,
    gu: i32,
    gv: i32,
    bu: i32,
}
impl Yuv {
    /// `tv`: BT.709 (high definition), otherwise BT.601. `full`: brightness from 0 to 255 instead of 16 to 235.
    fn new(tv: bool, full: bool) -> Yuv {
        let (kr, kb) = if tv { (0.2126, 0.0722) } else { (0.299, 0.114) };
        let kg = 1.0 - kr - kb;
        let (ys, cs) = if full { (1.0, 1.0) } else { (255.0 / 219.0, 255.0 / 224.0) };
        let f = |v: f64| (v * 8192.0).round() as i32;
        Yuv { y0: if full { 0 } else { 16 }, y: f(ys), rv: f(2.0 * (1.0 - kr) * cs), gu: f(2.0 * (1.0 - kb) * kb / kg * cs), gv: f(2.0 * (1.0 - kr) * kr / kg * cs), bu: f(2.0 * (1.0 - kb) * cs) }
    }
    /// From NV12: all brightness, then blue and red for every four points.
    fn put(&self, b: &[u8], (fw, fh): (usize, usize), stride: usize, to: &mut Pic) -> bool {
        let need = |s: usize| s * fh + s * fh.div_ceil(2);
        let tight = fw.next_multiple_of(2);
        let s = if b.len() == need(fw) {
            fw
        } else if stride >= fw && need(stride) <= b.len() {
            stride
        } else {
            tight
        };
        if fh == 0 || s < to.w.next_multiple_of(2) || need(s) > b.len() || to.h > fh {
            return false;
        }
        let (luma, chroma) = b.split_at(s * fh);
        for (y, row) in to.px.chunks_exact_mut(to.w * 4).enumerate() {
            let (l, c) = (&luma[y * s..][..to.w], &chroma[y / 2 * s..][..to.w.next_multiple_of(2)]);
            for ((d, l), c) in row.chunks_mut(8).zip(l.chunks(2)).zip(c.chunks_exact(2)) {
                let (u, v) = (c[0] as i32 - 128, c[1] as i32 - 128);
                let (r, g, b) = (self.rv * v + 4096, 4096 - self.gu * u - self.gv * v, self.bu * u + 4096);
                for (d, l) in d.chunks_exact_mut(4).zip(l) {
                    let y = (*l as i32 - self.y0) * self.y;
                    d[0] = ((y + b) >> 13).clamp(0, 255) as u8;
                    d[1] = ((y + g) >> 13).clamp(0, 255) as u8;
                    d[2] = ((y + r) >> 13).clamp(0, 255) as u8;
                }
            }
        }
        true
    }
}

/// The video part of Windows, asked for only when it is needed: the "N" editions of Windows come without
/// it, and a program that names it as something it needs does not even start there.
#[cfg(windows)]
mod media {
    use core::ffi::c_void;
    use windows::core::{s, w, Error, HRESULT, HSTRING, PCSTR, PCWSTR, Result};
    use windows::Win32::Foundation::E_FAIL;
    use windows::Win32::Media::MediaFoundation::{IMFAttributes, IMFMediaType, IMFSourceReader};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    unsafe fn find(dll: PCWSTR, name: PCSTR) -> Result<*const c_void> {
        let m = LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(m, name).map(|f| f as *const c_void).ok_or_else(Error::from_win32)
    }
    pub unsafe fn startup(version: u32, flags: u32) -> Result<()> {
        let f: unsafe extern "system" fn(u32, u32) -> HRESULT = core::mem::transmute(find(w!("mfplat.dll"), s!("MFStartup"))?);
        f(version, flags).ok()
    }
    pub unsafe fn attributes(to: &mut Option<IMFAttributes>, n: u32) -> Result<()> {
        let f: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT = core::mem::transmute(find(w!("mfplat.dll"), s!("MFCreateAttributes"))?);
        f(to, n).ok()
    }
    pub unsafe fn media_type() -> Result<IMFMediaType> {
        let f: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT = core::mem::transmute(find(w!("mfplat.dll"), s!("MFCreateMediaType"))?);
        let mut t = None;
        f(&mut t).ok()?;
        t.ok_or_else(|| E_FAIL.into())
    }
    pub unsafe fn reader(file: &HSTRING, a: Option<&IMFAttributes>) -> Result<IMFSourceReader> {
        use windows::core::Interface;
        let f: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut Option<IMFSourceReader>) -> HRESULT = core::mem::transmute(find(w!("mfreadwrite.dll"), s!("MFCreateSourceReaderFromURL"))?);
        let mut r = None;
        f(PCWSTR(file.as_ptr()), a.map_or(core::ptr::null_mut(), Interface::as_raw), &mut r).ok()?;
        r.ok_or_else(|| E_FAIL.into())
    }
}

/// Videos are unpacked by Windows itself (Media Foundation).
#[cfg(windows)]
fn video(file: &Path, o: &mut Out) -> Res<f64> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    const FIRST: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        media::startup(MF_VERSION, MFSTARTUP_LITE).map_err(e("start"))?;
        let mut a = None;
        media::attributes(&mut a, 1).map_err(e("attributes"))?;
        let a = a.ok_or("attributes")?;
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(e("attributes"))?;
        let r = media::reader(&HSTRING::from(file.as_os_str()), Some(&a)).map_err(e("open"))?;
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(e("streams"))?;
        r.SetStreamSelection(FIRST, true).map_err(e("no video"))?;
        let own = r.GetNativeMediaType(FIRST, 0).map_err(e("type"))?;
        if own.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) != 0 {
            return Err("turned".into()); // held upright with a phone: the web engine does that
        }
        let pair = |t: &IMFMediaType, k: &windows::core::GUID| t.GetUINT64(k).map(|v| ((v >> 32) as usize, (v & 0xFFFF_FFFF) as usize)).unwrap_or((0, 0));
        // the part that is meant to be seen; some decoders give a few lines more
        let mut seen = pair(&own, &MF_MT_FRAME_SIZE);
        let mut area = MFVideoArea::default();
        if own.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, std::slice::from_raw_parts_mut(&mut area as *mut _ as *mut u8, size_of::<MFVideoArea>()), None).is_ok() && area.Area.cx > 0 && area.Area.cy > 0 {
            seen = (seen.0.min(area.Area.cx as usize), seen.1.min(area.Area.cy as usize));
        }
        // NV12 is what the decoders make; everything else Windows turns into RGB
        let ask = |k: &windows::core::GUID| -> Res<()> {
            let t = media::media_type().map_err(e("type"))?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e("type"))?;
            t.SetGUID(&MF_MT_SUBTYPE, k).map_err(e("type"))?;
            r.SetCurrentMediaType(FIRST, None, &t).map_err(e("no decoder"))
        };
        let nv = ask(&MFVideoFormat_NV12).is_ok();
        if !nv {
            ask(&MFVideoFormat_RGB32)?;
        }
        let form = || -> Res<(usize, usize, i32)> {
            let t = r.GetCurrentMediaType(FIRST).map_err(e("type"))?;
            let (w, h) = pair(&t, &MF_MT_FRAME_SIZE);
            // without a word about it, the lines of RGB pictures go from the bottom up
            Ok((w, h, t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(if nv { w as i32 } else { -(w as i32 * 4) }, |s| s as i32)))
        };
        let (mut fw, mut fh, mut stride) = form()?;
        let now = r.GetCurrentMediaType(FIRST).map_err(e("type"))?;
        let says = |k: &windows::core::GUID| now.GetUINT32(k).or_else(|_| own.GetUINT32(k)).unwrap_or(0);
        let tv = match says(&MF_MT_YUV_MATRIX) {
            1 => true,
            2 => false,
            _ => fh > 576, // as players do
        };
        let yuv = Yuv::new(tv, says(&MF_MT_VIDEO_NOMINAL_RANGE) == 1);
        let secs = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / 1e7;
        if seen.0 == 0 || seen.1 == 0 {
            seen = (fw, fh);
        }
        o.begin(seen.0.min(fw), seen.1.min(fh), secs)?;
        let mut pic = Pic::none();
        let (mut first, mut last, mut gap) = (None, 0.0, 0.0);
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            r.ReadSample(FIRST, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).map_err(e("read"))?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err("read".into());
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                (fw, fh, stride) = form()?;
            }
            let over = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
            if let Some(s) = sample {
                let at = (time - *first.get_or_insert(time)) as f64 / 1e7;
                if at > last {
                    gap = at - last;
                    last = at;
                }
                if at > LONGEST {
                    return Err("too long".into());
                }
                if o.wants(at) {
                    (pic.w, pic.h) = (seen.0.min(fw), seen.1.min(fh));
                    let line = pic.w * 4;
                    pic.px.resize(line * pic.h, 0);
                    let b = s.ConvertToContiguousBuffer().map_err(e("buffer"))?;
                    if nv {
                        let (mut p, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
                        b.Lock(&mut p, None, Some(&mut len)).map_err(e("lock"))?;
                        let ok = !p.is_null() && yuv.put(std::slice::from_raw_parts(p, len as usize), (fw, fh), stride.unsigned_abs() as usize, &mut pic);
                        let _ = b.Unlock();
                        if !ok {
                            return Err(format!("{fw} x {fh}, {stride}, {len}"));
                        }
                        o.put(&pic, at)?;
                        if over {
                            break;
                        }
                        continue;
                    }
                    let two = b.cast::<IMF2DBuffer>().ok();
                    let (mut top, mut pitch) = (std::ptr::null_mut::<u8>(), 0i32);
                    if two.as_ref().is_some_and(|b| b.Lock2D(&mut top, &mut pitch).is_ok()) && !top.is_null() && pitch.unsigned_abs() as usize >= line {
                        for y in 0..pic.h {
                            std::ptr::copy_nonoverlapping(top.offset(y as isize * pitch as isize), pic.px.as_mut_ptr().add(y * line), line);
                        }
                        let _ = two.unwrap().Unlock2D();
                    } else {
                        let (mut p, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
                        b.Lock(&mut p, None, Some(&mut len)).map_err(e("lock"))?;
                        let step = stride.unsigned_abs() as usize;
                        let whole = step >= line && step * fh <= len as usize && !p.is_null();
                        for y in 0..if whole { pic.h } else { 0 } {
                            let from = if stride < 0 { fh - 1 - y } else { y };
                            std::ptr::copy_nonoverlapping(p.add(from * step), pic.px.as_mut_ptr().add(y * line), line);
                        }
                        let _ = b.Unlock();
                        if !whole {
                            return Err(format!("{fw} x {fh}, {stride}, {len}"));
                        }
                    }
                    o.put(&pic, at)?;
                }
            }
            if over {
                break;
            }
        }
        // (the length of the sound may be another one)
        Ok(last + if gap > 0.0 { gap.min(1.0) } else { 0.04 })
    }
}

#[cfg(not(windows))]
fn video(_: &Path, _: &mut Out) -> Res<f64> {
    Err("not here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_files() {
        // whatever comes in: an answer, never a crash; and pictures that are right
        let dir = std::env::temp_dir().join(format!("interust-maker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (src, to) = (dir.join("a"), dir.join("b"));
        let mut good = Vec::new();
        {
            let mut e = gif::Encoder::new(&mut good, 20, 10, &[255, 0, 0, 0, 255, 0]).unwrap();
            for i in 0..4u8 {
                let mut f = gif::Frame { width: 10, height: 10, left: i as u16 * 3, delay: 8, buffer: vec![i % 2; 100].into(), ..Default::default() };
                f.dispose = [gif::DisposalMethod::Keep, gif::DisposalMethod::Background, gif::DisposalMethod::Previous, gif::DisposalMethod::Any][i as usize];
                e.write_frame(&f).unwrap();
            }
        }
        std::fs::write(&src, &good).unwrap();
        make(&src, "image/gif", 1080, 30, "#000000", &to).unwrap();
        assert_eq!(film::check(&to), Some((4, 320)));
        assert!(film::still(&to, 100).unwrap().starts_with(&[0xFF, 0xD8]));
        let mut x = 7u32;
        let mut r = move || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as usize
        };
        for _ in 0..3000 {
            let mut b = good.clone();
            for _ in 0..1 + r() % 4 {
                let i = r() % b.len();
                b[i] = r() as u8;
            }
            b.truncate(1 + r() % b.len() + b.len() / 2);
            std::fs::write(&src, &b).unwrap();
            let _ = make(&src, "image/gif", 1080, 30, "#000000", &to);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn colours_of_videos() {
        // white, black and the pure colours, as every video has them
        for (tv, yuv, want) in [(true, [235, 128, 128], [255, 255, 255]), (true, [16, 128, 128], [0, 0, 0]), (true, [63, 102, 240], [255, 0, 0]), (true, [173, 42, 26], [0, 255, 0]), (true, [32, 240, 118], [0, 0, 255]), (false, [81, 90, 240], [255, 0, 0]), (false, [145, 54, 34], [0, 255, 0]), (false, [41, 240, 110], [0, 0, 255])] {
            // 3 x 3 points seen of 4 x 4, lines of 6
            let mut b = vec![yuv[0]; 6 * 4];
            b.extend([yuv[1], yuv[2]].repeat(6));
            let mut p = Pic { w: 3, h: 3, px: vec![0; 36] };
            assert!(Yuv::new(tv, false).put(&b, (4, 4), 6, &mut p));
            for c in p.px.chunks(4) {
                assert!(c[0].abs_diff(want[2]) < 4 && c[1].abs_diff(want[1]) < 4 && c[2].abs_diff(want[0]) < 4, "{c:?} {want:?}");
            }
        }
        let mut p = Pic { w: 4, h: 4, px: vec![0; 64] };
        assert!(!Yuv::new(true, false).put(&[0; 20], (4, 4), 4, &mut p));
    }
}
