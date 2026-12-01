//! Reads every folder on a drive in parallel. Works without administrator
//! rights. Folders Windows will not open are counted and skipped.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::Progress;
use super::exclude::{Exclude, child_path};
use super::tree::{Entry, TreeBuilder};

const ATTR_DIRECTORY: u32 = 0x10;
const ATTR_REPARSE: u32 = 0x400;
/// Compressed, sparse, offline, or cloud placeholder files use less disk than their size.
const ATTR_PARTIAL: u32 = 0x800 | 0x200 | 0x1000 | 0x40000 | 0x400000;

pub struct RawEntry {
    pub name: String,
    pub attributes: u32,
    pub size: u64,
    pub modified: u32,
    pub accessed: u32,
}

impl RawEntry {
    pub fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0
    }

    pub fn is_reparse(&self) -> bool {
        self.attributes & ATTR_REPARSE != 0
    }
}

struct Walk<'a> {
    builder: Mutex<TreeBuilder>,
    progress: &'a Progress,
    exclude: &'a Exclude,
    unreadable: AtomicU32,
    excluded: AtomicU32,
    cluster: u64,
}

pub struct Walked {
    pub builder: TreeBuilder,
    pub unreadable: u32,
    pub excluded: u32,
}

/// Folders and files `exclude` matches are skipped without being opened.
pub fn scan(letter: &str, progress: &Progress, exclude: &Exclude) -> Result<Walked, String> {
    let walk = Walk {
        builder: Mutex::new(TreeBuilder::with_root(letter)),
        progress,
        exclude,
        unreadable: AtomicU32::new(0),
        excluded: AtomicU32::new(0),
        cluster: super::drives::cluster_size(letter).max(1),
    };
    let root = format!("{letter}\\");
    let walk_ref = &walk;
    rayon::scope(|scope| {
        scope.spawn(move |scope| visit(scope, walk_ref, 0, root, String::new()));
    });
    if progress.cancelled() {
        return Err("Scan cancelled.".into());
    }
    Ok(Walked {
        unreadable: walk.unreadable.load(Ordering::Relaxed),
        excluded: walk.excluded.load(Ordering::Relaxed),
        builder: walk
            .builder
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    })
}

/// `relative` is `path` under the drive root with `/` between folders, for exclude rules.
fn visit<'scope>(
    scope: &rayon::Scope<'scope>,
    walk: &'scope Walk<'scope>,
    id: u32,
    path: String,
    relative: String,
) {
    if walk.progress.cancelled() {
        return;
    }
    let Ok(entries) = read_dir(&path) else {
        walk.unreadable.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let filter = !walk.exclude.is_empty();
    let mut folders = Vec::new();
    let mut bytes = 0u64;
    let mut files = 0u64;
    {
        let mut builder = walk
            .builder
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for entry in &entries {
            let is_dir = entry.is_dir();
            let child_relative = if filter {
                let child = child_path(&relative, &entry.name);
                if walk.exclude.excludes(&child, is_dir) {
                    walk.excluded.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                child
            } else {
                String::new()
            };
            let allocated = if is_dir {
                0
            } else if entry.attributes & ATTR_PARTIAL != 0 {
                compressed_size(&join(&path, &entry.name)).unwrap_or(entry.size)
            } else {
                entry.size.div_ceil(walk.cluster) * walk.cluster
            };
            let child = builder.push(
                id,
                Entry {
                    name: &entry.name,
                    is_dir,
                    size: entry.size,
                    allocated,
                    modified: entry.modified,
                    accessed: entry.accessed,
                },
            );
            if is_dir {
                // A junction or symlink points at a folder that is counted where it really lives.
                if !entry.is_reparse() {
                    folders.push((child, join(&path, &entry.name), child_relative));
                }
            } else {
                bytes += entry.size;
                files += 1;
            }
        }
    }
    walk.progress.add(files, bytes);
    if let Ok(mut current) = walk.progress.current.try_lock() {
        current.clone_from(&path);
    }
    for (child, folder, folder_relative) in folders {
        scope.spawn(move |scope| visit(scope, walk, child, folder, folder_relative));
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.ends_with('\\') {
        format!("{folder}{name}")
    } else {
        format!("{folder}\\{name}")
    }
}

/// Paths past 260 characters need the `\\?\` prefix.
fn long_path(path: &str) -> String {
    if path.starts_with(r"\\?\") {
        path.to_string()
    } else if let Some(share) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}")
    } else {
        format!(r"\\?\{path}")
    }
}

#[cfg(windows)]
fn raw_entry(data: &windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW) -> RawEntry {
    RawEntry {
        name: super::from_wide(&data.cFileName),
        attributes: data.dwFileAttributes,
        size: (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow),
        modified: super::filetime_unix(data.ftLastWriteTime),
        accessed: super::filetime_unix(data.ftLastAccessTime),
    }
}

#[cfg(windows)]
pub fn read_dir(path: &str) -> Result<Vec<RawEntry>, String> {
    use windows::Win32::Storage::FileSystem::{
        FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch,
        FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
    };
    use windows::core::PCWSTR;

    let pattern = super::wide(&join(&long_path(path), "*"));
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    }
    .map_err(|error| format!("Couldn't open {path}: {error}"))?;
    let mut entries = Vec::new();
    loop {
        let entry = raw_entry(&data);
        if entry.name != "." && entry.name != ".." {
            entries.push(entry);
        }
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            break;
        }
    }
    let _ = unsafe { FindClose(handle) };
    Ok(entries)
}

/// Size and dates of one file or folder, including files Windows keeps open such as `pagefile.sys`.
#[cfg(windows)]
pub fn stat(path: &str) -> Option<RawEntry> {
    use windows::Win32::Storage::FileSystem::{
        FIND_FIRST_EX_FLAGS, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW,
        WIN32_FIND_DATAW,
    };
    use windows::core::PCWSTR;

    let target = super::wide(&long_path(path.trim_end_matches('\\')));
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(target.as_ptr()),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
    }
    .ok()?;
    let _ = unsafe { FindClose(handle) };
    Some(raw_entry(&data))
}

#[cfg(windows)]
fn compressed_size(path: &str) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    use windows::core::PCWSTR;

    const INVALID: u32 = u32::MAX;
    let wide = super::wide(&long_path(path));
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(wide.as_ptr()), Some(&mut high)) };
    if low == INVALID && high == 0 {
        return None;
    }
    Some((u64::from(high) << 32) | u64::from(low))
}

/// Total size and file count under a path, read on the calling thread.
pub fn measure(path: &str) -> (u64, u32) {
    let Some(entry) = stat(path) else {
        return (0, 0);
    };
    if !entry.is_dir() {
        return (entry.size, 1);
    }
    let mut size = 0u64;
    let mut files = 0u32;
    let mut stack = vec![path.trim_end_matches('\\').to_string()];
    while let Some(folder) = stack.pop() {
        let Ok(entries) = read_dir(&folder) else {
            continue;
        };
        for entry in entries {
            if entry.is_dir() {
                if !entry.is_reparse() {
                    stack.push(join(&folder, &entry.name));
                }
            } else {
                size += entry.size;
                files += 1;
            }
        }
    }
    (size, files)
}

#[cfg(not(windows))]
pub fn read_dir(_path: &str) -> Result<Vec<RawEntry>, String> {
    Err("Storage Optimizer only works on Windows.".into())
}

#[cfg(not(windows))]
pub fn stat(_path: &str) -> Option<RawEntry> {
    None
}

#[cfg(not(windows))]
fn compressed_size(_path: &str) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::{join, long_path};

    #[test]
    fn paths_join_and_get_the_long_prefix() {
        assert_eq!(join(r"C:\", "Users"), r"C:\Users");
        assert_eq!(join(r"C:\Users", "me"), r"C:\Users\me");
        assert_eq!(long_path(r"C:\Users"), r"\\?\C:\Users");
        assert_eq!(long_path(r"\\server\share"), r"\\?\UNC\server\share");
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_measures_its_files() {
        let folder =
            std::env::temp_dir().join(format!("ce-storage-measure-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::write(folder.join("a.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(folder.join("inner").join("b.bin"), vec![0u8; 24]).unwrap();
        let (size, files) = super::measure(&folder.to_string_lossy());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((size, files), (1024, 2));
    }
}
