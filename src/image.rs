//! RGBA images that can be drawn with [`crate::Ui::image`].
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A premultiplied RGBA image. Cheap to clone (shared).
#[derive(Clone)]
pub struct Image { pub(crate) pix: std::rc::Rc<tiny_skia::Pixmap>, id: u64 }

impl PartialEq for Image { fn eq(&self, o: &Self) -> bool { self.id == o.id } }
impl std::fmt::Debug for Image { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "Image({}x{})", self.width(), self.height()) } }

impl Image {
    /// From straight (non-premultiplied) RGBA bytes.
    pub fn from_rgba(w: u32, h: u32, rgba: &[u8]) -> Option<Self> {
        let mut pix = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        for (d, s) in pix.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
            *d = tiny_skia::ColorU8::from_rgba(s[0], s[1], s[2], s[3]).premultiply();
        }
        Some(Self { pix: std::rc::Rc::new(pix), id: NEXT.fetch_add(1, Ordering::Relaxed) })
    }
    pub fn width(&self) -> u32 { self.pix.width() }
    pub fn height(&self) -> u32 { self.pix.height() }
    /// Size fitted into (w, h) keeping the aspect ratio, never upscaled beyond `max_scale`.
    pub fn fit(&self, w: f32, h: f32, max_scale: f32) -> (f32, f32) {
        let s = (w / self.width() as f32).min(h / self.height() as f32).min(max_scale);
        (self.width() as f32 * s, self.height() as f32 * s)
    }
}
