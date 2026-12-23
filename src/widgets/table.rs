//! Table with header, resizable columns, keyboard cursor and virtual rows (only visible rows are drawn).
use crate::{fonts::FontId, geom::Rect, input::{Key, Mods}, ui::{Cursor, Id, Response, Ui}};
use super::scroll::SCROLLBAR;

#[derive(Clone, Debug, PartialEq)]
pub struct Column { pub title: String, pub width: f32, /// 0 left, 1 right
    pub align: f32, pub min: f32 }

impl Column {
    pub fn new(title: impl Into<String>, width: f32) -> Self { Self { title: title.into(), width, align: 0.0, min: 30.0 } }
    pub fn right(mut self) -> Self { self.align = 1.0; self }
}

/// Table scroll and cursor; owned by the caller so it can move the cursor itself.
#[derive(Clone, Debug, Default)]
pub struct TableState { pub cursor: usize, pub scroll: usize, pub hscroll: f32 }

impl TableState {
    pub fn ensure_visible(&mut self, rows_visible: usize) {
        let v = rows_visible.max(1);
        if self.cursor < self.scroll { self.scroll = self.cursor; }
        if self.cursor >= self.scroll + v { self.scroll = self.cursor + 1 - v; }
    }
}

/// What happened in the table this frame.
#[derive(Default, Debug, Clone)]
pub struct TableResponse {
    pub response: Response,
    /// Row under a left click (press).
    pub clicked: Option<usize>,
    pub double_clicked: Option<usize>,
    /// Right click: Some(Some(row)) on a row, Some(None) on empty space.
    pub right_clicked: Option<Option<usize>>,
    pub middle_clicked: Option<usize>,
    /// Enter pressed on the cursor row.
    pub activated: Option<usize>,
    pub header_clicked: Option<usize>,
    pub cursor_moved: bool,
    /// A drag started on this row.
    pub drag_started: Option<usize>,
    pub rows_visible: usize,
    pub columns_changed: bool,
    pub row_under_mouse: Option<usize>,
    /// Modifiers of the click / key.
    pub mods: Mods,
}

/// Cell painter: (ui, row, column, cell rect, is cursor row).
pub type CellFn<'f> = dyn FnMut(&mut Ui, usize, usize, Rect, bool) + 'f;

pub struct TableOpts { pub header: bool, pub row_height: f32, pub focused: bool, pub show_cursor: bool, pub alt_rows: bool, pub grid: bool, pub sort: Option<(usize, bool)>, pub keyboard: bool }
impl Default for TableOpts { fn default() -> Self { Self { header: true, row_height: 0.0, focused: false, show_cursor: true, alt_rows: false, grid: false, sort: None, keyboard: true } } }

/// Free space left of the first column.
pub const TABLE_PAD: f32 = 7.0;

impl Ui<'_> {
    /// Draw a table. The last column stretches to fill. Arrow keys / PgUp / PgDn / Home / End move the cursor
    /// when `opts.focused`; everything else is left to the caller.
    pub fn table(&mut self, id: Id, r: Rect, cols: &mut [Column], rows: usize, st: &mut TableState, opts: &TableOpts, cell: &mut CellFn) -> TableResponse {
        let t = self.theme().clone();
        let rh = if opts.row_height > 0.0 { opts.row_height } else { t.row_height };
        let hh = if opts.header { t.row_height + 4.0 } else { 0.0 };
        let mut out = TableResponse::default();
        self.fill_rounded(r, t.base, t.radius);
        let total_w: f32 = cols.iter().map(|c| c.width).sum::<f32>() + TABLE_PAD;
        let inner = r.shrink(1.0);
        let body_h = inner.h - hh;
        let vis = ((body_h - 0.0) / rh).floor().max(1.0) as usize;
        let need_v = rows > vis;
        let body_w = inner.w - if need_v { SCROLLBAR } else { 0.0 };
        let need_h = total_w > body_w + 1.0 && cols.len() > 1;
        let body_h = body_h - if need_h { SCROLLBAR } else { 0.0 };
        let vis = (body_h / rh).floor().max(1.0) as usize;
        out.rows_visible = vis;
        if st.cursor >= rows { st.cursor = rows.saturating_sub(1); }
        if st.scroll + vis > rows { st.scroll = rows.saturating_sub(vis); }
        st.hscroll = st.hscroll.clamp(0.0, (total_w - body_w).max(0.0));
        let body = Rect::new(inner.x, inner.y + hh, body_w, body_h);
        // stretch last column
        let mut widths: Vec<f32> = cols.iter().map(|c| c.width).collect();
        if let Some(last) = widths.last_mut() { let rest = body_w - (total_w - *last); if rest > *last { *last = rest; } }
        let x0 = inner.x + TABLE_PAD - st.hscroll;

        // keyboard
        if opts.focused && opts.keyboard && rows > 0 {
            let before = st.cursor;
            for (i, key, m) in self.pending_keys() {
                if m.ctrl || m.alt || m.shift { continue; }
                let n = rows;
                let new = match key {
                    Key::Up => Some(st.cursor.saturating_sub(1)), Key::Down => Some((st.cursor + 1).min(n - 1)),
                    Key::PageUp => Some(st.cursor.saturating_sub(vis.saturating_sub(1).max(1))),
                    Key::PageDown => Some((st.cursor + vis.saturating_sub(1).max(1)).min(n - 1)),
                    Key::Home => Some(0), Key::End => Some(n - 1),
                    _ => None,
                };
                if let Some(c) = new { st.cursor = c; out.mods = m; self.consume_key(i); }
                else if key == Key::Enter && m == Mods::NONE { out.activated = Some(st.cursor); self.consume_key(i); }
            }
            if st.cursor != before { out.cursor_moved = true; st.ensure_visible(vis); }
        }
        // mouse wheel
        let (wx, wy) = self.take_wheel(r);
        if wy != 0.0 {
            let max = rows.saturating_sub(vis);
            st.scroll = ((st.scroll as f32 - wy * 3.0).round().max(0.0) as usize).min(max);
        }
        if wx != 0.0 { st.hscroll = (st.hscroll - wx * 30.0).clamp(0.0, (total_w - body_w).max(0.0)); }

        // header
        if opts.header {
            let hr = Rect::new(inner.x, inner.y, body_w, hh);
            let mut hu = self.child(hr);
            hu.hline(hr.x, hr.right(), hr.bottom() - 1.0, t.border);
            let mut x = x0;
            for (ci, w) in widths.iter().enumerate() {
                let cr = Rect::new(x, hr.y, *w, hh);
                let hid = id.with(("hdr", ci));
                let resp = hu.interact(Rect::new(cr.x + 3.0, cr.y, cr.w - 6.0, cr.h), hid);
                if resp.hovered { hu.fill_rounded(cr.shrink(3.0), t.hover, t.radius - 2.0); }
                if resp.clicked { out.header_clicked = Some(ci); }
                let sorted = opts.sort.filter(|s| s.0 == ci);
                let tw = crate::fonts::text_width(FontId::Bold, t.font_size - 1.0, &cols[ci].title);
                let mut tr = cr.shrink2(6.0, 0.0);
                if sorted.is_some() && cols[ci].align > 0.0 { tr.w -= 13.0; }
                hu.text_in(tr, &cols[ci].title, FontId::Bold, t.font_size - 1.0, if sorted.is_some() { t.text } else { t.muted }, cols[ci].align);
                if let Some((_, desc)) = sorted {
                    let (ax, ay, d) = (if cols[ci].align > 0.0 { tr.right() + 8.0 } else { tr.x + tw + 9.0 }, cr.y + cr.h / 2.0, if desc { -2.0 } else { 2.0 });
                    hu.line((ax - 3.5, ay + d), (ax, ay - d), t.highlight, 1.6); hu.line((ax, ay - d), (ax + 3.5, ay + d), t.highlight, 1.6);
                }
                // resize handle
                let handle = Rect::new(cr.right() - 4.0, cr.y, 8.0, cr.h);
                let rid = id.with(("resize", ci));
                let rr = hu.interact(handle, rid);
                if rr.hovered || rr.held { hu.set_cursor(Cursor::ResizeH); hu.fill_rounded(Rect::new(cr.right() - 1.5, cr.y + 6.0, 2.0, cr.h - 12.0), t.highlight, 1.0); }
                #[derive(Default)] struct W(f32);
                if rr.pressed { hu.state::<W>(rid).0 = cols[ci].width; }
                if rr.held {
                    let start = hu.state::<W>(rid).0;
                    let nw = (start + rr.drag_delta.0).max(cols[ci].min);
                    if (nw - cols[ci].width).abs() > 0.5 { cols[ci].width = nw; out.columns_changed = true; }
                }
                x += w;
            }
        }
        // rows
        let mut bu = self.child(body);
        let resp = bu.interact(body, id);
        out.response = resp;
        if let Some((mx, my)) = bu.mouse() {
            if body.contains(mx, my) {
                let row = st.scroll + ((my - body.y) / rh) as usize;
                if row < rows { out.row_under_mouse = Some(row); }
            }
        }
        if resp.pressed { out.mods = resp.mods; if let Some(rw) = out.row_under_mouse { out.clicked = Some(rw); if resp.double_clicked { out.double_clicked = Some(rw); } } }
        if resp.right_clicked { out.mods = resp.mods; out.right_clicked = Some(out.row_under_mouse); }
        if resp.middle_clicked { out.middle_clicked = out.row_under_mouse; }
        #[derive(Default)] struct DragRow(Option<usize>, bool);
        if resp.pressed { *bu.state::<DragRow>(id) = DragRow(out.row_under_mouse, false); }
        if resp.dragging { let d = bu.state::<DragRow>(id); if !d.1 { d.1 = true; out.drag_started = d.0; } }
        for (vi, row) in (st.scroll..rows).take(vis + 1).enumerate() {
            let y = body.y + vi as f32 * rh;
            let rowr = Rect::new(body.x, y, body.w, rh);
            let is_cur = opts.show_cursor && row == st.cursor;
            if opts.alt_rows && row % 2 == 1 { bu.fill(rowr, t.alt_base); }
            if is_cur {
                let pill = rowr.shrink2(3.0, 0.5);
                if opts.focused {
                    bu.fill_rounded(pill, t.selection, t.radius - 2.0);
                    bu.fill_rounded(Rect::new(pill.x, pill.y + pill.h * 0.2, 3.0, pill.h * 0.6), t.highlight, 1.5);
                } else { bu.stroke_rounded(pill.shrink(0.5), t.dark.with_alpha(150), 1.0, t.radius - 2.0); }
            } else if resp.hovered && out.row_under_mouse == Some(row) { bu.fill_rounded(rowr.shrink2(3.0, 0.5), t.hover, t.radius - 2.0); }
            let mut x = x0;
            for (ci, w) in widths.iter().enumerate() {
                let cr = Rect::new(x, y, *w, rh);
                let mut cu = bu.child(cr.intersect(&body));
                cell(&mut cu, row, ci, cr, is_cur && opts.focused);
                if opts.grid { bu.vline(cr.right() - 1.0, y, y + rh, t.alt_base); }
                x += w;
            }
        }
        // scroll bars
        if need_v {
            let sr = Rect::new(body.right(), inner.y + hh, SCROLLBAR, body_h);
            let mut off = st.scroll as f32;
            if self.scrollbar_v(id.with("vs"), sr, &mut off, rows as f32, vis as f32) { st.scroll = off.round() as usize; }
        }
        if need_h {
            let sr = Rect::new(inner.x, body.bottom(), body_w, SCROLLBAR);
            self.scrollbar_h(id.with("hs"), sr, &mut st.hscroll, total_w, body_w);
        }
        self.stroke_rounded(r, if opts.focused { t.highlight } else { t.border }, 1.0, t.radius);
        out
    }

    /// Simple list box of strings with single selection; returns the table response.
    pub fn list_box(&mut self, id: Id, r: Rect, items: &[String], st: &mut TableState, focused: bool) -> TableResponse {
        let mut cols = [Column::new("", r.w)];
        let t = self.theme().clone();
        let opts = TableOpts { header: false, focused, ..Default::default() };
        let resp = self.table(id, r, &mut cols, items.len(), st, &opts, &mut |ui, row, _c, cr, sel| {
            ui.text_in(cr.shrink2(4.0, 0.0), &items[row], FontId::Sans, t.font_size, if sel { t.selection_text } else { t.text }, 0.0);
        });
        if let Some(c) = resp.clicked { st.cursor = c; self.request_focus(id); }
        if focused { self.focusable(id); }
        resp
    }
}
