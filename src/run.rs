//! Event loop: one winit window per declared window, a frame per batch of events.
use crate::{geom::Rect, input::{Button, Key, KeyPress, Mods}, render, theme::Theme,
    ui::{Cursor, Frame, Shared, Ui, WindowSpec, MAIN_WINDOW, layer}};
use std::{collections::HashMap, num::NonZeroU32, rc::Rc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy}, keyboard::{Key as WKey, KeyCode, NamedKey, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement, window::{CursorIcon, Icon, Window, WindowId}};

/// Your application. `update` draws the main window every frame.
pub trait App {
    fn update(&mut self, ui: &mut Ui);
    /// The main window's close button was clicked; return false to keep running.
    fn on_close(&mut self) -> bool { true }
    /// Called once before exit.
    fn on_exit(&mut self) {}
}

/// Wakes the UI from another thread (e.g. when background work progressed).
#[derive(Clone)]
pub struct Waker(Option<EventLoopProxy<()>>);
impl Waker {
    pub fn wake(&self) { if let Some(p) = &self.0 { let _ = p.send_event(()); } }
    /// A waker that does nothing (tests).
    pub fn dummy() -> Self { Waker(None) }
}

/// On Linux the native backend is used (Wayland if available); drag & drop of files works on both,
/// see `wldnd` and `xdnd`. `PIXELUI_BACKEND=x11` forces X11 (XWayland).
fn event_loop() -> EventLoop<()> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use winit::platform::x11::EventLoopBuilderExtX11;
        let want_x11 = std::env::var("PIXELUI_BACKEND").is_ok_and(|v| v.eq_ignore_ascii_case("x11"))
            || std::env::var_os("WAYLAND_DISPLAY").is_none_or(|d| d.is_empty());
        if want_x11 && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
            && let Ok(el) = EventLoop::builder().with_x11().build() { BACKEND.with(|b| b.set("X11")); return el; }
        if std::env::var_os("WAYLAND_DISPLAY").is_some() { BACKEND.with(|b| b.set("Wayland")); } else { BACKEND.with(|b| b.set("X11")); }
    }
    #[cfg(windows)] BACKEND.with(|b| b.set("Windows"));
    EventLoop::new().expect("pixelui: no event loop")
}

thread_local! { static BACKEND: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") }; }
/// The display system the windows run on ("X11", "Wayland", "Windows", ...), known once [`run`] started.
pub fn backend_name() -> &'static str { BACKEND.with(|b| b.get()) }

/// Open the main window and run the app until it quits.
pub fn run<A: App + 'static>(spec: WindowSpec, theme: Theme, make: impl FnOnce(Waker) -> A) {
    let el = event_loop();
    let waker = Waker(Some(el.create_proxy()));
    let app = make(waker);
    let mut frames = HashMap::new();
    frames.insert(MAIN_WINDOW, Frame::new(spec.size));
    let mut st = Runner {
        app, main_spec: spec, wins: HashMap::new(), ids: HashMap::new(),
        sh: Shared { frames, theme, declared: Vec::new(), repaint_at: Some(Instant::now()), quit: false, title_changes: Vec::new(), file_drag: None },
        dirty: true, clicks: HashMap::new(), exiting: false, proxy: el.create_proxy(),
    };
    el.run_app(&mut st).expect("pixelui: event loop failed");
}

/// `PIXELUI_DEBUG` is set (looked up once, not for every event).
fn debug() -> bool { static D: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *D.get_or_init(|| std::env::var_os("PIXELUI_DEBUG").is_some()) }

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;
struct Win { window: Rc<Window>, surface: Surface, pix: Option<tiny_skia::Pixmap>, size: (u32, u32), cursor: Cursor, fullscreen: bool, spec: WindowSpec }

struct Runner<A: App> {
    app: A, main_spec: WindowSpec, wins: HashMap<u64, Win>, ids: HashMap<WindowId, u64>, sh: Shared,
    dirty: bool, clicks: HashMap<u64, (Instant, f32, f32)>, exiting: bool,
    #[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
    proxy: EventLoopProxy<()>,
}

fn make_window(el: &ActiveEventLoop, spec: &WindowSpec) -> Win {
    let mut attrs = Window::default_attributes().with_title(&spec.title)
        .with_inner_size(winit::dpi::LogicalSize::new(spec.size.0, spec.size.1))
        .with_min_inner_size(winit::dpi::LogicalSize::new(spec.min_size.0, spec.min_size.1))
        .with_resizable(spec.resizable).with_maximized(spec.maximized);
    if let Some((w, h, rgba)) = &spec.icon { attrs = attrs.with_window_icon(Icon::from_rgba(rgba.clone(), *w, *h).ok()); }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use winit::platform::{wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11};
        attrs = WindowAttributesExtWayland::with_name(attrs, &spec.app_id, "");
        attrs = WindowAttributesExtX11::with_name(attrs, &spec.app_id, &spec.app_id);
    }
    let window = Rc::new(el.create_window(attrs).expect("pixelui: cannot open window"));
    let ctx = softbuffer::Context::new(window.clone()).expect("pixelui: softbuffer");
    let surface = softbuffer::Surface::new(&ctx, window.clone()).expect("pixelui: surface");
    Win { window, surface, pix: None, size: (0, 0), cursor: Cursor::Default, fullscreen: false, spec: spec.clone() }
}

fn map_named(n: &NamedKey) -> Option<Key> {
    Some(match n {
        NamedKey::Enter => Key::Enter, NamedKey::Escape => Key::Escape, NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete, NamedKey::Tab => Key::Tab, NamedKey::ArrowUp => Key::Up, NamedKey::ArrowDown => Key::Down,
        NamedKey::ArrowLeft => Key::Left, NamedKey::ArrowRight => Key::Right, NamedKey::Home => Key::Home, NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp, NamedKey::PageDown => Key::PageDown, NamedKey::Insert => Key::Insert,
        NamedKey::Space => Key::Space, NamedKey::ContextMenu => Key::Menu,
        NamedKey::F1 => Key::F(1), NamedKey::F2 => Key::F(2), NamedKey::F3 => Key::F(3), NamedKey::F4 => Key::F(4),
        NamedKey::F5 => Key::F(5), NamedKey::F6 => Key::F(6), NamedKey::F7 => Key::F(7), NamedKey::F8 => Key::F(8),
        NamedKey::F9 => Key::F(9), NamedKey::F10 => Key::F(10), NamedKey::F11 => Key::F(11), NamedKey::F12 => Key::F(12),
        _ => return None,
    })
}

/// One pass of the app over the collected input (without painting).
pub(crate) fn update<A: App>(app: &mut A, sh: &mut Shared) {
    for f in sh.frames.values_mut() {
        f.layers.clear();
        f.mem.blockers.clear(); f.mem.key_layer = 0; f.mem.focus_order.clear(); f.mem.focus_seen = false;
        f.cursor = Cursor::Default;
    }
    sh.declared.clear();
    sh.repaint_at = None;
    {
        let size = sh.frames[&MAIN_WINDOW].size;
        let full = Rect::new(0.0, 0.0, size.0, size.1);
        let mut ui = Ui { s: &mut *sh, win: MAIN_WINDOW, rect: full, clip: full, layer: layer::BASE, enabled: true };
        let bg = ui.theme().window; ui.fill(full, bg);
        app.update(&mut ui);
        ui.draw_toasts();
    }
    let declared: Vec<u64> = sh.declared.iter().map(|d| d.0).collect();
    sh.frames.retain(|k, _| *k == MAIN_WINDOW || declared.contains(k));
    for f in sh.frames.values_mut() {
        // Tab focus navigation when nobody used the Tab key
        let tab = f.input.keys.iter_mut().find(|k| !k.used && k.key == Key::Tab && !k.mods.ctrl && !k.mods.alt);
        if let Some(t) = tab {
            let order = &f.mem.focus_order;
            if !order.is_empty() {
                t.used = true;
                let cur = f.mem.focus.and_then(|id| order.iter().position(|o| *o == id));
                let n = order.len();
                let next = match cur { Some(i) if t.mods.shift => (i + n - 1) % n, Some(i) => (i + 1) % n, None => 0 };
                f.mem.focus = Some(order[next]);
                sh.repaint_at = Some(Instant::now());
            }
        }
        f.mem.blockers_prev = std::mem::take(&mut f.mem.blockers);
        f.mem.key_layer_prev = f.mem.key_layer;
        f.mem.focus_order_prev = std::mem::take(&mut f.mem.focus_order);
        if f.input.is_released(Button::Left) && f.mem.active.is_some() { f.mem.active = None; }
        if f.input.mouse_after.is_some() { sh.repaint_at = Some(Instant::now()); }
        f.input.clear_frame();
        f.close_requested = false;
    }
}

impl<A: App> Runner<A> {
    fn frame(&mut self) { update(&mut self.app, &mut self.sh); }

    fn sync_windows(&mut self, el: &ActiveEventLoop) {
        let declared = std::mem::take(&mut self.sh.declared);
        let keep: Vec<u64> = declared.iter().map(|d| d.0).chain([MAIN_WINDOW]).collect();
        let gone: Vec<u64> = self.wins.keys().copied().filter(|k| !keep.contains(k)).collect();
        for k in gone { if let Some(w) = self.wins.remove(&k) { self.ids.remove(&w.window.id()); } }
        for (k, spec) in declared {
            if !self.wins.contains_key(&k) {
                let w = make_window(el, &spec);
                self.ids.insert(w.window.id(), k);
                if let Some(f) = self.sh.frames.get_mut(&k) { f.input.focused = true; }
                self.wins.insert(k, w);
            } else if let Some(w) = self.wins.get_mut(&k) {
                if w.spec.title != spec.title { w.window.set_title(&spec.title); w.spec.title = spec.title.clone(); }
            }
        }
        for (k, t) in std::mem::take(&mut self.sh.title_changes) { if let Some(w) = self.wins.get(&k) { w.window.set_title(&t); } }
    }

    fn render_all(&mut self) {
        for (k, w) in self.wins.iter_mut() {
            let Some(f) = self.sh.frames.get_mut(k) else { continue };
            if f.fullscreen != w.fullscreen {
                w.fullscreen = f.fullscreen;
                w.window.set_fullscreen(f.fullscreen.then_some(winit::window::Fullscreen::Borderless(None)));
            }
            if f.cursor != w.cursor {
                w.cursor = f.cursor;
                w.window.set_cursor_visible(f.cursor != Cursor::Hidden);
                w.window.set_cursor(match f.cursor {
                    Cursor::Hidden => CursorIcon::Default,
                    Cursor::Default => CursorIcon::Default, Cursor::Pointer => CursorIcon::Pointer, Cursor::Text => CursorIcon::Text,
                    Cursor::ResizeH => CursorIcon::ColResize, Cursor::ResizeV => CursorIcon::RowResize, Cursor::Wait => CursorIcon::Wait,
                    Cursor::Move => CursorIcon::Move, Cursor::NotAllowed => CursorIcon::NotAllowed,
                });
            }
            let items: Vec<render::Item> = std::mem::take(&mut f.layers).into_values().flatten().collect();
            let sz = w.window.inner_size();
            let scale = w.window.scale_factor() as f32;
            let (Some(nw), Some(nh)) = (NonZeroU32::new(sz.width), NonZeroU32::new(sz.height)) else { continue };
            let full = f.prev.is_empty() || w.size != (sz.width, sz.height) || w.pix.is_none();
            // only the rows that changed since the last frame are drawn and copied
            let bands = if full { vec![(0, sz.height as i32)] } else { render::damage(&f.prev, &items, scale, sz.height as i32) };
            if bands.is_empty() { f.prev = items; continue; }
            if w.surface.resize(nw, nh).is_err() { continue; }
            if full {
                match &mut w.pix {
                    Some(p) if (p.width(), p.height()) == (sz.width, sz.height) => p.fill(tiny_skia::Color::TRANSPARENT),
                    p => *p = tiny_skia::Pixmap::new(sz.width, sz.height),
                }
            }
            let Some(pix) = w.pix.as_mut() else { continue };
            for (a, b) in &bands { render::render(pix, &items, scale, *a, *b); }
            w.size = (sz.width, sz.height);
            f.prev = items;
            let row = sz.width as usize;
            let shown = w.surface.buffer_mut().and_then(|mut buf| {
                // the buffer still holds the last frame (age 1): the changed rows are enough
                let all = [(0, sz.height as i32)];
                let copy: &[(i32, i32)] = if !full && buf.age() == 1 { &bands } else { &all };
                for (a, b) in copy {
                    let (a, b) = (*a as usize * row, *b as usize * row);
                    for (d, s) in buf[a..b].iter_mut().zip(pix.data()[a * 4..b * 4].chunks_exact(4)) {
                        *d = (s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32;
                    }
                }
                w.window.pre_present_notify();
                if full { return buf.present(); }
                let rects: Vec<softbuffer::Rect> = bands.iter().filter_map(|(a, b)| Some(softbuffer::Rect { x: 0, y: *a as u32, width: nw, height: NonZeroU32::new((b - a) as u32)? })).collect();
                buf.present_with_damage(&rects)
            });
            // not shown: draw everything again next time
            if shown.is_err() { f.prev.clear(); }
        }
    }

    fn start_file_drag(&mut self, paths: Vec<std::path::PathBuf>) {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Some(win) = self.wins.get(&MAIN_WINDOW) else { return };
            let own = match win.window.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
                Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
                _ => { if let Some(h) = crate::wldnd::handle() { h.start_drag(paths); } return; }
            };
            crate::xdnd::start(own, paths);
        }
        #[cfg(windows)]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Some(win) = self.wins.get(&MAIN_WINDOW) else { return };
            if let Ok(RawWindowHandle::Win32(h)) = win.window.window_handle().map(|h| h.as_raw()) {
                crate::windnd::drag(h.hwnd.get(), &paths); // modal until dropped or cancelled
                // the button was released inside the drag loop, so the window never saw it
                if let Some(f) = self.sh.frames.get_mut(&MAIN_WINDOW) { f.input.down = [false; 3]; f.input.released.push(Button::Left); }
                self.dirty = true;
            }
        }
        #[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
        let _ = paths;
    }

    fn run_frames(&mut self, el: &ActiveEventLoop) {
        let had_input = self.sh.frames.values().any(|f| !f.input.keys.is_empty() || !f.input.pressed.is_empty()
            || !f.input.released.is_empty() || !f.input.text.is_empty() || f.close_requested || !f.input.dropped.is_empty());
        self.frame();
        // a second pass so state changed by this frame's input is visible immediately
        if had_input || self.sh.repaint_at.is_some_and(|t| t <= Instant::now()) { self.frame(); }
        self.sync_windows(el);
        // fonts for characters DejaVu lacks are read in the background: redraw once they are there
        let (loading, arrived) = crate::fonts::poll_fallback();
        if arrived { for f in self.sh.frames.values_mut() { f.prev.clear(); } self.frame(); self.sync_windows(el); }
        self.render_all();
        if loading || crate::fonts::fallback_loading() { let t = Instant::now() + Duration::from_millis(50); self.sh.repaint_at = Some(self.sh.repaint_at.map_or(t, |o| o.min(t))); }
        if let Some(paths) = self.sh.file_drag.take() { self.start_file_drag(paths); }
        if self.sh.quit && !self.exiting { self.exiting = true; self.app.on_exit(); el.exit(); }
    }
}

impl<A: App> ApplicationHandler for Runner<A> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.wins.contains_key(&MAIN_WINDOW) { return; }
        let w = make_window(el, &self.main_spec);
        let sz = w.window.inner_size(); let sc = w.window.scale_factor() as f32;
        self.sh.frames.get_mut(&MAIN_WINDOW).unwrap().size = (sz.width as f32 / sc, sz.height as f32 / sc);
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
            if let (Ok(RawDisplayHandle::Wayland(d)), Ok(RawWindowHandle::Wayland(s))) =
                (w.window.display_handle().map(|h| h.as_raw()), w.window.window_handle().map(|h| h.as_raw())) {
                let proxy = self.proxy.clone();
                let wake: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(move || { let _ = proxy.send_event(()); });
                // SAFETY: winit's display and the main window's surface live as long as the event loop
                unsafe { crate::wldnd::Handle::init(d.display.as_ptr(), s.surface.as_ptr(), wake) };
            }
        }
        self.ids.insert(w.window.id(), MAIN_WINDOW);
        self.wins.insert(MAIN_WINDOW, w);
        self.dirty = true;
    }

    fn new_events(&mut self, _el: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) { self.dirty = true; }
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, _e: ()) {
        self.dirty = true;
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Some(h) = crate::wldnd::handle() {
            let msgs = std::mem::take(&mut *h.msgs.lock().unwrap());
            if let Some(f) = self.sh.frames.get_mut(&MAIN_WINDOW) {
                for m in msgs {
                    match m {
                        crate::wldnd::Msg::Dropped(files, pos) => { f.input.mouse = Some(pos); f.input.dropped.extend(files); }
                        crate::wldnd::Msg::DragEnded => { f.input.down = [false; 3]; }
                    }
                }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.dirty { self.dirty = false; self.run_frames(el); }
        match self.sh.repaint_at {
            Some(t) if t <= Instant::now() => { self.dirty = true; el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16))) }
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, wid: WindowId, ev: WindowEvent) {
        if debug() { eprintln!("ev {:?}", ev); }
        let Some(&key) = self.ids.get(&wid) else { return };
        let Some(win) = self.wins.get(&key) else { return };
        let scale = win.window.scale_factor() as f32;
        let maximized = win.window.is_maximized();
        // the app handles one key press or click per frame: when the next one is already there (fast typing, slow frame)
        // the last one gets its frame first, otherwise it would be lost
        let next = match &ev { WindowEvent::KeyboardInput { event, .. } => event.state == ElementState::Pressed, WindowEvent::MouseInput { state, .. } => *state == ElementState::Pressed, _ => false };
        if next && self.sh.frames.get(&key).is_some_and(|f| f.input.has_events()) { self.frame(); }
        let Some(f) = self.sh.frames.get_mut(&key) else { return };
        self.dirty = true;
        match ev {
            WindowEvent::CloseRequested => {
                if key == MAIN_WINDOW {
                    if self.app.on_close() && !self.exiting { self.exiting = true; self.app.on_exit(); el.exit(); }
                } else { f.close_requested = true; }
            }
            WindowEvent::RedrawRequested => { if let Some(f) = self.sh.frames.get_mut(&key) { f.prev.clear(); } }
            WindowEvent::Resized(s) => { f.maximized = maximized; f.size = (s.width as f32 / scale, s.height as f32 / scale); }
            WindowEvent::ScaleFactorChanged { .. } => { f.prev.clear(); }
            WindowEvent::Focused(b) => { f.input.focused = b; if !b { f.input.mods = Mods::NONE; f.input.down = [false; 3]; } }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                f.input.mods = Mods { shift: s.shift_key(), ctrl: s.control_key(), alt: s.alt_key(), logo: s.super_key() };
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = (position.x as f32 / scale, position.y as f32 / scale);
                if f.input.pressed.is_empty() && f.input.released.is_empty() { f.input.mouse = Some(p); } else { f.input.mouse_after = Some(p); }
            }
            WindowEvent::CursorLeft { .. } => { if !f.input.down.iter().any(|d| *d) { f.input.mouse = None; } }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button { MouseButton::Left => Button::Left, MouseButton::Right => Button::Right, MouseButton::Middle => Button::Middle, _ => return };
                if state == ElementState::Pressed {
                    let (x, y) = f.input.mouse.unwrap_or_default();
                    let now = Instant::now();
                    let dbl = b == Button::Left && self.clicks.get(&key).is_some_and(|(t, lx, ly)|
                        now - *t < Duration::from_millis(450) && (lx - x).abs() < 5.0 && (ly - y).abs() < 5.0);
                    if b == Button::Left { if dbl { self.clicks.remove(&key); } else { self.clicks.insert(key, (now, x, y)); } }
                    f.input.pressed.push((b, dbl)); f.input.down[b as usize] = true; f.input.focused = true;
                } else { f.input.released.push(b); f.input.down[b as usize] = false; }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta { MouseScrollDelta::LineDelta(x, y) => (x, y), MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 40.0, p.y as f32 / 40.0) };
                f.input.wheel.0 += dx; f.input.wheel.1 += dy;
            }
            WindowEvent::DroppedFile(p) => { f.input.dropped.push(p); f.input.hovered_files = false; }
            WindowEvent::HoveredFile(_) => f.input.hovered_files = true,
            WindowEvent::HoveredFileCancelled => f.input.hovered_files = false,
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let numpad = match event.physical_key {
                    PhysicalKey::Code(KeyCode::NumpadAdd) => Some(Key::NumPlus), PhysicalKey::Code(KeyCode::NumpadSubtract) => Some(Key::NumMinus),
                    PhysicalKey::Code(KeyCode::NumpadMultiply) => Some(Key::NumMul), PhysicalKey::Code(KeyCode::NumpadDivide) => Some(Key::NumDiv),
                    PhysicalKey::Code(KeyCode::NumpadEnter) => Some(Key::Enter), _ => None,
                };
                let key = numpad.or_else(|| match event.key_without_modifiers() {
                    WKey::Named(n) => map_named(&n),
                    WKey::Character(s) => s.chars().next().map(|c| Key::Char(c.to_lowercase().next().unwrap_or(c))),
                    _ => None,
                });
                let m = f.input.mods;
                if let Some(k) = key { f.input.keys.push(KeyPress { key: k, mods: m, repeat: event.repeat, used: false }); }
                if let Some(t) = &event.text {
                    let altgr = m.ctrl && m.alt;
                    if (!m.ctrl && !m.alt) || altgr {
                        let t: String = t.chars().filter(|c| !c.is_control()).collect();
                        f.input.text.push_str(&t);
                    }
                }
            }
            _ => {}
        }
    }
}
