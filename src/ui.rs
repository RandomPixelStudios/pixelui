//! The immediate-mode `Ui`: layout regions, painting, interaction, focus, layers and windows.
use crate::{fonts::{self, FontId}, geom::{Color, Rect}, image::Image, input::{Button, Input, Key, Mods},
    render::{Cmd, Item}, theme::Theme};
use std::{any::Any, collections::HashMap, hash::{Hash, Hasher}, path::PathBuf, time::{Duration, Instant}};

/// Stable widget identity across frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Id(pub u64);

impl Id {
    pub fn new(v: impl Hash) -> Self { let mut h = std::collections::hash_map::DefaultHasher::new(); v.hash(&mut h); Id(h.finish()) }
    pub fn with(self, v: impl Hash) -> Self { Id::new((self.0, v)) }
}

/// Paint layers, bottom to top.
pub mod layer { pub const BASE: u8 = 0; pub const POPUP: u8 = 1; pub const MODAL: u8 = 2; pub const TOOLTIP: u8 = 250; }

/// Mouse cursor shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Cursor { #[default] Default, Pointer, Text, ResizeH, ResizeV, Wait, Move, NotAllowed, Hidden }

#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    pub rect: Rect,
    pub hovered: bool,
    /// Left button pressed this frame on the widget.
    pub pressed: bool,
    /// Left button released on the widget after being pressed on it.
    pub clicked: bool,
    pub double_clicked: bool,
    pub right_clicked: bool,
    pub middle_clicked: bool,
    /// Left button is held after being pressed on the widget.
    pub held: bool,
    /// Mouse moved more than a few pixels while held (drag in progress).
    pub dragging: bool,
    pub drag_delta: (f32, f32),
    pub mods: Mods,
}

/// Settings for a window declared with [`Ui::window`].
#[derive(Clone, Debug, PartialEq)]
pub struct WindowSpec { pub title: String, pub size: (f32, f32), pub min_size: (f32, f32), pub resizable: bool, pub maximized: bool, pub icon: Option<(u32, u32, Vec<u8>)>, pub app_id: String }

impl WindowSpec {
    pub fn new(title: impl Into<String>, w: f32, h: f32) -> Self {
        Self { title: title.into(), size: (w, h), min_size: (200.0, 120.0), resizable: true, maximized: false, icon: None, app_id: "pixelui".into() }
    }
    pub fn maximized(mut self, m: bool) -> Self { self.maximized = m; self }
    /// Wayland app_id / X11 WM_CLASS; must match the .desktop file name so the desktop shows its icon.
    pub fn app_id(mut self, id: impl Into<String>) -> Self { self.app_id = id.into(); self }
    pub fn icon(mut self, w: u32, h: u32, rgba: Vec<u8>) -> Self { self.icon = Some((w, h, rgba)); self }
}

#[derive(Default)]
pub(crate) struct Memory {
    states: HashMap<Id, Box<dyn Any>>,
    pub focus: Option<Id>,
    pub active: Option<(Id, Button)>,
    pub press_pos: (f32, f32),
    pub blockers_prev: Vec<(u8, Rect)>,
    pub blockers: Vec<(u8, Rect)>,
    pub key_layer_prev: u8,
    pub key_layer: u8,
    pub focus_order: Vec<Id>,
    pub focus_order_prev: Vec<Id>,
    pub focus_seen: bool,
    pub tooltip: Option<(Id, Instant)>,
    pub toasts: Vec<(String, Instant)>,
}

pub(crate) struct Frame {
    pub input: Input,
    pub layers: std::collections::BTreeMap<u8, Vec<Item>>,
    pub prev: Vec<Item>,
    pub size: (f32, f32),
    pub mem: Memory,
    pub close_requested: bool,
    pub cursor: Cursor,
    pub title: String,
    pub maximized: bool,
    pub fullscreen: bool,
}

impl Frame {
    pub fn new(size: (f32, f32)) -> Self {
        Self { input: Input { focused: true, ..Default::default() }, layers: Default::default(), prev: Vec::new(), size,
            mem: Memory::default(), close_requested: false, cursor: Cursor::Default, title: String::new(), maximized: false, fullscreen: false }
    }
}

pub(crate) struct Shared {
    pub frames: HashMap<u64, Frame>,
    pub theme: Theme,
    pub declared: Vec<(u64, WindowSpec)>,
    pub repaint_at: Option<Instant>,
    pub quit: bool,
    pub title_changes: Vec<(u64, String)>,
    /// Files to drag out of the window to other programs (see [`Ui::start_file_drag`]).
    pub file_drag: Option<Vec<std::path::PathBuf>>,
}

pub const MAIN_WINDOW: u64 = 0;

pub struct Ui<'a> {
    pub(crate) s: &'a mut Shared,
    pub(crate) win: u64,
    /// The region this Ui lays out into.
    pub rect: Rect,
    pub(crate) clip: Rect,
    pub(crate) layer: u8,
    pub(crate) enabled: bool,
}

impl<'a> Ui<'a> {
    pub(crate) fn f(&mut self) -> &mut Frame { self.s.frames.get_mut(&self.win).expect("pixelui: frame") }
    pub(crate) fn fr(&self) -> &Frame { &self.s.frames[&self.win] }

    // ---------------------------------------------------------------- regions

    /// A child Ui for `rect` (clipped to it) on the same layer.
    pub fn child(&mut self, rect: Rect) -> Ui<'_> {
        let clip = self.clip.intersect(&rect);
        Ui { s: &mut *self.s, win: self.win, rect, clip, layer: self.layer, enabled: self.enabled }
    }
    /// A child Ui for `rect` that is not clipped by the parent (popups).
    pub fn child_unclipped(&mut self, rect: Rect, layer: u8) -> Ui<'_> {
        let full = self.window_rect();
        Ui { s: &mut *self.s, win: self.win, rect, clip: rect.intersect(&full), layer, enabled: self.enabled }
    }
    pub fn scope<R>(&mut self, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R { f(&mut self.child(rect)) }
    /// Disable interaction for everything drawn by `f`.
    pub fn disabled<R>(&mut self, disabled: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
        let (r, clip, en) = (self.rect, self.clip, self.enabled); let mut c = self.child(r); c.clip = clip; c.enabled = en && !disabled; f(&mut c)
    }
    pub fn is_enabled(&self) -> bool { self.enabled }
    pub fn take_top(&mut self, h: f32) -> Rect { let (a, b) = self.rect.cut_top(h); self.rect = b; a }
    pub fn take_bottom(&mut self, h: f32) -> Rect { let (a, b) = self.rect.cut_bottom(h); self.rect = b; a }
    pub fn take_left(&mut self, w: f32) -> Rect { let (a, b) = self.rect.cut_left(w); self.rect = b; a }
    pub fn take_right(&mut self, w: f32) -> Rect { let (a, b) = self.rect.cut_right(w); self.rect = b; a }
    pub fn clip_rect(&self) -> Rect { self.clip }
    pub fn window_rect(&self) -> Rect { let s = self.fr().size; Rect::new(0.0, 0.0, s.0, s.1) }
    pub fn layer(&self) -> u8 { self.layer }

    // ---------------------------------------------------------------- style

    pub fn theme(&self) -> &Theme { &self.s.theme }
    pub fn set_theme(&mut self, t: Theme) { if self.s.theme != t { self.s.theme = t; self.repaint(); } }
    /// Draw something with other colours.
    pub fn with_theme<R>(&mut self, t: Theme, f: impl FnOnce(&mut Ui) -> R) -> R { let old = std::mem::replace(&mut self.s.theme, t); let r = f(self); self.s.theme = old; r }
    pub fn font_size(&self) -> f32 { self.s.theme.font_size }
    pub fn row_height(&self) -> f32 { self.s.theme.row_height }
    pub fn text_width(&self, s: &str) -> f32 { fonts::text_width(FontId::Sans, self.font_size(), s) }

    // ---------------------------------------------------------------- painting

    fn push(&mut self, cmd: Cmd) {
        let clip = self.clip; let l = self.layer as usize;
        self.f().layers.entry(l as u8).or_default().push(Item { cmd, clip });
    }
    pub fn fill(&mut self, r: Rect, c: Color) { if c.a > 0 && !r.is_empty() { self.push(Cmd::Fill { r, c, radius: 0.0 }) } }
    pub fn fill_rounded(&mut self, r: Rect, c: Color, radius: f32) { if c.a > 0 { self.push(Cmd::Fill { r, c, radius }) } }
    pub fn stroke(&mut self, r: Rect, c: Color) { self.push(Cmd::Stroke { r, c, w: 1.0, radius: 0.0 }) }
    pub fn stroke_rounded(&mut self, r: Rect, c: Color, w: f32, radius: f32) { self.push(Cmd::Stroke { r, c, w, radius }) }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Color, w: f32) { self.push(Cmd::Line { a, b, c, w }) }
    pub fn hline(&mut self, x0: f32, x1: f32, y: f32, c: Color) { self.fill(Rect::new(x0, y, x1 - x0, 1.0), c) }
    pub fn vline(&mut self, x: f32, y0: f32, y1: f32, c: Color) { self.fill(Rect::new(x, y0, 1.0, y1 - y0), c) }
    pub fn polygon(&mut self, pts: Vec<(f32, f32)>, c: Color) { self.push(Cmd::Poly { pts, c }) }
    pub fn image(&mut self, r: Rect, img: &Image) { self.push(Cmd::Image { r, img: img.clone(), smooth: true }) }
    pub fn image_pixelated(&mut self, r: Rect, img: &Image) { self.push(Cmd::Image { r, img: img.clone(), smooth: false }) }
    /// Draw text with its top-left corner at (x, y).
    pub fn text_at(&mut self, x: f32, y: f32, s: &str, font: FontId, size: f32, c: Color) {
        // far outside the visible part (long texts in scroll areas)
        if y > self.clip.bottom() || y + size * 2.0 < self.clip.y { return; }
        if !s.is_empty() { self.push(Cmd::Text { x, y, s: s.to_string(), font, size, c }) }
    }
    /// Text in `r`, vertically centred; `align` 0 = left, 0.5 = centre, 1 = right; elided with "…" if too long.
    pub fn text_in(&mut self, r: Rect, s: &str, font: FontId, size: f32, c: Color, align: f32) {
        let s = fonts::elide(font, size, s, r.w);
        let w = fonts::text_width(font, size, &s);
        let h = fonts::line_height(font, size);
        let clip = self.clip; self.clip = clip.intersect(&r.expand(1.0));
        self.text_at(r.x + (r.w - w) * align, r.y + (r.h - h) / 2.0, &s, font, size, c);
        self.clip = clip;
    }
    /// Plain label text in the theme's font, left aligned and vertically centred.
    pub fn label(&mut self, r: Rect, s: &str) {
        let c = if self.enabled { self.s.theme.window_text } else { self.s.theme.disabled };
        let fs = self.font_size(); self.text_in(r, s, FontId::Sans, fs, c, 0.0)
    }
    pub fn label_bold(&mut self, r: Rect, s: &str) { let (c, fs) = (self.s.theme.window_text, self.font_size()); self.text_in(r, s, FontId::Bold, fs, c, 0.0) }
    pub fn label_color(&mut self, r: Rect, s: &str, c: Color) { let fs = self.font_size(); self.text_in(r, s, FontId::Sans, fs, c, 0.0) }
    /// Multi-line text wrapped at word boundaries; returns the height used.
    pub fn label_wrapped(&mut self, r: Rect, s: &str, c: Color) -> f32 {
        let fs = self.font_size(); let lh = fonts::line_height(FontId::Sans, fs) + 2.0;
        let lines = wrap_text(s, FontId::Sans, fs, r.w);
        for (i, l) in lines.iter().enumerate() { self.text_at(r.x, r.y + i as f32 * lh, l, FontId::Sans, fs, c); }
        lines.len() as f32 * lh
    }
    /// Sunken frame (like a list or text field border).
    pub fn frame_sunken(&mut self, r: Rect, focused: bool) {
        let t = self.s.theme.clone();
        self.fill_rounded(r, t.base, t.radius);
        self.stroke_rounded(r, if focused { t.highlight } else { t.border }, 1.0, t.radius);
    }
    /// Raised panel background.
    pub fn panel(&mut self, r: Rect) { let t = self.s.theme.clone(); self.fill(r, t.window); self.stroke(r, t.border); }

    // ---------------------------------------------------------------- input

    pub fn input(&self) -> &Input { &self.fr().input }
    pub fn mouse(&self) -> Option<(f32, f32)> { self.fr().input.mouse }
    pub fn mods(&self) -> Mods { self.fr().input.mods }
    pub(crate) fn keys_allowed(&self) -> bool { self.layer >= self.fr().mem.key_layer_prev && self.enabled }

    /// Was this exact key combination pressed? Consumes it.
    pub fn key(&mut self, key: Key, mods: Mods) -> bool {
        if !self.keys_allowed() { return false; }
        for k in self.f().input.keys.iter_mut() {
            if !k.used && k.key == key && k.mods == mods { k.used = true; return true; }
        }
        false
    }
    /// Key pressed with any modifiers; returns the modifiers and consumes it.
    pub fn key_any(&mut self, key: Key) -> Option<Mods> {
        if !self.keys_allowed() { return None; }
        for k in self.f().input.keys.iter_mut() { if !k.used && k.key == key { k.used = true; return Some(k.mods); } }
        None
    }
    /// Unconsumed key presses this frame (index, key, mods). Consume with [`Ui::consume_key`].
    pub fn pending_keys(&self) -> Vec<(usize, Key, Mods)> {
        if !self.keys_allowed() { return Vec::new(); }
        self.fr().input.keys.iter().enumerate().filter(|(_, k)| !k.used).map(|(i, k)| (i, k.key, k.mods)).collect()
    }
    pub fn consume_key(&mut self, i: usize) { if let Some(k) = self.f().input.keys.get_mut(i) { k.used = true; } }
    /// Take the text typed this frame.
    pub fn take_text(&mut self) -> String { if !self.keys_allowed() { return String::new(); } std::mem::take(&mut self.f().input.text) }
    pub fn peek_text(&self) -> &str { if !self.keys_allowed() { "" } else { &self.fr().input.text } }
    /// Take the wheel movement if the mouse is over `r` (lines; positive = up).
    pub fn take_wheel(&mut self, r: Rect) -> (f32, f32) {
        if !self.hover_allowed(r) { return (0.0, 0.0); }
        std::mem::take(&mut self.f().input.wheel)
    }
    /// Files dropped onto the window this frame.
    pub fn take_dropped(&mut self) -> Vec<PathBuf> { std::mem::take(&mut self.f().input.dropped) }

    /// Is the mouse over `r`, inside the clip and not covered by a higher layer?
    pub fn hover_allowed(&self, r: Rect) -> bool {
        let Some((x, y)) = self.fr().input.mouse else { return false };
        if !self.enabled || !r.intersect(&self.clip).contains(x, y) { return false; }
        !self.fr().mem.blockers_prev.iter().any(|(l, b)| *l > self.layer && b.contains(x, y))
    }
    /// Mark `r` as covering lower layers (popups, dialogs).
    pub fn block(&mut self, r: Rect) { let l = self.layer; self.f().mem.blockers.push((l, r)); }
    /// Route keyboard input only to this layer and above (for menus and dialogs).
    pub fn grab_keys(&mut self) { let l = self.layer; let m = &mut self.f().mem; m.key_layer = m.key_layer.max(l); }

    pub fn interact(&mut self, r: Rect, id: Id) -> Response {
        let hovered = self.hover_allowed(r);
        let f = self.f();
        let inp = &f.input;
        let mut resp = Response { rect: r, hovered, mods: inp.mods, ..Default::default() };
        if hovered {
            for (b, dbl) in &inp.pressed {
                match b {
                    Button::Left => { resp.pressed = true; resp.double_clicked |= *dbl; }
                    Button::Right => resp.right_clicked = true,
                    Button::Middle => resp.middle_clicked = true,
                }
            }
            if resp.pressed { f.mem.active = Some((id, Button::Left)); f.mem.press_pos = inp.mouse.unwrap_or_default(); }
        }
        if let Some((aid, Button::Left)) = f.mem.active {
            if aid == id {
                let m = inp.mouse.unwrap_or(f.mem.press_pos);
                resp.drag_delta = (m.0 - f.mem.press_pos.0, m.1 - f.mem.press_pos.1);
                if inp.is_released(Button::Left) {
                    resp.clicked = hovered;
                    f.mem.active = None;
                } else {
                    resp.held = true;
                    resp.dragging = resp.drag_delta.0.abs() + resp.drag_delta.1.abs() > 4.0;
                }
            }
        }
        resp
    }
    /// Is any widget currently held with the mouse?
    pub fn any_active(&self) -> bool { self.fr().mem.active.is_some() }

    // ---------------------------------------------------------------- focus

    pub fn has_focus(&self, id: Id) -> bool { self.fr().mem.focus == Some(id) && self.fr().input.focused }
    pub fn focused_id(&self) -> Option<Id> { self.fr().mem.focus }
    pub fn request_focus(&mut self, id: Id) { if self.f().mem.focus != Some(id) { self.f().mem.focus = Some(id); self.repaint(); } }
    pub fn clear_focus(&mut self) { self.f().mem.focus = None; }
    /// Register `id` for Tab navigation (call each frame, in visual order).
    pub fn focusable(&mut self, id: Id) {
        let m = &mut self.f().mem; m.focus_order.push(id); if m.focus == Some(id) { m.focus_seen = true; }
    }
    /// Let the default button of the dialog react as if Enter was pressed there (for a list that used the key).
    pub fn submit(&mut self) { let l = self.layer; self.f().input.submitted = Some(l); }
    pub(crate) fn take_submit(&mut self) -> bool {
        // not a dialog that only opened because of this Enter
        let l = self.layer;
        self.keys_allowed() && self.f().input.submitted.take_if(|s| *s == l).is_some()
    }
    /// Let this window fill the whole screen, without a frame.
    pub fn set_fullscreen(&mut self, on: bool) { self.f().fullscreen = on; }
    pub fn is_fullscreen(&self) -> bool { self.fr().fullscreen }
    /// Is this window maximized?
    pub fn is_maximized(&self) -> bool { self.fr().maximized }
    pub fn window_has_focus(&self) -> bool { self.fr().input.focused }

    // ---------------------------------------------------------------- state & control

    /// Per-widget state that lives across frames.
    pub fn state<T: Default + 'static>(&mut self, id: Id) -> &mut T {
        let e = self.f().mem.states.entry(id).or_insert_with(|| Box::new(T::default()));
        if !e.is::<T>() { *e = Box::new(T::default()); }
        e.downcast_mut::<T>().unwrap()
    }
    pub fn remove_state(&mut self, id: Id) { self.f().mem.states.remove(&id); }
    pub fn repaint(&mut self) { self.s.repaint_at = Some(Instant::now()); }
    pub fn repaint_after(&mut self, d: Duration) {
        let t = Instant::now() + d;
        self.s.repaint_at = Some(self.s.repaint_at.map_or(t, |o| o.min(t)));
    }
    /// End the application.
    pub fn quit(&mut self) { self.s.quit = true; }
    /// Start dragging files out of the window, to other programs (call while the left button is held).
    /// Over this window nothing happens, so internal drag & drop keeps working. X11 only for now.
    pub fn start_file_drag(&mut self, paths: Vec<std::path::PathBuf>) { if !paths.is_empty() { self.s.file_drag = Some(paths); } }
    pub fn set_cursor(&mut self, c: Cursor) { self.f().cursor = c; }
    /// The user clicked the close button of this window (main window: see [`crate::App::on_close`]).
    pub fn close_requested(&self) -> bool { self.fr().close_requested }
    pub fn set_title(&mut self, t: &str) {
        if self.fr().title != t { let w = self.win; self.f().title = t.to_string(); self.s.title_changes.push((w, t.to_string())); }
    }

    /// Declare a separate OS window. Draw its contents in `f`. Returns false when the user closed it
    /// (stop declaring it then). The key identifies the window across frames.
    pub fn window(&mut self, key: impl Hash, spec: WindowSpec, f: impl FnOnce(&mut Ui)) -> bool {
        let k = Id::new(("pixelui-window", Id::new(key).0)).0;
        self.s.declared.push((k, spec.clone()));
        let fr = self.s.frames.entry(k).or_insert_with(|| { let mut fr = Frame::new(spec.size); fr.title = spec.title.clone(); fr });
        // the close request stays visible to the content (ui.close_requested()) for this frame,
        // so it can veto it (e.g. ask to save); it is cleared afterwards
        let size = fr.size;
        let full = Rect::new(0.0, 0.0, size.0, size.1);
        let mut ui = Ui { s: &mut *self.s, win: k, rect: full, clip: full, layer: layer::BASE, enabled: true };
        let bg = ui.theme().window; ui.fill(full, bg);
        f(&mut ui);
        ui.draw_toasts();
        if let Some(fr) = self.s.frames.get_mut(&k) { fr.close_requested = false; }
        true
    }
}

/// Greedy word wrap.
pub fn wrap_text(s: &str, font: FontId, size: f32, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if fonts::text_width(font, size, &cand) > w && !line.is_empty() { out.push(std::mem::take(&mut line)); line = word.to_string(); }
            else { line = cand; }
        }
        out.push(line);
    }
    out
}
