//! Single-line text field.
use crate::{event::{Event, Key}, painter::{Painter, Rect}, theme::Theme, widget::{Ctx, Widget}};

pub struct TextInput { text: String, cursor: usize, rect: Rect, focused: bool, on_submit: Option<Box<dyn FnMut(&str, &mut Ctx)>> }
impl TextInput {
    pub fn new(text: impl Into<String>) -> Self { let text = text.into(); Self { cursor: text.chars().count(), text, rect: Rect::default(), focused: false, on_submit: None } }
    pub fn on_submit(mut self, f: impl FnMut(&str, &mut Ctx) + 'static) -> Self { self.on_submit = Some(Box::new(f)); self }
    pub fn text(&self) -> &str { &self.text }
    pub fn set_text(&mut self, t: impl Into<String>) { self.text = t.into(); self.cursor = self.text.chars().count(); }
    fn byte(&self, ci: usize) -> usize { self.text.char_indices().nth(ci).map_or(self.text.len(), |(b, _)| b) }
}
impl Widget for TextInput {
    fn size_hint(&self, t: &Theme) -> (Option<f32>, Option<f32>) { (None, Some(t.row_height + 4.0)) }
    fn layout(&mut self, r: Rect) { self.rect = r; }
    fn rect(&self) -> Rect { self.rect }
    fn focusable(&self) -> bool { true }
    fn set_focus(&mut self, f: bool) { self.focused = f; }
    fn paint(&self, p: &mut Painter, t: &Theme) {
        p.fill_rect(self.rect, t.base);
        p.stroke_rect(self.rect, if self.focused { t.highlight } else { t.border });
        p.text_in(self.rect, t.padding, &self.text, t.font_size, t.text);
        if self.focused {
            let before: String = self.text.chars().take(self.cursor).collect();
            let x = self.rect.x + t.padding + p.fonts.text_width(&before, t.font_size);
            p.fill_rect(Rect::new(x, self.rect.y + 4.0, 1.0, self.rect.h - 8.0), t.text);
        }
    }
    fn event(&mut self, ev: &Event, ctx: &mut Ctx) -> bool {
        if !self.focused { return false; }
        match ev {
            Event::Text(s) => { let b = self.byte(self.cursor); self.text.insert_str(b, s); self.cursor += s.chars().count(); }
            Event::KeyDown { key, .. } => match key {
                Key::Backspace if self.cursor > 0 => { self.cursor -= 1; let b = self.byte(self.cursor); self.text.remove(b); }
                Key::Delete if self.cursor < self.text.chars().count() => { let b = self.byte(self.cursor); self.text.remove(b); }
                Key::Left => self.cursor = self.cursor.saturating_sub(1),
                Key::Right => self.cursor = (self.cursor + 1).min(self.text.chars().count()),
                Key::Home => self.cursor = 0,
                Key::End => self.cursor = self.text.chars().count(),
                Key::Enter => { if let Some(mut f) = self.on_submit.take() { f(&self.text.clone(), ctx); self.on_submit = Some(f); } }
                _ => return false,
            },
            _ => return false,
        }
        ctx.request_redraw(); true
    }
}
