//! pixelui – a self-rendering, immediate-mode GUI toolkit for Rust.
//!
//! Windows come from `winit`, pixels are drawn with `tiny-skia` and shown with `softbuffer`, text is
//! rendered with `fontdue` using the embedded DejaVu fonts. No C++, no system toolkit.
//!
//! Every frame your [`App::update`] draws the whole UI into a [`Ui`]; widgets return what happened
//! (clicked, changed, …). Your own structs hold the state.
//!
//! ```no_run
//! use pixelui::*;
//! struct Hello { n: u32 }
//! impl App for Hello {
//!     fn update(&mut self, ui: &mut Ui) {
//!         let r = ui.take_top(30.0);
//!         if ui.button(r.cut_left(120.0).0, "Click me").clicked { self.n += 1; }
//!         let r = ui.take_top(24.0);
//!         ui.label(r, &format!("Clicked {} times", self.n));
//!     }
//! }
//! fn main() { pixelui::run(WindowSpec::new("Hello", 400.0, 200.0), Theme::system(), |_| Hello { n: 0 }); }
//! ```

mod fonts;
mod geom;
mod headless;
mod image;
mod input;
mod platform;
mod render;
mod run;
mod theme;
mod ui;
mod widgets;

#[cfg(all(unix, not(target_os = "macos")))]
mod xdnd;
#[cfg(all(unix, not(target_os = "macos")))]
mod wldnd;
#[cfg(all(unix, not(target_os = "macos")))]
mod fileclip;
#[cfg(windows)]
mod windnd;
#[cfg(all(unix, not(target_os = "macos")))]
mod xclip;
pub use fonts::{char_at_x, elide, line_height, text_width, FontId};
pub use geom::{Color, Len, Rect};
pub use headless::Headless;
pub use image::Image;
pub use input::{Button, Input, Key, Mods, Shortcut};
pub use platform::{clipboard, clipboard_files, clipboard_files_cut, prefers_dark, set_clipboard, set_clipboard_files, set_clipboard_image, set_clipboard_files_cut};
pub use run::{backend_name, run, App, Waker};
pub use theme::Theme;
pub use ui::{layer, wrap_text, Cursor, Id, Response, Ui, WindowSpec};
pub use widgets::*;
