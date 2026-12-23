//! RGBA images that can be drawn with [`crate::Ui::image`].
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A premultiplied RGBA image. Cheap to clone (shared).
#[derive(Clone)]
pub struct Image { pix: std::rc::Rc<tiny_skia::Pixmap>, /// halved, quartered ... copies, made when first drawn small
    small: std::rc::Rc<std::cell::OnceCell<Vec<tiny_skia::Pixmap>>>, id: u64 }

impl PartialEq for Image { fn eq(&self, o: &Self) -> bool { self.id == o.id } }
impl std::fmt::Debug for Image { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "Image({}x{})", self.width(), self.height()) } }

impl Image {
    /// From straight (non-premultiplied) RGBA bytes.
    pub fn from_rgba(w: u32, h: u32, rgba: &[u8]) -> Option<Self> {
        let mut pix = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        for (d, s) in pix.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
            *d = tiny_skia::ColorU8::from_rgba(s[0], s[1], s[2], s[3]).premultiply();
        }
        Some(Self { pix: std::rc::Rc::new(pix), small: Default::default(), id: NEXT.fetch_add(1, Ordering::Relaxed) })
    }
    /// The picture to draw from at `scale`: bilinear filtering skips pixels below one half (coarse, flickers when moved),
    /// so smaller sizes start from an averaged copy.
    pub(crate) fn level(&self, scale: f32) -> &tiny_skia::Pixmap {
        if scale > 0.5 || scale <= 0.0 { return &self.pix; }
        let small = self.small.get_or_init(|| {
            let mut v: Vec<tiny_skia::Pixmap> = Vec::new();
            loop {
                let p = v.last().unwrap_or(&self.pix);
                if p.width() < 2 || p.height() < 2 { break; }
                let Some(h) = halve(p) else { break };
                v.push(h);
            }
            v
        });
        let n = (1.0 / scale).log2().floor() as usize;
        small.get(n.min(small.len()).wrapping_sub(1)).unwrap_or(&self.pix)
    }
    pub fn width(&self) -> u32 { self.pix.width() }
    pub fn height(&self) -> u32 { self.pix.height() }
    /// Size fitted into (w, h) keeping the aspect ratio, never upscaled beyond `max_scale`.
    pub fn fit(&self, w: f32, h: f32, max_scale: f32) -> (f32, f32) {
        let s = (w / self.width() as f32).min(h / self.height() as f32).min(max_scale);
        (self.width() as f32 * s, self.height() as f32 * s)
    }
}

/// Half the size, each pixel the average of four.
fn halve(p: &tiny_skia::Pixmap) -> Option<tiny_skia::Pixmap> {
    let (w, h) = (p.width() as usize / 2, p.height() as usize / 2);
    let mut out = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    let row = p.width() as usize * 4;
    for (y, d) in out.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let (a, b) = (&p.data()[2 * y * row..][..row], &p.data()[(2 * y + 1) * row..][..row]);
        for ((d, a), b) in d.chunks_exact_mut(4).zip(a.chunks_exact(8)).zip(b.chunks_exact(8)) {
            for c in 0..4 { d[c] = ((a[c] as u16 + a[c + 4] as u16 + b[c] as u16 + b[c + 4] as u16 + 2) / 4) as u8; }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_copies_average() {
        let data: Vec<u8> = (0..64 * 48).flat_map(|i| { let v = if (i % 64 + i / 64) % 2 == 0 { 255 } else { 0 }; [v, v, v, 255] }).collect();
        let i = Image::from_rgba(64, 48, &data).unwrap();
        assert_eq!(i.level(1.0).width(), 64); assert_eq!(i.level(0.4).width(), 32); assert_eq!(i.level(0.2).width(), 16);
        assert!(i.level(0.4).data().chunks_exact(4).all(|p| (127..=129).contains(&p[0]) && p[3] == 255));
        assert_eq!(Image::from_rgba(1, 1, &[1, 2, 3, 255]).unwrap().level(0.1).width(), 1);
        i.level(0.0001);
    }
}
