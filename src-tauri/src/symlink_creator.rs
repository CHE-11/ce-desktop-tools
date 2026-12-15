//! Symbolic link, directory junction, and hard link manager (inspired by SymlinkCreator).
//!
//! Supports File Symlinks, Directory Symlinks, NTFS Directory Junctions, and
//! NTFS Hard Links, plus relative symlinks, Developer Mode detection, path
//! inspection, recursive link scanning, and safe link-only deletion.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    FileSymlink,
    DirSymlink,
    Junction,
    HardLink,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymlinkEnvStatus {
    pub is_admin: bool,
    pub developer_mode: bool,
    pub can_create_symlinks: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLinkRequest {
    pub kind: LinkKind,
    pub link_path: String,
    pub target_path: String,
    pub relative: bool,
    pub overwrite_link: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLinkResult {
    pub history_warning: Option<String>,
    pub link_path: String,
    pub target_path: String,
    pub stored_target: String,
    pub kind: LinkKind,
    pub mklink_command: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    computer_name: String,
    created_at: u64,
    kind: LinkKind,
    link_path: String,
    target_path: String,
    relative: bool,
}

fn history_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    let folder = crate::app_settings::settings_folder(app)?;
    let root = if folder.is_empty() {
        app.path().app_data_dir().map_err(|e| e.to_string())?
    } else {
        PathBuf::from(folder)
    };
    Ok(root.join("symlink-history"))
}

static HISTORY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn append_history(dir: &Path, entry: &HistoryEntry) -> Result<(), String> {
    use std::io::Write;
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Separate logs keep synced PCs from rewriting each other's records.
    let name = entry.computer_name.replace(['/', '\\', ':'], "_");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("links-{name}.jsonl")))
        .map_err(|e| e.to_string())?;
    let mut line = serde_json::to_vec(entry).map_err(|e| e.to_string())?;
    line.push(b'\n');
    file.write_all(&line).map_err(|e| e.to_string())
}

pub fn history(app: &tauri::AppHandle) -> Result<Vec<HistoryEntry>, String> {
    read_history(&history_dir(app)?)
}

fn read_history(dir: &Path) -> Result<Vec<HistoryEntry>, String> {
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut entries = Vec::<HistoryEntry>::new();
    for file in files {
        let path = file.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        entries.extend(data.lines().filter_map(|line| serde_json::from_str::<HistoryEntry>(line).ok()));
    }
    entries.sort_by_key(|entry| entry.created_at);
    entries.reverse();
    Ok(entries)
}

pub fn create_and_log(
    app: &tauri::AppHandle,
    request: CreateLinkRequest,
) -> Result<CreateLinkResult, String> {
    let relative = request.relative;
    let mut result = create_link(request)?;
    let entry = HistoryEntry {
        computer_name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Unknown PC".into()),
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        kind: result.kind,
        link_path: result.link_path.clone(),
        target_path: result.target_path.clone(),
        relative,
    };
    result.history_warning = history_dir(app).and_then(|dir| append_history(&dir, &entry)).err();
    Ok(result)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectLinkResult {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub is_reparse_point: bool,
    pub link_kind: Option<LinkKind>,
    pub target: Option<String>,
    pub target_exists: Option<bool>,
    pub hard_link_count: u32,
    pub volume: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedLink {
    pub path: String,
    pub name: String,
    pub kind: LinkKind,
    pub target: String,
    pub target_exists: bool,
}

pub fn env_status() -> SymlinkEnvStatus {
    let is_admin = crate::storage::is_admin();
    let developer_mode = is_developer_mode_enabled();
    SymlinkEnvStatus {
        is_admin,
        developer_mode,
        can_create_symlinks: is_admin || developer_mode,
    }
}

pub fn open_developer_settings() -> Result<(), String> {
    imp::open_developer_settings()
}

pub fn create_link(request: CreateLinkRequest) -> Result<CreateLinkResult, String> {
    imp::create_link(request)
}

pub fn inspect_path(path: &str) -> Result<InspectLinkResult, String> {
    imp::inspect_path(path)
}

pub fn scan_folder(folder: &str, max_depth: u32) -> Result<Vec<ScannedLink>, String> {
    imp::scan_folder(folder, max_depth)
}

pub fn delete_link(path: &str) -> Result<(), String> {
    imp::delete_link(path)
}

pub fn mklink_preview(kind: LinkKind, link_path: &str, target_path: &str) -> String {
    let flag = match kind {
        LinkKind::FileSymlink => "",
        LinkKind::DirSymlink => " /D",
        LinkKind::Junction => " /J",
        LinkKind::HardLink => " /H",
    };
    let link = if link_path.trim().is_empty() {
        "<link_path>"
    } else {
        link_path.trim()
    };
    let target = if target_path.trim().is_empty() {
        "<target_path>"
    } else {
        target_path.trim()
    };
    format!("mklink{flag} \"{link}\" \"{target}\"")
}

/// Computes a relative path from `link_parent` to `target` if both share the
/// same drive/prefix. Returns `None` across different drives or relative inputs.
pub fn compute_relative_path(link_parent: &Path, target: &Path) -> Option<PathBuf> {
    let from: Vec<Component<'_>> = link_parent.components().collect();
    let to: Vec<Component<'_>> = target.components().collect();

    let (from_prefix, to_prefix) = match (from.first(), to.first()) {
        (Some(Component::Prefix(a)), Some(Component::Prefix(b))) => (
            a.as_os_str().to_string_lossy().to_ascii_lowercase(),
            b.as_os_str().to_string_lossy().to_ascii_lowercase(),
        ),
        (Some(Component::RootDir), Some(Component::RootDir)) => (String::new(), String::new()),
        _ => return None,
    };
    if from_prefix != to_prefix {
        return None;
    }

    let mut common = 0usize;
    while common < from.len() && common < to.len() {
        let eq = match (&from[common], &to[common]) {
            (Component::Normal(a), Component::Normal(b)) => a
                .to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy()),
            (a, b) => a == b,
        };
        if !eq {
            break;
        }
        common += 1;
    }

    if common == 0 {
        return None;
    }

    let mut out = PathBuf::new();
    for comp in &from[common..] {
        if matches!(comp, Component::Normal(_)) {
            out.push("..");
        }
    }
    for comp in &to[common..] {
        out.push(comp.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    Some(out)
}

pub(crate) fn strip_verbatims(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{unc}")
    } else if let Some(rest) = raw.strip_prefix("\\\\?\\") {
        rest.to_string()
    } else {
        raw.into_owned()
    }
}

pub(crate) fn volume_of(path: &str) -> String {
    let trimmed = path.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return format!("{}:", (bytes[0] as char).to_ascii_uppercase());
    }
    if let Some(rest) = trimmed.strip_prefix("\\\\") {
        if let Some((server, tail)) = rest.split_once('\\') {
            if let Some(share) = tail.split('\\').next() {
                if !server.is_empty() && !share.is_empty() {
                    return format!("\\\\{server}\\{share}");
                }
            }
        }
    }
    String::new()
}

#[cfg(windows)]
fn is_developer_mode_enabled() -> bool {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};

    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .ok()
        .and_then(|key| {
            key.get_value::<u32, _>("AllowDevelopmentWithoutDevLicense")
                .ok()
        })
        .is_some_and(|val| val == 1)
}

#[cfg(not(windows))]
fn is_developer_mode_enabled() -> bool {
    false
}

#[cfg(not(windows))]
mod imp {
    use super::{CreateLinkRequest, CreateLinkResult, InspectLinkResult, ScannedLink};

    pub fn open_developer_settings() -> Result<(), String> {
        Err("Symlink Creator only works on Windows.".into())
    }

    pub fn create_link(_request: CreateLinkRequest) -> Result<CreateLinkResult, String> {
        Err("Symlink Creator only works on Windows.".into())
    }

    pub fn inspect_path(_path: &str) -> Result<InspectLinkResult, String> {
        Err("Symlink Creator only works on Windows.".into())
    }

    pub fn scan_folder(_folder: &str, _max_depth: u32) -> Result<Vec<ScannedLink>, String> {
        Err("Symlink Creator only works on Windows.".into())
    }

    pub fn delete_link(_path: &str) -> Result<(), String> {
        Err("Symlink Creator only works on Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, CreateHardLinkW, CreateSymbolicLinkW, DeleteFileW,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FindClose, FindFirstFileW, GetFileInformationByHandle,
        OPEN_EXISTING, RemoveDirectoryW, SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE,
        SYMBOLIC_LINK_FLAG_DIRECTORY, SYMBOLIC_LINK_FLAGS, WIN32_FIND_DATAW,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};

    use super::{
        CreateLinkRequest, CreateLinkResult, InspectLinkResult, LinkKind, ScannedLink,
        compute_relative_path, mklink_preview, strip_verbatims, volume_of,
    };

    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const MAX_SCAN_RESULTS: usize = 2000;

    fn wide_null(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn path_wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    pub fn open_developer_settings() -> Result<(), String> {
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("ms-settings:developers"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (code.0 as isize) <= 32 {
            return Err(format!(
                "Couldn't open Windows Developer Settings (code {}).",
                code.0 as isize
            ));
        }
        Ok(())
    }

    pub fn create_link(request: CreateLinkRequest) -> Result<CreateLinkResult, String> {
        let link_str = request.link_path.trim().to_string();
        let target_str = request.target_path.trim().to_string();
        if link_str.is_empty() {
            return Err("Enter a destination path for the new link.".into());
        }
        if target_str.is_empty() {
            return Err("Select or enter a target file or folder.".into());
        }

        let link_path = PathBuf::from(&link_str);
        let target_path = PathBuf::from(&target_str);

        let Some(link_parent) = link_path.parent().filter(|p| !p.as_os_str().is_empty()) else {
            return Err("The link path must include a parent folder.".into());
        };
        if !link_parent.is_dir() {
            return Err(format!(
                "The destination folder does not exist: {}",
                link_parent.display()
            ));
        }
        if link_path.file_name().is_none_or(|name| name.is_empty()) {
            return Err("Enter a file or folder name for the link.".into());
        }

        let target_meta = std::fs::symlink_metadata(&target_path)
            .map_err(|_| format!("The target does not exist: {}", target_path.display()))?;

        match request.kind {
            LinkKind::FileSymlink | LinkKind::HardLink => {
                if target_meta.is_dir() {
                    return Err(
                        "The selected target is a folder. Choose Directory Symlink or Directory Junction."
                            .into(),
                    );
                }
            }
            LinkKind::DirSymlink | LinkKind::Junction => {
                if !target_meta.is_dir() {
                    return Err(
                        "The selected target is a file. Choose File Symlink or Hard Link.".into(),
                    );
                }
            }
        }

        if request.kind == LinkKind::HardLink {
            let link_vol = volume_of(&link_str);
            let target_vol = volume_of(&target_str);
            if link_vol.is_empty() || !link_vol.eq_ignore_ascii_case(&target_vol) {
                return Err(
                    "Hard links only work between paths on the same NTFS volume (same drive letter). Use a File Symlink across drives."
                        .into(),
                );
            }
        }

        if let Ok(existing_meta) = std::fs::symlink_metadata(&link_path) {
            let is_reparse = existing_meta.file_type().is_symlink()
                || inspect_path(&link_str)
                    .map(|info| info.is_reparse_point)
                    .unwrap_or(false);
            if request.overwrite_link && is_reparse {
                delete_link(&link_str)?;
            } else if is_reparse {
                return Err(format!(
                    "A link already exists at {}. Enable \"Replace existing link\" to overwrite it.",
                    link_path.display()
                ));
            } else {
                return Err(format!(
                    "A real file or folder already exists at {}. Choose another link name so existing data is never overwritten.",
                    link_path.display()
                ));
            }
        }

        let abs_target = std::fs::canonicalize(&target_path)
            .map(|p| strip_verbatims(&p))
            .unwrap_or_else(|_| target_str.clone());

        let stored_target = if request.relative
            && matches!(request.kind, LinkKind::FileSymlink | LinkKind::DirSymlink)
        {
            let abs_parent = std::fs::canonicalize(link_parent)
                .map(|p| PathBuf::from(strip_verbatims(&p)))
                .unwrap_or_else(|_| link_parent.to_path_buf());
            compute_relative_path(&abs_parent, Path::new(&abs_target))
                .map(|rel| rel.to_string_lossy().into_owned())
                .unwrap_or_else(|| abs_target.clone())
        } else {
            abs_target.clone()
        };

        match request.kind {
            LinkKind::FileSymlink => create_symlink(&link_path, Path::new(&stored_target), false)?,
            LinkKind::DirSymlink => create_symlink(&link_path, Path::new(&stored_target), true)?,
            LinkKind::Junction => create_junction(&link_path, Path::new(&abs_target))?,
            LinkKind::HardLink => create_hard_link(&link_path, Path::new(&abs_target))?,
        }

        let mklink_command = mklink_preview(request.kind, &link_str, &stored_target);
        Ok(CreateLinkResult {
            history_warning: None,
            link_path: link_str,
            target_path: abs_target,
            stored_target,
            kind: request.kind,
            mklink_command,
        })
    }

    fn create_symlink(link: &Path, target: &Path, is_dir: bool) -> Result<(), String> {
        let link_w = path_wide(link);
        let target_w = path_wide(target);
        let mut flags = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE;
        if is_dir {
            flags |= SYMBOLIC_LINK_FLAG_DIRECTORY;
        }
        let ok = unsafe {
            CreateSymbolicLinkW(
                PCWSTR(link_w.as_ptr()),
                PCWSTR(target_w.as_ptr()),
                SYMBOLIC_LINK_FLAGS(flags.0),
            )
        };
        if ok {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(1314) {
            return Err(
                "Windows refused symlink creation (privilege not held). Turn on Developer Mode in Windows Settings, restart as administrator, or use a Directory Junction / Hard Link."
                    .into(),
            );
        }
        Err(format!("Couldn't create symbolic link: {err}"))
    }

    fn create_hard_link(link: &Path, target: &Path) -> Result<(), String> {
        let link_w = path_wide(link);
        let target_w = path_wide(target);
        unsafe { CreateHardLinkW(PCWSTR(link_w.as_ptr()), PCWSTR(target_w.as_ptr()), None) }
            .map_err(|err| format!("Couldn't create hard link: {err}"))
    }

    fn create_junction(link: &Path, target: &Path) -> Result<(), String> {
        let mut clean_target = strip_verbatims(target);
        if clean_target.starts_with("\\\\") {
            return Err(
                "Directory junctions only support local drive paths, not network UNC paths.".into(),
            );
        }
        if clean_target.len() > 3 && clean_target.ends_with('\\') {
            clean_target.pop();
        }
        let substitute = format!("\\??\\{clean_target}");
        let sub_units: Vec<u16> = substitute.encode_utf16().collect();
        let print_units: Vec<u16> = clean_target.encode_utf16().collect();

        let sub_bytes_len = sub_units.len() * 2;
        let print_bytes_len = print_units.len() * 2;
        let path_buf_len = sub_bytes_len + 2 + print_bytes_len + 2;
        let reparse_data_len = 8 + path_buf_len;

        let mut buffer = Vec::<u8>::with_capacity(8 + reparse_data_len);
        buffer.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        buffer.extend_from_slice(&(reparse_data_len as u16).to_le_bytes());
        buffer.extend_from_slice(&0u16.to_le_bytes());
        buffer.extend_from_slice(&0u16.to_le_bytes()); // SubstituteNameOffset
        buffer.extend_from_slice(&(sub_bytes_len as u16).to_le_bytes());
        buffer.extend_from_slice(&((sub_bytes_len + 2) as u16).to_le_bytes()); // PrintNameOffset
        buffer.extend_from_slice(&(print_bytes_len as u16).to_le_bytes());
        for unit in &sub_units {
            buffer.extend_from_slice(&unit.to_le_bytes());
        }
        buffer.extend_from_slice(&0u16.to_le_bytes());
        for unit in &print_units {
            buffer.extend_from_slice(&unit.to_le_bytes());
        }
        buffer.extend_from_slice(&0u16.to_le_bytes());

        std::fs::create_dir(link)
            .map_err(|err| format!("Couldn't create junction directory: {err}"))?;

        let link_w = path_wide(link);
        let handle = unsafe {
            CreateFileW(
                PCWSTR(link_w.as_ptr()),
                FILE_GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
        };
        let Ok(handle) = handle else {
            let _ = std::fs::remove_dir(link);
            return Err("Couldn't open the new folder to attach the junction point.".into());
        };

        let mut bytes_returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle.0,
                FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr().cast(),
                buffer.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut bytes_returned,
                std::ptr::null_mut(),
            )
        };
        let last_err = if ok == 0 {
            Some(std::io::Error::last_os_error())
        } else {
            None
        };
        unsafe {
            let _ = CloseHandle(handle);
        }
        if let Some(err) = last_err {
            let _ = std::fs::remove_dir(link);
            return Err(format!("Couldn't set directory junction: {err}"));
        }
        Ok(())
    }

    pub fn inspect_path(path_str: &str) -> Result<InspectLinkResult, String> {
        let trimmed = path_str.trim();
        if trimmed.is_empty() {
            return Err("Enter a file or folder path to inspect.".into());
        }
        let path = Path::new(trimmed);
        let volume = volume_of(trimmed);

        let Ok(_meta) = std::fs::symlink_metadata(path) else {
            return Ok(InspectLinkResult {
                path: trimmed.to_string(),
                exists: false,
                is_dir: false,
                is_reparse_point: false,
                link_kind: None,
                target: None,
                target_exists: None,
                hard_link_count: 0,
                volume,
            });
        };

        let (is_dir, is_reparse_point, reparse_tag) = find_attributes(path);
        let mut link_kind = if is_reparse_point {
            match reparse_tag {
                IO_REPARSE_TAG_MOUNT_POINT => Some(LinkKind::Junction),
                IO_REPARSE_TAG_SYMLINK => Some(if is_dir {
                    LinkKind::DirSymlink
                } else {
                    LinkKind::FileSymlink
                }),
                _ => None,
            }
        } else {
            None
        };

        let target = if is_reparse_point {
            std::fs::read_link(path).ok().map(|t| strip_verbatims(&t))
        } else {
            None
        };

        let target_exists = target.as_ref().map(|t| {
            let tp = Path::new(t);
            if tp.is_absolute() {
                tp.exists()
            } else if let Some(parent) = path.parent() {
                parent.join(tp).exists()
            } else {
                tp.exists()
            }
        });

        let hard_link_count = if !is_dir {
            read_hard_link_count(path)
        } else {
            1
        };

        if link_kind.is_none() && !is_dir && hard_link_count > 1 {
            link_kind = Some(LinkKind::HardLink);
        }

        Ok(InspectLinkResult {
            path: trimmed.to_string(),
            exists: true,
            is_dir,
            is_reparse_point,
            link_kind,
            target,
            target_exists,
            hard_link_count,
            volume,
        })
    }

    fn find_attributes(path: &Path) -> (bool, bool, u32) {
        let clean = strip_verbatims(path);
        let trimmed = if clean.len() > 3 {
            clean.trim_end_matches(['\\', '/'])
        } else {
            clean.as_str()
        };
        let wide = wide_null(trimmed);
        let mut data = WIN32_FIND_DATAW::default();
        let handle = unsafe { FindFirstFileW(PCWSTR(wide.as_ptr()), &mut data) };
        if let Ok(h) = handle {
            unsafe {
                let _ = FindClose(h);
            }
            let is_dir = (data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
            let is_reparse = (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
            return (is_dir, is_reparse, data.dwReserved0);
        }
        let is_dir = std::fs::symlink_metadata(path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        (is_dir, false, 0)
    }

    fn read_hard_link_count(path: &Path) -> u32 {
        let wide = path_wide(path);
        let Ok(handle) = (unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }) else {
            return 1;
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let ok = unsafe { GetFileInformationByHandle(handle, &mut info) }.is_ok();
        unsafe {
            let _ = CloseHandle(handle);
        }
        if ok { info.nNumberOfLinks.max(1) } else { 1 }
    }

    pub fn scan_folder(folder: &str, max_depth: u32) -> Result<Vec<ScannedLink>, String> {
        let trimmed = folder.trim();
        if trimmed.is_empty() {
            return Err("Choose a folder to scan.".into());
        }
        let root = PathBuf::from(trimmed);
        if !root.is_dir() {
            return Err(format!("That folder does not exist: {trimmed}"));
        }
        let limit = max_depth.clamp(1, 8);
        let mut results = Vec::new();
        walk_dir(&root, 0, limit, &mut results);
        Ok(results)
    }

    fn walk_dir(dir: &Path, depth: u32, max_depth: u32, out: &mut Vec<ScannedLink>) {
        if depth >= max_depth || out.len() >= MAX_SCAN_RESULTS {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= MAX_SCAN_RESULTS {
                break;
            }
            let path = entry.path();
            let (is_dir, is_reparse, tag) = find_attributes(&path);
            if is_reparse {
                let kind = match tag {
                    IO_REPARSE_TAG_MOUNT_POINT => Some(LinkKind::Junction),
                    IO_REPARSE_TAG_SYMLINK => Some(if is_dir {
                        LinkKind::DirSymlink
                    } else {
                        LinkKind::FileSymlink
                    }),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let target = std::fs::read_link(&path)
                        .map(|t| strip_verbatims(&t))
                        .unwrap_or_default();
                    let target_exists = !target.is_empty() && {
                        let tp = Path::new(&target);
                        if tp.is_absolute() {
                            tp.exists()
                        } else {
                            path.parent().is_some_and(|p| p.join(tp).exists())
                        }
                    };
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    out.push(ScannedLink {
                        path: path.to_string_lossy().into_owned(),
                        name,
                        kind,
                        target,
                        target_exists,
                    });
                }
                // Never recurse into reparse points to prevent cycles.
                continue;
            }
            if is_dir {
                walk_dir(&path, depth + 1, max_depth, out);
            }
        }
    }

    pub fn delete_link(path_str: &str) -> Result<(), String> {
        let info = inspect_path(path_str)?;
        if !info.exists {
            return Err("That path does not exist.".into());
        }
        let is_safe_link = info.is_reparse_point || (!info.is_dir && info.hard_link_count > 1);
        if !is_safe_link {
            return Err(
                "Refusing to delete a normal file or folder. Only symbolic links, junctions, and hard links can be deleted here."
                    .into(),
            );
        }
        let wide = wide_null(&info.path);
        if info.is_dir {
            unsafe { RemoveDirectoryW(PCWSTR(wide.as_ptr())) }
                .map_err(|err| format!("Couldn't remove directory link: {err}"))
        } else {
            unsafe { DeleteFileW(PCWSTR(wide.as_ptr())) }
                .map_err(|err| format!("Couldn't remove file link: {err}"))
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            h_device: *mut c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *const c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{LinkKind, compute_relative_path, mklink_preview};

    #[test]
    fn computes_relative_paths_on_same_drive_only() {
        assert_eq!(
            compute_relative_path(
                Path::new(r"C:\Projects\App"),
                Path::new(r"C:\Projects\Shared\lib")
            ),
            Some(PathBuf::from(r"..\Shared\lib"))
        );
        assert_eq!(
            compute_relative_path(Path::new(r"C:\Projects"), Path::new(r"D:\Shared")),
            None
        );
    }

    #[test]
    fn formats_mklink_commands() {
        assert_eq!(
            mklink_preview(LinkKind::Junction, r"C:\link", r"C:\target"),
            r#"mklink /J "C:\link" "C:\target""#
        );
        assert_eq!(
            mklink_preview(LinkKind::HardLink, r"C:\a.txt", r"C:\b.txt"),
            r#"mklink /H "C:\a.txt" "C:\b.txt""#
        );
    }

    #[cfg(windows)]
    #[test]
    fn creates_inspects_scans_and_safely_deletes_junction_and_hard_link() {
        use super::{CreateLinkRequest, create_link, delete_link, inspect_path, scan_folder};

        let root = std::env::temp_dir().join(format!(
            "ce-desktop-tools-symlink-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let target_dir = root.join("target_dir");
        std::fs::create_dir_all(&target_dir).unwrap();
        let target_file = target_dir.join("keep.txt");
        std::fs::write(&target_file, b"important").unwrap();

        let junction_path = root.join("junction_link");
        let created_junction = create_link(CreateLinkRequest {
            kind: LinkKind::Junction,
            link_path: junction_path.to_string_lossy().into_owned(),
            target_path: target_dir.to_string_lossy().into_owned(),
            relative: false,
            overwrite_link: false,
        })
        .unwrap();
        assert_eq!(created_junction.kind, LinkKind::Junction);

        let inspected = inspect_path(&created_junction.link_path).unwrap();
        assert!(inspected.exists);
        assert!(inspected.is_dir);
        assert!(inspected.is_reparse_point);
        assert_eq!(inspected.link_kind, Some(LinkKind::Junction));
        assert_eq!(inspected.target_exists, Some(true));

        let scanned = scan_folder(&root.to_string_lossy(), 2).unwrap();
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].kind, LinkKind::Junction);

        // Deleting the junction must leave target_dir and keep.txt untouched.
        delete_link(&created_junction.link_path).unwrap();
        assert!(!junction_path.exists());
        assert!(target_file.exists());

        // Refuses to delete a normal non-link directory.
        assert!(delete_link(&target_dir.to_string_lossy()).is_err());

        // Test hard link creation, inspection, and deletion.
        let hard_link_path = root.join("hard_keep.txt");
        create_link(CreateLinkRequest {
            kind: LinkKind::HardLink,
            link_path: hard_link_path.to_string_lossy().into_owned(),
            target_path: target_file.to_string_lossy().into_owned(),
            relative: false,
            overwrite_link: false,
        })
        .unwrap();
        let hard_info = inspect_path(&hard_link_path.to_string_lossy()).unwrap();
        assert_eq!(hard_info.link_kind, Some(LinkKind::HardLink));
        assert!(hard_info.hard_link_count >= 2);
        delete_link(&hard_link_path.to_string_lossy()).unwrap();
        assert!(!hard_link_path.exists());
        assert!(target_file.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
