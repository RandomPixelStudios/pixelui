//! Formats file managers use to exchange file lists, on the clipboard and by drag & drop.
//! "Cut" is marked differently per desktop: GNOME (and Nemo, Caja, Thunar, PCManFM) use
//! `x-special/gnome-copied-files` ("cut\n" + URIs), KDE uses `application/x-kde-cutselection` ("1").
use std::path::PathBuf;

pub const URI: &str = "text/uri-list";
pub const GNOME: &str = "x-special/gnome-copied-files";
pub const KDE_CUT: &str = "application/x-kde-cutselection";
pub const PLAIN_UTF8: &str = "text/plain;charset=utf-8";
pub const PLAIN: &str = "text/plain";
pub const UTF8_STRING: &str = "UTF8_STRING";

/// Formats offered for a file list, best first.
pub const OFFER: &[&str] = &[URI, GNOME, KDE_CUT, PLAIN_UTF8, PLAIN, UTF8_STRING];

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() && let Ok(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(()) { out.push(v); i += 3; continue; }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn uri(p: &std::path::Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char); } else { s.push_str(&format!("%{b:02X}")); }
    }
    s
}

pub fn uri_list(paths: &[PathBuf]) -> String { paths.iter().map(|p| uri(p) + "\r\n").collect() }

/// Paths from a uri-list, or from text with one path or file:// URI per line.
pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && *l != "cut" && *l != "copy")
        .filter_map(|l| match l.strip_prefix("file://") { Some(r) => Some(percent_decode(r.strip_prefix("localhost").unwrap_or(r))), None => l.starts_with('/').then(|| l.to_string()) })
        .map(PathBuf::from).collect()
}

/// The bytes for `mime` describing `paths` (cut or copied).
pub fn payload(mime: &str, paths: &[PathBuf], cut: bool) -> Option<Vec<u8>> {
    Some(match mime {
        URI => uri_list(paths).into_bytes(),
        GNOME => format!("{}\n{}", if cut { "cut" } else { "copy" }, paths.iter().map(|p| uri(p)).collect::<Vec<_>>().join("\n")).into_bytes(),
        KDE_CUT => if cut { b"1".to_vec() } else { b"0".to_vec() },
        PLAIN_UTF8 | PLAIN | UTF8_STRING => paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n").into_bytes(),
        _ => return None,
    })
}

/// Did the other program cut the files? `read` fetches the bytes of a format.
pub fn is_cut(mimes: &[String], mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> bool {
    if mimes.iter().any(|m| m == KDE_CUT) && let Some(b) = read(KDE_CUT) { return b.first() == Some(&b'1'); }
    if mimes.iter().any(|m| m == GNOME) && let Some(b) = read(GNOME) { return b.starts_with(b"cut"); }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let p = vec![PathBuf::from("/tmp/a b/ü%.txt"), PathBuf::from("/x")];
        assert_eq!(parse_uri_list(&uri_list(&p)), p);
        let g = String::from_utf8(payload(GNOME, &p, true).unwrap()).unwrap();
        assert!(g.starts_with("cut\nfile:///tmp/a%20b/"));
        assert_eq!(parse_uri_list(&g), p);
        let mimes = vec![GNOME.to_string()];
        assert!(is_cut(&mimes, |m| payload(m, &p, true)));
        assert!(!is_cut(&mimes, |m| payload(m, &p, false)));
    }
}
