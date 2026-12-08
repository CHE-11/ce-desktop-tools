use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

const MAX_FILES: usize = 2_000;
const MAX_BYTES: u64 = 500 * 1024 * 1024;
const MAX_DEPTH: usize = 40;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileToolsEntry {
    pub path: String,
    pub name: String,
    pub relative_path: String,
}

/// The File Tools page lives in a cross-origin iframe. On Windows, Tauri's drop
/// target takes the files before that page can see them, so this script runs
/// inside the page and accepts the files from the shell.
pub fn install(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    install_bridge(window);
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
fn install_bridge(window: &tauri::WebviewWindow) {
    let installed = window.with_webview(|webview| unsafe {
        use webview2_com::{AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoTaskMemPWSTR};

        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let script = CoTaskMemPWSTR::from(include_str!("file_tools_bridge.js"));
        let handler =
            AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
        if let Err(error) =
            core.AddScriptToExecuteOnDocumentCreated(*script.as_ref().as_pcwstr(), &handler)
        {
            eprintln!("ce-desktop-tools file drop bridge did not install: {error}");
        }
    });
    if let Err(error) = installed {
        eprintln!("ce-desktop-tools file drop bridge did not install: {error}");
    }
}

pub fn expand(paths: Vec<String>) -> Result<Vec<FileToolsEntry>, String> {
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut seen = HashSet::new();
    for raw in paths {
        let path = PathBuf::from(raw.trim());
        if path.as_os_str().is_empty() {
            continue;
        }
        walk(&path, None, 0, &mut out, &mut total, &mut seen)?;
    }
    if out.is_empty() {
        return Err("No files were found in that drop.".into());
    }
    Ok(out)
}

fn walk(
    path: &Path,
    relative: Option<String>,
    depth: usize,
    out: &mut Vec<FileToolsEntry>,
    total: &mut u64,
    seen: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("That folder is nested too deeply.".into());
    }
    if !seen.insert(identity(path)) {
        return Ok(());
    }
    let meta = std::fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if meta.is_dir() {
        let prefix = relative.unwrap_or_else(|| file_name(path));
        let children =
            std::fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
        for child in children {
            let child = child.map_err(|error| format!("{}: {error}", path.display()))?;
            let child_path = child.path();
            let relative_path = format!("{prefix}/{}", file_name(&child_path));
            walk(
                &child_path,
                Some(relative_path),
                depth + 1,
                out,
                total,
                seen,
            )?;
        }
        return Ok(());
    }
    if !meta.is_file() {
        return Ok(());
    }
    let name = file_name(path);
    let relative_path = relative.unwrap_or_else(|| name.clone());
    *total += meta.len();
    if out.len() >= MAX_FILES {
        return Err("Choose 2,000 files or fewer.".into());
    }
    if *total > MAX_BYTES {
        return Err("These files are larger than 500 MB.".into());
    }
    out.push(FileToolsEntry {
        path: path.to_string_lossy().into_owned(),
        name,
        relative_path,
    });
    Ok(())
}

pub fn read(path: String) -> Result<Vec<u8>, String> {
    let path = PathBuf::from(path.trim());
    if path.as_os_str().is_empty() {
        return Err("There is no file to open.".into());
    }
    let meta = std::fs::metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file.", path.display()));
    }
    if meta.len() > MAX_BYTES {
        return Err("These files are larger than 500 MB.".into());
    }
    std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn identity(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "files".to_string())
}
