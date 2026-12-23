//! Embedded fonts (Inter and DejaVu, see fonts/LICENSE-*) and a glyph cache.
use fontdue::{Font, FontSettings, Metrics};
use std::{cell::RefCell, collections::HashMap, hash::{BuildHasherDefault, Hasher}, sync::mpsc};

/// Small, fast hash for the glyph cache (looked up for every character drawn or measured).
#[derive(Default)]
pub(crate) struct FastHash(u64);
impl Hasher for FastHash {
    fn finish(&self) -> u64 { self.0 ^ (self.0 >> 32) }
    fn write(&mut self, b: &[u8]) { for x in b { self.write_u64(*x as u64); } }
    fn write_u32(&mut self, v: u32) { self.write_u64(v as u64); }
    fn write_usize(&mut self, v: usize) { self.write_u64(v as u64); }
    fn write_isize(&mut self, v: isize) { self.write_u64(v as u64); }
    fn write_u64(&mut self, v: u64) { self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95); }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum FontId { #[default] Sans, Bold, Mono }

type Key = (FontId, char, u32);
type Glyph = (Metrics, Vec<u8>);

pub(crate) struct Fonts {
    /// Parsed on first use; Bold and Mono are often not needed at startup.
    fonts: [std::cell::OnceCell<Font>; 4],
    fallback: Vec<Font>,
    /// None: not needed yet. Fonts arrive here from the loader thread.
    loader: Option<mpsc::Receiver<Font>>,
    fallback_started: bool,
    /// Drawn as a box because the fallback fonts are still loading.
    missing: Vec<Key>,
    cache: HashMap<Key, Glyph, BuildHasherDefault<FastHash>>,
}

thread_local! { pub(crate) static FONTS: RefCell<Fonts> = RefCell::new(Fonts::load()); }

const SANS: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.ttf");
/// Has many symbols (arrows, shapes) that Inter lacks.
const SYMBOLS: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
const MONO: &[u8] = include_bytes!("../fonts/DejaVuSansMono.ttf");

/// System fonts tried for characters DejaVu does not have (CJK, emoji, …).
const FALLBACKS: &[&str] = &[
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\seguisym.ttf", "C:\\Windows\\Fonts\\segoeui.ttf",
];

impl Fonts {
    fn load() -> Self {
        Self { fonts: Default::default(), fallback: Vec::new(), loader: None, fallback_started: false, missing: Vec::new(), cache: HashMap::default() }
    }
    fn font(&self, id: FontId) -> &Font {
        self.fonts[id as usize].get_or_init(|| Font::from_bytes([SANS, BOLD, MONO][id as usize], FontSettings::default()).expect("pixelui: embedded font"))
    }
    fn symbols(&self) -> &Font { self.fonts[3].get_or_init(|| Font::from_bytes(SYMBOLS, FontSettings::default()).expect("pixelui: embedded font")) }
    /// The fallback fonts are tens of MB (CJK) and take long to parse: only when a character needs them, on a thread.
    fn start_fallback(&mut self) {
        if std::mem::replace(&mut self.fallback_started, true) { return; }
        let (tx, rx) = mpsc::channel();
        self.loader = Some(rx);
        std::thread::spawn(move || for p in FALLBACKS {
            if let Some(f) = std::fs::read(p).ok().and_then(|d| Font::from_bytes(d, FontSettings::default()).ok()) && tx.send(f).is_err() { return; }
        });
    }
    /// (metrics, coverage bitmap)
    pub(crate) fn glyph(&mut self, id: FontId, c: char, size: f32) -> &Glyph {
        // the rasterizer writes outside its memory at absurd sizes
        let size = if size > 0.0 { size.min(1000.0) } else { 0.0 };
        let key = (id, c, size.to_bits());
        if !self.cache.contains_key(&key) {
            let main = self.font(id);
            let g = if main.lookup_glyph_index(c) != 0 || c.is_control() || c == ' ' { main.rasterize(c, size) }
                else if self.symbols().lookup_glyph_index(c) != 0 { self.symbols().rasterize(c, size) }
                else if let Some(fb) = self.fallback.iter().find(|f| f.lookup_glyph_index(c) != 0) { fb.rasterize(c, size) }
                else {
                    let g = main.rasterize(c, size);
                    self.start_fallback();
                    if self.loader.is_some() { self.missing.push(key); }
                    g
                };
            self.cache.insert(key, g);
        }
        &self.cache[&key]
    }
    pub(crate) fn advance(&mut self, id: FontId, c: char, size: f32) -> f32 {
        if c == '\t' { return self.glyph(id, ' ', size).0.advance_width * 4.0; }
        self.glyph(id, c, size).0.advance_width
    }
    pub(crate) fn width(&mut self, id: FontId, s: &str, size: f32) -> f32 { s.chars().map(|c| self.advance(id, c, size)).sum() }
    /// (ascent, line height)
    pub(crate) fn line(&self, id: FontId, size: f32) -> (f32, f32) {
        let m = self.font(id).horizontal_line_metrics(size).unwrap();
        (m.ascent, m.ascent - m.descent)
    }
}

/// Take over fallback fonts that finished loading: (still loading, characters were waiting for one that arrived).
pub(crate) fn poll_fallback() -> (bool, bool) {
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        let mut got = false;
        loop {
            match f.loader.as_ref().map(|r| r.try_recv()) {
                Some(Ok(font)) => { f.fallback.push(font); got = true; }
                Some(Err(mpsc::TryRecvError::Disconnected)) => { f.loader = None; break; }
                _ => break,
            }
        }
        let arrived = got && !f.missing.is_empty();
        if arrived { for k in std::mem::take(&mut f.missing) { f.cache.remove(&k); } }
        (f.loader.is_some(), arrived)
    })
}
pub(crate) fn fallback_loading() -> bool { FONTS.with(|f| f.borrow().loader.is_some()) }

/// Width of `s` in logical pixels.
pub fn text_width(font: FontId, size: f32, s: &str) -> f32 { FONTS.with(|f| f.borrow_mut().width(font, s, size)) }
/// Line height in logical pixels.
pub fn line_height(font: FontId, size: f32) -> f32 { FONTS.with(|f| f.borrow().line(font, size).1) }
/// Index of the character boundary closest to x (for hit testing in text).
pub fn char_at_x(font: FontId, size: f32, s: &str, x: f32) -> usize {
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        let mut pos = 0.0;
        for (i, c) in s.chars().enumerate() {
            let a = f.advance(font, c, size);
            if x < pos + a / 2.0 { return i; }
            pos += a;
        }
        s.chars().count()
    })
}
/// Shorten `s` with "…" so it fits in `w`.
pub fn elide(font: FontId, size: f32, s: &str, w: f32) -> String {
    if text_width(font, size, s) <= w { return s.to_string(); }
    let ell = text_width(font, size, "…");
    let mut out = String::new(); let mut cur = 0.0;
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        for c in s.chars() { let a = f.advance(font, c, size); if cur + a + ell > w { break; } cur += a; out.push(c); }
    });
    out + "…"
}
