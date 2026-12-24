//! Single-line text field.
use crate::{fonts::{self, FontId}, geom::Rect, input::{Key, Mods}, platform, ui::{Cursor, Id, Response, Ui}};

#[derive(Default, Clone)]
pub struct EditState { pub cursor: usize, pub anchor: usize, pub scroll: f32, pub was_focused: bool, pub select_all_on_focus: bool }

#[derive(Default, Clone, Copy, Debug)]
pub struct EditResponse {
    pub response: Response,
    pub changed: bool,
    /// Enter was pressed.
    pub submitted: bool,
    pub focused: bool,
    pub gained_focus: bool,
    pub lost_focus: bool,
}

fn byte_at(s: &str, ci: usize) -> usize { s.char_indices().nth(ci).map_or(s.len(), |(b, _)| b) }
fn char_len(s: &str) -> usize { s.chars().count() }
fn word_left(s: &str, mut i: usize) -> usize {
    let c: Vec<char> = s.chars().collect();
    while i > 0 && !c[i - 1].is_alphanumeric() { i -= 1; }
    while i > 0 && c[i - 1].is_alphanumeric() { i -= 1; }
    i
}
fn word_right(s: &str, mut i: usize) -> usize {
    let c: Vec<char> = s.chars().collect();
    while i < c.len() && c[i].is_alphanumeric() { i += 1; }
    while i < c.len() && !c[i].is_alphanumeric() { i += 1; }
    i
}

impl EditState {
    pub fn sel(&self) -> (usize, usize) { (self.cursor.min(self.anchor), self.cursor.max(self.anchor)) }
    fn delete_sel(&mut self, s: &mut String) -> bool {
        let (a, b) = self.sel();
        if a == b { return false; }
        s.replace_range(byte_at(s, a)..byte_at(s, b), "");
        self.cursor = a; self.anchor = a; true
    }
    fn insert(&mut self, s: &mut String, t: &str) {
        self.delete_sel(s);
        let b = byte_at(s, self.cursor); s.insert_str(b, t);
        self.cursor += char_len(t); self.anchor = self.cursor;
    }
}

impl Ui<'_> {
    /// Text field. `id` must be stable. Focus it with [`Ui::request_focus`].
    pub fn text_edit(&mut self, id: Id, r: Rect, text: &mut String) -> EditResponse { self.text_edit_ex(id, r, text, "", false) }
    pub fn password_edit(&mut self, id: Id, r: Rect, text: &mut String) -> EditResponse { self.text_edit_ex(id, r, text, "", true) }

    /// Text field with placeholder hint and optional password masking.
    pub fn text_edit_ex(&mut self, id: Id, r: Rect, text: &mut String, hint: &str, password: bool) -> EditResponse {
        self.text_edit_full(id, r, text, hint, password, 0.0)
    }
    /// Field that leaves `inset` free at its right end (for a button drawn there).
    pub(crate) fn text_edit_inset(&mut self, id: Id, r: Rect, text: &mut String, inset: f32) -> EditResponse { self.text_edit_full(id, r, text, "", false, inset) }

    fn text_edit_full(&mut self, id: Id, frame: Rect, text: &mut String, hint: &str, password: bool, inset: f32) -> EditResponse {
        let r = Rect::new(frame.x, frame.y, frame.w - inset, frame.h);
        self.focusable(id);
        let resp = self.interact(r, id);
        if resp.hovered { self.set_cursor(Cursor::Text); }
        if resp.pressed { self.request_focus(id); }
        let focused = self.has_focus(id);
        let t = self.theme().clone();
        let fs = t.font_size;
        let pad = 8.0;
        let shown = |s: &str| if password { "•".repeat(char_len(s)) } else { s.to_string() };
        let mut st = self.state::<EditState>(id).clone();
        let mut out = EditResponse { response: resp, focused, ..Default::default() };
        let n = char_len(text);
        st.cursor = st.cursor.min(n); st.anchor = st.anchor.min(n);
        if focused && !st.was_focused {
            out.gained_focus = true;
            st.cursor = n; st.anchor = if st.select_all_on_focus || !resp.pressed { 0 } else { n };
        }
        if !focused && st.was_focused { out.lost_focus = true; }
        st.was_focused = focused;
        // mouse
        let local_x = |ui: &Ui, st: &EditState| ui.mouse().map(|m| m.0 - r.x - pad + st.scroll).unwrap_or(0.0);
        if resp.pressed && !resp.double_clicked {
            let i = fonts::char_at_x(FontId::Sans, fs, &shown(text), local_x(self, &st));
            st.cursor = i; if !resp.mods.shift { st.anchor = i; }
        } else if resp.double_clicked {
            let i = fonts::char_at_x(FontId::Sans, fs, &shown(text), local_x(self, &st));
            st.anchor = word_left(text, i); st.cursor = word_right(text, i);
        } else if resp.held && focused {
            st.cursor = fonts::char_at_x(FontId::Sans, fs, &shown(text), local_x(self, &st));
        }
        // keyboard
        if focused {
            let typed = self.take_text();
            if !typed.is_empty() { st.insert(text, &typed); out.changed = true; }
            for (i, key, m) in self.pending_keys() {
                let shift = m.shift;
                let n = char_len(text);
                let mut used = true;
                let mv = |st: &mut EditState, to: usize| { st.cursor = to; if !shift { st.anchor = to; } };
                match (key, m.ctrl) {
                    (Key::Left, false) => { let (a, b) = st.sel(); if a != b && !shift { st.cursor = a; st.anchor = a } else { { let c = st.cursor.saturating_sub(1); mv(&mut st, c) } } }
                    (Key::Right, false) => { let (a, b) = st.sel(); if a != b && !shift { st.cursor = b; st.anchor = b } else { { let c = (st.cursor + 1).min(n); mv(&mut st, c) } } }
                    (Key::Left, true) => { let c = word_left(text, st.cursor); mv(&mut st, c) },
                    (Key::Right, true) => { let c = word_right(text, st.cursor); mv(&mut st, c) },
                    (Key::Home, _) => mv(&mut st, 0),
                    (Key::End, _) => mv(&mut st, n),
                    (Key::Backspace, c) => {
                        if !st.delete_sel(text) && st.cursor > 0 {
                            let from = if c { word_left(text, st.cursor) } else { st.cursor - 1 };
                            text.replace_range(byte_at(text, from)..byte_at(text, st.cursor), "");
                            st.cursor = from; st.anchor = from;
                        }
                        out.changed = true;
                    }
                    (Key::Delete, c) if !shift => {
                        if !st.delete_sel(text) && st.cursor < n {
                            let to = if c { word_right(text, st.cursor) } else { st.cursor + 1 };
                            text.replace_range(byte_at(text, st.cursor)..byte_at(text, to), "");
                        }
                        out.changed = true;
                    }
                    (Key::Char('a'), true) if !m.alt => { st.anchor = 0; st.cursor = n; }
                    (Key::Char('c'), true) | (Key::Insert, true) if !m.alt && !password => {
                        let (a, b) = st.sel(); if a != b { platform::set_clipboard(&text[byte_at(text, a)..byte_at(text, b)]); }
                    }
                    (Key::Char('x'), true) if !m.alt && !password => {
                        let (a, b) = st.sel(); if a != b { platform::set_clipboard(&text[byte_at(text, a)..byte_at(text, b)]); st.delete_sel(text); out.changed = true; }
                    }
                    (Key::Delete, false) if shift => {
                        let (a, b) = st.sel(); if a != b { platform::set_clipboard(&text[byte_at(text, a)..byte_at(text, b)]); st.delete_sel(text); out.changed = true; }
                    }
                    (Key::Char('v'), true) | (Key::Insert, false) if !m.alt && (m.ctrl || shift) => {
                        if let Some(c) = platform::clipboard() { let c = c.replace(['\n', '\r'], " "); st.insert(text, &c); out.changed = true; }
                    }
                    (Key::Enter, false) if m == Mods::NONE => { out.submitted = true; self.submit(); }
                    _ => used = false,
                }
                if used { self.consume_key(i); }
            }
        }
        // paint
        let disp = shown(text);
        self.fill_rounded(frame, if self.enabled { t.base } else { t.window }, t.radius);
        self.stroke_rounded(frame, if focused { t.highlight } else { t.border }, if focused { 1.5 } else { 1.0 }, t.radius);
        let inner = r.shrink2(pad, 0.0);
        let cx = fonts::text_width(FontId::Sans, fs, &disp.chars().take(st.cursor).collect::<String>());
        if cx - st.scroll > inner.w - 2.0 { st.scroll = cx - inner.w + 2.0; }
        if cx < st.scroll { st.scroll = cx; }
        let total = fonts::text_width(FontId::Sans, fs, &disp);
        if total - st.scroll < inner.w { st.scroll = (total - inner.w + 2.0).max(0.0); }
        let lh = fonts::line_height(FontId::Sans, fs);
        let ty = r.y + (r.h - lh) / 2.0;
        let col = if self.enabled { t.text } else { t.disabled };
        let mut c = self.child(inner);
        if focused {
            let (a, b) = st.sel();
            if a != b {
                let xa = fonts::text_width(FontId::Sans, fs, &disp.chars().take(a).collect::<String>());
                let xb = fonts::text_width(FontId::Sans, fs, &disp.chars().take(b).collect::<String>());
                c.fill(Rect::new(inner.x + xa - st.scroll, ty, xb - xa, lh), t.highlight);
            }
        }
        if disp.is_empty() && !hint.is_empty() { c.text_at(inner.x, ty, hint, FontId::Sans, fs, t.disabled); }
        // draw text; selected part in highlighted text colour
        c.text_at(inner.x - st.scroll, ty, &disp, FontId::Sans, fs, col);
        if focused {
            let (a, b) = st.sel();
            if a != b {
                let xa = fonts::text_width(FontId::Sans, fs, &disp.chars().take(a).collect::<String>());
                let selected: String = disp.chars().skip(a).take(b - a).collect();
                c.text_at(inner.x + xa - st.scroll, ty, &selected, FontId::Sans, fs, t.highlighted_text);
            }
            c.fill(Rect::new(inner.x + cx - st.scroll, ty, 1.0, lh), t.text);
        }
        *self.state::<EditState>(id) = st;
        out
    }

    /// Select all text in the field `id` (e.g. when a dialog opens).
    pub fn text_edit_select_all(&mut self, id: Id, text: &str) {
        let n = char_len(text); let st = self.state::<EditState>(id); st.anchor = 0; st.cursor = n; st.was_focused = true;
    }
    /// Select the characters a..b in the field `id` (e.g. the name without extension in a rename box).
    pub fn text_edit_select(&mut self, id: Id, a: usize, b: usize) {
        let st = self.state::<EditState>(id); st.anchor = a; st.cursor = b; st.was_focused = true;
    }
}
