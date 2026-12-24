//! Menu bar, popup / context menus with sub-menus, and combo boxes.
use crate::{fonts::{self, FontId}, geom::Rect, input::{Button, Key, Mods}, ui::{layer, Id, Ui}};

#[derive(Default, Clone)]
struct PopupState { opened_at: Option<(f32, f32)>, open: bool, pos: (f32, f32), size: (f32, f32), just_opened: bool, hot: Option<usize>, count: usize, sub: Option<usize>, sub_y: f32, keyboard: bool }

#[derive(Default, Clone)]
struct Chain { rects: Vec<Rect>, prev: Vec<Rect>, close: bool }

/// Items of an open popup menu. Created by [`Ui::popup_menu`], [`Ui::menu_bar`] or [`Menu::submenu`].
pub struct Menu<'u, 'a> {
    ui: &'u mut Ui<'a>,
    root: Id,
    id: Id,
    st: PopupState,
    x: f32,
    y: f32,
    idx: usize,
    need_w: f32,
    layer: u8,
    start: usize,
    enter: bool,
}

const PAD_Y: f32 = 4.0;

impl<'u, 'a> Menu<'u, 'a> {
    fn width(&self) -> f32 { self.st.size.0.max(self.need_w).max(120.0) }
    fn row(&mut self, text: &str, shortcut: &str) -> (Rect, bool, usize) {
        let fs = self.ui.font_size();
        let rh = self.ui.row_height();
        let w = fonts::text_width(FontId::Sans, fs, text) + if shortcut.is_empty() { 0.0 } else { fonts::text_width(FontId::Sans, fs, shortcut) + 40.0 } + 60.0;
        self.need_w = self.need_w.max(w);
        let r = Rect::new(self.x + 5.0, self.y, self.width() - 10.0, rh);
        self.y += rh;
        let i = self.idx; self.idx += 1;
        let hovered = self.ui.mouse().is_some_and(|(mx, my)| r.contains(mx, my));
        if hovered && !self.st.keyboard { self.st.hot = Some(i); }
        if hovered && self.ui.input().pressed.is_empty() && self.ui.mouse().is_some() { self.st.keyboard = false; }
        (r, self.st.hot == Some(i), i)
    }
    /// A normal item; returns true when chosen.
    pub fn item(&mut self, text: &str, shortcut: &str) -> bool { self.item_ex(text, shortcut, true, None) }
    /// Item with enabled flag and optional check mark (Some(checked)).
    pub fn item_ex(&mut self, text: &str, shortcut: &str, enabled: bool, checked: Option<bool>) -> bool {
        let (r, hot, i) = self.row(text, shortcut);
        let t = self.ui.theme().clone();
        let fs = t.font_size;
        let hot = hot && enabled;
        if hot { self.ui.fill_rounded(r, t.selection, t.radius - 2.0); }
        let tc = if !enabled { t.disabled } else if hot { t.selection_text } else { t.window_text };
        if let Some(c) = checked {
            let b = Rect::new(r.x + 8.0, r.y + (r.h - 12.0) / 2.0, 12.0, 12.0);
            if c {
                self.ui.line((b.x + 1.0, b.y + 6.0), (b.x + 4.5, b.y + 9.5), tc, 2.0);
                self.ui.line((b.x + 4.5, b.y + 9.5), (b.x + 11.0, b.y + 2.0), tc, 2.0);
            }
        }
        self.ui.text_in(Rect::new(r.x + 28.0, r.y, r.w - 36.0, r.h), text, FontId::Sans, fs, tc, 0.0);
        if !shortcut.is_empty() { self.ui.text_in(Rect::new(r.x, r.y, r.w - 12.0, r.h), shortcut, FontId::Sans, fs - 1.0, if hot { tc } else { t.muted }, 1.0); }
        if hot && self.st.sub.is_some() && !self.st.keyboard { self.st.sub = None; }
        let clicked = enabled && ((hot && self.ui.input().is_released(Button::Left) && !self.st.just_opened && !self.opening_click()) || (self.enter && self.st.hot == Some(i)));
        if clicked { self.close_all(); }
        clicked
    }
    /// Was this key pressed while the menu is open? Closes the menu then.
    pub fn key(&mut self, key: Key) -> bool { let hit = self.ui.key(key, Mods::NONE); if hit { self.close_all(); } hit }
    /// A check item that toggles `value`; returns true when toggled.
    pub fn check(&mut self, text: &str, shortcut: &str, value: &mut bool) -> bool {
        let c = self.item_ex(text, shortcut, true, Some(*value));
        if c { *value = !*value; }
        c
    }
    pub fn separator(&mut self) {
        let t = self.ui.theme().clone();
        let y = self.y + 3.0;
        let w = self.width();
        self.ui.hline(self.x + 8.0, self.x + w - 8.0, y, t.mid);
        self.y += 7.0;
    }
    /// Greyed caption line.
    pub fn label(&mut self, text: &str) {
        let t = self.ui.theme().clone();
        let rh = self.ui.row_height();
        let w = self.width();
        self.need_w = self.need_w.max(fonts::text_width(FontId::Bold, t.font_size, text) + 40.0);
        self.ui.text_in(Rect::new(self.x + 12.0, self.y, w - 16.0, rh), text, FontId::Bold, t.font_size, t.disabled, 0.0);
        self.y += rh;
    }
    /// Sub-menu that opens to the right on hover.
    pub fn submenu(&mut self, text: &str, f: impl FnOnce(&mut Menu)) {
        let (r, hot, i) = self.row(text, "");
        let t = self.ui.theme().clone();
        if hot && !self.st.keyboard { self.st.sub = Some(i); self.st.sub_y = r.y; }
        let open = self.st.sub == Some(i);
        let tc = if hot || open { t.selection_text } else { t.window_text };
        if hot || open { self.ui.fill_rounded(r, t.selection, t.radius - 2.0); }
        self.ui.text_in(Rect::new(r.x + 28.0, r.y, r.w - 36.0, r.h), text, FontId::Sans, t.font_size, tc, 0.0);
        let (ax, ay) = (r.right() - 12.0, r.y + r.h / 2.0);
        self.ui.polygon(vec![(ax, ay - 4.0), (ax + 4.0, ay), (ax, ay + 4.0)], tc);
        if open {
            let sid = self.id.with(("sub", i));
            let pos = (self.x + self.width() - 4.0, r.y - PAD_Y);
            {
                let st = self.ui.state::<PopupState>(sid);
                if !st.open { st.open = true; st.just_opened = false; st.hot = None; }
                st.pos = pos;
            }
            let root = self.root;
            let layer = self.layer + 1;
            run_popup(self.ui, root, sid, layer, false, f);
        }
    }
    /// The button that opened the menu is released where it was pressed. If the menu had to move over that place
    /// (small window), this must not choose the entry there.
    fn opening_click(&self) -> bool {
        self.st.opened_at.zip(self.ui.mouse()).is_some_and(|(a, m)| (a.0 - m.0).abs() + (a.1 - m.1).abs() < 5.0)
    }
    fn close_all(&mut self) { self.ui.state::<Chain>(self.root.with("chain")).close = true; }
}

/// Draw popup `id` if open. Returns whether it is (still) open.
fn run_popup(ui: &mut Ui, root: Id, id: Id, layer_no: u8, is_root: bool, f: impl FnOnce(&mut Menu)) -> bool {
    let mut st = ui.state::<PopupState>(id).clone();
    if !st.open { return false; }
    let win = ui.window_rect();
    let (w, h) = (st.size.0.max(120.0), st.size.1.max(10.0));
    let mut x = st.pos.0; let mut y = st.pos.1;
    if x + w > win.right() { x = (win.right() - w).max(0.0); }
    if y + h > win.bottom() { y = (win.bottom() - h).max(0.0); }
    let pr = Rect::new(x, y, w, h);
    let mut enter = false;
    let mut pu = ui.child_unclipped(win, layer_no);
    pu.grab_keys();
    // keyboard (only the deepest open popup reacts)
    if st.sub.is_none() || !is_root {
        let n = st.count.max(1);
        if pu.key(Key::Down, Mods::NONE) { st.keyboard = true; st.hot = Some(st.hot.map_or(0, |h| (h + 1) % n)); }
        if pu.key(Key::Up, Mods::NONE) { st.keyboard = true; st.hot = Some(st.hot.map_or(n - 1, |h| (h + n - 1) % n)); }
        if pu.key(Key::Enter, Mods::NONE) { enter = true; }
        if pu.key(Key::Escape, Mods::NONE) {
            if is_root { pu.state::<Chain>(root.with("chain")).close = true; } else { st.open = false; }
        }
    }
    let t = pu.theme().clone();
    let start = pu.f().layers.get(&layer_no).map_or(0, |v| v.len());
    let mut m = Menu { ui: &mut pu, root, id, st: st.clone(), x, y: y + PAD_Y, idx: 0, need_w: 0.0, layer: layer_no, start, enter };
    f(&mut m);
    let used_h = m.y - y + PAD_Y;
    let need_w = m.need_w;
    let start = m.start;
    let mut st2 = m.st.clone();
    st2.count = m.idx;
    let new_size = (need_w.max(120.0), used_h);
    if (new_size.0 - st2.size.0).abs() > 0.5 || (new_size.1 - st2.size.1).abs() > 0.5 { st2.size = new_size; pu.repaint(); }
    st2.just_opened = false;
    if pu.input().is_released(Button::Left) { st2.opened_at = None; }
    // background + shadow behind the items just drawn
    let bg = Rect::new(x, y, new_size.0, used_h);
    {
        let items = pu.f().layers.entry(layer_no).or_default();
        let clip = win;
        let mk = |cmd| crate::render::Item { cmd, clip };
        items.insert(start, mk(crate::render::Cmd::Stroke { r: bg, c: t.border, w: 1.0, radius: 9.0 }));
        items.insert(start, mk(crate::render::Cmd::Fill { r: bg, c: t.base, radius: 9.0 }));
        items.insert(start, mk(crate::render::Cmd::Fill { r: bg.expand(1.0).translate(0.0, 3.0), c: t.shadow, radius: 10.0 }));
        items.insert(start, mk(crate::render::Cmd::Fill { r: bg.expand(4.0).translate(0.0, 5.0), c: t.shadow.with_alpha(t.shadow.a / 2), radius: 13.0 }));
    }
    pu.block(bg);
    let chain_id = root.with("chain");
    pu.state::<Chain>(chain_id).rects.push(bg);
    if !st2.open { st2.sub = None; }
    *pu.state::<PopupState>(id) = st2;
    let _ = pr;
    true
}

impl Ui<'_> {
    /// Open the popup menu `id` at (x, y).
    pub fn open_popup(&mut self, id: Id, x: f32, y: f32) {
        let opened_at = if self.input().pressed.iter().any(|p| p.0 == Button::Left) { self.mouse() } else { None };
        let st = self.state::<PopupState>(id);
        *st = PopupState { open: true, pos: (x, y), just_opened: true, opened_at, size: st.size, ..Default::default() };
        let chain = self.state::<Chain>(id.with("chain")); chain.close = false; chain.prev.clear();
        self.repaint();
    }
    /// Open the popup menu `id` at the mouse position.
    pub fn open_popup_at_mouse(&mut self, id: Id) { let (x, y) = self.mouse().unwrap_or((100.0, 100.0)); self.open_popup(id, x, y); }
    pub fn close_popup(&mut self, id: Id) { self.state::<PopupState>(id).open = false; }
    pub fn popup_open(&mut self, id: Id) -> bool { self.state::<PopupState>(id).open }

    /// Draw the popup / context menu `id` if it is open. `extra` = rects that count as "inside" (e.g. the
    /// button that opened it). Returns true while open.
    pub fn popup_menu(&mut self, id: Id, f: impl FnOnce(&mut Menu)) -> bool { self.popup_menu_ex(id, &[], f) }

    pub fn popup_menu_ex(&mut self, id: Id, extra: &[Rect], f: impl FnOnce(&mut Menu)) -> bool {
        if !self.state::<PopupState>(id).open { return false; }
        let just = self.state::<PopupState>(id).just_opened;
        let chain_id = id.with("chain");
        self.state::<Chain>(chain_id).rects.clear();
        let lay = (self.layer + 1).max(layer::POPUP);
        run_popup(self, id, id, lay, true, f);
        let mut ch = self.state::<Chain>(chain_id).clone();
        ch.rects.extend_from_slice(extra);
        let pressed = !self.input().pressed.is_empty();
        let outside = self.mouse().is_none_or(|(mx, my)| !ch.rects.iter().any(|r| r.contains(mx, my)));
        if ch.close || (pressed && outside && !just) || !self.window_has_focus() {
            self.state::<PopupState>(id).open = false;
            ch.close = false;
            self.repaint();
        }
        ch.prev = std::mem::take(&mut ch.rects);
        *self.state::<Chain>(chain_id) = ch;
        self.state::<PopupState>(id).open
    }

    /// Menu bar. Call `bar.menu("File", |m| ...)` for each menu.
    pub fn menu_bar(&mut self, id: Id, r: Rect, f: impl FnOnce(&mut MenuBar)) {
        let t = self.theme().clone();
        self.fill(r, t.window);
        let mut bar = MenuBar { ui: self, id, r, x: r.x + 2.0, idx: 0 };
        f(&mut bar);
    }
}

#[derive(Default, Clone)]
struct BarState { open: Option<usize> }

pub struct MenuBar<'u, 'a> { ui: &'u mut Ui<'a>, id: Id, r: Rect, x: f32, idx: usize }

impl MenuBar<'_, '_> {
    pub fn menu(&mut self, title: &str, f: impl FnOnce(&mut Menu)) {
        let t = self.ui.theme().clone();
        let w = self.ui.text_width(title) + 16.0;
        let tr = Rect::new(self.x, self.r.y + 1.0, w, self.r.h - 2.0);
        self.x += w;
        let i = self.idx; self.idx += 1;
        let pid = self.id.with(("menu", i));
        let resp = self.ui.interact(tr, pid.with("title"));
        let mut bs = self.ui.state::<BarState>(self.id).clone();
        if resp.pressed {
            if bs.open == Some(i) { bs.open = None; self.ui.close_popup(pid); }
            else { bs.open = Some(i); self.ui.open_popup(pid, tr.x, tr.bottom()); }
        } else if resp.hovered && bs.open.is_some() && bs.open != Some(i) {
            let old = self.id.with(("menu", bs.open.unwrap()));
            self.ui.close_popup(old);
            bs.open = Some(i); self.ui.open_popup(pid, tr.x, tr.bottom());
            self.ui.state::<PopupState>(pid).just_opened = false;
        }
        let open = bs.open == Some(i);
        if open { self.ui.fill_rounded(tr, t.selection, t.radius - 1.0); }
        else if resp.hovered { self.ui.fill_rounded(tr, t.mid.with_alpha(150), t.radius - 1.0); }
        let tc = if open { t.selection_text } else { t.window_text };
        self.ui.text_in(tr, title, FontId::Sans, t.font_size, tc, 0.5);
        if open {
            let bar = self.r;
            let still = self.ui.popup_menu_ex(pid, &[bar], f);
            if !still { bs.open = None; }
        }
        *self.ui.state::<BarState>(self.id) = bs;
    }
}

impl Ui<'_> {
    /// Drop-down list; returns true when the selection changed.
    pub fn combo(&mut self, id: Id, r: Rect, selected: &mut usize, items: &[String]) -> bool {
        let t = self.theme().clone();
        self.focusable(id);
        let resp = self.interact(r, id);
        let focused = self.has_focus(id);
        let pid = id.with("popup");
        if resp.pressed { self.request_focus(id); if self.popup_open(pid) { self.close_popup(pid) } else { self.open_popup(pid, r.x, r.bottom()); } }
        let mut changed = false;
        if focused && !self.popup_open(pid) && !items.is_empty() {
            if self.key(Key::Down, Mods::NONE) && *selected + 1 < items.len() { *selected += 1; changed = true; }
            if self.key(Key::Up, Mods::NONE) && *selected > 0 { *selected -= 1; changed = true; }
            if self.key(Key::Space, Mods::NONE) || self.key(Key::Down, Mods::ALT) { self.open_popup(pid, r.x, r.bottom()); }
        }
        let bg = if resp.hovered { t.hover } else { t.button };
        self.fill_rounded(r, t.border, t.radius);
        self.fill_rounded(r.shrink(1.0), bg, t.radius - 1.0);
        if focused { self.stroke_rounded(r, t.highlight, 1.0, t.radius); }
        let text = items.get(*selected).map(|s| s.as_str()).unwrap_or("");
        let tc = if self.enabled { t.button_text } else { t.disabled };
        self.text_in(Rect::new(r.x + 9.0, r.y, r.w - 29.0, r.h), text, FontId::Sans, t.font_size, tc, 0.0);
        let (ax, ay) = (r.right() - 14.0, r.y + r.h / 2.0);
        self.line((ax - 4.0, ay - 2.0), (ax, ay + 2.0), t.muted, 1.6); self.line((ax, ay + 2.0), (ax + 4.0, ay - 2.0), t.muted, 1.6);
        let w = r.w;
        let mut pick = None;
        self.popup_menu_ex(pid, &[r], |m| {
            m.need_w = w;
            for (i, it) in items.iter().enumerate() { if m.item_ex(it, "", true, None) { pick = Some(i); } }
        });
        if let Some(p) = pick { if p != *selected { *selected = p; changed = true; } }
        changed
    }

    /// Editable text field with a drop-down of suggestions (history). Returns the edit response.
    pub fn combo_edit(&mut self, id: Id, r: Rect, text: &mut String, items: &[String]) -> super::text_edit::EditResponse {
        let t = self.theme().clone();
        let br = r.cut_right(24.0).0;
        let mut resp = self.text_edit_inset(id, r, text, 22.0);
        let pid = id.with("popup");
        let b = self.interact(br, id.with("btn"));
        if b.hovered { self.fill_rounded(br.shrink(3.0), t.hover, t.radius - 2.0); }
        let (ax, ay) = br.center();
        self.line((ax - 4.0, ay - 2.0), (ax, ay + 2.0), t.muted, 1.6); self.line((ax, ay + 2.0), (ax + 4.0, ay - 2.0), t.muted, 1.6);
        if (b.pressed || (resp.focused && self.key(Key::Down, Mods::ALT))) && !items.is_empty() {
            if self.popup_open(pid) { self.close_popup(pid) } else { self.open_popup(pid, r.x, r.bottom()); }
        }
        let w = r.w;
        let mut pick = None;
        self.popup_menu_ex(pid, &[r], |m| {
            m.need_w = w;
            for it in items.iter().take(30) { if m.item(it, "") { pick = Some(it.clone()); } }
        });
        if let Some(p) = pick { *text = p; resp.changed = true; self.request_focus(id); let n = text.chars().count(); self.text_edit_select(id, n, n); }
        resp
    }
}
