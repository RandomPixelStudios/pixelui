use crate::{painter::{Painter, Rect}, theme::Theme, widget::Widget};

pub struct Label { text: String, rect: Rect }
impl Label {
    pub fn new(text: impl Into<String>) -> Self { Self { text: text.into(), rect: Rect::default() } }
    pub fn set_text(&mut self, t: impl Into<String>) { self.text = t.into(); }
}
impl Widget for Label {
    fn size_hint(&self, t: &Theme) -> (Option<f32>, Option<f32>) { (None, Some(t.row_height)) }
    fn layout(&mut self, r: Rect) { self.rect = r; }
    fn rect(&self) -> Rect { self.rect }
    fn paint(&self, p: &mut Painter, t: &Theme) { p.text_in(self.rect, 2.0, &self.text, t.font_size, t.text); }
}
