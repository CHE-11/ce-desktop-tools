//! Finds folders of command-line tools that are installed but not on PATH.
//!
//! Walks the usual install roots (Program Files, `%LOCALAPPDATA%\Programs`, dot-folders in the
//! home folder, AppData, ProgramData and a few drive-root tool folders) with a depth, folder
//! and time budget. A folder is suggested when it is a `bin`-style folder with executables,
//! holds several `.cmd` shims (like `nodejs`), or holds a `*-cli` / `*ctl` program with no DLLs
//! beside it. Installer, updater, cache and hash-named folders are skipped, and only the newest
//! of several versioned copies (`app-3.6.10`, `app-3.7.0`) is kept. Each suggestion lists the
//! commands it would make available and which of those are not already reachable through PATH.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::env_editor::{self, natural_cmp, normalize_path_key};

const MAX_DIRS: usize = 60_000;
const TIME_BUDGET: Duration = Duration::from_secs(12);
const MAX_RESULTS: usize = 300;
const MAX_COMMANDS: usize = 200;

const EXECUTABLE_EXTS: &[&str] = &["exe", "cmd", "bat", "ps1", "com"];
const BIN_NAMES: &[&str] = &["bin", "cmd", "scripts", "shims", "sbin", "tools", "wbin"];

const SKIP_NAMES: &[&str] = &[
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    "__pycache__",
    "site-packages",
    "lib",
    "libs",
    "include",
    "share",
    "temp",
    "tmp",
    "cache",
    "caches",
    ".cache",
    "logs",
    "locales",
    "locale",
    "docs",
    "doc",
    "windowsapps",
    "$recycle.bin",
    "system volume information",
    ".vscode",
    ".vscode-insiders",
    ".cursor",
    ".nuget",
    ".npm",
    ".pnpm-store",
    ".m2",
    ".rustup",
    "crashdumps",
    "package cache",
    "packages",
    "examples",
    "extensions",
    "modules",
    "plugins",
    "cli-plugins",
    "libexec",
    "contrib",
    "templates",
    "drivers",
    "pending",
    "helpers",
];

const JUNK_COMMAND_PREFIXES: &[&str] = &[
    "unins",
    "uninstall",
    "inno_updater",
    "update",
    "squirrel",
    "elevate",
    "setup",
    "installer",
    "vc_redist",
    "vcredist",
    "microsoftedgewebview2",
];

const JUNK_COMMAND_SUFFIXES: &[&str] = &["setup", "installer", "updater", "crashpad_handler"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionReason {
    BinFolder,
    CommandShims,
    CliPrograms,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathSuggestion {
    /// Folder to add, with `%USERPROFILE%`-style tokens where the root has one.
    pub dir: String,
    pub expanded: String,
    pub label: String,
    pub source: String,
    pub reason: SuggestionReason,
    pub commands: Vec<String>,
    pub command_count: usize,
    pub new_commands: Vec<String>,
    pub new_command_count: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathDiscovery {
    pub suggestions: Vec<PathSuggestion>,
    pub scanned_dirs: usize,
    pub truncated: bool,
    pub elapsed_ms: u64,
}

struct ScanRoot {
    source: &'static str,
    token: Option<String>,
    path: PathBuf,
    max_depth: usize,
    top_filter: fn(&str) -> bool,
}

pub fn discover() -> Result<PathDiscovery, String> {
    let started = Instant::now();
    let snapshot = env_editor::snapshot()?;
    let on_path: HashSet<String> = snapshot
        .effective_path
        .iter()
        .filter(|item| !item.is_empty)
        .map(|item| normalize_path_key(&item.expanded))
        .collect();
    let path_commands = commands_on_path(
        snapshot
            .effective_path
            .iter()
            .map(|item| item.expanded.as_str()),
    );

    let mut seen: HashSet<String> = HashSet::new();
    let mut suggestions = Vec::new();
    let mut scanned_dirs = 0usize;
    let mut truncated = false;

    'roots: for root in scan_roots() {
        if !root.path.is_dir() {
            continue;
        }
        let root_key = normalize_path_key(&root.path.to_string_lossy());
        let mut queue: Vec<(PathBuf, usize)> = vec![(root.path.clone(), 0)];

        while let Some((dir, depth)) = queue.pop() {
            if scanned_dirs >= MAX_DIRS || started.elapsed() > TIME_BUDGET {
                truncated = true;
                break 'roots;
            }
            scanned_dirs += 1;

            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut commands = Vec::new();
            let mut cmd_count = 0usize;
            let mut dll_count = 0usize;
            let mut children = Vec::new();

            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    let lower = name.to_ascii_lowercase();
                    if depth < root.max_depth
                        && !is_skipped_dir(&lower)
                        && (depth > 0 || (root.top_filter)(&lower))
                    {
                        children.push(entry.path());
                    }
                    continue;
                }
                let Some(ext) = Path::new(&name)
                    .extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
                else {
                    continue;
                };
                if ext == "dll" {
                    dll_count += 1;
                } else if EXECUTABLE_EXTS.contains(&ext.as_str()) && !is_junk_command(&name) {
                    if ext == "cmd" {
                        cmd_count += 1;
                    }
                    commands.push(name);
                }
            }

            for child in children {
                queue.push((child, depth + 1));
            }

            if depth == 0 || commands.is_empty() {
                continue;
            }
            let dir_name = dir
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let reason = if BIN_NAMES.contains(&dir_name.as_str()) {
                SuggestionReason::BinFolder
            } else if cmd_count >= 2 {
                SuggestionReason::CommandShims
            } else if dll_count == 0 && commands.iter().any(|name| is_cli_name(name)) {
                SuggestionReason::CliPrograms
            } else {
                continue;
            };

            let expanded = dir.to_string_lossy().into_owned();
            let key = normalize_path_key(&expanded);
            if on_path.contains(&key) || !seen.insert(key) {
                continue;
            }

            commands.sort_by_key(|name| name.to_ascii_lowercase());
            let new_commands: Vec<String> = commands
                .iter()
                .filter(|name| !path_commands.contains(&command_stem(name)))
                .cloned()
                .collect();
            let command_count = commands.len();
            let new_command_count = new_commands.len();
            commands.truncate(MAX_COMMANDS);
            let new_commands = new_commands.into_iter().take(MAX_COMMANDS).collect();

            suggestions.push(PathSuggestion {
                dir: tokenized(&root, &root_key, &expanded),
                label: label_for(&root, &dir),
                source: root.source.to_string(),
                expanded,
                reason,
                commands,
                command_count,
                new_commands,
                new_command_count,
            });
        }
    }

    let mut suggestions = newest_versions(suggestions);
    suggestions.sort_by(|a, b| {
        b.new_command_count
            .min(1)
            .cmp(&a.new_command_count.min(1))
            .then_with(|| a.reason.cmp(&b.reason))
            .then_with(|| b.new_command_count.cmp(&a.new_command_count))
            .then_with(|| {
                a.label
                    .to_ascii_lowercase()
                    .cmp(&b.label.to_ascii_lowercase())
            })
    });
    if suggestions.len() > MAX_RESULTS {
        suggestions.truncate(MAX_RESULTS);
        truncated = true;
    }

    Ok(PathDiscovery {
        suggestions,
        scanned_dirs,
        truncated,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn scan_roots() -> Vec<ScanRoot> {
    let var = |name: &str| {
        std::env::var(name)
            .ok()
            .filter(|value| !value.trim().is_empty())
    };
    let mut roots = Vec::new();

    if let Some(local) = var("LOCALAPPDATA") {
        roots.push(ScanRoot {
            source: "User programs",
            token: Some("%LOCALAPPDATA%\\Programs".into()),
            path: Path::new(&local).join("Programs"),
            max_depth: 5,
            top_filter: |_| true,
        });
    }
    if let Some(home) = var("USERPROFILE") {
        roots.push(ScanRoot {
            source: "Home folder",
            token: Some("%USERPROFILE%".into()),
            path: PathBuf::from(home),
            max_depth: 4,
            top_filter: |name| {
                name.starts_with('.')
                    || matches!(
                        name,
                        "bin"
                            | "go"
                            | "tools"
                            | "scoop"
                            | "sdk"
                            | "sdks"
                            | "flutter"
                            | "miniconda3"
                            | "anaconda3"
                            | "miniforge3"
                            | "android"
                    )
            },
        });
    }
    for (name, source) in [
        ("ProgramFiles", "Program Files"),
        ("ProgramFiles(x86)", "Program Files (x86)"),
    ] {
        if let Some(path) = var(name) {
            roots.push(ScanRoot {
                source,
                token: None,
                path: PathBuf::from(path),
                max_depth: 4,
                top_filter: |name| {
                    !matches!(
                        name,
                        "windowsapps" | "windows defender" | "windows nt" | "common files"
                    )
                },
            });
        }
    }
    if let Some(roaming) = var("APPDATA") {
        roots.push(ScanRoot {
            source: "AppData (Roaming)",
            token: Some("%APPDATA%".into()),
            path: PathBuf::from(roaming),
            max_depth: 4,
            top_filter: |name| {
                !matches!(
                    name,
                    "microsoft" | "mozilla" | "code" | "cursor" | "discord" | "slack"
                )
            },
        });
    }
    if let Some(local) = var("LOCALAPPDATA") {
        roots.push(ScanRoot {
            source: "AppData (Local)",
            token: Some("%LOCALAPPDATA%".into()),
            path: PathBuf::from(local),
            max_depth: 4,
            top_filter: |name| {
                !matches!(
                    name,
                    "packages"
                        | "microsoft"
                        | "programs"
                        | "google"
                        | "mozilla"
                        | "d3dscache"
                        | "nvidia"
                        | "comms"
                        | "connecteddevicesplatform"
                )
            },
        });
    }
    if let Some(data) = var("ProgramData") {
        roots.push(ScanRoot {
            source: "ProgramData",
            token: None,
            path: PathBuf::from(data),
            max_depth: 3,
            top_filter: |name| {
                !matches!(
                    name,
                    "microsoft" | "packages" | "nvidia corporation" | "regid.1991-06.com.microsoft"
                )
            },
        });
    }
    let drive = var("SystemDrive").unwrap_or_else(|| "C:".into());
    roots.push(ScanRoot {
        source: "Drive root",
        token: None,
        path: PathBuf::from(format!("{drive}\\")),
        max_depth: 4,
        top_filter: |name| {
            matches!(
                name,
                "tools"
                    | "bin"
                    | "sdk"
                    | "msys64"
                    | "cygwin64"
                    | "cygwin"
                    | "mingw64"
                    | "mingw"
                    | "strawberry"
                    | "flutter"
                    | "android"
                    | "ffmpeg"
                    | "php"
                    | "sqlite"
                    | "vcpkg"
                    | "ghcup"
                    | "gradle"
                    | "hashicorp"
                    | "spice64"
                    | "sysinternals"
                    | "xampp"
                    | "laragon"
            ) || name.starts_with("python")
                || name.starts_with("ruby")
                || name.starts_with("go")
        },
    });
    roots
}

fn commands_on_path<'a>(dirs: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut stems = HashSet::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir.trim().trim_matches('"')) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_executable = Path::new(&name).extension().is_some_and(|ext| {
                EXECUTABLE_EXTS.contains(&ext.to_string_lossy().to_ascii_lowercase().as_str())
            });
            if is_executable {
                stems.insert(command_stem(&name));
            }
        }
    }
    stems
}

fn command_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_junk_command(name: &str) -> bool {
    let stem = command_stem(name);
    stem.is_empty()
        || JUNK_COMMAND_PREFIXES
            .iter()
            .any(|prefix| stem.starts_with(prefix))
        || JUNK_COMMAND_SUFFIXES
            .iter()
            .any(|suffix| stem.ends_with(suffix))
}

fn is_cli_name(name: &str) -> bool {
    let stem = command_stem(name);
    stem.ends_with("cli") || stem.ends_with("ctl")
}

/// Folders that never hold tools worth putting on PATH: caches, installers, updaters, and
/// hash- or GUID-named folders that change with every update.
fn is_skipped_dir(lower: &str) -> bool {
    SKIP_NAMES.contains(&lower)
        || lower.starts_with("install")
        || lower.contains("updat")
        || lower.starts_with('{')
        || (lower.len() >= 10 && lower.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Keeps only the newest of folders that differ just by version numbers, such as
/// `GitHubDesktop\app-3.6.10\...` and `GitHubDesktop\app-3.7.0\...`.
fn newest_versions(suggestions: Vec<PathSuggestion>) -> Vec<PathSuggestion> {
    let mut best: HashMap<String, PathSuggestion> = HashMap::new();
    let mut order = Vec::new();
    for suggestion in suggestions {
        let key = version_key(&suggestion.expanded);
        match best.get(&key) {
            Some(current) if natural_cmp(&current.expanded, &suggestion.expanded).is_ge() => {}
            Some(_) => {
                best.insert(key, suggestion);
            }
            None => {
                order.push(key.clone());
                best.insert(key, suggestion);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|key| best.remove(&key))
        .collect()
}

fn version_key(path: &str) -> String {
    let mut key = String::with_capacity(path.len());
    let mut in_digits = false;
    for c in path.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                key.push('#');
            }
            in_digits = true;
        } else {
            in_digits = false;
            key.push(c.to_ascii_lowercase());
        }
    }
    key
}

fn tokenized(root: &ScanRoot, root_key: &str, expanded: &str) -> String {
    match &root.token {
        Some(token) if normalize_path_key(expanded).starts_with(root_key) => {
            format!(
                "{token}{}",
                &expanded[root.path.to_string_lossy().trim_end_matches('\\').len()..]
            )
        }
        _ => expanded.to_string(),
    }
}

/// Names a suggestion after the first folder under its root (`.bun` -> `bun`).
fn label_for(root: &ScanRoot, dir: &Path) -> String {
    let first = dir
        .strip_prefix(&root.path)
        .ok()
        .and_then(|rest| rest.components().next())
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_else(|| root.source.to_string());
    let trimmed = first.trim_start_matches('.');
    if trimmed.is_empty() {
        first
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(path: &str, token: Option<&str>) -> ScanRoot {
        ScanRoot {
            source: "Test",
            token: token.map(str::to_string),
            path: PathBuf::from(path),
            max_depth: 3,
            top_filter: |_| true,
        }
    }

    #[test]
    fn tokenizes_and_labels_relative_to_root() {
        let home = root("C:\\Users\\Me", Some("%USERPROFILE%"));
        let key = normalize_path_key("C:\\Users\\Me");
        assert_eq!(
            tokenized(&home, &key, "C:\\Users\\Me\\.bun\\bin"),
            "%USERPROFILE%\\.bun\\bin"
        );
        assert_eq!(
            label_for(&home, Path::new("C:\\Users\\Me\\.bun\\bin")),
            "bun"
        );

        let program_files = root("C:\\Program Files", None);
        let key = normalize_path_key("C:\\Program Files");
        assert_eq!(
            tokenized(&program_files, &key, "C:\\Program Files\\Git\\cmd"),
            "C:\\Program Files\\Git\\cmd"
        );
        assert_eq!(
            label_for(&program_files, Path::new("C:\\Program Files\\Git\\cmd")),
            "Git"
        );
    }

    #[test]
    fn filters_installer_noise() {
        assert!(is_junk_command("unins000.exe"));
        assert!(is_junk_command("Uninstall Git.exe"));
        assert!(is_junk_command("OneDriveStandaloneUpdater.exe"));
        assert!(!is_junk_command("git.exe"));
        assert_eq!(command_stem("NPM.CMD"), "npm");

        assert!(is_cli_name("pdfcraft-cli.exe"));
        assert!(is_cli_name("crepectl.exe"));
        assert!(!is_cli_name("Figma.exe"));

        assert!(is_skipped_dir("edgeupdate"));
        assert!(is_skipped_dir("installshield"));
        assert!(is_skipped_dir("fd90a6deb0"));
        assert!(is_skipped_dir("{8e5bcbe8-0308-48bb-800f-82f3250aebbc}"));
        assert!(!is_skipped_dir("bin"));
        assert!(!is_skipped_dir("resources"));
    }

    #[test]
    fn keeps_only_newest_versioned_folder() {
        let make = |expanded: &str| PathSuggestion {
            dir: expanded.into(),
            expanded: expanded.into(),
            label: "App".into(),
            source: "Test".into(),
            reason: SuggestionReason::BinFolder,
            commands: vec!["app.exe".into()],
            command_count: 1,
            new_commands: vec!["app.exe".into()],
            new_command_count: 1,
        };
        let kept = newest_versions(vec![
            make("C:\\Apps\\app-3.6.10\\bin"),
            make("C:\\Apps\\app-3.7.0\\bin"),
            make("C:\\Other\\bin"),
        ]);
        let dirs: Vec<&str> = kept.iter().map(|s| s.expanded.as_str()).collect();
        assert_eq!(dirs, vec!["C:\\Apps\\app-3.7.0\\bin", "C:\\Other\\bin"]);
    }
}
