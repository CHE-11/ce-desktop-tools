//! Sends files to the Recycle Bin or deletes them, after checking each path
//! against folders that must never be removed.

use std::path::Path;

use serde::Serialize;

/// How many failures a result lists. The rest are only counted.
const FAILURE_LIMIT: usize = 200;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    pub removed: u32,
    pub bytes: u64,
    /// The items went to the Recycle Bin, so the space comes back when it is emptied.
    pub recycled: bool,
    pub failed: Vec<RemoveFailure>,
    pub failed_count: u32,
}

impl RemoveResult {
    fn fail(&mut self, path: &str, reason: impl Into<String>) {
        self.failed_count += 1;
        if self.failed.len() < FAILURE_LIMIT {
            self.failed.push(RemoveFailure {
                path: path.to_string(),
                reason: reason.into(),
            });
        }
    }

    pub fn absorb(&mut self, other: RemoveResult) {
        self.removed += other.removed;
        self.bytes += other.bytes;
        self.recycled |= other.recycled;
        self.failed_count += other.failed_count;
        let room = FAILURE_LIMIT.saturating_sub(self.failed.len());
        self.failed.extend(other.failed.into_iter().take(room));
    }
}

pub struct Removal {
    pub result: RemoveResult,
    /// Paths that are gone now, so the scan results can drop them.
    pub removed_paths: Vec<String>,
}

fn normalize(path: &str) -> String {
    let path = path.trim().replace('/', "\\");
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    path.trim_end_matches('\\').to_lowercase()
}

/// Folders that must survive a removal.
pub struct Guard {
    system_root: String,
    /// Removing one of these, or a folder that holds one, is refused.
    protected: Vec<String>,
    /// Nothing inside these is removed either.
    sealed: Vec<String>,
}

impl Guard {
    /// `sealed` is this app's own data, such as the settings folder.
    pub fn new(sealed: &[String], own_files: &[String]) -> Self {
        let env = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let system_root = env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut protected: Vec<String> = [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "PUBLIC",
            "TEMP",
            "OneDrive",
        ]
        .iter()
        .filter_map(|name| env(name))
        .collect();
        if let Some(profile) = env("USERPROFILE") {
            for folder in [
                "Desktop",
                "Documents",
                "Downloads",
                "Pictures",
                "Videos",
                "Music",
                "AppData\\LocalLow",
            ] {
                protected.push(format!("{profile}\\{folder}"));
            }
        }
        protected.extend(own_files.iter().cloned());
        Self::with(system_root, protected, sealed.to_vec())
    }

    pub fn with(system_root: String, mut protected: Vec<String>, sealed: Vec<String>) -> Self {
        protected.push(system_root.clone());
        let clean = |paths: Vec<String>| -> Vec<String> {
            paths
                .iter()
                .map(|path| normalize(path))
                .filter(|path| path.len() > 3)
                .collect()
        };
        Self {
            system_root: normalize(&system_root),
            protected: clean(protected),
            sealed: clean(sealed),
        }
    }

    /// Why `path` may not be removed, or `None` when it may. `allow_system`
    /// lets known cleanup folders inside Windows through.
    pub fn refusal(&self, path: &str, allow_system: bool) -> Option<String> {
        let normalized = normalize(path);
        let bytes = normalized.as_bytes();
        let absolute = (bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\')
            || normalized.starts_with(r"\\");
        if !absolute {
            return Some(format!("{path} is not a full path."));
        }
        if normalized.len() <= 3 {
            return Some(format!("{path} is a whole drive."));
        }
        let holds = |base: &str| base == normalized || base.starts_with(&format!("{normalized}\\"));
        if self
            .protected
            .iter()
            .chain(&self.sealed)
            .any(|base| holds(base))
        {
            return Some(format!(
                "{path} is a Windows, program, or user folder, so it was left alone."
            ));
        }
        if self
            .sealed
            .iter()
            .any(|base| normalized.starts_with(&format!("{base}\\")))
        {
            return Some(format!(
                "{path} belongs to ce-desktop-tools, so it was left alone."
            ));
        }
        if !allow_system && normalized.starts_with(&format!("{}\\", self.system_root)) {
            return Some(format!("{path} is part of Windows, so it was left alone."));
        }
        let at_root = normalized.len() > 3 && !normalized[3..].contains('\\');
        let root_name = &normalized[3.min(normalized.len())..];
        if at_root
            && [
                "pagefile.sys",
                "hiberfil.sys",
                "swapfile.sys",
                "$recycle.bin",
                "system volume information",
                "boot",
                "recovery",
                "bootmgr",
                "efi",
            ]
            .contains(&root_name)
        {
            return Some(format!(
                "{path} is needed to start Windows, so it was left alone."
            ));
        }
        None
    }
}

fn exists(path: &str) -> bool {
    super::walk::stat(path).is_some()
}

/// Removes each path. `size_of` gives the bytes a path holds before it goes.
pub fn remove(
    paths: &[String],
    permanent: bool,
    guard: &Guard,
    allow_system: bool,
    size_of: impl Fn(&str) -> u64 + Sync,
) -> Removal {
    let mut result = RemoveResult {
        recycled: !permanent,
        ..RemoveResult::default()
    };
    let mut removed_paths = Vec::new();
    let mut allowed: Vec<(String, u64)> = Vec::new();
    for path in paths {
        if let Some(reason) = guard.refusal(path, allow_system) {
            result.fail(path, reason);
        } else if !exists(path) {
            removed_paths.push(path.clone());
        } else {
            allowed.push((path.clone(), size_of(path)));
        }
    }

    if permanent {
        for (path, size) in allowed {
            match delete_tree(Path::new(&path)) {
                Ok(()) => {
                    result.removed += 1;
                    result.bytes += size;
                    removed_paths.push(path);
                }
                Err(error) => {
                    if exists(&path) {
                        let left = super::walk::measure(&path).0;
                        result.bytes += size.saturating_sub(left);
                        result.fail(&path, describe(&error));
                    } else {
                        result.removed += 1;
                        result.bytes += size;
                        removed_paths.push(path);
                    }
                }
            }
        }
    } else {
        let targets: Vec<String> = allowed.iter().map(|(path, _)| path.clone()).collect();
        let batch_error = recycle(&targets).err();
        for (path, size) in allowed {
            if exists(&path) {
                result.fail(
                    &path,
                    batch_error.clone().unwrap_or_else(|| {
                        "Windows could not move it to the Recycle Bin. It may be open in a program.".into()
                    }),
                );
            } else {
                result.removed += 1;
                result.bytes += size;
                removed_paths.push(path);
            }
        }
    }
    Removal {
        result,
        removed_paths,
    }
}

pub(crate) fn describe(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(5) => "Access denied. It may need administrator rights.".into(),
        Some(32) | Some(33) => "It is open in another program.".into(),
        _ => error.to_string(),
    }
}

/// Deletes everything it can under `path`, then `path` itself. A junction is
/// removed as a link and the folder it points at is left alone.
fn delete_tree(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    let reparse = is_reparse(&meta);
    if meta.is_dir() && !reparse {
        let mut first_error = None;
        for entry in std::fs::read_dir(path)? {
            match entry {
                Ok(entry) => {
                    if let Err(error) = delete_tree(&entry.path()) {
                        first_error.get_or_insert(error);
                    }
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        retry_writable(path, || std::fs::remove_dir(path))
    } else if meta.is_dir() {
        std::fs::remove_dir(path)
    } else {
        retry_writable(path, || std::fs::remove_file(path))
    }
}

#[cfg(windows)]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn retry_writable(path: &Path, remove: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    match remove() {
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            let meta = std::fs::symlink_metadata(path)?;
            let mut permissions = meta.permissions();
            if permissions.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                std::fs::set_permissions(path, permissions)?;
                remove()
            } else {
                Err(error)
            }
        }
        other => other,
    }
}

#[cfg(windows)]
fn recycle(paths: &[String]) -> Result<(), String> {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_RECYCLEONDELETE,
        FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
    };
    use windows::core::PCWSTR;

    if paths.is_empty() {
        return Ok(());
    }
    crate::processes::with_com(|| unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)
            .map_err(|error| format!("Couldn't reach the Recycle Bin: {error}"))?;
        operation
            .SetOperationFlags(
                FOF_NOCONFIRMATION
                    | FOF_SILENT
                    | FOF_NOERRORUI
                    | FOF_ALLOWUNDO
                    | FOFX_RECYCLEONDELETE,
            )
            .map_err(|error| format!("Couldn't reach the Recycle Bin: {error}"))?;
        let mut queued = 0usize;
        for path in paths {
            let wide = super::wide(path);
            let item: Result<IShellItem, _> =
                SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None);
            if let Ok(item) = item {
                if operation.DeleteItem(&item, None).is_ok() {
                    queued += 1;
                }
            }
        }
        if queued > 0 {
            // Items that fail stay on disk, and the caller checks each one.
            let _ = operation.PerformOperations();
        }
        Ok(())
    })?
}

#[cfg(not(windows))]
fn recycle(_paths: &[String]) -> Result<(), String> {
    Err("The Recycle Bin only works on Windows.".into())
}

/// Bytes and item count in the Recycle Bin on every drive.
#[cfg(windows)]
pub fn recycle_bin_size() -> (u64, u64) {
    use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
    use windows::core::PCWSTR;

    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    if unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.is_err() {
        return (0, 0);
    }
    (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
}

#[cfg(windows)]
pub fn empty_recycle_bin() -> Result<RemoveResult, String> {
    use windows::Win32::UI::Shell::{
        SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW,
    };
    use windows::core::PCWSTR;

    let (bytes, items) = recycle_bin_size();
    if items == 0 {
        return Ok(RemoveResult::default());
    }
    unsafe {
        SHEmptyRecycleBinW(
            None,
            PCWSTR::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    }
    .map_err(|error| format!("Couldn't empty the Recycle Bin: {error}"))?;
    let (left, _) = recycle_bin_size();
    Ok(RemoveResult {
        removed: items as u32,
        bytes: bytes.saturating_sub(left),
        ..RemoveResult::default()
    })
}

#[cfg(not(windows))]
pub fn recycle_bin_size() -> (u64, u64) {
    (0, 0)
}

#[cfg(not(windows))]
pub fn empty_recycle_bin() -> Result<RemoveResult, String> {
    Err("The Recycle Bin only works on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::with(
            r"C:\Windows".into(),
            vec![
                r"C:\Program Files".into(),
                r"C:\Users\me".into(),
                r"C:\Users\me\Documents".into(),
                r"C:\Tools\ce-desktop-tools.exe".into(),
            ],
            vec![r"D:\Sync\settings".into()],
        )
    }

    #[test]
    fn protected_folders_and_their_parents_are_refused() {
        let guard = guard();
        for path in [
            r"C:\",
            "C:",
            r"C:\Users",
            r"c:\users\ME\",
            r"C:\Users\me\Documents",
            r"C:\Program Files",
            r"C:\Windows",
            r"C:\Windows\System32",
            r"C:\pagefile.sys",
            r"C:\$Recycle.Bin",
            r"D:\Sync",
            r"D:\Sync\settings\expansion.json",
            r"C:\Tools",
            r"C:\Tools\ce-desktop-tools.exe",
            "relative\\path",
        ] {
            assert!(
                guard.refusal(path, false).is_some(),
                "{path} should be refused"
            );
        }
    }

    #[test]
    fn ordinary_files_and_known_windows_junk_are_allowed() {
        let guard = guard();
        for path in [
            r"C:\Users\me\Documents\old.iso",
            r"C:\Users\me\project\node_modules",
            r"C:\Program Files\Old App",
            r"D:\Games\big.pak",
            r"C:\Tools\notes.txt",
        ] {
            assert_eq!(guard.refusal(path, false), None, "{path} should be allowed");
        }
        assert!(guard.refusal(r"C:\Windows\Temp\setup.log", false).is_some());
        assert_eq!(guard.refusal(r"C:\Windows\Temp\setup.log", true), None);
    }

    #[test]
    fn a_permanent_delete_removes_a_folder_and_counts_it() {
        let folder = std::env::temp_dir().join(format!("ce-storage-remove-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::write(folder.join("inner").join("a.bin"), vec![0u8; 100]).unwrap();
        let path = folder.to_string_lossy().to_string();
        let removal = remove(&[path.clone()], true, &guard(), false, |_| 100);
        assert_eq!(removal.result.removed, 1);
        assert_eq!(removal.result.bytes, 100);
        assert_eq!(removal.removed_paths, vec![path]);
        assert!(!folder.exists());
    }
}
