use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;

use super::model::UsageRecord;

/// Walks deep enough for every tool's layout without wandering into huge trees.
const MAX_DEPTH: usize = 8;

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

pub fn hash_key(parts: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish()
}

/// Files under `root` whose names pass `keep`.
pub fn find_files(root: &Path, keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(root, 0, keep, &mut found);
    found
}

fn walk(folder: &Path, depth: usize, keep: &dyn Fn(&Path) -> bool, found: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            walk(&path, depth + 1, keep, found);
        } else if kind.is_file() && keep(&path) {
            found.push(path);
        }
    }
}

pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    Some(Stamp {
        size: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

/// Reads one JSONL line at a time and keeps whatever it needs between lines.
pub trait LineParser: Default + Clone + Send {
    fn line(&mut self, path: &Path, line: &str, out: &mut Vec<UsageRecord>);
}

struct JsonlFile<S> {
    stamp: Stamp,
    offset: u64,
    state: S,
    records: Vec<UsageRecord>,
}

/// JSONL logs only grow, so a changed file is read again from where the last read stopped.
pub struct JsonlCache<S> {
    files: HashMap<PathBuf, JsonlFile<S>>,
}

impl<S> Default for JsonlCache<S> {
    fn default() -> Self {
        Self {
            files: HashMap::new(),
        }
    }
}

impl<S: LineParser> JsonlCache<S> {
    /// Brings the cache up to date with `paths`. Returns how many files could not be read.
    pub fn refresh(&mut self, paths: Vec<PathBuf>) -> u32 {
        let wanted: std::collections::HashSet<&PathBuf> = paths.iter().collect();
        self.files.retain(|path, _| wanted.contains(path));

        let mut work = Vec::new();
        for path in paths {
            let Some(now) = stamp(&path) else {
                self.files.remove(&path);
                continue;
            };
            match self.files.get(&path) {
                Some(entry) if entry.stamp == now => {}
                _ => {
                    let previous = self.files.remove(&path);
                    work.push((path, now, previous));
                }
            }
        }

        let results: Vec<(PathBuf, Option<JsonlFile<S>>)> = work
            .into_par_iter()
            .map(|(path, now, previous)| {
                let entry = read_jsonl(&path, now, previous);
                (path, entry)
            })
            .collect();

        let mut failed = 0;
        for (path, entry) in results {
            match entry {
                Some(entry) => {
                    self.files.insert(path, entry);
                }
                None => failed += 1,
            }
        }
        failed
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn records(&self) -> impl Iterator<Item = &UsageRecord> {
        self.files.values().flat_map(|entry| entry.records.iter())
    }

    pub fn states(&self) -> impl Iterator<Item = &S> {
        self.files.values().map(|entry| &entry.state)
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }
}

fn read_jsonl<S: LineParser>(
    path: &Path,
    now: Stamp,
    previous: Option<JsonlFile<S>>,
) -> Option<JsonlFile<S>> {
    let mut entry = match previous {
        Some(previous) if now.size >= previous.offset && previous.offset > 0 => previous,
        _ => JsonlFile {
            stamp: now,
            offset: 0,
            state: S::default(),
            records: Vec::new(),
        },
    };
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(entry.offset)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    // A line still being written has no newline yet. Leave it for the next read.
    let complete = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |end| end + 1);
    for line in bytes[..complete].split(|byte| *byte == b'\n') {
        let line = String::from_utf8_lossy(line);
        let line = line.trim();
        if !line.is_empty() {
            entry.state.line(path, line, &mut entry.records);
        }
    }
    entry.offset += complete as u64;
    entry.stamp = now;
    Some(entry)
}

/// Files that are rewritten as a whole, such as one JSON document per session.
pub struct WholeCache {
    files: HashMap<PathBuf, (Stamp, Vec<UsageRecord>)>,
}

impl Default for WholeCache {
    fn default() -> Self {
        Self {
            files: HashMap::new(),
        }
    }
}

impl WholeCache {
    pub fn refresh(
        &mut self,
        paths: Vec<PathBuf>,
        parse: fn(&Path, &[u8]) -> Vec<UsageRecord>,
    ) -> u32 {
        let wanted: std::collections::HashSet<&PathBuf> = paths.iter().collect();
        self.files.retain(|path, _| wanted.contains(path));

        let work: Vec<(PathBuf, Stamp)> = paths
            .into_iter()
            .filter_map(|path| {
                let now = stamp(&path)?;
                match self.files.get(&path) {
                    Some((old, _)) if *old == now => None,
                    _ => Some((path, now)),
                }
            })
            .collect();

        let results: Vec<(PathBuf, Stamp, Option<Vec<UsageRecord>>)> = work
            .into_par_iter()
            .map(|(path, now)| {
                let records = std::fs::read(&path).ok().map(|bytes| parse(&path, &bytes));
                (path, now, records)
            })
            .collect();

        let mut failed = 0;
        for (path, now, records) in results {
            match records {
                Some(records) => {
                    self.files.insert(path, (now, records));
                }
                None => {
                    self.files.remove(&path);
                    failed += 1;
                }
            }
        }
        failed
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn records(&self) -> impl Iterator<Item = &UsageRecord> {
        self.files.values().flat_map(|(_, records)| records.iter())
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }
}

/// A SQLite database is read again only after it or its write-ahead log changes.
#[derive(Default)]
pub struct DbCache {
    stamps: Vec<Option<Stamp>>,
    pub records: Vec<UsageRecord>,
}

impl DbCache {
    /// True when `files` changed since the last successful read.
    pub fn stale(&self, files: &[PathBuf]) -> bool {
        let now: Vec<Option<Stamp>> = files.iter().map(|path| stamp(path)).collect();
        now != self.stamps
    }

    pub fn store(&mut self, files: &[PathBuf], records: Vec<UsageRecord>) {
        self.stamps = files.iter().map(|path| stamp(path)).collect();
        self.records = records;
    }

    pub fn clear(&mut self) {
        self.stamps.clear();
        self.records.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_usage::model::{Tokens, Tool};
    use std::io::Write;
    use std::sync::Arc;

    #[derive(Default, Clone)]
    struct Counter {
        lines: u32,
    }

    impl LineParser for Counter {
        fn line(&mut self, _path: &Path, line: &str, out: &mut Vec<UsageRecord>) {
            self.lines += 1;
            out.push(UsageRecord {
                tool: Tool::Claude,
                at: 0,
                model: Arc::from(line),
                session: Arc::from(""),
                project: Arc::from(""),
                tokens: Tokens::default(),
                cost: None,
                requests: 1,
                dedupe: None,
            });
        }
    }

    #[test]
    fn a_growing_file_is_read_from_the_last_complete_line() {
        let path = std::env::temp_dir().join(format!(
            "ai-usage-cache-{}.jsonl",
            crate::ai_usage::time::now_ms()
        ));
        std::fs::write(&path, "a\nb\npart").unwrap();
        let mut cache = JsonlCache::<Counter>::default();
        cache.refresh(vec![path.clone()]);
        assert_eq!(cache.records().count(), 2);

        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(b"ial\nc\n").unwrap();
        drop(file);
        cache.refresh(vec![path.clone()]);
        let names: Vec<String> = cache
            .records()
            .map(|record| record.model.to_string())
            .collect();
        assert_eq!(names, vec!["a", "b", "partial", "c"]);
        assert_eq!(cache.states().next().unwrap().lines, 4);

        std::fs::write(&path, "z\n").unwrap();
        cache.refresh(vec![path.clone()]);
        let names: Vec<String> = cache
            .records()
            .map(|record| record.model.to_string())
            .collect();
        assert_eq!(names, vec!["z"]);

        cache.refresh(Vec::new());
        assert_eq!(cache.len(), 0);
        let _ = std::fs::remove_file(&path);
    }
}
