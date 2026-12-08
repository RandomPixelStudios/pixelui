//! All pixelui widgets in one window.
use pixelui::*;

struct Gallery {
    name: String, check: bool, radio: usize, combo: usize, tab: usize, split: f32,
    table: TableState, cols: Vec<Column>, rows: Vec<[String; 3]>, buf: TextBuffer, dialog: bool, clicks: u32, dark: bool,
}

impl App for Gallery {
    fn update(&mut self, ui: &mut Ui) {
        ui.set_theme(if self.dark { Theme::dark() } else { Theme::light() });
        let bar = ui.take_top(24.0);
        let mut quit = false;
        ui.menu_bar(Id::new("menubar"), bar, |b| {
            b.menu("File", |m| {
                if m.item("Open dialog", "Ctrl+O") { self.dialog = true; }
                m.separator();
                m.submenu("Recent", |m| { m.item("one.txt", ""); m.item("two.txt", ""); });
                m.check("Dark theme", "", &mut self.dark);
                m.separator();
                if m.item("Quit", "Alt+F4") { quit = true; }
            });
            b.menu("Help", |m| { m.item("About", "F1"); });
        });
        if quit { ui.quit(); }
        if ui.key(Key::Char('o'), Mods::CTRL) { self.dialog = true; }
        let body = ui.rect.shrink(8.0);
        let (left, right) = ui.splitter(Id::new("split"), body, &mut self.split, true, 6.0);
        // left: form widgets
        let rows = left.split_v(&[Len::Px(26.0); 8], 6.0);
        ui.label(rows[0], "Name:");
        ui.text_edit_ex(Id::new("name"), rows[1], &mut self.name, "type here", false);
        ui.checkbox(rows[2], &mut self.check, "A check box");
        let rr = rows[3].split_h(&[Len::Fill(1.0), Len::Fill(1.0)], 4.0);
        if ui.radio(rr[0], self.radio == 0, "Radio A") { self.radio = 0; }
        if ui.radio(rr[1], self.radio == 1, "Radio B") { self.radio = 1; }
        let items: Vec<String> = ["Brief", "Full", "Thumbnails"].iter().map(|s| s.to_string()).collect();
        ui.combo(Id::new("combo"), rows[4], &mut self.combo, &items);
        let br = rows[5].split_h(&[Len::Px(120.0), Len::Px(120.0)], 6.0);
        let b = ui.button(br[0], &format!("Clicked {}", self.clicks));
        if b.clicked { self.clicks += 1; }
        ui.tooltip(&b, Id::new("tip"), "Counts clicks");
        if ui.button(br[1], "Dialog…").clicked { self.dialog = true; }
        ui.progress(rows[6], (self.clicks % 10) as f32 / 10.0, &format!("{} %", (self.clicks % 10) * 10));
        // right: tabs with table / editor
        let (tabr, content) = right.cut_top(28.0);
        let tr = ui.tab_bar(Id::new("tabs"), tabr, &["Table".into(), "Editor".into()], self.tab, true);
        if let Some(i) = tr.clicked { self.tab = i; }
        if self.tab == 0 {
            let t = ui.theme().clone();
            let id = Id::new("table");
            let focused = ui.has_focus(id); ui.focusable(id);
            let opts = TableOpts { focused, alt_rows: true, ..Default::default() };
            let data = &self.rows;
            let resp = ui.table(id, content, &mut self.cols, data.len(), &mut self.table, &opts, &mut |ui, row, col, r, sel| {
                ui.text_in(r.shrink2(6.0, 0.0), &data[row][col], FontId::Sans, t.font_size, if sel { t.highlighted_text } else { t.text }, if col == 1 { 1.0 } else { 0.0 });
            });
            if let Some(r) = resp.clicked { self.table.cursor = r; ui.request_focus(id); }
        } else {
            ui.text_area(Id::new("editor"), content, &mut self.buf);
        }
        if self.dialog {
            let mut close = false;
            ui.modal(Id::new("dlg"), "A modal dialog", 360.0, 150.0, |ui| {
                let r = ui.take_top(40.0);
                ui.label_wrapped(r, "Dialogs block the window below. Press Enter or Escape.", ui.theme().window_text);
                let br = ui.take_bottom(28.0);
                if ui.dialog_buttons(br, &["OK", "Cancel"]).is_some() { close = true; }
            });
            if close { self.dialog = false; }
        }
    }
}

fn main() {
    let rows = (0..500).map(|i| [format!("file{i:03}.txt"), format!("{}", i * 1234), "2026-12-08 18:00".to_string()]).collect();
    let mut buf = TextBuffer::new("fn main() {\n    println!(\"Hello, pixelui!\");\n}\n");
    buf.line_numbers = true;
    pixelui::run(WindowSpec::new("pixelui gallery", 1000.0, 640.0), Theme::light(), |_| Gallery {
        name: String::new(), check: true, radio: 0, combo: 1, tab: 0, split: 0.35, table: TableState::default(),
        cols: vec![Column::new("Name", 200.0), Column::new("Size", 90.0).right(), Column::new("Date", 140.0)],
        rows, buf, dialog: false, clicks: 0, dark: false,
    });
}
