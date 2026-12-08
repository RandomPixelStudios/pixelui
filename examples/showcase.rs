//! The general-purpose widgets: scroll area, form rows, slider, spin box, toggle, spinner, toasts,
//! tree view and file dialog.
use pixelui::*;

struct Node { key: u64, name: &'static str, children: Vec<Node> }

struct Showcase {
    volume: f32, count: f64, price: f64, wifi: bool, dark: bool, name: String,
    tree: TreeState, root: Vec<Node>, picked: String, dialog: Option<FileDialog>, busy: bool,
}

fn flatten(nodes: &[Node], depth: usize, st: &TreeState, out: &mut Vec<TreeItem>) {
    for n in nodes {
        out.push(TreeItem::new(n.key, n.name, depth, !n.children.is_empty()));
        if st.is_expanded(n.key) { flatten(&n.children, depth + 1, st, out); }
    }
}

impl App for Showcase {
    fn update(&mut self, ui: &mut Ui) {
        ui.set_theme(if self.dark { Theme::dark() } else { Theme::light() });
        let body = ui.rect.shrink(10.0);
        let cols = body.split_h(&[Len::Fill(1.0), Len::Fill(1.0)], 12.0);
        // left: a scrollable form
        let g = ui.group_box(cols[0], "Settings (scroll area)");
        ui.scroll_area(Id::new("form"), g, |ui| {
            let f = ui.form_row("Name:", 110.0);
            ui.text_edit_ex(Id::new("name"), f, &mut self.name, "your name", false);
            let f = ui.form_row("Volume:", 110.0);
            let (l, s) = f.cut_right(50.0);
            ui.slider(Id::new("vol"), s, &mut self.volume, 0.0, 100.0, 1.0);
            ui.label(l, &format!("{:.0} %", self.volume));
            let f = ui.form_row("Count:", 110.0);
            ui.spin_box(Id::new("count"), f.cut_left(120.0).0, &mut self.count, 0.0, 99.0, 1.0, 0);
            let f = ui.form_row("Price:", 110.0);
            ui.spin_box(Id::new("price"), f.cut_left(120.0).0, &mut self.price, 0.0, 1000.0, 0.5, 2);
            let r = ui.row(0.0, 6.0); ui.toggle(r, &mut self.wifi, "Wi-Fi");
            let r = ui.row(0.0, 6.0); ui.toggle(r, &mut self.dark, "Dark theme");
            let r = ui.row(0.0, 6.0);
            let (b, sp) = r.cut_left(140.0);
            if ui.button(b, if self.busy { "Stop" } else { "Start work" }).clicked { self.busy = !self.busy; }
            if self.busy { ui.spinner(Rect::new(sp.x + 8.0, sp.y, sp.h, sp.h)); }
            let r = ui.row(0.0, 6.0);
            if ui.button(r.cut_left(140.0).0, "Show toast").clicked { ui.toast(format!("Hello {}!", if self.name.is_empty() { "world" } else { &self.name })); }
            let r = ui.row(0.0, 6.0);
            let b = r.split_h(&[Len::Px(110.0), Len::Px(110.0), Len::Px(110.0)], 6.0);
            if ui.button(b[0], "Open…").clicked { self.dialog = Some(FileDialog::open("Open file").filter("Text", &["*.txt", "*.md"]).filter("All files", &["*"])); }
            if ui.button(b[1], "Save…").clicked { self.dialog = Some(FileDialog::save("Save as", "untitled.txt")); }
            if ui.button(b[2], "Folder…").clicked { self.dialog = Some(FileDialog::folder("Choose folder")); }
            let r = ui.row(0.0, 6.0); ui.label(r, &format!("Picked: {}", self.picked));
            for i in 1..=12 { let r = ui.row(0.0, 2.0); ui.label(r, &format!("Filler line {i} to show scrolling")); }
        });
        // right: tree
        let g = ui.group_box(cols[1], "Tree view");
        let mut items = Vec::new();
        flatten(&self.root, 0, &self.tree, &mut items);
        let resp = ui.tree(Id::new("tree"), g, &items, &mut self.tree);
        if let Some(i) = resp.activated { ui.toast(format!("Activated {}", items[i].label)); }
        // file dialog on top
        if let Some(d) = &mut self.dialog {
            if let Some(res) = d.show(ui) {
                self.picked = res.map(|p| p.display().to_string()).unwrap_or("(cancelled)".into());
                self.dialog = None;
            }
        }
    }
}

fn main() {
    let leaf = |key, name| Node { key, name, children: vec![] };
    let root = vec![
        Node { key: 1, name: "Documents", children: vec![leaf(2, "letter.txt"), Node { key: 3, name: "Work", children: vec![leaf(4, "plan.md"), leaf(5, "budget.ods")] }] },
        Node { key: 6, name: "Pictures", children: vec![leaf(7, "cat.png"), leaf(8, "dog.jpg")] },
        leaf(9, "notes.txt"),
    ];
    pixelui::run(WindowSpec::new("pixelui showcase", 900.0, 560.0), Theme::light(), |_| Showcase {
        volume: 40.0, count: 3.0, price: 9.5, wifi: true, dark: false, name: String::new(),
        tree: TreeState::default(), root, picked: "-".into(), dialog: None, busy: false,
    });
}
