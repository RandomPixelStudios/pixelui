//! Multi-line text editor / viewer with selection, undo, search, line numbers and word wrap.
use crate::{fonts::{self, FontId}, geom::Rect, input::Key, platform, ui::{Cursor, Id, Ui}};
use super::scroll::SCROLLBAR;

/// Position: (line, column in characters).
pub type Pos = (usize, usize);

#[derive(Clone, Debug)]
struct Edit { start: Pos, removed: String, inserted: String, cursor_before: Pos }

/// The document and view state of a [`Ui::text_area`]. Owned by the caller.
#[derive(Clone, Debug)]
pub struct TextBuffer {
    pub lines: Vec<String>,
    pub cursor: Pos,
    pub anchor: Pos,
    pub read_only: bool,
    pub wrap: bool,
    pub line_numbers: bool,
    pub tab_width: usize,
    pub font: FontId,
    pub font_size: f32,
    /// Insert spaces instead of a tab character.
    pub soft_tabs: bool,
    pub modified: bool,
    /// First visible visual row and horizontal scroll in pixels.
    pub scroll_row: usize,
    pub scroll_x: f32,
    /// Every occurrence of this text (case sensitive?) is highlighted.
    pub mark: Option<(String, bool)>,
    /// Rows that fit into the widget (last frame).
    pub visible_rows: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    version: u64,
    wrap_cache: Option<(u64, u32, Wraps)>,
    /// Length of the undo stack when the text was last unmodified (loaded or saved); None = cannot be reached any more.
    saved_depth: Option<usize>,
    want_visible: bool,
    preferred_x: Option<f32>,
}

/// Visual rows of the whole document. The index into `starts` is the visual row.
#[derive(Clone, Debug, Default)]
struct Wraps {
    /// First visual row of each line, plus the total at the end.
    first: Vec<usize>,
    /// Start column of each visual row.
    starts: Vec<usize>,
}
impl Wraps {
    fn total(&self) -> usize { self.starts.len() }
    fn of_line(&self, l: usize) -> &[usize] { &self.starts[self.first[l]..self.first[l + 1]] }
}

impl Default for TextBuffer { fn default() -> Self { Self::new("") } }

fn clen(s: &str) -> usize { s.chars().count() }
fn bidx(s: &str, c: usize) -> usize { s.char_indices().nth(c).map_or(s.len(), |(b, _)| b) }
fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

impl TextBuffer {
    pub fn new(text: &str) -> Self {
        let mut lines: Vec<String> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect();
        if lines.is_empty() { lines.push(String::new()); }
        Self { lines, cursor: (0, 0), anchor: (0, 0), read_only: false, wrap: false, line_numbers: false, tab_width: 4,
            font: FontId::Mono, font_size: 13.0, soft_tabs: false, modified: false, scroll_row: 0, scroll_x: 0.0, mark: None, visible_rows: 0,
            undo: Vec::new(), redo: Vec::new(), version: 0, wrap_cache: None, saved_depth: Some(0), want_visible: false, preferred_x: None }
    }
    pub fn text(&self) -> String { self.lines.join("\n") }
    pub fn set_text(&mut self, text: &str) { let keep = (self.read_only, self.wrap, self.line_numbers, self.tab_width, self.font, self.font_size, self.soft_tabs);
        *self = Self::new(text); (self.read_only, self.wrap, self.line_numbers, self.tab_width, self.font, self.font_size, self.soft_tabs) = keep; }
    /// Rows on the screen for the whole text (wrapped lines have several), as of the last frame.
    pub fn total_rows(&self) -> usize { self.wrap_cache.as_ref().map_or(self.lines.len(), |w| w.2.total()) }
    pub fn line_count(&self) -> usize { self.lines.len() }
    pub fn has_selection(&self) -> bool { self.cursor != self.anchor }
    pub fn selection(&self) -> (Pos, Pos) { if self.cursor <= self.anchor { (self.cursor, self.anchor) } else { (self.anchor, self.cursor) } }
    pub fn selected_text(&self) -> String { let (a, b) = self.selection(); self.range_text(a, b) }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    fn clamp(&self, p: Pos) -> Pos { let l = p.0.min(self.lines.len() - 1); (l, p.1.min(clen(&self.lines[l]))) }
    fn range_text(&self, a: Pos, b: Pos) -> String {
        if a.0 == b.0 { let l = &self.lines[a.0]; return l[bidx(l, a.1)..bidx(l, b.1)].to_string(); }
        let mut s = self.lines[a.0][bidx(&self.lines[a.0], a.1)..].to_string();
        for l in &self.lines[a.0 + 1..b.0] { s.push('\n'); s.push_str(l); }
        s.push('\n'); s.push_str(&self.lines[b.0][..bidx(&self.lines[b.0], b.1)]);
        s
    }
    /// Replace a..b with `text`; returns the end position of the inserted text.
    fn raw_replace(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        let tail = self.lines[b.0][bidx(&self.lines[b.0], b.1)..].to_string();
        let head = self.lines[a.0][..bidx(&self.lines[a.0], a.1)].to_string();
        let mut new: Vec<String> = text.split('\n').map(|s| s.to_string()).collect();
        let end_line = a.0 + new.len() - 1;
        let end_col = if new.len() == 1 { clen(&head) + clen(&new[0]) } else { clen(new.last().unwrap()) };
        new[0] = head + &new[0];
        new.last_mut().unwrap().push_str(&tail);
        self.lines.splice(a.0..=b.0, new);
        self.version += 1; self.modified = true;
        (end_line, end_col)
    }
    /// Call before every change: the owner clears `modified` when it saves, remember where that was.
    fn note_saved(&mut self) { if !self.modified { self.saved_depth = Some(self.undo.len()); } }
    fn edit(&mut self, a: Pos, b: Pos, text: &str) {
        let was_saved = !self.modified;
        self.note_saved();
        if self.saved_depth.is_some_and(|d| d > self.undo.len()) { self.saved_depth = None; }
        let removed = self.range_text(a, b);
        let before = self.cursor;
        let end = self.raw_replace(a, b, text);
        // merge consecutive single-character typing into one undo step
        let merge = text.chars().count() == 1 && removed.is_empty() && !text.contains(['\n', ' ']);
        let can_merge = merge && !was_saved && self.undo.last().is_some_and(|last| last.removed.is_empty() && !last.inserted.contains(['\n', ' ']) && self.pos_after(last.start, &last.inserted) == a);
        if can_merge {
            if let Some(last) = self.undo.last_mut() {
                last.inserted.push_str(text);
                self.redo.clear(); self.cursor = end; self.anchor = end; self.want_visible = true; return;
            }
        }
        self.undo.push(Edit { start: a, removed, inserted: text.to_string(), cursor_before: before });
        if self.undo.len() > 2000 { self.undo.remove(0); self.saved_depth = self.saved_depth.and_then(|d| d.checked_sub(1)); }
        self.redo.clear();
        self.cursor = end; self.anchor = end; self.want_visible = true; self.preferred_x = None;
    }
    fn pos_after(&self, start: Pos, s: &str) -> Pos {
        let parts: Vec<&str> = s.split('\n').collect();
        if parts.len() == 1 { (start.0, start.1 + clen(s)) } else { (start.0 + parts.len() - 1, clen(parts.last().unwrap())) }
    }
    pub fn undo(&mut self) {
        self.note_saved();
        if let Some(e) = self.undo.pop() {
            let end = self.pos_after(e.start, &e.inserted);
            self.raw_replace(e.start, end, &e.removed);
            self.cursor = e.cursor_before; self.anchor = self.cursor; self.cursor = self.clamp(self.cursor); self.anchor = self.cursor;
            self.redo.push(e); self.want_visible = true;
            self.modified = self.saved_depth != Some(self.undo.len());
        }
    }
    pub fn redo(&mut self) {
        self.note_saved();
        if let Some(e) = self.redo.pop() {
            let end = self.pos_after(e.start, &e.removed);
            let p = self.raw_replace(e.start, end, &e.inserted);
            self.cursor = p; self.anchor = p; self.undo.push(e); self.want_visible = true;
            self.modified = self.saved_depth != Some(self.undo.len());
        }
    }
    /// Insert text at the cursor, replacing the selection.
    pub fn insert(&mut self, text: &str) { if self.read_only { return; } let (a, b) = self.selection(); self.edit(a, b, text); }
    pub fn delete_selection(&mut self) { if self.has_selection() && !self.read_only { let (a, b) = self.selection(); self.edit(a, b, ""); } }
    pub fn select_all(&mut self) { self.anchor = (0, 0); let l = self.lines.len() - 1; self.cursor = (l, clen(&self.lines[l])); }
    pub fn copy(&self) { if self.has_selection() { platform::set_clipboard(&self.selected_text()); } }
    pub fn cut(&mut self) { if self.has_selection() && !self.read_only { self.copy(); self.delete_selection(); } }
    pub fn paste(&mut self) { if let Some(t) = platform::clipboard() { self.insert(&t.replace("\r\n", "\n")); } }
    pub fn goto_line(&mut self, line: usize) { let l = line.saturating_sub(1).min(self.lines.len() - 1); self.cursor = (l, 0); self.anchor = self.cursor; self.want_visible = true; }
    pub fn set_cursor(&mut self, p: Pos, select: bool) { self.cursor = self.clamp(p); if !select { self.anchor = self.cursor; } self.want_visible = true; }
    pub fn scroll_to_cursor(&mut self) { self.want_visible = true; }

    /// Find `needle` from the cursor; selects the match. Returns false if not found (wraps around once).
    pub fn find(&mut self, needle: &str, case: bool, whole_word: bool, backwards: bool) -> bool {
        if needle.is_empty() { return false; }
        let n = if case { needle.to_string() } else { needle.to_lowercase() };
        let norm = |s: &str| if case { s.to_string() } else { s.to_lowercase() };
        let ok_word = |l: &str, b: usize, e: usize| !whole_word || (l[..b].chars().last().is_none_or(|c| !is_word(c)) && l[e..].chars().next().is_none_or(|c| !is_word(c)));
        let total = self.lines.len();
        let (sa, sb) = self.selection();
        let start = if backwards { sa } else { sb };
        for step in 0..=total {
            let li = if backwards { (start.0 + total * 2 - step) % total } else { (start.0 + step) % total };
            let line = norm(&self.lines[li]);
            let cands: Vec<usize> = line.match_indices(&n).map(|(b, _)| b).filter(|b| ok_word(&line, *b, b + n.len())).collect();
            let col_of = |b: usize| clen(&line[..b]);
            let pick = if backwards {
                cands.into_iter().rev().find(|b| step > 0 || col_of(*b) < start.1 || (step == total))
            } else {
                cands.into_iter().find(|b| step > 0 || col_of(*b) >= start.1 || (step == total))
            };
            if let Some(b) = pick {
                let c = col_of(b);
                self.anchor = (li, c); self.cursor = (li, c + clen(needle)); self.want_visible = true;
                return true;
            }
        }
        false
    }
    /// Replace the current selection if it matches, then find the next one.
    pub fn replace_next(&mut self, needle: &str, with: &str, case: bool, whole: bool) -> bool {
        let sel = self.selected_text();
        let m = if case { sel == needle } else { sel.to_lowercase() == needle.to_lowercase() };
        if m && !needle.is_empty() { self.insert(with); }
        self.find(needle, case, whole, false)
    }
    pub fn replace_all(&mut self, needle: &str, with: &str, case: bool, whole: bool) -> usize {
        if needle.is_empty() || self.read_only { return 0; }
        self.cursor = (0, 0); self.anchor = (0, 0);
        let mut n = 0;
        let mut last = None;
        while self.find(needle, case, whole, false) {
            let p = self.selection().0;
            // before the last replacement: the search started again at the top (right behind it is the next match)
            if last.is_some_and(|l: Pos| p < l) { break; }
            self.insert(with); last = Some(self.cursor); n += 1;
        }
        n
    }

    fn adv(&self, c: char) -> f32 { if c == '\t' { fonts::text_width(self.font, self.font_size, " ") * self.tab_width as f32 } else { fonts::text_width(self.font, self.font_size, c.encode_utf8(&mut [0; 4])) } }
    fn x_of(&self, line: &str, from: usize, col: usize) -> f32 { line.chars().skip(from).take(col.saturating_sub(from)).map(|c| self.adv(c)).sum() }
    fn col_at(&self, line: &str, from: usize, to: usize, x: f32) -> usize {
        let mut pos = 0.0;
        for (i, c) in line.chars().enumerate().skip(from).take(to - from) { let a = self.adv(c); if x < pos + a / 2.0 { return i; } pos += a; }
        to
    }
    /// Visual rows of all lines, computed once per text version and width.
    fn wraps(&mut self, width: f32) -> &Wraps {
        let key = (self.version, if self.wrap { width as u32 } else { 0 });
        if self.wrap_cache.as_ref().is_none_or(|c| (c.0, c.1) != key) {
            let wrap = self.wrap && width > 20.0;
            let mut w = Wraps { first: Vec::with_capacity(self.lines.len() + 1), starts: Vec::with_capacity(self.lines.len()) };
            let ascii: Vec<f32> = if wrap { (0..128u8).map(|b| self.adv(b as char)).collect() } else { Vec::new() };
            let widest = ascii[..].iter().skip(32).copied().fold(ascii.get(9).copied().unwrap_or(0.0), f32::max);
            let adv = |c: char| ascii.get(c as usize).copied().unwrap_or_else(|| self.adv(c));
            for l in &self.lines {
                w.first.push(w.starts.len());
                w.starts.push(0);
                // short lines cannot wrap, no need to measure them
                if !wrap || (l.len() as f32 * widest <= width && l.is_ascii()) { continue; }
                let chars: Vec<char> = l.chars().collect();
                let mut x = 0.0; let mut last_space = None; let mut row_start = 0;
                for i in 0..chars.len() {
                    let a = adv(chars[i]);
                    if x + a > width && i > row_start {
                        let brk = match last_space { Some(s) if s > row_start => s + 1, _ => i };
                        w.starts.push(brk); row_start = brk; last_space = None;
                        x = chars[brk..i].iter().map(|c| adv(*c)).sum();
                    }
                    if chars[i] == ' ' { last_space = Some(i); }
                    x += a;
                }
            }
            w.first.push(w.starts.len());
            self.wrap_cache = Some((key.0, key.1, w));
        }
        &self.wrap_cache.as_ref().unwrap().2
    }
    /// (visual row of pos, total visual rows)
    fn visual(&mut self, width: f32, p: Pos) -> (usize, usize) {
        let w = self.wraps(width);
        let l = p.0.min(w.first.len() - 2);
        (w.first[l] + w.of_line(l).iter().rposition(|s| *s <= p.1).unwrap_or(0), w.total())
    }
    /// Map visual row → (line, start col, end col).
    fn row_info(&mut self, width: f32, vrow: usize) -> Option<(usize, usize, usize)> {
        let w = self.wraps(width);
        let s = *w.starts.get(vrow)?;
        let l = w.first.partition_point(|f| *f <= vrow) - 1;
        let next = (vrow + 1 < w.first[l + 1]).then(|| w.starts[vrow + 1]);
        Some((l, s, next.unwrap_or_else(|| clen(&self.lines[l]))))
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct TextAreaResponse { pub changed: bool, pub focused: bool, pub cursor_moved: bool }

impl Ui<'_> {
    /// Multi-line editor/viewer for `buf`.
    pub fn text_area(&mut self, id: Id, r: Rect, buf: &mut TextBuffer) -> TextAreaResponse {
        let t = self.theme().clone();
        self.focusable(id);
        let resp = self.interact(r, id);
        if resp.pressed { self.request_focus(id); }
        let focused = self.has_focus(id);
        let mut out = TextAreaResponse { focused, ..Default::default() };
        let fs = buf.font_size;
        let lh = (fonts::line_height(buf.font, fs) + 2.0).round();
        let gutter = if buf.line_numbers { fonts::text_width(buf.font, fs, &format!("{}", buf.lines.len())) + 14.0 } else { 0.0 };
        let inner = r.shrink(1.0);
        let text_w0 = inner.w - gutter - SCROLLBAR - 6.0;
        let before = (buf.cursor, buf.anchor, buf.version);
        let mark = buf.mark.clone().filter(|m| !m.0.is_empty()).map(|(m, case)| (if case { m } else { m.to_lowercase() }, case));
        let vis_rows = ((inner.h - if buf.wrap { 0.0 } else { SCROLLBAR }) / lh).floor().max(1.0) as usize;

        // ---- keyboard
        if focused {
            let typed = self.take_text();
            if !typed.is_empty() && !buf.read_only { buf.insert(&typed); }
            for (i, key, m) in self.pending_keys() {
                let sel = m.shift;
                let mut used = true;
                let cur = buf.cursor;
                let line_len = |b: &TextBuffer, l: usize| clen(&b.lines[l]);
                let mut vert: Option<isize> = None;
                match (key, m.ctrl, m.alt) {
                    (Key::Left, false, false) => { if buf.has_selection() && !sel { let a = buf.selection().0; buf.set_cursor(a, false) } else if cur.1 > 0 { buf.set_cursor((cur.0, cur.1 - 1), sel) } else if cur.0 > 0 { let l = cur.0 - 1; buf.set_cursor((l, line_len(buf, l)), sel) } }
                    (Key::Right, false, false) => { if buf.has_selection() && !sel { let b = buf.selection().1; buf.set_cursor(b, false) } else if cur.1 < line_len(buf, cur.0) { buf.set_cursor((cur.0, cur.1 + 1), sel) } else if cur.0 + 1 < buf.lines.len() { buf.set_cursor((cur.0 + 1, 0), sel) } }
                    (Key::Left, true, false) => { let l: Vec<char> = buf.lines[cur.0].chars().collect(); let mut c = cur.1; while c > 0 && !is_word(l[c - 1]) { c -= 1 } while c > 0 && is_word(l[c - 1]) { c -= 1 } buf.set_cursor((cur.0, c), sel) }
                    (Key::Right, true, false) => { let l: Vec<char> = buf.lines[cur.0].chars().collect(); let mut c = cur.1; while c < l.len() && is_word(l[c]) { c += 1 } while c < l.len() && !is_word(l[c]) { c += 1 } buf.set_cursor((cur.0, c), sel) }
                    (Key::Up, false, false) => vert = Some(-1),
                    (Key::Down, false, false) => vert = Some(1),
                    (Key::PageUp, false, false) => vert = Some(-(vis_rows as isize - 1).max(1)),
                    (Key::PageDown, false, false) => vert = Some((vis_rows as isize - 1).max(1)),
                    (Key::Home, false, false) => { let ind = buf.lines[cur.0].chars().take_while(|c| c.is_whitespace()).count(); buf.set_cursor((cur.0, if cur.1 == ind { 0 } else { ind }), sel) }
                    (Key::End, false, false) => buf.set_cursor((cur.0, line_len(buf, cur.0)), sel),
                    (Key::Home, true, false) => buf.set_cursor((0, 0), sel),
                    (Key::End, true, false) => { let l = buf.lines.len() - 1; buf.set_cursor((l, line_len(buf, l)), sel) }
                    (Key::Up, true, false) => { buf.scroll_row = buf.scroll_row.saturating_sub(1); }
                    (Key::Down, true, false) => { buf.scroll_row += 1; }
                    (Key::Char('a'), true, false) => buf.select_all(),
                    (Key::Char('c'), true, false) | (Key::Insert, true, false) => buf.copy(),
                    (Key::Char('x'), true, false) => buf.cut(),
                    (Key::Char('v'), true, false) => buf.paste(),
                    (Key::Insert, false, false) if m.shift => buf.paste(),
                    (Key::Delete, false, false) if m.shift => buf.cut(),
                    (Key::Char('z'), true, false) if !m.shift => buf.undo(),
                    (Key::Char('z'), true, false) | (Key::Char('y'), true, false) => buf.redo(),
                    _ if buf.read_only => used = false,
                    (Key::Enter, false, false) => { let ind: String = buf.lines[cur.0].chars().take_while(|c| *c == ' ' || *c == '\t').collect(); buf.insert(&format!("\n{ind}")) }
                    (Key::Tab, false, false) if !m.shift => { let s = if buf.soft_tabs { " ".repeat(buf.tab_width) } else { "\t".into() }; buf.insert(&s) }
                    (Key::Backspace, c, false) => {
                        if buf.has_selection() { buf.delete_selection() }
                        else if cur.1 > 0 { let from = if c { let l: Vec<char> = buf.lines[cur.0].chars().collect(); let mut x = cur.1; while x > 0 && !is_word(l[x - 1]) { x -= 1 } while x > 0 && is_word(l[x - 1]) { x -= 1 } x } else { cur.1 - 1 }; buf.edit((cur.0, from), cur, "") }
                        else if cur.0 > 0 { let p = (cur.0 - 1, line_len(buf, cur.0 - 1)); buf.edit(p, cur, "") }
                    }
                    (Key::Delete, _, false) => {
                        if buf.has_selection() { buf.delete_selection() }
                        else if cur.1 < line_len(buf, cur.0) { buf.edit(cur, (cur.0, cur.1 + 1), "") }
                        else if cur.0 + 1 < buf.lines.len() { buf.edit(cur, (cur.0 + 1, 0), "") }
                    }
                    _ => used = false,
                }
                if let Some(d) = vert {
                    let px = buf.preferred_x.unwrap_or_else(|| { let (l, c) = buf.cursor; let s = buf.wraps(text_w0).of_line(l).iter().rev().find(|s| **s <= c).copied().unwrap_or(0); buf.x_of(&buf.lines[l].clone(), s, c) });
                    let (vr, total) = buf.visual(text_w0, buf.cursor);
                    let target = (vr as isize + d).clamp(0, total as isize - 1) as usize;
                    if let Some((l, s, e)) = buf.row_info(text_w0, target) {
                        let line = buf.lines[l].clone();
                        let c = buf.col_at(&line, s, e, px);
                        buf.set_cursor((l, c), sel);
                        if d.abs() > 1 { buf.scroll_row = (buf.scroll_row as isize + d).max(0) as usize; }
                    }
                    buf.preferred_x = Some(px);
                } else if used { buf.preferred_x = None; }
                if used { self.consume_key(i); }
            }
        }
        // ---- mouse
        let text_x0 = inner.x + gutter + 4.0;
        let pos_at = |ui: &Ui, buf: &mut TextBuffer| -> Option<Pos> {
            let (mx, my) = ui.mouse()?;
            let vr = buf.scroll_row as isize + ((my - inner.y) / lh).floor() as isize;
            let (_, total) = buf.visual(text_w0, (0, 0));
            let vr = vr.clamp(0, total as isize - 1) as usize;
            let (l, s, e) = buf.row_info(text_w0, vr)?;
            let line = buf.lines[l].clone();
            Some((l, buf.col_at(&line, s, e, mx - text_x0 + buf.scroll_x)))
        };
        let text_rect = Rect::new(inner.x, inner.y, inner.w - SCROLLBAR, inner.h);
        if self.hover_allowed(text_rect) { self.set_cursor(Cursor::Text); }
        if resp.pressed && text_rect.contains(self.mouse().unwrap_or_default().0, self.mouse().unwrap_or_default().1) {
            if let Some(p) = pos_at(self, buf) {
                if resp.double_clicked {
                    let l: Vec<char> = buf.lines[p.0].chars().collect();
                    let (mut a, mut b) = (p.1, p.1);
                    while a > 0 && is_word(l[a - 1]) { a -= 1 } while b < l.len() && is_word(l[b]) { b += 1 }
                    buf.anchor = (p.0, a); buf.cursor = (p.0, b);
                } else { buf.cursor = p; if !resp.mods.shift { buf.anchor = p; } }
                buf.preferred_x = None;
            }
        } else if resp.held && resp.dragging {
            if let Some(p) = pos_at(self, buf) { buf.cursor = p; }
            if let Some((_, my)) = self.mouse() {
                if my < inner.y { buf.scroll_row = buf.scroll_row.saturating_sub(1); self.repaint(); }
                if my > inner.bottom() { buf.scroll_row += 1; buf.want_visible = true; self.repaint(); }
            }
        }
        let (wx, wy) = self.take_wheel(r);
        if wy != 0.0 { buf.scroll_row = (buf.scroll_row as f32 - wy * 3.0).max(0.0) as usize; }
        if wx != 0.0 && !buf.wrap { buf.scroll_x = (buf.scroll_x - wx * 40.0).max(0.0); }

        // ---- scroll to cursor
        let (cur_vr, total_rows) = buf.visual(text_w0, buf.cursor);
        if buf.want_visible || (focused && (buf.cursor, buf.anchor, buf.version) != before) {
            if cur_vr < buf.scroll_row { buf.scroll_row = cur_vr; }
            if cur_vr >= buf.scroll_row + vis_rows { buf.scroll_row = cur_vr + 1 - vis_rows; }
            if !buf.wrap {
                let line = buf.lines[buf.cursor.0].clone();
                let cx = buf.x_of(&line, 0, buf.cursor.1);
                if cx < buf.scroll_x { buf.scroll_x = (cx - 40.0).max(0.0); }
                if cx > buf.scroll_x + text_w0 - 10.0 { buf.scroll_x = cx - text_w0 + 40.0; }
            }
            buf.want_visible = false;
        }
        buf.visible_rows = vis_rows;
        buf.scroll_row = buf.scroll_row.min(total_rows.saturating_sub(vis_rows));
        out.changed = buf.version != before.2;
        out.cursor_moved = buf.cursor != before.0;

        // ---- paint
        self.fill(r, t.base);
        if gutter > 0.0 { self.fill(Rect::new(inner.x, inner.y, gutter, inner.h), t.alt_base); }
        let (sa, sb) = buf.selection();
        let has_sel = buf.has_selection();
        let mut c = self.child(Rect::new(inner.x, inner.y, inner.w - SCROLLBAR, inner.h - if buf.wrap { 0.0 } else { SCROLLBAR }));
        let mut max_w: f32 = 0.0;
        let space_w = buf.adv(' ');
        for vi in 0..=vis_rows {
            let vr = buf.scroll_row + vi;
            let Some((l, s, e)) = buf.row_info(text_w0, vr) else { break };
            let y = inner.y + vi as f32 * lh;
            let line = buf.lines[l].clone();
            if gutter > 0.0 && s == 0 {
                let num = format!("{}", l + 1);
                let col = if l == buf.cursor.0 { t.text } else { t.disabled };
                let nw = fonts::text_width(buf.font, fs, &num);
                c.text_at(inner.x + gutter - nw - 6.0, y + 1.0, &num, buf.font, fs, col);
            }
            let mut tc = c.child(Rect::new(inner.x + gutter, inner.y, inner.w - gutter - SCROLLBAR, inner.h));
            if focused && l == buf.cursor.0 && !has_sel { tc.fill(Rect::new(inner.x + gutter, y, inner.w, lh), t.highlight.with_alpha(18)); }
            // selection
            if has_sel && (sa.0..=sb.0).contains(&l) {
                let from = if l == sa.0 { sa.1.max(s) } else { s };
                let to = if l == sb.0 { sb.1.min(e) } else { e };
                let x0 = text_x0 + buf.x_of(&line, s, from) - buf.scroll_x;
                let mut x1 = text_x0 + buf.x_of(&line, s, to) - buf.scroll_x;
                if l < sb.0 && to == e && e == clen(&line) { x1 += space_w; }
                if (l != sa.0 || from >= s) && x1 > x0 { tc.fill(Rect::new(x0, y, x1 - x0, lh), t.highlight.with_alpha(110)); }
            }
            let seg: String = line.chars().skip(s).take(e - s).collect();
            if let Some((m, case)) = &mark {
                let hay = if *case { seg.clone() } else { seg.to_lowercase() };
                for (b, _) in hay.match_indices(m.as_str()) {
                    let from = s + clen(&hay[..b]);
                    let x0 = text_x0 + buf.x_of(&line, s, from) - buf.scroll_x;
                    let w = buf.x_of(&line, from, from + clen(m));
                    tc.fill(Rect::new(x0, y + 1.0, w, lh - 2.0), crate::geom::Color::rgb(255, 190, 0).with_alpha(90));
                }
            }
            let disp = seg.replace('\t', &" ".repeat(buf.tab_width));
            if !buf.wrap { max_w = max_w.max(fonts::text_width(buf.font, fs, &disp)); }
            tc.text_at(text_x0 - buf.scroll_x, y + 1.0, &disp, buf.font, fs, t.text);
            if focused && l == buf.cursor.0 && buf.cursor.1 >= s && (buf.cursor.1 < e || e == clen(&line) || buf.cursor.1 == e && vr + 1 >= total_rows) {
                let nxt = buf.row_info(text_w0, vr + 1);
                let on_this = buf.cursor.1 < e || nxt.is_none_or(|(nl, _, _)| nl != l);
                if on_this {
                    let cx = text_x0 + buf.x_of(&line, s, buf.cursor.1) - buf.scroll_x;
                    tc.fill(Rect::new(cx, y + 1.0, if buf.read_only { 1.0 } else { 2.0 }, lh - 2.0), t.text);
                }
            }
        }
        // scroll bars
        let mut off = buf.scroll_row as f32;
        let sr = Rect::new(inner.right() - SCROLLBAR, inner.y, SCROLLBAR, inner.h - if buf.wrap { 0.0 } else { SCROLLBAR });
        if self.scrollbar_v(id.with("vs"), sr, &mut off, total_rows as f32, vis_rows as f32) { buf.scroll_row = off.round() as usize; }
        if !buf.wrap {
            let hr = Rect::new(inner.x, inner.bottom() - SCROLLBAR, inner.w - SCROLLBAR, SCROLLBAR);
            let content = (max_w + 60.0).max(buf.scroll_x + text_w0);
            self.scrollbar_h(id.with("hs"), hr, &mut buf.scroll_x, content, text_w0);
        }
        self.stroke_rounded(r, if focused { t.highlight } else { t.border }, 1.0, 4.0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_all_takes_matches_next_to_each_other() {
        for (text, needle, with, n, want) in [("aaa", "a", "b", 3, "bbb"), ("aaa", "a", "", 3, ""), ("xaax", "a", "aa", 2, "xaaaax"), ("aa\na", "a", "\n", 3, "\n\n\n\n")] {
            let mut b = TextBuffer::new(text);
            assert_eq!((b.replace_all(needle, with, true, false), b.text().as_str()), (n, want), "{text} {needle} {with}");
        }
    }

    #[test]
    fn wrapped_rows_map_back_to_lines() {
        let mut b = TextBuffer::new("short\n\naaa bbb ccc ddd eee fff ggg hhh\nümläut wörds thät dö nöt fit intö öne röw\nend");
        b.wrap = true;
        let (_, total) = b.visual(90.0, (0, 0));
        assert!(total > b.lines.len());
        let mut at = (0, 0);
        for v in 0..total {
            let (l, s, e) = b.row_info(90.0, v).unwrap();
            assert!(s <= e);
            if v > 0 && l == at.0 { assert_eq!(s, at.1, "rows of a line continue where the last one ended"); } else { assert_eq!(s, 0); }
            assert_eq!(b.visual(90.0, (l, s)), (v, total));
            at = (l, e);
        }
        assert_eq!(at, (4, 3));
        assert!(b.row_info(90.0, total).is_none());
    }

    #[test]
    fn undo_after_saving_counts_as_modified() {
        let mut b = TextBuffer::new("x");
        b.insert("a"); b.insert("b");
        b.modified = false; // saved
        b.insert("c");
        assert!(b.modified);
        b.undo();
        assert_eq!(b.text(), "abx");
        assert!(!b.modified, "back at the saved text");
        b.undo();
        assert_eq!(b.text(), "x");
        assert!(b.modified, "the file on disk still has the change");
        b.redo();
        assert!(!b.modified);
    }
}
