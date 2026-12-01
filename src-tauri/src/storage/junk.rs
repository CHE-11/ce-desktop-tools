//! Known folders of temporary files and caches that are safe to clear, and
//! large system files that can only be shrunk through Windows settings.

use rayon::prelude::*;
use serde::Serialize;

use super::remove::{self, Guard, Removal, RemoveResult};
use super::walk;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    /// Deletes what is inside each folder, or the file itself.
    Clean,
    EmptyRecycleBin,
    /// Shown with its size and how to shrink it. Nothing is deleted from here.
    Info,
}

struct Spec {
    id: &'static str,
    category: &'static str,
    label: &'static str,
    description: &'static str,
    safety: &'static str,
    admin: bool,
    action: Action,
    /// `%VAR%` is an environment variable and a `*` part matches every folder at that level.
    paths: &'static [&'static str],
    /// When set, only files in the folder whose names start with one of these are cleaned.
    only: &'static [&'static str],
}

const fn spec(
    id: &'static str,
    category: &'static str,
    label: &'static str,
    description: &'static str,
    safety: &'static str,
    admin: bool,
    paths: &'static [&'static str],
) -> Spec {
    Spec {
        id,
        category,
        label,
        description,
        safety,
        admin,
        action: Action::Clean,
        paths,
        only: &[],
    }
}

const BROWSER_NOTE: &str = "Pages load a little slower the first time. Close the browser first, or files it has open are skipped.";
const APP_NOTE: &str =
    "The app rebuilds its cache. Close it first, or files it has open are skipped.";
const PACKAGE_NOTE: &str = "Packages download again the next time a project needs them.";

const SPECS: &[Spec] = &[
    spec(
        "user-temp",
        "windows",
        "Your temporary files",
        "Files apps left in your temp folder. Files still in use are skipped.",
        "safe",
        false,
        &["%TEMP%"],
    ),
    spec(
        "windows-temp",
        "windows",
        "Windows temporary files",
        "Temporary files from installers and Windows services.",
        "safe",
        true,
        &["%SystemRoot%\\Temp"],
    ),
    spec(
        "update-cache",
        "windows",
        "Windows Update downloads",
        "Update files that are already installed. Windows downloads them again if it needs them.",
        "safe",
        true,
        &["%SystemRoot%\\SoftwareDistribution\\Download"],
    ),
    spec(
        "delivery-optimization",
        "windows",
        "Delivery Optimization cache",
        "Update pieces Windows keeps to share with other PCs.",
        "safe",
        true,
        &[
            "%SystemRoot%\\ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache",
        ],
    ),
    spec(
        "user-crash-dumps",
        "windows",
        "App crash dumps",
        "Memory dumps saved when apps crashed. Only useful for sending to a developer.",
        "safe",
        false,
        &["%LOCALAPPDATA%\\CrashDumps"],
    ),
    spec(
        "system-crash-dumps",
        "windows",
        "Windows crash dumps",
        "Memory dumps from blue screens.",
        "safe",
        true,
        &[
            "%SystemRoot%\\Minidump",
            "%SystemRoot%\\MEMORY.DMP",
            "%SystemRoot%\\LiveKernelReports",
        ],
    ),
    spec(
        "user-error-reports",
        "windows",
        "Your error reports",
        "Problem reports that were already sent, or never will be.",
        "safe",
        false,
        &[
            "%LOCALAPPDATA%\\Microsoft\\Windows\\WER\\ReportArchive",
            "%LOCALAPPDATA%\\Microsoft\\Windows\\WER\\ReportQueue",
        ],
    ),
    spec(
        "system-error-reports",
        "windows",
        "Windows error reports",
        "Problem reports from Windows and services.",
        "safe",
        true,
        &[
            "%ProgramData%\\Microsoft\\Windows\\WER\\ReportArchive",
            "%ProgramData%\\Microsoft\\Windows\\WER\\ReportQueue",
        ],
    ),
    Spec {
        id: "thumbnails",
        category: "windows",
        label: "Thumbnail and icon cache",
        description: "Explorer rebuilds these. Files Explorer has open are skipped.",
        safety: "safe",
        admin: false,
        action: Action::Clean,
        paths: &["%LOCALAPPDATA%\\Microsoft\\Windows\\Explorer"],
        only: &["thumbcache_", "iconcache_"],
    },
    spec(
        "shader-cache",
        "windows",
        "Graphics shader cache",
        "Games and apps rebuild these. The first launch can take a little longer.",
        "safe",
        false,
        &[
            "%LOCALAPPDATA%\\D3DSCache",
            "%LOCALAPPDATA%\\NVIDIA\\DXCache",
            "%LOCALAPPDATA%\\NVIDIA\\GLCache",
            "%LOCALAPPDATA%\\AMD\\DxCache",
            "%LOCALAPPDATA%\\AMD\\DxcCache",
            "%LOCALAPPDATA%\\AMD\\GLCache",
        ],
    ),
    spec(
        "cbs-logs",
        "windows",
        "Windows servicing logs",
        "Logs from installing updates and Windows features.",
        "review",
        true,
        &["%SystemRoot%\\Logs\\CBS"],
    ),
    Spec {
        id: "recycle-bin",
        category: "windows",
        label: "Recycle Bin",
        description: "Everything in the Recycle Bin on every drive. This cannot be undone.",
        safety: "review",
        admin: false,
        action: Action::EmptyRecycleBin,
        paths: &[],
        only: &[],
    },
    spec(
        "edge-cache",
        "browsers",
        "Microsoft Edge cache",
        BROWSER_NOTE,
        "safe",
        false,
        &[
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\*\\GPUCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\ShaderCache",
            "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data\\GrShaderCache",
        ],
    ),
    spec(
        "chrome-cache",
        "browsers",
        "Google Chrome cache",
        BROWSER_NOTE,
        "safe",
        false,
        &[
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\GPUCache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\ShaderCache",
            "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\GrShaderCache",
        ],
    ),
    spec(
        "brave-cache",
        "browsers",
        "Brave cache",
        BROWSER_NOTE,
        "safe",
        false,
        &[
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\Cache",
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\Code Cache",
            "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\User Data\\*\\GPUCache",
        ],
    ),
    spec(
        "firefox-cache",
        "browsers",
        "Firefox cache",
        BROWSER_NOTE,
        "safe",
        false,
        &["%LOCALAPPDATA%\\Mozilla\\Firefox\\Profiles\\*\\cache2"],
    ),
    spec(
        "vscode-cache",
        "apps",
        "Visual Studio Code cache",
        APP_NOTE,
        "safe",
        false,
        &[
            "%APPDATA%\\Code\\Cache",
            "%APPDATA%\\Code\\CachedData",
            "%APPDATA%\\Code\\CachedExtensionVSIXs",
            "%APPDATA%\\Code\\Code Cache",
            "%APPDATA%\\Code\\GPUCache",
        ],
    ),
    spec(
        "cursor-cache",
        "apps",
        "Cursor cache",
        APP_NOTE,
        "safe",
        false,
        &[
            "%APPDATA%\\Cursor\\Cache",
            "%APPDATA%\\Cursor\\CachedData",
            "%APPDATA%\\Cursor\\CachedExtensionVSIXs",
            "%APPDATA%\\Cursor\\Code Cache",
            "%APPDATA%\\Cursor\\GPUCache",
        ],
    ),
    spec(
        "discord-cache",
        "apps",
        "Discord cache",
        APP_NOTE,
        "safe",
        false,
        &[
            "%APPDATA%\\discord\\Cache",
            "%APPDATA%\\discord\\Code Cache",
            "%APPDATA%\\discord\\GPUCache",
        ],
    ),
    spec(
        "teams-cache",
        "apps",
        "Microsoft Teams (classic) cache",
        APP_NOTE,
        "safe",
        false,
        &[
            "%APPDATA%\\Microsoft\\Teams\\Cache",
            "%APPDATA%\\Microsoft\\Teams\\Code Cache",
            "%APPDATA%\\Microsoft\\Teams\\GPUCache",
            "%APPDATA%\\Microsoft\\Teams\\Service Worker\\CacheStorage",
        ],
    ),
    spec(
        "spotify-cache",
        "apps",
        "Spotify cache",
        "Songs Spotify streamed before. Downloaded playlists are kept.",
        "safe",
        false,
        &["%LOCALAPPDATA%\\Spotify\\Storage"],
    ),
    spec(
        "npm-cache",
        "dev",
        "npm cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%LOCALAPPDATA%\\npm-cache"],
    ),
    spec(
        "pnpm-store",
        "dev",
        "pnpm store",
        "Projects that link to the store install their packages again.",
        "review",
        false,
        &["%LOCALAPPDATA%\\pnpm\\store", "%LOCALAPPDATA%\\pnpm-cache"],
    ),
    spec(
        "yarn-cache",
        "dev",
        "Yarn cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%LOCALAPPDATA%\\Yarn\\Cache"],
    ),
    spec(
        "pip-cache",
        "dev",
        "pip cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%LOCALAPPDATA%\\pip\\cache"],
    ),
    spec(
        "uv-cache",
        "dev",
        "uv cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%LOCALAPPDATA%\\uv\\cache"],
    ),
    spec(
        "cargo-cache",
        "dev",
        "Cargo registry cache",
        PACKAGE_NOTE,
        "review",
        false,
        &[
            "%USERPROFILE%\\.cargo\\registry\\cache",
            "%USERPROFILE%\\.cargo\\registry\\src",
            "%USERPROFILE%\\.cargo\\git\\checkouts",
        ],
    ),
    spec(
        "nuget-cache",
        "dev",
        "NuGet HTTP cache",
        PACKAGE_NOTE,
        "review",
        false,
        &[
            "%LOCALAPPDATA%\\NuGet\\v3-cache",
            "%LOCALAPPDATA%\\NuGet\\Cache",
        ],
    ),
    spec(
        "gradle-cache",
        "dev",
        "Gradle cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%USERPROFILE%\\.gradle\\caches"],
    ),
    spec(
        "go-cache",
        "dev",
        "Go build cache",
        "Go rebuilds what it needs.",
        "review",
        false,
        &["%LOCALAPPDATA%\\go-build"],
    ),
    spec(
        "bun-cache",
        "dev",
        "Bun cache",
        PACKAGE_NOTE,
        "review",
        false,
        &["%USERPROFILE%\\.bun\\install\\cache"],
    ),
    Spec {
        id: "windows-old",
        category: "system",
        label: "Previous Windows installation",
        description: "Lets you go back to the last version of Windows. To remove it, run Disk Cleanup as administrator and pick Previous Windows installation(s).",
        safety: "info",
        admin: true,
        action: Action::Info,
        paths: &["%SystemDrive%\\Windows.old"],
        only: &[],
    },
    Spec {
        id: "hibernation",
        category: "system",
        label: "Hibernation file",
        description: "Holds memory while the PC hibernates. Run powercfg /h off in an administrator terminal to remove it. That also turns off Fast Startup.",
        safety: "info",
        admin: true,
        action: Action::Info,
        paths: &["%SystemDrive%\\hiberfil.sys"],
        only: &[],
    },
    Spec {
        id: "pagefile",
        category: "system",
        label: "Page file",
        description: "Windows uses this as extra memory. Change its size in System > About > Advanced system settings > Performance > Virtual memory.",
        safety: "info",
        admin: true,
        action: Action::Info,
        paths: &["%SystemDrive%\\pagefile.sys", "%SystemDrive%\\swapfile.sys"],
        only: &[],
    },
];

fn category_label(category: &str) -> &'static str {
    match category {
        "windows" => "Windows",
        "browsers" => "Browsers",
        "apps" => "App caches",
        "dev" => "Package manager caches",
        _ => "Large system files",
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JunkItem {
    pub id: String,
    pub category: String,
    pub category_label: String,
    pub label: String,
    pub description: String,
    pub paths: Vec<String>,
    pub size: u64,
    pub files: u64,
    /// `safe`, `review`, or `info`.
    pub safety: String,
    pub requires_admin: bool,
    /// `clean`, `empty-bin`, or `info`.
    pub action: String,
}

pub(super) fn expand_vars(template: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        let value = std::env::var(&after[..end])
            .ok()
            .filter(|value| !value.is_empty())?;
        out.push_str(value.trim_end_matches('\\'));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Every existing path a template names, with `*` parts filled in.
fn expand(template: &str) -> Vec<String> {
    let Some(path) = expand_vars(template) else {
        return Vec::new();
    };
    let mut current = vec![String::new()];
    for part in path.split('\\') {
        let mut next = Vec::new();
        for base in current {
            if part == "*" {
                if let Ok(entries) = walk::read_dir(&base) {
                    for entry in entries
                        .into_iter()
                        .filter(|entry| entry.is_dir() && !entry.is_reparse())
                    {
                        next.push(format!("{base}\\{}", entry.name));
                    }
                }
            } else if base.is_empty() {
                next.push(part.to_string());
            } else {
                next.push(format!("{base}\\{part}"));
            }
        }
        current = next;
    }
    current
        .into_iter()
        .filter(|path| walk::stat(path).is_some())
        .collect()
}

/// What cleaning a spec would remove: the files themselves, or what is inside each folder.
fn targets(spec: &Spec) -> Vec<String> {
    let mut targets = Vec::new();
    for path in spec.paths.iter().flat_map(|template| expand(template)) {
        let Some(entry) = walk::stat(&path) else {
            continue;
        };
        if !entry.is_dir() {
            targets.push(path);
            continue;
        }
        let Ok(children) = walk::read_dir(&path) else {
            continue;
        };
        for child in children {
            let lower = child.name.to_ascii_lowercase();
            if spec.only.is_empty() || spec.only.iter().any(|prefix| lower.starts_with(prefix)) {
                targets.push(format!("{path}\\{}", child.name));
            }
        }
    }
    targets
}

fn measure_spec(spec: &Spec) -> JunkItem {
    let paths: Vec<String> = spec
        .paths
        .iter()
        .flat_map(|template| expand(template))
        .collect();
    let (size, files) = match spec.action {
        Action::EmptyRecycleBin => remove::recycle_bin_size(),
        Action::Info => paths
            .iter()
            .map(|path| walk::measure(path))
            .fold((0, 0), |(size, files), (more, count)| {
                (size + more, files + u64::from(count))
            }),
        Action::Clean => targets(spec)
            .iter()
            .map(|path| walk::measure(path))
            .fold((0, 0), |(size, files), (more, count)| {
                (size + more, files + u64::from(count))
            }),
    };
    JunkItem {
        id: spec.id.into(),
        category: spec.category.into(),
        category_label: category_label(spec.category).into(),
        label: spec.label.into(),
        description: spec.description.into(),
        paths,
        size,
        files,
        safety: spec.safety.into(),
        requires_admin: spec.admin,
        action: match spec.action {
            Action::Clean => "clean",
            Action::EmptyRecycleBin => "empty-bin",
            Action::Info => "info",
        }
        .into(),
    }
}

/// Every known location that holds something, measured in parallel.
pub fn list() -> Vec<JunkItem> {
    SPECS
        .par_iter()
        .map(measure_spec)
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|item| item.size > 0 || item.action == "empty-bin")
        .collect()
}

pub fn clean(ids: &[String], permanent: bool, guard: &Guard) -> Result<Removal, String> {
    let mut result = RemoveResult {
        recycled: !permanent,
        ..RemoveResult::default()
    };
    let mut removed_paths = Vec::new();
    for id in ids {
        let spec = SPECS
            .iter()
            .find(|spec| spec.id == id)
            .ok_or_else(|| format!("{id} is not a cleanup item."))?;
        match spec.action {
            Action::Info => {}
            Action::EmptyRecycleBin => result.absorb(remove::empty_recycle_bin()?),
            Action::Clean => {
                let paths = targets(spec);
                let removal =
                    remove::remove(&paths, permanent, guard, true, |path| walk::measure(path).0);
                result.absorb(removal.result);
                removed_paths.extend(removal.removed_paths);
            }
        }
    }
    Ok(Removal {
        result,
        removed_paths,
    })
}

/// Info-only specs are shown and never cleaned.
pub(crate) fn is_info(id: &str) -> bool {
    SPECS
        .iter()
        .any(|spec| spec.id == id && matches!(spec.action, Action::Info))
}

/// A cache id Cleaner may pass to [`clean`]. Info-only specs are left out.
pub(crate) fn is_cleanable(id: &str) -> bool {
    SPECS
        .iter()
        .any(|spec| spec.id == id && !matches!(spec.action, Action::Info))
}

#[cfg(test)]
mod tests {
    use super::{SPECS, expand_vars};

    #[test]
    fn templates_fill_in_environment_variables() {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            assert_eq!(
                expand_vars("%USERPROFILE%\\.cargo"),
                Some(format!("{}\\.cargo", profile.trim_end_matches('\\')))
            );
        }
        assert_eq!(expand_vars("%CE_STORAGE_NOT_SET_ANYWHERE%\\x"), None);
    }

    #[test]
    fn every_item_has_a_unique_id_and_a_location() {
        let mut ids: Vec<&str> = SPECS.iter().map(|spec| spec.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SPECS.len());
        assert!(
            SPECS
                .iter()
                .all(|spec| spec.id == "recycle-bin" || !spec.paths.is_empty())
        );
    }
}
