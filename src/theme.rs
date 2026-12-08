//! Colours and metrics. The defaults follow the Fusion look PixelCommander uses.
use tiny_skia::Color;

#[derive(Clone, Debug)]
pub struct Theme {
    pub window: Color, pub base: Color, pub alt_base: Color, pub text: Color, pub button: Color,
    pub button_text: Color, pub highlight: Color, pub highlighted_text: Color, pub border: Color,
    pub mid: Color, pub disabled_text: Color, pub font_size: f32, pub row_height: f32, pub padding: f32,
}

fn rgb(r: u8, g: u8, b: u8) -> Color { Color::from_rgba8(r, g, b, 255) }

impl Theme {
    pub fn light() -> Self {
        Self {
            window: rgb(239, 239, 239), base: rgb(255, 255, 255), alt_base: rgb(247, 247, 247),
            text: rgb(0, 0, 0), button: rgb(239, 239, 239), button_text: rgb(0, 0, 0),
            highlight: rgb(48, 140, 198), highlighted_text: rgb(255, 255, 255), border: rgb(180, 180, 180),
            mid: rgb(200, 200, 200), disabled_text: rgb(150, 150, 150), font_size: 14.0, row_height: 22.0, padding: 6.0,
        }
    }
    pub fn dark() -> Self {
        Self {
            window: rgb(53, 53, 53), base: rgb(35, 35, 35), alt_base: rgb(45, 45, 45),
            text: rgb(230, 230, 230), button: rgb(60, 60, 60), button_text: rgb(230, 230, 230),
            highlight: rgb(42, 130, 218), highlighted_text: rgb(255, 255, 255), border: rgb(25, 25, 25),
            mid: rgb(80, 80, 80), disabled_text: rgb(120, 120, 120), ..Self::light()
        }
    }
}
impl Default for Theme { fn default() -> Self { Self::light() } }
