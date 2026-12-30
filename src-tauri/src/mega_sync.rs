//! Watches for MEGA Sync and nags until it is running.
//!
//! The check is a process snapshot for `MEGAsync.exe`. A stopped client gets a
//! topmost desktop dialog and a Windows toast. Yes on the dialog starts the app.
//!
//! When MEGA Sync is not installed, one plain dialog says so and the watch turns
//! off. That computer's name is saved in the settings file, so the watch stays
//! off there across restarts, while a synced copy on another computer keeps
//! watching. Turning the watch on from the sidebar clears the name.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use tauri::{AppHandle, Emitter};

const INTERVAL: Duration = Duration::from_secs(5 * 60);
const APPEAR_WAIT: Duration = Duration::from_secs(8);

static STOP: Mutex<Option<Sender<()>>> = Mutex::new(None);
static PROMPTING: AtomicBool = AtomicBool::new(false);

/// The `megaSync` section of `ce-desktop-tools.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MegaSyncFile {
    /// Computer names where MEGA Sync was not installed. The watch does not
    /// start on these computers until it is turned on from the sidebar.
    #[serde(deserialize_with = "deserialize_names")]
    pub not_installed_on: Vec<String>,
}

impl MegaSyncFile {
    pub fn normalize(&mut self) {
        let mut names: Vec<String> = Vec::new();
        for name in std::mem::take(&mut self.not_installed_on) {
            let name = name.trim();
            if !name.is_empty() && !names.iter().any(|kept| kept.eq_ignore_ascii_case(name)) {
                names.push(name.to_string());
            }
        }
        self.not_installed_on = names;
    }

    fn lists(&self, computer: &str) -> bool {
        self.not_installed_on
            .iter()
            .any(|name| name.trim().eq_ignore_ascii_case(computer))
    }
}

/// Reads the section without failing the settings file on a bad value.
pub fn deserialize_file<'de, D>(deserializer: D) -> Result<MegaSyncFile, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn deserialize_names<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    })
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .map(|name| name.trim().to_string())
        .unwrap_or_default()
}

pub fn is_on() -> bool {
    STOP.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some()
}

/// Starts the watch with the process unless this computer is marked as not
/// having MEGA Sync installed.
pub fn start_at_launch(app: &AppHandle) -> Result<bool, String> {
    let computer = computer_name();
    let skipped = !computer.is_empty()
        && crate::app_settings::load_mega_sync(app)
            .map(|file| file.lists(&computer))
            .unwrap_or(false);
    if skipped {
        return Ok(false);
    }
    set(app, true)
}

/// The sidebar button. Turning the watch on clears this computer's
/// not-installed mark, so the next check runs again.
pub fn set_from_user(app: &AppHandle, on: bool) -> Result<bool, String> {
    if on && !running() && executable().is_err() {
        // Answer here, so the button does not briefly show the watch as on.
        set(app, false)?;
        not_installed(app);
        return Ok(false);
    }
    if on {
        let computer = computer_name();
        let marked = crate::app_settings::load_mega_sync(app)
            .map(|file| file.lists(&computer))
            .unwrap_or(false);
        if marked {
            let result = crate::app_settings::update_mega_sync(app, |file| {
                file.not_installed_on
                    .retain(|name| !name.trim().eq_ignore_ascii_case(&computer));
            });
            if let Err(error) = result {
                eprintln!("ce-desktop-tools could not clear the MEGA Sync mark: {error}");
            }
        }
    }
    set(app, on)
}

fn set(app: &AppHandle, on: bool) -> Result<bool, String> {
    let mut slot = STOP.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if on && slot.is_none() {
        *slot = Some(spawn(app.clone())?);
    } else if !on {
        slot.take();
    }
    Ok(slot.is_some())
}

pub fn running() -> bool {
    #[cfg(windows)]
    {
        win::sync_running()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn spawn(app: AppHandle) -> Result<Sender<()>, String> {
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("mega-sync-watch".into())
        .spawn(move || watch(app, receiver))
        .map_err(|error| format!("Couldn't watch MEGA Sync: {error}"))?;
    Ok(sender)
}

fn watch(app: AppHandle, receiver: Receiver<()>) {
    loop {
        let active = running();
        let _ = app.emit("mega-sync", active);
        if !active && executable().is_err() {
            give_up(&app, &receiver);
            return;
        }
        if !active {
            match ask() {
                Answer::Start => {
                    if let Err(error) = start() {
                        let _ = app.emit("mega-sync-error", error);
                    }
                    let _ = app.emit("mega-sync", running());
                }
                Answer::Later | Answer::Busy => {}
            }
        }
        if receiver.try_recv() == Err(TryRecvError::Disconnected) {
            break;
        }
        match receiver.recv_timeout(INTERVAL) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// MEGA Sync is not installed. Turns the watch off, marks this computer, and
/// shows one dialog with no toast or alarm.
fn give_up(app: &AppHandle, receiver: &Receiver<()>) {
    {
        let mut slot = STOP.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // The sidebar turned this watch off, or replaced it, while it checked.
        if receiver.try_recv() == Err(TryRecvError::Disconnected) {
            return;
        }
        slot.take();
    }
    let _ = app.emit("mega-sync-watch", false);
    not_installed(app);
}

/// Marks this computer as not having MEGA Sync and shows the dialog on its own
/// thread.
fn not_installed(app: &AppHandle) {
    let computer = computer_name();
    if !computer.is_empty() {
        let result = crate::app_settings::update_mega_sync(app, |file| {
            if !file.lists(&computer) {
                file.not_installed_on.push(computer.clone());
            }
        });
        if let Err(error) = result {
            eprintln!("ce-desktop-tools could not save the MEGA Sync mark: {error}");
        }
    }
    if PROMPTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let shown = std::thread::Builder::new()
        .name("mega-sync-missing".into())
        .spawn(move || {
            #[cfg(windows)]
            win::not_installed(&computer);
            #[cfg(not(windows))]
            let _ = computer;
            PROMPTING.store(false, Ordering::Release);
        });
    if shown.is_err() {
        PROMPTING.store(false, Ordering::Release);
    }
}

enum Answer {
    Start,
    Later,
    Busy,
}

fn ask() -> Answer {
    if PROMPTING.swap(true, Ordering::AcqRel) {
        return Answer::Busy;
    }
    show_toast();
    let answer = prompt_desktop();
    dismiss_toast();
    PROMPTING.store(false, Ordering::Release);
    answer
}

fn dismiss_toast() {
    #[cfg(windows)]
    {
        win::dismiss_toast();
    }
}

fn prompt_desktop() -> Answer {
    #[cfg(windows)]
    {
        win::prompt_desktop()
    }
    #[cfg(not(windows))]
    {
        Answer::Later
    }
}

fn show_toast() {
    #[cfg(windows)]
    {
        win::show_toast();
    }
}

fn start() -> Result<(), String> {
    if running() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        win::launch()?;
        let started = std::time::Instant::now();
        while started.elapsed() < APPEAR_WAIT {
            if running() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err("MEGA Sync did not start.".into())
    }
    #[cfg(not(windows))]
    {
        Err("MEGA Sync only starts on Windows.".into())
    }
}

fn executable() -> Result<PathBuf, String> {
    for candidate in candidates() {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err("Couldn't find MEGAsync.exe. Start MEGA Sync from the Start menu.".into())
}

fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        paths.push(PathBuf::from(local).join("MEGAsync").join("MEGAsync.exe"));
    }
    if let Ok(programs) = std::env::var("ProgramFiles") {
        paths.push(
            PathBuf::from(programs)
                .join("MEGAsync")
                .join("MEGAsync.exe"),
        );
    }
    if let Ok(programs) = std::env::var("ProgramFiles(x86)") {
        paths.push(
            PathBuf::from(programs)
                .join("MEGAsync")
                .join("MEGAsync.exe"),
        );
    }
    #[cfg(windows)]
    paths.extend(win::registry_executables());
    paths
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, IDYES, MB_ICONHAND, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
        MB_SYSTEMMODAL, MB_TOPMOST, MB_YESNO, MessageBoxW, SW_SHOWNORMAL,
    };
    use windows::core::{PCWSTR, w};

    use super::Answer;

    pub fn sync_running() -> bool {
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return false;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..PROCESSENTRY32W::default()
            };
            let mut found = false;
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    if wide_text(&entry.szExeFile).eq_ignore_ascii_case("MEGAsync.exe") {
                        found = true;
                        break;
                    }
                    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
            found
        }
    }

    pub fn prompt_desktop() -> Answer {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        std::thread::Builder::new()
            .name("mega-sync-beep".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    unsafe {
                        let _ = MessageBeep(MB_ICONHAND.0);
                    }
                    for _ in 0..12 {
                        if flag.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .ok();
        let owner = unsafe { GetForegroundWindow() };
        let owner = if owner.0.is_null() { None } else { Some(owner) };
        let text = w!(
            "MEGA Sync is not running.\n\nYes starts it now.\nNo leaves it stopped. This warning comes back every 5 minutes until MEGA Sync is running."
        );
        let title = w!("MEGA Sync is not running");
        let style = MB_YESNO | MB_ICONHAND | MB_SYSTEMMODAL | MB_SETFOREGROUND | MB_TOPMOST;
        let mut answer = unsafe { MessageBoxW(owner, text, title, style) };
        if answer.0 == 0 && owner.is_some() {
            answer = unsafe { MessageBoxW(None, text, title, style) };
        }
        stop.store(true, Ordering::Relaxed);
        if answer == IDYES {
            Answer::Start
        } else {
            Answer::Later
        }
    }

    pub fn not_installed(computer: &str) {
        let place = if computer.is_empty() {
            "this computer".to_string()
        } else {
            computer.to_string()
        };
        let text = format!(
            "MEGA Sync is not installed on {place}.\n\nThe MEGA Sync check is off on {place} until you press Watch MEGA in the sidebar again."
        );
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let title = w!("MEGA Sync not installed");
        let style = MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
        let owner = unsafe { GetForegroundWindow() };
        let owner = if owner.0.is_null() { None } else { Some(owner) };
        let shown = unsafe { MessageBoxW(owner, PCWSTR(text.as_ptr()), title, style) };
        if shown.0 == 0 && owner.is_some() {
            unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), title, style) };
        }
    }

    pub fn launch() -> Result<(), String> {
        let path = super::executable()?;
        // Started directly, MEGA Sync counts as part of this app in Task Manager.
        match crate::detached::start(&path) {
            Ok(()) => return Ok(()),
            Err(error) => eprintln!("ce-desktop-tools {error}"),
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let code = code.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("Couldn't start MEGA Sync (Windows error {code})."))
        }
    }

    pub fn registry_executables() -> Vec<PathBuf> {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

        let keys = [
            (
                RegKey::predef(HKEY_CURRENT_USER),
                r"Software\Microsoft\Windows\CurrentVersion\App Paths\MEGAsync.exe",
            ),
            (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                r"Software\Microsoft\Windows\CurrentVersion\App Paths\MEGAsync.exe",
            ),
            (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\MEGAsync.exe",
            ),
            (
                RegKey::predef(HKEY_CURRENT_USER),
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MEGAsync",
            ),
            (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MEGAsync",
            ),
        ];
        let mut found = Vec::new();
        for (root, path) in keys {
            let Ok(key) = root.open_subkey_with_flags(path, KEY_READ) else {
                continue;
            };
            if let Some(path) = registry_path(&key) {
                found.push(path);
            }
        }
        found
    }

    fn registry_path(key: &winreg::RegKey) -> Option<PathBuf> {
        let default = key.get_value::<String, _>("").ok();
        let location = key.get_value::<String, _>("InstallLocation").ok();
        let icon = key.get_value::<String, _>("DisplayIcon").ok();
        for raw in [default, icon, location].into_iter().flatten() {
            let trimmed = raw.trim().trim_matches('"').trim();
            let trimmed = trimmed
                .rsplit_once(',')
                .filter(|(_, index)| index.chars().all(|ch| ch.is_ascii_digit()))
                .map(|(path, _)| path.trim())
                .unwrap_or(trimmed);
            if trimmed.is_empty() {
                continue;
            }
            let path = PathBuf::from(trimmed);
            if path.is_file() {
                return Some(path);
            }
            let exe = path.join("MEGAsync.exe");
            if exe.is_file() {
                return Some(exe);
            }
        }
        None
    }

    pub fn show_toast() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let fresh = hr.is_ok();
        crate::clipboard::register_notifications();
        if let Err(error) = toast() {
            eprintln!("ce-desktop-tools could not show the MEGA Sync notice: {error}");
        }
        if fresh {
            unsafe { CoUninitialize() };
        }
    }

    fn toast() -> windows::core::Result<()> {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        use windows::core::HSTRING;

        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(
            "<toast duration=\"long\" scenario=\"reminder\"><visual><binding template=\"ToastGeneric\"><text>MEGA Sync is not running</text><text>Start MEGA Sync. A warning is on the desktop until you answer it, and it comes back every 5 minutes.</text></binding></visual><audio src=\"ms-winsoundevent:Notification.Looping.Alarm\" loop=\"true\"/></toast>",
        ))?;
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        let _ = toast.SetTag(&HSTRING::from("mega-sync"));
        let _ = toast.SetGroup(&HSTRING::from("mega-sync"));
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
            "com.ce.desktop-tools",
        ))?;
        notifier.Show(&toast)?;
        std::thread::sleep(Duration::from_millis(400));
        Ok(())
    }

    pub fn dismiss_toast() {
        use windows::UI::Notifications::ToastNotificationManager;
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
        use windows::core::HSTRING;

        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let fresh = hr.is_ok();
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupedTagWithId(
                &HSTRING::from("mega-sync"),
                &HSTRING::from("mega-sync"),
                &HSTRING::from("com.ce.desktop-tools"),
            );
        }
        if fresh {
            unsafe { CoUninitialize() };
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBeep(kind: u32) -> i32;
    }

    fn wide_text(wide: &[u16]) -> String {
        let end = wide
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::MegaSyncFile;

    #[derive(serde::Deserialize)]
    struct Holder {
        #[serde(default, deserialize_with = "super::deserialize_file")]
        mega_sync: MegaSyncFile,
    }

    fn parse(json: &str) -> MegaSyncFile {
        let mut file = serde_json::from_str::<Holder>(json).unwrap().mega_sync;
        file.normalize();
        file
    }

    #[test]
    fn bad_values_fall_back_without_rejecting_the_file() {
        assert_eq!(parse("{}"), MegaSyncFile::default());
        assert_eq!(parse(r#"{"mega_sync": 5}"#), MegaSyncFile::default());
        assert_eq!(
            parse(r#"{"mega_sync": {"notInstalledOn": "WORK"}}"#),
            MegaSyncFile::default()
        );
        assert_eq!(
            parse(r#"{"mega_sync": {"notInstalledOn": ["WORK", 3, " ", "work", "HOME"]}}"#)
                .not_installed_on,
            vec!["WORK".to_string(), "HOME".to_string()]
        );
    }

    #[test]
    fn computer_names_match_without_case() {
        let file = MegaSyncFile {
            not_installed_on: vec!["Work-PC".into()],
        };
        assert!(file.lists("WORK-PC"));
        assert!(!file.lists("HOME-PC"));
    }
}
