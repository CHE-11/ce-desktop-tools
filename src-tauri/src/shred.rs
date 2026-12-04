//! BleachBit: overwrites files on disk, scrubs their names, then deletes them,
//! so undelete and recovery tools find nothing to read back.

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rand::RngCore;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::storage::remove::{Guard, RemoveFailure, describe};

/// How many failures a result lists. The rest are only counted.
const FAILURE_LIMIT: usize = 200;
const CHUNK: usize = 1024 * 1024;
/// The tail of the last cluster is overwritten up to this boundary.
const CLUSTER: u64 = 4096;
const MAX_PASSES: u8 = 7;
const RENAMES: usize = 3;
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct Shredder {
    cancel: AtomicBool,
    busy: AtomicBool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredRequest {
    pub paths: Vec<String>,
    pub passes: u8,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredItem {
    pub path: String,
    pub size: u64,
    pub files: u32,
    pub folder: bool,
    pub exists: bool,
    /// Why the path will not be shredded, or `None` when it will.
    pub refusal: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredPreview {
    pub items: Vec<ShredItem>,
    pub size: u64,
    pub files: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredResult {
    /// Dropped items that are gone now.
    pub shredded: u32,
    pub files: u32,
    pub bytes: u64,
    /// Files deleted after a cancel stopped their overwrite part way.
    pub partial: u32,
    pub failed: Vec<RemoveFailure>,
    pub failed_count: u32,
    pub cancelled: bool,
    pub removed_paths: Vec<String>,
}

impl ShredResult {
    fn fail(&mut self, path: &Path, reason: impl Into<String>) {
        self.failed_count += 1;
        if self.failed.len() < FAILURE_LIMIT {
            self.failed.push(RemoveFailure {
                path: path.to_string_lossy().into_owned(),
                reason: reason.into(),
            });
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredProgress {
    pub path: String,
    /// Bytes written across every pass, so the total is the size times the passes.
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u32,
    pub files_total: u32,
    pub pass: u8,
    pub passes: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Zeros,
    Ones,
    Random,
}

/// Alternating zeros and ones, and always random last.
fn patterns(passes: u8) -> Vec<Pattern> {
    let passes = passes.clamp(1, MAX_PASSES) as usize;
    (0..passes)
        .map(|index| {
            if index + 1 == passes {
                Pattern::Random
            } else if index % 2 == 0 {
                Pattern::Zeros
            } else {
                Pattern::Ones
            }
        })
        .collect()
}

fn normalize(path: &str) -> String {
    let path = path.trim().replace('/', "\\");
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    path.trim_end_matches('\\').to_lowercase()
}

/// Drops repeats and paths inside another path in the list.
fn top_level(paths: &[String]) -> Vec<String> {
    let mut keyed: Vec<(String, String)> = paths
        .iter()
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .map(|path| (normalize(&path), path))
        .collect();
    keyed.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    let mut kept: Vec<(String, String)> = Vec::new();
    for (key, path) in keyed {
        let covered = kept
            .iter()
            .any(|(base, _)| *base == key || key.starts_with(&format!("{base}\\")));
        if !covered {
            kept.push((key, path));
        }
    }
    let mut ordered: Vec<String> = Vec::new();
    for path in paths {
        let path = path.trim();
        if kept.iter().any(|(_, kept)| kept == path) && !ordered.iter().any(|done| done == path) {
            ordered.push(path.to_string());
        }
    }
    ordered
}

/// Size, file count, and refusal for each path. Does not change anything.
pub fn preview(paths: &[String], guard: &Guard) -> ShredPreview {
    let mut preview = ShredPreview::default();
    for path in top_level(paths) {
        let entry = crate::storage::walk::stat(&path);
        let exists = entry.is_some();
        let folder = entry
            .as_ref()
            .is_some_and(|entry| entry.is_dir() && !entry.is_reparse());
        let refusal = guard
            .refusal(&path, false)
            .or_else(|| (!exists).then(|| format!("{path} was not found.")));
        let (size, files) = if exists && refusal.is_none() {
            crate::storage::walk::measure(&path)
        } else {
            (0, 0)
        };
        if refusal.is_none() {
            preview.size += size;
            preview.files += files;
        }
        preview.items.push(ShredItem {
            path,
            size,
            files,
            folder,
            exists,
            refusal,
        });
    }
    preview
}

struct Job<'a, F: FnMut(&ShredProgress)> {
    cancel: &'a AtomicBool,
    report: F,
    progress: ShredProgress,
    last_report: Option<Instant>,
    result: ShredResult,
    buffer: Vec<u8>,
}

impl<F: FnMut(&ShredProgress)> Job<'_, F> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn report(&mut self, force: bool) {
        let due = self
            .last_report
            .is_none_or(|last| last.elapsed() >= PROGRESS_EVERY);
        if force || due {
            self.last_report = Some(Instant::now());
            (self.report)(&self.progress);
        }
    }
}

/// Shreds each path the guard allows. `report` receives progress a few times a second.
pub fn shred(
    paths: &[String],
    passes: u8,
    guard: &Guard,
    cancel: &AtomicBool,
    report: impl FnMut(&ShredProgress),
) -> ShredResult {
    let passes = passes.clamp(1, MAX_PASSES);
    let plan = patterns(passes);
    let mut job = Job {
        cancel,
        report,
        progress: ShredProgress {
            passes,
            ..ShredProgress::default()
        },
        last_report: None,
        result: ShredResult::default(),
        buffer: vec![0u8; CHUNK],
    };

    let mut allowed = Vec::new();
    for path in top_level(paths) {
        if let Some(reason) = guard.refusal(&path, false) {
            job.result.fail(Path::new(&path), reason);
        } else if crate::storage::walk::stat(&path).is_none() && !Path::new(&path).exists() {
            job.result.fail(Path::new(&path), "It was not found.");
        } else {
            let (size, files) = crate::storage::walk::measure(&path);
            job.progress.bytes_total += size * u64::from(passes);
            job.progress.files_total += files;
            allowed.push(path);
        }
    }
    job.report(true);

    for path in allowed {
        if job.cancelled() {
            break;
        }
        let target = PathBuf::from(&path);
        shred_tree(&target, &plan, &mut job);
        if std::fs::symlink_metadata(&target).is_err() {
            job.result.shredded += 1;
            job.result.removed_paths.push(path);
        }
    }
    job.result.cancelled = job.cancelled();
    job.progress.path.clear();
    job.report(true);
    job.result
}

/// Shreds `path` and everything under it. Returns whether it is gone. A
/// junction or symlink is removed as a link and its target is left alone.
fn shred_tree<F: FnMut(&ShredProgress)>(
    path: &Path,
    plan: &[Pattern],
    job: &mut Job<'_, F>,
) -> bool {
    if job.cancelled() {
        return false;
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) => {
            job.result.fail(path, describe(&error));
            return false;
        }
    };
    if is_reparse(&meta) {
        let removed = if is_dir_link(&meta) {
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path)
        };
        return match removed {
            Ok(()) => true,
            Err(error) => {
                job.result.fail(path, describe(&error));
                false
            }
        };
    }
    if !meta.is_dir() {
        return shred_file(path, meta.len(), plan, job);
    }

    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) => {
            job.result.fail(path, describe(&error));
            return false;
        }
    };
    let mut all_gone = true;
    for entry in entries {
        match entry {
            Ok(entry) => all_gone &= shred_tree(&entry.path(), plan, job),
            Err(error) => {
                job.result.fail(path, describe(&error));
                all_gone = false;
            }
        }
    }
    if !all_gone || job.cancelled() {
        return false;
    }
    let scrubbed = scrub_name(path);
    match std::fs::remove_dir(&scrubbed) {
        Ok(()) => true,
        Err(error) => {
            job.result.fail(path, describe(&error));
            false
        }
    }
}

fn shred_file<F: FnMut(&ShredProgress)>(
    path: &Path,
    size: u64,
    plan: &[Pattern],
    job: &mut Job<'_, F>,
) -> bool {
    job.progress.path = path.to_string_lossy().into_owned();
    job.report(true);
    if let Err(error) = clear_readonly(path) {
        job.result.fail(path, describe(&error));
        return false;
    }

    let mut complete = true;
    for (stream, stream_size) in named_streams(path) {
        job.progress.bytes_total += stream_size * plan.len() as u64;
        match overwrite_stream(&stream, stream_size, plan, job) {
            Ok(done) => complete &= done,
            Err(error) => {
                job.result.fail(path, describe(&error));
                return false;
            }
        }
    }
    match overwrite_stream(path, size, plan, job) {
        Ok(done) => complete &= done,
        Err(error) => {
            job.result.fail(path, describe(&error));
            return false;
        }
    }

    if let Err(error) = truncate(path) {
        job.result.fail(path, describe(&error));
        return false;
    }
    let scrubbed = scrub_name(path);
    match std::fs::remove_file(&scrubbed) {
        Ok(()) => {
            job.result.files += 1;
            job.result.bytes += size;
            if !complete {
                job.result.partial += 1;
            }
            job.progress.files_done += 1;
            job.report(false);
            true
        }
        Err(error) => {
            job.result.fail(path, describe(&error));
            false
        }
    }
}

fn open_for_overwrite(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_WRITE_THROUGH: u32 = 0x8000_0000;
        options.custom_flags(FILE_FLAG_WRITE_THROUGH).share_mode(0);
    }
    options.open(path)
}

/// Overwrites `size` bytes of `path` once for each pattern, then the slack up
/// to the cluster boundary. Returns `false` when a cancel stopped it part way.
fn overwrite_stream<F: FnMut(&ShredProgress)>(
    path: &Path,
    size: u64,
    plan: &[Pattern],
    job: &mut Job<'_, F>,
) -> std::io::Result<bool> {
    let mut file = open_for_overwrite(path)?;
    for (index, pattern) in plan.iter().enumerate() {
        job.progress.pass = index as u8 + 1;
        // Small files can live inside the MFT record, so each pass writes the
        // exact length in place before the file is grown into its slack.
        if !write_pattern(&mut file, 0, size, *pattern, true, job)? {
            return Ok(false);
        }
    }
    let rounded = size.div_ceil(CLUSTER) * CLUSTER;
    if rounded > size {
        write_pattern(&mut file, size, rounded - size, Pattern::Random, false, job)?;
    }
    Ok(true)
}

/// Returns `false` when a cancel stopped it before the end.
fn write_pattern<F: FnMut(&ShredProgress)>(
    file: &mut File,
    start: u64,
    length: u64,
    pattern: Pattern,
    counted: bool,
    job: &mut Job<'_, F>,
) -> std::io::Result<bool> {
    if length == 0 {
        return Ok(true);
    }
    match pattern {
        Pattern::Zeros => job.buffer.fill(0x00),
        Pattern::Ones => job.buffer.fill(0xFF),
        Pattern::Random => {}
    }
    file.seek(SeekFrom::Start(start))?;
    let mut left = length;
    while left > 0 {
        if job.cancelled() {
            file.sync_all()?;
            return Ok(false);
        }
        let take = left.min(CHUNK as u64) as usize;
        if pattern == Pattern::Random {
            rand::thread_rng().fill_bytes(&mut job.buffer[..take]);
        }
        file.write_all(&job.buffer[..take])?;
        left -= take as u64;
        if counted {
            job.progress.bytes_done += take as u64;
            job.report(false);
        }
    }
    file.flush()?;
    file.sync_all()?;
    Ok(true)
}

fn truncate(path: &Path) -> std::io::Result<()> {
    let file = open_for_overwrite(path)?;
    file.set_len(0)?;
    file.sync_all()
}

fn clear_readonly(path: &Path) -> std::io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    if permissions.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Renames `path` a few times to random names of the same length, so the
/// directory entry no longer holds the original name. Returns where it ended up.
fn scrub_name(path: &Path) -> PathBuf {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    let length = name.to_string_lossy().chars().count().max(1);
    let mut current = path.to_path_buf();
    for _ in 0..RENAMES {
        let Some(next) = (0..8)
            .map(|_| parent.join(random_name(length)))
            .find(|candidate| std::fs::symlink_metadata(candidate).is_err())
        else {
            break;
        };
        if std::fs::rename(&current, &next).is_err() {
            break;
        }
        current = next;
    }
    current
}

fn random_name(length: usize) -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = vec![0u8; length];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
        .iter()
        .map(|byte| LETTERS[usize::from(*byte) % LETTERS.len()] as char)
        .collect()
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

/// A junction or folder symlink reports as a symlink, not a folder, yet only
/// `remove_dir` removes it.
#[cfg(windows)]
fn is_dir_link(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x10 != 0
}

#[cfg(not(windows))]
fn is_dir_link(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Named NTFS streams on a file, as `file:name` paths with their sizes. The
/// unnamed main stream is left out.
#[cfg(windows)]
fn named_streams(path: &Path) -> Vec<(PathBuf, u64)> {
    use windows::Win32::Storage::FileSystem::{
        FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard,
        WIN32_FIND_STREAM_DATA,
    };
    use windows::core::PCWSTR;

    let wide = crate::storage::wide(&path.to_string_lossy());
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let Ok(handle) = (unsafe {
        FindFirstStreamW(
            PCWSTR(wide.as_ptr()),
            FindStreamInfoStandard,
            (&mut data as *mut WIN32_FIND_STREAM_DATA).cast(),
            None,
        )
    }) else {
        return Vec::new();
    };
    let mut streams = Vec::new();
    loop {
        let end = data
            .cStreamName
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(data.cStreamName.len());
        let raw = String::from_utf16_lossy(&data.cStreamName[..end]);
        if let Some(name) = raw
            .strip_prefix(':')
            .and_then(|rest| rest.strip_suffix(":$DATA"))
            .filter(|name| !name.is_empty())
        {
            let mut stream = path.as_os_str().to_owned();
            stream.push(format!(":{name}"));
            streams.push((PathBuf::from(stream), data.StreamSize.max(0) as u64));
        }
        if unsafe { FindNextStreamW(handle, (&mut data as *mut WIN32_FIND_STREAM_DATA).cast()) }
            .is_err()
        {
            break;
        }
    }
    let _ = unsafe { FindClose(handle) };
    streams
}

#[cfg(not(windows))]
fn named_streams(_path: &Path) -> Vec<(PathBuf, u64)> {
    Vec::new()
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn shred_measure(app: AppHandle, paths: Vec<String>) -> Result<ShredPreview, String> {
    blocking(move || Ok(preview(&paths, &crate::storage::commands::guard(&app)))).await
}

/// Runs `job` while no other shred can start. `job` gets the cancel flag and
/// the removal guard. Call it from a blocking thread.
pub(crate) fn exclusive<T>(
    app: &AppHandle,
    job: impl FnOnce(&AtomicBool, &Guard) -> T,
) -> Result<T, String> {
    let shredder = tauri::Manager::state::<Shredder>(app);
    if shredder
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("A shred is already running.".into());
    }
    shredder.cancel.store(false, Ordering::Relaxed);
    let guard = crate::storage::commands::guard(app);
    let result = job(&shredder.cancel, &guard);
    shredder.busy.store(false, Ordering::Release);
    Ok(result)
}

pub(crate) fn emit_progress(app: &AppHandle, progress: &ShredProgress) {
    let _ = app.emit("shred-progress", progress);
}

#[tauri::command]
pub async fn shred_paths(app: AppHandle, request: ShredRequest) -> Result<ShredResult, String> {
    blocking(move || {
        exclusive(&app, |cancel, guard| {
            shred(&request.paths, request.passes, guard, cancel, |progress| {
                emit_progress(&app, progress)
            })
        })
    })
    .await
}

#[tauri::command]
pub fn shred_cancel(shredder: State<'_, Shredder>) {
    shredder.cancel.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::with(
            r"C:\Windows".into(),
            vec![r"C:\Program Files".into()],
            Vec::new(),
        )
    }

    fn temp(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ce-shred-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn job(cancel: &AtomicBool) -> Job<'_, impl FnMut(&ShredProgress)> {
        Job {
            cancel,
            report: |_: &ShredProgress| {},
            progress: ShredProgress::default(),
            last_report: None,
            result: ShredResult::default(),
            buffer: vec![0u8; CHUNK],
        }
    }

    #[test]
    fn passes_alternate_and_end_random() {
        assert_eq!(patterns(1), vec![Pattern::Random]);
        assert_eq!(
            patterns(3),
            vec![Pattern::Zeros, Pattern::Ones, Pattern::Random]
        );
        assert_eq!(patterns(0).len(), 1);
        assert_eq!(patterns(99).len(), usize::from(MAX_PASSES));
    }

    #[test]
    fn a_pass_overwrites_every_byte_and_the_slack() {
        let folder = temp("overwrite");
        let file = folder.join("secret.txt");
        std::fs::write(&file, b"the secret").unwrap();
        let cancel = AtomicBool::new(false);
        let mut job = job(&cancel);
        let done = overwrite_stream(&file, 10, &[Pattern::Ones], &mut job).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(done);
        assert_eq!(bytes.len() as u64, CLUSTER);
        assert!(bytes[..10].iter().all(|byte| *byte == 0xFF));
    }

    #[test]
    fn a_folder_tree_is_shredded_and_counted() {
        let folder = temp("tree");
        std::fs::create_dir_all(folder.join("inner").join("deeper")).unwrap();
        std::fs::write(folder.join("a.bin"), vec![7u8; 5000]).unwrap();
        std::fs::write(folder.join("inner").join("b.txt"), b"hello").unwrap();
        std::fs::write(folder.join("inner").join("deeper").join("c.txt"), b"").unwrap();
        let path = folder.to_string_lossy().into_owned();
        let cancel = AtomicBool::new(false);
        let mut reports = 0;
        let result = shred(&[path.clone()], 3, &guard(), &cancel, |_| reports += 1);
        assert!(!folder.exists());
        assert_eq!(result.shredded, 1);
        assert_eq!(result.files, 3);
        assert_eq!(result.bytes, 5005);
        assert_eq!(result.failed_count, 0);
        assert_eq!(result.removed_paths, vec![path]);
        assert!(reports > 0);
    }

    #[test]
    fn guarded_and_missing_paths_are_refused() {
        let cancel = AtomicBool::new(false);
        let result = shred(
            &[
                r"C:\Windows\System32".into(),
                r"C:\no\such\ce-shred-file".into(),
            ],
            1,
            &guard(),
            &cancel,
            |_| {},
        );
        assert_eq!(result.shredded, 0);
        assert_eq!(result.failed_count, 2);
    }

    #[test]
    fn nested_paths_collapse_into_their_folder() {
        let paths = vec![
            r"D:\a\b\c.txt".to_string(),
            r"D:\a".to_string(),
            r"D:\a\".to_string(),
            r"D:\other.txt".to_string(),
        ];
        assert_eq!(
            top_level(&paths),
            vec![r"D:\a".to_string(), r"D:\other.txt".to_string()]
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_is_removed_and_its_target_survives() {
        let folder = temp("junction");
        let target = folder.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("keep.txt"), b"keep").unwrap();
        let victim = folder.join("victim");
        std::fs::create_dir_all(&victim).unwrap();
        let link = victim.join("link");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(status.status.success());
        let cancel = AtomicBool::new(false);
        let result = shred(
            &[victim.to_string_lossy().into_owned()],
            1,
            &guard(),
            &cancel,
            |_| {},
        );
        let kept = std::fs::read(target.join("keep.txt")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(result.shredded, 1);
        assert!(!victim.exists());
        assert_eq!(kept, b"keep");
    }

    #[cfg(windows)]
    #[test]
    fn a_named_stream_is_found() {
        let folder = temp("stream");
        let file = folder.join("host.txt");
        std::fs::write(&file, b"host").unwrap();
        let mut stream = file.as_os_str().to_owned();
        stream.push(":hidden");
        std::fs::write(PathBuf::from(stream), b"hidden data").unwrap();
        let streams = named_streams(&file);
        let cancel = AtomicBool::new(false);
        let result = shred(
            &[file.to_string_lossy().into_owned()],
            1,
            &guard(),
            &cancel,
            |_| {},
        );
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].1, 11);
        assert_eq!(result.shredded, 1);
    }
}
