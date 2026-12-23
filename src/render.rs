//! Draw commands and the software renderer.
use crate::{fonts::{FontId, FONTS}, geom::{Color, Rect}, image::Image};
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke, Transform};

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

/// Move the edges of a box to whole pixels: sharp lines, and the same picture no matter which rows are redrawn.
/// Circles stay as they are, they would become oval.
fn snap(r: Rect, radius: f32, scale: f32) -> Rect {
    if radius * 2.0 >= r.w.min(r.h) - 0.01 { return r; }
    let e = |v: f32| (v * scale).round() / scale;
    let (x, y) = (e(r.x), e(r.y));
    Rect::new(x, y, e(r.right()) - x, e(r.bottom()) - y)
}

/// Fill a rounded box, or draw only its edge `line` pixels wide. All sizes in pixels, `y0` is the first row of `data`.
/// Every pixel is computed from its distance to the edge, so it does not depend on the rows being drawn.
#[allow(clippy::too_many_arguments)]
fn rounded_box(data: &mut [u8], pw: i32, y0: i32, r: Rect, rad: f32, line: Option<f32>, col: Color, clip: Px) {
    let (hx, hy) = (r.w / 2.0, r.h / 2.0);
    if hx <= 0.0 || hy <= 0.0 { return; }
    let rad = rad.min(hx).min(hy);
    let (mx, my) = (r.x + hx, r.y + hy);
    let (xa, xb) = ((r.x.floor() as i32).max(clip[0]), (r.right().ceil() as i32).min(clip[2]));
    // columns between the corners all look the same
    let side = rad + line.unwrap_or(0.0) + 1.0;
    let ma = ((r.x + side).ceil() as i32).clamp(xa, xb.max(xa));
    let mb = ((r.right() - side).floor() as i32).clamp(ma, xb.max(ma));
    let blend = |px: &mut [u8], cov: f32| {
        let a = (cov * col.a as f32 + 0.5) as u32;
        if a == 0 { return; }
        for (d, s) in px.iter_mut().zip([col.r, col.g, col.b, 255]) { *d = ((s as u32 * a + *d as u32 * (255 - a) + 127) / 255) as u8; }
    };
    for y in ((r.y.floor() as i32) - y0).max(clip[1])..((r.bottom().ceil() as i32) - y0).min(clip[3]) {
        let qy = ((y + y0) as f32 + 0.5 - my).abs() - (hy - rad);
        let cover = |qx: f32| {
            let d = if qx > 0.0 && qy > 0.0 { qx.hypot(qy) } else { qx.max(qy) } - rad;
            let c = |d: f32| (0.5 - d).clamp(0.0, 1.0);
            c(d) - line.map_or(0.0, |w| c(d + w))
        };
        let at = |x: i32| ((y * pw + x) * 4) as usize;
        for x in (xa..ma).chain(mb..xb) { let i = at(x); blend(&mut data[i..i + 4], cover((x as f32 + 0.5 - mx).abs() - (hx - rad))); }
        let c = cover(f32::MIN);
        if ma < mb && c > 0.0 {
            let row = &mut data[at(ma)..at(mb)];
            if c >= 1.0 && col.a == 255 { for px in row.chunks_exact_mut(4) { px.copy_from_slice(&[col.r, col.g, col.b, 255]); } }
            else { for px in row.chunks_exact_mut(4) { blend(px, c); } }
        }
    }
}

/// Integer pixel rectangle: x0, y0, x1, y1.
type Px = [i32; 4];

/// The clip mask for `clip` (relative to the band), built once per distinct clip rect and reused by the following items.
fn clip_mask(cache: &mut Option<(Px, Option<tiny_skia::Mask>)>, clip: Px, pw: i32, ph: i32) -> Option<&tiny_skia::Mask> {
    if !cache.as_ref().is_some_and(|(k, _)| *k == clip) {
        let m = (|| {
            let mut m = tiny_skia::Mask::new(pw as u32, ph as u32)?;
            let r = tiny_skia::Rect::from_ltrb(clip[0] as f32, clip[1] as f32, clip[2] as f32, clip[3] as f32)?;
            m.fill_path(&PathBuilder::from_rect(r), FillRule::Winding, false, Transform::identity());
            Some(m)
        })();
        *cache = Some((clip, m));
    }
    cache.as_ref().and_then(|(_, m)| m.as_ref())
}

/// Area a command can touch (logical coordinates, before clipping).
fn bounds(cmd: &Cmd) -> Rect {
    match cmd {
        Cmd::Fill { r, .. } | Cmd::Image { r, .. } => *r,
        Cmd::Stroke { r, w, .. } => r.expand(*w),
        Cmd::Line { a, b, w, .. } => Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()).expand(*w),
        Cmd::Poly { pts, .. } => {
            let f = |v: &dyn Fn(&(f32, f32)) -> f32| pts.iter().map(v).fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)));
            let ((x0, x1), (y0, y1)) = (f(&|p| p.0), f(&|p| p.1));
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        }
        // generous: glyphs of fallback fonts may be taller than the line; the width is left to the clip
        Cmd::Text { y, size, .. } => Rect::new(-1e6, *y - *size, 2e6, *size * 3.5),
    }
}

/// Horizontal bands (pixel rows, `y0..y1`) that differ between two frames, sorted and not overlapping.
pub(crate) fn damage(old: &[Item], new: &[Item], scale: f32, height: i32) -> Vec<(i32, i32)> {
    let pre = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[pre..], &new[pre..]);
    let suf = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - suf], &new[..new.len() - suf]);
    let mut v: Vec<(i32, i32)> = Vec::new();
    let mut add = |it: &Item| {
        let r = bounds(&it.cmd).intersect(&it.clip);
        if r.is_empty() { return; }
        // one more pixel on each side for rounding and antialiasing
        let (a, b) = (((r.y * scale).floor() as i32 - 1).max(0), ((r.bottom() * scale).ceil() as i32 + 1).min(height));
        if a < b { v.push((a, b)); }
    };
    if old.len() == new.len() { for (a, b) in old.iter().zip(new) { if a != b { add(a); add(b); } } }
    else { old.iter().chain(new).for_each(&mut add); }
    v.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::new();
    for (a, b) in v { match out.last_mut() { Some(l) if a <= l.1 + 16 => l.1 = l.1.max(b), _ => out.push((a, b)) } }
    out
}

/// Render items (logical coordinates, scaled by `scale`) into the pixel rows `y0..y1` of `pix`.
///
/// Curves that cross the edge of the drawing area are antialiased slightly differently there. So a few rows
/// more are drawn on each side and put back afterwards: the result is the same as drawing the whole window.
pub(crate) fn render(pix: &mut Pixmap, items: &[Item], scale: f32, y0: i32, y1: i32) {
    const MARGIN: i32 = 4;
    let stride = pix.width() as usize * 4;
    let (a, b) = ((y0 - MARGIN).max(0), (y1 + MARGIN).min(pix.height() as i32));
    let keep = |pix: &Pixmap, from: i32, to: i32| (from < to).then(|| (from as usize * stride, pix.data()[from as usize * stride..to as usize * stride].to_vec()));
    let saved = [keep(pix, a, y0), keep(pix, y1, b)];
    render_rows(pix, items, scale, a, b);
    for (at, rows) in saved.into_iter().flatten() { pix.data_mut()[at..at + rows.len()].copy_from_slice(&rows); }
}

fn render_rows(pix: &mut Pixmap, items: &[Item], scale: f32, y0: i32, y1: i32) {
    let (pw, full_h) = (pix.width() as i32, pix.height() as i32);
    let (y0, y1) = (y0.max(0), y1.min(full_h));
    if y0 >= y1 { return; }
    let ph = y1 - y0;
    let stride = pw as usize * 4;
    let Some(mut band) = PixmapMut::from_bytes(&mut pix.data_mut()[y0 as usize * stride..y1 as usize * stride], pw as u32, ph as u32) else { return };
    let ts = Transform::from_scale(scale, scale).post_translate(0.0, -y0 as f32);
    let mut cache: Option<(Px, Option<tiny_skia::Mask>)> = None;
    for it in items {
        let c = Rect::new(it.clip.x * scale, it.clip.y * scale, it.clip.w * scale, it.clip.h * scale)
            .intersect(&Rect::new(0.0, 0.0, pw as f32, full_h as f32));
        if c.is_empty() || c.bottom() < y0 as f32 || c.y > y1 as f32 { continue; }
        // clip in band pixels
        let (cx, cy) = (c.x.floor() as i32, c.y.floor() as i32);
        let clip: Px = [cx.max(0), (cy - y0).max(0), (c.right().ceil() as i32).min(pw), (c.bottom().ceil() as i32 - y0).min(ph)];
        if clip[0] >= clip[2] || clip[1] >= clip[3] { continue; }
        // what the command touches; most items lie completely inside their clip and need no mask at all
        let b = bounds(&it.cmd);
        let b: Px = [(b.x * scale).floor() as i32 - 1, (b.y * scale).floor() as i32 - 1 - y0, (b.right() * scale).ceil() as i32 + 1, (b.bottom() * scale).ceil() as i32 + 1 - y0];
        if b[0] >= clip[2] || b[2] <= clip[0] || b[1] >= clip[3] || b[3] <= clip[1] { continue; }
        let inside = b[0].max(0) >= clip[0] && b[1].max(0) >= clip[1] && b[2].min(pw) <= clip[2] && b[3].min(ph) <= clip[3];
        macro_rules! mask { () => { if inside { None } else { clip_mask(&mut cache, clip, pw, ph) } } }
        match &it.cmd {
            Cmd::Fill { r, c: col, radius } => {
                if *radius <= 0.0 {
                    // fast path: axis aligned, clip by intersection
                    let s = Rect::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale).intersect(&c);
                    let (t, b) = ((s.y.round() as i32 - y0).max(0), (s.bottom().round() as i32 - y0).min(ph));
                    if t < b && let Some(sk) = tiny_skia::Rect::from_ltrb(s.x.round(), t as f32, s.right().round(), b as f32) {
                        let mut p = paint(*col); p.anti_alias = false;
                        band.fill_rect(sk, &p, Transform::identity(), None);
                    }
                } else { let r = snap(*r, *radius, scale); rounded_box(band.data_mut(), pw, y0, Rect::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale), radius * scale, None, *col, clip); }
            }
            Cmd::Stroke { r, c, w, radius } => {
                let half = w / 2.0;
                let r = snap(*r, *radius, scale);
                if *radius > 0.0 {
                    rounded_box(band.data_mut(), pw, y0, Rect::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale), (radius + half) * scale, Some(w * scale), *c, clip);
                    continue;
                }
                if let Some(sk) = tiny_skia::Rect::from_xywh(r.x + half, r.y + half, r.w - w, r.h - w) {
                    let path = PathBuilder::from_rect(sk);
                    let mut p = paint(*c); p.anti_alias = false;
                    band.stroke_path(&path, &p, &Stroke { width: *w, ..Default::default() }, ts, mask!());
                }
            }
            Cmd::Line { a, b, c, w } => {
                let mut pb = PathBuilder::new(); pb.move_to(a.0, a.1); pb.line_to(b.0, b.1);
                if let Some(path) = pb.finish() { band.stroke_path(&path, &paint(*c), &Stroke { width: *w, ..Default::default() }, ts, mask!()); }
            }
            Cmd::Poly { pts, c } => {
                let mut pb = PathBuilder::new();
                for (i, p) in pts.iter().enumerate() { if i == 0 { pb.move_to(p.0, p.1) } else { pb.line_to(p.0, p.1) } }
                pb.close();
                if let Some(path) = pb.finish() { band.fill_path(&path, &paint(*c), FillRule::Winding, ts, mask!()); }
            }
            Cmd::Image { r, img, smooth } => {
                let pic = if *smooth { img.level((r.w / img.width() as f32).max(r.h / img.height() as f32) * scale) } else { img.level(1.0) };
                let sx = r.w / pic.width() as f32 * scale; let sy = r.h / pic.height() as f32 * scale;
                let q = if *smooth { FilterQuality::Bilinear } else { FilterQuality::Nearest };
                band.draw_pixmap(0, 0, pic.as_ref(), &PixmapPaint { quality: q, ..Default::default() },
                    Transform::from_row(sx, 0.0, 0.0, sy, r.x * scale, r.y * scale - y0 as f32), mask!());
            }
            Cmd::Text { x, y, s, font, size, c: col } => {
                let tc = [cx.max(0), (cy - y0).max(0), (c.right().ceil() as i32).min(pw), (c.bottom().ceil() as i32 - y0).min(ph)];
                text(band.data_mut(), pw, *x * scale, *y * scale, y0, s, *font, size * scale, *col, tc);
            }
        }
    }
}

/// Draw one line of text into rows starting at pixel row `y0`; `clip` is relative to that row.
#[allow(clippy::too_many_arguments)]
fn text(data: &mut [u8], pw: i32, x: f32, y: f32, y0: i32, s: &str, font: FontId, size: f32, c: Color, clip: Px) {
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        let (ascent, _) = f.line(font, size);
        let mut pen = x;
        for ch in s.chars() {
            if ch == '\t' { pen += f.advance(font, ' ', size) * 4.0; continue; }
            let (m, bmp) = f.glyph(font, ch, size);
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (y + ascent - m.height as f32 - m.ymin as f32).round() as i32 - y0;
            pen += m.advance_width;
            if gx > clip[2] { break; }
            // visible part of the glyph
            let (c0, c1) = ((clip[0] - gx).max(0), (clip[2] - gx).min(m.width as i32));
            let (r0, r1) = ((clip[1] - gy).max(0), (clip[3] - gy).min(m.height as i32));
            if c0 >= c1 { continue; }
            for row in r0..r1 {
                let src = &bmp[row as usize * m.width + c0 as usize..row as usize * m.width + c1 as usize];
                let at = (((gy + row) * pw + gx + c0) * 4) as usize;
                for (d, cov) in data[at..at + src.len() * 4].chunks_exact_mut(4).zip(src) {
                    if *cov == 0 { continue; }
                    let a = *cov as u32 * c.a as u32 / 255;
                    let ia = 255 - a;
                    d[0] = ((c.r as u32 * a + d[0] as u32 * ia) / 255) as u8;
                    d[1] = ((c.g as u32 * a + d[1] as u32 * ia) / 255) as u8;
                    d[2] = ((c.b as u32 * a + d[2] as u32 * ia) / 255) as u8;
                    d[3] = 255;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(cursor: usize) -> Vec<Item> {
        let full = Rect::new(0.0, 0.0, 300.0, 200.0);
        let icon = |c: u8| { thread_local! { static I: std::cell::OnceCell<Image> = const { std::cell::OnceCell::new() }; } I.with(|i| i.get_or_init(|| Image::from_rgba(16, 16, &[c; 16 * 16 * 4]).unwrap()).clone()) };
        let mut v = vec![Item { cmd: Cmd::Fill { r: full, c: Color::rgb(240, 240, 240), radius: 0.0 }, clip: full }];
        for row in 0..12 {
            let r = Rect::new(4.0, 5.0 + row as f32 * 15.5, 290.0, 15.5);
            if row == cursor { v.push(Item { cmd: Cmd::Fill { r, c: Color::rgb(30, 90, 200), radius: 3.0 }, clip: full }); }
            v.push(Item { cmd: Cmd::Image { r: Rect::new(6.0, r.y + 1.0, 14.0, 14.0), img: icon(120), smooth: true }, clip: r });
            v.push(Item { cmd: Cmd::Text { x: 24.0, y: r.y, s: format!("Row {row} gjpqÄ"), font: FontId::Sans, size: 12.0, c: Color::rgb(10, 10, 10) }, clip: r });
        }
        v.push(Item { cmd: Cmd::Stroke { r: Rect::new(2.0, 2.0, 296.0, 196.0), c: Color::rgb(200, 0, 0), w: 1.0, radius: 2.0 }, clip: full });
        v.push(Item { cmd: Cmd::Poly { pts: vec![(280.0, 90.0), (298.0, 100.0), (280.0, 110.0)], c: Color::rgb(0, 120, 0) }, clip: Rect::new(0.0, 0.0, 290.0, 200.0) });
        v
    }

    #[test]
    fn partial_redraw_equals_full_redraw() {
        for scale in [1.0, 1.25, 2.0] {
            let (w, h) = ((300.0 * scale) as u32, (200.0 * scale) as u32);
            let full = |items: &[Item]| { let mut p = Pixmap::new(w, h).unwrap(); render(&mut p, items, scale, 0, h as i32); p };
            let mut pix = full(&scene(0));
            let mut old = scene(0);
            for cur in [1, 7, 11, 99, 3] {
                let new = scene(cur);
                let bands = damage(&old, &new, scale, h as i32);
                assert!(!bands.is_empty());
                for (a, b) in &bands { render(&mut pix, &new, scale, *a, *b); }
                let want = full(&new);
                let worst = pix.data().iter().zip(want.data()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(worst <= 2, "scale {scale}, cursor {cur}: pixels differ by {worst}");
                old = new;
            }
            assert!(damage(&old, &scene(3), scale, h as i32).is_empty());
        }
    }

    /// A large picture scaled down (quick view) next to a list whose cursor moves.
    #[test]
    fn scaled_picture_survives_partial_redraw() {
        for (iw, ih) in [(1600u32, 1067u32), (333, 1200)] { for scale in [1.0f32, 1.25] {
            let data: Vec<u8> = (0..iw * ih).flat_map(|i| { let (x, y) = (i % iw, i / iw); [(x * 7 ^ y * 3) as u8, (y * 5) as u8, if (x / 3 + y / 5) % 2 == 0 { 255 } else { 0 }, 255] }).collect();
            let img = Image::from_rgba(iw, ih, &data).unwrap();
            let (w, h) = ((800.0 * scale) as u32, (600.0 * scale) as u32);
            let r = Rect::new(400.0, 40.0, 400.0, 520.0);
            let (fw, fh) = img.fit(r.w, r.h, 1.0);
            let scene = |cur: usize| {
                let full = Rect::new(0.0, 0.0, 800.0, 600.0);
                vec![Item { cmd: Cmd::Fill { r: full, c: Color::rgb(255, 255, 255), radius: 0.0 }, clip: full },
                    Item { cmd: Cmd::Fill { r: Rect::new(0.0, 40.0 + cur as f32 * 21.0, 390.0, 21.0), c: Color::rgb(0, 0, 200), radius: 0.0 }, clip: full },
                    Item { cmd: Cmd::Image { r: r.centered(fw, fh), img: img.clone(), smooth: true }, clip: r }]
            };
            let full = |s: &[Item]| { let mut p = Pixmap::new(w, h).unwrap(); render(&mut p, s, scale, 0, h as i32); p };
            let mut old = scene(0); let mut pix = full(&old);
            for cur in 1..24 {
                let new = scene(cur);
                for (a, b) in damage(&old, &new, scale, h as i32) { render(&mut pix, &new, scale, a, b); }
                old = new;
            }
            let want = full(&old);
            let bad: Vec<(usize, u8)> = pix.data().iter().zip(want.data()).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 2).map(|(i, (a, b))| (i, a.abs_diff(*b))).collect();
            assert!(bad.is_empty(), "{iw}x{ih} scale {scale}: {} values differ, worst {}, first in row {}", bad.len(), bad.iter().map(|x| x.1).max().unwrap(), bad[0].0 / 4 / w as usize);
        } }
    }
}
