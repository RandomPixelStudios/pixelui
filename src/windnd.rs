//! Dragging files out of the window on Windows, as Explorer does: the shell builds the data object
//! (CF_HDROP and friends) from the paths, and `SHDoDragDrop` runs the drag with the default drop source.
//! The call is modal: it returns when the files were dropped or the drag was cancelled.
use std::ffi::c_void;
use std::path::PathBuf;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const BHID_DATA_OBJECT: Guid = Guid(0xB8C0BD9F, 0xED24, 0x455C, [0x83, 0xE6, 0xD5, 0x39, 0x0C, 0x4F, 0xE8, 0xC4]);
const IID_IDATA_OBJECT: Guid = Guid(0x0000010E, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

#[link(name = "shell32")]
unsafe extern "system" {
    fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
    fn ILFree(pidl: *mut c_void);
    fn SHCreateShellItemArrayFromIDLists(cidl: u32, rgpidl: *const *const c_void, out: *mut *mut c_void) -> i32;
    fn SHDoDragDrop(hwnd: isize, data: *mut c_void, source: *mut c_void, effects: u32, effect: *mut u32) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" { fn OleInitialize(reserved: *mut c_void) -> i32; }

/// The first entries of every COM interface's vtable, and BindToHandler of IShellItemArray.
#[repr(C)]
struct ShellItemArrayVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    bind_to_handler: unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, *const Guid, *mut *mut c_void) -> i32,
}
#[repr(C)]
struct UnknownVtbl { query_interface: usize, add_ref: usize, release: unsafe extern "system" fn(*mut c_void) -> u32 }

/// Drag `paths` out of window `hwnd` (the left button must be down). Returns false if it could not start.
pub fn drag(hwnd: isize, paths: &[PathBuf]) -> bool {
    unsafe {
        OleInitialize(std::ptr::null_mut()); // already done by winit: then this only adds a reference
        let pidls: Vec<*mut c_void> = paths.iter().map(|p| {
            let w: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
            ILCreateFromPathW(w.as_ptr())
        }).filter(|p| !p.is_null()).collect();
        if pidls.is_empty() { return false; }
        let mut array: *mut c_void = std::ptr::null_mut();
        let hr = SHCreateShellItemArrayFromIDLists(pidls.len() as u32, pidls.as_ptr() as *const *const c_void, &mut array);
        for p in &pidls { ILFree(*p); }
        if hr < 0 || array.is_null() { return false; }
        let vt = &**(array as *mut *const ShellItemArrayVtbl);
        let mut data: *mut c_void = std::ptr::null_mut();
        let hr = (vt.bind_to_handler)(array, std::ptr::null_mut(), &BHID_DATA_OBJECT, &IID_IDATA_OBJECT, &mut data);
        (vt.release)(array);
        if hr < 0 || data.is_null() { return false; }
        let mut effect = 0u32;
        // DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK
        SHDoDragDrop(hwnd, data, std::ptr::null_mut(), 1 | 2 | 4, &mut effect);
        let dvt = &**(data as *mut *const UnknownVtbl);
        (dvt.release)(data);
        true
    }
}
