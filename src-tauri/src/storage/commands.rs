//! Tauri commands for Storage Optimizer. Anything that reads the disk runs on a blocking thread.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::StorageFile;
use super::apps::InstalledApp;
use super::drives::DriveInfo;
use super::dupes::{DupesProgress, DupesStatus};
use super::exclude::{Exclude, RuleProblem, normalize_rules};
use super::junk::JunkItem;
use super::remove::{Guard, RemoveResult};
use super::tree::{DevJunkItem, ExtensionGroup, FileEntry, FolderListing};
use super::{ScanProgress, ScanStatus, Storage};

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

pub(crate) fn guard(app: &AppHandle) -> Guard {
    let mut sealed = Vec::new();
    if let Ok(folder) = crate::app_settings::settings_folder(app) {
        if !folder.trim().is_empty() {
            sealed.push(folder);
        }
    }
    for dir in [
        app.path().app_data_dir(),
        app.path().app_config_dir(),
        app.path().app_local_data_dir(),
    ]
    .into_iter()
    .flatten()
    {
        sealed.push(dir.to_string_lossy().into_owned());
    }
    let own_files: Vec<String> = std::env::current_exe()
        .map(|exe| vec![exe.to_string_lossy().into_owned()])
        .unwrap_or_default();
    Guard::new(&sealed, &own_files)
}

fn now_unix() -> u32 {
    super::now_unix().min(u64::from(u32::MAX)) as u32
}

#[tauri::command]
pub async fn storage_drives() -> Result<Vec<DriveInfo>, String> {
    blocking(|| Ok(super::drives::list())).await
}

#[tauri::command]
pub fn storage_is_admin() -> bool {
    super::is_admin()
}

#[tauri::command]
pub fn storage_relaunch_admin(app: AppHandle) -> Result<(), String> {
    super::relaunch_as_admin(&app)
}

#[tauri::command]
pub fn storage_scan_start(
    app: AppHandle,
    storage: State<'_, Storage>,
    drive: String,
) -> Result<ScanProgress, String> {
    let rules = crate::app_settings::load_storage(&app)
        .map(|file| file.exclude)
        .unwrap_or_else(|_| storage.rules());
    storage.scan_start(app, &drive, rules)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSaved {
    settings: StorageFile,
    problems: Vec<RuleProblem>,
    /// Files and folders the new rules took out of the scans already done.
    removed: u32,
}

#[tauri::command]
pub async fn storage_settings(
    app: AppHandle,
    storage: State<'_, Storage>,
) -> Result<StorageFile, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        let file = crate::app_settings::load_storage(&app)?;
        storage.set_rules(&file.exclude);
        Ok(file)
    })
    .await
}

#[tauri::command]
pub async fn storage_save_settings(
    app: AppHandle,
    storage: State<'_, Storage>,
    settings: StorageFile,
) -> Result<StorageSaved, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        let saved = crate::app_settings::save_storage(&app, settings)?;
        let removed = storage.set_rules(&saved.exclude);
        Ok(StorageSaved {
            problems: Exclude::check(&saved.exclude),
            settings: saved,
            removed,
        })
    })
    .await
}

#[tauri::command]
pub fn storage_check_rules(rules: String) -> Vec<RuleProblem> {
    Exclude::check(&normalize_rules(&rules))
}

#[tauri::command]
pub fn storage_scan_cancel(storage: State<'_, Storage>) {
    storage.scan_cancel();
}

#[tauri::command]
pub fn storage_scan_status(storage: State<'_, Storage>) -> ScanStatus {
    storage.scan_status()
}

#[tauri::command]
pub async fn storage_children(
    storage: State<'_, Storage>,
    drive: String,
    path: String,
    limit: Option<u32>,
) -> Result<FolderListing, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        storage.with_index(&drive, |index| {
            index.listing(&path, limit.unwrap_or(300) as usize)
        })?
    })
    .await
}

#[tauri::command]
pub async fn storage_largest_files(
    storage: State<'_, Storage>,
    drive: String,
    limit: Option<u32>,
    min_size: Option<u64>,
    category: Option<String>,
) -> Result<Vec<FileEntry>, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        storage.with_index(&drive, |index| {
            index.largest_files(
                limit.unwrap_or(1000) as usize,
                min_size.unwrap_or(0),
                category.as_deref().filter(|category| !category.is_empty()),
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn storage_old_files(
    storage: State<'_, Storage>,
    drive: String,
    days: u32,
    min_size: Option<u64>,
    limit: Option<u32>,
) -> Result<Vec<FileEntry>, String> {
    let storage = storage.inner().clone();
    let cutoff = now_unix().saturating_sub(days.saturating_mul(86_400));
    blocking(move || {
        storage.with_index(&drive, |index| {
            index.old_files(
                cutoff,
                min_size.unwrap_or(0),
                limit.unwrap_or(1000) as usize,
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn storage_extensions(
    storage: State<'_, Storage>,
    drive: String,
) -> Result<Vec<ExtensionGroup>, String> {
    let storage = storage.inner().clone();
    blocking(move || storage.with_index(&drive, |index| index.extensions())).await
}

#[tauri::command]
pub async fn storage_dev_junk(
    storage: State<'_, Storage>,
    drive: String,
) -> Result<Vec<DevJunkItem>, String> {
    let storage = storage.inner().clone();
    blocking(move || storage.with_index(&drive, |index| index.dev_junk(100 * 1024))).await
}

#[tauri::command]
pub async fn storage_junk_list() -> Result<Vec<JunkItem>, String> {
    blocking(|| Ok(super::junk::list())).await
}

#[tauri::command]
pub async fn storage_clean_junk(
    app: AppHandle,
    storage: State<'_, Storage>,
    ids: Vec<String>,
    permanent: bool,
) -> Result<RemoveResult, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        let removal = super::junk::clean(&ids, permanent, &guard(&app))?;
        storage.forget(&removal.removed_paths);
        Ok(removal.result)
    })
    .await
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredPath {
    pub path: String,
    pub size: u64,
    pub files: u64,
}

/// Size and file count for paths the user picked. Does not delete anything.
#[tauri::command]
pub async fn storage_measure(paths: Vec<String>) -> Result<Vec<MeasuredPath>, String> {
    blocking(move || {
        Ok(paths
            .into_iter()
            .map(|path| {
                let (size, files) = super::walk::measure(path.trim());
                MeasuredPath {
                    path,
                    size,
                    files: u64::from(files),
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn storage_remove(
    app: AppHandle,
    storage: State<'_, Storage>,
    paths: Vec<String>,
    permanent: bool,
) -> Result<RemoveResult, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        let measure = |path: &str| {
            storage
                .measured_size(path)
                .unwrap_or_else(|| super::walk::measure(path).0)
        };
        let removal = super::remove::remove(&paths, permanent, &guard(&app), false, measure);
        storage.forget(&removal.removed_paths);
        Ok(removal.result)
    })
    .await
}

#[tauri::command]
pub async fn storage_empty_recycle_bin() -> Result<RemoveResult, String> {
    blocking(super::remove::empty_recycle_bin).await
}

#[tauri::command]
pub async fn storage_dupes_start(
    app: AppHandle,
    storage: State<'_, Storage>,
    drive: String,
    min_size: u64,
) -> Result<DupesProgress, String> {
    let storage = storage.inner().clone();
    blocking(move || {
        let drive = super::normalize_drive(&drive)?;
        let candidates =
            storage.with_index(&drive, |index| index.duplicate_candidates(min_size.max(1)))?;
        storage.dupes().start(app, drive, min_size, candidates)
    })
    .await
}

#[tauri::command]
pub fn storage_dupes_cancel(storage: State<'_, Storage>) {
    storage.dupes().cancel();
}

#[tauri::command]
pub fn storage_dupes_result(storage: State<'_, Storage>) -> DupesStatus {
    storage.dupes().status()
}

#[tauri::command]
pub async fn storage_apps(storage: State<'_, Storage>) -> Result<Vec<InstalledApp>, String> {
    let storage = storage.inner().clone();
    blocking(move || Ok(super::apps::list(|path| storage.measured_size(path)))).await
}

#[tauri::command]
pub async fn storage_uninstall(id: String) -> Result<String, String> {
    blocking(move || super::apps::uninstall(&id)).await
}
