//! General-purpose widgets: scroll area, form rows, slider, spin box, toggle switch, spinner, toasts,
//! tree view and a file dialog.
use crate::{fonts::FontId, geom::{Color, Len, Rect}, image::Image, input::{Key, Mods},
    ui::{layer, Id, Ui}, widgets::{scroll::SCROLLBAR, table::{Column, TableOpts, TableState}}};
use std::{collections::HashSet, path::{Path, PathBuf}, time::{Duration, Instant}};

#[derive(Default, Clone, Copy)]
struct ScrollState { off: f32, content: f32 }

impl Ui<'_> {
    // ---------------------------------------------------------------- layout

    /// Vertically scrollable region. Lay out the content in `f` with `take_top` (the consumed height
    /// becomes the content height). Wheel and scroll bar scroll it.
    pub fn scroll_area<R>(&mut self, id: Id, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
        let mut st = *self.state::<ScrollState>(id);
        let need = st.content > r.h + 0.5;
        let view = if need { Rect::new(r.x, r.y, r.w - SCROLLBAR, r.h) } else { r };
        if need { self.scrollbar_v(id.with("sb"), Rect::new(r.right() - SCROLLBAR, r.y, SCROLLBAR, r.h), &mut st.off, st.content, r.h); }
        st.off = st.off.clamp(0.0, (st.content - r.h).max(0.0));
        let (res, used) = {
            let mut c = self.child(view);
            c.rect = Rect::new(view.x, view.y - st.off, view.w, 1.0e6);
            let y0 = c.rect.y;
            let res = f(&mut c);
            (res, c.rect.y - y0)
        };
        // the wheel only reaches us if nothing inside used it
        let (_, wy) = self.take_wheel(r);
        if wy != 0.0 && need { st.off = (st.off - wy * self.row_height() * 3.0).clamp(0.0, (used - r.h).max(0.0)); self.repaint(); }
        if (used - st.content).abs() > 0.5 { self.repaint(); }
        st.content = used;
        *self.state::<ScrollState>(id) = st;
        res
    }

    /// Take a row of height `h` (default row height when 0) plus `gap` below it.
    pub fn row(&mut self, h: f32, gap: f32) -> Rect {
        let h = if h > 0.0 { h } else { self.row_height() + 6.0 };
        let r = self.take_top(h); self.take_top(gap); r
    }
    /// Form row: a label of width `label_w` on the left; returns the field rect on the right.
    pub fn form_row(&mut self, label: &str, label_w: f32) -> Rect {
        let r = self.row(0.0, 6.0);
        let (l, f) = r.cut_left(label_w);
        self.label(l, label);
        f
    }

    // ---------------------------------------------------------------- inputs

    /// Horizontal slider. `step` > 0 snaps the value. Arrow keys work when focused. Returns true if changed.
    pub fn slider(&mut self, id: Id, r: Rect, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
        let t = self.theme().clone();
        let old = *value;
        let resp = self.interact(r, id);
        self.focusable(id);
        let focused = self.has_focus(id);
        let (x0, x1) = (r.x + 8.0, r.right() - 8.0);
        if resp.pressed { self.request_focus(id); }
        if resp.held { if let Some((mx, _)) = self.mouse() { *value = min + ((mx - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0) * (max - min); } }
        let kstep = if step > 0.0 { step } else { (max - min) / 100.0 };
        if focused {
            if self.key(Key::Left, Mods::NONE) || self.key(Key::Down, Mods::NONE) { *value -= kstep; }
            if self.key(Key::Right, Mods::NONE) || self.key(Key::Up, Mods::NONE) { *value += kstep; }
            if self.key(Key::Home, Mods::NONE) { *value = min; }
            if self.key(Key::End, Mods::NONE) { *value = max; }
        }
        let (_, wy) = if resp.hovered { self.take_wheel(r) } else { (0.0, 0.0) };
        if wy != 0.0 { *value += kstep * wy.signum(); }
        if step > 0.0 { *value = min + ((*value - min) / step).round() * step; }
        *value = value.clamp(min, max);
        let frac = if max > min { (*value - min) / (max - min) } else { 0.0 };
        let cy = r.y + r.h / 2.0;
        let track = Rect::new(x0, cy - 2.0, x1 - x0, 4.0);
        self.fill_rounded(track, t.mid, 2.0);
        self.fill_rounded(Rect::new(x0, cy - 2.0, (x1 - x0) * frac, 4.0), if self.is_enabled() { t.highlight } else { t.disabled }, 2.0);
        let kx = x0 + (x1 - x0) * frac;
        let knob = Rect::new(kx - 7.0, cy - 7.0, 14.0, 14.0);
        self.fill_rounded(knob, if resp.held { t.button.mix(t.mid, 0.5) } else { t.button }, 7.0);
        self.stroke_rounded(knob, if focused || resp.hovered { t.highlight } else { t.dark }, 1.0, 7.0);
        *value != old
    }

    /// Number field with up/down buttons. Arrow keys, wheel and typing change it. Returns true if changed.
    pub fn spin_box(&mut self, id: Id, r: Rect, value: &mut f64, min: f64, max: f64, step: f64, decimals: usize) -> bool {
        let old = *value;
        let bw = 18.0;
        let (br, er) = r.cut_right(bw);
        let fmt = |v: f64| format!("{:.*}", decimals, v);
        let eid = id.with("edit");
        let mut text = if self.has_focus(eid) { self.state::<String>(id).clone() } else { fmt(*value) };
        let resp = self.text_edit(eid, er, &mut text);
        if resp.changed { if let Ok(v) = text.trim().replace(',', ".").parse::<f64>() { *value = v.clamp(min, max); } }
        let mut delta = 0.0;
        if resp.focused {
            if self.key(Key::Up, Mods::NONE) { delta += step; }
            if self.key(Key::Down, Mods::NONE) { delta -= step; }
            if self.key(Key::PageUp, Mods::NONE) { delta += step * 10.0; }
            if self.key(Key::PageDown, Mods::NONE) { delta -= step * 10.0; }
        }
        let (_, wy) = self.take_wheel(r);
        if wy != 0.0 { delta += step * wy.signum() as f64; }
        let (up, down) = br.cut_top(br.h / 2.0);
        let t = self.theme().clone();
        for (i, b) in [up, down].into_iter().enumerate() {
            let bresp = self.interact(b, id.with(("btn", i)));
            self.fill(b, if bresp.held { t.mid } else if bresp.hovered { t.button.mix(t.light, 0.5) } else { t.button });
            self.stroke(b, t.border);
            let c = b.center();
            let d = if i == 0 { -1.0 } else { 1.0 };
            self.polygon(vec![(c.0 - 4.0, c.1 - d * 2.0), (c.0 + 4.0, c.1 - d * 2.0), (c.0, c.1 + d * 2.5)], t.button_text);
            if bresp.pressed { delta += if i == 0 { step } else { -step }; }
        }
        if delta != 0.0 { *value = (*value + delta).clamp(min, max); text = fmt(*value); }
        if resp.lost_focus { *value = value.clamp(min, max); }
        *self.state::<String>(id) = text;
        *value != old
    }

    /// On/off switch with a label to its right. Returns true when toggled.
    pub fn toggle(&mut self, r: Rect, value: &mut bool, text: &str) -> bool {
        let id = Id::new(("toggle", self.win, r.x as i32, r.y as i32, text));
        let resp = self.interact(r, id);
        let t = self.theme().clone();
        let sw = Rect::new(r.x + 1.0, r.y + (r.h - 18.0) / 2.0, 34.0, 18.0);
        let on = *value;
        self.fill_rounded(sw, if on { t.highlight } else { t.mid }, 9.0);
        if resp.hovered { self.stroke_rounded(sw, t.dark, 1.0, 9.0); }
        let kx = if on { sw.right() - 16.0 } else { sw.x + 2.0 };
        self.fill_rounded(Rect::new(kx, sw.y + 2.0, 14.0, 14.0), Color::WHITE, 7.0);
        self.label(Rect::new(sw.right() + 8.0, r.y, r.w - 43.0, r.h), text);
        if resp.clicked { *value = !*value; return true; }
        false
    }

    /// Busy indicator (spinning dots). Keeps repainting while drawn.
    pub fn spinner(&mut self, r: Rect) {
        let t = self.theme().clone();
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let phase = ((ms / 90) % 8) as usize;
        let (cx, cy) = r.center();
        let rad = r.w.min(r.h) / 2.0 - 3.0;
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            let age = (i + 8 - phase) % 8;
            let c = t.highlight.with_alpha(255 - (age as u8) * 28);
            let (x, y) = (cx + a.cos() * rad, cy + a.sin() * rad);
            self.fill_rounded(Rect::new(x - 2.5, y - 2.5, 5.0, 5.0), c, 2.5);
        }
        self.repaint_after(Duration::from_millis(90));
    }

    // ---------------------------------------------------------------- toasts

    /// Show a short message at the bottom of the window for a few seconds.
    pub fn toast(&mut self, text: impl Into<String>) {
        self.f().mem.toasts.push((text.into(), Instant::now()));
        self.repaint();
    }

    pub(crate) fn draw_toasts(&mut self) {
        const LIFE: f32 = 3.5;
        self.f().mem.toasts.retain(|(_, t)| t.elapsed().as_secs_f32() < LIFE);
        let toasts = self.fr().mem.toasts.clone();
        if toasts.is_empty() { return; }
        let t = self.theme().clone();
        let win = self.window_rect();
        let mut y = win.bottom() - 16.0;
        let mut u = self.child_unclipped(win, layer::TOOLTIP);
        for (text, at) in toasts.iter().rev() {
            let age = at.elapsed().as_secs_f32();
            let alpha = ((LIFE - age) / 0.4).clamp(0.0, 1.0);
            let w = (u.text_width(text) + 28.0).min(win.w - 20.0);
            let h = t.row_height + 12.0;
            y -= h;
            let r = Rect::new((win.w - w) / 2.0, y, w, h);
            let bg = if t.dark_mode { Color::rgb(230, 230, 230) } else { Color::rgb(50, 50, 50) };
            let fg = if t.dark_mode { Color::rgb(20, 20, 20) } else { Color::WHITE };
            u.fill_rounded(r.translate(0.0, 2.0), t.shadow.with_alpha((60.0 * alpha) as u8), 6.0);
            u.fill_rounded(r, bg.with_alpha((235.0 * alpha) as u8), 6.0);
            u.text_in(r.shrink2(14.0, 0.0), text, FontId::Sans, t.font_size, fg.with_alpha((255.0 * alpha) as u8), 0.5);
            y -= 6.0;
        }
        u.repaint_after(Duration::from_millis(50));
    }

    // ---------------------------------------------------------------- tree

    /// Tree view. Pass only the visible items (children of collapsed nodes left out), in display order;
    /// use [`TreeState::is_expanded`] while building the list. Arrow keys: Left/Right collapse/expand.
    pub fn tree(&mut self, id: Id, r: Rect, items: &[TreeItem], st: &mut TreeState) -> TreeResponse {
        let t = self.theme().clone();
        let mut out = TreeResponse::default();
        self.focusable(id);
        let focused = self.has_focus(id);
        let indent = 16.0;
        let n = items.len();
        if st.table.cursor >= n { st.table.cursor = n.saturating_sub(1); }
        if focused && n > 0 {
            let cur = &items[st.table.cursor];
            if self.key(Key::Right, Mods::NONE) && cur.has_children {
                if st.expanded.insert(cur.key) { out.toggled = Some(st.table.cursor); }
                else if st.table.cursor + 1 < n { st.table.cursor += 1; out.selected = Some(st.table.cursor); }
            }
            if self.key(Key::Left, Mods::NONE) {
                if cur.has_children && st.expanded.remove(&cur.key) { out.toggled = Some(st.table.cursor); }
                else if let Some(p) = (0..st.table.cursor).rev().find(|i| items[*i].depth < cur.depth) { st.table.cursor = p; out.selected = Some(p); }
            }
        }
        *self.state::<ExpandedCache>(id.with("expanded")) = ExpandedCache(st.expanded.clone());
        let mut cols = [Column::new("", r.w)];
        let opts = TableOpts { header: false, focused, keyboard: focused, ..Default::default() };
        let before = st.table.cursor;
        let resp = self.table(id, r, &mut cols, n, &mut st.table, &opts, &mut |ui, row, _c, cr, sel| {
            let it = &items[row];
            let fg = if sel { t.highlighted_text } else { t.text };
            let x = cr.x + 4.0 + it.depth as f32 * indent;
            if it.has_children {
                let (cx, cy) = (x + 6.0, cr.y + cr.h / 2.0);
                if st_expanded(&items[row], ui, id) { ui.polygon(vec![(cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0)], fg); }
                else { ui.polygon(vec![(cx - 2.0, cy - 4.0), (cx - 2.0, cy + 4.0), (cx + 3.0, cy)], fg); }
            }
            let mut tx = x + indent;
            if let Some(img) = &it.icon { let s = (cr.h - 4.0).min(16.0); ui.image(Rect::new(tx, cr.y + (cr.h - s) / 2.0, s, s), img); tx += s + 4.0; }
            ui.text_in(Rect::new(tx, cr.y, (cr.right() - tx).max(0.0), cr.h), &it.label, FontId::Sans, t.font_size, fg, 0.0);
        });
        if let Some(row) = resp.clicked {
            st.table.cursor = row;
            self.request_focus(id);
            out.selected = Some(row);
            let it = &items[row];
            let ax = r.x + 4.0 + it.depth as f32 * indent;
            if it.has_children && self.mouse().is_some_and(|(mx, _)| mx >= ax - 2.0 && mx < ax + indent) {
                if !st.expanded.remove(&it.key) { st.expanded.insert(it.key); }
                out.toggled = Some(row);
            }
        }
        if let Some(row) = resp.double_clicked.or(resp.activated) {
            let it = &items[row];
            if it.has_children && out.toggled.is_none() { if !st.expanded.remove(&it.key) { st.expanded.insert(it.key); } out.toggled = Some(row); }
            else if !it.has_children { out.activated = Some(row); }
        }
        if st.table.cursor != before && out.selected.is_none() { out.selected = Some(st.table.cursor); }
        out.right_clicked = resp.right_clicked;
        out
    }
}

#[derive(Default)]
struct ExpandedCache(HashSet<u64>);
fn st_expanded(it: &TreeItem, ui: &mut Ui, id: Id) -> bool { ui.state::<ExpandedCache>(id.with("expanded")).0.contains(&it.key) }

/// One visible row of a [`Ui::tree`].
#[derive(Clone, Debug, Default)]
pub struct TreeItem { pub key: u64, pub label: String, pub depth: usize, pub has_children: bool, pub icon: Option<Image> }

impl TreeItem {
    pub fn new(key: u64, label: impl Into<String>, depth: usize, has_children: bool) -> Self { Self { key, label: label.into(), depth, has_children, icon: None } }
    pub fn icon(mut self, img: Image) -> Self { self.icon = Some(img); self }
}

#[derive(Clone, Debug, Default)]
pub struct TreeState { pub expanded: HashSet<u64>, pub table: TableState }
impl TreeState { pub fn is_expanded(&self, key: u64) -> bool { self.expanded.contains(&key) } }

#[derive(Clone, Debug, Default)]
pub struct TreeResponse {
    /// The cursor moved to this row.
    pub selected: Option<usize>,
    /// Double-click or Enter on a leaf.
    pub activated: Option<usize>,
    /// This node was expanded or collapsed.
    pub toggled: Option<usize>,
    pub right_clicked: Option<Option<usize>>,
}

// ---------------------------------------------------------------- file dialog

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileMode { Open, Save, Folder }

/// Modal file chooser. Keep it in your app state and call [`FileDialog::show`] every frame while it is
/// open; it returns `Some(Some(path))` on OK, `Some(None)` on Cancel and `None` while still open.
pub struct FileDialog {
    pub mode: FileMode, pub title: String, pub dir: PathBuf, pub name: String,
    /// (label, patterns like "*.txt"); empty = all files.
    pub filters: Vec<(String, Vec<String>)>, pub filter: usize, pub show_hidden: bool,
    entries: Vec<(String, bool, u64)>, table: TableState, path_text: String, loaded: Option<PathBuf>, error: String, id: Id,
}

impl FileDialog {
    fn new(mode: FileMode, title: &str) -> Self {
        let dir = std::env::current_dir().ok().or_else(home).unwrap_or_else(|| PathBuf::from("/"));
        Self { mode, title: title.into(), path_text: dir.to_string_lossy().into(), dir, name: String::new(), filters: vec![], filter: 0, show_hidden: false,
            entries: vec![], table: TableState::default(), loaded: None, error: String::new(), id: Id::new(("pixelui-filedialog", title)) }
    }
    pub fn open(title: &str) -> Self { Self::new(FileMode::Open, title) }
    pub fn save(title: &str, name: &str) -> Self { let mut d = Self::new(FileMode::Save, title); d.name = name.into(); d }
    pub fn folder(title: &str) -> Self { Self::new(FileMode::Folder, title) }
    pub fn dir(mut self, d: impl Into<PathBuf>) -> Self { self.dir = d.into(); self.path_text = self.dir.to_string_lossy().into(); self }
    pub fn filter(mut self, label: &str, patterns: &[&str]) -> Self { self.filters.push((label.into(), patterns.iter().map(|s| s.to_string()).collect())); self }

    fn load(&mut self) {
        self.entries.clear(); self.error.clear();
        let pats: Vec<String> = self.filters.get(self.filter).map(|f| f.1.clone()).unwrap_or_default();
        match std::fs::read_dir(&self.dir) {
            Ok(rd) => for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !self.show_hidden && n.starts_with('.') { continue; }
                let md = std::fs::metadata(e.path());
                let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                if !is_dir && (self.mode == FileMode::Folder || (!pats.is_empty() && !pats.iter().any(|p| glob(p, &n)))) { continue; }
                self.entries.push((n, is_dir, md.map(|m| m.len()).unwrap_or(0)));
            },
            Err(e) => self.error = e.to_string(),
        }
        self.entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        if self.dir.parent().is_some() { self.entries.insert(0, ("..".into(), true, 0)); }
        self.table = TableState::default();
        self.path_text = self.dir.to_string_lossy().into();
        self.loaded = Some(self.dir.clone());
    }
    fn go(&mut self, d: PathBuf) { if d.is_dir() { self.dir = d; self.load(); } else { self.error = format!("{}: not a folder", d.display()); } }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Option<PathBuf>> {
        if self.loaded.as_ref() != Some(&self.dir) { self.load(); }
        let id = self.id;
        let title = self.title.clone();
        let mut result = None;
        ui.modal(id, &title, 680.0, 480.0, |ui| {
            let rh = ui.row_height() + 6.0;
            let top = ui.take_top(rh); ui.take_top(6.0);
            let c = top.split_h(&[Len::Fill(1.0), Len::Px(32.0), Len::Px(32.0), Len::Px(32.0)], 4.0);
            let pe = ui.text_edit(id.with("path"), c[0], &mut self.path_text);
            if pe.submitted { let p = PathBuf::from(self.path_text.trim()); self.go(p); }
            if ui.tool_button(c[1], None, "↑", false, "Up").clicked { if let Some(p) = self.dir.parent() { let p = p.to_path_buf(); self.go(p); } }
            if ui.tool_button(c[2], None, "⌂", false, "Home").clicked { if let Some(h) = home() { self.go(h); } }
            let mut hidden = self.show_hidden;
            if ui.tool_button(c[3], None, ".*", hidden, "Show hidden files").clicked { hidden = !hidden; self.show_hidden = hidden; self.load(); }
            let bottom = ui.take_bottom(rh); ui.take_bottom(6.0);
            let name_row = if self.mode != FileMode::Folder { let r = ui.take_bottom(rh); ui.take_bottom(6.0); Some(r) } else { None };
            if !self.error.is_empty() { let r = ui.take_bottom(rh); let e = self.error.clone(); ui.label_color(r, &e, Color::rgb(200, 40, 40)); }
            // list
            let t = ui.theme().clone();
            let lid = id.with("list");
            ui.focusable(lid);
            let focused = ui.has_focus(lid);
            let mut cols = [Column::new("Name", ui.rect.w - 120.0), Column::new("Size", 100.0).right()];
            let opts = TableOpts { focused, alt_rows: true, ..Default::default() };
            let ents = &self.entries;
            let resp = ui.table(lid, ui.rect, &mut cols, ents.len(), &mut self.table, &opts, &mut |ui, row, col, cr, sel| {
                let (n, d, s) = &ents[row];
                let fg = if sel { t.highlighted_text } else { t.text };
                if col == 0 {
                    let ic = Rect::new(cr.x + 6.0, cr.y + (cr.h - 12.0) / 2.0, 16.0, 12.0);
                    if *d {
                        let c = Color::rgb(232, 184, 64);
                        ui.fill_rounded(Rect::new(ic.x, ic.y - 2.0, 7.0, 4.0), c, 1.0);
                        ui.fill_rounded(ic, c, 2.0);
                    } else {
                        let p = Rect::new(ic.x + 2.0, ic.y - 2.0, 11.0, 15.0);
                        ui.fill(p, t.base); ui.stroke(p, t.mid);
                    }
                    ui.text_in(Rect::new(cr.x + 28.0, cr.y, cr.w - 32.0, cr.h), n, FontId::Sans, t.font_size, fg, 0.0);
                } else if !*d { ui.text_in(cr.shrink2(6.0, 0.0), &human(*s), FontId::Sans, t.font_size, fg, 1.0); }
            });
            if let Some(r) = resp.clicked {
                self.table.cursor = r; ui.request_focus(lid);
                if let Some((n, d, _)) = self.entries.get(r) { if !d && self.mode != FileMode::Folder { self.name = n.clone(); } }
            }
            let mut accept = false;
            if let Some(r) = resp.double_clicked.or(resp.activated) {
                if let Some((n, d, _)) = self.entries.get(r).cloned() {
                    if d { let p = if n == ".." { self.dir.parent().map(|p| p.to_path_buf()).unwrap_or(self.dir.clone()) } else { self.dir.join(&n) }; self.go(p); }
                    else { self.name = n; accept = true; }
                }
            }
            if focused && ui.key(Key::Backspace, Mods::NONE) { if let Some(p) = self.dir.parent() { let p = p.to_path_buf(); self.go(p); } }
            if let Some(nr) = name_row {
                let c = if self.filters.is_empty() { vec![nr.cut_left(90.0).0, nr.cut_left(90.0).1] } else { nr.split_h(&[Len::Px(90.0), Len::Fill(1.0), Len::Px(200.0)], 6.0) };
                ui.label(c[0], "File name:");
                let ne = ui.text_edit(id.with("name"), c[1], &mut self.name);
                if ne.submitted { accept = true; }
                if c.len() > 2 {
                    let labels: Vec<String> = self.filters.iter().map(|f| format!("{} ({})", f.0, f.1.join(" "))).collect();
                    if ui.combo(id.with("filter"), c[2], &mut self.filter, &labels) { self.load(); }
                }
            }
            let ok = match self.mode { FileMode::Open => "Open", FileMode::Save => "Save", FileMode::Folder => "Choose" };
            match ui.dialog_buttons(bottom, &[ok, "Cancel"]) { Some(0) => accept = true, Some(_) => result = Some(None), None => {} }
            if accept {
                match self.mode {
                    FileMode::Folder => {
                        let sel = self.entries.get(self.table.cursor).filter(|e| e.1 && e.0 != "..").map(|e| self.dir.join(&e.0));
                        result = Some(Some(sel.filter(|_| resp.double_clicked.is_none()).unwrap_or(self.dir.clone())));
                    }
                    _ if self.name.trim().is_empty() => {}
                    _ => {
                        let p = Path::new(self.name.trim());
                        let p = if p.is_absolute() { p.to_path_buf() } else { self.dir.join(p) };
                        if p.is_dir() { self.name.clear(); self.go(p); }
                        else if self.mode == FileMode::Open && !p.exists() { self.error = format!("{} does not exist", p.display()); }
                        else { result = Some(Some(p)); }
                    }
                }
            }
        });
        if result.is_some() { ui.remove_state(id); self.loaded = None; }
        result
    }
}

fn home() -> Option<PathBuf> { std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) }

fn human(n: u64) -> String {
    let u = ["B", "KB", "MB", "GB", "TB"]; let mut v = n as f64; let mut i = 0;
    while v >= 1024.0 && i < u.len() - 1 { v /= 1024.0; i += 1; }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", u[i]) }
}

/// Case-insensitive glob match with `*` and `?`.
pub fn glob(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) { pi += 1; ni += 1; }
        else if pi < p.len() && p[pi] == '*' { star = Some(pi); mark = ni; pi += 1; }
        else if let Some(s) = star { pi = s + 1; mark += 1; ni = mark; }
        else { return false; }
    }
    while pi < p.len() && p[pi] == '*' { pi += 1; }
    pi == p.len()
}

