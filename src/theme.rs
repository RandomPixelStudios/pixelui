//! Colours and metrics.
use crate::geom::Color;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub window: Color, pub window_text: Color, pub base: Color, pub alt_base: Color, pub text: Color,
    pub button: Color, pub button_text: Color, pub highlight: Color, pub highlighted_text: Color,
    pub border: Color, pub light: Color, pub mid: Color, pub dark: Color, pub disabled: Color,
    pub tooltip: Color, pub link: Color, pub shadow: Color,
    /// Row under the cursor and other soft highlights, with the text on it.
    pub selection: Color, pub selection_text: Color,
    /// Row or control under the mouse; less important text.
    pub hover: Color, pub muted: Color,
    pub font_size: f32, pub row_height: f32, pub radius: f32, pub dark_mode: bool,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            window: Color::rgb(245, 245, 246), window_text: Color::rgb(26, 26, 27), base: Color::rgb(255, 255, 255),
            alt_base: Color::rgb(249, 249, 250), text: Color::rgb(26, 26, 27), button: Color::rgb(255, 255, 255),
            button_text: Color::rgb(26, 26, 27), highlight: Color::rgb(47, 47, 53), highlighted_text: Color::WHITE,
            selection: Color::rgb(234, 234, 235), selection_text: Color::rgb(26, 26, 27), hover: Color::rgb(241, 241, 242), muted: Color::rgb(108, 108, 109),
            border: Color::rgb(223, 223, 224), light: Color::WHITE, mid: Color::rgb(227, 227, 228), dark: Color::rgb(169, 169, 170),
            disabled: Color::rgb(158, 158, 159), tooltip: Color::rgb(36, 36, 37), link: Color::rgb(47, 47, 53),
            shadow: Color::rgba(0, 0, 0, 26), font_size: 13.0, row_height: 26.0, radius: 7.0, dark_mode: false,
        }
    }
    pub fn dark() -> Self {
        Self {
            window: Color::rgb(20, 20, 21), window_text: Color::rgb(234, 234, 235), base: Color::rgb(28, 28, 29),
            alt_base: Color::rgb(33, 33, 34), text: Color::rgb(234, 234, 235), button: Color::rgb(39, 39, 40),
            button_text: Color::rgb(234, 234, 235), highlight: Color::rgb(255, 207, 92), highlighted_text: Color::rgb(17, 17, 18),
            selection: Color::rgb(65, 60, 49), selection_text: Color::rgb(243, 243, 244), hover: Color::rgb(39, 39, 40), muted: Color::rgb(152, 152, 153),
            border: Color::rgb(53, 53, 54), light: Color::rgb(61, 61, 62), mid: Color::rgb(55, 55, 56), dark: Color::rgb(103, 103, 104),
            disabled: Color::rgb(107, 107, 108), tooltip: Color::rgb(56, 56, 57), link: Color::rgb(255, 207, 92),
            shadow: Color::rgba(0, 0, 0, 90), dark_mode: true, ..Self::light()
        }
    }
    /// Light or dark depending on the desktop setting (best effort).
    pub fn system() -> Self { if crate::platform::prefers_dark() { Self::dark() } else { Self::light() } }
}
impl Default for Theme { fn default() -> Self { Self::light() } }
