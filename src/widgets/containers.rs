//! Modal dialogs, tab bars and splitters.
use crate::{fonts::FontId, geom::{Color, Rect}, input::{Key, Mods}, ui::{layer, Cursor, Id, Ui}};

#[derive(Default, Clone)]
struct DialogState { offset: (f32, f32), grab: (f32, f32) }

#[derive(Default, Debug, Clone, Copy)]
pub struct TabResponse { pub clicked: Option<usize>, pub double_clicked: Option<usize>, pub middle_clicked: Option<usize>, pub right_clicked: Option<usize>, pub close_clicked: Option<usize>, pub empty_double_clicked: bool,
    /// A tab was dragged to a new place: (from, to), indices as after removing `from` and inserting at `to`.
    pub moved: Option<(usize, usize)>,
    /// Tab under the mouse pointer (also while something is dragged over it).
    pub hovered: Option<usize>,
    /// A tab was dragged out of the bar and released at this window position: (tab, x, y).
    pub dropped_out: Option<(usize, f32, f32)> }

impl Ui<'_> {
    /// Modal dialog centred in the window. Blocks everything below it. `f` draws the contents and its
    /// result is returned. Escape is left to `f` (check `ui.key(Key::Escape, Mods::NONE)`).
    pub fn modal<R>(&mut self, id: Id, title: &str, w: f32, h: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
        let win = self.window_rect();
        let lay = (self.layer + 1).max(layer::MODAL);
        let t = self.theme().clone();
        let mut st = self.state::<DialogState>(id).clone();
        let (w, h) = (w.min(win.w - 8.0), h.min(win.h - 8.0));
        let th = t.row_height + 6.0;
        let mut dr = win.centered(w, h).translate(st.offset.0, st.offset.1);
        dr.x = dr.x.clamp(0.0, (win.w - w).max(0.0)); dr.y = dr.y.clamp(0.0, (win.h - h).max(0.0));
        let mut u = self.child_unclipped(win, lay);
        u.fill(win, Color::rgba(0, 0, 0, 50));
        u.block(win);
        u.grab_keys();
        u.fill_rounded(dr.translate(3.0, 4.0), t.shadow, 6.0);
        u.fill_rounded(dr, t.window, 4.0);
        u.stroke_rounded(dr, t.dark, 1.0, 4.0);
        let tr = Rect::new(dr.x, dr.y, dr.w, th);
        u.fill_rounded(tr.shrink(1.0), t.button.mix(t.mid, 0.35), 3.0);
        u.hline(dr.x + 1.0, dr.right() - 1.0, tr.bottom(), t.border);
        u.text_in(tr.shrink2(10.0, 0.0), title, FontId::Bold, t.font_size, t.window_text, 0.0);
        let resp = u.interact(tr, id.with("title"));
        if resp.pressed { st.grab = st.offset; }
        if resp.held { st.offset = (st.grab.0 + resp.drag_delta.0, st.grab.1 + resp.drag_delta.1); u.set_cursor(Cursor::Move); }
        *u.state::<DialogState>(id) = st;
        let inner = Rect::new(dr.x + 10.0, tr.bottom() + 8.0, dr.w - 20.0, dr.h - th - 16.0);
        let mut c = u.child(inner);
        f(&mut c)
    }

    /// Row of buttons right-aligned in `r`; the first one is the default (Enter). Returns the index clicked.
    /// Enter → 0 and Escape → last, when nobody else used the key.
    pub fn dialog_buttons(&mut self, r: Rect, labels: &[&str]) -> Option<usize> {
        let mut x = r.right();
        let mut out = None;
        let widths: Vec<f32> = labels.iter().map(|l| self.button_width(l)).collect();
        for (i, l) in labels.iter().enumerate().rev() {
            x -= widths[i];
            let br = Rect::new(x, r.y, widths[i], r.h);
            if self.button_ex(br, l, i == 0, None).clicked { out = Some(i); }
            x -= 6.0;
        }
        if out.is_none() && self.key(Key::Enter, Mods::NONE) { out = Some(0); }
        if out.is_none() && !labels.is_empty() && self.key(Key::Escape, Mods::NONE) { out = Some(labels.len() - 1); }
        out
    }

    /// Tab bar. `labels` with `active` highlighted. `closable` draws a × on each tab.
    pub fn tab_bar(&mut self, id: Id, r: Rect, labels: &[String], active: usize, closable: bool) -> TabResponse {
        let t = self.theme().clone();
        let mut out = TabResponse::default();
        self.fill(r, t.window);
        self.hline(r.x, r.right(), r.bottom() - 1.0, t.border);
        let n = labels.len().max(1);
        let natural: Vec<f32> = labels.iter().map(|l| crate::fonts::text_width(FontId::Bold, t.font_size, l) + if closable { 40.0 } else { 24.0 }).collect();
        let total: f32 = natural.iter().sum();
        let scale = if total > r.w { r.w / total } else { 1.0 };
        let mut x = r.x;
        #[derive(Default)] struct TabDrag(Option<usize>);
        let mut rects: Vec<Rect> = Vec::with_capacity(labels.len());
        let mut dragging = None;
        let mut held_any = false;
        for (i, l) in labels.iter().enumerate() {
            let w = (natural[i] * scale).max(30.0);
            let tr = Rect::new(x, r.y + 2.0, w - 2.0, r.h - 2.0);
            rects.push(tr);
            if self.mouse().is_some_and(|(mx, my)| tr.contains(mx, my)) { out.hovered = Some(i); }
            let resp = self.interact(tr, id.with(("tab", i)));
            if resp.held { held_any = true; if resp.dragging && labels.len() > 1 { dragging = Some(i); } }
            let act = i == active;
            let bg = if act { t.base } else if resp.hovered { t.button.mix(t.light, 0.5) } else { t.button };
            self.fill_rounded(tr, bg, 3.0);
            self.stroke_rounded(tr, t.border, 1.0, 3.0);
            if act { self.fill(Rect::new(tr.x + 1.0, tr.bottom() - 3.0, tr.w - 2.0, 4.0), bg); self.fill(Rect::new(tr.x + 2.0, tr.y + 1.0, tr.w - 4.0, 2.0), t.highlight); }
            let font = if act { FontId::Bold } else { FontId::Sans };
            let lr = if closable { Rect::new(tr.x + 8.0, tr.y, tr.w - 26.0, tr.h) } else { tr.shrink2(8.0, 0.0) };
            self.text_in(lr, l, font, t.font_size, t.window_text, if closable { 0.0 } else { 0.5 });
            if closable && n > 1 {
                let cr = Rect::new(tr.right() - 18.0, tr.y + (tr.h - 14.0) / 2.0, 14.0, 14.0);
                let cresp = self.interact(cr, id.with(("close", i)));
                if cresp.hovered { self.fill_rounded(cr, t.mid, 3.0); }
                let c = cr.center();
                self.line((c.0 - 3.5, c.1 - 3.5), (c.0 + 3.5, c.1 + 3.5), t.window_text, 1.3);
                self.line((c.0 + 3.5, c.1 - 3.5), (c.0 - 3.5, c.1 + 3.5), t.window_text, 1.3);
                if cresp.clicked { out.close_clicked = Some(i); }
            }
            if resp.pressed && out.close_clicked.is_none() { out.clicked = Some(i); }
            if resp.double_clicked { out.double_clicked = Some(i); }
            if resp.middle_clicked { out.middle_clicked = Some(i); }
            if resp.right_clicked { out.right_clicked = Some(i); }
            x += w;
        }
        // drag & drop to reorder tabs
        let target = |mx: f32, from: usize| -> usize {
            let slot = rects.iter().filter(|q| q.x + q.w / 2.0 < mx).count();
            if slot > from { slot - 1 } else { slot }
        };
        let drag_id = id.with("drag");
        if let Some(i) = dragging {
            self.state::<TabDrag>(drag_id).0 = Some(i);
            self.set_cursor(Cursor::Move);
            if let Some((mx, my)) = self.mouse() && r.contains(mx, my) {
                let slot = rects.iter().filter(|q| q.x + q.w / 2.0 < mx).count();
                let lx = rects.get(slot).map(|q| q.x - 1.0).unwrap_or_else(|| rects.last().map(|q| q.right() + 1.0).unwrap_or(r.x));
                self.fill(Rect::new(lx - 1.0, r.y + 2.0, 3.0, r.h - 4.0), t.highlight);
            }
        } else if !held_any && let Some(from) = self.state::<TabDrag>(drag_id).0.take()
            && let Some((mx, my)) = self.mouse() {
                if !r.contains(mx, my) { out.dropped_out = Some((from, mx, my)); }
                else {
                    let to = target(mx, from).min(labels.len().saturating_sub(1));
                    if to != from { out.moved = Some((from, to)); }
                }
            }
        let rest = Rect::new(x, r.y, (r.right() - x).max(0.0), r.h);
        let e = self.interact(rest, id.with("empty"));
        if e.double_clicked { out.empty_double_clicked = true; }
        out
    }

    /// Two panes split by a draggable handle. `ratio` 0..1 is the first pane's share.
    /// `vertical` = panes side by side (handle is vertical).
    pub fn splitter(&mut self, id: Id, r: Rect, ratio: &mut f32, vertical: bool, handle: f32) -> (Rect, Rect) {
        let t = self.theme().clone();
        let len = if vertical { r.w } else { r.h } - handle;
        let a = (len * ratio.clamp(0.0, 1.0)).round();
        let (first, hr, second) = if vertical {
            (Rect::new(r.x, r.y, a, r.h), Rect::new(r.x + a, r.y, handle, r.h), Rect::new(r.x + a + handle, r.y, len - a, r.h))
        } else {
            (Rect::new(r.x, r.y, r.w, a), Rect::new(r.x, r.y + a, r.w, handle), Rect::new(r.x, r.y + a + handle, r.w, len - a))
        };
        let resp = self.interact(hr, id);
        if resp.hovered || resp.held { self.set_cursor(if vertical { Cursor::ResizeH } else { Cursor::ResizeV }); }
        #[derive(Default)] struct Grab(f32);
        if resp.pressed { self.state::<Grab>(id).0 = *ratio; }
        if resp.held && len > 0.0 {
            let g = self.state::<Grab>(id).0;
            let d = if vertical { resp.drag_delta.0 } else { resp.drag_delta.1 };
            *ratio = (g + d / len).clamp(0.05, 0.95);
        }
        if resp.double_clicked { *ratio = 0.5; }
        if resp.hovered || resp.held { self.fill(hr, t.mid.with_alpha(120)); }
        (first, second)
    }
}
