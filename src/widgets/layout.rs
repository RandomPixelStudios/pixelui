//! Row / Column containers: fixed-size children get their hint, the rest share what is left.
use crate::{event::Event, painter::{Painter, Rect}, theme::Theme, widget::{Ctx, Widget}};

pub struct Linear { horizontal: bool, children: Vec<Box<dyn Widget>>, rect: Rect, spacing: f32, theme: Theme }

macro_rules! container { ($name:ident, $h:expr) => {
    pub struct $name(Linear);
    impl $name {
        pub fn new() -> Self { Self(Linear { horizontal: $h, children: Vec::new(), rect: Rect::default(), spacing: 2.0, theme: Theme::default() }) }
        pub fn push(mut self, w: impl Widget + 'static) -> Self { self.0.children.push(Box::new(w)); self }
        pub fn spacing(mut self, s: f32) -> Self { self.0.spacing = s; self }
    }
    impl Default for $name { fn default() -> Self { Self::new() } }
    impl Widget for $name {
        fn size_hint(&self, t: &Theme) -> (Option<f32>, Option<f32>) { self.0.size_hint(t) }
        fn layout(&mut self, r: Rect) { self.0.layout(r) }
        fn rect(&self) -> Rect { self.0.rect }
        fn paint(&self, p: &mut Painter, t: &Theme) { for c in &self.0.children { c.paint(p, t) } }
        fn event(&mut self, ev: &Event, ctx: &mut Ctx) -> bool {
            self.0.theme = ctx.theme.clone();
            let mut used = false;
            for c in self.0.children.iter_mut() {
                // Mouse moves go to everyone (hover); clicks only to the child under the pointer.
                let hit = match ev { Event::MouseMove { .. } | Event::MouseUp { .. } => true,
                    _ => ev.pos().map_or(true, |(x, y)| c.rect().contains(x, y)) };
                if hit && c.event(ev, ctx) { used = true; if !matches!(ev, Event::MouseMove { .. }) { break; } }
            }
            used
        }
        fn children_mut(&mut self) -> Vec<&mut dyn Widget> { self.0.children.iter_mut().map(|c| c.as_mut() as &mut dyn Widget).collect() }
    }
}}
container!(Row, true);
container!(Column, false);

impl Linear {
    fn size_hint(&self, t: &Theme) -> (Option<f32>, Option<f32>) {
        let hints: Vec<_> = self.children.iter().map(|c| c.size_hint(t)).collect();
        let sum = |v: Vec<Option<f32>>| v.iter().try_fold(0.0, |a, x| x.map(|x| a + x)).map(|s| s + self.spacing * (hints.len().saturating_sub(1)) as f32);
        let max = |v: Vec<Option<f32>>| v.iter().try_fold(0.0f32, |a, x| x.map(|x| a.max(x)));
        let (ws, hs): (Vec<_>, Vec<_>) = hints.iter().cloned().unzip();
        if self.horizontal { (sum(ws), max(hs)) } else { (max(ws), sum(hs)) }
    }
    fn layout(&mut self, r: Rect) {
        self.rect = r;
        let t = self.theme.clone();
        let main = |h: (Option<f32>, Option<f32>)| if self.horizontal { h.0 } else { h.1 };
        let hints: Vec<_> = self.children.iter().map(|c| main(c.size_hint(&t))).collect();
        let total = if self.horizontal { r.w } else { r.h } - self.spacing * hints.len().saturating_sub(1) as f32;
        let fixed: f32 = hints.iter().flatten().sum();
        let stretch = hints.iter().filter(|h| h.is_none()).count().max(1) as f32;
        let each = ((total - fixed) / stretch).max(0.0);
        let mut pos = if self.horizontal { r.x } else { r.y };
        for (c, h) in self.children.iter_mut().zip(hints) {
            let len = h.unwrap_or(each);
            c.layout(if self.horizontal { Rect::new(pos, r.y, len, r.h) } else { Rect::new(r.x, pos, r.w, len) });
            pos += len + self.spacing;
        }
    }
}
