//! Native Wayland drag & drop of files (winit has none): receiving drops and dragging files out.
//!
//! Uses winit's own Wayland connection (a second event queue on the same `wl_display`) and the
//! window's `wl_surface`. Its events are dispatched on a thread of their own; results reach the
//! event loop as [`Msg`]s plus a wake-up.
use std::{collections::HashMap, io::{Read, Write}, path::PathBuf, sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex}};
use wayland_client::{
    backend::{Backend, ObjectId}, event_created_child, globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_data_device::{self, WlDataDevice}, wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer}, wl_data_source::{self, WlDataSource}, wl_pointer::{self, WlPointer}, wl_keyboard::{self, WlKeyboard},
        wl_registry::WlRegistry, wl_seat::{self, WlSeat}, wl_surface::WlSurface},
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};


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
    input_serial: Arc<AtomicU32>,
    data: Arc<Mutex<Vec<PathBuf>>>,
    clip: Arc<Mutex<(Vec<PathBuf>, bool)>>,
    selection: Arc<Mutex<Option<(WlDataOffer, Vec<String>)>>>,
    pub msgs: Arc<Mutex<Vec<Msg>>>,
}

/// Which of our data sources an event is for.
#[derive(Clone, Copy, PartialEq)]
pub enum Src { Drag, Clip }

static HANDLE: std::sync::OnceLock<Handle> = std::sync::OnceLock::new();
/// The Wayland drag & drop / clipboard connection, if the windows run on Wayland.
pub fn handle() -> Option<&'static Handle> { HANDLE.get() }

struct State {
    conn: Connection,
    qh: QueueHandle<State>,
    surface: ObjectId,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    input_serial: Arc<AtomicU32>,
    clip: Arc<Mutex<(Vec<PathBuf>, bool)>>,
    selection: Arc<Mutex<Option<(WlDataOffer, Vec<String>)>>>,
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

use crate::fileclip::{parse_uri_list, payload, OFFER, URI};

impl Handle {
    /// # Safety
    /// `display` and `surface` must be winit's live `wl_display` and the main window's `wl_surface`.
    pub unsafe fn init(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void, wake: Wake) -> bool {
        if HANDLE.get().is_some() { return true; }
        match unsafe { Self::new(display, surface, wake) } { Some(h) => { let _ = HANDLE.set(h); true } None => false }
    }
    unsafe fn new(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void, wake: Wake) -> Option<Handle> {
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
        let (input_serial, clip, selection) = (Arc::new(AtomicU32::new(0)), Arc::new(Mutex::new((Vec::new(), false))), Arc::new(Mutex::new(None)));
        let mut st = State { conn: conn.clone(), qh: qh.clone(), surface: sid, pointer: None, keyboard: None, input_serial: input_serial.clone(),
            clip: clip.clone(), selection: selection.clone(), offers: HashMap::new(), current: None, pos: (0.0, 0.0),
            serial: serial.clone(), data: data.clone(), msgs: msgs.clone(), wake };
        // seat capabilities arrive now: our own wl_pointer, to learn the serial of button presses
        queue.roundtrip(&mut st).ok()?;
        std::thread::spawn(move || { while queue.blocking_dispatch(&mut st).is_ok() {} });
        Some(Handle { conn, qh, manager, device, surface, serial, input_serial, data, clip, selection, msgs })
    }

    /// Drag `paths` out of the window. Call while the left button is held. False if not possible.
    pub fn start_drag(&self, paths: Vec<PathBuf>) -> bool {
        let serial = self.serial.load(Ordering::SeqCst);
        if serial == 0 || paths.is_empty() { return false; }
        *self.data.lock().unwrap() = paths;
        let src = self.manager.create_data_source(&self.qh, Src::Drag);
        for m in OFFER { src.offer(m.to_string()); }
        if src.version() >= 3 { src.set_actions(DndAction::Copy | DndAction::Move); }
        if debug() { eprintln!("wldnd: start_drag serial={serial}"); }
        self.device.start_drag(Some(&src), &self.surface, None, serial);
        let _ = self.conn.flush();
        true
    }

    /// Put files on the clipboard (with the cut markers of GNOME and KDE). Needs a recent key or click.
    pub fn set_clipboard(&self, paths: Vec<PathBuf>, cut: bool) -> bool {
        let serial = self.input_serial.load(Ordering::SeqCst);
        if debug() { eprintln!("wldnd: set_clipboard {paths:?} cut={cut} serial={serial}"); }
        if serial == 0 { return false; }
        *self.clip.lock().unwrap() = (paths, cut);
        let src = self.manager.create_data_source(&self.qh, Src::Clip);
        for m in OFFER { src.offer(m.to_string()); }
        self.device.set_selection(Some(&src), serial);
        self.conn.flush().is_ok()
    }

    fn receive(&self, offer: &WlDataOffer, mime: &str) -> Option<Vec<u8>> {
        let (mut rd, wr) = std::io::pipe().ok()?;
        offer.receive(mime.into(), std::os::fd::AsFd::as_fd(&wr));
        drop(wr);
        self.conn.flush().ok()?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let mut b = Vec::new(); let _ = rd.read_to_end(&mut b); let _ = tx.send(b); });
        rx.recv_timeout(std::time::Duration::from_secs(2)).ok()
    }

    /// Files on the clipboard and whether they were cut. None: no file list there (or unknown).
    pub fn clipboard(&self) -> Option<(Vec<PathBuf>, bool)> {
        let sel = self.selection.lock().unwrap().clone();
        if debug() { eprintln!("wldnd: clipboard offer {:?}", sel.as_ref().map(|s| &s.1)); }
        let (offer, mimes) = sel?;
        let mime = [URI, crate::fileclip::GNOME].into_iter().find(|m| mimes.iter().any(|x| x == m))?;
        let files = parse_uri_list(&String::from_utf8_lossy(&self.receive(&offer, mime)?));
        if files.is_empty() { return None; }
        let cut = crate::fileclip::is_cut(&mimes, |m| self.receive(&offer, m));
        Some((files, cut))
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
        {
            if c.contains(wl_seat::Capability::Pointer) && st.pointer.is_none() { st.pointer = Some(seat.get_pointer(qh, ())); }
            if c.contains(wl_seat::Capability::Keyboard) && st.keyboard.is_none() { st.keyboard = Some(seat.get_keyboard(qh, ())); }
        }
    }
}
impl Dispatch<WlPointer, ()> for State {
    fn event(st: &mut Self, _: &WlPointer, ev: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } = ev {
            st.serial.store(serial, Ordering::SeqCst); st.input_serial.store(serial, Ordering::SeqCst);
        }
    }
}
impl Dispatch<WlKeyboard, ()> for State {
    fn event(st: &mut Self, _: &WlKeyboard, ev: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            wl_keyboard::Event::Key { serial, .. } | wl_keyboard::Event::Enter { serial, .. } => st.input_serial.store(serial, Ordering::SeqCst),
            _ => {}
        }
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
            wl_data_device::Event::Selection { id } => {
                let new = id.map(|o| { let m = st.offers.remove(&o.id()).unwrap_or_default(); (o, m) });
                if let Some((old, _)) = std::mem::replace(&mut *st.selection.lock().unwrap(), new) { old.destroy(); }
            }
            _ => {}
        }
    }
    event_created_child!(State, WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ())]);
}
impl Dispatch<WlDataSource, Src> for State {
    fn event(st: &mut Self, src: &WlDataSource, ev: wl_data_source::Event, kind: &Src, _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            wl_data_source::Event::Send { mime_type, fd } => {
                let (paths, cut) = if *kind == Src::Drag { (st.data.lock().unwrap().clone(), false) } else { st.clip.lock().unwrap().clone() };
                let bytes = payload(&mime_type, &paths, cut).unwrap_or_default();
                std::thread::spawn(move || { let mut f = std::fs::File::from(fd); let _ = f.write_all(&bytes); });
            }
            wl_data_source::Event::Cancelled if *kind == Src::Clip => src.destroy(), // another program took over the clipboard
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => { if debug() { eprintln!("wldnd: drag ended"); } src.destroy(); st.send(Msg::DragEnded); }
            _ => {}
        }
        let _ = &st.qh;
    }
}

