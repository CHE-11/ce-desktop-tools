//! The MegaClip keyboard hook and its watchdog.
//!
//! Windows silently removes a low-level hook whose callback runs too long, so the
//! callback here only updates key state and posts a message to the worker. A hidden
//! window on the same thread checks every two seconds that input Windows received
//! also reached the hook, and installs a fresh hook if it did not. It also starts over
//! after the session unlocks or the machine wakes, when key releases may have been lost.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HHOOK,
    KBDLLHOOKSTRUCT, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, RegisterClassW, SetTimer,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_POWERBROADCAST, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_POPUP, WTS_SESSION_UNLOCK,
};
use windows_sys::w;

use super::input;
use super::keys::{self, Decision, Keys};

const WATCHDOG_TIMER: usize = 1;
const WATCHDOG_MS: u32 = 2000;
/// Input this much newer than the last event the hook saw means the hook may be gone.
const MISSED_INPUT_MS: i32 = 1000;

/// Modifiers the user is physically holding, as the hook saw them.
static PHYSICAL: AtomicU8 = AtomicU8::new(0);
/// Alt or Win keys MegaClip released while the user still holds them.
static LEFT_UP: AtomicU8 = AtomicU8::new(0);
/// Event time of the last key the hook saw.
static LAST_SEEN: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static KEYS: RefCell<Keys> = const { RefCell::new(Keys::new()) };
    static HOOK: Cell<HHOOK> = const { Cell::new(std::ptr::null_mut()) };
    static INSTALLED_AT: Cell<u32> = const { Cell::new(0) };
}

const MODIFIER_KEYS: [(u8, i32); 8] = [
    (keys::LSHIFT, 0xA0),
    (keys::RSHIFT, 0xA1),
    (keys::LCTRL, 0xA2),
    (keys::RCTRL, 0xA3),
    (keys::LALT, 0xA4),
    (keys::RALT, 0xA5),
    (keys::LWIN, 0x5B),
    (keys::RWIN, 0x5C),
];

pub fn physical_mods() -> u8 {
    PHYSICAL.load(Ordering::Acquire)
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub fn note_left_up(bits: u8) {
    if bits != 0 {
        LEFT_UP.fetch_or(bits, Ordering::AcqRel);
    }
}

pub fn spawn() {
    let _ = std::thread::Builder::new()
        .name("megaclip-hook".into())
        .spawn(run);
}

fn run() {
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("CeDesktopToolsMegaClipHook");
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        RegisterClassW(&window_class);
        // A hidden top-level window, because message-only windows do not get power broadcasts.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("MegaClip hook"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        install();
        if !hwnd.is_null() {
            WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
            SetTimer(hwnd, WATCHDOG_TIMER, WATCHDOG_MS, None);
        } else {
            eprintln!("ce-desktop-tools MegaClip could not start its hook watchdog");
        }
        let mut message: MSG = std::mem::zeroed();
        loop {
            let status = GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
            if status == 0 || status == -1 {
                break;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let hook = HOOK.replace(std::ptr::null_mut());
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        ACTIVE.store(false, Ordering::Release);
    }
}

/// Installs a new hook before removing the old one, so no key slips through between them.
fn install() {
    unsafe {
        let fresh = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(key_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        let now = GetTickCount();
        INSTALLED_AT.set(now);
        if fresh.is_null() {
            if HOOK.get().is_null() {
                ACTIVE.store(false, Ordering::Release);
                eprintln!("ce-desktop-tools MegaClip could not install its keyboard hook");
            }
            return;
        }
        let old = HOOK.replace(fresh);
        if !old.is_null() {
            UnhookWindowsHookEx(old);
        }
        LAST_SEEN.store(now, Ordering::Release);
        ACTIVE.store(true, Ordering::Release);
    }
}

fn logical_mods() -> u8 {
    let mut down = 0;
    for (bit, vk) in MODIFIER_KEYS {
        if unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0 {
            down |= bit;
        }
    }
    down
}

fn start_over() {
    LEFT_UP.store(0, Ordering::Release);
    let down = logical_mods();
    KEYS.with(|keys| {
        if let Ok(mut keys) = keys.try_borrow_mut() {
            keys.reset(down);
            PHYSICAL.store(keys.mods(), Ordering::Release);
        }
    });
}

fn watchdog() {
    if HOOK.get().is_null() {
        install();
        return;
    }
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return;
    }
    let seen = LAST_SEEN.load(Ordering::Acquire);
    let missed = info.dwTime.wrapping_sub(seen) as i32 > MISSED_INPUT_MS;
    let since_install = unsafe { GetTickCount() }.wrapping_sub(INSTALLED_AT.get());
    if missed && since_install >= WATCHDOG_MS {
        install();
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER if wparam == WATCHDOG_TIMER => {
            watchdog();
            0
        }
        WM_WTSSESSION_CHANGE => {
            if wparam as u32 == WTS_SESSION_UNLOCK {
                install();
                start_over();
            }
            0
        }
        WM_POWERBROADCAST => {
            let event = wparam as u32;
            if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
                install();
                start_over();
            }
            1
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || lparam == 0 {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
    LAST_SEEN.store(info.time, Ordering::Release);
    let message = wparam as u32;
    let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    let up = message == WM_KEYUP || message == WM_SYSKEYUP;
    if info.dwExtraInfo == input::MARK || !(down || up) {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let vk = info.vkCode as u16;
    let bit = keys::modifier_bit(vk);
    if up && bit != 0 {
        LEFT_UP.fetch_and(!bit, Ordering::AcqRel);
    }
    let enabled = super::enabled() && super::worker::ready();
    let decision = KEYS.with(|keys| {
        let Ok(mut keys) = keys.try_borrow_mut() else {
            return Decision::Pass;
        };
        if down && enabled && Keys::is_chord_key(vk) {
            keys.heal(logical_mods() | LEFT_UP.load(Ordering::Acquire));
        }
        let decision = keys.on_key(vk, down, info.time, enabled);
        PHYSICAL.store(keys.mods(), Ordering::Release);
        decision
    });
    match decision {
        Decision::Pass => unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) },
        Decision::Swallow => 1,
        Decision::Fire(action) => {
            super::worker::post(action);
            1
        }
    }
}
