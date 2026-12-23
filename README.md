# pixelui

A self-rendering, immediate-mode GUI toolkit for Rust, made by RandomPixelStudios for
[PixelCommander](https://github.com/RandomPixelStudios/PixelCommander).

No C++, no system toolkit: windows come from [winit](https://crates.io/crates/winit), pixels are drawn
with [tiny-skia](https://crates.io/crates/tiny-skia) and shown with
[softbuffer](https://crates.io/crates/softbuffer), and text is rendered with
[fontdue](https://crates.io/crates/fontdue). The default theme is flat and neutral, light or dark.

> Early stage. The API will change.

## How it works

pixelui is **immediate mode**: every frame your `App::update` draws the whole UI into a `Ui`, and each
widget call returns what happened (clicked, changed, …). Your own structs hold the state, with no callbacks
and no `Rc<RefCell<…>>`. Layout works by cutting rectangles (`take_top`, `split_h`, `split_v`, …).
pixelui redraws only when something changed, and a `Waker` lets background threads trigger a frame.

## Widgets

| | |
|---|---|
| Text | `label`, `label_wrapped`, `link`, `tooltip` |
| Buttons | `button`, `button_default`, `tool_button`, `checkbox`, `radio`, `dialog_buttons` |
| Input | `text_edit` (selection, clipboard, password), `combo`, `combo_edit` (with history), `text_area` (multi-line editor with undo/redo, search and replace, line numbers, word wrap) |
| Lists | `table` (virtual rows, resizable columns, sortable header, keyboard cursor), `list_box`, scroll bars |
| Menus | `menu_bar`, popup and context menus with sub-menus, check items, keyboard navigation |
| Numbers & switches | `slider`, `spin_box`, `toggle`, `progress`, `spinner` |
| Trees | `tree` with `TreeItem` / `TreeState` (expand/collapse with mouse and arrow keys, icons) |
| Containers | `modal` dialogs (stackable, movable), `tab_bar`, `splitter`, `group_box`, `scroll_area` |
| Layout | rectangle cutting (`take_top`, `split_h`, …) plus `row` and `form_row` for forms |
| Dialogs | `FileDialog` (open, save, choose folder; filters, hidden files), `toast` notifications |
| Windows | `ui.window(...)` opens more OS windows |

Also included: embedded Inter and DejaVu fonts with system fallbacks for CJK, light/dark/system themes, HiDPI,
clipboard, file drag and drop into the window, and images.

## Examples

`cargo run --example gallery` shows the basic widgets, `cargo run --example showcase` the newer ones
(scroll area, slider, spin box, toggle, spinner, toast, tree, file dialog).

## Example

```rust
use pixelui::*;

struct Hello { clicks: u32 }

impl App for Hello {
    fn update(&mut self, ui: &mut Ui) {
        let row = ui.take_top(30.0);
        if ui.button(row.cut_left(120.0).0, "Click me").clicked { self.clicks += 1; }
        let row = ui.take_top(24.0);
        ui.label(row, &format!("Clicked {} times", self.clicks));
    }
}

fn main() {
    pixelui::run(WindowSpec::new("Hello", 400.0, 200.0), Theme::system(), |_| Hello { clicks: 0 });
}
```

```sh
cargo run --example gallery
```

Set `PIXELUI_DEBUG=1` to log window events.

## License

MIT. The embedded fonts are under their own free licenses, see `fonts/LICENSE-Inter` and `fonts/LICENSE-DejaVu`.
