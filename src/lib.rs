//! pixelqt – a small, self-rendering GUI toolkit for Rust.
//!
//! Windows come from `winit`, pixels are drawn with `tiny-skia` and presented with
//! `softbuffer`, text is rasterised with `fontdue`. No C++ and no system toolkit.
//!
//! ```no_run
//! use pixelqt::prelude::*;
//! App::new("Hello").run(Column::new().push(Label::new("Hello, pixelqt!")));
//! ```

pub mod app;
pub mod event;
pub mod painter;
pub mod theme;
pub mod widget;
pub mod widgets;

pub mod prelude {
    pub use crate::app::App;
    pub use crate::event::{Event, Key, Modifiers};
    pub use crate::painter::{Painter, Rect};
    pub use crate::theme::Theme;
    pub use crate::widget::{Ctx, Size, Widget};
    pub use crate::widgets::*;
}
