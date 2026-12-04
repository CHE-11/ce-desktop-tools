//! The MegaClip chord rules, kept free of Windows calls so they can be tested.
//!
//! Only the hook thread owns a [`Keys`]. It sees every physical key event, tracks
//! which modifiers are down, and decides whether a key passes, is swallowed, or
//! fires an action.

pub const VK_C: u16 = 0x43;
pub const VK_V: u16 = 0x56;
pub const VK_CAPITAL: u16 = 0x14;

/// A held key repeats well inside this many milliseconds. A longer gap is a fresh press,
/// which also clears a key whose release the hook never saw.
const REPEAT_GAP_MS: u32 = 1100;

pub const LSHIFT: u8 = 1 << 0;
pub const RSHIFT: u8 = 1 << 1;
pub const LCTRL: u8 = 1 << 2;
pub const RCTRL: u8 = 1 << 3;
pub const LALT: u8 = 1 << 4;
pub const RALT: u8 = 1 << 5;
pub const LWIN: u8 = 1 << 6;
pub const RWIN: u8 = 1 << 7;

pub const SHIFT: u8 = LSHIFT | RSHIFT;
pub const CTRL: u8 = LCTRL | RCTRL;
pub const ALT: u8 = LALT | RALT;
pub const WIN: u8 = LWIN | RWIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CopyAppend = 1,
    PasteNext = 2,
    Advance = 3,
    Clear = 4,
    /// CapsLock was pressed and released alone. Its toggle was held back, so send it now.
    TapCaps = 5,
}

impl Action {
    pub fn from_code(code: usize) -> Option<Self> {
        match code {
            1 => Some(Self::CopyAppend),
            2 => Some(Self::PasteNext),
            3 => Some(Self::Advance),
            4 => Some(Self::Clear),
            5 => Some(Self::TapCaps),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Pass,
    Swallow,
    /// Swallow the key and run the action.
    Fire(Action),
}

/// The bit for a modifier key, or 0 for any other key.
pub fn modifier_bit(vk: u16) -> u8 {
    match vk {
        0xA0 | 0x10 => LSHIFT,
        0xA1 => RSHIFT,
        0xA2 | 0x11 => LCTRL,
        0xA3 => RCTRL,
        0xA4 | 0x12 => LALT,
        0xA5 => RALT,
        0x5B => LWIN,
        0x5C => RWIN,
        _ => 0,
    }
}

pub struct Keys {
    mods: u8,
    caps_held: bool,
    /// A key was pressed while CapsLock was held, so releasing CapsLock does not toggle it.
    caps_used: bool,
    caps_time: u32,
    /// Event time of each swallowed key that is still down. 0 means not held.
    held: [u32; 256],
}

impl Default for Keys {
    fn default() -> Self {
        Self::new()
    }
}

impl Keys {
    pub const fn new() -> Self {
        Self {
            mods: 0,
            caps_held: false,
            caps_used: false,
            caps_time: 0,
            held: [0; 256],
        }
    }

    pub fn mods(&self) -> u8 {
        self.mods
    }

    /// Drops modifiers the hook saw go down but Windows no longer has down. A release the
    /// hook missed would otherwise make a plain C or V fire a chord.
    pub fn heal(&mut self, still_down: u8) {
        self.mods &= still_down;
    }

    /// Forgets every held key, after a lock or sleep when releases may have been missed.
    pub fn reset(&mut self, still_down: u8) {
        self.heal(still_down);
        self.caps_held = false;
        self.caps_used = false;
        self.held = [0; 256];
    }

    /// True for the keys whose decision depends on the modifiers.
    pub fn is_chord_key(vk: u16) -> bool {
        matches!(vk, VK_C | VK_V | VK_CAPITAL)
    }

    /// `time` is the event time in milliseconds. `enabled` false lets every key through
    /// while the modifier state keeps up to date.
    pub fn on_key(&mut self, vk: u16, down: bool, time: u32, enabled: bool) -> Decision {
        let bit = modifier_bit(vk);
        if bit != 0 {
            if down {
                self.mods |= bit;
            } else {
                self.mods &= !bit;
            }
            if down && self.caps_held {
                self.caps_used = true;
            }
            return Decision::Pass;
        }
        let index = usize::from(vk & 0xFF);
        if !down {
            if vk == VK_CAPITAL && self.caps_held {
                self.caps_held = false;
                self.held[index] = 0;
                return if self.caps_used || !enabled {
                    Decision::Swallow
                } else {
                    Decision::Fire(Action::TapCaps)
                };
            }
            if self.held[index] != 0 {
                self.held[index] = 0;
                return Decision::Swallow;
            }
            return Decision::Pass;
        }
        if !enabled {
            return Decision::Pass;
        }
        let repeat = self.is_repeat(index, time);
        let mods = self.mods;
        let exact = |wanted: u8| {
            let has = |group: u8| mods & group != 0;
            has(CTRL) == (wanted & CTRL != 0)
                && has(ALT) == (wanted & ALT != 0)
                && has(SHIFT) == (wanted & SHIFT != 0)
                && has(WIN) == (wanted & WIN != 0)
        };
        if vk == VK_CAPITAL {
            if exact(ALT) {
                return self.fire(index, time, repeat, Action::Advance);
            }
            if mods == 0 {
                if self.caps_held && time.wrapping_sub(self.caps_time) < REPEAT_GAP_MS {
                    self.caps_time = time;
                    return Decision::Swallow;
                }
                self.caps_held = true;
                self.caps_used = false;
                self.caps_time = time;
                self.held[index] = 0;
                return Decision::Swallow;
            }
            return Decision::Pass;
        }
        if self.caps_held {
            self.caps_used = true;
            if vk == VK_C {
                return self.fire(index, time, repeat, Action::Clear);
            }
            return Decision::Pass;
        }
        if exact(CTRL | ALT) {
            if vk == VK_C {
                return self.fire(index, time, repeat, Action::CopyAppend);
            }
            if vk == VK_V {
                return self.fire(index, time, repeat, Action::PasteNext);
            }
        }
        Decision::Pass
    }

    fn is_repeat(&self, index: usize, time: u32) -> bool {
        let last = self.held[index];
        last != 0 && time.wrapping_sub(last) < REPEAT_GAP_MS
    }

    fn fire(&mut self, index: usize, time: u32, repeat: bool, action: Action) -> Decision {
        self.held[index] = time | 1;
        if repeat {
            Decision::Swallow
        } else {
            Decision::Fire(action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LCTRL_VK: u16 = 0xA2;
    const LALT_VK: u16 = 0xA4;
    const LSHIFT_VK: u16 = 0xA0;

    fn press(keys: &mut Keys, vk: u16, time: u32) -> Decision {
        keys.on_key(vk, true, time, true)
    }

    fn release(keys: &mut Keys, vk: u16, time: u32) -> Decision {
        keys.on_key(vk, false, time, true)
    }

    #[test]
    fn ctrl_alt_c_and_v_fire_and_swallow_their_release() {
        let mut keys = Keys::new();
        assert_eq!(press(&mut keys, LCTRL_VK, 10), Decision::Pass);
        assert_eq!(press(&mut keys, LALT_VK, 20), Decision::Pass);
        assert_eq!(
            press(&mut keys, VK_C, 30),
            Decision::Fire(Action::CopyAppend)
        );
        assert_eq!(release(&mut keys, VK_C, 40), Decision::Swallow);
        assert_eq!(
            press(&mut keys, VK_V, 50),
            Decision::Fire(Action::PasteNext)
        );
        assert_eq!(release(&mut keys, VK_V, 60), Decision::Swallow);
        assert_eq!(release(&mut keys, LALT_VK, 70), Decision::Pass);
        assert_eq!(press(&mut keys, VK_V, 80), Decision::Pass);
    }

    #[test]
    fn auto_repeat_fires_once() {
        let mut keys = Keys::new();
        press(&mut keys, LCTRL_VK, 0);
        press(&mut keys, LALT_VK, 0);
        assert_eq!(
            press(&mut keys, VK_V, 100),
            Decision::Fire(Action::PasteNext)
        );
        assert_eq!(press(&mut keys, VK_V, 600), Decision::Swallow);
        assert_eq!(press(&mut keys, VK_V, 633), Decision::Swallow);
        assert_eq!(release(&mut keys, VK_V, 650), Decision::Swallow);
        assert_eq!(
            press(&mut keys, VK_V, 700),
            Decision::Fire(Action::PasteNext)
        );
    }

    #[test]
    fn a_missed_release_does_not_block_the_next_press() {
        let mut keys = Keys::new();
        press(&mut keys, LCTRL_VK, 0);
        press(&mut keys, LALT_VK, 0);
        assert_eq!(
            press(&mut keys, VK_V, 100),
            Decision::Fire(Action::PasteNext)
        );
        assert_eq!(
            press(&mut keys, VK_V, 5_000),
            Decision::Fire(Action::PasteNext)
        );
    }

    #[test]
    fn extra_modifiers_do_not_match() {
        let mut keys = Keys::new();
        press(&mut keys, LCTRL_VK, 0);
        press(&mut keys, LALT_VK, 0);
        press(&mut keys, LSHIFT_VK, 0);
        assert_eq!(press(&mut keys, VK_V, 10), Decision::Pass);
        assert_eq!(release(&mut keys, VK_V, 20), Decision::Pass);
    }

    #[test]
    fn capslock_alone_still_toggles() {
        let mut keys = Keys::new();
        assert_eq!(press(&mut keys, VK_CAPITAL, 0), Decision::Swallow);
        assert_eq!(press(&mut keys, VK_CAPITAL, 500), Decision::Swallow);
        assert_eq!(
            release(&mut keys, VK_CAPITAL, 600),
            Decision::Fire(Action::TapCaps)
        );
    }

    #[test]
    fn capslock_c_clears_without_toggling() {
        let mut keys = Keys::new();
        press(&mut keys, VK_CAPITAL, 0);
        assert_eq!(press(&mut keys, VK_C, 10), Decision::Fire(Action::Clear));
        assert_eq!(release(&mut keys, VK_C, 20), Decision::Swallow);
        assert_eq!(release(&mut keys, VK_CAPITAL, 30), Decision::Swallow);
    }

    #[test]
    fn another_key_under_capslock_passes_and_cancels_the_toggle() {
        let mut keys = Keys::new();
        press(&mut keys, VK_CAPITAL, 0);
        assert_eq!(press(&mut keys, 0x41, 10), Decision::Pass);
        assert_eq!(release(&mut keys, 0x41, 20), Decision::Pass);
        assert_eq!(release(&mut keys, VK_CAPITAL, 30), Decision::Swallow);
    }

    #[test]
    fn alt_capslock_advances_and_never_toggles() {
        let mut keys = Keys::new();
        press(&mut keys, LALT_VK, 0);
        assert_eq!(
            press(&mut keys, VK_CAPITAL, 10),
            Decision::Fire(Action::Advance)
        );
        assert_eq!(release(&mut keys, VK_CAPITAL, 20), Decision::Swallow);
        assert_eq!(release(&mut keys, LALT_VK, 30), Decision::Pass);
    }

    #[test]
    fn ctrl_capslock_is_left_alone() {
        let mut keys = Keys::new();
        press(&mut keys, LCTRL_VK, 0);
        assert_eq!(press(&mut keys, VK_CAPITAL, 10), Decision::Pass);
        assert_eq!(release(&mut keys, VK_CAPITAL, 20), Decision::Pass);
    }

    #[test]
    fn disabled_passes_everything_but_tracks_modifiers() {
        let mut keys = Keys::new();
        keys.on_key(LCTRL_VK, true, 0, false);
        keys.on_key(LALT_VK, true, 0, false);
        assert_eq!(keys.on_key(VK_V, true, 10, false), Decision::Pass);
        assert_eq!(keys.mods(), LCTRL | LALT);
        assert_eq!(
            keys.on_key(VK_V, true, 2_000, true),
            Decision::Fire(Action::PasteNext)
        );
    }

    #[test]
    fn heal_drops_modifiers_that_are_no_longer_down() {
        let mut keys = Keys::new();
        press(&mut keys, LCTRL_VK, 0);
        press(&mut keys, LALT_VK, 0);
        keys.heal(LCTRL);
        assert_eq!(keys.mods(), LCTRL);
        assert_eq!(press(&mut keys, VK_V, 10), Decision::Pass);
    }

    #[test]
    fn reset_forgets_a_held_capslock() {
        let mut keys = Keys::new();
        press(&mut keys, VK_CAPITAL, 0);
        keys.reset(0);
        assert_eq!(press(&mut keys, VK_C, 10), Decision::Pass);
    }
}
