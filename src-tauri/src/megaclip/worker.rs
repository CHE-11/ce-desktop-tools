//! The MegaClip worker thread. The hook posts each chord here, so a slow clipboard
//! never holds up the keyboard.
//!
//! A paste puts the snippet on the clipboard, sends Ctrl+V, and puts the previous
//! clipboard back after the restore delay without blocking. One backup is kept across
//! rapid pastes. If another app copied something while a restore was waiting, that
//! newer content becomes the backup instead.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};

use tauri::Manager;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_POSTMESSAGE,
    QS_SENDMESSAGE, RegisterClassW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetTimer,
    TranslateMessage, WM_APP, WM_CLIPBOARDUPDATE, WM_TIMER, WNDCLASSW,
};
use windows_sys::w;

use super::clip::{self, Snapshot};
use super::input;
use super::keys::{Action, VK_C, VK_CAPITAL, VK_V};

const MSG_ACTION: u32 = WM_APP + 41;
const MSG_FINISH: u32 = WM_APP + 42;
const RESTORE_TIMER: usize = 1;
const TIP_TIMER: usize = 2;
const COPY_WAIT: Duration = Duration::from_millis(1000);
const WAIT_SLICE_MS: u32 = 15;
const RESTORE_SILENCE_MS: u64 = 300;
const WRITE_SILENCE_MS: u64 = 120;

static WINDOW: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

#[derive(Default)]
struct Restore {
    pending: bool,
    temp_sequence: u32,
    saved: Option<Snapshot>,
}

thread_local! {
    static RESTORE: RefCell<Restore> = RefCell::new(Restore::default());
}

pub fn ready() -> bool {
    !WINDOW.load(Ordering::Acquire).is_null()
}

pub fn post(action: Action) -> bool {
    let hwnd = WINDOW.load(Ordering::Acquire);
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, MSG_ACTION, action as usize, 0) } != 0
}

/// Puts back the clipboard a paste borrowed, and waits until that is done.
pub fn finish_restore_now() {
    let hwnd = WINDOW.load(Ordering::Acquire);
    if hwnd.is_null() {
        return;
    }
    let mut result = 0usize;
    unsafe {
        SendMessageTimeoutW(hwnd, MSG_FINISH, 0, 0, SMTO_ABORTIFHUNG, 2000, &mut result);
    }
}

pub fn spawn() {
    let _ = std::thread::Builder::new()
        .name("megaclip-worker".into())
        .spawn(run);
}

fn run() {
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("CeDesktopToolsMegaClipWorker");
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        RegisterClassW(&window_class);
        let hwnd = CreateWindowExW(
            0,
            class,
            w!("MegaClip"),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            eprintln!("ce-desktop-tools MegaClip could not start its worker");
            return;
        }
        AddClipboardFormatListener(hwnd);
        WINDOW.store(hwnd, Ordering::Release);
        let mut message: MSG = std::mem::zeroed();
        loop {
            let status = GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
            if status == 0 || status == -1 {
                break;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        WINDOW.store(std::ptr::null_mut(), Ordering::Release);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        MSG_ACTION => {
            if let Some(action) = Action::from_code(wparam) {
                run_action(hwnd, action);
            }
            0
        }
        MSG_FINISH => {
            finish_restore(hwnd);
            1
        }
        WM_TIMER => {
            match wparam {
                RESTORE_TIMER => finish_restore(hwnd),
                TIP_TIMER => {
                    unsafe {
                        KillTimer(hwnd, TIP_TIMER);
                    }
                    super::tip::hide();
                }
                _ => {}
            }
            0
        }
        WM_CLIPBOARDUPDATE => 0,
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn run_action(hwnd: HWND, action: Action) {
    match action {
        Action::CopyAppend => copy_append(hwnd),
        Action::PasteNext => paste_next(hwnd),
        Action::Advance => {
            input::mask_if_needed();
            match super::with_ring(|ring| ring.advance()) {
                Some((index, count, text)) => tip(
                    hwnd,
                    &format!("Selected {} / {count}\n{}", index + 1, preview(&text, 65)),
                ),
                None => tip(hwnd, "No snippets stored"),
            }
            super::changed();
        }
        Action::Clear => {
            super::with_ring(|ring| ring.clear());
            tip(hwnd, "Snippets cleared");
            super::changed();
        }
        Action::TapCaps => input::tap(VK_CAPITAL),
    }
}

fn copy_append(hwnd: HWND) {
    finish_restore(hwnd);
    let Some(previous) = clip::snapshot(hwnd) else {
        tip(hwnd, "The clipboard is busy");
        return;
    };
    clip::empty(hwnd);
    let before = clip::sequence();
    input::send_ctrl(VK_C);
    match wait_for_text(hwnd, before).and_then(|text| super::settings().prepare_clip(text)) {
        Some(text) => {
            let count = super::with_ring(|ring| ring.push(text.clone()));
            tip(
                hwnd,
                &format!("Copied: {}\nStored: {count}", preview(&text, 40)),
            );
            super::changed();
        }
        None => {
            silence_history(RESTORE_SILENCE_MS);
            clip::restore(hwnd, &previous);
            tip(hwnd, "No text copied");
        }
    }
}

/// Waits for the app in front to answer Ctrl+C. Wakes on each clipboard update and
/// checks at least every few milliseconds in case an update is missed.
fn wait_for_text(hwnd: HWND, before: u32) -> Option<Vec<u16>> {
    let started = Instant::now();
    loop {
        if clip::sequence() != before && clip::has_text() {
            if let Some(text) = clip::read_text(hwnd) {
                return Some(text);
            }
        }
        let left = COPY_WAIT.saturating_sub(started.elapsed());
        if left.is_zero() {
            return None;
        }
        let slice = (left.as_millis() as u32).clamp(1, WAIT_SLICE_MS);
        unsafe {
            MsgWaitForMultipleObjects(
                0,
                std::ptr::null(),
                0,
                slice,
                QS_POSTMESSAGE | QS_SENDMESSAGE,
            );
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(
                &mut message,
                hwnd,
                WM_CLIPBOARDUPDATE,
                WM_CLIPBOARDUPDATE,
                PM_REMOVE,
            ) != 0
            {}
        }
    }
}

fn paste_next(hwnd: HWND) {
    let Some((index, count, text)) = super::with_ring(|ring| ring.take_next()) else {
        tip(hwnd, "No snippets stored");
        return;
    };
    if paste_plain(hwnd, &text) {
        tip(hwnd, &format!("Pasted snippet {} / {count}", index + 1));
    } else {
        tip(hwnd, "Couldn't use the clipboard");
    }
    super::changed();
}

fn paste_plain(hwnd: HWND, text: &[u16]) -> bool {
    unsafe {
        KillTimer(hwnd, RESTORE_TIMER);
    }
    let Some(mut restore) = take_restore() else {
        return false;
    };
    if !restore.pending || clip::sequence() != restore.temp_sequence {
        restore.saved = clip::snapshot(hwnd);
    }
    suppress_history(text);
    if !clip::write_text(hwnd, text) {
        if let Some(saved) = restore.saved.as_ref() {
            silence_history(RESTORE_SILENCE_MS);
            clip::restore(hwnd, saved);
        }
        return false;
    }
    restore.temp_sequence = clip::sequence();
    restore.pending = restore.saved.is_some();
    input::send_ctrl(VK_V);
    if restore.pending {
        unsafe {
            SetTimer(hwnd, RESTORE_TIMER, super::restore_delay_ms(), None);
        }
    }
    put_back(restore);
    true
}

fn take_restore() -> Option<Restore> {
    RESTORE.with(|slot| {
        slot.try_borrow_mut()
            .ok()
            .map(|mut slot| std::mem::take(&mut *slot))
    })
}

fn put_back(restore: Restore) {
    RESTORE.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            *slot = restore;
        }
    });
}

fn finish_restore(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, RESTORE_TIMER);
    }
    let Some(restore) = take_restore() else {
        return;
    };
    if !restore.pending {
        return;
    }
    if clip::sequence() == restore.temp_sequence {
        if let Some(saved) = restore.saved.as_ref() {
            silence_history(RESTORE_SILENCE_MS);
            clip::restore(hwnd, saved);
        }
    }
}

fn suppress_history(text: &[u16]) {
    let Some(app) = super::app() else {
        return;
    };
    if let Some(history) = app.try_state::<crate::clipboard::Clipboard>() {
        history.suppress_next(String::from_utf16_lossy(trim_null(text)));
        history.silence_for(WRITE_SILENCE_MS);
    }
}

fn silence_history(millis: u64) {
    if let Some(history) =
        super::app().and_then(|app| app.try_state::<crate::clipboard::Clipboard>())
    {
        history.silence_for(millis);
    }
}

fn tip(hwnd: HWND, text: &str) {
    let duration = super::tip_duration_ms();
    if duration == 0 || !super::show_tips() {
        return;
    }
    super::tip::show(text);
    unsafe {
        SetTimer(hwnd, TIP_TIMER, duration, None);
    }
}

fn trim_null(text: &[u16]) -> &[u16] {
    match text.last() {
        Some(0) => &text[..text.len() - 1],
        _ => text,
    }
}

fn preview(text: &[u16], chars: usize) -> String {
    String::from_utf16_lossy(trim_null(text))
        .chars()
        .take(chars)
        .collect()
}
