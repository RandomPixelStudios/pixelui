use crate::{event::Event, painter::{Painter, Rect}, theme::Theme, widget::{Ctx, Widget}};

pub struct Button { text: String, rect: Rect, pressed: bool, hover: bool, on_click: Option<Box<dyn FnMut(&mut Ctx)>> }
impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), rect: Rect::default(), pressed: false, hover: false, on_click: None }
    }
    pub fn on_click(mut self, f: impl FnMut(&mut Ctx) + 'static) -> Self { self.on_click = Some(Box::new(f)); self }
}
impl Widget for Button {
    fn size_hint(&self, t: &Theme) -> (Option<f32>, Option<f32>) {
        (Some(self.text.chars().count() as f32 * t.font_size * 0.6 + 4.0 * t.padding), Some(t.row_height + 6.0))
    }
    fn layout(&mut self, r: Rect) { self.rect = r; }
    fn rect(&self) -> Rect { self.rect }
    fn paint(&self, p: &mut Painter, t: &Theme) {
        let bg = if self.pressed { t.mid } else if self.hover { t.alt_base } else { t.button };
        p.fill_rect(self.rect, bg);
        p.stroke_rect(self.rect, t.border);
        let w = p.fonts.text_width(&self.text, t.font_size);
        p.text_in(self.rect, (self.rect.w - w) / 2.0, &self.text, t.font_size, t.button_text);
    }
    fn event(&mut self, ev: &Event, ctx: &mut Ctx) -> bool {
        match *ev {
            Event::MouseMove { x, y } => {
                let h = self.rect.contains(x, y);
                if h != self.hover { self.hover = h; ctx.request_redraw(); }
                false
            }
            Event::MouseDown { x, y, button: 0, .. } if self.rect.contains(x, y) => { self.pressed = true; ctx.request_redraw(); true }
            Event::MouseUp { x, y, button: 0 } if self.pressed => {
                self.pressed = false; ctx.request_redraw();
                if self.rect.contains(x, y) { if let Some(f) = self.on_click.as_mut() { f(ctx); } }
                true
            }
            _ => false,
        }
    }
}
