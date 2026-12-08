# pixelqt

A small, self-rendering GUI toolkit for Rust, made by RandomPixelStudios for
[PixelCommander](https://github.com/RandomPixelStudios/PixelCommander).

No C++, no system toolkit: windows come from [winit](https://crates.io/crates/winit), pixels are drawn
with [tiny-skia](https://crates.io/crates/tiny-skia) and shown with
[softbuffer](https://crates.io/crates/softbuffer), and text is rendered with
[fontdue](https://crates.io/crates/fontdue). The default theme follows the Fusion look.

> Early stage. The API will change.

## Widgets so far

| Widget | What it does |
|---|---|
| `Label` | one line of text |
| `Button` | click callback, hover and pressed states |
| `TextInput` | single-line editing, cursor, submit on Enter |
| `ListView` | scrollable list with a keyboard cursor, activate on Enter or double click |
| `Row` / `Column` | layout: fixed-size children get their size hint, the rest share the space |

Tab and Shift+Tab move the keyboard focus, and clicking a widget focuses it. Light and dark themes are included.

## Example

```rust
use pixelqt::prelude::*;

fn main() {
    App::new("Hello").size(400, 200).run(
        Column::new()
            .push(Label::new("Hello, pixelqt!"))
            .push(Button::new("Quit").on_click(|ctx| ctx.quit())),
    );
}
```

```sh
cargo run --example two_panels
```

Fonts are loaded from common system locations. Set `PIXELQT_FONT=/path/to/font.ttf` to choose one yourself.

## License

MIT
