//! Finds files with the same contents. Files are grouped by size, then by a
//! hash of their first and last 64 KB, and only files that still match are
//! read in full. Hard links to one file are not reported as copies.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::lock;
use super::tree::Candidate;

const SAMPLE: u64 = 64 * 1024;
const GROUP_LIMIT: usize = 2000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub modified: u32,
    pub accessed: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub id: String,
    pub size: u64,
    pub files: Vec<DuplicateFile>,
    /// Space freed by keeping one copy.
    pub wasted: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupesProgress {
    pub drive: String,
    pub running: bool,
    /// `quick`, `full`, or `done`.
    pub stage: String,
    pub done: u64,
    pub total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupesResult {
    pub drive: String,
    pub min_size: u64,
    pub groups: Vec<DuplicateGroup>,
    pub wasted_bytes: u64,
    pub files_compared: u64,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupesStatus {
    pub progress: Option<DupesProgress>,
    pub result: Option<DupesResult>,
}

struct Job {
    drive: String,
    cancel: AtomicBool,
    finished: AtomicBool,
    stage: Mutex<&'static str>,
    done: AtomicU64,
    total: AtomicU64,
    bytes_done: AtomicU64,
    bytes_total: AtomicU64,
    error: Mutex<Option<String>>,
}

impl Job {
    fn view(&self) -> DupesProgress {
        DupesProgress {
            drive: self.drive.clone(),
            running: !self.finished.load(Ordering::Relaxed),
            stage: (*lock(&self.stage)).into(),
            done: self.done.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
            bytes_done: self.bytes_done.load(Ordering::Relaxed),
            bytes_total: self.bytes_total.load(Ordering::Relaxed),
            error: lock(&self.error).clone(),
        }
    }

    fn begin(&self, stage: &'static str, total: u64, bytes_total: u64) {
        *lock(&self.stage) = stage;
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.bytes_done.store(0, Ordering::Relaxed);
        self.bytes_total.store(bytes_total, Ordering::Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
struct Shared {
    job: Option<Arc<Job>>,
    result: Option<DupesResult>,
}

#[derive(Default)]
pub struct Dupes {
    shared: Arc<Mutex<Shared>>,
}

impl Dupes {
    pub fn start(
        &self,
        app: AppHandle,
        drive: String,
        min_size: u64,
        candidates: Vec<Vec<Candidate>>,
    ) -> Result<DupesProgress, String> {
        let job = {
            let mut shared = lock(&self.shared);
            if let Some(job) = &shared.job {
                if !job.finished.load(Ordering::Relaxed) {
                    return Err("Duplicates are already being checked.".into());
                }
            }
            let job = Arc::new(Job {
                drive: drive.clone(),
                cancel: AtomicBool::new(false),
                finished: AtomicBool::new(false),
                stage: Mutex::new("quick"),
                done: AtomicU64::new(0),
                total: AtomicU64::new(0),
                bytes_done: AtomicU64::new(0),
                bytes_total: AtomicU64::new(0),
                error: Mutex::new(None),
            });
            shared.job = Some(Arc::clone(&job));
            shared.result = None;
            job
        };

        let shared = Arc::clone(&self.shared);
        let worker = Arc::clone(&job);
        let worker_app = app.clone();
        std::thread::Builder::new()
            .name("storage-dupes".into())
            .spawn(move || {
                let started = Instant::now();
                let files_compared = candidates.iter().map(|group| group.len() as u64).sum();
                match find(&worker, candidates) {
                    Ok(groups) => {
                        let wasted_bytes = groups.iter().map(|group| group.wasted).sum();
                        lock(&shared).result = Some(DupesResult {
                            drive: worker.drive.clone(),
                            min_size,
                            groups,
                            wasted_bytes,
                            files_compared,
                            duration_ms: started.elapsed().as_millis() as u64,
                        });
                        *lock(&worker.stage) = "done";
                    }
                    Err(error) => *lock(&worker.error) = Some(error),
                }
                worker.finished.store(true, Ordering::Relaxed);
                let _ = worker_app.emit("storage-dupes-progress", worker.view());
            })
            .map_err(|error| format!("Couldn't start checking for duplicates: {error}"))?;

        let ticker = Arc::clone(&job);
        let _ = std::thread::Builder::new()
            .name("storage-dupes-progress".into())
            .spawn(move || {
                while !ticker.finished.load(Ordering::Relaxed) {
                    let _ = app.emit("storage-dupes-progress", ticker.view());
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        Ok(job.view())
    }

    pub fn cancel(&self) {
        if let Some(job) = &lock(&self.shared).job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn status(&self) -> DupesStatus {
        let shared = lock(&self.shared);
        DupesStatus {
            progress: shared.job.as_ref().map(|job| job.view()),
            result: shared.result.clone(),
        }
    }

    pub fn clear_drive(&self, drive: &str) {
        let mut shared = lock(&self.shared);
        if shared
            .result
            .as_ref()
            .is_some_and(|result| result.drive == drive)
        {
            shared.result = None;
        }
    }

    /// Drops removed files from the last result, and groups left with one file.
    pub fn forget(&self, paths: &[String]) {
        let gone: std::collections::HashSet<String> =
            paths.iter().map(|path| path.to_lowercase()).collect();
        let mut shared = lock(&self.shared);
        let Some(result) = shared.result.as_mut() else {
            return;
        };
        for group in &mut result.groups {
            group
                .files
                .retain(|file| !gone.contains(&file.path.to_lowercase()));
            group.wasted = group.size * group.files.len().saturating_sub(1) as u64;
        }
        result.groups.retain(|group| group.files.len() > 1);
        result.wasted_bytes = result.groups.iter().map(|group| group.wasted).sum();
    }
}

#[derive(Clone, Copy)]
enum Stage {
    Head,
    Tail,
    Full,
}

fn fingerprint(path: &str, size: u64, stage: Stage, job: &Job) -> Option<u128> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let (start, length) = match stage {
        // A small file is read whole in the first pass.
        Stage::Head if size <= SAMPLE * 2 => (0, size),
        Stage::Head => (0, SAMPLE),
        Stage::Tail => (size - SAMPLE, SAMPLE),
        Stage::Full => (0, size),
    };
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut remaining = length;
    let mut buffer = vec![0u8; (length.min(1024 * 1024)) as usize];
    while remaining > 0 {
        if job.cancelled() {
            return None;
        }
        let want = remaining.min(buffer.len() as u64) as usize;
        let read = file.read(&mut buffer[..want]).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
        if matches!(stage, Stage::Full) {
            job.bytes_done.fetch_add(read as u64, Ordering::Relaxed);
        }
    }
    let hash = hasher.finalize();
    Some(u128::from_le_bytes(hash.as_bytes()[..16].try_into().ok()?))
}

/// Splits each group by the hash of one stage. Files that cannot be read drop out.
fn split(
    groups: Vec<Vec<Candidate>>,
    stage: Stage,
    job: &Job,
) -> Result<Vec<Vec<(Candidate, u128)>>, String> {
    let total: u64 = groups.iter().map(|group| group.len() as u64).sum();
    let bytes: u64 = groups
        .iter()
        .flat_map(|group| group.iter().map(|file| file.size))
        .sum();
    job.begin(
        match stage {
            Stage::Full => "full",
            _ => "quick",
        },
        total,
        if matches!(stage, Stage::Full) {
            bytes
        } else {
            0
        },
    );
    let split: Vec<Vec<(Candidate, u128)>> = groups
        .into_par_iter()
        .flat_map_iter(|group| {
            let mut buckets: HashMap<u128, Vec<(Candidate, u128)>> = HashMap::new();
            for file in group {
                let hash = fingerprint(&file.path, file.size, stage, job);
                job.done.fetch_add(1, Ordering::Relaxed);
                if let Some(hash) = hash {
                    buckets.entry(hash).or_default().push((file, hash));
                }
            }
            buckets.into_values().filter(|bucket| bucket.len() > 1)
        })
        .collect();
    if job.cancelled() {
        return Err("Stopped checking for duplicates.".into());
    }
    Ok(split)
}

fn strip(groups: Vec<Vec<(Candidate, u128)>>) -> Vec<Vec<Candidate>> {
    groups
        .into_iter()
        .map(|group| group.into_iter().map(|(file, _)| file).collect())
        .collect()
}

fn find(job: &Job, candidates: Vec<Vec<Candidate>>) -> Result<Vec<DuplicateGroup>, String> {
    let head = split(candidates, Stage::Head, job)?;
    let (small, large): (Vec<_>, Vec<_>) = head.into_iter().partition(|group| {
        group
            .first()
            .is_some_and(|(file, _)| file.size <= SAMPLE * 2)
    });
    let tail = split(strip(large), Stage::Tail, job)?;
    let full = split(strip(tail), Stage::Full, job)?;

    let mut groups: Vec<DuplicateGroup> = small
        .into_iter()
        .chain(full)
        .filter_map(|group| {
            let hash = group.first()?.1;
            let size = group.first()?.0.size;
            let files = distinct_files(group.into_iter().map(|(file, _)| file).collect());
            (files.len() > 1).then(|| DuplicateGroup {
                id: format!("{hash:032x}"),
                size,
                wasted: size * (files.len() as u64 - 1),
                files,
            })
        })
        .collect();
    groups.sort_by(|left, right| right.wasted.cmp(&left.wasted));
    groups.truncate(GROUP_LIMIT);
    Ok(groups)
}

/// Keeps one path for each real file, so hard links are not offered as copies.
fn distinct_files(files: Vec<Candidate>) -> Vec<DuplicateFile> {
    let mut seen = std::collections::HashSet::new();
    files
        .into_iter()
        .filter(|file| file_id(&file.path).is_none_or(|id| seen.insert(id)))
        .map(|file| DuplicateFile {
            folder: file
                .path
                .rsplit_once('\\')
                .map(|(folder, _)| folder.to_string())
                .unwrap_or_default(),
            path: file.path,
            name: file.name,
            modified: file.modified,
            accessed: file.accessed,
        })
        .collect()
}

#[cfg(windows)]
fn file_id(path: &str) -> Option<(u32, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };

    let file = std::fs::File::open(path).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
    Some((
        info.dwVolumeSerialNumber,
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}

#[cfg(not(windows))]
fn file_id(_path: &str) -> Option<(u32, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Job {
        Job {
            drive: "C:".into(),
            cancel: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            stage: Mutex::new("quick"),
            done: AtomicU64::new(0),
            total: AtomicU64::new(0),
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }

    fn candidate(path: &std::path::Path) -> Candidate {
        Candidate {
            path: path.to_string_lossy().into(),
            size: std::fs::metadata(path).unwrap().len(),
            modified: 0,
            accessed: 0,
            name: path.file_name().unwrap().to_string_lossy().into(),
        }
    }

    #[test]
    fn only_files_with_the_same_bytes_are_grouped() {
        let folder = std::env::temp_dir().join(format!("ce-storage-dupes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut big = vec![7u8; 300 * 1024];
        let a = folder.join("a.bin");
        let b = folder.join("b.bin");
        let c = folder.join("c.bin");
        std::fs::write(&a, &big).unwrap();
        std::fs::write(&b, &big).unwrap();
        // Same size, same head and tail, different middle.
        big[150 * 1024] = 9;
        std::fs::write(&c, &big).unwrap();
        let small_a = folder.join("small-a.txt");
        let small_b = folder.join("small-b.txt");
        std::fs::write(&small_a, b"same").unwrap();
        std::fs::write(&small_b, b"same").unwrap();

        let groups = find(
            &job(),
            vec![
                vec![candidate(&a), candidate(&b), candidate(&c)],
                vec![candidate(&small_a), candidate(&small_b)],
            ],
        )
        .unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].size, 300 * 1024);
        let names: Vec<&str> = groups[0]
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"a.bin") && names.contains(&"b.bin"));
        assert_eq!(groups[1].wasted, 4);
    }
}
