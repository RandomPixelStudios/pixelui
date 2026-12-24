//! Run an [`App`] without a screen: feed it keys and mouse clicks, read back the text it draws. For tests.
use crate::{geom::Rect, input::{Button, KeyPress, Shortcut}, render::{self, Cmd}, run::{update, App}, theme::Theme, ui::{Frame, Shared, MAIN_WINDOW}, Mods};
use std::{collections::HashMap, time::Instant};

/// An app with its windows in memory. Input goes to [`Headless::target`] (the main window at first).
pub struct Headless<A: App> { pub app: A, sh: Shared, target: u64 }

impl<A: App> Headless<A> {
    /// The clipboard of this thread is one in memory from now on.
    pub fn new(app: A, w: f32, h: f32) -> Self {
        crate::platform::use_fake_clipboard();
        let mut frames = HashMap::new();
        frames.insert(MAIN_WINDOW, Frame::new((w, h)));
        let mut me = Self { app, target: MAIN_WINDOW, sh: Shared { frames, theme: Theme::light(), declared: Vec::new(), repaint_at: None, quit: false, title_changes: Vec::new(), file_drag: None } };
        me.frame(); me.frame();
        me
    }
    /// Draw one frame with the collected input.
    pub fn frame(&mut self) { update(&mut self.app, &mut self.sh); if !self.sh.frames.contains_key(&self.target) { self.target = MAIN_WINDOW; } }
    /// Input is handled in one frame, two more show the result (like the real event loop).
    fn settle(&mut self) { for _ in 0..3 { self.frame(); } }
    fn f(&mut self) -> &mut Frame { self.sh.frames.get_mut(&self.target).expect("window") }

    /// Titles of the open extra windows.
    pub fn windows(&self) -> Vec<String> { self.sh.declared.iter().map(|d| d.1.title.clone()).collect() }
    /// Send the input to the window whose title contains `title` ("" = main window). False if there is none.
    pub fn focus_window(&mut self, title: &str) -> bool {
        if title.is_empty() { self.target = MAIN_WINDOW; return true; }
        match self.sh.declared.iter().find(|d| d.1.title.contains(title)) { Some(d) => { self.target = d.0; true } None => false }
    }
    pub fn close_window(&mut self) { self.f().close_requested = true; self.settle(); }
    pub fn quit_requested(&self) -> bool { self.sh.quit }

    /// Queue a key press without drawing, like several keys that arrive between two frames.
    /// `text` is what the key types; without it a character key types itself.
    pub fn queue_key(&mut self, shortcut: &str, text: Option<&str>) {
        let s = Shortcut::parse(shortcut).unwrap_or_else(|| panic!("key {shortcut:?}"));
        self.before_key();
        let typed = match (text, s.key) {
            (Some(t), _) => t.to_string(),
            (None, crate::Key::Char(c)) if !s.mods.ctrl && !s.mods.alt => if s.mods.shift { c.to_uppercase().to_string() } else { c.to_string() },
            (None, crate::Key::Space) if !s.mods.any() => " ".into(),
            _ => String::new(),
        };
        let f = self.f();
        f.input.mods = s.mods;
        f.input.keys.push(KeyPress { key: s.key, mods: s.mods, repeat: false, used: false });
        f.input.text.push_str(&typed);
    }
    fn before_key(&mut self) { if self.f().input.has_events() { self.frame(); } }
    pub fn key(&mut self, shortcut: &str) { self.queue_key(shortcut, None); self.settle(); self.f().input.mods = Mods::NONE; }
    /// A key whose text differs from its name, e.g. Shift and "+" typing "*".
    pub fn key_text(&mut self, shortcut: &str, text: &str) { self.queue_key(shortcut, Some(text)); self.settle(); self.f().input.mods = Mods::NONE; }
    pub fn type_text(&mut self, s: &str) {
        for c in s.chars() {
            self.before_key();
            let f = self.f();
            f.input.keys.push(KeyPress { key: if c == ' ' { crate::Key::Space } else { crate::Key::Char(c.to_lowercase().next().unwrap_or(c)) }, mods: Mods { shift: c.is_uppercase(), ..Mods::NONE }, repeat: false, used: false });
            f.input.text.push(c);
        }
        self.settle();
    }

    pub fn move_mouse(&mut self, x: f32, y: f32) { self.f().input.mouse = Some((x, y)); self.frame(); }
    pub fn set_mods(&mut self, m: Mods) { self.f().input.mods = m; }
    pub fn press(&mut self, b: Button, double: bool) { let f = self.f(); f.input.pressed.push((b, double)); f.input.down[b as usize] = true; self.frame(); }
    pub fn release(&mut self, b: Button) { let f = self.f(); f.input.released.push(b); f.input.down[b as usize] = false; self.settle(); }
    pub fn click_at(&mut self, x: f32, y: f32) { self.move_mouse(x, y); self.press(Button::Left, false); self.release(Button::Left); }
    pub fn double_click_at(&mut self, x: f32, y: f32) { self.click_at(x, y); self.press(Button::Left, true); self.release(Button::Left); }
    pub fn right_click_at(&mut self, x: f32, y: f32) { self.move_mouse(x, y); self.press(Button::Right, false); self.release(Button::Right); }
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.move_mouse(from.0, from.1); self.press(Button::Left, false);
        self.move_mouse((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0); self.move_mouse(to.0, to.1); self.move_mouse(to.0, to.1);
        self.release(Button::Left);
    }
    pub fn wheel(&mut self, lines: f32) { self.f().input.wheel.1 += lines; self.settle(); }
    pub fn drop_files(&mut self, paths: Vec<std::path::PathBuf>) { self.f().input.dropped.extend(paths); self.settle(); }

    /// Every text drawn in the target window with its place, bottom layer first.
    pub fn texts(&self) -> Vec<(String, Rect)> {
        self.sh.frames[&self.target].layers.values().flatten().filter_map(|i| match &i.cmd {
            Cmd::Text { x, y, s, font, size, .. } => {
                let r = Rect::new(*x, *y, crate::text_width(*font, *size, s), crate::line_height(*font, *size));
                (!r.intersect(&i.clip).is_empty()).then(|| (s.clone(), r))
            }
            _ => None,
        }).collect()
    }
    pub fn shows(&self, text: &str) -> bool { self.texts().iter().any(|t| t.0.contains(text)) }
    /// The topmost place where exactly `text` is drawn.
    pub fn find(&self, text: &str) -> Option<(f32, f32)> { self.texts().iter().rev().find(|t| t.0 == text).map(|t| t.1.center()) }
    /// Click on the topmost `text`. False if it is not on the screen.
    pub fn click(&mut self, text: &str) -> bool { match self.find(text) { Some((x, y)) => { self.click_at(x, y); true } None => false } }

    /// Paint the target window: (width, height, RGBA).
    pub fn paint(&self) -> (u32, u32, Vec<u8>) {
        let f = &self.sh.frames[&self.target];
        let (w, h) = (f.size.0 as u32, f.size.1 as u32);
        let items: Vec<render::Item> = f.layers.values().flatten().cloned().collect();
        let mut pix = tiny_skia::Pixmap::new(w, h).expect("size");
        render::render(&mut pix, &items, 1.0, 0, h as i32);
        (w, h, pix.data().to_vec())
    }
    /// When the app wants to be drawn again.
    pub fn repaint_at(&self) -> Option<Instant> { self.sh.repaint_at }
}
