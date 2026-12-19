//! Draw commands and the software renderer.
use crate::{fonts::{FontId, FONTS}, geom::{Color, Rect}, image::Image};
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cmd {
    Fill { r: Rect, c: Color, radius: f32 },
    Stroke { r: Rect, c: Color, w: f32, radius: f32 },
    Line { a: (f32, f32), b: (f32, f32), c: Color, w: f32 },
    Poly { pts: Vec<(f32, f32)>, c: Color },
    Text { x: f32, y: f32, s: String, font: FontId, size: f32, c: Color },
    Image { r: Rect, img: Image, smooth: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item { pub cmd: Cmd, pub clip: Rect }

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.r, c.g, c.b, c.a);
    p.anti_alias = true;
    p
}

fn rounded(r: Rect, rad: f32) -> Option<tiny_skia::Path> {
    if rad <= 0.0 { return Some(PathBuilder::from_rect(tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h)?)); }
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    let mut pb = PathBuilder::new();
    let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
    let k = 0.4477 * rad;
    pb.move_to(x0 + rad, y0); pb.line_to(x1 - rad, y0);
    pb.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + rad); pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - k, x1 - k, y1, x1 - rad, y1); pb.line_to(x0 + rad, y1);
    pb.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - rad); pb.line_to(x0, y0 + rad);
    pb.cubic_to(x0, y0 + k, x0 + k, y0, x0 + rad, y0); pb.close();
    pb.finish()
}

/// The full-window clip mask for `clip`, built once per distinct clip rect and reused by the following items.
fn clip_mask(cache: &mut Option<([i32; 4], Option<tiny_skia::Mask>)>, key: [i32; 4], pw: i32, ph: i32, clip: Rect) -> Option<&tiny_skia::Mask> {
    if !cache.as_ref().is_some_and(|(k, _)| *k == key) {
        let m = (|| {
            let mut m = tiny_skia::Mask::new(pw as u32, ph as u32)?;
            m.fill_path(&PathBuilder::from_rect(tiny_skia::Rect::from_xywh(clip.x.floor(), clip.y.floor(), clip.w.ceil(), clip.h.ceil())?),
                FillRule::Winding, false, Transform::identity());
            Some(m)
        })();
        *cache = Some((key, m));
    }
    cache.as_ref().and_then(|(_, m)| m.as_ref())
}

/// Render items (logical coordinates) into `pix` scaled by `scale`.
pub(crate) fn render(pix: &mut Pixmap, items: &[Item], scale: f32) {
    let (pw, ph) = (pix.width() as i32, pix.height() as i32);
    let ts = Transform::from_scale(scale, scale);
    let mut mask_cache: Option<([i32; 4], Option<tiny_skia::Mask>)> = None;
    for it in items {
        let clip = Rect::new(it.clip.x * scale, it.clip.y * scale, it.clip.w * scale, it.clip.h * scale)
            .intersect(&Rect::new(0.0, 0.0, pw as f32, ph as f32));
        if clip.is_empty() { continue; }
        // the full-window clip mask is built once per distinct clip rect, not per item
        let key = [clip.x.floor() as i32, clip.y.floor() as i32, clip.w.ceil() as i32, clip.h.ceil() as i32];
        match &it.cmd {
            Cmd::Fill { r, c, radius } => {
                if *radius <= 0.0 {
                    // fast path: axis aligned, clip by intersection
                    let s = Rect::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale).intersect(&clip);
                    let s = Rect::new(s.x.round(), s.y.round(), s.right().round() - s.x.round(), s.bottom().round() - s.y.round());
                    if let Some(sk) = tiny_skia::Rect::from_xywh(s.x, s.y, s.w, s.h) {
                        let mut p = paint(*c); p.anti_alias = false;
                        pix.fill_rect(sk, &p, Transform::identity(), None);
                    }
                } else if let Some(path) = rounded(*r, *radius) {
                    let m = clip_mask(&mut mask_cache, key, pw, ph, clip); pix.fill_path(&path, &paint(*c), FillRule::Winding, ts, m);
                }
            }
            Cmd::Stroke { r, c, w, radius } => {
                let half = w / 2.0;
                if let Some(path) = rounded(Rect::new(r.x + half, r.y + half, r.w - w, r.h - w), *radius) {
                    let m = clip_mask(&mut mask_cache, key, pw, ph, clip);
                    let mut p = paint(*c); p.anti_alias = *radius > 0.0;
                    pix.stroke_path(&path, &p, &Stroke { width: *w, ..Default::default() }, ts, m);
                }
            }
            Cmd::Line { a, b, c, w } => {
                let mut pb = PathBuilder::new(); pb.move_to(a.0, a.1); pb.line_to(b.0, b.1);
                if let Some(path) = pb.finish() {
                    let m = clip_mask(&mut mask_cache, key, pw, ph, clip);
                    pix.stroke_path(&path, &paint(*c), &Stroke { width: *w, ..Default::default() }, ts, m);
                }
            }
            Cmd::Poly { pts, c } => {
                let mut pb = PathBuilder::new();
                for (i, p) in pts.iter().enumerate() { if i == 0 { pb.move_to(p.0, p.1) } else { pb.line_to(p.0, p.1) } }
                pb.close();
                if let Some(path) = pb.finish() { let m = clip_mask(&mut mask_cache, key, pw, ph, clip); pix.fill_path(&path, &paint(*c), FillRule::Winding, ts, m); }
            }
            Cmd::Image { r, img, smooth } => {
                let sx = r.w / img.width() as f32 * scale; let sy = r.h / img.height() as f32 * scale;
                let m = clip_mask(&mut mask_cache, key, pw, ph, clip);
                let q = if *smooth { FilterQuality::Bilinear } else { FilterQuality::Nearest };
                pix.draw_pixmap(0, 0, img.pix.as_ref().as_ref(), &PixmapPaint { quality: q, ..Default::default() },
                    Transform::from_row(sx, 0.0, 0.0, sy, r.x * scale, r.y * scale), m);
            }
            Cmd::Text { x, y, s, font, size, c } => text(pix, *x * scale, *y * scale, s, *font, size * scale, *c, clip),
        }
    }
}

fn text(pix: &mut Pixmap, x: f32, y: f32, s: &str, font: FontId, size: f32, c: Color, clip: Rect) {
    let (pw, ph) = (pix.width() as i32, pix.height() as i32);
    let (cx0, cy0, cx1, cy1) = (clip.x.floor() as i32, clip.y.floor() as i32, clip.right().ceil() as i32, clip.bottom().ceil() as i32);
    let data = pix.data_mut();
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        let (ascent, _) = f.line(font, size);
        let mut pen = x;
        for ch in s.chars() {
            if ch == '\t' { pen += f.advance(font, ' ', size) * 4.0; continue; }
            let (m, bmp, _) = f.glyph(font, ch, size);
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (y + ascent - m.height as f32 - m.ymin as f32).round() as i32;
            let adv = m.advance_width;
            if gx > cx1 { break; }
            for row in 0..m.height as i32 {
                let py = gy + row;
                if py < cy0.max(0) || py >= cy1.min(ph) { continue; }
                for col in 0..m.width as i32 {
                    let px = gx + col;
                    if px < cx0.max(0) || px >= cx1.min(pw) { continue; }
                    let cov = bmp[(row * m.width as i32 + col) as usize] as u32;
                    if cov == 0 { continue; }
                    let a = cov * c.a as u32 / 255;
                    let i = ((py * pw + px) * 4) as usize;
                    let ia = 255 - a;
                    data[i] = ((c.r as u32 * a + data[i] as u32 * ia) / 255) as u8;
                    data[i + 1] = ((c.g as u32 * a + data[i + 1] as u32 * ia) / 255) as u8;
                    data[i + 2] = ((c.b as u32 * a + data[i + 2] as u32 * ia) / 255) as u8;
                    data[i + 3] = 255;
                }
            }
            pen += adv;
        }
    });
}
