//! MegaClip: a ring of text snippets driven by global shortcuts.
//!
//! - Ctrl+Alt+C copies the selection and adds it to the ring.
//! - Ctrl+Alt+V pastes the next snippet as plain text, then moves to the one after.
//! - Alt+CapsLock moves to the next snippet without pasting.
//! - CapsLock+C clears the ring. CapsLock pressed alone still toggles Caps Lock.
//!
//! The ring lives only in memory. The hook thread decides each key and the worker
//! thread does the clipboard and typing, so neither can stall the other.

mod keys;

#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod tip;
#[cfg(windows)]
mod worker;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

const DEFAULT_RESTORE_DELAY_MS: u32 = 150;
const DEFAULT_TIP_DURATION_MS: u32 = 700;
const MAX_SNIPPETS: usize = 1000;

static ENABLED: AtomicBool = AtomicBool::new(false);
static RESTORE_DELAY_MS: AtomicU32 = AtomicU32::new(DEFAULT_RESTORE_DELAY_MS);
static TIP_DURATION_MS: AtomicU32 = AtomicU32::new(DEFAULT_TIP_DURATION_MS);
static SHOW_TIPS: AtomicBool = AtomicBool::new(true);
static SETTINGS: Mutex<Option<MegaClipFile>> = Mutex::new(None);
static RING: Mutex<Ring> = Mutex::new(Ring::new());
static APP: OnceLock<AppHandle> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MegaClipFile {
    pub enabled: bool,
    /// How long a paste borrows the clipboard before the previous contents return.
    pub restore_delay_ms: u32,
    pub trim_trailing_whitespace: bool,
    pub show_tips: bool,
    pub tip_duration_ms: u32,
}

impl Default for MegaClipFile {
    fn default() -> Self {
        Self {
            enabled: true,
            restore_delay_ms: DEFAULT_RESTORE_DELAY_MS,
            trim_trailing_whitespace: true,
            show_tips: true,
            tip_duration_ms: DEFAULT_TIP_DURATION_MS,
        }
    }
}

impl MegaClipFile {
    /// Clipboard text ends in a UTF-16 NUL. Keep it intact and skip empty clips.
    fn prepare_clip(&self, mut text: Vec<u16>) -> Option<Vec<u16>> {
        if self.trim_trailing_whitespace {
            text.pop();
            while text.last().is_some_and(|&unit| {
                char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace)
            }) {
                text.pop();
            }
            text.push(0);
        }
        (text.len() > 1).then_some(text)
    }

    pub fn normalize(&mut self) {
        self.restore_delay_ms = self.restore_delay_ms.clamp(50, 2000);
        self.tip_duration_ms = self.tip_duration_ms.min(5000);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MegaClipState {
    pub settings: MegaClipFile,
    pub snippets: Vec<String>,
    /// Index of the snippet Ctrl+Alt+V pastes next.
    pub next: usize,
    pub hook_active: bool,
}

/// Snippets as UTF-16 that already end in a null, so a paste copies them straight in.
pub(crate) struct Ring {
    items: Vec<Vec<u16>>,
    next: usize,
}

impl Ring {
    const fn new() -> Self {
        Self {
            items: Vec::new(),
            next: 0,
        }
    }

    /// Adds a snippet and returns how many are stored.
    pub(crate) fn push(&mut self, text: Vec<u16>) -> usize {
        self.items.push(text);
        if self.items.len() > MAX_SNIPPETS {
            self.items.remove(0);
            self.next = self.next.saturating_sub(1);
        }
        self.items.len()
    }

    /// The snippet to paste, its index, and the count. Moves on to the next one, wrapping at the end.
    pub(crate) fn take_next(&mut self) -> Option<(usize, usize, Vec<u16>)> {
        let count = self.items.len();
        if count == 0 {
            return None;
        }
        let index = self.next.min(count - 1);
        self.next = if index + 1 >= count { 0 } else { index + 1 };
        Some((index, count, self.items[index].clone()))
    }

    /// Moves to the next snippet and returns it with its index and the count.
    pub(crate) fn advance(&mut self) -> Option<(usize, usize, Vec<u16>)> {
        let count = self.items.len();
        if count == 0 {
            return None;
        }
        self.next = if self.next + 1 >= count {
            0
        } else {
            self.next + 1
        };
        Some((self.next, count, self.items[self.next].clone()))
    }

    pub(crate) fn clear(&mut self) {
        self.items.clear();
        self.next = 0;
    }

    fn select(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.next = index;
        true
    }

    fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        if index < self.next {
            self.next -= 1;
        }
        if self.next >= self.items.len() {
            self.next = 0;
        }
        true
    }

    fn texts(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|item| {
                let end = item
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(item.len());
                String::from_utf16_lossy(&item[..end])
            })
            .collect()
    }
}

pub(crate) fn with_ring<T>(body: impl FnOnce(&mut Ring) -> T) -> T {
    let mut ring = RING.lock().unwrap_or_else(|error| error.into_inner());
    body(&mut ring)
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn restore_delay_ms() -> u32 {
    RESTORE_DELAY_MS.load(Ordering::Relaxed)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn tip_duration_ms() -> u32 {
    TIP_DURATION_MS.load(Ordering::Relaxed)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn show_tips() -> bool {
    SHOW_TIPS.load(Ordering::Relaxed)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn app() -> Option<&'static AppHandle> {
    APP.get()
}

fn hook_active() -> bool {
    #[cfg(windows)]
    {
        hook::active()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn settings() -> MegaClipFile {
    SETTINGS
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default()
}

fn current_state() -> MegaClipState {
    let (snippets, next) = with_ring(|ring| (ring.texts(), ring.next));
    MegaClipState {
        settings: settings(),
        snippets,
        next,
        hook_active: hook_active(),
    }
}

/// Tells the page the ring changed.
fn changed() {
    if let Some(app) = APP.get() {
        let _ = app.emit("megaclip-changed", current_state());
    }
}

fn finish_restore() {
    #[cfg(windows)]
    worker::finish_restore_now();
}

fn apply(file: MegaClipFile) {
    let was_on = ENABLED.swap(file.enabled, Ordering::AcqRel);
    RESTORE_DELAY_MS.store(file.restore_delay_ms, Ordering::Relaxed);
    TIP_DURATION_MS.store(file.tip_duration_ms, Ordering::Relaxed);
    SHOW_TIPS.store(file.show_tips, Ordering::Relaxed);
    if let Ok(mut slot) = SETTINGS.lock() {
        *slot = Some(file);
    }
    if was_on && !enabled() {
        finish_restore();
    }
}

pub struct MegaClip {
    app: AppHandle,
}

impl MegaClip {
    pub fn start(app: AppHandle) -> Self {
        let _ = APP.set(app.clone());
        let this = Self { app };
        this.reload();
        #[cfg(windows)]
        {
            worker::spawn();
            hook::spawn();
        }
        this
    }

    pub fn state(&self) -> MegaClipState {
        current_state()
    }

    pub fn save(&self, next: MegaClipFile) -> Result<MegaClipState, String> {
        let saved = crate::app_settings::save_mega_clip(&self.app, next)?;
        apply(saved);
        changed();
        Ok(current_state())
    }

    pub fn reload(&self) {
        let mut file = crate::app_settings::load_mega_clip(&self.app).unwrap_or_default();
        file.normalize();
        apply(file);
    }

    pub fn clear(&self) -> MegaClipState {
        with_ring(|ring| ring.clear());
        changed();
        current_state()
    }

    pub fn select(&self, index: usize) -> Result<MegaClipState, String> {
        if !with_ring(|ring| ring.select(index)) {
            return Err("That snippet is no longer stored.".into());
        }
        changed();
        Ok(current_state())
    }

    pub fn remove(&self, index: usize) -> Result<MegaClipState, String> {
        if !with_ring(|ring| ring.remove(index)) {
            return Err("That snippet is no longer stored.".into());
        }
        changed();
        Ok(current_state())
    }

    /// Turns MegaClip on or off and returns the new setting.
    pub fn toggle(&self) -> Result<bool, String> {
        let mut next = settings();
        next.enabled = !next.enabled;
        Ok(self.save(next)?.settings.enabled)
    }

    /// Puts back any clipboard a paste is still borrowing.
    pub fn shutdown(&self) {
        finish_restore();
    }
}

#[cfg(test)]
mod tests {
    use super::{MegaClipFile, Ring};

    fn snippet(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn ring(items: &[&str]) -> Ring {
        let mut ring = Ring::new();
        for item in items {
            ring.push(snippet(item));
        }
        ring
    }

    #[test]
    fn paste_walks_the_ring_and_wraps() {
        let mut ring = ring(&["a", "b"]);
        assert_eq!(ring.take_next().map(|(i, n, _)| (i, n)), Some((0, 2)));
        assert_eq!(ring.take_next().map(|(i, n, _)| (i, n)), Some((1, 2)));
        assert_eq!(
            ring.take_next().map(|(i, n, t)| (i, n, t)),
            Some((0, 2, snippet("a")))
        );
    }

    #[test]
    fn advance_moves_next_and_wraps() {
        let mut ring = ring(&["a", "b", "c"]);
        assert_eq!(ring.advance().map(|(i, _, _)| i), Some(1));
        assert_eq!(ring.advance().map(|(i, _, _)| i), Some(2));
        assert_eq!(ring.advance().map(|(i, _, _)| i), Some(0));
    }

    #[test]
    fn an_empty_ring_has_nothing_to_paste() {
        let mut ring = Ring::new();
        assert!(ring.take_next().is_none());
        assert!(ring.advance().is_none());
    }

    #[test]
    fn removing_keeps_next_on_the_same_snippet() {
        let mut ring = ring(&["a", "b", "c"]);
        ring.select(2);
        assert!(ring.remove(0));
        assert_eq!(ring.next, 1);
        assert_eq!(ring.texts(), vec!["b", "c"]);
        assert!(ring.remove(1));
        assert_eq!(ring.next, 0);
        assert!(!ring.remove(5));
    }

    #[test]
    fn clear_starts_over() {
        let mut ring = ring(&["a", "b"]);
        ring.advance();
        ring.clear();
        assert_eq!(ring.next, 0);
        assert!(ring.texts().is_empty());
    }

    #[test]
    fn an_old_file_without_the_section_gets_the_script_defaults() {
        let mut file: MegaClipFile = serde_json::from_str("{}").unwrap();
        file.normalize();
        assert_eq!(file, MegaClipFile::default());
        assert_eq!(file.restore_delay_ms, 150);
        assert_eq!(file.tip_duration_ms, 700);
    }

    #[test]
    fn new_clips_trim_only_trailing_whitespace_by_default() {
        let file: MegaClipFile = serde_json::from_str(r#"{"showTips":false}"#).unwrap();
        assert!(!file.show_tips);
        assert_eq!(
            file.prepare_clip(snippet("  a\r\nb\u{1f600} \t\r\n\u{a0}")),
            Some(snippet("  a\r\nb\u{1f600}"))
        );
        assert_eq!(file.prepare_clip(snippet(" \t\r\n")), None);
    }

    #[test]
    fn trimming_can_be_disabled() {
        let file: MegaClipFile =
            serde_json::from_str(r#"{"trimTrailingWhitespace":false}"#).unwrap();
        let text = snippet(" a \r\n");
        assert_eq!(file.prepare_clip(text.clone()), Some(text));
        let saved = serde_json::to_value(file).unwrap();
        assert_eq!(saved["trimTrailingWhitespace"], false);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut file: MegaClipFile =
            serde_json::from_str(r#"{"restoreDelayMs":1,"tipDurationMs":99999}"#).unwrap();
        file.normalize();
        assert_eq!(file.restore_delay_ms, 50);
        assert_eq!(file.tip_duration_ms, 5000);
    }
}
