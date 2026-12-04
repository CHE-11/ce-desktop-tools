//! Recycle Bin: lists deleted items by reading the `$I` metadata files in each
//! drive's `$Recycle.Bin` directly, which is far faster than the Shell view.
//! Items can be put back where they came from or shredded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::shred::{ShredResult, emit_progress, exclusive, shred};
use crate::storage::remove::{RemoveFailure, describe};

const BIN_FOLDER: &str = "$Recycle.Bin";
/// Seconds between 1601-01-01 and 1970-01-01.
const FILETIME_EPOCH: u64 = 11_644_473_600;
/// Version 1 `$I` files hold the path in a fixed `MAX_PATH` field.
const V1_PATH_UNITS: usize = 260;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleItem {
    /// The full path of the `$R` file or folder that holds the data.
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub folder: bool,
    pub size: u64,
    /// Unix seconds.
    pub deleted_at: u64,
    /// Like `C:`.
    pub drive: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleListing {
    pub items: Vec<RecycleItem>,
    pub total_size: u64,
    /// Drives whose bin could not be read.
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleShredRequest {
    pub ids: Vec<String>,
    pub passes: u8,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleRestoreResult {
    pub restored: u32,
    pub restored_ids: Vec<String>,
    pub failed: Vec<RemoveFailure>,
    pub failed_count: u32,
}

impl RecycleRestoreResult {
    fn fail(&mut self, path: &str, reason: impl Into<String>) {
        self.failed_count += 1;
        self.failed.push(RemoveFailure {
            path: path.to_string(),
            reason: reason.into(),
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Info {
    size: u64,
    deleted_at: u64,
    original_path: String,
}

fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    let slice = bytes.get(at..at + 8)?;
    Some(u64::from_le_bytes(slice.try_into().ok()?))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Reads a `$I` file. Version 1 has a fixed 260-character path, version 2 a
/// length and then the path.
fn parse_info(bytes: &[u8]) -> Option<Info> {
    let version = read_u64(bytes, 0)?;
    let size = read_u64(bytes, 8)?;
    let filetime = read_u64(bytes, 16)?;
    let original_path = match version {
        1 => utf16(bytes.get(24..24 + V1_PATH_UNITS * 2)?),
        2 => {
            let units = read_u32(bytes, 24)? as usize;
            utf16(bytes.get(28..28 + units.checked_mul(2)?)?)
        }
        _ => return None,
    };
    if original_path.is_empty() {
        return None;
    }
    Some(Info {
        size,
        deleted_at: (filetime / 10_000_000).saturating_sub(FILETIME_EPOCH),
        original_path,
    })
}

fn base_name(path: &str) -> String {
    path.trim_end_matches('\\')
        .rsplit('\\')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
        .to_string()
}

/// The `$I` file that goes with a `$R` path, when `id` is a `$R` entry directly
/// inside `<drive>\$Recycle.Bin\<SID>\` and the SID is `sid` (when known).
fn info_path_for(id: &str, sid: Option<&str>) -> Option<PathBuf> {
    let path = Path::new(id.trim());
    let name = path.file_name()?.to_str()?;
    let rest = name
        .strip_prefix("$R")
        .or_else(|| name.strip_prefix("$r"))?;
    if rest.is_empty() {
        return None;
    }
    let user = path.parent()?;
    let user_name = user.file_name()?.to_str()?;
    if !user_name.starts_with("S-") || sid.is_some_and(|sid| !user_name.eq_ignore_ascii_case(sid)) {
        return None;
    }
    let bin = user.parent()?;
    if !bin.file_name()?.to_str()?.eq_ignore_ascii_case(BIN_FOLDER) {
        return None;
    }
    let root = bin.parent()?.to_str()?;
    let bytes = root.as_bytes();
    let is_root =
        bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    is_root.then(|| user.join(format!("$I{rest}")))
}

/// The bin folders of the current user, one per drive.
fn user_bins(sid: Option<&str>) -> Vec<(String, Result<Vec<PathBuf>, String>)> {
    crate::storage::drive_roots()
        .into_iter()
        .map(|root| {
            let drive = root.to_string_lossy().trim_end_matches('\\').to_string();
            let bin = root.join(BIN_FOLDER);
            let folders = match sid {
                Some(sid) => Ok(vec![bin.join(sid)]),
                None => match std::fs::read_dir(&bin) {
                    Ok(entries) => Ok(entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| {
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .is_some_and(|name| name.starts_with("S-"))
                        })
                        .collect()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
                    Err(error) => Err(describe(&error)),
                },
            };
            (drive, folders)
        })
        .collect()
}

fn read_folder(drive: &str, folder: &Path) -> Result<Vec<RecycleItem>, String> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(describe(&error)),
    };
    // The listing already carries each entry's type on Windows, so pairing
    // `$I` with `$R` here costs no extra file system calls.
    let mut records = Vec::new();
    let mut data: HashMap<String, bool> = HashMap::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if let Some(rest) = name.strip_prefix("$I").filter(|rest| !rest.is_empty()) {
            records.push((entry.path(), rest.to_string()));
        } else if let Some(rest) = name.strip_prefix("$R").filter(|rest| !rest.is_empty()) {
            let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            data.insert(rest.to_string(), folder);
        }
    }
    Ok(records
        .par_iter()
        .filter_map(|(record, rest)| {
            let is_folder = *data.get(rest)?;
            let info = parse_info(&std::fs::read(record).ok()?)?;
            Some(RecycleItem {
                id: folder
                    .join(format!("$R{rest}"))
                    .to_string_lossy()
                    .into_owned(),
                name: base_name(&info.original_path),
                original_path: info.original_path,
                folder: is_folder,
                size: info.size,
                deleted_at: info.deleted_at,
                drive: drive.to_string(),
            })
        })
        .collect())
}

pub fn list() -> RecycleListing {
    let sid = current_user_sid();
    let bins = user_bins(sid.as_deref());
    let results: Vec<(String, Result<Vec<RecycleItem>, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = bins
            .into_iter()
            .map(|(drive, folders)| {
                scope.spawn(move || {
                    let items = folders.and_then(|folders| {
                        let mut items = Vec::new();
                        for folder in folders {
                            items.extend(read_folder(&drive, &folder)?);
                        }
                        Ok(items)
                    });
                    (drive, items)
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });

    let mut listing = RecycleListing::default();
    for (drive, items) in results {
        match items {
            Ok(items) => listing.items.extend(items),
            Err(reason) => listing.errors.push(format!("{drive}: {reason}")),
        }
    }
    listing
        .items
        .sort_by(|left, right| right.deleted_at.cmp(&left.deleted_at));
    listing.total_size = listing.items.iter().map(|item| item.size).sum();
    listing
}

fn shred_items(
    ids: &[String],
    passes: u8,
    guard: &crate::storage::remove::Guard,
    cancel: &AtomicBool,
    app: &AppHandle,
) -> ShredResult {
    let sid = current_user_sid();
    let mut targets = Vec::new();
    let mut refused = Vec::new();
    for id in ids {
        match info_path_for(id, sid.as_deref()) {
            Some(info) => targets.push((id.clone(), info)),
            None => refused.push(RemoveFailure {
                path: id.clone(),
                reason: "It is not an item in your Recycle Bin.".into(),
            }),
        }
    }
    let paths: Vec<String> = targets.iter().map(|(id, _)| id.clone()).collect();
    let mut result = shred(&paths, passes, guard, cancel, |progress| {
        emit_progress(app, progress)
    });

    // The `$I` file still names the original path, so it goes too, even after a cancel.
    let infos: Vec<String> = targets
        .iter()
        .filter(|(id, _)| result.removed_paths.contains(id))
        .map(|(_, info)| info.to_string_lossy().into_owned())
        .collect();
    if !infos.is_empty() {
        let keep_going = AtomicBool::new(false);
        let cleanup = shred(&infos, passes, guard, &keep_going, |_| {});
        result.failed_count += cleanup.failed_count;
        result.failed.extend(cleanup.failed);
    }
    result.failed_count += refused.len() as u32;
    result.failed.extend(refused);

    let folders: Vec<PathBuf> = targets
        .iter()
        .filter_map(|(_, info)| info.parent().map(Path::to_path_buf))
        .collect();
    notify_changed(&folders);
    result
}

pub fn restore(ids: &[String]) -> RecycleRestoreResult {
    let sid = current_user_sid();
    let mut result = RecycleRestoreResult::default();
    let mut folders = Vec::new();
    for id in ids {
        let Some(info_path) = info_path_for(id, sid.as_deref()) else {
            result.fail(id, "It is not an item in your Recycle Bin.");
            continue;
        };
        let Some(info) = std::fs::read(&info_path)
            .ok()
            .and_then(|bytes| parse_info(&bytes))
        else {
            result.fail(id, "Its Recycle Bin record could not be read.");
            continue;
        };
        let target = PathBuf::from(&info.original_path);
        if std::fs::symlink_metadata(&target).is_ok() {
            result.fail(
                &info.original_path,
                "Something already has that name, so it was left in the Recycle Bin.",
            );
            continue;
        }
        if let Some(parent) = target.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                result.fail(&info.original_path, describe(&error));
                continue;
            }
        }
        match std::fs::rename(id, &target) {
            Ok(()) => {
                let _ = std::fs::remove_file(&info_path);
                result.restored += 1;
                result.restored_ids.push(id.clone());
                if let Some(parent) = info_path.parent() {
                    folders.push(parent.to_path_buf());
                }
                if let Some(parent) = target.parent() {
                    folders.push(parent.to_path_buf());
                }
            }
            Err(error) => result.fail(&info.original_path, describe(&error)),
        }
    }
    notify_changed(&folders);
    result
}

/// Tells Explorer the folders changed, so an open Recycle Bin window refreshes.
#[cfg(windows)]
fn notify_changed(folders: &[PathBuf]) {
    use windows::Win32::UI::Shell::{SHCNE_UPDATEDIR, SHCNF_PATHW, SHChangeNotify};

    let mut seen: Vec<String> = Vec::new();
    for folder in folders {
        let text = folder.to_string_lossy().into_owned();
        if seen.iter().any(|done| done.eq_ignore_ascii_case(&text)) {
            continue;
        }
        let wide = crate::storage::wide(&text);
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEDIR,
                SHCNF_PATHW,
                Some(wide.as_ptr().cast()),
                None,
            );
        }
        seen.push(text);
    }
}

#[cfg(not(windows))]
fn notify_changed(_folders: &[PathBuf]) {}

/// Like `S-1-5-21-...`. The bin keeps one folder per user, named by SID.
#[cfg(windows)]
fn current_user_sid() -> Option<String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::PWSTR;

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        let mut buffer = vec![0u8; needed as usize];
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        );
        let _ = CloseHandle(token);
        read.ok()?;
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

#[cfg(not(windows))]
fn current_user_sid() -> Option<String> {
    None
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn recycle_bin_list() -> Result<RecycleListing, String> {
    blocking(|| Ok(list())).await
}

#[tauri::command]
pub async fn recycle_bin_shred(
    app: AppHandle,
    request: RecycleShredRequest,
) -> Result<ShredResult, String> {
    blocking(move || {
        exclusive(&app, |cancel, guard| {
            shred_items(&request.ids, request.passes, guard, cancel, &app)
        })
    })
    .await
}

#[tauri::command]
pub async fn recycle_bin_restore(ids: Vec<String>) -> Result<RecycleRestoreResult, String> {
    blocking(move || Ok(restore(&ids))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(version: u64, size: u64, filetime: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(version.to_le_bytes());
        bytes.extend(size.to_le_bytes());
        bytes.extend(filetime.to_le_bytes());
        bytes
    }

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    /// 2024-01-01 00:00:00 UTC.
    const FILETIME: u64 = (1_704_067_200 + FILETIME_EPOCH) * 10_000_000;

    #[test]
    fn version_2_records_are_read() {
        let path = r"C:\Users\me\Documents\report final.docx";
        let mut bytes = header(2, 12_345, FILETIME);
        bytes.extend((path.encode_utf16().count() as u32 + 1).to_le_bytes());
        bytes.extend(wide(path));
        let info = parse_info(&bytes).unwrap();
        assert_eq!(info.size, 12_345);
        assert_eq!(info.deleted_at, 1_704_067_200);
        assert_eq!(info.original_path, path);
    }

    #[test]
    fn version_1_records_are_read() {
        let path = r"D:\old\notes.txt";
        let mut bytes = header(1, 7, FILETIME);
        let mut field = wide(path);
        field.resize(V1_PATH_UNITS * 2, 0);
        bytes.extend(field);
        let info = parse_info(&bytes).unwrap();
        assert_eq!(info.original_path, path);
        assert_eq!(info.size, 7);
    }

    #[test]
    fn broken_records_are_skipped() {
        assert_eq!(parse_info(&[]), None);
        assert_eq!(parse_info(&header(2, 1, FILETIME)), None);
        let mut long = header(2, 1, FILETIME);
        long.extend(500u32.to_le_bytes());
        long.extend(wide("C:\\a"));
        assert_eq!(parse_info(&long), None);
        assert_eq!(parse_info(&header(9, 1, FILETIME)), None);
    }

    #[test]
    fn only_bin_items_are_accepted() {
        let sid = "S-1-5-21-1-2-3-1001";
        let id = format!(r"C:\$Recycle.Bin\{sid}\$RAB12CD.txt");
        assert_eq!(
            info_path_for(&id, Some(sid)),
            Some(PathBuf::from(format!(
                r"C:\$Recycle.Bin\{sid}\$IAB12CD.txt"
            )))
        );
        assert!(info_path_for(&id, None).is_some());
        for bad in [
            r"C:\$Recycle.Bin\S-1-5-21-9-9-9-500\$RAB12CD.txt".to_string(),
            format!(r"C:\$Recycle.Bin\{sid}\$IAB12CD.txt"),
            format!(r"C:\$Recycle.Bin\{sid}\$R"),
            format!(r"C:\$Recycle.Bin\{sid}\$RAB12CD\inner.txt"),
            format!(r"C:\Users\me\{sid}\$RAB12CD.txt"),
            format!(r"C:\nested\$Recycle.Bin\{sid}\$RAB12CD.txt"),
            r"C:\Users\me\Documents\secret.txt".to_string(),
        ] {
            assert_eq!(
                info_path_for(&bad, Some(sid)),
                None,
                "{bad} should be refused"
            );
        }
    }

    #[test]
    fn names_come_from_the_original_path() {
        assert_eq!(base_name(r"C:\a\b\file.txt"), "file.txt");
        assert_eq!(base_name(r"C:\a\folder\"), "folder");
    }
}
