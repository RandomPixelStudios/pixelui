//! The `Widget` trait and the context handed to widgets.
use crate::{event::Event, painter::{Painter, Rect}, theme::Theme};

#[derive(Clone, Copy, Debug, Default)]
pub struct Size { pub w: f32, pub h: f32 }

/// Per-frame context: theme, and flags a widget sets to ask the app for work.
pub struct Ctx<'a> {
    pub theme: &'a Theme,
    pub(crate) redraw: bool,
    pub(crate) quit: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(theme: &'a Theme) -> Self { Self { theme, redraw: false, quit: false } }
    pub fn request_redraw(&mut self) { self.redraw = true; }
    pub fn quit(&mut self) { self.quit = true; }
}

pub trait Widget {
    /// Preferred size; `None` in a dimension means "stretch".
    fn size_hint(&self, theme: &Theme) -> (Option<f32>, Option<f32>);
    fn layout(&mut self, rect: Rect);
    fn rect(&self) -> Rect;
    fn paint(&self, p: &mut Painter, theme: &Theme);
    /// Return true if the event was consumed.
    fn event(&mut self, _ev: &Event, _ctx: &mut Ctx) -> bool { false }
    /// Can this widget take keyboard focus?
    fn focusable(&self) -> bool { false }
    fn set_focus(&mut self, _focused: bool) {}
    /// Visit focusable descendants (containers override this).
    fn children_mut(&mut self) -> Vec<&mut dyn Widget> { Vec::new() }
}
