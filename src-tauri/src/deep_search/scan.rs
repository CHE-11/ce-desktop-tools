//! Walks drives and matches a parsed query. Junctions are not followed.

use std::fs::DirEntry;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::ignore::IgnoreSet;
use super::query::{Query, contains_ci, eq_ci, find_ci};

const MAX_HITS: u64 = 400;
const MAX_BYTES: u64 = 1_500_000;

/// Which places a word is allowed to match. Path filters such as `/folder` and `*.env` still apply.
#[derive(Clone, Copy, Debug)]
pub struct Targets {
    pub file_name: bool,
    pub folder_name: bool,
    pub file_path: bool,
    pub file_text: bool,
}

impl Targets {
    pub fn all() -> Self {
        Self {
            file_name: true,
            folder_name: true,
            file_path: true,
            file_text: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    Name,
    Content,
    Path,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepSearchHit {
    pub path: String,
    pub name: String,
    pub directory: bool,
    pub match_kind: MatchKind,
    pub line: Option<u32>,
    pub excerpt: Option<String>,
}

pub struct Session {
    query: Query,
    targets: Targets,
    ignore: IgnoreSet,
    pub generation: u64,
    generations: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    pub finished: AtomicBool,
    scanned: AtomicU64,
    matched: AtomicU64,
    blocked: AtomicU64,
    truncated: AtomicBool,
    pending: Mutex<Vec<DeepSearchHit>>,
    current: Mutex<String>,
}

pub struct Snapshot {
    pub scanned: u64,
    pub matched: u64,
    pub blocked: u64,
    pub current: String,
    pub hits: Vec<DeepSearchHit>,
    pub truncated: bool,
    pub cancelled: bool,
}

impl Session {
    pub fn new(
        query: Query,
        targets: Targets,
        ignore: IgnoreSet,
        generation: u64,
        generations: Arc<AtomicU64>,
        stop: Arc<AtomicBool>,
    ) -> Self {
        Self {
            query,
            targets,
            ignore,
            generation,
            generations,
            stop,
            finished: AtomicBool::new(false),
            scanned: AtomicU64::new(0),
            matched: AtomicU64::new(0),
            blocked: AtomicU64::new(0),
            truncated: AtomicBool::new(false),
            pending: Mutex::new(Vec::new()),
            current: Mutex::new(String::new()),
        }
    }

    pub fn run(&self, roots: &[PathBuf]) {
        rayon::scope(|scope| {
            for root in roots {
                if self.stopped() {
                    return;
                }
                let root = root.clone();
                scope.spawn(move |scope| visit(scope, self, root));
            }
        });
    }

    pub fn superseded(&self) -> bool {
        self.generations.load(Ordering::Relaxed) != self.generation
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.superseded()
    }

    pub fn snapshot(&self) -> Snapshot {
        let hits = std::mem::take(&mut *lock(&self.pending));
        Snapshot {
            scanned: self.scanned.load(Ordering::Relaxed),
            matched: self.matched.load(Ordering::Relaxed),
            blocked: self.blocked.load(Ordering::Relaxed),
            current: lock(&self.current).clone(),
            truncated: self.truncated.load(Ordering::Relaxed),
            cancelled: self.stop.load(Ordering::Relaxed) && !self.truncated.load(Ordering::Relaxed),
            hits,
        }
    }

    fn record(&self, hit: DeepSearchHit) {
        let mut pending = lock(&self.pending);
        if self.matched.load(Ordering::Relaxed) >= MAX_HITS {
            self.truncated.store(true, Ordering::Relaxed);
            self.stop.store(true, Ordering::Relaxed);
            return;
        }
        self.matched.fetch_add(1, Ordering::Relaxed);
        pending.push(hit);
    }

    fn set_current(&self, path: &Path) {
        *lock(&self.current) = path.display().to_string();
    }
}

fn visit<'scope>(scope: &rayon::Scope<'scope>, session: &'scope Session, dir: PathBuf) {
    if session.stopped() {
        return;
    }
    session.set_current(&dir);
    let entries = match open_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            // Windows denies a normal account its own locked folders: crash reports,
            // Prefetch, System32\config, and the like. That is not a folder we failed to read.
            if counts_as_blocked(&dir, &error) {
                session.blocked.fetch_add(1, Ordering::Relaxed);
            }
            return;
        }
    };
    for entry in entries {
        if session.stopped() {
            return;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "." || name == ".." || is_reparse(&entry) {
            continue;
        }
        let path = dir.join(&name);
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        session.scanned.fetch_add(1, Ordering::Relaxed);
        if kind.is_dir() {
            if is_system_dir(&name) {
                continue;
            }
            let components = components_of(&path);
            if session.ignore.excludes(&path, true) {
                continue;
            }
            if emit_dir(&session.query, session.targets, &name, &components) {
                session.record(DeepSearchHit {
                    path: path.display().to_string(),
                    name: name.clone(),
                    directory: true,
                    match_kind: if session.query.words.is_empty() {
                        MatchKind::Path
                    } else {
                        MatchKind::Name
                    },
                    line: None,
                    excerpt: None,
                });
            }
            if session.stopped() {
                return;
            }
            // Dependency and VCS folders drown a word search. `/node_modules` still enters them.
            if is_noisy_dir(&name) && !folder_filter_names(&session.query, &name) {
                continue;
            }
            scope.spawn(move |scope| visit(scope, session, path));
            continue;
        }
        if kind.is_file() {
            if session.ignore.excludes(&path, false) {
                continue;
            }
            consider_file(session, &dir, &path, &name);
        }
    }
}

fn emit_dir(query: &Query, targets: Targets, name: &str, components: &[String]) -> bool {
    if !query.globs.is_empty() || !query.folders_match(components) {
        return false;
    }
    if query.words.is_empty() {
        return query
            .folders
            .iter()
            .any(|sequence| sequence.last().is_some_and(|last| eq_ci(last, name)));
    }
    targets.folder_name && query.words.iter().all(|word| contains_ci(name, word))
}

fn consider_file(session: &Session, dir: &Path, path: &Path, name: &str) {
    let dir_components = components_of(dir);
    let relative = relative_path(&dir_components, name);
    if !session.query.folders_match(&dir_components) {
        return;
    }
    if !session.query.file_globs_match(name, &relative) {
        return;
    }
    if session.query.words.is_empty() {
        if !session.query.globs.is_empty() {
            session.record(hit(path, name, false, MatchKind::Path, None, None));
        }
        return;
    }
    let name_counts = session.targets.file_name;
    let path_counts = session.targets.file_path;
    if name_counts
        && session
            .query
            .words
            .iter()
            .all(|word| contains_ci(name, word))
    {
        session.record(hit(path, name, false, MatchKind::Name, None, None));
        return;
    }
    if path_counts && path_has_words(path, &session.query.words) {
        session.record(hit(path, name, false, MatchKind::Path, None, None));
        return;
    }
    if !session.targets.file_text {
        return;
    }
    let Some(text) = read_text(path, name) else {
        return;
    };
    if !session.query.words.iter().all(|word| {
        (name_counts && contains_ci(name, word))
            || (path_counts && contains_ci(&path.to_string_lossy(), word))
            || contains_ci(&text, word)
    }) {
        return;
    }
    let (line, excerpt) = excerpt_for(&text, &session.query.words, name);
    session.record(hit(
        path,
        name,
        false,
        MatchKind::Content,
        Some(line),
        Some(excerpt),
    ));
}

fn path_has_words(path: &Path, words: &[String]) -> bool {
    let text = path.to_string_lossy();
    words.iter().all(|word| contains_ci(&text, word))
}

fn hit(
    path: &Path,
    name: &str,
    directory: bool,
    match_kind: MatchKind,
    line: Option<u32>,
    excerpt: Option<String>,
) -> DeepSearchHit {
    DeepSearchHit {
        path: path.display().to_string(),
        name: name.to_string(),
        directory,
        match_kind,
        line,
        excerpt,
    }
}

fn excerpt_for(text: &str, words: &[String], name: &str) -> (u32, String) {
    let focus = words
        .iter()
        .find(|word| !contains_ci(name, word))
        .or_else(|| words.first());
    let Some(focus) = focus else {
        return (1, String::new());
    };
    let Some(at) = find_ci(text, focus) else {
        return (1, String::new());
    };
    let line_start = text[..at].rfind('\n').map(|index| index + 1).unwrap_or(0);
    let line_end = text[at..]
        .find('\n')
        .map(|index| at + index)
        .unwrap_or(text.len());
    let line_no = text[..line_start]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count() as u32
        + 1;
    let line = clean(&text[line_start..line_end]);
    (line_no, clip(&line, focus))
}

fn clip(line: &str, focus: &str) -> String {
    if line.chars().count() <= 180 {
        return line.to_string();
    }
    let at = find_ci(line, focus).unwrap_or(0);
    let start = line.floor_char_boundary(at.saturating_sub(50));
    let end = line.ceil_char_boundary((at + focus.len() + 90).min(line.len()));
    let mut clipped = String::new();
    if start > 0 {
        clipped.push('…');
    }
    clipped.push_str(&line[start..end]);
    if end < line.len() {
        clipped.push('…');
    }
    clipped
}

fn clean(line: &str) -> String {
    line.trim()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

fn read_text(path: &Path, name: &str) -> Option<String> {
    if !text_candidate(name) {
        return None;
    }
    let io = io_path(path);
    let meta = std::fs::metadata(&io).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES || cloud_only(&meta) {
        return None;
    }
    decode(&std::fs::read(&io).ok()?)
}

fn decode(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Some(decode_utf16(&bytes[2..], true));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Some(decode_utf16(&bytes[2..], false));
    }
    let sample = &bytes[..bytes.len().min(8192)];
    if sample.contains(&0) {
        return None;
    }
    let text = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    Some(String::from_utf8_lossy(text).into_owned())
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&units)
}

fn text_candidate(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    if ext.is_empty() || ext == name {
        return true;
    }
    !matches!(
        ext.to_ascii_lowercase().as_str(),
        "7z" | "aac"
            | "avi"
            | "bin"
            | "bmp"
            | "bz2"
            | "cab"
            | "class"
            | "com"
            | "dat"
            | "db"
            | "dll"
            | "dmg"
            | "doc"
            | "docx"
            | "eot"
            | "exe"
            | "flac"
            | "gif"
            | "gz"
            | "ico"
            | "iso"
            | "jar"
            | "jpeg"
            | "jpg"
            | "m4a"
            | "mkv"
            | "mov"
            | "mp3"
            | "mp4"
            | "msi"
            | "node"
            | "ogg"
            | "otf"
            | "pdb"
            | "pdf"
            | "png"
            | "psd"
            | "pyc"
            | "rar"
            | "sqlite"
            | "sys"
            | "tif"
            | "tiff"
            | "ttf"
            | "wav"
            | "webm"
            | "webp"
            | "wim"
            | "woff"
            | "woff2"
            | "xls"
            | "xlsx"
            | "xz"
            | "zip"
    )
}

fn is_system_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("$Recycle.Bin")
        || name.eq_ignore_ascii_case("System Volume Information")
}

fn is_noisy_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "node_modules" | ".git" | ".svn" | ".hg" | "bower_components" | "__pycache__"
    )
}

fn folder_filter_names(query: &Query, name: &str) -> bool {
    query
        .folders
        .iter()
        .any(|sequence| sequence.iter().any(|part| eq_ci(part, name)))
}

fn is_reparse(entry: &DirEntry) -> bool {
    if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
        return true;
    }
    // Junctions and cloud folders are directories with the reparse attribute.
    // Files are checked later, and only when their text would be read.
    #[cfg(windows)]
    {
        let Ok(kind) = entry.file_type() else {
            return false;
        };
        if !kind.is_dir() {
            return false;
        }
        use std::os::windows::fs::MetadataExt;
        const REPARSE: u32 = 0x400;
        return entry
            .metadata()
            .is_ok_and(|meta| meta.file_attributes() & REPARSE != 0);
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn cloud_only(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x0004_0000;
        const UNPINNED: u32 = 0x0010_0000;
        const RECALL_ON_DATA: u32 = 0x0040_0000;
        meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | UNPINNED | RECALL_ON_DATA) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn components_of(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            Component::Prefix(prefix) => Some(
                prefix
                    .as_os_str()
                    .to_string_lossy()
                    .trim_end_matches('\\')
                    .to_string(),
            ),
            _ => None,
        })
        .collect()
}

fn relative_path(dir_components: &[String], name: &str) -> String {
    let mut parts = dir_components
        .iter()
        .filter(|part| !super::query::is_drive(part))
        .map(String::as_str)
        .collect::<Vec<_>>();
    parts.push(name);
    parts.join("/")
}

/// Lists `dir`. A short path is opened as-is so Windows can follow a junction or a
/// cloud folder. A path near the 260-character limit is retried with the `\\?\` prefix.
fn open_dir(dir: &Path) -> std::io::Result<std::fs::ReadDir> {
    match std::fs::read_dir(dir) {
        Ok(entries) => Ok(entries),
        Err(error) if verbatim_can_help(dir, &error) => std::fs::read_dir(io_path(dir)),
        Err(error) => Err(error),
    }
}

fn verbatim_can_help(dir: &Path, error: &std::io::Error) -> bool {
    // 3 path not found, 123 invalid name, 206 the name is longer than Windows allows.
    matches!(error.raw_os_error(), Some(3) | Some(123) | Some(206)) && wide_len(dir) >= 248
}

fn wide_len(path: &Path) -> usize {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().count()
    }
    #[cfg(not(windows))]
    {
        path.as_os_str().len()
    }
}

/// Access denied on a folder inside a drive is Windows keeping it shut.
/// Access denied on the drive root itself is still reported.
fn counts_as_blocked(dir: &Path, error: &std::io::Error) -> bool {
    const ACCESS_DENIED: i32 = 5;
    error.raw_os_error() != Some(ACCESS_DENIED) || is_drive_root(dir)
}

fn is_drive_root(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let text = text
        .trim_start_matches(r"\\?\")
        .trim_end_matches(['\\', '/']);
    let bytes = text.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn io_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if text.starts_with(r"\\?\") {
            path.to_path_buf()
        } else {
            PathBuf::from(format!(r"\\?\{text}"))
        }
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;

    use super::{Session, Targets};
    use crate::deep_search::ignore::IgnoreSet;
    use crate::deep_search::query::parse;

    #[test]
    fn finds_a_word_a_folder_and_a_file_name() {
        let root = std::env::temp_dir().join(format!("ce-deep-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(
            root.join("notes").join("invoice.txt"),
            "Amount due on Friday\n",
        )
        .unwrap();
        std::fs::write(
            root.join("notes").join("later.txt"),
            "hello\nthe amount is here\n",
        )
        .unwrap();
        std::fs::write(root.join("notes").join("readme.md"), "hello\n").unwrap();
        std::fs::write(
            root.join("notes").join("photo.png"),
            "amount hidden in a picture",
        )
        .unwrap();
        std::fs::write(
            root.join("node_modules").join("secret.txt"),
            "Amount due hidden\n",
        )
        .unwrap();
        std::fs::write(root.join("app.env"), "TOKEN=1\n").unwrap();

        let names = search(&root, "amount /notes");
        assert!(names.iter().any(|name| name == "invoice.txt"), "{names:?}");
        assert!(names.iter().any(|name| name == "later.txt"), "{names:?}");
        assert!(!names.iter().any(|name| name == "secret.txt"), "{names:?}");
        assert!(!names.iter().any(|name| name == "readme.md"), "{names:?}");
        assert!(!names.iter().any(|name| name == "photo.png"), "{names:?}");

        let session = run(&root, "amount /notes", Targets::all(), "");
        let later = lock_hits(&session)
            .into_iter()
            .find(|hit| hit.name == "later.txt");
        assert_eq!(later.and_then(|hit| hit.line), Some(2));

        let hidden = search(&root, "amount");
        assert!(
            !hidden.iter().any(|name| name == "secret.txt"),
            "{hidden:?}"
        );
        let inside = search(&root, "amount /node_modules");
        assert!(inside.iter().any(|name| name == "secret.txt"), "{inside:?}");

        let env = search(&root, "*.env");
        assert_eq!(env, vec!["app.env".to_string()]);

        let folders = search(&root, "/notes");
        assert_eq!(folders, vec!["notes".to_string()]);

        let text_only = search_with(
            &root,
            "amount /notes",
            Targets {
                file_name: false,
                folder_name: false,
                file_path: false,
                file_text: true,
            },
        );
        assert!(
            text_only.iter().any(|name| name == "invoice.txt"),
            "{text_only:?}"
        );
        assert!(
            !text_only.iter().any(|name| name == "app.env"),
            "{text_only:?}"
        );

        let names_only = search_with(
            &root,
            "app",
            Targets {
                file_name: true,
                folder_name: false,
                file_path: false,
                file_text: false,
            },
        );
        assert_eq!(names_only, vec!["app.env".to_string()]);

        let folders_only = search_with(
            &root,
            "notes",
            Targets {
                file_name: false,
                folder_name: true,
                file_path: false,
                file_text: false,
            },
        );
        assert!(
            folders_only.iter().any(|name| name == "notes"),
            "{folders_only:?}"
        );
        assert!(
            !folders_only.iter().any(|name| name == "invoice.txt"),
            "{folders_only:?}"
        );

        let path_only = search_with(
            &root,
            "notes",
            Targets {
                file_name: false,
                folder_name: false,
                file_path: true,
                file_text: false,
            },
        );
        assert!(
            path_only.iter().any(|name| name == "invoice.txt"),
            "{path_only:?}"
        );
        assert!(
            !path_only.iter().any(|name| name == "app.env"),
            "{path_only:?}"
        );
        let path_hit = run(
            &root,
            "notes",
            Targets {
                file_name: false,
                folder_name: false,
                file_path: true,
                file_text: false,
            },
            "",
        );
        assert_eq!(
            lock_hits(&path_hit)
                .into_iter()
                .find(|hit| hit.name == "invoice.txt")
                .map(|hit| hit.match_kind),
            Some(super::MatchKind::Path)
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ignore_lines_skip_matching_paths() {
        let root =
            std::env::temp_dir().join(format!("ce-deep-search-ignore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::create_dir_all(root.join("skip-me")).unwrap();
        std::fs::write(root.join("keep").join("invoice.txt"), "amount due\n").unwrap();
        std::fs::write(root.join("keep").join("other.txt"), "amount other\n").unwrap();
        std::fs::write(root.join("keep").join("noise.log"), "amount log\n").unwrap();
        std::fs::write(root.join("skip-me").join("secret.txt"), "amount secret\n").unwrap();

        let names = search_ignore(&root, "amount", "skip-me/\n*.log\n# a note\n");
        assert!(names.iter().any(|name| name == "invoice.txt"), "{names:?}");
        assert!(names.iter().any(|name| name == "other.txt"), "{names:?}");
        assert!(!names.iter().any(|name| name == "noise.log"), "{names:?}");
        assert!(!names.iter().any(|name| name == "secret.txt"), "{names:?}");

        let _ = std::fs::remove_dir_all(&root);
    }

    fn search(root: &std::path::Path, query: &str) -> Vec<String> {
        search_with(root, query, super::Targets::all())
    }

    fn search_ignore(root: &std::path::Path, query: &str, ignore: &str) -> Vec<String> {
        let session = run(root, query, super::Targets::all(), ignore);
        let mut names = lock_hits(&session)
            .into_iter()
            .map(|hit| hit.name)
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    fn search_with(root: &std::path::Path, query: &str, targets: super::Targets) -> Vec<String> {
        let session = run(root, query, targets, "");
        let mut names = lock_hits(&session)
            .into_iter()
            .map(|hit| hit.name)
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    fn run(root: &std::path::Path, query: &str, targets: super::Targets, ignore: &str) -> Session {
        let generation = Arc::new(AtomicU64::new(1));
        let session = Session::new(
            parse(query).unwrap(),
            targets,
            IgnoreSet::new(ignore),
            1,
            Arc::clone(&generation),
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        );
        session.run(std::slice::from_ref(&root.to_path_buf()));
        session
    }

    fn lock_hits(session: &Session) -> Vec<super::DeepSearchHit> {
        super::lock(&session.pending).clone()
    }

    #[test]
    fn windows_access_denied_is_not_a_blocked_folder() {
        let denied = std::io::Error::from_raw_os_error(5);
        assert!(!super::counts_as_blocked(
            std::path::Path::new(r"C:\ProgramData\Microsoft\Windows\WER\ReportArchive\AppCrash"),
            &denied,
        ));
        assert!(super::counts_as_blocked(
            std::path::Path::new(r"C:\"),
            &denied
        ));
        assert!(super::counts_as_blocked(
            std::path::Path::new(r"\\?\S:\"),
            &denied,
        ));
        let missing = std::io::Error::from_raw_os_error(3);
        assert!(super::counts_as_blocked(
            std::path::Path::new(r"C:\Users\notes"),
            &missing,
        ));
    }
}
