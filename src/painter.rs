//! Drawing primitives on top of tiny-skia, plus a glyph cache for fontdue text.
use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect as SkRect, Stroke, Transform};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn contains(&self, px: f32, py: f32) -> bool { px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h }
    pub fn inset(&self, d: f32) -> Self { Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0)) }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
}

/// Font search order; the first file that exists is used.
const FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf", "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf", "/System/Library/Fonts/Helvetica.ttc",
];

pub struct Fonts { font: Font, cache: HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)> }

impl Fonts {
    pub fn load() -> Self {
        let data = std::env::var("PIXELQT_FONT").ok().into_iter().chain(FONT_PATHS.iter().map(|s| s.to_string()))
            .find_map(|p| std::fs::read(p).ok())
            .expect("pixelqt: no usable font found; set PIXELQT_FONT to a .ttf file");
        Self { font: Font::from_bytes(data, FontSettings::default()).expect("pixelqt: bad font"), cache: HashMap::new() }
    }
    fn glyph(&mut self, c: char, size: f32) -> &(fontdue::Metrics, Vec<u8>) {
        let font = &self.font;
        self.cache.entry((c, size.to_bits())).or_insert_with(|| font.rasterize(c, size))
    }
    pub fn text_width(&mut self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.glyph(c, size).0.advance_width).sum()
    }
    pub fn line_metrics(&self, size: f32) -> (f32, f32) {
        let m = self.font.horizontal_line_metrics(size).unwrap();
        (m.ascent, m.ascent - m.descent)
    }
}

pub struct Painter<'a> { pub pixmap: &'a mut Pixmap, pub fonts: &'a mut Fonts, clip: Option<Rect> }

impl<'a> Painter<'a> {
    pub fn new(pixmap: &'a mut Pixmap, fonts: &'a mut Fonts) -> Self { Self { pixmap, fonts, clip: None } }

    /// Restrict drawing to `r` until `clip(None)`.
    pub fn clip(&mut self, r: Option<Rect>) { self.clip = r; }

    fn clipped(&self, r: Rect) -> Option<SkRect> {
        let r = match self.clip {
            Some(c) => {
                let x0 = r.x.max(c.x); let y0 = r.y.max(c.y);
                Rect::new(x0, y0, r.right().min(c.right()) - x0, r.bottom().min(c.bottom()) - y0)
            }
            None => r,
        };
        if r.w <= 0.0 || r.h <= 0.0 { return None; }
        SkRect::from_xywh(r.x, r.y, r.w, r.h)
    }

    pub fn fill_rect(&mut self, r: Rect, color: Color) {
        if let Some(sk) = self.clipped(r) {
            let mut p = Paint::default(); p.set_color(color);
            self.pixmap.fill_rect(sk, &p, Transform::identity(), None);
        }
    }

    pub fn stroke_rect(&mut self, r: Rect, color: Color) {
        if self.clipped(r).is_none() { return; }
        if let Some(sk) = SkRect::from_xywh(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0) {
            let mut p = Paint::default(); p.set_color(color);
            let path = PathBuilder::from_rect(sk);
            self.pixmap.stroke_path(&path, &p, &Stroke::default(), Transform::identity(), None);
        }
    }

    /// Draw `text` with its top-left at (x, y); returns the advance width.
    pub fn text(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color) -> f32 {
        let (ascent, _) = self.fonts.line_metrics(size);
        let clip = self.clip.unwrap_or(Rect::new(0.0, 0.0, self.pixmap.width() as f32, self.pixmap.height() as f32));
        let (pw, ph) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let [cr, cg, cb, _] = [color.red(), color.green(), color.blue(), color.alpha()];
        let mut pen = x;
        for ch in text.chars() {
            let (m, bitmap) = self.fonts.glyph(ch, size).clone();
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (y + ascent - m.height as f32 - m.ymin as f32).round() as i32;
            let data = self.pixmap.data_mut();
            for row in 0..m.height as i32 {
                for col in 0..m.width as i32 {
                    let (px, py) = (gx + col, gy + row);
                    if px < 0 || py < 0 || px >= pw || py >= ph { continue; }
                    if !clip.contains(px as f32, py as f32) { continue; }
                    let a = bitmap[(row * m.width as i32 + col) as usize] as f32 / 255.0 * color.alpha();
                    if a <= 0.0 { continue; }
                    let i = ((py * pw + px) * 4) as usize;
                    for (k, c) in [cr, cg, cb].iter().enumerate() {
                        let dst = data[i + k] as f32 / 255.0;
                        data[i + k] = ((c * a + dst * (1.0 - a)) * 255.0) as u8;
                    }
                    data[i + 3] = 255;
                }
            }
            pen += m.advance_width;
            if pen > clip.right() { break; }
        }
        pen - x
    }

    /// Text vertically centred in `r`, starting at r.x + pad.
    pub fn text_in(&mut self, r: Rect, pad: f32, text: &str, size: f32, color: Color) {
        let (_, h) = self.fonts.line_metrics(size);
        let old = self.clip;
        let c = self.clipped(r).map(|s| Rect::new(s.x(), s.y(), s.width(), s.height()));
        self.clip = c.or(Some(Rect::new(0.0, 0.0, 0.0, 0.0)));
        self.text(r.x + pad, r.y + (r.h - h) / 2.0, text, size, color);
        self.clip = old;
    }
}
