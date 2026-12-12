//! Small platform helpers: dark mode detection and clipboard.
use std::cell::RefCell;

pub fn prefers_dark() -> bool {
    #[cfg(windows)]
    {
        // Read the registry directly: spawning reg.exe from a GUI app opens a console window.
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegGetValueW(hkey: isize, sub: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        }
        const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
        const RRF_RT_REG_DWORD: u32 = 0x10;
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (sub, val) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("AppsUseLightTheme"));
        let mut data: u32 = 1;
        let mut len: u32 = 4;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut data as *mut u32 as *mut u8, &mut len) };
        return r == 0 && data == 0;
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

/// Put a list of files on the clipboard the way file managers do (text/uri-list on Linux, CF_HDROP on Windows).
/// Returns false if the platform clipboard refused it.
pub fn set_clipboard_files(paths: &[std::path::PathBuf]) -> bool {
    with_clip(|c| c.set().file_list(paths).is_ok()).unwrap_or(false)
}
/// Read a list of files copied in a file manager (or by [`set_clipboard_files`]). Empty if there is none.
pub fn clipboard_files() -> Vec<std::path::PathBuf> {
    with_clip(|c| c.get().file_list().ok()).flatten().unwrap_or_default()
}
