//! Small platform helpers: dark mode detection and clipboard.
use std::cell::RefCell;

pub fn prefers_dark() -> bool {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("reg").args(["query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"]).output();
        return out.map(|o| String::from_utf8_lossy(&o.stdout).contains("0x0")).unwrap_or(false);
    }
    #[cfg(not(windows))]
    {
        if let Ok(o) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output() {
            if String::from_utf8_lossy(&o.stdout).contains("dark") { return true; }
        }
        if let Ok(o) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "gtk-theme"]).output() {
            if String::from_utf8_lossy(&o.stdout).to_lowercase().contains("dark") { return true; }
        }
        let kde = dirs_config().join("kdeglobals");
        if let Ok(s) = std::fs::read_to_string(kde) {
            if let Some(l) = s.lines().find(|l| l.starts_with("BackgroundNormal=")) {
                let v: Vec<u32> = l[17..].split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() >= 3 && v[0] + v[1] + v[2] < 300 { return true; }
            }
        }
        false
    }
}

#[cfg(not(windows))]
fn dirs_config() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config"))
}

thread_local! { static CLIP: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) }; }

fn with_clip<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Option<R> {
    CLIP.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() { *c = arboard::Clipboard::new().ok(); }
        c.as_mut().map(f)
    })
}

/// Put text on the clipboard.
pub fn set_clipboard(text: &str) { with_clip(|c| { let _ = c.set_text(text.to_string()); }); }
/// Read text from the clipboard.
pub fn clipboard() -> Option<String> { with_clip(|c| c.get_text().ok()).flatten() }
