//! Synthetic keys for MegaClip. Each chord goes out in one `SendInput` call so the
//! user's own typing cannot land in the middle of it.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput,
};

use super::keys;

/// Marks every key MegaClip sends. The hook lets these through untouched.
pub const MARK: usize = 0xCE70_0E0C;
/// Unassigned virtual key. Tapping it stops a lone Alt from opening a menu bar, or Win from opening Start.
const MASK_KEY: u16 = 0xE8;

const MODIFIERS: [(u8, u16, bool); 8] = [
    (keys::LCTRL, 0xA2, false),
    (keys::RCTRL, 0xA3, true),
    (keys::LALT, 0xA4, false),
    (keys::RALT, 0xA5, true),
    (keys::LSHIFT, 0xA0, false),
    (keys::RSHIFT, 0xA1, true),
    (keys::LWIN, 0x5B, true),
    (keys::RWIN, 0x5C, true),
];

fn key(vk: u16, up: bool, extended: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn logically_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0 }
}

/// Sends Ctrl plus `vk` with no other modifier in effect.
///
/// Any modifier that is down is released first. Ctrl and Shift go back down afterward
/// when the user is still holding them. Alt and Win stay up, because putting them back
/// would let their later release open a menu bar or Start.
pub fn send_ctrl(vk: u16) {
    let mut inputs = Vec::with_capacity(16);
    let mut released = 0u8;
    for (bit, code, _) in MODIFIERS {
        if logically_down(code) {
            released |= bit;
        }
    }
    if released & (keys::ALT | keys::WIN) != 0 {
        inputs.push(key(MASK_KEY, false, false));
        inputs.push(key(MASK_KEY, true, false));
    }
    for (bit, code, extended) in MODIFIERS {
        if released & bit != 0 {
            inputs.push(key(code, true, extended));
        }
    }
    inputs.push(key(0xA2, false, false));
    inputs.push(key(vk, false, false));
    inputs.push(key(vk, true, false));
    inputs.push(key(0xA2, true, false));
    let physical = super::hook::physical_mods();
    let restore = released & physical & (keys::CTRL | keys::SHIFT);
    super::hook::note_left_up(released & physical & (keys::ALT | keys::WIN));
    for (bit, code, extended) in MODIFIERS {
        if restore & bit != 0 {
            inputs.push(key(code, false, extended));
        }
    }
    send(&inputs);
    release_if_let_go(restore);
}

/// The user may let go of a key between the check above and the send. That release came
/// before our press, so the key would stay down. Release it again if so.
fn release_if_let_go(pressed: u8) {
    if pressed == 0 {
        return;
    }
    let gone = pressed & !super::hook::physical_mods();
    let mut inputs = Vec::new();
    for (bit, code, extended) in MODIFIERS {
        if gone & bit != 0 {
            inputs.push(key(code, true, extended));
        }
    }
    send(&inputs);
}

pub fn tap(vk: u16) {
    send(&[key(vk, false, false), key(vk, true, false)]);
}

/// Taps the mask key when Alt or Win is down, so its release does nothing in the app in front.
pub fn mask_if_needed() {
    if super::hook::physical_mods() & (keys::ALT | keys::WIN) != 0 {
        tap(MASK_KEY);
    }
}
