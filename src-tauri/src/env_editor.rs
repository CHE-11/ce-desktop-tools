//! Windows Environment Variables Editor (inspired by Rapid Environment Editor).
//!
//! Reads and writes System (`HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`)
//! and User (`HKCU\Environment`) variables with exact `REG_SZ` vs `REG_EXPAND_SZ` fidelity,
//! cycle-safe `%VAR%` expansion, path/duplicate/empty/shadow diagnostics, `WM_SETTINGCHANGE`
//! broadcast, `where`-style PATH executable lookup, and `.json`/`.reg` backup & import.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

const SYSTEM_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";
const USER_KEY: &str = "Environment";
const SYSTEM_REG_PATH: &str =
    "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";
const USER_REG_PATH: &str = "HKCU\\Environment";
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC;.PS1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvScope {
    User,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvValueKind {
    String,
    ExpandString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvEntryIssue {
    Missing,
    Duplicate,
    Empty,
    UnresolvedVar,
    ShouldBeExpand,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvPathItem {
    pub raw: String,
    pub expanded: String,
    pub exists: Option<bool>,
    pub is_duplicate: bool,
    pub is_empty: bool,
    pub unresolved_vars: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVarEntry {
    pub name: String,
    pub scope: EnvScope,
    pub kind: EnvValueKind,
    pub raw_value: String,
    pub expanded_value: String,
    pub is_list: bool,
    pub items: Vec<EnvPathItem>,
    pub single_exists: Option<bool>,
    pub unresolved_vars: Vec<String>,
    pub should_be_expand: bool,
    pub issues: Vec<EnvEntryIssue>,
    pub shadowed_by_user: bool,
    pub overrides_system: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectivePathItem {
    pub index: usize,
    pub scope: EnvScope,
    pub raw: String,
    pub expanded: String,
    pub exists: bool,
    pub is_duplicate: bool,
    pub is_empty: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvSnapshot {
    pub system: Vec<EnvVarEntry>,
    pub user: Vec<EnvVarEntry>,
    pub effective_path: Vec<EffectivePathItem>,
    pub is_admin: bool,
    pub issue_count: usize,
    pub system_registry_key: String,
    pub user_registry_key: String,
    /// Fully expanded values keyed by lowercase name, including process-only variables
    /// such as `APPDATA` and `USERPROFILE` that are not stored in either registry scope.
    pub expansion_vars: HashMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVarWrite {
    pub scope: EnvScope,
    pub name: String,
    pub original_name: Option<String>,
    pub kind: EnvValueKind,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhereMatch {
    pub path: String,
    pub dir: String,
    pub scope: EnvScope,
    pub priority: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvBackupVar {
    pub name: String,
    pub kind: EnvValueKind,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvBackupFile {
    pub version: u32,
    pub exported_at: String,
    pub system: Vec<EnvBackupVar>,
    pub user: Vec<EnvBackupVar>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub system_add: Vec<String>,
    pub system_change: Vec<String>,
    pub user_add: Vec<String>,
    pub user_change: Vec<String>,
    pub system_count: usize,
    pub user_count: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCheckRequest {
    pub dir: String,
    #[serde(default)]
    pub marker: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCheck {
    pub dir: String,
    /// `dir` with any `*` segment replaced by the newest matching folder name.
    pub resolved_dir: String,
    pub expanded: String,
    pub exists: bool,
    pub marker_exists: Option<bool>,
}

pub fn snapshot() -> Result<EnvSnapshot, String> {
    imp::snapshot()
}

pub fn check_paths(requests: Vec<PathCheckRequest>) -> Result<Vec<PathCheck>, String> {
    imp::check_paths(requests)
}

pub fn save_var(write: EnvVarWrite) -> Result<EnvSnapshot, String> {
    imp::save_var(write)
}

pub fn delete_var(scope: EnvScope, name: String) -> Result<EnvSnapshot, String> {
    imp::delete_var(scope, name)
}

pub fn where_in_path(query: String) -> Result<Vec<WhereMatch>, String> {
    imp::where_in_path(query)
}

pub fn export_backup(path: String, format: String) -> Result<String, String> {
    imp::export_backup(path, format)
}

pub fn preview_import(path: String) -> Result<ImportPreview, String> {
    imp::preview_import(path)
}

pub fn apply_import(
    path: String,
    include_system: bool,
    include_user: bool,
) -> Result<EnvSnapshot, String> {
    imp::apply_import(path, include_system, include_user)
}

pub(crate) fn contains_env_token(input: &str) -> bool {
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            if end > 0 && !after[..end].contains(['\\', '/', ' ']) {
                return true;
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    false
}

/// Expands `%VAR%` references using `map` (keys must be lowercase), guarding against cycles.
pub(crate) fn expand_tokens(input: &str, map: &HashMap<String, String>) -> (String, Vec<String>) {
    let mut current = input.to_string();
    let mut unresolved = Vec::new();
    let mut seen_unresolved = HashSet::new();

    for _depth in 0..8 {
        let mut next = String::with_capacity(current.len());
        let mut rest = current.as_str();
        let mut changed = false;

        while let Some(start) = rest.find('%') {
            next.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            if let Some(end) = after.find('%') {
                let token = &after[..end];
                if token.is_empty() || token.contains(['\\', '/', '\r', '\n']) {
                    next.push('%');
                    rest = after;
                    continue;
                }
                let lower = token.to_ascii_lowercase();
                if let Some(replacement) = map.get(&lower) {
                    // Avoid immediate self-recursion like PATH=%PATH%;...
                    if !replacement
                        .to_ascii_lowercase()
                        .contains(&format!("%{lower}%"))
                    {
                        next.push_str(replacement);
                        changed = true;
                        rest = &after[end + 1..];
                        continue;
                    }
                }
                if seen_unresolved.insert(lower) {
                    unresolved.push(token.to_string());
                }
                next.push('%');
                next.push_str(token);
                next.push('%');
                rest = &after[end + 1..];
            } else {
                next.push('%');
                rest = after;
                break;
            }
        }
        next.push_str(rest);
        current = next;
        if !changed {
            break;
        }
    }

    (current, unresolved)
}

/// Resolves a folder pattern such as `%ProgramFiles%\PostgreSQL\*\bin` to the newest
/// existing match. Returns the resolved raw form (tokens kept) and its expansion. Without a
/// match, the pattern itself is returned so the caller sees a folder that does not exist.
pub(crate) fn resolve_dir_pattern(raw: &str, map: &HashMap<String, String>) -> (String, String) {
    let trimmed = raw.trim();
    if !trimmed.contains('*') {
        let (expanded, _) = expand_tokens(trimmed, map);
        return (trimmed.to_string(), expanded);
    }

    let mut parts: Vec<String> = Vec::new();
    for segment in trimmed.split('\\') {
        if !segment.contains('*') {
            parts.push(segment.to_string());
            continue;
        }
        let (mut base, _) = expand_tokens(&parts.join("\\"), map);
        if base.ends_with(':') {
            base.push('\\');
        }
        match best_dir_match(Path::new(&base), segment) {
            Some(name) => parts.push(name),
            None => {
                let (expanded, _) = expand_tokens(trimmed, map);
                return (trimmed.to_string(), expanded);
            }
        }
    }

    let resolved = parts.join("\\");
    let (expanded, _) = expand_tokens(&resolved, map);
    (resolved, expanded)
}

fn best_dir_match(parent: &Path, pattern: &str) -> Option<String> {
    let entries = std::fs::read_dir(parent).ok()?;
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| glob_match(pattern, name))
        .max_by(|a, b| natural_cmp(a, b))
}

/// Case-insensitive match where `*` stands for any run of characters.
pub(crate) fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    let pieces: Vec<&str> = pattern.split('*').collect();
    if pieces.len() == 1 {
        return pattern == name;
    }

    let first = pieces[0];
    let last = pieces[pieces.len() - 1];
    if !name.starts_with(first) || name.len() < first.len() + last.len() || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for piece in &pieces[1..pieces.len() - 1] {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    true
}

/// Orders names so that embedded numbers compare by value (`Python313` > `Python39`).
pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut left = a.chars().peekable();
    let mut right = b.chars().peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut x_num = String::new();
                while let Some(c) = left.peek().copied().filter(char::is_ascii_digit) {
                    x_num.push(c);
                    left.next();
                }
                let mut y_num = String::new();
                while let Some(c) = right.peek().copied().filter(char::is_ascii_digit) {
                    y_num.push(c);
                    right.next();
                }
                let x_trim = x_num.trim_start_matches('0');
                let y_trim = y_num.trim_start_matches('0');
                let order = x_trim
                    .len()
                    .cmp(&y_trim.len())
                    .then_with(|| x_trim.cmp(y_trim));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
        }
    }
}

pub(crate) fn is_list_var(name: &str, raw_value: &str) -> bool {
    if raw_value.contains(';') {
        return true;
    }
    matches!(
        name.to_ascii_uppercase().as_str(),
        "PATH"
            | "PATHEXT"
            | "PSMODULEPATH"
            | "CLASSPATH"
            | "INCLUDE"
            | "LIB"
            | "LIBPATH"
            | "PYTHONPATH"
            | "NODE_PATH"
    )
}

pub(crate) fn is_extension_list(name: &str) -> bool {
    name.eq_ignore_ascii_case("PATHEXT")
}

pub(crate) fn looks_like_path(value: &str) -> bool {
    let trimmed = value.trim().trim_matches('"');
    if trimmed.is_empty() {
        return false;
    }
    let bytes = trimmed.as_bytes();
    let drive_path = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unc_path = trimmed.starts_with("\\\\");
    drive_path || unc_path
}

pub(crate) fn normalize_path_key(value: &str) -> String {
    let mut trimmed = value.trim().trim_matches('"').to_ascii_lowercase();
    while trimmed.len() > 3 && (trimmed.ends_with('\\') || trimmed.ends_with('/')) {
        trimmed.pop();
    }
    trimmed
}

pub(crate) fn encode_utf16_nul(value: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((value.len() + 1) * 2);
    for unit in value.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

pub(crate) fn decode_utf16_bytes(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

pub(crate) fn format_reg_file(system: &[EnvBackupVar], user: &[EnvBackupVar]) -> String {
    let mut out = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    out.push_str(&format!("[HKEY_LOCAL_MACHINE\\{SYSTEM_KEY}]\r\n"));
    for item in system {
        push_reg_entry(&mut out, item);
    }
    out.push_str("\r\n[HKEY_CURRENT_USER\\Environment]\r\n");
    for item in user {
        push_reg_entry(&mut out, item);
    }
    out
}

fn push_reg_entry(out: &mut String, item: &EnvBackupVar) {
    let escaped_name = escape_reg_string(&item.name);
    match item.kind {
        EnvValueKind::String => {
            let escaped_val = escape_reg_string(&item.value);
            out.push_str(&format!("\"{escaped_name}\"=\"{escaped_val}\"\r\n"));
        }
        EnvValueKind::ExpandString => {
            let bytes = encode_utf16_nul(&item.value);
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
            out.push_str(&format!("\"{escaped_name}\"=hex(2):{}\r\n", hex.join(",")));
        }
    }
}

fn escape_reg_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn snapshot() -> Result<EnvSnapshot, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn check_paths(_requests: Vec<PathCheckRequest>) -> Result<Vec<PathCheck>, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn save_var(_write: EnvVarWrite) -> Result<EnvSnapshot, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn delete_var(_scope: EnvScope, _name: String) -> Result<EnvSnapshot, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn where_in_path(_query: String) -> Result<Vec<WhereMatch>, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn export_backup(_path: String, _format: String) -> Result<String, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn preview_import(_path: String) -> Result<ImportPreview, String> {
        Err("Environment Editor only works on Windows.".into())
    }
    pub fn apply_import(
        _path: String,
        _include_system: bool,
        _include_user: bool,
    ) -> Result<EnvSnapshot, String> {
        Err("Environment Editor only works on Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cmp::Ordering;
    use std::time::{SystemTime, UNIX_EPOCH};

    use winreg::RegKey;
    use winreg::RegValue;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
        KEY_WOW64_64KEY, RegType,
    };

    const ADMIN_NEEDED: &str = "Restart the app as administrator to change environment variables.";

    struct RawRegVar {
        name: String,
        kind: EnvValueKind,
        value: String,
    }

    fn read_scope_raw(scope: EnvScope) -> Result<Vec<RawRegVar>, String> {
        let key = match scope {
            EnvScope::System => RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(SYSTEM_KEY, KEY_READ | KEY_WOW64_64KEY)
                .map_err(|err| format!("Couldn't read System environment variables: {err}"))?,
            EnvScope::User => match RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(USER_KEY, KEY_READ)
            {
                Ok(k) => k,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(err) => return Err(format!("Couldn't read User environment variables: {err}")),
            },
        };

        let mut vars = Vec::new();
        for item in key.enum_values().flatten() {
            let (name, raw) = item;
            let kind = match raw.vtype {
                RegType::REG_EXPAND_SZ => EnvValueKind::ExpandString,
                RegType::REG_SZ => EnvValueKind::String,
                _ => continue,
            };
            let value = decode_utf16_bytes(&raw.bytes);
            vars.push(RawRegVar { name, kind, value });
        }
        Ok(vars)
    }

    fn build_expansion_map(
        system_raw: &[RawRegVar],
        user_raw: &[RawRegVar],
    ) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for (k, v) in std::env::vars() {
            map.insert(k.to_ascii_lowercase(), v);
        }
        let mut sys_path = None;
        for var in system_raw {
            let key = var.name.to_ascii_lowercase();
            if key == "path" {
                sys_path = Some(var.value.clone());
            }
            map.insert(key, var.value.clone());
        }
        for var in user_raw {
            let key = var.name.to_ascii_lowercase();
            if key == "path" {
                let merged = match (&sys_path, var.value.trim().is_empty()) {
                    (Some(sys), false) => format!("{sys};{}", var.value),
                    (Some(sys), true) => sys.clone(),
                    (None, _) => var.value.clone(),
                };
                map.insert(key, merged);
            } else {
                map.insert(key, var.value.clone());
            }
        }
        map
    }

    fn build_entries(
        raw: Vec<RawRegVar>,
        scope: EnvScope,
        other_names: &HashSet<String>,
        map: &HashMap<String, String>,
    ) -> Vec<EnvVarEntry> {
        let mut out = Vec::with_capacity(raw.len());
        for var in raw {
            let lower = var.name.to_ascii_lowercase();
            let is_path_name = lower == "path";
            let overrides_other = !is_path_name && other_names.contains(&lower);
            let shadowed_by_user = scope == EnvScope::System && overrides_other;
            let overrides_system = scope == EnvScope::User && overrides_other;

            let (expanded_value, top_unresolved) = expand_tokens(&var.value, map);
            let should_be_expand =
                var.kind == EnvValueKind::String && contains_env_token(&var.value);
            let is_list = is_list_var(&var.name, &var.value);
            let ext_list = is_extension_list(&var.name);

            let mut issues = Vec::new();
            let mut push_issue = |issue: EnvEntryIssue| {
                if !issues.contains(&issue) {
                    issues.push(issue);
                }
            };

            if should_be_expand {
                push_issue(EnvEntryIssue::ShouldBeExpand);
            }
            if !top_unresolved.is_empty() {
                push_issue(EnvEntryIssue::UnresolvedVar);
            }

            let mut items = Vec::new();
            let mut single_exists = None;

            if is_list {
                let mut seen_paths = HashSet::new();
                for part in var.value.split(';') {
                    let trimmed = part.trim();
                    let is_empty = trimmed.is_empty();
                    if is_empty {
                        push_issue(EnvEntryIssue::Empty);
                        items.push(EnvPathItem {
                            raw: part.to_string(),
                            expanded: String::new(),
                            exists: None,
                            is_duplicate: false,
                            is_empty: true,
                            unresolved_vars: Vec::new(),
                        });
                        continue;
                    }
                    let (expanded_part, part_unresolved) = expand_tokens(trimmed, map);
                    let norm_key = normalize_path_key(&expanded_part);
                    let is_duplicate = !norm_key.is_empty() && !seen_paths.insert(norm_key);
                    if is_duplicate {
                        push_issue(EnvEntryIssue::Duplicate);
                    }
                    let exists = if !ext_list && looks_like_path(&expanded_part) {
                        let ok = Path::new(expanded_part.trim().trim_matches('"')).exists();
                        if !ok {
                            push_issue(EnvEntryIssue::Missing);
                        }
                        Some(ok)
                    } else {
                        None
                    };
                    items.push(EnvPathItem {
                        raw: trimmed.to_string(),
                        expanded: expanded_part,
                        exists,
                        is_duplicate,
                        is_empty: false,
                        unresolved_vars: part_unresolved,
                    });
                }
            } else if looks_like_path(&expanded_value) {
                let ok = Path::new(expanded_value.trim().trim_matches('"')).exists();
                if !ok {
                    push_issue(EnvEntryIssue::Missing);
                }
                single_exists = Some(ok);
            }

            out.push(EnvVarEntry {
                name: var.name,
                scope,
                kind: var.kind,
                raw_value: var.value,
                expanded_value,
                is_list,
                items,
                single_exists,
                unresolved_vars: top_unresolved,
                should_be_expand,
                issues,
                shadowed_by_user,
                overrides_system,
            });
        }

        out.sort_by(|a, b| {
            let a_path = a.name.eq_ignore_ascii_case("path");
            let b_path = b.name.eq_ignore_ascii_case("path");
            match (a_path, b_path) {
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                _ => a
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.name.cmp(&b.name)),
            }
        });
        out
    }

    fn build_effective_path(
        system: &[EnvVarEntry],
        user: &[EnvVarEntry],
    ) -> Vec<EffectivePathItem> {
        let mut effective = Vec::new();
        let mut seen = HashSet::new();
        let mut idx = 1usize;

        for (scope, entries) in [(EnvScope::System, system), (EnvScope::User, user)] {
            if let Some(path_var) = entries.iter().find(|e| e.name.eq_ignore_ascii_case("path")) {
                for item in &path_var.items {
                    let norm = normalize_path_key(&item.expanded);
                    let is_dup = !item.is_empty && !norm.is_empty() && !seen.insert(norm);
                    effective.push(EffectivePathItem {
                        index: idx,
                        scope,
                        raw: item.raw.clone(),
                        expanded: item.expanded.clone(),
                        exists: item.exists.unwrap_or_else(|| {
                            !item.is_empty && Path::new(item.expanded.trim()).exists()
                        }),
                        is_duplicate: is_dup,
                        is_empty: item.is_empty,
                    });
                    idx += 1;
                }
            }
        }
        effective
    }

    pub fn snapshot() -> Result<EnvSnapshot, String> {
        let system_raw = read_scope_raw(EnvScope::System)?;
        let user_raw = read_scope_raw(EnvScope::User)?;
        let map = build_expansion_map(&system_raw, &user_raw);

        let sys_names: HashSet<String> = system_raw
            .iter()
            .map(|v| v.name.to_ascii_lowercase())
            .collect();
        let user_names: HashSet<String> = user_raw
            .iter()
            .map(|v| v.name.to_ascii_lowercase())
            .collect();

        let system = build_entries(system_raw, EnvScope::System, &user_names, &map);
        let user = build_entries(user_raw, EnvScope::User, &sys_names, &map);
        let effective_path = build_effective_path(&system, &user);

        let issue_count = system
            .iter()
            .chain(user.iter())
            .filter(|entry| !entry.issues.is_empty())
            .count();

        let expansion_vars = map
            .iter()
            .map(|(key, value)| (key.clone(), expand_tokens(value, &map).0))
            .collect();

        Ok(EnvSnapshot {
            system,
            user,
            effective_path,
            is_admin: crate::storage::is_admin(),
            issue_count,
            system_registry_key: SYSTEM_REG_PATH.into(),
            user_registry_key: USER_REG_PATH.into(),
            expansion_vars,
        })
    }

    pub fn check_paths(requests: Vec<PathCheckRequest>) -> Result<Vec<PathCheck>, String> {
        let system_raw = read_scope_raw(EnvScope::System)?;
        let user_raw = read_scope_raw(EnvScope::User)?;
        let map = build_expansion_map(&system_raw, &user_raw);

        Ok(requests
            .into_iter()
            .map(|request| {
                let (resolved_dir, expanded) = resolve_dir_pattern(&request.dir, &map);
                let dir_path = Path::new(&expanded);
                let exists = dir_path.is_dir();
                let marker_exists = request
                    .marker
                    .as_deref()
                    .map(str::trim)
                    .filter(|marker| !marker.is_empty())
                    .map(|marker| exists && dir_path.join(marker).is_file());
                PathCheck {
                    dir: request.dir,
                    resolved_dir,
                    expanded,
                    exists,
                    marker_exists,
                }
            })
            .collect())
    }

    fn open_write_key(scope: EnvScope) -> Result<RegKey, String> {
        let res = match scope {
            EnvScope::System => RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
                SYSTEM_KEY,
                KEY_SET_VALUE | KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            ),
            EnvScope::User => RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(USER_KEY, KEY_SET_VALUE | KEY_QUERY_VALUE)
                .or_else(|_| {
                    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(USER_KEY)?;
                    Ok(key)
                }),
        };
        res.map_err(|err| {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                ADMIN_NEEDED.to_string()
            } else {
                format!("Couldn't open environment registry key: {err}")
            }
        })
    }

    fn broadcast_environment_change() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
        };

        let wide: Vec<u16> = "Environment".encode_utf16().chain(Some(0)).collect();
        let mut result = 0usize;
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(wide.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                3000,
                Some(&mut result),
            );
        }
    }

    fn write_reg_value(
        key: &RegKey,
        name: &str,
        kind: EnvValueKind,
        value: &str,
    ) -> Result<(), String> {
        let reg_val = RegValue {
            bytes: encode_utf16_nul(value),
            vtype: match kind {
                EnvValueKind::String => RegType::REG_SZ,
                EnvValueKind::ExpandString => RegType::REG_EXPAND_SZ,
            },
        };
        key.set_raw_value(name, &reg_val).map_err(|err| {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                ADMIN_NEEDED.to_string()
            } else {
                format!("Couldn't save \"{name}\": {err}")
            }
        })
    }

    fn require_admin() -> Result<(), String> {
        if crate::storage::is_admin() {
            Ok(())
        } else {
            Err(ADMIN_NEEDED.into())
        }
    }

    pub fn save_var(write: EnvVarWrite) -> Result<EnvSnapshot, String> {
        require_admin()?;
        let name = write.name.trim();
        if name.is_empty() {
            return Err("Variable name cannot be empty.".into());
        }
        if name.contains(['=', '\0']) {
            return Err("Variable name cannot contain '=' or null characters.".into());
        }
        let key = open_write_key(write.scope)?;
        write_reg_value(&key, name, write.kind, &write.value)?;

        if let Some(orig) = write.original_name.as_deref().map(str::trim) {
            if !orig.is_empty() && !orig.eq_ignore_ascii_case(name) {
                let _ = key.delete_value(orig);
            }
        }

        broadcast_environment_change();
        snapshot()
    }

    pub fn delete_var(scope: EnvScope, name: String) -> Result<EnvSnapshot, String> {
        require_admin()?;
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Variable name cannot be empty.".into());
        }
        let key = open_write_key(scope)?;
        match key.delete_value(trimmed) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(ADMIN_NEEDED.into());
            }
            Err(err) => return Err(format!("Couldn't delete \"{trimmed}\": {err}")),
        }
        broadcast_environment_change();
        snapshot()
    }

    pub fn where_in_path(query: String) -> Result<Vec<WhereMatch>, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let snap = snapshot()?;
        let pathext_raw = snap
            .user
            .iter()
            .chain(snap.system.iter())
            .find(|v| v.name.eq_ignore_ascii_case("pathext"))
            .map(|v| v.expanded_value.clone())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_PATHEXT.to_string());

        let exts: Vec<String> = pathext_raw
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let has_dot = Path::new(trimmed).extension().is_some();
        let mut matches = Vec::new();
        let mut seen = HashSet::new();

        for item in &snap.effective_path {
            if item.is_empty || !item.exists {
                continue;
            }
            let dir_str = item.expanded.trim().trim_matches('"');
            let dir = Path::new(dir_str);

            if has_dot {
                let candidate = dir.join(trimmed);
                if candidate.is_file() {
                    let full = candidate.to_string_lossy().into_owned();
                    if seen.insert(full.to_ascii_lowercase()) {
                        matches.push(WhereMatch {
                            path: full,
                            dir: dir_str.to_string(),
                            scope: item.scope,
                            priority: item.index,
                        });
                    }
                }
            } else {
                for ext in &exts {
                    let file_name = format!("{trimmed}{ext}");
                    let candidate = dir.join(&file_name);
                    if candidate.is_file() {
                        let full = candidate.to_string_lossy().into_owned();
                        if seen.insert(full.to_ascii_lowercase()) {
                            matches.push(WhereMatch {
                                path: full,
                                dir: dir_str.to_string(),
                                scope: item.scope,
                                priority: item.index,
                            });
                        }
                    }
                }
            }
        }
        Ok(matches)
    }

    pub fn export_backup(path: String, format: String) -> Result<String, String> {
        let system = read_scope_raw(EnvScope::System)?
            .into_iter()
            .map(|v| EnvBackupVar {
                name: v.name,
                kind: v.kind,
                value: v.value,
            })
            .collect::<Vec<_>>();
        let user = read_scope_raw(EnvScope::User)?
            .into_iter()
            .map(|v| EnvBackupVar {
                name: v.name,
                kind: v.kind,
                value: v.value,
            })
            .collect::<Vec<_>>();

        let content = match format.to_ascii_lowercase().as_str() {
            "reg" => format_reg_file(&system, &user),
            _ => {
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let backup = EnvBackupFile {
                    version: 1,
                    exported_at: format!("{secs}"),
                    system,
                    user,
                };
                serde_json::to_string_pretty(&backup)
                    .map_err(|err| format!("Couldn't serialize backup: {err}"))?
            }
        };

        std::fs::write(&path, content)
            .map_err(|err| format!("Couldn't write backup file: {err}"))?;
        Ok(path)
    }

    fn read_backup_file(path: &str) -> Result<EnvBackupFile, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("Couldn't read backup file: {err}"))?;
        serde_json::from_str::<EnvBackupFile>(&text)
            .map_err(|err| format!("That file is not a valid JSON environment backup: {err}"))
    }

    pub fn preview_import(path: String) -> Result<ImportPreview, String> {
        let backup = read_backup_file(&path)?;
        let sys_existing: HashMap<String, (EnvValueKind, String)> =
            read_scope_raw(EnvScope::System)?
                .into_iter()
                .map(|v| (v.name.to_ascii_lowercase(), (v.kind, v.value)))
                .collect();
        let user_existing: HashMap<String, (EnvValueKind, String)> =
            read_scope_raw(EnvScope::User)?
                .into_iter()
                .map(|v| (v.name.to_ascii_lowercase(), (v.kind, v.value)))
                .collect();

        let mut system_add = Vec::new();
        let mut system_change = Vec::new();
        for var in &backup.system {
            match sys_existing.get(&var.name.to_ascii_lowercase()) {
                None => system_add.push(var.name.clone()),
                Some((kind, val)) if *kind != var.kind || *val != var.value => {
                    system_change.push(var.name.clone());
                }
                Some(_) => {}
            }
        }

        let mut user_add = Vec::new();
        let mut user_change = Vec::new();
        for var in &backup.user {
            match user_existing.get(&var.name.to_ascii_lowercase()) {
                None => user_add.push(var.name.clone()),
                Some((kind, val)) if *kind != var.kind || *val != var.value => {
                    user_change.push(var.name.clone());
                }
                Some(_) => {}
            }
        }

        Ok(ImportPreview {
            system_add,
            system_change,
            user_add,
            user_change,
            system_count: backup.system.len(),
            user_count: backup.user.len(),
        })
    }

    pub fn apply_import(
        path: String,
        include_system: bool,
        include_user: bool,
    ) -> Result<EnvSnapshot, String> {
        require_admin()?;
        let backup = read_backup_file(&path)?;
        if include_system && !backup.system.is_empty() {
            let key = open_write_key(EnvScope::System)?;
            for var in &backup.system {
                let name = var.name.trim();
                if !name.is_empty() && !name.contains(['=', '\0']) {
                    write_reg_value(&key, name, var.kind, &var.value)?;
                }
            }
        }
        if include_user && !backup.user.is_empty() {
            let key = open_write_key(EnvScope::User)?;
            for var in &backup.user {
                let name = var.name.trim();
                if !name.is_empty() && !name.contains(['=', '\0']) {
                    write_reg_value(&key, name, var.kind, &var.value)?;
                }
            }
        }
        broadcast_environment_change();
        snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_nested_and_tracks_unresolved_and_cycles() {
        let mut map = HashMap::new();
        map.insert("systemdrive".into(), "C:".into());
        map.insert("windir".into(), "%SystemDrive%\\Windows".into());
        map.insert("loop_a".into(), "%loop_b%".into());
        map.insert("loop_b".into(), "%loop_a%".into());
        map.insert("path".into(), "%PATH%;C:\\Tools".into());

        let (expanded, unresolved) = expand_tokens("%WINDIR%\\System32;%MISSING%", &map);
        assert_eq!(expanded, "C:\\Windows\\System32;%MISSING%");
        assert_eq!(unresolved, vec!["MISSING".to_string()]);

        // Cycle-safe: terminates cleanly without infinite loop
        let (cyc, _) = expand_tokens("%loop_a%", &map);
        assert!(cyc == "%loop_a%" || cyc == "%loop_b%");

        // Self-referencing PATH token should not infinitely recurse
        let (self_ref, _) = expand_tokens("%PATH%", &map);
        assert_eq!(self_ref, "%PATH%");
    }

    #[test]
    fn detects_path_shapes_and_normalizes_duplicates() {
        assert!(looks_like_path("C:\\Program Files\\Git\\cmd"));
        assert!(looks_like_path("D:/Dev/bin"));
        assert!(looks_like_path("\\\\server\\share\\tools"));
        assert!(!looks_like_path(".EXE"));
        assert!(!looks_like_path("utf-8"));

        assert_eq!(normalize_path_key("  C:\\Tools\\Bin\\  "), "c:\\tools\\bin");
        assert_eq!(normalize_path_key("C:\\"), "c:\\");
    }

    #[test]
    fn utf16_and_reg_export_round_trip() {
        let encoded = encode_utf16_nul("C:\\Demo");
        assert_eq!(decode_utf16_bytes(&encoded), "C:\\Demo");

        let reg = format_reg_file(
            &[EnvBackupVar {
                name: "Path".into(),
                kind: EnvValueKind::ExpandString,
                value: "%SystemRoot%\\system32".into(),
            }],
            &[EnvBackupVar {
                name: "MY_DIR".into(),
                kind: EnvValueKind::String,
                value: "C:\\Work".into(),
            }],
        );
        assert!(reg.starts_with("Windows Registry Editor Version 5.00"));
        assert!(reg.contains("\"Path\"=hex(2):"));
        assert!(reg.contains("\"MY_DIR\"=\"C:\\\\Work\""));
    }

    #[test]
    fn backup_json_round_trips() {
        let backup = EnvBackupFile {
            version: 1,
            exported_at: "12345".into(),
            system: vec![EnvBackupVar {
                name: "OS".into(),
                kind: EnvValueKind::String,
                value: "Windows_NT".into(),
            }],
            user: vec![EnvBackupVar {
                name: "Path".into(),
                kind: EnvValueKind::ExpandString,
                value: "%USERPROFILE%\\bin".into(),
            }],
        };
        let raw = serde_json::to_string(&backup).unwrap();
        let parsed: EnvBackupFile = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, backup);
    }

    #[test]
    fn glob_and_natural_order_pick_newest_version() {
        assert!(glob_match("Python3*", "python313"));
        assert!(glob_match("MySQL Server *", "MySQL Server 8.4"));
        assert!(glob_match("jdk-*-hotspot", "jdk-21.0.2.13-hotspot"));
        assert!(!glob_match("jdk-*-hotspot", "jre-21-hotspot"));
        assert!(!glob_match("Python3*", "Python"));

        assert_eq!(
            natural_cmp("Python313", "Python39"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            natural_cmp("jdk-17.0.9", "jdk-21.0.1"),
            std::cmp::Ordering::Less
        );
        assert_eq!(natural_cmp("16", "016"), std::cmp::Ordering::Equal);
    }

    #[test]
    fn resolves_wildcard_folders_and_keeps_tokens() {
        let root = std::env::temp_dir().join(format!("ce-env-glob-{}", std::process::id()));
        for version in ["Python39", "Python313", "Python312"] {
            std::fs::create_dir_all(root.join(version).join("Scripts")).unwrap();
        }
        let mut map = HashMap::new();
        map.insert("demo_root".into(), root.to_string_lossy().into_owned());

        let (resolved, expanded) = resolve_dir_pattern("%DEMO_ROOT%\\Python3*\\Scripts", &map);
        assert_eq!(resolved, "%DEMO_ROOT%\\Python313\\Scripts");
        assert_eq!(Path::new(&expanded), root.join("Python313").join("Scripts"));

        let (missing, _) = resolve_dir_pattern("%DEMO_ROOT%\\Ruby*\\bin", &map);
        assert_eq!(missing, "%DEMO_ROOT%\\Ruby*\\bin");

        std::fs::remove_dir_all(&root).ok();
    }
}
