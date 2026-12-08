//! Buttons, check boxes, radio buttons, progress bars, group boxes, tooltips.
use crate::{fonts::{self, FontId}, geom::{Color, Rect}, image::Image, ui::{layer, Id, Response, Ui}};
use std::time::{Duration, Instant};

impl Ui<'_> {
    /// Preferred width of a push button with this text.
    pub fn button_width(&self, text: &str) -> f32 { (self.text_width(text) + 24.0).max(80.0) }

    /// A push button. Use `.clicked` on the result.
    pub fn button(&mut self, r: Rect, text: &str) -> Response { self.button_ex(r, text, false, None) }
    /// Default (highlighted) button, also triggered by Enter when nothing else used it.
    pub fn button_default(&mut self, r: Rect, text: &str) -> Response { self.button_ex(r, text, true, None) }

    pub fn button_ex(&mut self, r: Rect, text: &str, default: bool, icon: Option<&Image>) -> Response {
        let id = Id::new(("button", self.win, r.x as i32, r.y as i32, text));
        let resp = self.interact(r, id);
        let t = self.theme().clone();
        let bg = if !self.enabled { t.button } else if resp.held && resp.hovered { t.mid } else if resp.hovered { t.button.mix(t.light, 0.5) } else { t.button };
        self.fill_rounded(r, t.border, t.radius);
        self.fill_rounded(r.shrink(1.0), bg, t.radius - 0.5);
        if default { self.stroke_rounded(r, t.highlight, 1.0, t.radius); }
        let tc = if self.enabled { t.button_text } else { t.disabled };
        let fs = t.font_size;
        match icon {
            Some(img) => {
                let isz = (r.h - 8.0).min(16.0);
                let tw = if text.is_empty() { 0.0 } else { fonts::text_width(FontId::Sans, fs, text) + 4.0 };
                let x = r.x + (r.w - isz - tw) / 2.0;
                self.image(Rect::new(x, r.y + (r.h - isz) / 2.0, isz, isz), img);
                if !text.is_empty() { self.text_in(Rect::new(x + isz + 4.0, r.y, tw, r.h), text, FontId::Sans, fs, tc, 0.0); }
            }
            None => self.text_in(r.shrink2(4.0, 0.0), text, FontId::Sans, fs, tc, 0.5),
        }
        resp
    }

    /// Flat tool button (toolbar), optionally checked; shows `tip` as tooltip on hover.
    pub fn tool_button(&mut self, r: Rect, icon: Option<&Image>, text: &str, checked: bool, tip: &str) -> Response {
        let id = Id::new(("toolbtn", self.win, r.x as i32, r.y as i32, text, tip));
        let resp = self.interact(r, id);
        let t = self.theme().clone();
        if checked { self.fill_rounded(r, t.highlight.with_alpha(70), t.radius); self.stroke_rounded(r, t.highlight, 1.0, t.radius); }
        else if resp.held && resp.hovered { self.fill_rounded(r, t.mid, t.radius); }
        else if resp.hovered { self.fill_rounded(r, t.button.mix(t.light, 0.6), t.radius); self.stroke_rounded(r, t.border, 1.0, t.radius); }
        let tc = if self.enabled { t.button_text } else { t.disabled };
        if let Some(img) = icon {
            let s = (r.h - 6.0).min(r.w - 6.0).min(img.height() as f32 * 2.0);
            if text.is_empty() { self.image(r.centered(s, s), img); }
            else {
                // icon left, text right of it
                let x = r.x + 4.0;
                self.image(Rect::new(x, r.y + (r.h - s) / 2.0, s, s), img);
                self.text_in(Rect::new(x + s + 4.0, r.y, r.right() - x - s - 6.0, r.h), text, FontId::Sans, t.font_size, tc, 0.0);
            }
        } else {
            self.text_in(r.shrink2(3.0, 0.0), text, FontId::Sans, t.font_size, tc, 0.5);
        }
        if !tip.is_empty() { self.tooltip(&resp, id, tip); }
        resp
    }

    /// Check box with label; returns true when toggled.
    pub fn checkbox(&mut self, r: Rect, value: &mut bool, text: &str) -> bool {
        let id = Id::new(("check", self.win, r.x as i32, r.y as i32, text));
        let resp = self.interact(r, id);
        let t = self.theme().clone();
        let b = Rect::new(r.x + 1.0, r.y + (r.h - 14.0) / 2.0, 14.0, 14.0);
        self.fill_rounded(b, if self.enabled { t.base } else { t.window }, 2.0);
        self.stroke_rounded(b, if resp.hovered { t.highlight } else { t.dark }, 1.0, 2.0);
        if *value {
            let c = if self.enabled { t.text } else { t.disabled };
            self.line((b.x + 3.0, b.y + 7.5), (b.x + 6.0, b.y + 10.5), c, 2.0);
            self.line((b.x + 6.0, b.y + 10.5), (b.x + 11.0, b.y + 3.5), c, 2.0);
        }
        self.label(Rect::new(b.right() + 6.0, r.y, r.w - 21.0, r.h), text);
        if resp.clicked { *value = !*value; return true; }
        false
    }
    /// Width a checkbox with this label needs.
    pub fn checkbox_width(&self, text: &str) -> f32 { self.text_width(text) + 26.0 }

    /// Radio button; returns true when clicked.
    pub fn radio(&mut self, r: Rect, selected: bool, text: &str) -> bool {
        let id = Id::new(("radio", self.win, r.x as i32, r.y as i32, text));
        let resp = self.interact(r, id);
        let t = self.theme().clone();
        let b = Rect::new(r.x + 1.0, r.y + (r.h - 14.0) / 2.0, 14.0, 14.0);
        self.fill_rounded(b, t.base, 7.0);
        self.stroke_rounded(b, if resp.hovered { t.highlight } else { t.dark }, 1.0, 7.0);
        if selected { self.fill_rounded(b.shrink(4.0), if self.enabled { t.text } else { t.disabled }, 3.0); }
        self.label(Rect::new(b.right() + 6.0, r.y, r.w - 21.0, r.h), text);
        resp.clicked
    }

    /// Progress bar, `frac` in 0..1; `text` drawn centred (e.g. "42 %").
    pub fn progress(&mut self, r: Rect, frac: f32, text: &str) {
        let t = self.theme().clone();
        self.fill_rounded(r, t.base, t.radius);
        self.stroke_rounded(r, t.border, 1.0, t.radius);
        let w = (r.w - 2.0) * frac.clamp(0.0, 1.0);
        if w > 0.5 { self.fill_rounded(Rect::new(r.x + 1.0, r.y + 1.0, w, r.h - 2.0), t.highlight, t.radius - 1.0); }
        if !text.is_empty() { self.text_in(r, text, FontId::Sans, t.font_size, t.text, 0.5); }
    }

    /// Frame with a title; returns the inner rect.
    pub fn group_box(&mut self, r: Rect, title: &str) -> Rect {
        let t = self.theme().clone();
        let lh = t.row_height;
        let fr = Rect::new(r.x, r.y + lh / 2.0, r.w, r.h - lh / 2.0);
        self.stroke_rounded(fr, t.border, 1.0, t.radius);
        if !title.is_empty() {
            let tw = fonts::text_width(FontId::Bold, t.font_size, title) + 8.0;
            self.fill(Rect::new(r.x + 8.0, r.y, tw, lh), t.window);
            self.label_bold(Rect::new(r.x + 12.0, r.y, tw + 4.0, lh), title);
        }
        Rect::new(r.x + 8.0, r.y + lh + 2.0, r.w - 16.0, r.h - lh - 8.0)
    }

    pub fn separator_h(&mut self, r: Rect) { let t = self.theme().clone(); let y = r.y + r.h / 2.0; self.hline(r.x, r.right(), y.floor(), t.mid); }
    pub fn separator_v(&mut self, r: Rect) { let t = self.theme().clone(); let x = r.x + r.w / 2.0; self.vline(x.floor(), r.y, r.bottom(), t.mid); }

    /// Clickable link text; returns true when clicked.
    pub fn link(&mut self, r: Rect, text: &str) -> bool {
        let id = Id::new(("link", self.win, r.x as i32, r.y as i32, text));
        let resp = self.interact(r, id);
        let c = self.theme().link;
        self.label_color(r, text, c);
        if resp.hovered {
            let w = self.text_width(text).min(r.w); let y = r.y + r.h / 2.0 + self.font_size() / 2.0 + 1.0;
            self.hline(r.x, r.x + w, y, c);
            self.set_cursor(crate::ui::Cursor::Pointer);
        }
        resp.clicked
    }

    /// Show a tooltip near the mouse after hovering `resp` for a moment.
    pub fn tooltip(&mut self, resp: &Response, id: Id, text: &str) {
        if !resp.hovered || text.is_empty() || resp.held { return; }
        let now = Instant::now();
        let since = {
            let m = &mut self.f().mem;
            match m.tooltip { Some((tid, t)) if tid == id => now - t, _ => { m.tooltip = Some((id, now)); Duration::ZERO } }
        };
        if since < Duration::from_millis(600) { self.repaint_after(Duration::from_millis(620) - since); return; }
        let Some((mx, my)) = self.mouse() else { return };
        let t = self.theme().clone();
        let lines: Vec<&str> = text.lines().collect();
        let w = lines.iter().map(|l| self.text_width(l)).fold(0.0, f32::max) + 12.0;
        let lh = fonts::line_height(FontId::Sans, t.font_size) + 2.0;
        let h = lh * lines.len() as f32 + 8.0;
        let win = self.window_rect();
        let x = (mx + 12.0).min(win.right() - w - 2.0).max(0.0);
        let y = if my + 20.0 + h > win.bottom() { my - h - 4.0 } else { my + 20.0 };
        let r = Rect::new(x, y, w, h);
        let mut tl = self.child_unclipped(r, layer::TOOLTIP);
        tl.fill(r, t.tooltip); tl.stroke(r, t.dark);
        let tc = if t.dark_mode { t.text } else { Color::BLACK };
        for (i, l) in lines.iter().enumerate() { tl.text_at(r.x + 6.0, r.y + 4.0 + i as f32 * lh, l, FontId::Sans, t.font_size, tc); }
    }
}
