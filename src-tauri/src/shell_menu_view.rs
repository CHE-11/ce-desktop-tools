//! Static Explorer context-menu verb viewer & manager (like NirSoft ShellMenuView).
//!
//! Scans `Software\Classes` in `HKLM` and `HKCU` for `shell\<verb>` entries across
//! common targets (`*`, `Directory`, `Folder`, `Drive`, etc.), file types/ProgIDs,
//! `SystemFileAssociations`, and `Applications`. Uses Windows's built-in
//! `LegacyDisable` value to disable/enable verbs without deleting registry keys,
//! and supports toggling `Extended` (Shift+Right-Click only).

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellMenuScope {
    User,
    Machine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellMenuCategory {
    Common,
    FileType,
    SystemAssoc,
    Application,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellMenuItem {
    pub id: String,
    pub menu_name: String,
    pub menu_text: String,
    pub file_type: String,
    pub file_type_description: String,
    pub extensions: Vec<String>,
    pub command: String,
    pub executable: String,
    pub publisher: String,
    pub description: String,
    pub is_microsoft: bool,
    pub enabled: bool,
    pub extended: bool,
    pub scope: ShellMenuScope,
    pub category: ShellMenuCategory,
    pub registry_key: String,
    pub needs_admin: bool,
    pub file_missing: bool,
}

const ADMIN_NEEDED: &str = "Windows needs administrator rights to change machine-wide context menu entries. Restart the app as administrator and try again.";

pub fn list() -> Result<Vec<ShellMenuItem>, String> {
    imp::list()
}

pub fn set_enabled(id: &str, enabled: bool) -> Result<(), String> {
    imp::set_flag(id, "LegacyDisable", !enabled)
}

pub fn set_extended(id: &str, extended: bool) -> Result<(), String> {
    imp::set_flag(id, "Extended", extended)
}

pub fn open_in_regedit(registry_key: &str) -> Result<(), String> {
    imp::open_in_regedit(registry_key)
}

pub(crate) fn encode_id(scope: ShellMenuScope, subkey: &str) -> String {
    let prefix = match scope {
        ShellMenuScope::User => "hkcu",
        ShellMenuScope::Machine => "hklm",
    };
    format!("{prefix}|{subkey}")
}

pub(crate) fn parse_id(id: &str) -> Option<(ShellMenuScope, &str)> {
    let (prefix, subkey) = id.split_once('|')?;
    if subkey.is_empty() {
        return None;
    }
    let scope = match prefix {
        "hkcu" => ShellMenuScope::User,
        "hklm" => ShellMenuScope::Machine,
        _ => return None,
    };
    Some((scope, subkey))
}

pub(crate) fn strip_accelerators(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

pub(crate) fn expand_env_vars(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty() {
                if let Ok(value) = std::env::var(name) {
                    result.push_str(&value);
                } else {
                    result.push('%');
                    result.push_str(name);
                    result.push('%');
                }
                rest = &after[end + 1..];
                continue;
            }
        }
        result.push('%');
        rest = after;
    }
    result.push_str(rest);
    result
}

/// Extracts the program path from a shell command line such as
/// `"C:\Program Files\App\app.exe" "%1"` or `rundll32.exe shell32.dll,...`.
pub(crate) fn extract_command_executable(command: &str) -> String {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let raw = if let Some(after_quote) = trimmed.strip_prefix('"') {
        after_quote
            .split_once('"')
            .map(|(head, _)| head)
            .unwrap_or(after_quote)
            .to_string()
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if let Some(exe_end) = [".exe", ".bat", ".cmd", ".com", ".msc", ".dll"]
            .iter()
            .filter_map(|ext| {
                lower.find(ext).and_then(|pos| {
                    let after = pos + ext.len();
                    let next = trimmed.as_bytes().get(after).copied();
                    match next {
                        None | Some(b' ') | Some(b'\t') | Some(b',') => Some(after),
                        _ => None,
                    }
                })
            })
            .min()
        {
            trimmed[..exe_end].to_string()
        } else {
            trimmed
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        }
    };
    resolve_program_path(&expand_env_vars(&raw))
}

pub(crate) fn resolve_program_path(program: &str) -> String {
    let mut program = program.trim().trim_matches('"').to_string();
    if let Some(rest) = program.strip_prefix("\\??\\") {
        program = rest.to_string();
    }
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let lower = program.to_ascii_lowercase();
    if lower.starts_with("\\systemroot\\") {
        program = format!("{system_root}{}", &program["\\systemroot".len()..]);
    } else if lower.starts_with("system32\\") || lower.starts_with("syswow64\\") {
        program = format!("{system_root}\\{program}");
    }
    if program.is_empty() || program.contains(['\\', '/']) {
        return program;
    }
    let names = if program.contains('.') {
        vec![program.clone()]
    } else {
        vec![format!("{program}.exe"), program.clone()]
    };
    let mut folders = vec![
        std::path::PathBuf::from(&system_root).join("System32"),
        std::path::PathBuf::from(&system_root),
    ];
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    for folder in folders {
        for name in &names {
            let candidate = folder.join(name);
            if candidate.is_file() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    program
}

pub(crate) fn normalize_regedit_key(registry_key: &str) -> String {
    let trimmed = registry_key.trim().trim_start_matches('\\');
    if let Some(rest) = trimmed.strip_prefix("HKLM\\") {
        format!("Computer\\HKEY_LOCAL_MACHINE\\{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("HKCU\\") {
        format!("Computer\\HKEY_CURRENT_USER\\{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("HKCR\\") {
        format!("Computer\\HKEY_CLASSES_ROOT\\{rest}")
    } else if trimmed.starts_with("HKEY_") {
        format!("Computer\\{trimmed}")
    } else {
        trimmed.to_string()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::ShellMenuItem;

    pub fn list() -> Result<Vec<ShellMenuItem>, String> {
        Err("Shell Menu Viewer only works on Windows.".into())
    }

    pub fn set_flag(_id: &str, _value_name: &str, _present: bool) -> Result<(), String> {
        Err("Shell Menu Viewer only works on Windows.".into())
    }

    pub fn open_in_regedit(_registry_key: &str) -> Result<(), String> {
        Err("Regedit is only available on Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use std::collections::{HashMap, HashSet};
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY,
    };

    use super::{
        ADMIN_NEEDED, ShellMenuCategory, ShellMenuItem, ShellMenuScope, encode_id,
        extract_command_executable, normalize_regedit_key, parse_id, strip_accelerators,
    };
    use crate::desktop_app_details::{FileVersionMetadata, read_file_metadata};

    const COMMON_TARGETS: &[(&str, &str)] = &[
        ("*", "All Files"),
        ("AllFilesystemObjects", "All Files & Folders"),
        ("Directory", "Folders"),
        ("Directory\\Background", "Folder Background"),
        ("Folder", "Shell Folders"),
        ("Drive", "Drives"),
        ("DesktopBackground", "Desktop Background"),
        ("LibraryFolder\\Background", "Library Background"),
    ];

    const SKIPPED_CLASS_ROOTS: &[&str] = &[
        "*",
        "AllFilesystemObjects",
        "Directory",
        "Folder",
        "Drive",
        "DesktopBackground",
        "LibraryFolder",
        "SystemFileAssociations",
        "Applications",
        "CLSID",
        "Interface",
        "TypeLib",
        "AppID",
        "WOW6432Node",
        "DirectShow",
        "Media Type",
        "Mime",
    ];

    fn root(scope: ShellMenuScope) -> RegKey {
        match scope {
            ShellMenuScope::User => RegKey::predef(HKEY_CURRENT_USER),
            ShellMenuScope::Machine => RegKey::predef(HKEY_LOCAL_MACHINE),
        }
    }

    fn scope_prefix(scope: ShellMenuScope) -> &'static str {
        match scope {
            ShellMenuScope::User => "HKCU",
            ShellMenuScope::Machine => "HKLM",
        }
    }

    fn read_flags(scope: ShellMenuScope) -> u32 {
        match scope {
            ShellMenuScope::User => KEY_READ,
            ShellMenuScope::Machine => KEY_READ | KEY_WOW64_64KEY,
        }
    }

    fn write_flags(scope: ShellMenuScope) -> u32 {
        match scope {
            ShellMenuScope::User => KEY_READ | KEY_SET_VALUE,
            ShellMenuScope::Machine => KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY,
        }
    }

    pub fn list() -> Result<Vec<ShellMenuItem>, String> {
        let mut ext_to_progid: HashMap<String, String> = HashMap::new();
        let mut progid_exts: HashMap<String, Vec<String>> = HashMap::new();
        let mut progid_desc: HashMap<String, String> = HashMap::new();

        for scope in [ShellMenuScope::Machine, ShellMenuScope::User] {
            let Ok(classes) =
                root(scope).open_subkey_with_flags("Software\\Classes", read_flags(scope))
            else {
                continue;
            };
            for key_name in classes.enum_keys().flatten() {
                if key_name.starts_with('.') {
                    if let Ok(ext_key) =
                        classes.open_subkey_with_flags(&key_name, read_flags(scope))
                    {
                        if let Ok(progid) = ext_key.get_value::<String, _>("") {
                            let progid = progid.trim().to_string();
                            if !progid.is_empty() {
                                ext_to_progid.insert(key_name.to_lowercase(), progid.clone());
                                progid_exts
                                    .entry(progid.to_lowercase())
                                    .or_default()
                                    .push(key_name.clone());
                            }
                        }
                    }
                } else if !key_name.eq_ignore_ascii_case("CLSID")
                    && !key_name.eq_ignore_ascii_case("Interface")
                    && !key_name.eq_ignore_ascii_case("TypeLib")
                {
                    if let Ok(sub) = classes.open_subkey_with_flags(&key_name, read_flags(scope)) {
                        if let Ok(desc) = sub.get_value::<String, _>("") {
                            let desc = desc.trim().to_string();
                            if !desc.is_empty() {
                                progid_desc.insert(key_name.to_lowercase(), desc);
                            }
                        }
                    }
                }
            }
        }
        for exts in progid_exts.values_mut() {
            exts.sort();
            exts.dedup();
        }

        let mut meta_cache: HashMap<String, FileVersionMetadata> = HashMap::new();
        let mut items = Vec::new();
        let mut seen_ids = HashSet::new();

        for scope in [ShellMenuScope::User, ShellMenuScope::Machine] {
            let Ok(classes) =
                root(scope).open_subkey_with_flags("Software\\Classes", read_flags(scope))
            else {
                continue;
            };

            // 1. Common shell targets
            for &(target, label) in COMMON_TARGETS {
                let shell_path = format!("{target}\\shell");
                if let Ok(shell_key) =
                    classes.open_subkey_with_flags(&shell_path, read_flags(scope))
                {
                    collect_verbs(
                        &shell_key,
                        scope,
                        ShellMenuCategory::Common,
                        target,
                        target,
                        label,
                        Vec::new(),
                        &mut meta_cache,
                        &mut seen_ids,
                        &mut items,
                    );
                }
            }

            // 2. SystemFileAssociations\<type>\shell
            if let Ok(sfa) =
                classes.open_subkey_with_flags("SystemFileAssociations", read_flags(scope))
            {
                for assoc in sfa.enum_keys().flatten() {
                    if let Ok(shell_key) =
                        sfa.open_subkey_with_flags(format!("{assoc}\\shell"), read_flags(scope))
                    {
                        let target = format!("SystemFileAssociations\\{assoc}");
                        let exts = if assoc.starts_with('.') {
                            vec![assoc.clone()]
                        } else {
                            Vec::new()
                        };
                        let desc = if assoc.starts_with('.') {
                            format!("{assoc} system association")
                        } else {
                            format!("{assoc} perceived type")
                        };
                        collect_verbs(
                            &shell_key,
                            scope,
                            ShellMenuCategory::SystemAssoc,
                            &target,
                            &assoc,
                            &desc,
                            exts,
                            &mut meta_cache,
                            &mut seen_ids,
                            &mut items,
                        );
                    }
                }
            }

            // 3. Applications\<exe>\shell
            if let Ok(apps) = classes.open_subkey_with_flags("Applications", read_flags(scope)) {
                for app_name in apps.enum_keys().flatten() {
                    if let Ok(shell_key) =
                        apps.open_subkey_with_flags(format!("{app_name}\\shell"), read_flags(scope))
                    {
                        let target = format!("Applications\\{app_name}");
                        collect_verbs(
                            &shell_key,
                            scope,
                            ShellMenuCategory::Application,
                            &target,
                            &app_name,
                            &format!("Application ({app_name})"),
                            Vec::new(),
                            &mut meta_cache,
                            &mut seen_ids,
                            &mut items,
                        );
                    }
                }
            }

            // 4. File types / ProgIDs / Extensions
            for key_name in classes.enum_keys().flatten() {
                if SKIPPED_CLASS_ROOTS
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&key_name))
                {
                    continue;
                }
                let Ok(shell_key) =
                    classes.open_subkey_with_flags(format!("{key_name}\\shell"), read_flags(scope))
                else {
                    continue;
                };
                let lower = key_name.to_lowercase();
                let mut exts = progid_exts.get(&lower).cloned().unwrap_or_default();
                if key_name.starts_with('.')
                    && !exts.iter().any(|e| e.eq_ignore_ascii_case(&key_name))
                {
                    exts.insert(0, key_name.clone());
                }
                let file_type_description = progid_desc
                    .get(&lower)
                    .cloned()
                    .or_else(|| {
                        ext_to_progid
                            .get(&lower)
                            .and_then(|pid| progid_desc.get(&pid.to_lowercase()).cloned())
                    })
                    .unwrap_or_else(|| key_name.clone());

                collect_verbs(
                    &shell_key,
                    scope,
                    ShellMenuCategory::FileType,
                    &key_name,
                    &key_name,
                    &file_type_description,
                    exts,
                    &mut meta_cache,
                    &mut seen_ids,
                    &mut items,
                );
            }
        }

        items.sort_by(|a, b| {
            a.menu_text
                .to_lowercase()
                .cmp(&b.menu_text.to_lowercase())
                .then_with(|| a.file_type.to_lowercase().cmp(&b.file_type.to_lowercase()))
        });
        Ok(items)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_verbs(
        shell_key: &RegKey,
        scope: ShellMenuScope,
        category: ShellMenuCategory,
        target_subkey: &str,
        file_type: &str,
        file_type_description: &str,
        extensions: Vec<String>,
        meta_cache: &mut HashMap<String, FileVersionMetadata>,
        seen_ids: &mut HashSet<String>,
        out: &mut Vec<ShellMenuItem>,
    ) {
        let flags = read_flags(scope);
        let system_root = std::env::var("SystemRoot")
            .unwrap_or_else(|_| "C:\\Windows".into())
            .to_lowercase();

        for verb_name in shell_key.enum_keys().flatten() {
            let Ok(verb_key) = shell_key.open_subkey_with_flags(&verb_name, flags) else {
                continue;
            };
            let rel_subkey = format!("{target_subkey}\\shell\\{verb_name}");
            let id = encode_id(scope, &rel_subkey);
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            let raw_label = verb_key
                .get_value::<String, _>("MUIVerb")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    verb_key
                        .get_value::<String, _>("")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_else(|| verb_name.clone());
            let resolved_label = resolve_indirect_string(&raw_label);
            let menu_text = {
                let stripped = strip_accelerators(&resolved_label);
                if stripped.is_empty() {
                    verb_name.clone()
                } else {
                    stripped
                }
            };

            let command = verb_key
                .open_subkey_with_flags("command", flags)
                .ok()
                .and_then(|cmd_key| {
                    cmd_key
                        .get_value::<String, _>("")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            cmd_key
                                .get_value::<String, _>("DelegateExecute")
                                .ok()
                                .map(|clsid| format!("COM DelegateExecute {clsid}"))
                        })
                })
                .or_else(|| {
                    verb_key
                        .open_subkey_with_flags("DropTarget", flags)
                        .ok()
                        .and_then(|dt| dt.get_value::<String, _>("Clsid").ok())
                        .map(|clsid| format!("COM DropTarget {clsid}"))
                })
                .or_else(|| {
                    verb_key
                        .get_value::<String, _>("SubCommands")
                        .ok()
                        .map(|_| "Cascading submenu".to_string())
                })
                .unwrap_or_default();

            let executable = if command.starts_with("COM ") || command == "Cascading submenu" {
                String::new()
            } else {
                extract_command_executable(&command)
            };

            let file_missing = !executable.is_empty() && !Path::new(&executable).exists();

            let meta = if !executable.is_empty() && !file_missing {
                let cache_key = executable.to_lowercase();
                meta_cache
                    .entry(cache_key)
                    .or_insert_with(|| read_file_metadata(Path::new(&executable)))
                    .clone()
            } else {
                FileVersionMetadata::default()
            };

            let publisher = meta.company.unwrap_or_default();
            let description = meta.description.or(meta.product).unwrap_or_default();
            let exe_lower = executable.to_lowercase();
            let is_microsoft = publisher.to_ascii_lowercase().contains("microsoft")
                || (!exe_lower.is_empty() && exe_lower.starts_with(&system_root))
                || (executable.is_empty() && command.starts_with("COM "));

            let enabled = verb_key.get_raw_value("LegacyDisable").is_err();
            let extended = verb_key.get_raw_value("Extended").is_ok();
            let registry_key = format!("{}\\Software\\Classes\\{rel_subkey}", scope_prefix(scope));

            out.push(ShellMenuItem {
                id,
                menu_name: verb_name,
                menu_text,
                file_type: file_type.to_string(),
                file_type_description: file_type_description.to_string(),
                extensions: extensions.clone(),
                command,
                executable,
                publisher,
                description,
                is_microsoft,
                enabled,
                extended,
                scope,
                category,
                registry_key,
                needs_admin: scope == ShellMenuScope::Machine,
                file_missing,
            });
        }
    }

    pub fn set_flag(id: &str, value_name: &str, present: bool) -> Result<(), String> {
        let (scope, subkey) =
            parse_id(id).ok_or_else(|| "That context menu entry isn't recognised.".to_string())?;
        let full_path = format!("Software\\Classes\\{subkey}");
        let key = root(scope)
            .open_subkey_with_flags(&full_path, write_flags(scope))
            .map_err(|error| map_reg_error("Couldn't open the context menu registry key", error))?;
        if present {
            key.set_value(value_name, &"")
                .map_err(|error| map_reg_error("Couldn't update the context menu entry", error))
        } else {
            match key.delete_value(value_name) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(map_reg_error(
                    "Couldn't update the context menu entry",
                    error,
                )),
            }
        }
    }

    pub fn open_in_regedit(registry_key: &str) -> Result<(), String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};

        let normalized = normalize_regedit_key(registry_key);
        if normalized.is_empty() {
            return Err("No registry key is available for this entry.".into());
        }
        let regedit_key = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Applets\\Regedit")
            .map_err(|error| format!("Couldn't write Regedit LastKey: {error}"))?
            .0;
        regedit_key
            .set_value("LastKey", &normalized)
            .map_err(|error| format!("Couldn't save Regedit LastKey: {error}"))?;

        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("regedit.exe"),
                w!("-m"),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (code.0 as isize) <= 32 {
            return Err(format!(
                "Couldn't open Registry Editor (code {}).",
                code.0 as isize
            ));
        }
        Ok(())
    }

    fn map_reg_error(context: &str, error: std::io::Error) -> String {
        if error.raw_os_error() == Some(5) || error.kind() == std::io::ErrorKind::PermissionDenied {
            if crate::storage::is_admin() {
                "Windows protects this registry key, so even an administrator cannot change it here.".into()
            } else {
                ADMIN_NEEDED.into()
            }
        } else {
            format!("{context}: {error}")
        }
    }

    fn resolve_indirect_string(value: &str) -> String {
        let trimmed = value.trim();
        if !trimmed.starts_with('@') {
            return trimmed.to_string();
        }
        let source: Vec<u16> = trimmed.encode_utf16().chain(Some(0)).collect();
        let mut buffer = [0u16; 512];
        let hr = unsafe {
            SHLoadIndirectString(
                source.as_ptr(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                std::ptr::null_mut(),
            )
        };
        if hr == 0 {
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            let resolved = String::from_utf16_lossy(&buffer[..end]).trim().to_string();
            if !resolved.is_empty() {
                return resolved;
            }
        }
        trimmed.to_string()
    }

    #[link(name = "shlwapi")]
    unsafe extern "system" {
        fn SHLoadIndirectString(
            psz_source: *const u16,
            psz_out_buf: *mut u16,
            cch_out_buf: u32,
            ppv_reserved: *mut core::ffi::c_void,
        ) -> i32;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ShellMenuScope, encode_id, extract_command_executable, normalize_regedit_key, parse_id,
        strip_accelerators,
    };

    #[test]
    fn extracts_quoted_and_unquoted_command_executables() {
        assert_eq!(
            extract_command_executable("\"C:\\Program Files\\Tool\\tool.exe\" \"%1\""),
            "C:\\Program Files\\Tool\\tool.exe"
        );
        assert_eq!(
            extract_command_executable("C:\\Tools\\My App\\run.exe /open \"%1\""),
            "C:\\Tools\\My App\\run.exe"
        );
    }

    #[test]
    fn strips_menu_accelerators_and_keeps_escaped_ampersand() {
        assert_eq!(strip_accelerators("Open with &Code"), "Open with Code");
        assert_eq!(strip_accelerators("Copy && &Paste"), "Copy & Paste");
    }

    #[test]
    fn encodes_and_parses_ids_and_regedit_paths() {
        let id = encode_id(ShellMenuScope::Machine, "*\\shell\\VSCode");
        assert_eq!(id, "hklm|*\\shell\\VSCode");
        assert_eq!(
            parse_id(&id),
            Some((ShellMenuScope::Machine, "*\\shell\\VSCode"))
        );
        assert_eq!(
            normalize_regedit_key("HKLM\\Software\\Classes\\*\\shell\\VSCode"),
            "Computer\\HKEY_LOCAL_MACHINE\\Software\\Classes\\*\\shell\\VSCode"
        );
    }
}
