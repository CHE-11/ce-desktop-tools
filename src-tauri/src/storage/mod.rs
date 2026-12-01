//! Storage Optimizer: scans a drive, shows what takes the space, and removes
//! what the user picks. Scans run on their own thread and the result stays in
//! memory, so leaving the tool does not stop or lose a scan.

mod apps;
pub mod commands;
mod drives;
mod dupes;
mod junk;
mod mft;
mod remove;
mod tree;
mod walk;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use tree::ScanIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanMethod {
    Mft,
    Walk,
}

#[derive(Default)]
pub struct Progress {
    files: AtomicU64,
    bytes: AtomicU64,
    cancel: AtomicBool,
    current: Mutex<String>,
}

impl Progress {
    pub fn add(&self, files: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn reset_counts(&self) {
        self.files.store(0, Ordering::Relaxed);
        self.bytes.store(0, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub drive: String,
    pub running: bool,
    pub method: ScanMethod,
    pub files: u64,
    pub bytes: u64,
    pub current_path: String,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub drive: String,
    pub method: ScanMethod,
    pub duration_ms: u64,
    pub scanned_at: u64,
    pub files: u32,
    pub size: u64,
    pub unreadable: u32,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub progress: Option<ScanProgress>,
    pub scans: Vec<ScanSummary>,
    pub is_admin: bool,
}

struct ScanJob {
    drive: String,
    method: Mutex<ScanMethod>,
    progress: Progress,
    started: Instant,
    finished: AtomicBool,
    error: Mutex<Option<String>>,
}

impl ScanJob {
    fn view(&self) -> ScanProgress {
        ScanProgress {
            drive: self.drive.clone(),
            running: !self.finished.load(Ordering::Relaxed),
            method: *lock(&self.method),
            files: self.progress.files.load(Ordering::Relaxed),
            bytes: self.progress.bytes.load(Ordering::Relaxed),
            current_path: lock(&self.progress.current).clone(),
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            error: lock(&self.error).clone(),
        }
    }
}

#[derive(Default)]
struct Inner {
    indexes: RwLock<HashMap<String, ScanIndex>>,
    scan: Mutex<Option<Arc<ScanJob>>>,
    dupes: dupes::Dupes,
}

#[derive(Clone, Default)]
pub struct Storage {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `c`, `C:`, and `C:\` all become `C:`.
pub fn normalize_drive(text: &str) -> Result<String, String> {
    let letter = text.trim().chars().next().filter(char::is_ascii_alphabetic);
    let rest = text.trim().get(1..).unwrap_or("");
    match letter {
        Some(letter) if rest.is_empty() || rest == ":" || rest == ":\\" => {
            Ok(format!("{}:", letter.to_ascii_uppercase()))
        }
        _ => Err(format!("\"{text}\" is not a drive. Pick one such as C:.")),
    }
}

fn drive_of(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl Storage {
    pub fn scan_start(&self, app: AppHandle, drive: &str) -> Result<ScanProgress, String> {
        let drive = normalize_drive(drive)?;
        let fast = is_admin() && drives::file_system(&drive).eq_ignore_ascii_case("NTFS");
        let job = {
            let mut slot = lock(&self.inner.scan);
            if let Some(job) = slot.as_ref() {
                if !job.finished.load(Ordering::Relaxed) {
                    return Err(format!("{} is still being scanned.", job.drive));
                }
            }
            let job = Arc::new(ScanJob {
                drive: drive.clone(),
                method: Mutex::new(if fast { ScanMethod::Mft } else { ScanMethod::Walk }),
                progress: Progress::default(),
                started: Instant::now(),
                finished: AtomicBool::new(false),
                error: Mutex::new(None),
            });
            *slot = Some(Arc::clone(&job));
            job
        };

        let inner = Arc::clone(&self.inner);
        let worker = Arc::clone(&job);
        let worker_app = app.clone();
        std::thread::Builder::new()
            .name("storage-scan".into())
            .spawn(move || run_scan(&inner, &worker, fast, &worker_app))
            .map_err(|error| format!("Couldn't start the scan: {error}"))?;

        let ticker = Arc::clone(&job);
        let _ = std::thread::Builder::new()
            .name("storage-scan-progress".into())
            .spawn(move || {
                while !ticker.finished.load(Ordering::Relaxed) {
                    let _ = app.emit("storage-scan-progress", ticker.view());
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        Ok(job.view())
    }

    pub fn scan_cancel(&self) {
        if let Some(job) = lock(&self.inner.scan).as_ref() {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn scan_status(&self) -> ScanStatus {
        let progress = lock(&self.inner.scan).as_ref().map(|job| job.view());
        let indexes = self.inner.indexes.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut scans: Vec<ScanSummary> = indexes
            .values()
            .map(|index| ScanSummary {
                drive: index.drive.clone(),
                method: index.method,
                duration_ms: index.duration_ms,
                scanned_at: index.scanned_at,
                files: index.total_files(),
                size: index.total_size(),
                unreadable: index.unreadable,
                note: index.note.clone(),
            })
            .collect();
        scans.sort_by(|left, right| left.drive.cmp(&right.drive));
        ScanStatus {
            progress,
            scans,
            is_admin: is_admin(),
        }
    }

    pub fn with_index<T>(&self, drive: &str, read: impl FnOnce(&ScanIndex) -> T) -> Result<T, String> {
        let drive = normalize_drive(drive)?;
        let indexes = self.inner.indexes.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        let index = indexes
            .get(&drive)
            .ok_or_else(|| format!("Scan {drive} first."))?;
        Ok(read(index))
    }

    /// Takes removed paths out of the scan results so the views update without a rescan.
    pub fn forget(&self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        {
            let mut indexes = self.inner.indexes.write().unwrap_or_else(|poisoned| poisoned.into_inner());
            for path in paths {
                if let Some(index) = drive_of(path).and_then(|drive| indexes.get_mut(&drive)) {
                    index.mark_removed(path);
                }
            }
        }
        self.inner.dupes.forget(paths);
    }

    pub fn measured_size(&self, path: &str) -> Option<u64> {
        let drive = drive_of(path)?;
        let indexes = self.inner.indexes.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        indexes.get(&drive)?.size_of(path)
    }

    pub fn dupes(&self) -> &dupes::Dupes {
        &self.inner.dupes
    }
}

fn run_scan(inner: &Inner, job: &ScanJob, fast: bool, app: &AppHandle) {
    let mut note = String::new();
    let result = (|| {
        if fast {
            match mft::scan(&job.drive, &job.progress) {
                Ok(builder) => return Ok((builder, 0, ScanMethod::Mft)),
                Err(error) if job.progress.cancelled() => return Err(error),
                Err(error) => {
                    note = format!("The fast scan did not work ({error}), so this used a folder walk.");
                    job.progress.reset_counts();
                    *lock(&job.method) = ScanMethod::Walk;
                }
            }
        }
        let (builder, unreadable) = walk::scan(&job.drive, &job.progress)?;
        Ok::<_, String>((builder, unreadable, ScanMethod::Walk))
    })();

    match result {
        Ok((builder, unreadable, method)) => {
            *lock(&job.progress.current) = "Adding up folder sizes".into();
            let mut index = builder.finish(&job.drive, method);
            index.duration_ms = job.started.elapsed().as_millis() as u64;
            index.scanned_at = now_unix();
            index.unreadable = unreadable;
            index.note = note;
            inner
                .indexes
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(job.drive.clone(), index);
            inner.dupes.clear_drive(&job.drive);
            lock(&job.progress.current).clear();
        }
        Err(error) => {
            *lock(&job.error) = Some(error);
        }
    }
    job.finished.store(true, Ordering::Relaxed);
    let _ = app.emit("storage-scan-progress", job.view());
}

#[cfg(windows)]
pub fn is_admin() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
}

#[cfg(not(windows))]
pub fn is_admin() -> bool {
    false
}

/// Starts this app again as administrator and quits this copy. The new copy
/// waits two seconds so the single-instance check does not send it back here.
#[cfg(windows)]
pub fn relaunch_as_admin(app: &AppHandle) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{PCWSTR, w};

    if cfg!(debug_assertions) {
        return Err("A dev build can't restart itself. Start the Run Dev task from an administrator terminal.".into());
    }
    let exe = std::env::current_exe().map_err(|error| format!("Couldn't find this app: {error}"))?;
    let exe = exe.to_string_lossy().replace('\'', "''");
    let params = wide(&format!(
        "-NoProfile -WindowStyle Hidden -Command \"Start-Sleep -Seconds 2; Start-Process -FilePath '{exe}'\""
    ));
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            w!("powershell.exe"),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_HIDE,
        )
    };
    let code = code.0 as isize;
    if code <= 32 {
        return Err(if code == 5 {
            "Administrator rights were not granted.".into()
        } else {
            format!("Couldn't restart as administrator (Windows error {code}).")
        });
    }
    crate::expansion::request_quit();
    app.exit(0);
    Ok(())
}

#[cfg(not(windows))]
pub fn relaunch_as_admin(_app: &AppHandle) -> Result<(), String> {
    Err("Storage Optimizer only works on Windows.".into())
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn from_wide(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

#[cfg(windows)]
pub(crate) fn filetime_unix(time: windows::Win32::Foundation::FILETIME) -> u32 {
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks / 10_000_000)
        .saturating_sub(11_644_473_600)
        .min(u64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use super::{drive_of, normalize_drive};

    #[test]
    fn drives_are_named_one_way() {
        assert_eq!(normalize_drive("c").unwrap(), "C:");
        assert_eq!(normalize_drive(" D:\\ ").unwrap(), "D:");
        assert!(normalize_drive("C:\\Users").is_err());
        assert!(normalize_drive("1:").is_err());
        assert_eq!(drive_of(r"e:\games"), Some("E:".into()));
        assert_eq!(drive_of(r"\\server\share"), None);
    }
}
