//! Basic geometry and colour types.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

/// A length for [`Rect::split_h`] / [`Rect::split_v`].
#[derive(Clone, Copy, Debug)]
pub enum Len { Px(f32), Fill(f32) }

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w: w.max(0.0), h: h.max(0.0) } }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn center(&self) -> (f32, f32) { (self.x + self.w / 2.0, self.y + self.h / 2.0) }
    pub fn contains(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn is_empty(&self) -> bool { self.w <= 0.0 || self.h <= 0.0 }
    pub fn shrink(&self, d: f32) -> Self { Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d) }
    pub fn shrink2(&self, dx: f32, dy: f32) -> Self { Self::new(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy) }
    pub fn expand(&self, d: f32) -> Self { Self::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d) }
    pub fn translate(&self, dx: f32, dy: f32) -> Self { Self::new(self.x + dx, self.y + dy, self.w, self.h) }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x); let y = self.y.max(o.y);
        Rect::new(x, y, self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y)
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x); let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    /// Cut `h` off the top; returns (top, rest).
    pub fn cut_top(&self, h: f32) -> (Rect, Rect) { let h = h.min(self.h); (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, self.h - h)) }
    pub fn cut_bottom(&self, h: f32) -> (Rect, Rect) { let h = h.min(self.h); (Rect::new(self.x, self.bottom() - h, self.w, h), Rect::new(self.x, self.y, self.w, self.h - h)) }
    pub fn cut_left(&self, w: f32) -> (Rect, Rect) { let w = w.min(self.w); (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, self.w - w, self.h)) }
    pub fn cut_right(&self, w: f32) -> (Rect, Rect) { let w = w.min(self.w); (Rect::new(self.right() - w, self.y, w, self.h), Rect::new(self.x, self.y, self.w - w, self.h)) }
    fn split(total: f32, start: f32, parts: &[Len], gap: f32) -> Vec<(f32, f32)> {
        let avail = total - gap * parts.len().saturating_sub(1) as f32;
        let fixed: f32 = parts.iter().map(|p| if let Len::Px(v) = p { *v } else { 0.0 }).sum();
        let weights: f32 = parts.iter().map(|p| if let Len::Fill(w) = p { *w } else { 0.0 }).sum();
        let free = (avail - fixed).max(0.0);
        let mut pos = start;
        parts.iter().map(|p| {
            let len = match p { Len::Px(v) => *v, Len::Fill(w) => if weights > 0.0 { free * w / weights } else { 0.0 } };
            let r = (pos, len); pos += len + gap; r
        }).collect()
    }
    /// Split horizontally into columns.
    pub fn split_h(&self, parts: &[Len], gap: f32) -> Vec<Rect> {
        Self::split(self.w, self.x, parts, gap).into_iter().map(|(x, w)| Rect::new(x, self.y, w, self.h)).collect()
    }
    /// Split vertically into rows.
    pub fn split_v(&self, parts: &[Len], gap: f32) -> Vec<Rect> {
        Self::split(self.h, self.y, parts, gap).into_iter().map(|(y, h)| Rect::new(self.x, y, self.w, h)).collect()
    }
    /// A rect of size (w, h) centred in self.
    pub fn centered(&self, w: f32, h: f32) -> Rect { Rect::new(self.x + (self.w - w) / 2.0, self.y + (self.h - h) / 2.0, w, h) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Color { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self { Self { r, g, b, a: 255 } }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self { Self { r, g, b, a } }
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const RED: Color = Color::rgb(220, 0, 0);
    /// Parse "#rrggbb" or "#rgb".
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if !s.is_ascii() { return None; }
        let p = |i: usize, n: usize| u8::from_str_radix(&s[i..i + n], 16).ok();
        match s.len() {
            6 => Some(Self::rgb(p(0, 2)?, p(2, 2)?, p(4, 2)?)),
            8 => Some(Self::rgba(p(0, 2)?, p(2, 2)?, p(4, 2)?, p(6, 2)?)),
            3 => Some(Self::rgb(p(0, 1)? * 17, p(1, 1)? * 17, p(2, 1)? * 17)),
            _ => None,
        }
    }
    pub fn to_hex(&self) -> String { format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b) }
    pub fn lightness(&self) -> u8 { ((self.r.max(self.g).max(self.b) as u16 + self.r.min(self.g).min(self.b) as u16) / 2) as u8 }
    pub fn with_alpha(self, a: u8) -> Self { Self { a, ..self } }
    /// Mix towards `o` by t (0..1).
    pub fn mix(self, o: Color, t: f32) -> Self {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Self { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
}
