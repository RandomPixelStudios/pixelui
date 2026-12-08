//! Colours and metrics. The defaults follow Qt's Fusion style, which PixelCommander used.
use crate::geom::Color;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub window: Color, pub window_text: Color, pub base: Color, pub alt_base: Color, pub text: Color,
    pub button: Color, pub button_text: Color, pub highlight: Color, pub highlighted_text: Color,
    pub border: Color, pub light: Color, pub mid: Color, pub dark: Color, pub disabled: Color,
    pub tooltip: Color, pub link: Color, pub shadow: Color,
    pub font_size: f32, pub row_height: f32, pub radius: f32, pub dark_mode: bool,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            window: Color::rgb(239, 239, 239), window_text: Color::rgb(0, 0, 0), base: Color::rgb(255, 255, 255),
            alt_base: Color::rgb(245, 245, 245), text: Color::rgb(0, 0, 0), button: Color::rgb(239, 239, 239),
            button_text: Color::rgb(0, 0, 0), highlight: Color::rgb(48, 140, 198), highlighted_text: Color::WHITE,
            border: Color::rgb(176, 176, 176), light: Color::WHITE, mid: Color::rgb(202, 202, 202), dark: Color::rgb(160, 160, 160),
            disabled: Color::rgb(150, 150, 150), tooltip: Color::rgb(255, 255, 220), link: Color::rgb(0, 100, 200),
            shadow: Color::rgba(0, 0, 0, 60), font_size: 13.0, row_height: 22.0, radius: 3.0, dark_mode: false,
        }
    }
    pub fn dark() -> Self {
        Self {
            window: Color::rgb(53, 53, 53), window_text: Color::rgb(230, 230, 230), base: Color::rgb(35, 35, 35),
            alt_base: Color::rgb(44, 44, 44), text: Color::rgb(230, 230, 230), button: Color::rgb(58, 58, 58),
            button_text: Color::rgb(230, 230, 230), highlight: Color::rgb(42, 130, 218), highlighted_text: Color::WHITE,
            border: Color::rgb(28, 28, 28), light: Color::rgb(75, 75, 75), mid: Color::rgb(70, 70, 70), dark: Color::rgb(30, 30, 30),
            disabled: Color::rgb(120, 120, 120), tooltip: Color::rgb(60, 60, 60), link: Color::rgb(90, 160, 255),
            shadow: Color::rgba(0, 0, 0, 120), dark_mode: true, ..Self::light()
        }
    }
    /// Light or dark depending on the desktop setting (best effort).
    pub fn system() -> Self { if crate::platform::prefers_dark() { Self::dark() } else { Self::light() } }
}
impl Default for Theme { fn default() -> Self { Self::light() } }
