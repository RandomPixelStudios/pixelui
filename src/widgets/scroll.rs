//! Scroll bars.
use crate::{geom::Rect, ui::{Id, Ui}};

pub const SCROLLBAR: f32 = 12.0;

impl Ui<'_> {
    /// Vertical scroll bar. `offset` is in content units (0..content-view). Returns true if changed.
    pub fn scrollbar_v(&mut self, id: Id, r: Rect, offset: &mut f32, content: f32, view: f32) -> bool {
        self.scrollbar(id, r, offset, content, view, true)
    }
    pub fn scrollbar_h(&mut self, id: Id, r: Rect, offset: &mut f32, content: f32, view: f32) -> bool {
        self.scrollbar(id, r, offset, content, view, false)
    }
    fn scrollbar(&mut self, id: Id, r: Rect, offset: &mut f32, content: f32, view: f32, vertical: bool) -> bool {
        let t = self.theme().clone();
        self.fill(r, t.window);
        let max = (content - view).max(0.0);
        if max <= 0.0 { *offset = 0.0; return false; }
        let len = if vertical { r.h } else { r.w };
        let thumb = (len * view / content).max(18.0).min(len);
        let pos = (len - thumb) * (*offset / max);
        let tr = if vertical { Rect::new(r.x + 2.0, r.y + pos, r.w - 4.0, thumb) } else { Rect::new(r.x + pos, r.y + 2.0, thumb, r.h - 4.0) };
        let resp = self.interact(r, id);
        let old = *offset;
        #[derive(Default)] struct Drag(f32);
        if resp.pressed {
            let m = self.mouse().unwrap_or_default();
            let mp = if vertical { m.1 - r.y } else { m.0 - r.x };
            if mp < pos || mp > pos + thumb {
                // jump so the thumb centres on the click
                *offset = ((mp - thumb / 2.0) / (len - thumb) * max).clamp(0.0, max);
            }
            let p = (len - thumb) * (*offset / max);
            self.state::<Drag>(id).0 = mp - p;
        } else if resp.held {
            let m = self.mouse().unwrap_or_default();
            let mp = if vertical { m.1 - r.y } else { m.0 - r.x };
            let grab = self.state::<Drag>(id).0;
            *offset = ((mp - grab) / (len - thumb).max(1.0) * max).clamp(0.0, max);
        }
        let c = if resp.held { t.dark } else if resp.hovered { t.dark.mix(t.mid, 0.4) } else { t.mid };
        self.fill_rounded(tr, c, 3.0);
        *offset != old
    }
}
