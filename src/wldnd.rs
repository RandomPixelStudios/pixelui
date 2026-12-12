//! Native Wayland drag & drop of files (winit has none): receiving drops and dragging files out.
//!
//! Uses winit's own Wayland connection (a second event queue on the same `wl_display`) and the
//! window's `wl_surface`. Its events are dispatched on a thread of their own; results reach the
//! event loop as [`Msg`]s plus a wake-up.
use std::{collections::HashMap, io::{Read, Write}, path::PathBuf, sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex}};
use wayland_client::{
    backend::{Backend, ObjectId}, event_created_child, globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_data_device::{self, WlDataDevice}, wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer}, wl_data_source::{self, WlDataSource}, wl_pointer::{self, WlPointer},
        wl_registry::WlRegistry, wl_seat::{self, WlSeat}, wl_surface::WlSurface},
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};

const URI: &str = "text/uri-list";
const PLAIN: &str = "text/plain;charset=utf-8";

/// What the drag & drop thread reports to the event loop.
pub enum Msg {
    /// Files dropped on the window at surface position (x, y).
    Dropped(Vec<PathBuf>, (f32, f32)),
    /// A drag we started is over (dropped somewhere or cancelled): the mouse button is up again.
    DragEnded,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Handle {
    conn: Connection,
    qh: QueueHandle<State>,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    surface: WlSurface,
    serial: Arc<AtomicU32>,
    data: Arc<Mutex<Vec<PathBuf>>>,
    pub msgs: Arc<Mutex<Vec<Msg>>>,
}

struct State {
    conn: Connection,
    qh: QueueHandle<State>,
    surface: ObjectId,
    pointer: Option<WlPointer>,
    offers: HashMap<ObjectId, Vec<String>>,
    current: Option<WlDataOffer>,
    pos: (f64, f64),
    serial: Arc<AtomicU32>,
    data: Arc<Mutex<Vec<PathBuf>>>,
    msgs: Arc<Mutex<Vec<Msg>>>,
    wake: Wake,
}

fn debug() -> bool { std::env::var_os("PIXELUI_DEBUG").is_some() }

impl State { fn send(&self, m: Msg) { self.msgs.lock().unwrap().push(m); (self.wake)(); } }

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://")).map(|r| r.strip_prefix("localhost").unwrap_or(r))
        .map(|p| PathBuf::from(percent_decode(p))).collect()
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

impl Handle {
    /// # Safety
    /// `display` and `surface` must be winit's live `wl_display` and the main window's `wl_surface`.
    pub unsafe fn new(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void, wake: Wake) -> Option<Handle> {
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let conn = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
        let qh = queue.handle();
        let manager: WlDataDeviceManager = globals.bind(&qh, 1..=3, ()).ok()?;
        let seat: WlSeat = globals.bind(&qh, 1..=7, ()).ok()?;
        let device = manager.get_data_device(&seat, &qh, ());
        let sid = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast()) }.ok()?;
        let surface = WlSurface::from_id(&conn, sid.clone()).ok()?;
        let (serial, data, msgs) = (Arc::new(AtomicU32::new(0)), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let mut st = State { conn: conn.clone(), qh: qh.clone(), surface: sid, pointer: None, offers: HashMap::new(), current: None, pos: (0.0, 0.0),
            serial: serial.clone(), data: data.clone(), msgs: msgs.clone(), wake };
        // seat capabilities arrive now: our own wl_pointer, to learn the serial of button presses
        queue.roundtrip(&mut st).ok()?;
        std::thread::spawn(move || { while queue.blocking_dispatch(&mut st).is_ok() {} });
        Some(Handle { conn, qh, manager, device, surface, serial, data, msgs })
    }

    /// Drag `paths` out of the window. Call while the left button is held. False if not possible.
    pub fn start_drag(&self, paths: Vec<PathBuf>) -> bool {
        let serial = self.serial.load(Ordering::SeqCst);
        if serial == 0 || paths.is_empty() { return false; }
        *self.data.lock().unwrap() = paths;
        let src = self.manager.create_data_source(&self.qh, ());
        src.offer(URI.into());
        src.offer(PLAIN.into());
        if src.version() >= 3 { src.set_actions(DndAction::Copy | DndAction::Move); }
        if debug() { eprintln!("wldnd: start_drag serial={serial}"); }
        self.device.start_drag(Some(&src), &self.surface, None, serial);
        let _ = self.conn.flush();
        true
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(_: &mut Self, _: &WlDataDeviceManager, _: <WlDataDeviceManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlSeat, ()> for State {
    fn event(st: &mut Self, seat: &WlSeat, ev: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = ev
            && c.contains(wl_seat::Capability::Pointer) && st.pointer.is_none() { st.pointer = Some(seat.get_pointer(qh, ())); }
    }
}
impl Dispatch<WlPointer, ()> for State {
    fn event(st: &mut Self, _: &WlPointer, ev: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } = ev { st.serial.store(serial, Ordering::SeqCst); }
    }
}
impl Dispatch<WlDataOffer, ()> for State {
    fn event(st: &mut Self, offer: &WlDataOffer, ev: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = ev { st.offers.entry(offer.id()).or_default().push(mime_type); }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    fn event(st: &mut Self, _: &WlDataDevice, ev: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            wl_data_device::Event::Enter { serial, surface, x, y, id } => {
                st.pos = (x, y);
                if let Some(o) = st.current.take() && Some(&o) != id.as_ref() { st.offers.remove(&o.id()); o.destroy(); }
                let Some(o) = id else { return };
                if debug() { eprintln!("wldnd: enter, offers {:?}", st.offers.get(&o.id())); }
                let files = surface.id() == st.surface && st.offers.get(&o.id()).is_some_and(|m| m.iter().any(|m| m == URI));
                o.accept(serial, files.then(|| URI.to_string()));
                if o.version() >= 3 { if files { o.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy); } else { o.set_actions(DndAction::empty(), DndAction::empty()); } }
                if files { st.current = Some(o); } else { st.offers.remove(&o.id()); o.destroy(); }
            }
            wl_data_device::Event::Motion { x, y, .. } => st.pos = (x, y),
            wl_data_device::Event::Leave => { if let Some(o) = st.current.take() { st.offers.remove(&o.id()); o.destroy(); } }
            wl_data_device::Event::Drop => {
                let Some(o) = st.current.take() else { return };
                st.offers.remove(&o.id());
                let Ok((mut rd, wr)) = std::io::pipe() else { o.destroy(); return };
                o.receive(URI.into(), std::os::fd::AsFd::as_fd(&wr));
                drop(wr);
                let _ = st.conn.flush();
                let (msgs, wake, pos, conn) = (st.msgs.clone(), st.wake.clone(), st.pos, st.conn.clone());
                std::thread::spawn(move || {
                    let mut text = String::new();
                    let _ = rd.read_to_string(&mut text);
                    if o.version() >= 3 { o.finish(); }
                    o.destroy();
                    let _ = conn.flush();
                    let files = parse_uri_list(&text);
                    if debug() { eprintln!("wldnd: dropped {files:?} at {pos:?}"); }
                    if !files.is_empty() { msgs.lock().unwrap().push(Msg::Dropped(files, (pos.0 as f32, pos.1 as f32))); wake(); }
                });
            }
            wl_data_device::Event::Selection { id: Some(o) } => { st.offers.remove(&o.id()); o.destroy(); }
            _ => {}
        }
    }
    event_created_child!(State, WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ())]);
}
impl Dispatch<WlDataSource, ()> for State {
    fn event(st: &mut Self, src: &WlDataSource, ev: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            wl_data_source::Event::Send { mime_type, fd } => {
                let paths = st.data.lock().unwrap().clone();
                let text = if mime_type == URI { uri_list(&paths) } else { paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n") };
                std::thread::spawn(move || { let mut f = std::fs::File::from(fd); let _ = f.write_all(text.as_bytes()); });
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => { if debug() { eprintln!("wldnd: drag ended"); } src.destroy(); st.send(Msg::DragEnded); }
            _ => {}
        }
        let _ = &st.qh;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn uri_roundtrip() {
        let p = vec![std::path::PathBuf::from("/tmp/a b/ü%.txt")];
        assert_eq!(super::parse_uri_list(&super::uri_list(&p)), p);
    }
}
