//! Deep Search walks the computer, or one drive, for a git-style query.

mod ignore;
mod query;
mod scan;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use ignore::IgnoreSet;
use scan::{Session, Snapshot, Targets};

/// The `deepSearch` section of the settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepSearchFile {
    /// One rule per line, like a `.gitignore`.
    #[serde(default)]
    pub ignore: String,
    /// The ignore panel starts open. A saved `false` keeps it closed.
    #[serde(default = "show_ignore_default")]
    pub show_ignore: bool,
}

fn show_ignore_default() -> bool {
    true
}

impl Default for DeepSearchFile {
    fn default() -> Self {
        Self {
            ignore: String::new(),
            show_ignore: true,
        }
    }
}

impl DeepSearchFile {
    pub fn normalize(&mut self) {
        self.ignore = crate::storage::exclude::normalize_rules(&self.ignore);
    }
}

pub struct DeepSearch {
    generation: Arc<AtomicU64>,
    stop: Mutex<Option<Arc<AtomicBool>>>,
}

impl Default for DeepSearch {
    fn default() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
            stop: Mutex::new(None),
        }
    }
}

impl DeepSearch {
    pub fn cancel(&self) {
        if let Some(stop) = lock(&self.stop).as_ref() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn start(
        &self,
        app: AppHandle,
        query: &str,
        drive: &str,
        targets: Targets,
        ignore: &str,
    ) -> Result<DeepSearchStart, String> {
        let query = query::parse(query)?;
        let roots = roots_for(drive)?;
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let stop = Arc::new(AtomicBool::new(false));
        *lock(&self.stop) = Some(Arc::clone(&stop));
        let session = Arc::new(Session::new(
            query,
            targets,
            IgnoreSet::new(ignore),
            id,
            Arc::clone(&self.generation),
            stop,
        ));

        let ticker = Arc::clone(&session);
        let ticker_app = app.clone();
        std::thread::Builder::new()
            .name("deep-search-progress".into())
            .spawn(move || progress_loop(&ticker_app, id, &ticker))
            .map_err(|error| format!("Couldn't start the search: {error}"))?;

        let worker = Arc::clone(&session);
        std::thread::Builder::new()
            .name("deep-search".into())
            .spawn(move || {
                let _finish = Finish(&worker.finished);
                worker.run(&roots);
            })
            .map_err(|error| {
                session.finished.store(true, Ordering::Relaxed);
                format!("Couldn't start the search: {error}")
            })?;
        Ok(DeepSearchStart { id })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepSearchStart {
    id: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeepSearchProgress {
    id: u64,
    scanned: u64,
    matched: u64,
    blocked: u64,
    current: String,
    hits: Vec<scan::DeepSearchHit>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeepSearchDone {
    id: u64,
    scanned: u64,
    matched: u64,
    blocked: u64,
    cancelled: bool,
    truncated: bool,
}

#[tauri::command]
pub fn deep_search_start(
    app: AppHandle,
    search: State<'_, DeepSearch>,
    query: String,
    drive: String,
    file_name: bool,
    folder_name: bool,
    file_path: bool,
    file_text: bool,
    ignore: String,
) -> Result<DeepSearchStart, String> {
    search.start(
        app,
        &query,
        &drive,
        Targets {
            file_name,
            folder_name,
            file_path,
            file_text,
        },
        &ignore,
    )
}

#[tauri::command]
pub fn deep_search_settings(app: AppHandle) -> Result<DeepSearchFile, String> {
    crate::app_settings::load_deep_search(&app)
}

#[tauri::command]
pub async fn deep_search_settings_save(
    app: AppHandle,
    settings: DeepSearchFile,
) -> Result<DeepSearchFile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::app_settings::save_deep_search(&app, settings)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn deep_search_check_ignore(ignore: String) -> Vec<crate::storage::exclude::RuleProblem> {
    crate::storage::exclude::Exclude::check(&crate::storage::exclude::normalize_rules(&ignore))
}

#[tauri::command]
pub fn deep_search_cancel(search: State<'_, DeepSearch>) {
    search.cancel();
}

#[tauri::command]
pub fn deep_search_open(path: String) -> Result<(), String> {
    open_path(path.trim())
}

fn roots_for(drive: &str) -> Result<Vec<PathBuf>, String> {
    let want = drive.trim();
    if want.is_empty() || want.eq_ignore_ascii_case("all") {
        let roots = crate::storage::drive_roots();
        if roots.is_empty() {
            return Err("No drives to search.".into());
        }
        return Ok(roots);
    }
    Ok(vec![crate::storage::drive_root(want)?])
}

fn progress_loop(app: &AppHandle, id: u64, session: &Session) {
    let mut last_scanned = 0u64;
    loop {
        if session.superseded() {
            return;
        }
        let finished = session.finished.load(Ordering::Relaxed);
        let snap = session.snapshot();
        if finished || !snap.hits.is_empty() || snap.scanned != last_scanned {
            last_scanned = snap.scanned;
            emit_progress(app, id, &snap);
        }
        if finished {
            if !session.superseded() {
                let _ = app.emit(
                    "deep-search-done",
                    DeepSearchDone {
                        id,
                        scanned: snap.scanned,
                        matched: snap.matched,
                        blocked: snap.blocked,
                        cancelled: snap.cancelled,
                        truncated: snap.truncated,
                    },
                );
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn emit_progress(app: &AppHandle, id: u64, snap: &Snapshot) {
    let _ = app.emit(
        "deep-search-progress",
        DeepSearchProgress {
            id,
            scanned: snap.scanned,
            matched: snap.matched,
            blocked: snap.blocked,
            current: snap.current.clone(),
            hits: snap.hits.clone(),
        },
    );
}

fn open_path(path: &str) -> Result<(), String> {
    let path = path.trim().trim_start_matches(r"\\?\");
    if path.is_empty() || !std::path::Path::new(path).exists() {
        return Err("That file is no longer there.".into());
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};

        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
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
        if code.0 as isize > 32 {
            Ok(())
        } else {
            Err("Windows couldn't open that file.".into())
        }
    }
    #[cfg(not(windows))]
    {
        Err("Deep Search opens files on Windows.".into())
    }
}

struct Finish<'a>(&'a AtomicBool);

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
