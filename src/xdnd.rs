//! Dragging files out of the window to other programs on X11 (XDND source, protocol version 5).
//!
//! The drag runs in its own thread with its own X connection. It follows the pointer with
//! `QueryPointer` (works while our window holds the implicit button grab), talks XDND to whatever
//! XdndAware window is under the pointer, and serves the dropped file list as `text/uri-list`.
//! Over our own window nothing is sent: the application handles internal drags itself.
use std::path::PathBuf;
use std::time::{Duration, Instant};
use x11rb::{connection::Connection, protocol::xproto::*, protocol::Event, wrapper::ConnectionExt as _};

/// Start dragging `paths`. `own` is the X window id of our window. Returns false if X11 is not available.
pub fn start(own: u32, paths: Vec<PathBuf>) -> bool {
    let Ok((c, sn)) = x11rb::connect(None) else { return false };
    std::thread::spawn(move || { let _ = run(c, sn, own, paths); });
    true
}

fn uri_list(paths: &[PathBuf]) -> String {
    let mut s = String::new();
    for p in paths {
        s.push_str("file://");
        for b in p.to_string_lossy().bytes() {
            if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char); } else { s.push_str(&format!("%{b:02X}")); }
        }
        s.push_str("\r\n");
    }
    s
}

fn run(c: impl Connection, sn: usize, own: u32, paths: Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let root = c.setup().roots[sn].root;
    let at = |n: &str| -> Result<u32, Box<dyn std::error::Error>> { Ok(c.intern_atom(false, n.as_bytes())?.reply()?.atom) };
    let (aware, enter, position, status, leave, drop_, finished) =
        (at("XdndAware")?, at("XdndEnter")?, at("XdndPosition")?, at("XdndStatus")?, at("XdndLeave")?, at("XdndDrop")?, at("XdndFinished")?);
    let (selection, copy, type_list) = (at("XdndSelection")?, at("XdndActionCopy")?, at("XdndTypeList")?);
    let (uri, gnome, plain, utf8, targets_a) = (at("text/uri-list")?, at("x-special/gnome-copied-files")?, at("text/plain")?, at("UTF8_STRING")?, at("TARGETS")?);
    let data = uri_list(&paths);
    let gnome_data = format!("copy\n{}", data.replace("\r\n", "\n").trim_end());
    let plain_data = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n");

    // our source window, owner of XdndSelection; a property change gives us a real server timestamp
    let w = c.generate_id()?;
    c.create_window(0, w, root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE))?;
    let types = [uri, gnome, plain, utf8];
    c.change_property32(PropMode::REPLACE, w, type_list, AtomEnum::ATOM, &types)?;
    c.flush()?;
    let mut time = 0u32;
    let t0 = Instant::now();
    while time == 0 && t0.elapsed() < Duration::from_millis(500) {
        match c.poll_for_event()? { Some(Event::PropertyNotify(p)) => time = p.time, Some(_) => {}, None => std::thread::sleep(Duration::from_millis(2)) }
    }
    c.set_selection_owner(w, selection, time)?;

    let send = |target: u32, t: u32, d: [u32; 5]| -> Result<(), Box<dyn std::error::Error>> {
        c.send_event(false, target, EventMask::NO_EVENT, ClientMessageEvent::new(32, target, t, d))?; c.flush()?; Ok(())
    };
    // XdndAware window under the pointer (top-level, or a client window inside a frame)
    let find = |x: i16, y: i16| -> Result<(u32, u32), Box<dyn std::error::Error>> {
        let mut cur = root;
        loop {
            let p = c.get_property(false, cur, aware, AtomEnum::ANY, 0, 1)?.reply()?;
            if p.value_len > 0 { return Ok((cur, p.value32().and_then(|mut v| v.next()).unwrap_or(5).min(5))); }
            let t = c.translate_coordinates(root, cur, x, y)?.reply()?;
            if t.child == 0 { return Ok((0, 0)); }
            cur = t.child;
        }
    };

    let mut target = 0u32; let mut accepted = false; let mut dropped_at: Option<Instant> = None;
    let mut last = (i16::MIN, i16::MIN);
    let start = Instant::now();
    loop {
        // answer the drop target's data requests
        while let Some(ev) = c.poll_for_event()? {
            match ev {
                Event::ClientMessage(m) if m.type_ == status => { accepted = m.data.as_data32()[1] & 1 == 1; }
                Event::ClientMessage(m) if m.type_ == finished => { return Ok(()); }
                Event::SelectionRequest(r) => {
                    let prop = if r.property == 0 { r.target } else { r.property };
                    let ok = if r.target == targets_a {
                        c.change_property32(PropMode::REPLACE, r.requestor, prop, AtomEnum::ATOM, &[targets_a, uri, gnome, plain, utf8])?; true
                    } else if r.target == uri { c.change_property8(PropMode::REPLACE, r.requestor, prop, uri, data.as_bytes())?; true }
                    else if r.target == gnome { c.change_property8(PropMode::REPLACE, r.requestor, prop, gnome, gnome_data.as_bytes())?; true }
                    else if r.target == plain || r.target == utf8 { c.change_property8(PropMode::REPLACE, r.requestor, prop, r.target, plain_data.as_bytes())?; true }
                    else { false };
                    let ev = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor,
                        selection: r.selection, target: r.target, property: if ok { prop } else { 0 } };
                    c.send_event(false, r.requestor, EventMask::NO_EVENT, ev)?; c.flush()?;
                }
                _ => {}
            }
        }
        if let Some(t) = dropped_at {
            // wait for XdndFinished (and serve the data meanwhile), but not forever
            if t.elapsed() > Duration::from_secs(10) { return Ok(()); }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        if start.elapsed() > Duration::from_secs(600) { return Ok(()); }
        let q = c.query_pointer(root)?.reply()?;
        let button_down = u16::from(q.mask) & u16::from(KeyButMask::BUTTON1) != 0;
        let (x, y) = (q.root_x, q.root_y);
        if !button_down {
            if target != 0 {
                if accepted { send(target, drop_, [w, 0, time, 0, 0])?; dropped_at = Some(Instant::now()); continue; }
                send(target, leave, [w, 0, 0, 0, 0])?;
            }
            return Ok(());
        }
        if (x, y) != last {
            last = (x, y);
            let (t, ver) = find(x, y)?;
            let t = if t == own { 0 } else { t };
            if t != target {
                if target != 0 { send(target, leave, [w, 0, 0, 0, 0])?; }
                target = t; accepted = false;
                if target != 0 { send(target, enter, [w, (ver << 24) | 1, uri, gnome, plain])?; }
            }
            if target != 0 { send(target, position, [w, 0, ((x as u16 as u32) << 16) | y as u16 as u32, time, copy])?; }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
