//! File lists on the X11 clipboard (CLIPBOARD selection) with the cut markers of GNOME and KDE.
//! Setting starts a thread that owns the selection and answers requests until another program
//! takes the clipboard over.
use crate::fileclip::{is_cut, parse_uri_list, payload, GNOME, OFFER, URI};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use x11rb::{connection::Connection, protocol::xproto::*, protocol::Event, wrapper::ConnectionExt as _, CURRENT_TIME};

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn atom(c: &impl Connection, n: &str) -> R<u32> { Ok(c.intern_atom(false, n.as_bytes())?.reply()?.atom) }

fn helper_window(c: &impl Connection, sn: usize) -> R<u32> {
    let root = c.setup().roots[sn].root;
    let w = c.generate_id()?;
    c.create_window(0, w, root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE))?;
    Ok(w)
}

/// Put `paths` on the clipboard. False if there is no X server.
pub fn set(paths: Vec<PathBuf>, cut: bool) -> bool {
    let Ok((c, sn)) = x11rb::connect(None) else { return false };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let _ = serve(c, sn, paths, cut, &tx); });
    rx.recv_timeout(Duration::from_secs(1)).unwrap_or(false)
}

fn serve(c: impl Connection, sn: usize, paths: Vec<PathBuf>, cut: bool, ready: &std::sync::mpsc::Sender<bool>) -> R<()> {
    let w = helper_window(&c, sn)?;
    let clipboard = atom(&c, "CLIPBOARD")?;
    let targets = atom(&c, "TARGETS")?;
    let offer: Vec<(u32, &str)> = OFFER.iter().map(|m| Ok((atom(&c, m)?, *m))).collect::<R<_>>()?;
    // a real timestamp from a property change
    c.change_property8(PropMode::REPLACE, w, AtomEnum::WM_NAME, AtomEnum::STRING, b"pixelui")?; c.flush()?;
    let mut time = CURRENT_TIME;
    let t0 = Instant::now();
    while time == CURRENT_TIME && t0.elapsed() < Duration::from_millis(500) {
        match c.poll_for_event()? { Some(Event::PropertyNotify(p)) => time = p.time, Some(_) => {} None => std::thread::sleep(Duration::from_millis(2)) }
    }
    c.set_selection_owner(w, clipboard, time)?;
    let ok = c.get_selection_owner(clipboard)?.reply()?.owner == w;
    let _ = ready.send(ok);
    if !ok { return Ok(()); }
    loop {
        match c.wait_for_event()? {
            Event::SelectionClear(_) => return Ok(()), // someone else owns the clipboard now
            Event::SelectionRequest(r) => {
                let prop = if r.property == 0 { r.target } else { r.property };
                let ok = if r.target == targets {
                    let mut list = vec![targets]; list.extend(offer.iter().map(|o| o.0));
                    c.change_property32(PropMode::REPLACE, r.requestor, prop, AtomEnum::ATOM, &list)?; true
                } else if let Some((a, m)) = offer.iter().find(|o| o.0 == r.target) && let Some(b) = payload(m, &paths, cut) {
                    c.change_property8(PropMode::REPLACE, r.requestor, prop, *a, &b)?; true
                } else { false };
                let ev = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor,
                    selection: r.selection, target: r.target, property: if ok { prop } else { 0 } };
                c.send_event(false, r.requestor, EventMask::NO_EVENT, ev)?; c.flush()?;
            }
            _ => {}
        }
    }
}

/// Files on the clipboard and whether they were cut. None if there is no file list.
pub fn get() -> Option<(Vec<PathBuf>, bool)> { get_inner().ok().flatten() }

fn get_inner() -> R<Option<(Vec<PathBuf>, bool)>> {
    let (c, sn) = x11rb::connect(None)?;
    let w = helper_window(&c, sn)?;
    let clipboard = atom(&c, "CLIPBOARD")?;
    if c.get_selection_owner(clipboard)?.reply()?.owner == 0 { return Ok(None); }
    let prop = atom(&c, "PIXELUI_CLIP")?;
    let read = |target: u32| -> Option<Vec<u8>> {
        c.convert_selection(w, clipboard, target, prop, CURRENT_TIME).ok()?; c.flush().ok()?;
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(1) {
            match c.poll_for_event().ok()? {
                Some(Event::SelectionNotify(n)) if n.requestor == w => {
                    if n.property == 0 { return None; }
                    let p = c.get_property(true, w, prop, AtomEnum::ANY, 0, 1 << 24).ok()?.reply().ok()?;
                    return Some(p.value);
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        None
    };
    let targets = atom(&c, "TARGETS")?;
    let tl = read(targets).unwrap_or_default();
    let mut mimes = Vec::new();
    for a in tl.chunks_exact(4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]])) {
        if let Ok(r) = c.get_atom_name(a)?.reply() { mimes.push(String::from_utf8_lossy(&r.name).into_owned()); }
    }
    let Some(mime) = [URI, GNOME].into_iter().find(|m| mimes.iter().any(|x| x == m)) else { return Ok(None) };
    let Some(bytes) = read(atom(&c, mime)?) else { return Ok(None) };
    let files = parse_uri_list(&String::from_utf8_lossy(&bytes));
    if files.is_empty() { return Ok(None); }
    let cut = is_cut(&mimes, |m| atom(&c, m).ok().and_then(&read));
    Ok(Some((files, cut)))
}
