//! Encrypted clipboard history. Recording stays off while the vault is locked.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::vault_crypto::{VaultKey, open_bytes_with_key, seal_bytes_with_key};

const FILE_NAME: &str = "clipboard.json";
const MAX_UNPINNED: usize = 200;
const MAX_TEXT: usize = 100_000;
const MAX_RULES: usize = 40;
const MAX_PATTERN: usize = 2_000;
const CLEAN_SILENCE_MS: u64 = 400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub text: String,
    /// HTML fragment captured with the copy. Older history files omit it.
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub copied_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClipboardFile {
    clips: Vec<Clip>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardState {
    pub locked: bool,
    pub clips: Vec<Clip>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipRule {
    pub id: String,
    pub enabled: bool,
    pub find: String,
    pub replace: String,
    pub case_insensitive: bool,
    pub purpose: String,
}

impl Default for ClipRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            enabled: true,
            find: String::new(),
            replace: String::new(),
            case_insensitive: false,
            purpose: String::new(),
        }
    }
}

/// Find-and-replace rules applied to text as it lands on the Windows clipboard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipCleanerFile {
    pub enabled: bool,
    pub rules: Vec<ClipRule>,
}

impl Default for ClipCleanerFile {
    fn default() -> Self {
        Self {
            enabled: false,
            rules: Vec::new(),
        }
    }
}

impl ClipCleanerFile {
    pub fn normalize(&mut self) {
        if self.rules.len() > MAX_RULES {
            self.rules.truncate(MAX_RULES);
        }
        let mut seen = std::collections::HashSet::new();
        for (index, rule) in self.rules.iter_mut().enumerate() {
            rule.find = truncate_chars(&rule.find, MAX_PATTERN);
            rule.replace = truncate_chars(&rule.replace, MAX_PATTERN);
            rule.purpose = truncate_chars(&rule.purpose, MAX_PATTERN);
            let trimmed = rule.id.trim().to_string();
            if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
                rule.id = trimmed;
                continue;
            }
            let mut n = index;
            loop {
                let next = format!("rule-{n}");
                if seen.insert(next.clone()) {
                    rule.id = next;
                    break;
                }
                n += 1;
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerPreview {
    pub text: String,
    pub error: Option<String>,
}

struct CleanOutcome {
    text: String,
    error: Option<String>,
}

struct Inner {
    app: AppHandle,
    locked: AtomicBool,
    key: Mutex<Option<VaultKey>>,
    folder: Mutex<String>,
    clips: Mutex<Vec<Clip>>,
    cleaner: Mutex<ClipCleanerFile>,
    own_text: Mutex<Option<String>>,
    error: Mutex<Option<String>>,
    silence_until: AtomicU64,
}

pub struct Clipboard {
    inner: Arc<Inner>,
}

impl Clipboard {
    pub fn start(app: AppHandle) -> Self {
        let cleaner = crate::app_settings::load_clip_cleaner(&app).unwrap_or_default();
        let inner = Arc::new(Inner {
            app,
            locked: AtomicBool::new(true),
            key: Mutex::new(None),
            folder: Mutex::new(String::new()),
            clips: Mutex::new(Vec::new()),
            cleaner: Mutex::new(cleaner),
            own_text: Mutex::new(None),
            error: Mutex::new(None),
            silence_until: AtomicU64::new(0),
        });
        install_listener(Arc::clone(&inner));
        Self { inner }
    }

    pub fn on_locked(&self) {
        self.inner.locked.store(true, Ordering::Relaxed);
        if let Ok(mut key) = self.inner.key.lock() {
            *key = None;
        }
        if let Ok(mut clips) = self.inner.clips.lock() {
            clips.clear();
        }
        self.inner.emit();
    }

    pub fn on_unlocked(&self, key: VaultKey, folder: String) {
        if let Ok(mut slot) = self.inner.key.lock() {
            *slot = Some(key);
        }
        if let Ok(mut slot) = self.inner.folder.lock() {
            *slot = folder;
        }
        self.inner.locked.store(false, Ordering::Relaxed);
        self.inner.reload();
        self.inner.emit();
    }

    pub fn state(&self) -> ClipboardState {
        self.inner.view()
    }

    pub fn delete(&self, id: String) -> Result<ClipboardState, String> {
        self.mutate(|clips| {
            clips.retain(|clip| clip.id != id);
        })
    }

    pub fn clear(&self) -> Result<ClipboardState, String> {
        self.mutate(|clips| {
            clips.clear();
        })
    }

    /// Rewrites clipboard.json with a new vault key. Returns the previous file bytes so the caller can restore them.
    pub fn reencrypt(
        &self,
        folder: &str,
        old: &VaultKey,
        new: &VaultKey,
    ) -> Result<Option<Vec<u8>>, String> {
        let folder = if folder.is_empty() {
            self.inner
                .folder
                .lock()
                .map(|slot| slot.clone())
                .unwrap_or_default()
        } else {
            folder.to_string()
        };
        if folder.is_empty() {
            return Ok(None);
        }
        let path = PathBuf::from(&folder).join(FILE_NAME);
        if !path.is_file() {
            return Ok(None);
        }
        let previous = std::fs::read(&path)
            .map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
        let plain = open_bytes_with_key(&String::from_utf8_lossy(&previous), old)?;
        let sealed = seal_bytes_with_key(&plain, new)?;
        write_vault_file(&path, &sealed)?;
        Ok(Some(previous))
    }

    pub fn restore_encrypted(&self, folder: &str, bytes: &[u8]) -> Result<(), String> {
        let folder = if folder.is_empty() {
            self.inner
                .folder
                .lock()
                .map(|slot| slot.clone())
                .unwrap_or_default()
        } else {
            folder.to_string()
        };
        if folder.is_empty() {
            return Ok(());
        }
        let path = PathBuf::from(folder).join(FILE_NAME);
        std::fs::write(&path, bytes)
            .map_err(|error| format!("Couldn't restore {}: {error}", path.display()))
    }

    pub fn suppress_next(&self, text: String) {
        if let Ok(mut own) = self.inner.own_text.lock() {
            *own = Some(text);
        }
    }

    /// Ignore clipboard changes until this many milliseconds from now. A probe copy uses this so it is not stored as history.
    pub fn silence_for(&self, millis: u64) {
        let until = now_millis().saturating_add(millis);
        let _ = self.inner.silence_until.fetch_max(until, Ordering::SeqCst);
    }

    pub fn cleaner(&self) -> ClipCleanerFile {
        self.inner
            .cleaner
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    pub fn save_cleaner(&self, next: ClipCleanerFile) -> Result<ClipCleanerFile, String> {
        let saved = crate::app_settings::save_clip_cleaner(&self.inner.app, next)?;
        if let Ok(mut slot) = self.inner.cleaner.lock() {
            *slot = saved.clone();
        }
        Ok(saved)
    }

    pub fn reload_cleaner(&self) {
        let file = crate::app_settings::load_clip_cleaner(&self.inner.app).unwrap_or_default();
        if let Ok(mut slot) = self.inner.cleaner.lock() {
            *slot = file;
        }
    }

    pub fn copy(&self, id: String) -> Result<(), String> {
        let (text, html) = self
            .inner
            .clips
            .lock()
            .map_err(|_| "Clipboard history is unavailable.".to_string())?
            .iter()
            .find(|clip| clip.id == id)
            .map(|clip| (clip.text.clone(), clip.html.clone()))
            .ok_or_else(|| "That clip is no longer in the history.".to_string())?;
        self.place(text, html)
    }

    pub fn update(&self, id: String, text: String, html: String) -> Result<ClipboardState, String> {
        if self.inner.locked.load(Ordering::Relaxed) {
            return Err("Unlock the text expansion vault first.".into());
        }
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err("A clip needs some text.".into());
        }
        if text.chars().count() > MAX_TEXT {
            return Err("That clip is too long.".into());
        }
        let html = stored_html(&html);
        {
            let clips = self
                .inner
                .clips
                .lock()
                .map_err(|_| "Clipboard history is unavailable.".to_string())?;
            if !clips.iter().any(|clip| clip.id == id) {
                return Err("That clip is no longer in the history.".into());
            }
        }
        self.mutate(move |clips| {
            if let Some(clip) = clips.iter_mut().find(|clip| clip.id == id) {
                clip.text = text;
                clip.html = html;
            }
        })
    }

    /// Puts text on the Windows clipboard without recording a new history entry.
    pub fn place(&self, text: String, html: String) -> Result<(), String> {
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err("A clip needs some text.".into());
        }
        let html = stored_html(&html);
        if let Ok(mut own) = self.inner.own_text.lock() {
            *own = Some(text.clone());
        }
        if let Err(error) = write_clipboard(&text, &html) {
            if let Ok(mut own) = self.inner.own_text.lock() {
                if own.as_deref() == Some(text.as_str()) {
                    *own = None;
                }
            }
            return Err(error);
        }
        Ok(())
    }

    fn mutate(&self, change: impl FnOnce(&mut Vec<Clip>)) -> Result<ClipboardState, String> {
        if self.inner.locked.load(Ordering::Relaxed) {
            return Err("Unlock the text expansion vault first.".into());
        }
        {
            let mut clips = self
                .inner
                .clips
                .lock()
                .map_err(|_| "Clipboard history is unavailable.".to_string())?;
            change(&mut clips);
        }
        self.inner.persist()?;
        self.inner.emit();
        Ok(self.inner.view())
    }
}

impl Inner {
    fn record(&self, text: String, html: String) {
        let silenced = now_millis() < self.silence_until.load(Ordering::SeqCst);
        if self.take_own(&text) {
            return;
        }
        if silenced {
            if let Ok(mut own) = self.own_text.lock() {
                *own = None;
            }
            return;
        }
        let cleaned = self.cleaned(&text);
        let (text, html) = if cleaned == text {
            (text, html)
        } else if self.write_cleaned(&cleaned) {
            notify_cleaned(&text, &cleaned);
            (cleaned, String::new())
        } else {
            (text, html)
        };
        if self.locked.load(Ordering::Relaxed) {
            return;
        }
        let text = text.trim().to_string();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return;
        }
        let html = stored_html(&html);
        {
            let mut clips = match self.clips.lock() {
                Ok(clips) => clips,
                Err(_) => return,
            };
            push_clip(&mut clips, text, html);
        }
        if self.persist().is_ok() {
            self.emit();
        }
    }

    fn take_own(&self, text: &str) -> bool {
        self.own_text
            .lock()
            .ok()
            .and_then(|mut own| {
                if own.as_deref() == Some(text) {
                    *own = None;
                    Some(())
                } else {
                    None
                }
            })
            .is_some()
    }

    fn cleaned(&self, text: &str) -> String {
        let cleaner = self
            .cleaner
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default();
        apply_rules(&cleaner, text, MAX_TEXT).text
    }

    /// Writes cleaned text back and ignores the echo of that write.
    fn write_cleaned(&self, text: &str) -> bool {
        if let Ok(mut own) = self.own_text.lock() {
            *own = Some(text.to_string());
        }
        let until = now_millis().saturating_add(CLEAN_SILENCE_MS);
        let _ = self.silence_until.fetch_max(until, Ordering::SeqCst);
        if set_clipboard_text(text).is_ok() {
            return true;
        }
        if let Ok(mut own) = self.own_text.lock() {
            *own = None;
        }
        false
    }

    fn reload(&self) {
        let folder = self
            .folder
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default();
        let key = self.key.lock().ok().and_then(|slot| slot.clone());
        let Some(key) = key else {
            return;
        };
        let path = PathBuf::from(&folder).join(FILE_NAME);
        if !path.is_file() {
            if let Ok(mut clips) = self.clips.lock() {
                clips.clear();
            }
            if let Ok(mut error) = self.error.lock() {
                *error = None;
            }
            return;
        }
        match std::fs::read_to_string(&path).and_then(|raw| {
            open_bytes_with_key(&raw, &key)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
        }) {
            Ok(bytes) => {
                let file: ClipboardFile = serde_json::from_slice(&bytes).unwrap_or_default();
                if let Ok(mut clips) = self.clips.lock() {
                    *clips = file.clips;
                }
                if let Ok(mut error) = self.error.lock() {
                    *error = None;
                }
            }
            Err(error) => {
                if let Ok(mut clips) = self.clips.lock() {
                    clips.clear();
                }
                if let Ok(mut slot) = self.error.lock() {
                    *slot = Some(format!("Couldn't read clipboard history: {error}"));
                }
            }
        }
    }

    fn persist(&self) -> Result<(), String> {
        let folder = self
            .folder
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default();
        let key = self
            .key
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .ok_or_else(|| "Unlock the text expansion vault first.".to_string())?;
        let clips = self
            .clips
            .lock()
            .map_err(|_| "Clipboard history is unavailable.".to_string())?
            .clone();
        let plain = serde_json::to_vec(&ClipboardFile { clips })
            .map_err(|error| format!("Couldn't save clipboard history: {error}"))?;
        let raw = seal_bytes_with_key(&plain, &key)?;
        let path = PathBuf::from(folder).join(FILE_NAME);
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, &raw)
            .map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
        if std::fs::rename(&temporary, &path).is_err() {
            let wrote = std::fs::write(&path, &raw);
            let _ = std::fs::remove_file(&temporary);
            wrote.map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
        }
        Ok(())
    }

    fn view(&self) -> ClipboardState {
        let locked = self.locked.load(Ordering::Relaxed);
        ClipboardState {
            locked,
            clips: if locked {
                Vec::new()
            } else {
                self.clips
                    .lock()
                    .map(|slot| slot.clone())
                    .unwrap_or_default()
            },
            error: self.error.lock().ok().and_then(|slot| slot.clone()),
        }
    }

    fn emit(&self) {
        let _ = self.app.emit("clipboard-changed", self.view());
    }
}

fn write_vault_file(path: &std::path::Path, raw: &str) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, raw)
        .map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
    if std::fs::rename(&temporary, path).is_err() {
        let wrote = std::fs::write(path, raw);
        let _ = std::fs::remove_file(&temporary);
        wrote.map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
    }
    Ok(())
}

fn push_clip(clips: &mut Vec<Clip>, text: String, html: String) {
    let pinned = clips
        .iter()
        .find(|clip| clip.text == text)
        .map(|clip| clip.pinned)
        .unwrap_or(false);
    let id = clips
        .iter()
        .find(|clip| clip.text == text)
        .map(|clip| clip.id.clone())
        .unwrap_or_else(new_id);
    clips.retain(|clip| clip.text != text);
    clips.insert(
        0,
        Clip {
            id,
            text,
            html,
            pinned,
            copied_at: now_millis(),
        },
    );
    if clips.len() > MAX_UNPINNED {
        clips.truncate(MAX_UNPINNED);
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn new_id() -> String {
    format!("c{:x}", now_millis())
}

pub fn preview_cleaner(mut cleaner: ClipCleanerFile, text: String) -> CleanerPreview {
    cleaner.normalize();
    cleaner.enabled = true;
    if text.chars().count() > MAX_TEXT {
        return CleanerPreview {
            text: String::new(),
            error: Some("That sample is too long to try.".into()),
        };
    }
    let outcome = apply_rules(&cleaner, &text, MAX_TEXT);
    CleanerPreview {
        text: outcome.text,
        error: outcome.error,
    }
}

fn apply_rules(cleaner: &ClipCleanerFile, text: &str, max_chars: usize) -> CleanOutcome {
    if !cleaner.enabled {
        return CleanOutcome {
            text: text.to_string(),
            error: None,
        };
    }
    let mut current = text.to_string();
    let mut errors = Vec::new();
    for (index, rule) in cleaner.rules.iter().enumerate() {
        if !rule.enabled || rule.find.is_empty() {
            continue;
        }
        let label = format!("Rule {}", index + 1);
        let mut builder = regex::RegexBuilder::new(&rule.find);
        builder.case_insensitive(rule.case_insensitive);
        builder.size_limit(1 << 20);
        let expression = match builder.build() {
            Ok(expression) => expression,
            Err(error) => {
                errors.push(format!(
                    "{label} is not a valid regular expression ({error})."
                ));
                continue;
            }
        };
        let next = expression.replace_all(&current, rule.replace.as_str());
        if next.chars().count() > max_chars {
            errors.push(format!(
                "{label} made the text too long, so it was skipped."
            ));
            continue;
        }
        current = next.into_owned();
    }
    CleanOutcome {
        text: current,
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join(" "))
        },
    }
}

fn notify_cleaned(before: &str, after: &str) {
    notify(
        "clip-cleaner",
        "",
        "Clipboard cleaned",
        &clean_notice(before, after),
    );
}

/// Shows a Windows toast. `tag` replaces an older toast with the same tag and
/// group; a different group stacks. Both are length-limited by Windows.
pub fn notify(tag: &str, group: &str, title: &str, body: &str) {
    #[cfg(windows)]
    {
        let tag = tag.chars().take(16).collect::<String>();
        let group = group.chars().take(64).collect::<String>();
        let title = title.to_string();
        let body = body.to_string();
        std::thread::Builder::new()
            .name("windows-toast".into())
            .spawn(move || show_toast(&tag, &group, &title, &body))
            .ok();
    }
    #[cfg(not(windows))]
    {
        let _ = (tag, group, title, body);
    }
}

/// One line for the toast: what was copied, then what replaced it.
fn clean_notice(before: &str, after: &str) -> String {
    let after_line = one_line(after, 72);
    if after_line.is_empty() {
        return "The copy was cleared.".into();
    }
    let before_line = one_line(before, 72);
    if before_line == after_line {
        return "The copy was rewritten.".into();
    }
    format!("{before_line} → {after_line}")
}

fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    let short: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

/// Installs the Start menu shortcut Windows requires before this process can toast.
pub fn register_notifications() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let fresh = hr.is_ok();
        ensure_toast_shortcut();
        if fresh {
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(windows)]
fn show_toast(tag: &str, group: &str, title: &str, body: &str) {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    // A single-threaded apartment with no message pump accepts the toast and then drops it.
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let fresh = hr.is_ok();
    ensure_toast_shortcut();
    let app_id = crate::taskbar::app_user_model_id();
    let shown = toast_with(Some(app_id), tag, group, title, body)
        .or_else(|_| toast_with(None, tag, group, title, body))
        .or_else(|_| {
            toast_with(
                Some("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe"),
                tag,
                group,
                title,
                body,
            )
        });
    if let Err(error) = shown {
        eprintln!("ce-desktop-tools could not show a notice: {error}");
    }
    if fresh {
        unsafe { CoUninitialize() };
    }
}

#[cfg(windows)]
fn toast_with(
    app_id: Option<&str>,
    tag: &str,
    group: &str,
    title: &str,
    body: &str,
) -> windows::core::Result<()> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::core::HSTRING;

    let xml = XmlDocument::new()?;
    let markup = format!(
        "<toast duration=\"short\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body),
    );
    xml.LoadXml(&HSTRING::from(markup))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    if !tag.is_empty() {
        let _ = toast.SetTag(&HSTRING::from(tag));
    }
    if !group.is_empty() {
        let _ = toast.SetGroup(&HSTRING::from(group));
    }
    let notifier = match app_id {
        Some(app_id) => {
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?
        }
        None => ToastNotificationManager::CreateToastNotifier()?,
    };
    notifier.Show(&toast)?;
    // Keep the notifier alive until Windows has taken the toast.
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(())
}

#[cfg(windows)]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Windows only shows a toast for an unpackaged app when a Start menu shortcut carries the same app id.
#[cfg(windows)]
fn ensure_toast_shortcut() {
    use std::sync::atomic::AtomicBool;
    static READY: AtomicBool = AtomicBool::new(false);
    if READY.load(Ordering::Acquire) {
        return;
    }
    match write_toast_shortcut() {
        Ok(()) => READY.store(true, Ordering::Release),
        Err(error) => {
            eprintln!("ce-desktop-tools could not register clipboard notices: {error}");
        }
    }
}

#[cfg(windows)]
fn write_toast_shortcut() -> Result<(), String> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{GUID, HSTRING, Interface};

    let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA is not set.".to_string())?;
    let path = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        // Windows uses this shortcut to relaunch the pinned app. A dev run
        // must never redirect the installed app's shortcut to the debug exe.
        .join(if cfg!(debug_assertions) {
            "ce-desktop-tools (dev).lnk"
        } else {
            "ce-desktop-tools.lnk"
        });
    let existed = path.is_file();
    if !existed {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Couldn't create {}: {error}", parent.display()))?;
        }
    }
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| format!("Couldn't create a shortcut: {error}"))?;
    let file: IPersistFile = link
        .cast()
        .map_err(|error| format!("Couldn't save the shortcut: {error}"))?;
    let path_name = HSTRING::from(path.to_string_lossy().as_ref());
    if existed {
        let _ = unsafe { file.Load(&path_name, STGM_READWRITE) };
    }
    let exe =
        std::env::current_exe().map_err(|error| format!("Couldn't find this program: {error}"))?;
    unsafe { link.SetPath(&HSTRING::from(exe.to_string_lossy().as_ref())) }
        .map_err(|error| format!("Couldn't point the shortcut at this program: {error}"))?;
    // An interactive launch must not inherit --background from an old link.
    unsafe { link.SetArguments(windows::core::w!("")) }
        .map_err(|error| format!("Couldn't clear the shortcut arguments: {error}"))?;
    let _ = unsafe { link.SetDescription(&HSTRING::from("ce-desktop-tools")) };
    let store: IPropertyStore = link
        .cast()
        .map_err(|error| format!("Couldn't set the app id: {error}"))?;
    let key = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
    // The shell frees this string with CoTaskMemFree. A normal Rust allocation would corrupt the heap.
    let mut variant = app_id_variant(crate::taskbar::app_user_model_id())?;
    unsafe {
        let stored = store.SetValue(&key, &variant);
        let committed = stored.and_then(|()| store.Commit());
        let _ = PropVariantClear(&mut variant);
        committed.map_err(|error| format!("Couldn't set the app id: {error}"))?;
    }
    unsafe { file.Save(&path_name, true) }
        .map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
    unsafe {
        windows::Win32::UI::Shell::SHChangeNotify(
            windows::Win32::UI::Shell::SHCNE_ASSOCCHANGED,
            windows::Win32::UI::Shell::SHCNF_FLUSH,
            None,
            None,
        );
    }
    Ok(())
}

/// A `VT_LPWSTR` the shell is allowed to free. The text is allocated with `CoTaskMemAlloc`.
#[cfg(windows)]
fn app_id_variant(
    text: &str,
) -> Result<windows::Win32::System::Com::StructuredStorage::PROPVARIANT, String> {
    use windows::Win32::System::Com::CoTaskMemAlloc;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::core::PWSTR;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    let mem = unsafe { CoTaskMemAlloc(bytes) }.cast::<u16>();
    if mem.is_null() {
        return Err("Couldn't set the app id.".into());
    }
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), mem, wide.len()) };
    let mut variant = PROPVARIANT::default();
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_LPWSTR;
        inner.Anonymous.pwszVal = PWSTR(mem);
    }
    Ok(variant)
}

#[cfg(windows)]
fn open_clipboard_retry() -> bool {
    use windows::Win32::System::DataExchange::OpenClipboard;
    for _ in 0..8 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

#[cfg(windows)]
fn decode_unicode(bytes: &[u8]) -> Option<String> {
    let mut units = Vec::new();
    for pair in bytes.chunks_exact(2) {
        let unit = u16::from_le_bytes([pair[0], pair[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
        if units.len() > MAX_TEXT {
            return None;
        }
    }
    if units.is_empty() {
        None
    } else {
        Some(String::from_utf16_lossy(&units))
    }
}

#[cfg(windows)]
fn decode_ansi(bytes: &[u8]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    if end == 0 {
        None
    } else {
        Some(bytes[..end].iter().map(|byte| char::from(*byte)).collect())
    }
}

/// Byte offsets in a `CF_HTML` payload point at the fragment Word and browsers paste.
fn html_fragment(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    let raw = String::from_utf8_lossy(bytes);
    let Some(start) = header_number(&raw, "StartFragment") else {
        return String::new();
    };
    let Some(end_at) = header_number(&raw, "EndFragment") else {
        return String::new();
    };
    if start >= end_at || end_at > bytes.len() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes[start..end_at])
        .trim()
        .to_string()
}

fn header_number(raw: &str, key: &str) -> Option<usize> {
    let marker = format!("{key}:");
    let start = raw.find(&marker)? + marker.len();
    let digits: String = raw[start..]
        .chars()
        .take_while(|char| char.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn wrap_cf_html(fragment: &str) -> String {
    let start_marker = "<!--StartFragment-->";
    let end_marker = "<!--EndFragment-->";
    let body =
        format!("<html>\r\n<body>\r\n{start_marker}{fragment}{end_marker}\r\n</body>\r\n</html>");
    let header_len = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n".len();
    let start_html = header_len;
    let start_fragment = header_len + "<html>\r\n<body>\r\n".len() + start_marker.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = header_len + body.len();
    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{body}"
    )
}

fn stored_html(html: &str) -> String {
    let clean = sanitize_html(html.trim());
    if clean.is_empty() || !clean.contains('<') || clean.chars().count() > MAX_TEXT {
        String::new()
    } else {
        clean
    }
}

fn sanitize_html(html: &str) -> String {
    let mut clean = html.to_string();
    for tag in [
        "script", "iframe", "object", "embed", "link", "meta", "base", "form",
    ] {
        clean = strip_tag(&clean, tag);
    }
    let Ok(events) = regex::Regex::new(r#"(?i)\s+on[a-z0-9_:-]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#)
    else {
        return clean;
    };
    clean = events.replace_all(&clean, "").into_owned();
    if let Ok(urls) = regex::Regex::new(
        r#"(?i)\s+(href|src|xlink:href)\s*=\s*(['"])\s*(?:javascript|vbscript)\s*:[^'"]*(['"])"#,
    ) {
        clean = urls.replace_all(&clean, "").into_owned();
    }
    if let Ok(styles) = regex::Regex::new(r#"(?i)\sstyle\s*=\s*("[^"]*"|'[^']*')"#) {
        clean = styles
            .replace_all(&clean, |caps: &regex::Captures| {
                let value = caps.get(1).map(|item| item.as_str()).unwrap_or("");
                let lower = value.to_ascii_lowercase();
                if lower.contains("expression")
                    || lower.contains("javascript:")
                    || lower.contains("behavior")
                {
                    String::new()
                } else {
                    caps.get(0)
                        .map(|item| item.as_str().to_string())
                        .unwrap_or_default()
                }
            })
            .into_owned();
    }
    clean
}

fn strip_tag(html: &str, tag: &str) -> String {
    let pattern = format!(r"(?is)<{tag}\b[^>]*>.*?</{tag}\s*>|<{tag}\b[^>]*/>|<{tag}\b[^>]*>");
    match regex::Regex::new(&pattern) {
        Ok(re) => re.replace_all(html, "").into_owned(),
        Err(_) => html.to_string(),
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max).collect()
    }
}

fn install_listener(inner: Arc<Inner>) {
    #[cfg(windows)]
    {
        LISTENER.set(Arc::clone(&inner)).ok();
        std::thread::Builder::new()
            .name("clipboard-listener".into())
            .spawn(|| unsafe { listen_loop(inner) })
            .ok();
    }
    #[cfg(not(windows))]
    {
        let _ = inner;
    }
}

#[cfg(windows)]
static LISTENER: OnceLock<Arc<Inner>> = OnceLock::new();

#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn listen_loop(inner: Arc<Inner>) {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::DataExchange::AddClipboardFormatListener;
    use windows::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE,
        MSG, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::w;

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == 0x031D {
            if let Some(listener) = LISTENER.get() {
                if let Some(captured) = read_clipboard_capture() {
                    listener.record(captured.text, captured.html);
                }
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    let class = w!("ce-desktop-tools-clipboard");
    let window_class = WNDCLASSW {
        style: CS_HREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
            .unwrap_or_default()
            .into(),
        lpszClassName: class,
        ..Default::default()
    };
    if RegisterClassW(&window_class) == 0 {
        eprintln!("ce-desktop-tools could not watch the clipboard");
        return;
    }
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        w!("clipboard"),
        WS_OVERLAPPED,
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        None,
        None,
    );
    let Ok(hwnd) = hwnd else {
        eprintln!("ce-desktop-tools could not watch the clipboard");
        return;
    };
    if AddClipboardFormatListener(hwnd).is_err() {
        eprintln!("ce-desktop-tools could not watch the clipboard");
        return;
    }
    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).0 != 0 {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    let _ = inner;
}

static CLIPBOARD_LOCK: Mutex<()> = Mutex::new(());

/// Hold this for as long as the Windows clipboard is open, everywhere in the app.
///
/// Windows lets a second thread of the same process open the clipboard while the
/// first still has it. The second thread's close then closes it for both, and the
/// first is left reading memory Windows has already freed. Do not take the gate
/// again while holding it.
pub(crate) fn clipboard_gate() -> std::sync::MutexGuard<'static, ()> {
    CLIPBOARD_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

#[cfg(windows)]
struct ClipboardCapture {
    text: String,
    html: String,
}

#[cfg(windows)]
pub(crate) fn read_clipboard_text() -> Option<String> {
    read_clipboard_capture().map(|captured| captured.text)
}

#[cfg(windows)]
fn read_clipboard_capture() -> Option<ClipboardCapture> {
    use windows::Win32::System::DataExchange::{
        CloseClipboard, IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };
    use windows::core::w;

    const CF_TEXT: u32 = 1;
    const CF_UNICODETEXT: u32 = 13;
    let _gate = clipboard_gate();
    unsafe {
        if !open_clipboard_retry() {
            return None;
        }
        let text = read_open_format(CF_UNICODETEXT)
            .and_then(|bytes| decode_unicode(&bytes))
            .or_else(|| read_open_format(CF_TEXT).and_then(|bytes| decode_ansi(&bytes)));
        let html_format = RegisterClipboardFormatW(w!("HTML Format"));
        let html = if html_format != 0 && IsClipboardFormatAvailable(html_format).is_ok() {
            read_open_format(html_format)
                .map(|bytes| html_fragment(&bytes))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let _ = CloseClipboard();
        let text = text?;
        if text.is_empty() || text.encode_utf16().count() > MAX_TEXT {
            return None;
        }
        Some(ClipboardCapture { text, html })
    }
}

#[cfg(windows)]
unsafe fn read_open_format(format: u32) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        if size == 0 || size > 4 * 1024 * 1024 {
            return None;
        }
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), size).to_vec();
        let _ = GlobalUnlock(global);
        Some(bytes)
    }
}

#[cfg(windows)]
pub(crate) fn set_clipboard_text(text: &str) -> Result<(), String> {
    set_clipboard_contents(text, "")
}

fn write_clipboard(text: &str, html: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        return set_clipboard_contents(text, html);
    }
    #[cfg(not(windows))]
    {
        let _ = html;
        set_clipboard_text(text)
    }
}

#[cfg(windows)]
fn set_clipboard_contents(text: &str, html: &str) -> Result<(), String> {
    if html.is_empty() {
        let _gate = clipboard_gate();
        return clipboard_win::set_clipboard_string(text)
            .map_err(|_| "Couldn't copy that clip.".into());
    }
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::core::w;

    const CF_UNICODETEXT: u32 = 13;
    let _gate = clipboard_gate();
    let html_format = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
    if html_format == 0 {
        return clipboard_win::set_clipboard_string(text)
            .map_err(|_| "Couldn't copy that clip.".into());
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let mut text_bytes = Vec::with_capacity(wide.len() * 2);
    for unit in wide {
        text_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut html_bytes = wrap_cf_html(html).into_bytes();
    html_bytes.push(0);
    unsafe {
        if OpenClipboard(None).is_err() {
            return Err("Couldn't copy that clip.".into());
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            return Err("Couldn't copy that clip.".into());
        }
        if put_format(CF_UNICODETEXT, &text_bytes).is_err() {
            let _ = CloseClipboard();
            return Err("Couldn't copy that clip.".into());
        }
        if put_format(html_format, &html_bytes).is_err() {
            let _ = CloseClipboard();
            return Err("Couldn't copy that clip.".into());
        }
        let _ = CloseClipboard();
        Ok(())
    }
}

#[cfg(windows)]
unsafe fn put_format(format: u32, bytes: &[u8]) -> Result<(), ()> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::SetClipboardData;
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| ())?;
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            let _ = GlobalFree(Some(global));
            return Err(());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast(), bytes.len());
        let _ = GlobalUnlock(global);
        if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
            let _ = GlobalFree(Some(global));
            return Err(());
        }
        Ok(())
    }
}

#[cfg(windows)]
pub(crate) fn clear_clipboard() -> Result<(), String> {
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard};
    let _gate = clipboard_gate();
    unsafe {
        if OpenClipboard(None).is_err() {
            return Err("Couldn't clear the Windows clipboard.".into());
        }
        let cleared = EmptyClipboard();
        let _ = CloseClipboard();
        cleared.map_err(|error| format!("Couldn't clear the Windows clipboard: {error}"))
    }
}

#[cfg(not(windows))]
pub(crate) fn read_clipboard_text() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub(crate) fn set_clipboard_text(_text: &str) -> Result<(), String> {
    Err("Clipboard history is only available on Windows.".into())
}

#[cfg(not(windows))]
pub(crate) fn clear_clipboard() -> Result<(), String> {
    Err("Clipboard history is only available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::{
        Clip, ClipCleanerFile, ClipRule, MAX_UNPINNED, apply_rules, clean_notice, html_fragment,
        push_clip, sanitize_html, wrap_cf_html,
    };

    fn rule(find: &str, replace: &str, case_insensitive: bool) -> ClipRule {
        ClipRule {
            id: find.into(),
            enabled: true,
            find: find.into(),
            replace: replace.into(),
            case_insensitive,
            purpose: String::new(),
        }
    }

    fn clip(text: &str, pinned: bool) -> Clip {
        Clip {
            id: text.into(),
            text: text.into(),
            html: String::new(),
            pinned,
            copied_at: 0,
        }
    }

    #[test]
    fn a_repeat_moves_to_the_front() {
        let mut clips = vec![clip("old", false), clip("keep", false)];
        push_clip(&mut clips, "keep".into(), "<b>keep</b>".into());
        assert_eq!(clips[0].html, "<b>keep</b>");
        assert_eq!(clips[0].text, "keep");
        assert_eq!(clips.len(), 2);
    }

    #[test]
    fn history_keeps_the_newest_clips() {
        let mut clips = vec![clip("oldest", true)];
        for index in 0..=MAX_UNPINNED {
            push_clip(&mut clips, format!("item-{index}"), String::new());
        }
        assert!(!clips.iter().any(|clip| clip.text == "oldest"));
        assert_eq!(clips.len(), MAX_UNPINNED);
        assert!(!clips.iter().any(|clip| clip.text == "item-0"));
        assert_eq!(clips[0].text, format!("item-{MAX_UNPINNED}"));
    }

    #[test]
    fn rules_run_in_order_and_can_ignore_case() {
        let cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![rule("a", "b", false), rule("B+", "c", true)],
        };
        assert_eq!(apply_rules(&cleaner, "a Bbb", 100).text, "c c");
    }

    #[test]
    fn a_cleaner_that_is_off_leaves_the_text() {
        let cleaner = ClipCleanerFile {
            enabled: false,
            rules: vec![rule("a", "b", false)],
        };
        assert_eq!(apply_rules(&cleaner, "a", 100).text, "a");
        assert!(apply_rules(&cleaner, "a", 100).error.is_none());
    }

    #[test]
    fn an_empty_or_invalid_pattern_is_skipped() {
        let cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![
                rule("", "x", false),
                rule("(", "x", false),
                rule("a", "b", false),
            ],
        };
        let outcome = apply_rules(&cleaner, "a", 100);
        assert_eq!(outcome.text, "b");
        let error = outcome.error.unwrap();
        assert!(error.contains("Rule 2"));
        assert!(error.contains("not a valid regular expression"));
    }

    #[test]
    fn a_disabled_rule_does_not_run() {
        let mut off = rule("a", "b", false);
        off.enabled = false;
        let cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![off],
        };
        assert_eq!(apply_rules(&cleaner, "a", 100).text, "a");
    }

    #[cfg(windows)]
    #[test]
    fn a_toast_app_id_can_be_freed() {
        use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
        let mut variant = super::app_id_variant("com.ce.desktop-tools").expect("app id");
        unsafe { PropVariantClear(&mut variant).expect("free") };
    }

    #[test]
    fn an_older_clip_without_html_still_loads() {
        let clip: Clip =
            serde_json::from_str(r#"{"id":"a","text":"hi","pinned":false,"copiedAt":1}"#).unwrap();
        assert_eq!(clip.html, "");
        assert_eq!(clip.text, "hi");
    }

    #[test]
    fn cf_html_round_trips_the_fragment() {
        let fragment = "<b>Hello</b>";
        let wrapped = wrap_cf_html(fragment);
        assert_eq!(html_fragment(wrapped.as_bytes()), fragment);
    }

    #[test]
    fn html_keeps_formatting_and_drops_scripts() {
        let clean = sanitize_html(r#"<p onclick="alert(1)">Hi</p><script>alert(1)</script>"#);
        assert!(clean.contains("<p"));
        assert!(clean.contains("Hi"));
        assert!(!clean.to_ascii_lowercase().contains("onclick"));
        assert!(!clean.to_ascii_lowercase().contains("script"));
    }

    #[test]
    fn a_clean_notice_shows_the_change() {
        assert_eq!(clean_notice("a  b", "ab"), "a b → ab");
        assert_eq!(clean_notice("secret", ""), "The copy was cleared.");
        assert_eq!(clean_notice("same", "same"), "The copy was rewritten.");
    }

    #[test]
    fn groups_are_substituted() {
        let cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![rule(r"(\d+)", "n=$1", false)],
        };
        assert_eq!(apply_rules(&cleaner, "id 42", 100).text, "id n=42");
    }

    #[test]
    fn a_rule_that_grows_past_the_limit_is_skipped() {
        let cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![rule("a", "aaaa", false)],
        };
        let outcome = apply_rules(&cleaner, "a", 3);
        assert_eq!(outcome.text, "a");
        assert!(outcome.error.unwrap().contains("too long"));
    }

    #[test]
    fn normalize_fills_blank_ids_and_keeps_the_first_duplicate() {
        let mut cleaner = ClipCleanerFile {
            enabled: true,
            rules: vec![
                ClipRule {
                    id: " same ".into(),
                    ..rule("a", "b", false)
                },
                ClipRule {
                    id: "same".into(),
                    ..rule("c", "d", false)
                },
                ClipRule {
                    id: "  ".into(),
                    ..rule("e", "f", false)
                },
            ],
        };
        cleaner.normalize();
        assert_eq!(cleaner.rules[0].id, "same");
        assert_eq!(cleaner.rules[1].id, "rule-1");
        assert_eq!(cleaner.rules[2].id, "rule-2");
    }
}
