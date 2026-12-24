//! Small platform helpers: dark mode detection and clipboard.
use std::cell::RefCell;

/// Does the desktop use a dark theme? The answer is kept for a few seconds: on Linux it starts a program.
pub fn prefers_dark() -> bool {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = *last && t.elapsed().as_secs() < 5 { return v; }
    let v = detect_dark();
    *last = Some((std::time::Instant::now(), v));
    v
}

fn detect_dark() -> bool {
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
        // one call for all keys instead of one process per key
        if let Ok(o) = std::process::Command::new("gsettings").args(["list-recursively", "org.gnome.desktop.interface"]).output() {
            let t = String::from_utf8_lossy(&o.stdout).to_lowercase();
            if t.lines().any(|l| (l.contains(" color-scheme ") || l.contains(" gtk-theme ")) && l.contains("dark")) { return true; }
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

/// Clipboard of a [`crate::Headless`] app: only in memory, the one of the desktop stays untouched.
#[derive(Default)]
struct Fake { text: Option<String>, files: Option<(Vec<std::path::PathBuf>, bool)> }
thread_local! { static FAKE: RefCell<Option<Fake>> = const { RefCell::new(None) }; }
pub(crate) fn use_fake_clipboard() { FAKE.with(|f| { f.borrow_mut().get_or_insert_default(); }); }
fn fake<R>(f: impl FnOnce(&mut Fake) -> R) -> Option<R> { FAKE.with(|c| c.borrow_mut().as_mut().map(f)) }

/// Put text on the clipboard.
pub fn set_clipboard(text: &str) { if fake(|f| *f = Fake { text: Some(text.into()), files: None }).is_some() { return; } with_clip(|c| { let _ = c.set_text(text.to_string()); }); }
/// Put an RGBA image on the clipboard. False if that failed.
pub fn set_clipboard_image(w: u32, h: u32, rgba: &[u8]) -> bool {
    if fake(|f| *f = Fake::default()).is_some() { return true; }
    with_clip(|c| c.set_image(arboard::ImageData { width: w as usize, height: h as usize, bytes: std::borrow::Cow::Borrowed(rgba) }).is_ok()).unwrap_or(false)
}
/// Read text from the clipboard.
pub fn clipboard() -> Option<String> { if let Some(t) = fake(|f| f.text.clone()) { return t; } with_clip(|c| c.get_text().ok()).flatten() }

/// Put a list of files on the clipboard the way file managers do, copied or `cut`, so they can be pasted
/// in Dolphin, Nautilus, Thunar, Explorer…: text/uri-list plus the cut markers of GNOME and KDE on Linux,
/// CF_HDROP plus "Preferred DropEffect" on Windows. Returns false if the clipboard refused it.
pub fn set_clipboard_files_cut(paths: &[std::path::PathBuf], cut: bool) -> bool {
    if fake(|f| *f = Fake { text: None, files: Some((paths.to_vec(), cut)) }).is_some() { return true; }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(h) = crate::wldnd::handle() && h.set_clipboard(paths.to_vec(), cut) { return true; }
        if crate::wldnd::handle().is_none() && crate::xclip::set(paths.to_vec(), cut) { return true; }
    }
    let ok = with_clip(|c| c.set().file_list(paths).is_ok()).unwrap_or(false);
    #[cfg(windows)]
    if ok { win_drop_effect::set(if cut { 2 } else { 1 }); }
    ok
}
/// Put a list of copied files on the clipboard (see [`set_clipboard_files_cut`]).
pub fn set_clipboard_files(paths: &[std::path::PathBuf]) -> bool { set_clipboard_files_cut(paths, false) }

/// Files on the clipboard and whether they were cut, as other file managers put them there. None if there are none.
pub fn clipboard_files_cut() -> Option<(Vec<std::path::PathBuf>, bool)> {
    if let Some(r) = fake(|f| f.files.clone()) { return r; }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(h) = crate::wldnd::handle() { if let Some(r) = h.clipboard() { return Some(r); } }
        else if let Some(r) = crate::xclip::get() { return Some(r); }
    }
    let files = with_clip(|c| c.get().file_list().ok()).flatten().unwrap_or_default();
    if files.is_empty() { return None; }
    #[cfg(windows)]
    let cut = win_drop_effect::get() == Some(2);
    #[cfg(not(windows))]
    let cut = false;
    Some((files, cut))
}
/// Files on the clipboard (see [`clipboard_files_cut`]). Empty if there are none.
pub fn clipboard_files() -> Vec<std::path::PathBuf> { clipboard_files_cut().map(|r| r.0).unwrap_or_default() }

/// Explorer's "Preferred DropEffect" clipboard format: 1 = copy, 2 = move (cut).
#[cfg(windows)]
mod win_drop_effect {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
        fn SetClipboardData(fmt: u32, h: isize) -> isize;
        fn GetClipboardData(fmt: u32) -> isize;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(h: isize) -> *mut u8;
        fn GlobalUnlock(h: isize) -> i32;
        fn GlobalFree(h: isize) -> isize;
        fn Sleep(ms: u32);
    }
    fn format() -> u32 { let n: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(Some(0)).collect(); unsafe { RegisterClipboardFormatW(n.as_ptr()) } }
    fn open() -> bool { for _ in 0..10 { if unsafe { OpenClipboard(0) } != 0 { return true; } unsafe { Sleep(20) }; } false }
    pub fn set(effect: u32) {
        if !open() { return; }
        unsafe {
            let h = GlobalAlloc(0x0002, 4); // GMEM_MOVEABLE
            if h != 0 {
                let p = GlobalLock(h);
                if !p.is_null() { (p as *mut u32).write_unaligned(effect); GlobalUnlock(h); }
                if SetClipboardData(format(), h) == 0 { GlobalFree(h); }
            }
            CloseClipboard();
        }
    }
    pub fn get() -> Option<u32> {
        if !open() { return None; }
        unsafe {
            let h = GetClipboardData(format());
            let r = if h != 0 { let p = GlobalLock(h); let v = (!p.is_null()).then(|| (p as *const u32).read_unaligned()); GlobalUnlock(h); v } else { None };
            CloseClipboard();
            r
        }
    }
}
