//! Scrollable single-column list with a keyboard cursor (the heart of a file panel).
use crate::{event::{Event, Key}, painter::{Painter, Rect}, theme::Theme, widget::{Ctx, Widget}};

type Activate = Box<dyn FnMut(&mut ListView, usize, &mut Ctx)>;

pub struct ListView {
    items: Vec<String>, current: usize, scroll: usize, rect: Rect, focused: bool, row_h: f32,
    on_activate: Option<Activate>, on_key: Option<Box<dyn FnMut(&mut ListView, &Key, &mut Ctx) -> bool>>,
}

impl ListView {
    pub fn new(items: Vec<String>) -> Self {
        Self { items, current: 0, scroll: 0, rect: Rect::default(), focused: false, row_h: 22.0, on_activate: None, on_key: None }
    }
    /// Called on double click or Enter with the row index.
    pub fn on_activate(mut self, f: impl FnMut(&mut ListView, usize, &mut Ctx) + 'static) -> Self { self.on_activate = Some(Box::new(f)); self }
    /// Extra key handling; return true to consume the key.
    pub fn on_key(mut self, f: impl FnMut(&mut ListView, &Key, &mut Ctx) -> bool + 'static) -> Self { self.on_key = Some(Box::new(f)); self }
    pub fn items(&self) -> &[String] { &self.items }
    pub fn set_items(&mut self, items: Vec<String>) { self.items = items; self.current = 0; self.scroll = 0; }
    pub fn current(&self) -> usize { self.current }
    pub fn set_current(&mut self, i: usize) { self.current = i.min(self.items.len().saturating_sub(1)); self.ensure_visible(); }
    fn visible_rows(&self) -> usize { (self.rect.h / self.row_h).floor().max(1.0) as usize }
    fn ensure_visible(&mut self) {
        let v = self.visible_rows();
        if self.current < self.scroll { self.scroll = self.current }
        if self.current >= self.scroll + v { self.scroll = self.current + 1 - v }
    }
    fn activate(&mut self, ctx: &mut Ctx) {
        if self.current < self.items.len() {
            if let Some(mut f) = self.on_activate.take() { let i = self.current; f(self, i, ctx); self.on_activate = Some(f); }
        }
    }
}

impl Widget for ListView {
    fn size_hint(&self, _: &Theme) -> (Option<f32>, Option<f32>) { (None, None) }
    fn layout(&mut self, r: Rect) { self.rect = r; self.ensure_visible(); }
    fn rect(&self) -> Rect { self.rect }
    fn focusable(&self) -> bool { true }
    fn set_focus(&mut self, f: bool) { self.focused = f; }
    fn paint(&self, p: &mut Painter, t: &Theme) {
        p.fill_rect(self.rect, t.base);
        for (row, i) in (self.scroll..self.items.len()).take(self.visible_rows() + 1).enumerate() {
            let r = Rect::new(self.rect.x, self.rect.y + row as f32 * self.row_h, self.rect.w, self.row_h);
            if r.y >= self.rect.bottom() { break; }
            let r = Rect { h: r.h.min(self.rect.bottom() - r.y), ..r };
            let selected = i == self.current;
            if selected && self.focused { p.fill_rect(r, t.highlight) }
            else if selected { p.stroke_rect(r, t.highlight) }
            else if i % 2 == 1 { p.fill_rect(r, t.alt_base) }
            let col = if selected && self.focused { t.highlighted_text } else { t.text };
            p.text_in(r, t.padding, &self.items[i], t.font_size, col);
        }
        p.stroke_rect(self.rect, if self.focused { t.highlight } else { t.border });
    }
    fn event(&mut self, ev: &Event, ctx: &mut Ctx) -> bool {
        self.row_h = ctx.theme.row_height;
        let n = self.items.len();
        match ev {
            Event::MouseDown { x, y, button: 0, double } if self.rect.contains(*x, *y) => {
                let i = self.scroll + ((y - self.rect.y) / self.row_h) as usize;
                if i < n { self.current = i; if *double { self.activate(ctx) } }
                ctx.request_redraw(); true
            }
            Event::Wheel { x, y, dy } if self.rect.contains(*x, *y) => {
                let max = n.saturating_sub(self.visible_rows());
                self.scroll = ((self.scroll as f32 - dy * 3.0).max(0.0) as usize).min(max);
                ctx.request_redraw(); true
            }
            Event::KeyDown { key, .. } if self.focused => {
                if let Some(mut f) = self.on_key.take() {
                    let used = f(self, key, ctx); self.on_key = Some(f);
                    if used { ctx.request_redraw(); return true; }
                }
                let v = self.visible_rows();
                let cur = self.current;
                self.current = match key {
                    Key::Up => cur.saturating_sub(1), Key::Down => (cur + 1).min(n.saturating_sub(1)),
                    Key::PageUp => cur.saturating_sub(v), Key::PageDown => (cur + v).min(n.saturating_sub(1)),
                    Key::Home => 0, Key::End => n.saturating_sub(1),
                    Key::Enter => { self.activate(ctx); ctx.request_redraw(); return true; }
                    _ => return false,
                };
                self.ensure_visible(); ctx.request_redraw(); true
            }
            _ => false,
        }
    }
}
