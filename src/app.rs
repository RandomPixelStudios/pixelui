//! Window + event loop. Translates winit events, manages focus, renders the widget tree.
use crate::{event::{Event, Key, Modifiers}, painter::{Fonts, Painter, Rect}, theme::Theme, widget::{Ctx, Widget}};
use std::{num::NonZeroU32, rc::Rc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop}, keyboard::{Key as WKey, NamedKey}, window::{Window, WindowId}};

pub struct App { title: String, size: (u32, u32), theme: Theme }

impl App {
    pub fn new(title: impl Into<String>) -> Self { Self { title: title.into(), size: (1000, 650), theme: Theme::default() } }
    pub fn size(mut self, w: u32, h: u32) -> Self { self.size = (w, h); self }
    pub fn theme(mut self, t: Theme) -> Self { self.theme = t; self }
    /// Open the window and run until it is closed.
    pub fn run(self, root: impl Widget + 'static) {
        let el = EventLoop::new().expect("pixelqt: cannot create event loop");
        let mut state = State { app: self, root: Box::new(root), win: None, fonts: Fonts::load(), mouse: (0.0, 0.0),
            mods: Modifiers::default(), focus: 0, last_click: None };
        el.run_app(&mut state).expect("pixelqt: event loop failed");
    }
}

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct State {
    app: App, root: Box<dyn Widget>, win: Option<(Rc<Window>, Surface)>, fonts: Fonts,
    mouse: (f32, f32), mods: Modifiers, focus: usize, last_click: Option<(Instant, f32, f32)>,
}

/// Depth-first walk over focusable widgets, passing each one's index.
fn visit(w: &mut dyn Widget, n: &mut usize, f: &mut dyn FnMut(usize, &mut dyn Widget)) {
    if w.focusable() { f(*n, &mut *w); *n += 1; }
    for c in w.children_mut() { visit(c, n, f); }
}

impl State {
    fn each_focusable(&mut self, mut f: impl FnMut(usize, &mut dyn Widget)) -> usize {
        let mut n = 0;
        visit(self.root.as_mut(), &mut n, &mut f);
        n
    }
    fn set_focus(&mut self, idx: usize) {
        let n = self.each_focusable(|_, _| {}).max(1);
        let idx = idx % n;
        self.each_focusable(|i, w| w.set_focus(i == idx));
        self.focus = idx;
    }
    fn dispatch(&mut self, ev: Event, el: &ActiveEventLoop) {
        let theme = self.app.theme.clone();
        let mut ctx = Ctx::new(&theme);
        let focus = self.focus;
        // Keyboard input goes to the focused widget first, then bubbles through the tree.
        let used = if matches!(ev, Event::KeyDown { .. } | Event::Text(_)) {
            let mut used = false;
            self.each_focusable(|i, w| if i == focus { used = w.event(&ev, &mut ctx) });
            used
        } else { false };
        if !used { self.root.event(&ev, &mut ctx); }
        let (quit, redraw) = (ctx.quit, ctx.redraw);
        if quit { el.exit(); }
        if redraw { if let Some((w, _)) = &self.win { w.request_redraw(); } }
    }
    fn render(&mut self) {
        let Some((win, surface)) = self.win.as_mut() else { return };
        let sz = win.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(sz.width), NonZeroU32::new(sz.height)) else { return };
        surface.resize(w, h).unwrap();
        let mut pix = tiny_skia::Pixmap::new(sz.width, sz.height).unwrap();
        pix.fill(self.app.theme.window);
        self.root.layout(Rect::new(4.0, 4.0, sz.width as f32 - 8.0, sz.height as f32 - 8.0));
        self.root.paint(&mut Painter::new(&mut pix, &mut self.fonts), &self.app.theme);
        let mut buf = surface.buffer_mut().unwrap();
        for (d, s) in buf.iter_mut().zip(pix.data().chunks_exact(4)) {
            *d = (s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32;
        }
        buf.present().unwrap();
    }
}

fn map_key(k: &WKey) -> Option<Key> {
    Some(match k {
        WKey::Named(n) => match n {
            NamedKey::Enter => Key::Enter, NamedKey::Escape => Key::Escape, NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete, NamedKey::Tab => Key::Tab, NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down, NamedKey::ArrowLeft => Key::Left, NamedKey::ArrowRight => Key::Right,
            NamedKey::Home => Key::Home, NamedKey::End => Key::End, NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown, NamedKey::Insert => Key::Insert, NamedKey::Space => Key::Space,
            NamedKey::F1 => Key::F(1), NamedKey::F2 => Key::F(2), NamedKey::F3 => Key::F(3), NamedKey::F4 => Key::F(4),
            NamedKey::F5 => Key::F(5), NamedKey::F6 => Key::F(6), NamedKey::F7 => Key::F(7), NamedKey::F8 => Key::F(8),
            NamedKey::F9 => Key::F(9), NamedKey::F10 => Key::F(10), NamedKey::F11 => Key::F(11), NamedKey::F12 => Key::F(12),
            _ => return None,
        },
        WKey::Character(s) => Key::Char(s.chars().next()?),
        _ => return None,
    })
}

impl ApplicationHandler for State {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() { return; }
        let attrs = Window::default_attributes().with_title(&self.app.title)
            .with_inner_size(winit::dpi::LogicalSize::new(self.app.size.0, self.app.size.1));
        let win = Rc::new(el.create_window(attrs).expect("pixelqt: cannot open window"));
        let ctx = softbuffer::Context::new(win.clone()).unwrap();
        let surface = softbuffer::Surface::new(&ctx, win.clone()).unwrap();
        self.win = Some((win, surface));
        self.set_focus(0);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.render(),
            WindowEvent::Resized(_) => { if let Some((w, _)) = &self.win { w.request_redraw(); } }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.mods = Modifiers { shift: s.shift_key(), ctrl: s.control_key(), alt: s.alt_key() };
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as f32, position.y as f32);
                self.dispatch(Event::MouseMove { x: self.mouse.0, y: self.mouse.1 }, el);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button { MouseButton::Left => 0, MouseButton::Right => 1, MouseButton::Middle => 2, _ => 3 };
                let (x, y) = self.mouse;
                if state == ElementState::Pressed {
                    let now = Instant::now();
                    let double = b == 0 && self.last_click.is_some_and(|(t, lx, ly)|
                        now - t < Duration::from_millis(400) && (lx - x).abs() < 4.0 && (ly - y).abs() < 4.0);
                    self.last_click = if double { None } else { Some((now, x, y)) };
                    // Click-to-focus.
                    let mut hit = None;
                    self.each_focusable(|i, w| if hit.is_none() && w.rect().contains(x, y) { hit = Some(i) });
                    if let Some(i) = hit {
                        if i != self.focus { self.set_focus(i); if let Some((w, _)) = &self.win { w.request_redraw(); } }
                    }
                    self.dispatch(Event::MouseDown { x, y, button: b, double }, el);
                } else {
                    self.dispatch(Event::MouseUp { x, y, button: b }, el);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 20.0 };
                self.dispatch(Event::Wheel { x: self.mouse.0, y: self.mouse.1, dy }, el);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let Some(key) = map_key(&event.logical_key) {
                    if key == Key::Tab {
                        let n = self.each_focusable(|_, _| {}).max(1);
                        let next = if self.mods.shift { self.focus + n - 1 } else { self.focus + 1 };
                        self.set_focus(next % n);
                        if let Some((w, _)) = &self.win { w.request_redraw(); }
                        return;
                    }
                    let is_char = matches!(key, Key::Char(_) | Key::Space);
                    self.dispatch(Event::KeyDown { key, mods: self.mods }, el);
                    if is_char && !self.mods.ctrl && !self.mods.alt {
                        if let Some(t) = event.text { self.dispatch(Event::Text(t.to_string()), el); }
                    }
                }
            }
            _ => {}
        }
    }
}
