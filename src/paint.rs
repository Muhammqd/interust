//! Drawing for the parts of the window that are not web pages. Shapes come from tiny-skia, text from
//! Windows (DirectWrite, the same as in Edge), so every language and the right-to-left ones look as
//! they do elsewhere. A picture is made only while a window is being painted; nothing stays in memory.

use std::cell::RefCell;
use std::collections::HashMap;

use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, Paint, PathBuilder, Pattern, Pixmap, PixmapMut, PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, StrokeDash, Transform,
};
use windows::core::{implement, w, IUnknown, IUnknownImpl, Interface, Result, HSTRING};
use windows::Win32::Foundation::{BOOL, COLORREF, E_NOTIMPL, HWND, RECT};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;

pub type Rgb = (u8, u8, u8);

/// In real pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// Do the two lie over each other somewhere?
    pub fn meets(&self, o: R) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// The smallest one around both.
    pub fn join(&self, o: R) -> R {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        R::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn moved(&self, dx: f32, dy: f32) -> R {
        R::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn inset(&self, d: f32) -> R {
        R::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn rect(&self) -> RECT {
        RECT { left: self.x.floor() as i32, top: self.y.floor() as i32, right: self.right().ceil() as i32, bottom: self.bottom().ceil() as i32 }
    }
}

pub fn hex(s: &str) -> Option<Rgb> {
    let s = s.strip_prefix('#').filter(|s| s.len() == 6 && s.is_ascii())?;
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some((p(0)?, p(2)?, p(4)?))
}
pub fn colorref(c: Rgb) -> COLORREF {
    COLORREF(c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16)
}
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}
/// The bitmap wants blue first, tiny-skia writes red first: so red and blue trade places here.
fn col(c: Rgb, a: f32) -> Color {
    Color::from_rgba8(c.2, c.1, c.0, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

// ------------------------------------------------------------------ text

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub weight: i32,
    pub italic: bool,
    pub align: Align,
    /// more or less room between letters, in pixels
    pub space: f32,
    pub wrap: bool,
}
pub fn style(size: f32) -> Style {
    Style { size, weight: 400, italic: false, align: Align::Left, space: 0.0, wrap: false }
}
impl Style {
    pub fn bold(mut self) -> Style {
        self.weight = 700;
        self
    }
    pub fn semi(mut self) -> Style {
        self.weight = 600;
        self
    }
    pub fn center(mut self) -> Style {
        self.align = Align::Center;
        self
    }
    pub fn right(mut self) -> Style {
        self.align = Align::Right;
        self
    }
    pub fn italic(mut self) -> Style {
        self.italic = true;
        self
    }
    pub fn space(mut self, s: f32) -> Style {
        self.space = s;
        self
    }
    pub fn wrap(mut self) -> Style {
        self.wrap = true;
        self
    }
}

struct Dw {
    f: IDWriteFactory,
    formats: RefCell<HashMap<(u32, i32, bool), IDWriteTextFormat>>,
    params: Option<IDWriteRenderingParams>,
    /// where text is put on; small while nothing is painted
    to: RefCell<Option<IDWriteBitmapRenderTarget>>,
}
thread_local! {
    static DW: Option<Dw> = Dw::new().ok();
}
impl Dw {
    fn new() -> Result<Dw> {
        unsafe {
            let f: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let params = f.CreateRenderingParams().ok();
            Ok(Dw { f, formats: Default::default(), params, to: RefCell::new(None) })
        }
    }
    fn layout(&self, s: &str, st: Style, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let key = ((st.size * 8.0) as u32, st.weight, st.italic);
        let old = self.formats.borrow().get(&key).cloned();
        let fmt = match old {
            Some(f) => f,
            None => unsafe {
                let f = self.f.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT(st.weight),
                    if st.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL },
                    DWRITE_FONT_STRETCH_NORMAL,
                    st.size,
                    w!("en-us"),
                )?;
                self.formats.borrow_mut().insert(key, f.clone());
                f
            },
        };
        let t: Vec<u16> = s.encode_utf16().take(4000).collect();
        unsafe {
            let l = self.f.CreateTextLayout(&t, &fmt, w.max(1.0), h.max(1.0))?;
            l.SetTextAlignment(match st.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if st.wrap {
                // also in the middle of a word that is longer than the line, as in the name of a folder
                let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
            } else {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                if let Ok(sign) = self.f.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
                }
            }
            if st.space != 0.0 {
                if let Ok(l1) = l.cast::<IDWriteTextLayout1>() {
                    let _ = l1.SetCharacterSpacing(0.0, st.space, 0.0, DWRITE_TEXT_RANGE { startPosition: 0, length: t.len() as u32 });
                }
            }
            Ok(l)
        }
    }
}

/// How wide and high the text will be.
pub fn measure(s: &str, st: Style, max: f32) -> (f32, f32) {
    DW.with(|d| {
        let m = d.as_ref().and_then(|d| {
            let l = d.layout(s, st, max, 10000.0).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { l.GetMetrics(&mut m).ok()? };
            Some((m.widthIncludingTrailingWhitespace.ceil(), m.height))
        });
        m.unwrap_or((s.chars().count() as f32 * st.size * 0.55, st.size * 1.3))
    })
}
pub fn width(s: &str, st: Style) -> f32 {
    measure(s, st, 100_000.0).0
}

/// Puts the letters of a layout on the picture, emoji in their colours.
#[implement(IDWriteTextRenderer)]
struct Pen {
    to: IDWriteBitmapRenderTarget,
    params: IDWriteRenderingParams,
    f2: Option<IDWriteFactory2>,
    color: Rgb,
}
impl IDWritePixelSnapping_Impl for Pen_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(&self, _: *const core::ffi::c_void, m: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *m = DWRITE_MATRIX { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0 } };
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}
impl IDWriteTextRenderer_Impl for Pen_Impl {
    fn DrawGlyphRun(&self, _: *const core::ffi::c_void, x: f32, y: f32, mode: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, desc: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Option<&IUnknown>) -> Result<()> {
        unsafe {
            if let Some(f2) = &self.f2 {
                if let Ok(layers) = f2.TranslateColorGlyphRun(x, y, run, Some(desc), mode, None, 0) {
                    let mut any = false;
                    while layers.MoveNext().is_ok_and(|b| b.as_bool()) {
                        let r = &*layers.GetCurrentRun()?;
                        let c = if r.paletteIndex == 0xFFFF { self.color } else { ((r.runColor.r * 255.0) as u8, (r.runColor.g * 255.0) as u8, (r.runColor.b * 255.0) as u8) };
                        self.to.DrawGlyphRun(r.baselineOriginX, r.baselineOriginY, mode, &r.glyphRun, &self.params, colorref(c), None)?;
                        any = true;
                    }
                    if any {
                        return Ok(());
                    }
                }
            }
            self.to.DrawGlyphRun(x, y, mode, run, &self.params, colorref(self.color), None)
        }
    }
    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Option<&IUnknown>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Option<&IUnknown>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn DrawInlineObject(&self, c: *const core::ffi::c_void, x: f32, y: f32, o: Option<&IDWriteInlineObject>, side: BOOL, rtl: BOOL, e: Option<&IUnknown>) -> Result<()> {
        // the three dots of a shortened text
        match o {
            Some(o) => unsafe { o.Draw(Some(c), &self.to_object().to_interface::<IDWriteTextRenderer>(), x, y, side, rtl, e) },
            None => Ok(()),
        }
    }
}

// ------------------------------------------------------------------ shapes

enum Late {
    Text(String, R, Style, Rgb),
}

/// The part `area` of a window, being painted.
pub struct Canvas {
    area: RECT,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    late: Vec<Late>,
}

impl Canvas {
    pub fn new(area: RECT, back: Rgb) -> Option<Canvas> {
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        if w <= 0 || h <= 0 || w > 20000 || h > 20000 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bmp);
            let mut c = Canvas { area, dc, bmp, old, bits: bits as *mut u8, late: Vec::new() };
            c.map().fill(col(back, 1.0));
            Some(c)
        }
    }
    fn size(&self) -> (u32, u32) {
        ((self.area.right - self.area.left) as u32, (self.area.bottom - self.area.top) as u32)
    }
    fn map(&mut self) -> PixmapMut<'_> {
        let (w, h) = self.size();
        // the bitmap has exactly this many bytes and lives as long as the canvas
        let b = unsafe { std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize) };
        PixmapMut::from_bytes(b, w, h).unwrap()
    }
    fn shift(&self) -> Transform {
        Transform::from_translate(-self.area.left as f32, -self.area.top as f32)
    }
    pub fn sees(&self, r: R) -> bool {
        r.right() > self.area.left as f32 && r.x < self.area.right as f32 && r.bottom() > self.area.top as f32 && r.y < self.area.bottom as f32
    }
    /// `r`: the four corners, from the top left clockwise.
    pub fn round4(&mut self, b: R, r: [f32; 4], c: Rgb, a: f32) {
        if b.w <= 0.0 || b.h <= 0.0 || !self.sees(b) {
            return;
        }
        let Some(p) = round_path(b, r) else { return };
        let mut q = Paint { anti_alias: true, ..Default::default() };
        q.set_color(col(c, a));
        let t = self.shift();
        self.map().fill_path(&p, &q, FillRule::Winding, t, None);
    }
    pub fn round(&mut self, b: R, r: f32, c: Rgb) {
        self.round4(b, [r; 4], c, 1.0)
    }
    pub fn fill(&mut self, b: R, c: Rgb) {
        self.round4(R::new(b.x.round(), b.y.round(), b.w.round(), b.h.round()), [0.0; 4], c, 1.0)
    }
    /// A line of width `w` just inside the edge.
    pub fn frame(&mut self, b: R, r: f32, w: f32, c: Rgb, dash: Option<f32>) {
        if !self.sees(b) {
            return;
        }
        let Some(p) = round_path(b.inset(w / 2.0), [(r - w / 2.0).max(0.0); 4]) else { return };
        let mut q = Paint { anti_alias: true, ..Default::default() };
        q.set_color(col(c, 1.0));
        let s = Stroke { width: w, dash: dash.and_then(|d| StrokeDash::new(vec![d, d], 0.0)), ..Default::default() };
        let t = self.shift();
        self.map().stroke_path(&p, &q, &s, t, None);
    }
    /// An icon: `d` as in an SVG of 24 x 24. `line`: its width when it is drawn with a line.
    pub fn icon(&mut self, d: &str, b: R, c: Rgb, line: Option<f32>) {
        let Some(p) = svg_path(d) else { return };
        let mut q = Paint { anti_alias: true, ..Default::default() };
        q.set_color(col(c, 1.0));
        let t = Transform::from_scale(b.w / 24.0, b.h / 24.0).post_translate(b.x, b.y).post_concat(self.shift());
        match line {
            Some(w) => self.map().stroke_path(&p, &q, &Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, t, None),
            None => self.map().fill_path(&p, &q, FillRule::Winding, t, None),
        }
    }
    /// Soft lights over the whole ground, each strongest in its middle (x, y) and gone at its radius (rx, ry).
    /// Worked out finer than the screen can show and rounded up or down at random, so that no rings are seen.
    pub fn lights(&mut self, base: Rgb, l: &[(f32, f32, f32, f32, Rgb, f32)]) {
        let (w, h) = self.size();
        let (left, top) = (self.area.left, self.area.top);
        let bits = unsafe { std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize) };
        // how strong it is, by the square of the distance
        let fall: Vec<f32> = (0..=1024).map(|i| (1.0 + (std::f32::consts::PI * (i as f32 / 1024.0).sqrt()).cos()) / 2.0).collect();
        for y in 0..h {
            let py = (y as i32 + top) as f32 + 0.5;
            let row: Vec<_> = l.iter().map(|g| (g, ((py - g.1) / g.3).powi(2))).filter(|(_, d)| *d < 1.0).collect();
            for x in 0..w {
                let px = (x as i32 + left) as f32 + 0.5;
                let mut c = [base.2 as f32, base.1 as f32, base.0 as f32];
                for (g, dy) in &row {
                    let d = ((px - g.0) / g.2).powi(2) + dy;
                    if d < 1.0 {
                        let k = g.5 * fall[(d * 1024.0) as usize];
                        for (v, t) in c.iter_mut().zip([g.4 .2, g.4 .1, g.4 .0]) {
                            *v += (t as f32 - *v) * k;
                        }
                    }
                }
                // always the same at the same place, or a part that is painted anew would stand out
                let n = ((x as i32 + left) as u32).wrapping_mul(0x9E37_79B1) ^ ((y as i32 + top) as u32).wrapping_mul(0x85EB_CA77);
                let n = (n ^ (n >> 15)).wrapping_mul(0xC2B2_AE3D);
                let n = ((n >> 16) & 0xFF) as f32 / 256.0;
                let o = &mut bits[((y * w + x) * 4) as usize..][..4];
                for (o, v) in o.iter_mut().zip(c) {
                    *o = (v + n) as u8;
                }
                o[3] = 255;
            }
        }
    }
    /// A soft light: strongest in the middle, gone at the radius (`rx`, `ry`).
    pub fn glow(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: Rgb, a: f32) {
        if rx < 1.0 || ry < 1.0 {
            return;
        }
        let stops = (0..=16).map(|i| {
            let t = i as f32 / 16.0;
            GradientStop::new(t, Color::from_rgba(c.2 as f32 / 255.0, c.1 as f32 / 255.0, c.0 as f32 / 255.0, a * (1.0 + (std::f32::consts::PI * t).cos()) / 2.0).unwrap_or(Color::TRANSPARENT))
        });
        let t = Transform::from_scale(rx, ry).post_translate(x, y).post_concat(self.shift());
        let Some(shader) = RadialGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(0.0, 0.0), 1.0, stops.collect(), SpreadMode::Pad, t) else { return };
        let (w, h) = self.size();
        let q = Paint { shader, ..Default::default() };
        if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, w as f32, h as f32) {
            self.map().fill_rect(r, &q, Transform::identity(), None);
        }
    }
    /// A picture made by `picture` below (blue first), at its own size.
    pub fn image(&mut self, p: &Pixmap, x: f32, y: f32, round: f32) {
        let b = R::new(x, y, p.width() as f32, p.height() as f32);
        if !self.sees(b) {
            return;
        }
        let t = self.shift();
        if round <= 0.0 {
            self.map().draw_pixmap(0, 0, p.as_ref(), &PixmapPaint::default(), Transform::from_translate(x.round(), y.round()).post_concat(t), None);
            return;
        }
        if let Some(path) = round_path(b, [round; 4]) {
            let q = Paint { anti_alias: true, shader: Pattern::new(p.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::from_translate(x, y)), ..Default::default() };
            // (`t` moves the picture along with the shape)
            self.map().fill_path(&path, &q, FillRule::Winding, t, None);
        }
    }
    /// Something is about to be painted here: text that is already here has to end up below it.
    pub fn above(&mut self, r: R) {
        if self.late.iter().any(|Late::Text(_, b, ..)| b.meets(r)) && self.words() {
            // Windows leaves the fourth byte empty, the shapes need it
            let (w, h) = self.size();
            unsafe {
                let _ = GdiFlush();
                for p in std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize).chunks_exact_mut(4) {
                    p[3] = 255;
                }
            }
        }
    }
    /// Text is put on last, above all shapes (but see `above`).
    pub fn text(&mut self, s: &str, b: R, st: Style, c: Rgb) {
        if !s.is_empty() && b.w > 0.0 && self.sees(R::new(b.x - 4.0, b.y - 4.0, b.w + 8.0, b.h + 8.0)) {
            self.late.push(Late::Text(s.to_string(), b, st, c));
        }
    }
    /// Puts the text that has come together on the picture.
    fn words(&mut self) -> bool {
        let (w, h) = self.size();
        let (w, h) = (w as i32, h as i32);
        let (left, top) = (self.area.left, self.area.top);
        let late = std::mem::take(&mut self.late);
        !late.is_empty()
            && DW.with(|d| {
                let Some(d) = d else { return false };
                let r = || -> Result<()> {
                    unsafe {
                        let old = d.to.borrow_mut().take();
                        let brt = match old {
                            Some(b) => {
                                b.Resize(w as u32, h as u32)?;
                                b
                            }
                            None => d.f.GetGdiInterop()?.CreateBitmapRenderTarget(self.dc, w as u32, h as u32)?,
                        };
                        brt.SetPixelsPerDip(1.0)?;
                        let dc = brt.GetMemoryDC();
                        BitBlt(dc, 0, 0, w, h, self.dc, 0, 0, SRCCOPY)?;
                        let params = d.params.clone().map_or_else(|| d.f.CreateRenderingParams(), Ok)?;
                        let f2 = d.f.cast::<IDWriteFactory2>().ok();
                        for Late::Text(s, b, st, color) in &late {
                            let Ok(l) = d.layout(s, *st, b.w, b.h) else { continue };
                            let pen: IDWriteTextRenderer = Pen { to: brt.clone(), params: params.clone(), f2: f2.clone(), color: *color }.into();
                            // (at whole points, or a part that is painted anew could have its letters one point beside)
                            let _ = l.Draw(None, &pen, b.x.round() - left as f32, b.y.round() - top as f32);
                        }
                        let r = BitBlt(self.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY);
                        let _ = brt.Resize(8, 8);
                        *d.to.borrow_mut() = Some(brt);
                        r
                    }
                };
                r().is_ok()
            })
    }
    /// To the window.
    pub fn show(mut self, to: HDC) {
        self.words();
        let (w, h) = self.size();
        unsafe {
            let _ = BitBlt(to, self.area.left, self.area.top, w as i32, h as i32, self.dc, 0, 0, SRCCOPY);
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

/// What `f` paints over a film, without the film: painted once on black and once on white, which tells for
/// every point how much of the ground is seen through it.
pub fn over(area: RECT, f: impl Fn(&mut Canvas)) -> Option<crate::film::Over> {
    let on = |back: Rgb| -> Option<Vec<u8>> {
        let mut c = Canvas::new(area, back)?;
        f(&mut c);
        // a second picture of the same size takes the place of the window
        let to = Canvas::new(area, back)?;
        unsafe {
            let _ = SetViewportOrgEx(to.dc, -area.left, -area.top, None);
            c.show(to.dc);
            let _ = GdiFlush();
            let (w, h) = to.size();
            Some(std::slice::from_raw_parts(to.bits, (w * h * 4) as usize).to_vec())
        }
    };
    let (own, mut through) = (on((0, 0, 0))?, on((255, 255, 255))?);
    for (t, o) in through.iter_mut().zip(&own) {
        *t = t.saturating_sub(*o);
    }
    let (w, h) = ((area.right - area.left) as usize, (area.bottom - area.top) as usize);
    Some(crate::film::Over { x: area.left as usize, y: area.top as usize, w, h, own, through })
}

/// A picture of the film to the window.
pub fn film(to: HDC, s: &crate::film::Shown) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: s.w as i32, biHeight: -(s.h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    unsafe {
        SetDIBitsToDevice(to, 0, 0, s.w as u32, s.h as u32, 0, 0, 0, s.h as u32, s.px.as_ptr() as *const _, &info, DIB_RGB_COLORS);
    }
}

/// Paints what Windows asks for, and nothing else.
pub fn painting(h: HWND, back: Rgb, f: impl FnOnce(&mut Canvas)) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        if let Some(mut c) = Canvas::new(p.rcPaint, back) {
            f(&mut c);
            c.show(dc);
        }
        let _ = EndPaint(h, &p);
    }
}

fn round_path(b: R, r: [f32; 4]) -> Option<tiny_skia::Path> {
    if b.w <= 0.0 || b.h <= 0.0 {
        return None;
    }
    let most = (b.w.min(b.h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = r.map(|r| r.clamp(0.0, most));
    const K: f32 = 0.447_715;
    let (x0, y0, x1, y1) = (b.x, b.y, b.right(), b.bottom());
    let mut p = PathBuilder::new();
    p.move_to(x0 + tl, y0);
    p.line_to(x1 - tr, y0);
    p.cubic_to(x1 - tr * K, y0, x1, y0 + tr * K, x1, y0 + tr);
    p.line_to(x1, y1 - br);
    p.cubic_to(x1, y1 - br * K, x1 - br * K, y1, x1 - br, y1);
    p.line_to(x0 + bl, y1);
    p.cubic_to(x0 + bl * K, y1, x0, y1 - bl * K, x0, y1 - bl);
    p.line_to(x0, y0 + tl);
    p.cubic_to(x0, y0 + tl * K, x0 + tl * K, y0, x0 + tl, y0);
    p.close();
    p.finish()
}

/// The path language of SVG, as far as the icons use it (all but arcs).
fn svg_path(d: &str) -> Option<tiny_skia::Path> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut p = PathBuilder::new();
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
                p.close();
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
                p.move_to(x, y);
                cmd = if rel { b'l' } else { b'L' };
            }
            b'l' => {
                (x, y) = (ox + num(&mut i)?, oy + num(&mut i)?);
                p.line_to(x, y);
            }
            b'h' => {
                x = ox + num(&mut i)?;
                p.line_to(x, y);
            }
            b'v' => {
                y = oy + num(&mut i)?;
                p.line_to(x, y);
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
                p.cubic_to(x1, y1, cx, cy, x, y);
                last = b'c';
                continue;
            }
            _ => return None,
        }
        last = b' ';
    }
    p.finish()
}

/// Turns red, green, blue, alpha (not multiplied) into a picture for `Canvas::image`, `w` x `h` large.
pub fn picture(rgba: &[u8], sw: u32, sh: u32, w: u32, h: u32, cover: bool) -> Option<Pixmap> {
    if sw == 0 || sh == 0 || w == 0 || h == 0 || rgba.len() < (sw as usize) * (sh as usize) * 4 {
        return None;
    }
    let (kx, ky) = (w as f32 / sw as f32, h as f32 / sh as f32);
    let k = if cover { kx.max(ky) } else { kx.min(ky) };
    // the piece of the picture that is seen, and where it goes
    let (dw, dh) = ((sw as f32 * k).min(w as f32), (sh as f32 * k).min(h as f32));
    let (x0, y0) = ((w as f32 - sw as f32 * k) / 2.0, (h as f32 - sh as f32 * k) / 2.0);
    let _ = (dw, dh);
    let mut out = Pixmap::new(w, h)?;
    let o = out.data_mut();
    // every pixel is the mean of the pixels it covers, so nothing flickers or gets jagged
    let span = |d: u32, off: f32, n: u32| -> (f32, f32) {
        let (a, b) = ((d as f32 - off) / k, (d as f32 + 1.0 - off) / k);
        let (a, b) = if b - a < 1.0 { let m = (a + b) / 2.0; (m - 0.5, m + 0.5) } else { (a, b) };
        (a.clamp(0.0, n as f32), b.clamp(0.0, n as f32))
    };
    let weights = |off: f32, len: u32, n: u32| -> Vec<Vec<(usize, f32)>> {
        (0..len)
            .map(|d| {
                let (inside_a, inside_b) = ((d as f32 + 0.5 - off) / k, n as f32);
                if inside_a < 0.0 || inside_a >= inside_b {
                    return Vec::new();
                }
                let (a, b) = span(d, off, n);
                let (i, j) = (a.floor() as usize, (b.ceil() as usize).min(n as usize));
                (i..j).map(|s| (s, (b.min(s as f32 + 1.0) - a.max(s as f32)).max(0.0))).filter(|x| x.1 > 0.0).collect()
            })
            .collect()
    };
    let (wx, wy) = (weights(x0, w, sw), weights(y0, h, sh));
    let mut row = vec![0f32; w as usize * 4];
    for (dy, ws) in wy.iter().enumerate() {
        row.iter_mut().for_each(|v| *v = 0.0);
        let all: f32 = ws.iter().map(|x| x.1).sum();
        if all <= 0.0 {
            continue;
        }
        for (sy, wt) in ws {
            let line = &rgba[sy * sw as usize * 4..(sy + 1) * sw as usize * 4];
            for (dx, xs) in wx.iter().enumerate() {
                let sum: f32 = xs.iter().map(|x| x.1).sum();
                if sum <= 0.0 {
                    continue;
                }
                let mut v = [0f32; 4];
                for (sx, f) in xs {
                    let p = &line[sx * 4..sx * 4 + 4];
                    let a = p[3] as f32 * f;
                    v[0] += p[0] as f32 * a;
                    v[1] += p[1] as f32 * a;
                    v[2] += p[2] as f32 * a;
                    v[3] += a;
                }
                let r = &mut row[dx * 4..dx * 4 + 4];
                let m = wt / all / sum;
                r[0] += v[2] * m / 255.0;
                r[1] += v[1] * m / 255.0;
                r[2] += v[0] * m / 255.0;
                r[3] += v[3] * m;
            }
        }
        for (dst, v) in o[dy * w as usize * 4..(dy + 1) * w as usize * 4].iter_mut().zip(&row) {
            *dst = (v + 0.5) as u8;
        }
        for p in o[dy * w as usize * 4..(dy + 1) * w as usize * 4].chunks_exact_mut(4) {
            let a = p[3];
            p[0] = p[0].min(a);
            p[1] = p[1].min(a);
            p[2] = p[2].min(a);
        }
    }
    Some(out)
}

/// A Windows font for the text boxes.
pub fn font(px: f32) -> HFONT {
    font_of("Segoe UI", px)
}
pub fn font_of(name: &str, px: f32) -> HFONT {
    unsafe {
        let mut f = LOGFONTW { lfHeight: -(px.round() as i32), lfWeight: 400, lfCharSet: DEFAULT_CHARSET, lfQuality: CLEARTYPE_QUALITY, ..Default::default() };
        for (d, s) in f.lfFaceName.iter_mut().zip(HSTRING::from(name).as_wide()) {
            *d = *s;
        }
        CreateFontIndirectW(&f)
    }
}
