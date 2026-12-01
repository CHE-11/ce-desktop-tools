//! Drives the user can scan.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    /// Like `C:`.
    pub letter: String,
    pub label: String,
    pub file_system: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
    /// NTFS drives can be read straight from the Master File Table when the app runs as administrator.
    pub ntfs: bool,
}

#[cfg(windows)]
pub fn list() -> Vec<DriveInfo> {
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    use windows::core::PCWSTR;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = format!("{}:", (b'A' + index as u8) as char);
        let root = super::wide(&format!("{letter}\\"));
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
            continue;
        }
        let mut free = 0u64;
        let mut total = 0u64;
        let read = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(root.as_ptr()),
                Some(&mut free),
                Some(&mut total),
                None,
            )
        };
        if read.is_err() || total == 0 {
            continue;
        }
        let (label, file_system) = volume_names(&letter);
        drives.push(DriveInfo {
            ntfs: file_system.eq_ignore_ascii_case("NTFS"),
            letter,
            label,
            file_system,
            total,
            free,
            removable: kind == DRIVE_REMOVABLE,
        });
    }
    drives
}

#[cfg(windows)]
fn volume_names(letter: &str) -> (String, String) {
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;
    use windows::core::PCWSTR;

    let root = super::wide(&format!("{letter}\\"));
    let mut label = [0u16; 261];
    let mut file_system = [0u16; 261];
    let read = unsafe {
        GetVolumeInformationW(
            PCWSTR(root.as_ptr()),
            Some(&mut label),
            None,
            None,
            None,
            Some(&mut file_system),
        )
    };
    if read.is_err() {
        return (String::new(), String::new());
    }
    (super::from_wide(&label), super::from_wide(&file_system))
}

/// Bytes per cluster, which is the smallest amount of disk a non-empty file uses.
#[cfg(windows)]
pub fn cluster_size(letter: &str) -> u64 {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceW;
    use windows::core::PCWSTR;

    let root = super::wide(&format!("{letter}\\"));
    let mut sectors = 0u32;
    let mut bytes = 0u32;
    let read = unsafe {
        GetDiskFreeSpaceW(
            PCWSTR(root.as_ptr()),
            Some(&mut sectors),
            Some(&mut bytes),
            None,
            None,
        )
    };
    if read.is_ok() && sectors > 0 && bytes > 0 {
        u64::from(sectors) * u64::from(bytes)
    } else {
        4096
    }
}

pub fn file_system(letter: &str) -> String {
    list()
        .into_iter()
        .find(|drive| drive.letter.eq_ignore_ascii_case(letter))
        .map(|drive| drive.file_system)
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn list() -> Vec<DriveInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn cluster_size(_letter: &str) -> u64 {
    4096
}
