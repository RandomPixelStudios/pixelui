//! Minimal Total-Commander-style browser: two lists, Tab switches, Enter opens, Backspace goes up.
use pixelui::prelude::*;
use std::path::PathBuf;

fn list(dir: &PathBuf) -> Vec<String> {
    let mut v: Vec<(bool, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|e| (!e.path().is_dir(), e.file_name().to_string_lossy().into_owned())).collect();
    v.sort_by(|a, b| (a.0, a.1.to_lowercase()).cmp(&(b.0, b.1.to_lowercase())));
    std::iter::once("[..]".to_string()).chain(v.into_iter().map(|(f, n)| if f { n } else { format!("[{n}]") })).collect()
}

fn panel(start: PathBuf) -> ListView {
    let mut dir = start.clone();
    let mut go = move |lv: &mut ListView, name: &str| {
        let next = if name == "[..]" { dir.parent().map(|p| p.to_path_buf()) }
            else if name.starts_with('[') { Some(dir.join(&name[1..name.len() - 1])) } else { None };
        if let Some(n) = next { dir = n; lv.set_items(list(&dir)); }
    };
    let go2 = std::rc::Rc::new(std::cell::RefCell::new(move |lv: &mut ListView, n: &str| go(lv, n)));
    let g = go2.clone();
    ListView::new(list(&start))
        .on_activate(move |lv, i, _| { let n = lv.items()[i].clone(); (g.borrow_mut())(lv, &n) })
        .on_key(move |lv, k, _| { if *k == Key::Backspace { (go2.borrow_mut())(lv, "[..]"); true } else { false } })
}

fn main() {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or("/".into()));
    App::new("pixelui – two panels").size(1100, 700).run(
        Column::new()
            .push(Row::new().spacing(4.0).push(panel(home.clone())).push(panel(PathBuf::from("/"))))
            .push(Row::new().push(Button::new("F3 View")).push(Button::new("F5 Copy")).push(Button::new("F10 Quit").on_click(|c| c.quit()))),
    );
}
