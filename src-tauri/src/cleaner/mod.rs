//! Cleaner: measures caches and project build folders, then permanently
//! deletes only what the user selects. Nothing is removed until `cleaner_wipe`.

use std::collections::HashSet;

use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::storage::Storage;
use crate::storage::junk::{self, JunkItem};
use crate::storage::remove::{Guard, Removal, RemoveResult};
use crate::storage::walk::{self, RawEntry};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerItem {
    pub id: String,
    pub tier: String,
    pub label: String,
    pub description: String,
    pub size: u64,
    pub files: u64,
    pub paths: Vec<String>,
    pub selectable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerScan {
    pub items: Vec<CleanerItem>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerMeasured {
    pub path: String,
    pub size: u64,
    pub files: u64,
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

fn removal_guard(app: &AppHandle) -> Guard {
    let mut sealed = Vec::new();
    if let Ok(folder) = crate::app_settings::settings_folder(app) {
        if !folder.trim().is_empty() {
            sealed.push(folder);
        }
    }
    for dir in [
        app.path().app_data_dir(),
        app.path().app_config_dir(),
        app.path().app_local_data_dir(),
    ]
    .into_iter()
    .flatten()
    {
        sealed.push(dir.to_string_lossy().into_owned());
    }
    let own_files: Vec<String> = std::env::current_exe()
        .map(|exe| vec![exe.to_string_lossy().into_owned()])
        .unwrap_or_default();
    Guard::new(&sealed, &own_files)
}

fn user_profile() -> Option<String> {
    std::env::var("USERPROFILE")
        .ok()
        .map(|value| value.trim().trim_end_matches(['\\', '/']).to_string())
        .filter(|value| value.len() > 3)
}

fn join(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches('\\'))
}

fn folder_name(path: &str) -> String {
    path.trim_end_matches('\\')
        .rsplit('\\')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
        .to_string()
}

fn normalize_key(path: &str) -> String {
    path.trim()
        .trim_end_matches('\\')
        .replace('/', "\\")
        .to_lowercase()
}

/// Same folder names Storage Optimizer treats as project build output.
fn classify(name: &str, siblings: &[String]) -> Option<(&'static str, &'static str)> {
    let name = name.to_ascii_lowercase();
    let has = |marker: &str| {
        siblings
            .iter()
            .any(|sibling| sibling.eq_ignore_ascii_case(marker))
    };
    let ending = |endings: &[&str]| {
        siblings.iter().any(|sibling| {
            let lower = sibling.to_ascii_lowercase();
            endings.iter().any(|ending| lower.ends_with(ending))
        })
    };
    match name.as_str() {
        "node_modules" => Some(("node-modules", "Node packages")),
        "target" if has("Cargo.toml") => Some(("rust-target", "Rust build output")),
        ".gradle" => Some(("gradle", "Gradle cache")),
        "build" if has("build.gradle") || has("build.gradle.kts") => {
            Some(("gradle-build", "Gradle build output"))
        }
        "build" | "dist" | "out" if has("package.json") => {
            Some(("js-build", "JavaScript build output"))
        }
        ".next" | ".nuxt" | ".turbo" | ".parcel-cache" | ".svelte-kit" | ".angular" | ".expo"
            if has("package.json") =>
        {
            Some(("js-cache", "Framework cache"))
        }
        "__pycache__" => Some(("python-cache", "Python bytecode cache")),
        ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" => {
            Some(("python-cache", "Python tool cache"))
        }
        ".venv" | "venv" | "env" if has("pyvenv.cfg") => {
            Some(("python-venv", "Python virtual environment"))
        }
        "bin" | "obj" if ending(&[".csproj", ".fsproj", ".vbproj", ".sln"]) => {
            Some(("dotnet", ".NET build output"))
        }
        _ => None,
    }
}

/// AppData is already in the cache list. Other reparse points are junctions.
/// Desktop, Documents, and Downloads are followed because OneDrive often makes them links.
fn should_descend(entry: &RawEntry) -> bool {
    if entry.name.eq_ignore_ascii_case("AppData") || entry.name.eq_ignore_ascii_case(".git") {
        return false;
    }
    if entry.is_reparse() {
        return matches!(
            entry.name.to_ascii_lowercase().as_str(),
            "desktop" | "documents" | "downloads"
        );
    }
    true
}

struct FoundBuild {
    path: String,
    label: &'static str,
    project: String,
}

fn find_builds(profile: &str) -> Vec<FoundBuild> {
    let mut found = Vec::new();
    let mut stack = vec![profile.to_string()];
    let mut seen = HashSet::new();
    seen.insert(normalize_key(profile));
    while let Some(folder) = stack.pop() {
        if found.len() >= 20_000 {
            break;
        }
        let Ok(entries) = walk::read_dir(&folder) else {
            continue;
        };
        let names: Vec<String> = entries.iter().map(|entry| entry.name.clone()).collect();
        for entry in &entries {
            if !entry.is_dir() {
                continue;
            }
            let path = join(&folder, &entry.name);
            if let Some((_kind, label)) = classify(&entry.name, &names) {
                found.push(FoundBuild {
                    path,
                    label,
                    project: folder_name(&folder),
                });
                continue;
            }
            if !should_descend(entry) {
                continue;
            }
            if seen.insert(normalize_key(&path)) {
                stack.push(path);
            }
        }
    }
    found
}

fn build_items(profile: &str) -> Vec<CleanerItem> {
    let mut items: Vec<CleanerItem> = find_builds(profile)
        .par_iter()
        .filter_map(|found| {
            let (size, files) = walk::measure(&found.path);
            if size == 0 {
                return None;
            }
            Some(CleanerItem {
                id: format!("build:{}", found.path),
                tier: "review".into(),
                label: format!("{} in {}", found.label, found.project),
                description: format!(
                    "Build output in {}. The project creates it again next time it builds. Deleting it is permanent and does not use the Recycle Bin.",
                    found.project
                ),
                size,
                files: u64::from(files),
                paths: vec![found.path.clone()],
                selectable: true,
            })
        })
        .collect();
    items.sort_by(|left, right| right.size.cmp(&left.size));
    items.truncate(5000);
    items
}

fn cache_item(item: JunkItem, admin: bool) -> CleanerItem {
    let tier = match item.safety.as_str() {
        "safe" => "recommended",
        "info" => "info",
        _ => "review",
    };
    let mut description = item.description;
    if item.requires_admin && !admin && item.action != "info" {
        description = format!("{description} Restart as administrator to delete this.");
    }
    CleanerItem {
        id: item.id,
        tier: tier.into(),
        label: item.label,
        description,
        size: item.size,
        files: item.files,
        paths: item.paths,
        selectable: item.action != "info" && item.size > 0 && (!item.requires_admin || admin),
    }
}

fn scan() -> CleanerScan {
    let admin = crate::storage::is_admin();
    let mut items: Vec<CleanerItem> = junk::list()
        .into_iter()
        .map(|item| cache_item(item, admin))
        .collect();
    if let Some(profile) = user_profile() {
        items.extend(build_items(&profile));
    }
    CleanerScan { items }
}

fn dedupe(paths: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        let trimmed = path.trim().trim_end_matches('\\');
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(normalize_key(trimmed)) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn wipe(
    app: &AppHandle,
    storage: &Storage,
    ids: &[String],
    paths: &[String],
) -> Result<RemoveResult, String> {
    let guard = removal_guard(app);
    let mut cache_ids = Vec::new();
    for id in ids {
        if junk::is_info(id) {
            continue;
        }
        if !junk::is_cleanable(id) {
            return Err(format!("{id} is not a cleanup item."));
        }
        cache_ids.push(id.clone());
    }
    let mut removal = if cache_ids.is_empty() {
        Removal {
            result: RemoveResult {
                recycled: false,
                ..RemoveResult::default()
            },
            removed_paths: Vec::new(),
        }
    } else {
        let mut removal = junk::clean(&cache_ids, true, &guard)?;
        removal.result.recycled = false;
        removal
    };
    let extra = dedupe(paths);
    if !extra.is_empty() {
        let gone = crate::storage::remove::remove(&extra, true, &guard, false, |path| {
            walk::measure(path).0
        });
        removal.result.absorb(gone.result);
        removal.result.recycled = false;
        removal.removed_paths.extend(gone.removed_paths);
    }
    storage.forget(&removal.removed_paths);
    Ok(removal.result)
}

#[tauri::command]
pub async fn cleaner_scan() -> Result<CleanerScan, String> {
    blocking(|| Ok(scan())).await
}

#[tauri::command]
pub async fn cleaner_measure(paths: Vec<String>) -> Result<Vec<CleanerMeasured>, String> {
    blocking(move || {
        Ok(paths
            .into_iter()
            .map(|path| {
                let (size, files) = walk::measure(path.trim());
                CleanerMeasured {
                    path,
                    size,
                    files: u64::from(files),
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn cleaner_wipe(
    app: AppHandle,
    storage: State<'_, Storage>,
    ids: Vec<String>,
    paths: Vec<String>,
) -> Result<RemoveResult, String> {
    let storage = storage.inner().clone();
    blocking(move || wipe(&app, &storage, &ids, &paths)).await
}

#[cfg(test)]
mod tests {
    use super::classify;
    use crate::storage::remove::Guard;

    #[test]
    fn a_build_folder_is_classified_and_the_profile_root_is_refused() {
        let with = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            classify("node_modules", &with(&["package.json", "node_modules"]))
                .map(|(_, label)| label),
            Some("Node packages")
        );
        assert!(classify("target", &with(&["README.md"])).is_none());
        assert_eq!(
            classify("target", &with(&["Cargo.toml"])).map(|(_, label)| label),
            Some("Rust build output")
        );
        assert!(classify("build", &with(&["src"])).is_none());
        assert_eq!(
            classify("dist", &with(&["package.json"])).map(|(_, label)| label),
            Some("JavaScript build output")
        );

        let guard = Guard::with(r"C:\Windows".into(), vec![r"C:\Users\Ada".into()], vec![]);
        assert!(guard.refusal(r"C:\Users\Ada", false).is_some());
        assert!(
            guard
                .refusal(r"C:\Users\Ada\app\node_modules", false)
                .is_none()
        );
    }
}
