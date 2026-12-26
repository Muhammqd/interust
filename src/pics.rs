//! Pictures for the home page: the logos of websites and the wallpaper. WebP and SVG are unpacked by
//! Rust, everything else by Windows.

use std::path::Path;

use tiny_skia::Pixmap;
use windows::core::Interface;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};

/// Red, green, blue, alpha.
pub struct Raw {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

fn webp(b: &[u8]) -> Option<Raw> {
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(b)).ok()?;
    let (w, h) = d.dimensions();
    if w as u64 * h as u64 > 20_000_000 {
        return None;
    }
    let mut v = vec![0; d.output_buffer_size()?];
    d.read_image(&mut v).ok()?;
    let rgba = if d.has_alpha() { v } else { v.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
    Some(Raw { w, h, rgba })
}

/// What the dialogs offer.
pub const KINDS: &[&str] = &["png", "jpg", "jpeg", "jfif", "webp", "gif", "bmp", "ico", "svg", "tif", "tiff", "avif", "heic"];

/// `most`: made smaller while it is unpacked if it has more points than this.
fn windows_does(b: &[u8], most: f64) -> Option<Raw> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(b).ok()?;
        let d = f.CreateDecoderFromStream(&s.cast::<windows::Win32::System::Com::IStream>().ok()?, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        // an .ico holds several sizes: the largest
        let mut best = None;
        for i in 0..d.GetFrameCount().ok()?.min(20) {
            let Ok(fr) = d.GetFrame(i) else { continue };
            let (mut w, mut h) = (0, 0);
            if fr.GetSize(&mut w, &mut h).is_ok() && best.as_ref().is_none_or(|(bw, _, _)| w > *bw) {
                best = Some((w, h, fr));
            }
            if d.GetContainerFormat().ok()? != GUID_ContainerFormatIco {
                break;
            }
        }
        let (mut w, mut h, fr) = best?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 200_000_000 {
            return None;
        }
        let mut from: IWICBitmapSource = fr.cast().ok()?;
        let z = (most / (w as f64 * h as f64)).sqrt();
        if z < 1.0 {
            (w, h) = (((w as f64 * z) as u32).max(1), ((h as f64 * z) as u32).max(1));
            let sc = f.CreateBitmapScaler().ok()?;
            sc.Initialize(&from, w, h, WICBitmapInterpolationModeFant).ok()?;
            from = sc.cast().ok()?;
        }
        let c = f.CreateFormatConverter().ok()?;
        c.Initialize(&from, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut rgba = vec![0; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut rgba).ok()?;
        Some(Raw { w, h, rgba })
    }
}

fn svg(b: &[u8], z: u32) -> Option<Raw> {
    let t = resvg::usvg::Tree::from_data(b, &resvg::usvg::Options::default()).ok()?;
    let k = z as f32 / t.size().width().max(t.size().height());
    // an icon is square, a wallpaper keeps its form
    let (w, h) = if z > 256 { (((t.size().width() * k) as u32).max(1), ((t.size().height() * k) as u32).max(1)) } else { (z, z) };
    let mut p = Pixmap::new(w, h)?;
    let (x, y) = ((w as f32 - t.size().width() * k) / 2.0, (h as f32 - t.size().height() * k) / 2.0);
    resvg::render(&t, tiny_skia::Transform::from_scale(k, k).post_translate(x, y), &mut p.as_mut());
    let rgba = p.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    Some(Raw { w, h, rgba })
}

fn unpack(b: &[u8], z: u32) -> Option<Raw> {
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return webp(b);
    }
    let start = b.iter().position(|c| !c.is_ascii_whitespace() && *c != 0xEF && *c != 0xBB && *c != 0xBF).unwrap_or(0);
    if b[start..].starts_with(b"<") || b.starts_with(&[0x1f, 0x8b]) {
        return svg(b, z);
    }
    windows_does(b, if z > 256 { 8e6 } else { 2e6 })
}

/// A `data:` address of a picture, `z` x `z` large.
pub fn data_url(u: &str, z: u32) -> Option<Pixmap> {
    let (head, body) = u.strip_prefix("data:")?.split_once(',')?;
    let b = if head.ends_with(";base64") { crate::webstore::unbase64(body)? } else { url::form_urlencoded::parse(format!("x={}", body.replace('+', "%2B")).as_bytes()).next()?.1.into_owned().into_bytes() };
    let r = std::panic::catch_unwind(|| unpack(&b, z * 2)).ok()??;
    crate::paint::picture(&r.rgba, r.w, r.h, z, z, false)
}

/// How a photo has to be turned, as the camera wrote it down (1 to 8).
fn turned(b: &[u8]) -> u16 {
    let find = || -> Option<u16> {
        let mut i = 2;
        while b.get(i)? == &0xFF && b.get(i + 1)? != &0xDA {
            let len = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
            if b[i + 1] == 0xE1 && b.get(i + 4..i + 10)? == b"Exif\0\0" {
                let t = b.get(i + 10..i + 2 + len)?;
                let small = t.get(..2)? == b"II";
                let n2 = |p: usize| t.get(p..p + 2).map(|x| if small { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
                let n4 = |p: usize| Some(if small { n2(p)? as usize | (n2(p + 2)? as usize) << 16 } else { (n2(p)? as usize) << 16 | n2(p + 2)? as usize });
                let d = n4(4)?;
                return (0..n2(d)? as usize).map(|k| d + 2 + k * 12).find(|p| n2(*p) == Some(0x0112)).and_then(|p| n2(p + 8));
            }
            i += 2 + len;
        }
        None
    };
    if b.starts_with(&[0xFF, 0xD8]) { find().filter(|n| (1..=8).contains(n)).unwrap_or(1) } else { 1 }
}
fn turn(r: Raw, how: u16) -> Raw {
    if how < 2 {
        return r;
    }
    let (w, h) = (r.w as usize, r.h as usize);
    let (nw, nh) = if how >= 5 { (h, w) } else { (w, h) };
    let mut o = vec![0; r.rgba.len()];
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match how {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let (d, s) = ((y * nw + x) * 4, (sy * w + sx) * 4);
            o[d..d + 4].copy_from_slice(&r.rgba[s..s + 4]);
        }
    }
    Raw { w: nw as u32, h: nh as u32, rgba: o }
}

/// A picture from the computer. `z`: how large one without a size of its own is made.
fn load(file: &Path, z: u32) -> Option<Raw> {
    if std::fs::metadata(file).ok()?.len() > 200 << 20 {
        return None;
    }
    let b = std::fs::read(file).ok()?;
    let r = std::panic::catch_unwind(|| unpack(&b, z)).ok()??;
    Some(turn(r, turned(&b)))
}

/// The middle of a picture as the icon of a site: a `data:` address that home.json has room for.
pub fn square(file: &Path) -> Option<String> {
    let r = load(file, 96)?;
    [96, 80, 64, 48, 32].into_iter().find_map(|z| {
        let mut p = crate::paint::picture(&r.rgba, r.w, r.h, z, z, true)?;
        p.data_mut().chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
        let u = format!("data:image/png;base64,{}", crate::webstore::base64(&p.encode_png().ok()?));
        (u.len() < 29_000).then_some(u)
    })
}

/// A wallpaper from a file, no larger than the screen needs: the `data:` address for wallpaper.txt.
pub fn new_wallpaper(file: &Path, screen: (u32, u32), bg: crate::paint::Rgb) -> Option<String> {
    let r = load(file, screen.0.max(screen.1).clamp(640, 3840))?;
    let (sw, sh) = (screen.0.max(640) as f64, screen.1.max(480) as f64);
    let z = (sw / r.w as f64).max(sh / r.h as f64).min((2560.0 * 1600.0 / (r.w as f64 * r.h as f64)).sqrt()).min(1.0);
    let (w, h) = (((r.w as f64 * z).round() as u32).max(1), ((r.h as f64 * z).round() as u32).max(1));
    // blue first, and what is seen through is the colour behind
    let mut p = crate::paint::picture(&r.rgba, r.w, r.h, w, h, true)?;
    for c in p.data_mut().chunks_exact_mut(4) {
        let left = 255 - c[3] as u32;
        for (v, b) in c.iter_mut().zip([bg.2, bg.1, bg.0]) {
            *v = (*v as u32 + (b as u32 * left + 127) / 255).min(255) as u8;
        }
    }
    [90u8, 80, 70, 55, 40].into_iter().find_map(|q| {
        let mut j = Vec::new();
        jpeg_encoder::Encoder::new(&mut j, q).encode(p.data(), w as u16, h as u16, jpeg_encoder::ColorType::Bgra).ok()?;
        let u = format!("data:image/jpeg;base64,{}", crate::webstore::base64(&j));
        (u.len() < 2_900_000).then_some(u)
    })
}

/// The still picture of the wallpaper, from the file that holds it as a `data:` address.
pub fn wallpaper(file: &Path) -> Option<Raw> {
    let s = std::fs::read_to_string(file).ok().filter(|s| crate::homepage::is_wallpaper(s))?;
    let b = crate::webstore::unbase64(s.split_once(";base64,")?.1)?;
    std::panic::catch_unwind(|| unpack(&b, 1000)).ok()?
}
