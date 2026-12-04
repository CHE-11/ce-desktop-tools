//! Windows clipboard access for MegaClip.
//!
//! Every open goes through [`Open`], which also holds the app-wide clipboard gate so
//! another thread of this process cannot close the clipboard while it is being read.

use std::sync::MutexGuard;
use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::w;

pub const CF_UNICODETEXT: u32 = 13;
const MAX_FORMAT_BYTES: usize = 64 * 1024 * 1024;
const MAX_FORMATS: usize = 128;
const OPEN_ATTEMPTS: u32 = 40;

/// Every format of the clipboard as it was, so it can be put back.
#[derive(Default)]
pub struct Snapshot {
    items: Vec<(u32, Vec<u8>)>,
}

/// Formats whose handle is not global memory. Copying them as bytes would read the wrong thing.
pub fn copyable(format: u32) -> bool {
    const CF_BITMAP: u32 = 2;
    const CF_METAFILEPICT: u32 = 3;
    const CF_PALETTE: u32 = 9;
    const CF_ENHMETAFILE: u32 = 14;
    const CF_OWNERDISPLAY: u32 = 0x80;
    const CF_DSPBITMAP: u32 = 0x82;
    const CF_DSPMETAFILEPICT: u32 = 0x83;
    const CF_DSPENHMETAFILE: u32 = 0x8E;
    !matches!(
        format,
        CF_BITMAP
            | CF_METAFILEPICT
            | CF_PALETTE
            | CF_ENHMETAFILE
            | CF_OWNERDISPLAY
            | CF_DSPBITMAP
            | CF_DSPMETAFILEPICT
            | CF_DSPENHMETAFILE
    ) && !(0x0200..=0x03FF).contains(&format)
}

struct Open {
    _gate: MutexGuard<'static, ()>,
}

impl Open {
    fn new(owner: HWND) -> Option<Self> {
        let gate = crate::clipboard::clipboard_gate();
        for attempt in 0..OPEN_ATTEMPTS {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Self { _gate: gate });
            }
            std::thread::sleep(Duration::from_millis(if attempt < 8 { 1 } else { 5 }));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn has_text() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 }
}

pub fn snapshot(owner: HWND) -> Option<Snapshot> {
    let _open = Open::new(owner)?;
    let mut items = Vec::new();
    let mut format = 0u32;
    unsafe {
        while items.len() < MAX_FORMATS {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            if !copyable(format) {
                continue;
            }
            if let Some(bytes) = read_format(format) {
                items.push((format, bytes));
            }
        }
    }
    Some(Snapshot { items })
}

pub fn restore(owner: HWND, snapshot: &Snapshot) -> bool {
    let Some(_open) = Open::new(owner) else {
        return false;
    };
    unsafe {
        if EmptyClipboard() == 0 {
            return false;
        }
        for (format, bytes) in &snapshot.items {
            put(*format, bytes);
        }
    }
    true
}

pub fn empty(owner: HWND) -> bool {
    let Some(_open) = Open::new(owner) else {
        return false;
    };
    unsafe { EmptyClipboard() != 0 }
}

/// `text` is UTF-16 ending in a null. The write is marked so Windows clipboard history
/// and cloud clipboard skip it.
pub fn write_text(owner: HWND, text: &[u16]) -> bool {
    let Some(_open) = Open::new(owner) else {
        return false;
    };
    unsafe {
        if EmptyClipboard() == 0 {
            return false;
        }
        let bytes = std::slice::from_raw_parts(text.as_ptr().cast::<u8>(), text.len() * 2);
        if !put(CF_UNICODETEXT, bytes) {
            return false;
        }
        let zero = 0u32.to_le_bytes();
        for name in [
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            let format = RegisterClipboardFormatW(name);
            if format != 0 {
                put(format, &zero);
            }
        }
    }
    true
}

/// The clipboard text as UTF-16 ending in a null. `None` when there is no text.
pub fn read_text(owner: HWND) -> Option<Vec<u16>> {
    let _open = Open::new(owner)?;
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        if size < 2 || size > MAX_FORMAT_BYTES {
            return None;
        }
        let pointer = GlobalLock(handle).cast::<u16>();
        if pointer.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(pointer, size / 2);
        let end = units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len());
        let mut text = Vec::with_capacity(end + 1);
        text.extend_from_slice(&units[..end]);
        GlobalUnlock(handle);
        if text.is_empty() {
            return None;
        }
        text.push(0);
        Some(text)
    }
}

unsafe fn read_format(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        if size == 0 || size > MAX_FORMAT_BYTES {
            return None;
        }
        let pointer = GlobalLock(handle);
        if pointer.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), size).to_vec();
        GlobalUnlock(handle);
        Some(bytes)
    }
}

unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if global.is_null() {
            return false;
        }
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            GlobalFree(global);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
        GlobalUnlock(global);
        if SetClipboardData(format, global as HANDLE).is_null() {
            GlobalFree(global);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::copyable;

    #[test]
    fn only_global_memory_formats_are_copied() {
        assert!(copyable(13));
        assert!(copyable(1));
        assert!(copyable(8));
        assert!(copyable(0xC0F0));
        assert!(!copyable(2));
        assert!(!copyable(14));
        assert!(!copyable(0x82));
        assert!(!copyable(0x0250));
        assert!(!copyable(0x0300));
    }
}
