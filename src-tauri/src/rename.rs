//! Preview a batch rename, then rename only the rows the user confirms.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePlan {
    pub paths: Vec<String>,
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub replacement: String,
    #[serde(default = "default_start")]
    pub start: u32,
    #[serde(default = "default_pad")]
    pub pad: u32,
    #[serde(default)]
    pub names: Vec<NameEdit>,
    /// Rename the given files and folders themselves. A folder is not opened.
    #[serde(default)]
    pub roots_only: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NameEdit {
    pub from: String,
    pub name: String,
}

fn default_start() -> u32 {
    1
}

fn default_pad() -> u32 {
    2
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameRow {
    pub from: String,
    pub to: String,
    pub ok: bool,
    pub message: String,
}

pub fn preview(plan: RenamePlan) -> Vec<RenameRow> {
    let items = items_of(&plan.paths, plan.roots_only);
    let width = plan.pad.clamp(1, 6) as usize;
    let targets: Vec<PathBuf> = items
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let number = plan.start.saturating_add(index as u32);
            let from = path.display().to_string();
            if let Some(edit) = plan.names.iter().find(|edit| edit.from == from) {
                return path
                    .parent()
                    .unwrap_or_else(|| Path::new(""))
                    .join(&edit.name);
            }
            planned_name(
                path,
                &plan.kind,
                &plan.text,
                &plan.replacement,
                number,
                width,
            )
        })
        .collect();
    items
        .iter()
        .zip(targets.iter())
        .map(|(path, target)| judge(path, target, &items, &targets))
        .collect()
}

pub fn apply(rows: Vec<RenameRow>) -> Result<Vec<RenameRow>, String> {
    let mut done = Vec::with_capacity(rows.len());
    for row in rows {
        if !row.ok || row.from == row.to {
            done.push(row);
            continue;
        }
        match std::fs::rename(&row.from, &row.to) {
            Ok(()) => done.push(RenameRow {
                ok: false,
                message: "Renamed".into(),
                ..row
            }),
            Err(error) => done.push(RenameRow {
                ok: false,
                message: format!("Couldn't rename: {error}"),
                ..row
            }),
        }
    }
    Ok(done)
}

/// Paths to rename. With `roots_only`, each dropped file or folder is kept and
/// anything inside a dropped folder is left out. Otherwise a folder stands for
/// the files directly inside it.
fn items_of(paths: &[String], roots_only: bool) -> Vec<PathBuf> {
    let mut items = Vec::new();
    for raw in paths {
        let path = PathBuf::from(raw.trim());
        if path.is_file() || (roots_only && path.is_dir()) {
            items.push(path);
            continue;
        }
        if !path.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&path) {
            let mut nested = Vec::new();
            for entry in entries.flatten() {
                let child = entry.path();
                if child.is_file() {
                    nested.push(child);
                }
            }
            nested.sort();
            items.extend(nested);
        }
    }
    items.sort_by(|left, right| cmp_path(left, right));
    items.dedup_by(|left, right| cmp_path(left, right) == std::cmp::Ordering::Equal);
    if roots_only {
        without_children(items)
    } else {
        items
    }
}

/// Drops a path when another selected path is one of its parents.
fn without_children(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in paths {
        if kept.iter().any(|parent| is_inside(parent, &path)) {
            continue;
        }
        kept.push(path);
    }
    kept
}

fn is_inside(parent: &Path, path: &Path) -> bool {
    let mut rest = path.components();
    for part in parent.components() {
        match rest.next() {
            Some(next) if component_eq(&next, &part) => {}
            _ => return false,
        }
    }
    rest.next().is_some()
}

fn component_eq(left: &std::path::Component<'_>, right: &std::path::Component<'_>) -> bool {
    left.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
}

fn cmp_path(left: &Path, right: &Path) -> std::cmp::Ordering {
    let fold = |path: &Path| -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().to_ascii_lowercase())
            .collect()
    };
    fold(left).cmp(&fold(right))
}

fn planned_name(
    path: &Path,
    kind: &str,
    text: &str,
    replacement: &str,
    number: u32,
    pad: usize,
) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let current_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(stem);
    // A folder name is the whole name. "Trip.Photos" is not a file called Trip.
    let file_name = if path.is_dir() {
        renamed_label(current_name, kind, text, replacement, number, pad)
    } else {
        match kind {
            "prefix" => join_extension(&format!("{text}{stem}"), extension),
            "suffix" => join_extension(&format!("{stem}{text}"), extension),
            "number" => join_extension(&format!("{stem} {number:0pad$}"), extension),
            "replace" if !text.is_empty() => current_name.replace(text, replacement),
            _ => current_name.to_string(),
        }
    };
    parent.join(file_name)
}

fn renamed_label(
    name: &str,
    kind: &str,
    text: &str,
    replacement: &str,
    number: u32,
    pad: usize,
) -> String {
    match kind {
        "prefix" => format!("{text}{name}"),
        "suffix" => format!("{name}{text}"),
        "number" => format!("{name} {number:0pad$}"),
        "replace" if !text.is_empty() => name.replace(text, replacement),
        _ => name.to_string(),
    }
}

fn join_extension(stem: &str, extension: &str) -> String {
    if extension.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{extension}")
    }
}

fn judge(path: &Path, target: &Path, files: &[PathBuf], targets: &[PathBuf]) -> RenameRow {
    let from = path.display().to_string();
    let to = target.display().to_string();
    if path == target {
        return RenameRow {
            from,
            to,
            ok: false,
            message: "Unchanged".into(),
        };
    }
    let name = target
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if let Some(problem) = illegal_name(name) {
        return RenameRow {
            from,
            to,
            ok: false,
            message: problem,
        };
    }
    if targets.iter().filter(|item| *item == target).count() > 1 {
        return RenameRow {
            from,
            to,
            ok: false,
            message: "Another selected item would use this name.".into(),
        };
    }
    if target.exists() && !files.iter().any(|file| file == target) {
        return RenameRow {
            from,
            to,
            ok: false,
            message: "A file or folder with this name already exists.".into(),
        };
    }
    if files.iter().any(|file| file == target) {
        return RenameRow {
            from,
            to,
            ok: false,
            message: "That name belongs to another selected item.".into(),
        };
    }
    RenameRow {
        from,
        to,
        ok: true,
        message: "Ready".into(),
    }
}

fn illegal_name(name: &str) -> Option<String> {
    if name.is_empty() || name.ends_with('.') || name.ends_with(' ') {
        return Some("That name is not allowed.".into());
    }
    if name.chars().any(|ch| {
        matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32
    }) {
        return Some("The name contains a character Windows does not allow.".into());
    }
    let stem = name.split('.').next().unwrap_or(name);
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        return Some("That name is reserved by Windows.".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{illegal_name, items_of, planned_name, renamed_label};
    use std::path::{Path, PathBuf};

    #[test]
    fn prefix_suffix_and_number_keep_the_extension() {
        let path = Path::new(r"C:\Photos\Vacation.jpg");
        assert_eq!(
            planned_name(path, "prefix", "Trip ", "", 1, 2)
                .file_name()
                .unwrap(),
            "Trip Vacation.jpg"
        );
        assert_eq!(
            planned_name(path, "suffix", " final", "", 1, 2)
                .file_name()
                .unwrap(),
            "Vacation final.jpg"
        );
        assert_eq!(
            planned_name(path, "number", "", "", 1, 2)
                .file_name()
                .unwrap(),
            "Vacation 01.jpg"
        );
        assert_eq!(
            planned_name(path, "replace", "Vacation", "Holiday", 1, 2)
                .file_name()
                .unwrap(),
            "Holiday.jpg"
        );
        assert_eq!(
            planned_name(path, "replace", ".jpg", ".png", 1, 2)
                .file_name()
                .unwrap(),
            "Vacation.png"
        );
    }

    #[test]
    fn reserved_and_punctuation_names_are_rejected() {
        assert!(illegal_name("CON.txt").is_some());
        assert!(illegal_name("notes?.txt").is_some());
        assert!(illegal_name("notes.txt").is_none());
    }

    #[test]
    fn folder_names_keep_dots() {
        assert_eq!(
            renamed_label("Trip.Photos", "prefix", "2024 ", "", 1, 2),
            "2024 Trip.Photos"
        );
        assert_eq!(
            renamed_label("Trip.Photos", "suffix", " final", "", 1, 2),
            "Trip.Photos final"
        );
        assert_eq!(
            renamed_label("Trip.Photos", "number", "", "", 3, 2),
            "Trip.Photos 03"
        );
        assert_eq!(
            renamed_label("Trip.Photos", "replace", "Trip", "Holiday", 1, 2),
            "Holiday.Photos"
        );
    }

    #[test]
    fn a_dropped_folder_is_renamed_as_a_folder() {
        let root = std::env::temp_dir().join(format!("ce-rename-folder-{}", std::process::id()));
        let folder = root.join("Trip.Photos");
        std::fs::create_dir_all(&folder).unwrap();
        let planned = planned_name(&folder, "prefix", "2024 ", "", 1, 2);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(planned.file_name().unwrap(), "2024 Trip.Photos");
    }

    #[test]
    fn a_drop_keeps_roots_and_a_chosen_folder_lists_its_files() {
        let root = std::env::temp_dir().join(format!("ce-rename-roots-{}", std::process::id()));
        let alpha = root.join("Alpha");
        let beta = root.join("Beta");
        let nested = alpha.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&beta).unwrap();
        std::fs::write(alpha.join("a.txt"), b"a").unwrap();
        std::fs::write(alpha.join("b.txt"), b"b").unwrap();
        std::fs::write(nested.join("deep.txt"), b"d").unwrap();
        let note = root.join("note.txt");
        std::fs::write(&note, b"n").unwrap();

        let expanded = names(&items_of(&[alpha.display().to_string()], false));
        let dropped = names(&items_of(
            &[
                alpha.display().to_string(),
                beta.display().to_string(),
                note.display().to_string(),
                alpha.join("a.txt").display().to_string(),
                nested.join("deep.txt").display().to_string(),
            ],
            true,
        ));
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(expanded, vec!["a.txt".to_string(), "b.txt".to_string()]);
        assert_eq!(
            dropped,
            vec![
                "Alpha".to_string(),
                "Beta".to_string(),
                "note.txt".to_string()
            ]
        );
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        let mut names: Vec<String> = paths
            .iter()
            .map(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}
