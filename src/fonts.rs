//! Embedded fonts (DejaVu, see fonts/LICENSE-DejaVu) and a glyph cache.
use fontdue::{Font, FontSettings, Metrics};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum FontId { #[default] Sans, Bold, Mono }

pub(crate) struct Fonts {
    fonts: [Font; 3],
    fallback: Vec<Font>,
    cache: HashMap<(FontId, char, u32), (Metrics, Vec<u8>, u8)>,
}

thread_local! { pub(crate) static FONTS: RefCell<Fonts> = RefCell::new(Fonts::load()); }

const SANS: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");
const MONO: &[u8] = include_bytes!("../fonts/DejaVuSansMono.ttf");

/// System fonts tried for characters DejaVu does not have (CJK, emoji, …).
const FALLBACKS: &[&str] = &[
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\seguisym.ttf", "C:\\Windows\\Fonts\\segoeui.ttf",
];

impl Fonts {
    fn load() -> Self {
        let f = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("pixelui: embedded font");
        let fallback = FALLBACKS.iter().filter_map(|p| std::fs::read(p).ok())
            .filter_map(|d| Font::from_bytes(d, FontSettings::default()).ok()).collect();
        Self { fonts: [f(SANS), f(BOLD), f(MONO)], fallback, cache: HashMap::new() }
    }
    fn font(&self, id: FontId) -> &Font { &self.fonts[id as usize] }
    /// (metrics, coverage bitmap, font index: 0 = main, 1.. = fallback)
    pub(crate) fn glyph(&mut self, id: FontId, c: char, size: f32) -> &(Metrics, Vec<u8>, u8) {
        let key = (id, c, size.to_bits());
        if !self.cache.contains_key(&key) {
            let main = self.font(id);
            let g = if main.lookup_glyph_index(c) != 0 || c.is_control() || c == ' ' {
                let (m, b) = main.rasterize(c, size); (m, b, 0)
            } else if let Some((i, fb)) = self.fallback.iter().enumerate().find(|(_, f)| f.lookup_glyph_index(c) != 0) {
                let (m, b) = fb.rasterize(c, size); (m, b, i as u8 + 1)
            } else { let (m, b) = main.rasterize(c, size); (m, b, 0) };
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
