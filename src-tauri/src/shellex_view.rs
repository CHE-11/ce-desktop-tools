//! COM Shell Extension manager (like NirSoft ShellExView).
//!
//! Discovers registered shell extensions across `Software\Classes\*\shellex`,
//! `ShellIconOverlayIdentifiers`, `PreviewHandlers`, `Browser Helper Objects`,
//! `ShellExecuteHooks`, Explorer `NameSpace`, and `Shell Extensions\Approved`.
//! Disables and re-enables extensions through Windows's native
//! `Shell Extensions\Blocked` registry key.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellExType {
    ContextMenu,
    PropertySheet,
    IconOverlay,
    DragDrop,
    Thumbnail,
    Preview,
    IconHandler,
    InfoTip,
    CopyHook,
    ColumnHandler,
    DropHandler,
    DataHandler,
    Namespace,
    BrowserHelper,
    ShellExecuteHook,
    Approved,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockedScope {
    None,
    User,
    Machine,
    Both,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellExItem {
    pub id: String,
    pub clsid: String,
    pub name: String,
    pub description: String,
    pub extension_type: ShellExType,
    pub extension_types: Vec<ShellExType>,
    pub product_name: String,
    pub company: String,
    pub version: String,
    pub filename: String,
    pub threading_model: String,
    pub bitness: String,
    pub file_types: Vec<String>,
    pub registry_key: String,
    pub enabled: bool,
    pub blocked_scope: BlockedScope,
    pub needs_admin_to_enable: bool,
    pub is_microsoft: bool,
    pub file_missing: bool,
    pub overlay_slot: Option<u32>,
}

const BLOCKED_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Blocked";
const ADMIN_ENABLE_ERR: &str = "This extension is blocked machine-wide in HKLM. Restart the app as administrator to re-enable it.";

pub fn list() -> Result<Vec<ShellExItem>, String> {
    imp::list()
}

pub fn set_enabled(clsid: &str, bitness: &str, enabled: bool) -> Result<BlockedScope, String> {
    let canonical = canonical_clsid(clsid)
        .ok_or_else(|| "That shell extension does not have a valid CLSID.".to_string())?;
    let wow32 = bitness.trim() == "32-bit";
    imp::set_enabled(&canonical, wow32, enabled)
}

/// Validates and normalizes a `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}` GUID to uppercase.
pub(crate) fn canonical_clsid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 38 || !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return None;
    }
    let inner = &trimmed[1..37];
    let parts: Vec<&str> = inner.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let expected = [8, 4, 4, 4, 12];
    for (part, len) in parts.iter().zip(expected) {
        if part.len() != len || !part.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
    }
    Some(trimmed.to_ascii_uppercase())
}

/// Picks the most specific extension type from a collected set, preferring
/// concrete handler roles over the generic `Approved` list entry.
pub(crate) fn primary_extension_type(types: &[ShellExType]) -> ShellExType {
    types
        .iter()
        .copied()
        .filter(|t| *t != ShellExType::Approved && *t != ShellExType::Other)
        .min()
        .or_else(|| types.iter().copied().find(|t| *t != ShellExType::Approved))
        .unwrap_or(ShellExType::Approved)
}

#[cfg(not(windows))]
mod imp {
    use super::{BlockedScope, ShellExItem};

    pub fn list() -> Result<Vec<ShellExItem>, String> {
        Err("ShellExViewer only works on Windows.".into())
    }

    pub fn set_enabled(_clsid: &str, _wow32: bool, _enabled: bool) -> Result<BlockedScope, String> {
        Err("ShellExViewer only works on Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY,
    };

    use super::{
        ADMIN_ENABLE_ERR, BLOCKED_KEY, BlockedScope, ShellExItem, ShellExType, canonical_clsid,
        primary_extension_type,
    };
    use crate::desktop_app_details::{FileVersionMetadata, read_file_metadata};
    use crate::shell_menu_view::{expand_env_vars, resolve_program_path};

    const APPROVED_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Approved";
    const OVERLAYS_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\ShellIconOverlayIdentifiers";
    const PREVIEW_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\PreviewHandlers";
    const BHO_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Browser Helper Objects";
    const EXEC_HOOKS_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\ShellExecuteHooks";
    const DESKTOP_NS_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Desktop\\NameSpace";
    const MYCOMPUTER_NS_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\MyComputer\\NameSpace";

    const SHELLEX_COMMON_TARGETS: &[&str] = &[
        "*",
        "AllFilesystemObjects",
        "Directory",
        "Directory\\Background",
        "Folder",
        "Drive",
        "DesktopBackground",
    ];

    struct Collector {
        types: BTreeSet<ShellExType>,
        file_types: BTreeSet<String>,
        names: Vec<String>,
        registry_key: Option<String>,
        overlay_slot: Option<u32>,
    }

    impl Collector {
        fn new() -> Self {
            Self {
                types: BTreeSet::new(),
                file_types: BTreeSet::new(),
                names: Vec::new(),
                registry_key: None,
                overlay_slot: None,
            }
        }

        fn record(
            &mut self,
            kind: ShellExType,
            name: Option<String>,
            file_type: Option<String>,
            reg_key: Option<String>,
        ) {
            self.types.insert(kind);
            if let Some(ft) = file_type {
                let ft = ft.trim().to_string();
                if !ft.is_empty() {
                    self.file_types.insert(ft);
                }
            }
            if let Some(n) = name {
                let n = n.trim().to_string();
                if !n.is_empty() && canonical_clsid(&n).is_none() {
                    self.names.push(n);
                }
            }
            if self.registry_key.is_none() {
                self.registry_key = reg_key;
            }
        }
    }

    fn view_flag(wow32: bool) -> u32 {
        if wow32 {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        }
    }

    fn record_entry(
        map: &mut HashMap<(bool, String), Collector>,
        wow32: bool,
        raw_clsid: &str,
        kind: ShellExType,
        name: Option<String>,
        file_type: Option<String>,
        reg_key: Option<String>,
    ) -> Option<String> {
        let clsid = canonical_clsid(raw_clsid)?;
        map.entry((wow32, clsid.clone()))
            .or_insert_with(Collector::new)
            .record(kind, name, file_type, reg_key);
        Some(clsid)
    }

    fn handler_group_type(group: &str) -> ShellExType {
        match group.to_ascii_lowercase().as_str() {
            "contextmenuhandlers" => ShellExType::ContextMenu,
            "propertysheethandlers" => ShellExType::PropertySheet,
            "dragdrophandlers" => ShellExType::DragDrop,
            "copyhookhandlers" => ShellExType::CopyHook,
            "columnhandlers" => ShellExType::ColumnHandler,
            "iconhandler" => ShellExType::IconHandler,
            "drophandler" => ShellExType::DropHandler,
            "datahandler" => ShellExType::DataHandler,
            "{bb2e617c-0920-11d1-9a0b-00c04fc2d6c1}" | "{e357fccd-a995-4576-b01f-234630154e96}" => {
                ShellExType::Thumbnail
            }
            "{8895b1c6-b41f-4c1c-a562-0d564250836f}" => ShellExType::Preview,
            "{00021500-0000-0000-c000-000000000046}" => ShellExType::InfoTip,
            _ => ShellExType::Other,
        }
    }

    fn read_blocked_set(hive: isize, wow32: bool) -> HashSet<String> {
        let root = match hive {
            0 => RegKey::predef(HKEY_CURRENT_USER),
            _ => RegKey::predef(HKEY_LOCAL_MACHINE),
        };
        let flags = if hive == 0 {
            KEY_READ
        } else {
            KEY_READ | view_flag(wow32)
        };
        let mut set = HashSet::new();
        if let Ok(key) = root.open_subkey_with_flags(BLOCKED_KEY, flags) {
            for (name, _) in key.enum_values().flatten() {
                if let Some(clsid) = canonical_clsid(&name) {
                    set.insert(clsid);
                }
            }
        }
        set
    }

    fn blocked_scope_for(
        clsid: &str,
        wow32: bool,
        user_blocked: &HashSet<String>,
        machine64_blocked: &HashSet<String>,
        machine32_blocked: &HashSet<String>,
    ) -> BlockedScope {
        let u = user_blocked.contains(clsid);
        let m = if wow32 {
            machine32_blocked.contains(clsid)
        } else {
            machine64_blocked.contains(clsid)
        };
        match (u, m) {
            (false, false) => BlockedScope::None,
            (true, false) => BlockedScope::User,
            (false, true) => BlockedScope::Machine,
            (true, true) => BlockedScope::Both,
        }
    }

    pub fn list() -> Result<Vec<ShellExItem>, String> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        let user_blocked = read_blocked_set(0, false);
        let machine64_blocked = read_blocked_set(1, false);
        let machine32_blocked = read_blocked_set(1, true);

        let mut map: HashMap<(bool, String), Collector> = HashMap::new();

        // 1. Approved extensions (64-bit & 32-bit)
        for wow32 in [false, true] {
            if let Ok(approved) =
                hklm.open_subkey_with_flags(APPROVED_KEY, KEY_READ | view_flag(wow32))
            {
                let reg_path = if wow32 {
                    format!(
                        "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Approved"
                    )
                } else {
                    format!("HKLM\\{APPROVED_KEY}")
                };
                for (name, val) in approved.enum_values().flatten() {
                    let desc = match winreg::types::FromRegValue::from_reg_value(&val) {
                        Ok(text) => Some(text),
                        Err(_) => None,
                    };
                    record_entry(
                        &mut map,
                        wow32,
                        &name,
                        ShellExType::Approved,
                        desc,
                        None,
                        Some(reg_path.clone()),
                    );
                }
            }
        }

        // 2. Software\Classes\<target>\shellex\<group>\<entry> in HKLM and HKCU
        for (is_user, root_key) in [(false, &hklm), (true, &hkcu)] {
            let flags = if is_user {
                KEY_READ
            } else {
                KEY_READ | KEY_WOW64_64KEY
            };
            let prefix = if is_user { "HKCU" } else { "HKLM" };
            let Ok(classes) = root_key.open_subkey_with_flags("Software\\Classes", flags) else {
                continue;
            };
            let mut targets: Vec<String> = SHELLEX_COMMON_TARGETS
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            for key_name in classes.enum_keys().flatten() {
                if !targets.iter().any(|t| t.eq_ignore_ascii_case(&key_name)) {
                    targets.push(key_name);
                }
            }
            for target in targets {
                let Ok(shellex) =
                    classes.open_subkey_with_flags(format!("{target}\\shellex"), flags)
                else {
                    continue;
                };
                for group in shellex.enum_keys().flatten() {
                    let kind = handler_group_type(&group);
                    let Ok(group_key) = shellex.open_subkey_with_flags(&group, flags) else {
                        continue;
                    };
                    if let Ok(default_val) = group_key.get_value::<String, _>("") {
                        if canonical_clsid(&default_val).is_some() {
                            record_entry(
                                &mut map,
                                false,
                                &default_val,
                                kind,
                                None,
                                Some(target.clone()),
                                Some(format!(
                                    "{prefix}\\Software\\Classes\\{target}\\shellex\\{group}"
                                )),
                            );
                        }
                    }
                    for entry_name in group_key.enum_keys().flatten() {
                        let Ok(entry_key) = group_key.open_subkey_with_flags(&entry_name, flags)
                        else {
                            continue;
                        };
                        let reg_path = format!(
                            "{prefix}\\Software\\Classes\\{target}\\shellex\\{group}\\{entry_name}"
                        );
                        if canonical_clsid(&entry_name).is_some() {
                            record_entry(
                                &mut map,
                                false,
                                &entry_name,
                                kind,
                                None,
                                Some(target.clone()),
                                Some(reg_path),
                            );
                        } else if let Ok(val) = entry_key.get_value::<String, _>("") {
                            record_entry(
                                &mut map,
                                false,
                                &val,
                                kind,
                                Some(entry_name),
                                Some(target.clone()),
                                Some(reg_path),
                            );
                        }
                    }
                }
            }
        }

        // 3. ShellIconOverlayIdentifiers (sorted alphabetically for 15-slot rule)
        if let Ok(overlays) = hklm.open_subkey_with_flags(OVERLAYS_KEY, KEY_READ | KEY_WOW64_64KEY)
        {
            let mut names: Vec<String> = overlays.enum_keys().flatten().collect();
            names.sort();
            for (idx, name) in names.into_iter().enumerate() {
                if let Ok(sub) = overlays.open_subkey_with_flags(&name, KEY_READ | KEY_WOW64_64KEY)
                {
                    if let Ok(val) = sub.get_value::<String, _>("") {
                        if let Some(clsid) = record_entry(
                            &mut map,
                            false,
                            &val,
                            ShellExType::IconOverlay,
                            Some(name.trim().to_string()),
                            Some("Icon Overlay".into()),
                            Some(format!("HKLM\\{OVERLAYS_KEY}\\{name}")),
                        ) {
                            if let Some(collector) = map.get_mut(&(false, clsid)) {
                                collector.overlay_slot.get_or_insert((idx + 1) as u32);
                            }
                        }
                    }
                }
            }
        }

        // 4. PreviewHandlers
        if let Ok(previews) = hklm.open_subkey_with_flags(PREVIEW_KEY, KEY_READ | KEY_WOW64_64KEY) {
            for (name, val) in previews.enum_values().flatten() {
                let desc = match winreg::types::FromRegValue::from_reg_value(&val) {
                    Ok(text) => Some(text),
                    Err(_) => None,
                };
                record_entry(
                    &mut map,
                    false,
                    &name,
                    ShellExType::Preview,
                    desc,
                    Some("Preview Handler".into()),
                    Some(format!("HKLM\\{PREVIEW_KEY}")),
                );
            }
        }

        // 5. Browser Helper Objects (64-bit & 32-bit)
        for wow32 in [false, true] {
            if let Ok(bhos) = hklm.open_subkey_with_flags(BHO_KEY, KEY_READ | view_flag(wow32)) {
                for key_name in bhos.enum_keys().flatten() {
                    record_entry(
                        &mut map,
                        wow32,
                        &key_name,
                        ShellExType::BrowserHelper,
                        None,
                        Some("Browser".into()),
                        Some(format!("HKLM\\{BHO_KEY}\\{key_name}")),
                    );
                }
            }
        }

        // 6. ShellExecuteHooks
        if let Ok(hooks) = hklm.open_subkey_with_flags(EXEC_HOOKS_KEY, KEY_READ | KEY_WOW64_64KEY) {
            for (name, val) in hooks.enum_values().flatten() {
                let desc = match winreg::types::FromRegValue::from_reg_value(&val) {
                    Ok(text) => Some(text),
                    Err(_) => None,
                };
                record_entry(
                    &mut map,
                    false,
                    &name,
                    ShellExType::ShellExecuteHook,
                    desc,
                    Some("Shell Execute".into()),
                    Some(format!("HKLM\\{EXEC_HOOKS_KEY}")),
                );
            }
        }

        // 7. Explorer NameSpace (Desktop & MyComputer)
        for (ns_key, label) in [
            (DESKTOP_NS_KEY, "Desktop Namespace"),
            (MYCOMPUTER_NS_KEY, "This PC Namespace"),
        ] {
            if let Ok(ns) = hklm.open_subkey_with_flags(ns_key, KEY_READ | KEY_WOW64_64KEY) {
                for key_name in ns.enum_keys().flatten() {
                    if canonical_clsid(&key_name).is_some() {
                        let desc = ns
                            .open_subkey_with_flags(&key_name, KEY_READ | KEY_WOW64_64KEY)
                            .ok()
                            .and_then(|sub| sub.get_value::<String, _>("").ok());
                        record_entry(
                            &mut map,
                            false,
                            &key_name,
                            ShellExType::Namespace,
                            desc,
                            Some(label.into()),
                            Some(format!("HKLM\\{ns_key}\\{key_name}")),
                        );
                    }
                }
            }
        }

        // 8. Any blocked CLSIDs not yet collected
        for clsid in &user_blocked {
            map.entry((false, clsid.clone()))
                .or_insert_with(Collector::new)
                .record(
                    ShellExType::Other,
                    None,
                    None,
                    Some(format!("HKCU\\{BLOCKED_KEY}")),
                );
        }
        for clsid in &machine64_blocked {
            map.entry((false, clsid.clone()))
                .or_insert_with(Collector::new)
                .record(
                    ShellExType::Other,
                    None,
                    None,
                    Some(format!("HKLM\\{BLOCKED_KEY}")),
                );
        }
        for clsid in &machine32_blocked {
            map.entry((true, clsid.clone()))
                .or_insert_with(Collector::new)
                .record(
                    ShellExType::Other,
                    None,
                    None,
                    Some(format!("HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Blocked")),
                );
        }

        let system_root = std::env::var("SystemRoot")
            .unwrap_or_else(|_| "C:\\Windows".into())
            .to_lowercase();
        let mut meta_cache: HashMap<String, FileVersionMetadata> = HashMap::new();
        let mut items = Vec::with_capacity(map.len());

        for ((wow32, clsid), collector) in map {
            let bitness = if wow32 { "32-bit" } else { "64-bit" };
            let (clsid_name, filename, threading_model, clsid_reg_key) =
                resolve_clsid(&hkcu, &hklm, &clsid, wow32);

            let file_missing = !filename.is_empty() && !Path::new(&filename).exists();
            let meta = if !filename.is_empty() && !file_missing {
                meta_cache
                    .entry(filename.to_lowercase())
                    .or_insert_with(|| read_file_metadata(Path::new(&filename)))
                    .clone()
            } else {
                FileVersionMetadata::default()
            };

            let company = meta.company.unwrap_or_default();
            let product_name = meta.product.unwrap_or_default();
            let description = meta.description.unwrap_or_default();
            let version = meta.version.unwrap_or_default();

            let name = collector
                .names
                .into_iter()
                .next()
                .or(clsid_name)
                .or_else(|| (!description.is_empty()).then(|| description.clone()))
                .unwrap_or_else(|| clsid.clone());

            let extension_types: Vec<ShellExType> = collector.types.into_iter().collect();
            let extension_type = primary_extension_type(&extension_types);
            let file_types: Vec<String> = collector.file_types.into_iter().collect();
            let registry_key = clsid_reg_key
                .or(collector.registry_key)
                .unwrap_or_else(|| format!("HKLM\\Software\\Classes\\CLSID\\{clsid}"));

            let blocked_scope = blocked_scope_for(
                &clsid,
                wow32,
                &user_blocked,
                &machine64_blocked,
                &machine32_blocked,
            );
            let enabled = blocked_scope == BlockedScope::None;
            let needs_admin_to_enable =
                matches!(blocked_scope, BlockedScope::Machine | BlockedScope::Both);

            let file_lower = filename.to_lowercase();
            let is_microsoft = company.to_ascii_lowercase().contains("microsoft")
                || product_name.to_ascii_lowercase().contains("microsoft")
                || (!file_lower.is_empty() && file_lower.starts_with(&system_root));

            items.push(ShellExItem {
                id: format!("{bitness}|{clsid}"),
                clsid,
                name,
                description,
                extension_type,
                extension_types,
                product_name,
                company,
                version,
                filename,
                threading_model,
                bitness: bitness.to_string(),
                file_types,
                registry_key,
                enabled,
                blocked_scope,
                needs_admin_to_enable,
                is_microsoft,
                file_missing,
                overlay_slot: collector.overlay_slot,
            });
        }

        items.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.clsid.cmp(&b.clsid))
        });
        Ok(items)
    }

    fn resolve_clsid(
        hkcu: &RegKey,
        hklm: &RegKey,
        clsid: &str,
        wow32: bool,
    ) -> (Option<String>, String, String, Option<String>) {
        let subkey = format!("Software\\Classes\\CLSID\\{clsid}");
        let attempts: [(&RegKey, &str, u32); 2] = [
            (hkcu, "HKCU", KEY_READ),
            (hklm, "HKLM", KEY_READ | view_flag(wow32)),
        ];
        for (root, prefix, flags) in attempts {
            let Ok(key) = root.open_subkey_with_flags(&subkey, flags) else {
                continue;
            };
            let name = key
                .get_value::<String, _>("")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let (filename, threading_model) =
                if let Ok(inproc) = key.open_subkey_with_flags("InprocServer32", flags) {
                    let dll = inproc
                        .get_value::<String, _>("")
                        .ok()
                        .map(|raw| resolve_program_path(&expand_env_vars(&raw)))
                        .unwrap_or_default();
                    let threading = inproc
                        .get_value::<String, _>("ThreadingModel")
                        .unwrap_or_default();
                    (dll, threading)
                } else if let Ok(local) = key.open_subkey_with_flags("LocalServer32", flags) {
                    let exe = local
                        .get_value::<String, _>("")
                        .ok()
                        .map(|raw| resolve_program_path(&expand_env_vars(&raw)))
                        .unwrap_or_default();
                    (exe, "Out-of-process".to_string())
                } else {
                    (String::new(), String::new())
                };

            let reg_path = if !wow32 || prefix == "HKCU" {
                format!("{prefix}\\{subkey}")
            } else {
                format!("HKLM\\Software\\WOW6432Node\\Classes\\CLSID\\{clsid}")
            };
            return (name, filename, threading_model, Some(reg_path));
        }
        (None, String::new(), String::new(), None)
    }

    pub fn set_enabled(clsid: &str, wow32: bool, enabled: bool) -> Result<BlockedScope, String> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let machine_flags = KEY_READ | KEY_SET_VALUE | view_flag(wow32);

        if enabled {
            // Remove from HKCU if present
            if let Ok(user_key) = hkcu.open_subkey_with_flags(BLOCKED_KEY, KEY_READ | KEY_SET_VALUE)
            {
                match user_key.delete_value(clsid) {
                    Ok(()) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err) => {
                        return Err(format!(
                            "Couldn't unblock the extension for current user: {err}"
                        ));
                    }
                }
            }
            // Remove from HKLM if present
            let machine_present = hklm
                .open_subkey_with_flags(BLOCKED_KEY, KEY_READ | view_flag(wow32))
                .ok()
                .is_some_and(|k| k.get_raw_value(clsid).is_ok());
            if machine_present {
                let machine_key = hklm
                    .open_subkey_with_flags(BLOCKED_KEY, machine_flags)
                    .map_err(|err| {
                        if err.raw_os_error() == Some(5)
                            || err.kind() == std::io::ErrorKind::PermissionDenied
                        {
                            ADMIN_ENABLE_ERR.to_string()
                        } else {
                            format!("Couldn't open machine Blocked key: {err}")
                        }
                    })?;
                match machine_key.delete_value(clsid) {
                    Ok(()) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err)
                        if err.raw_os_error() == Some(5)
                            || err.kind() == std::io::ErrorKind::PermissionDenied =>
                    {
                        return Err(ADMIN_ENABLE_ERR.into());
                    }
                    Err(err) => {
                        return Err(format!("Couldn't unblock the extension: {err}"));
                    }
                }
            }
            Ok(BlockedScope::None)
        } else if crate::storage::is_admin() {
            let (key, _) = hklm
                .create_subkey_with_flags(BLOCKED_KEY, machine_flags)
                .map_err(|err| format!("Couldn't open machine Blocked key: {err}"))?;
            key.set_value(clsid, &"Blocked by ce-desktop-tools")
                .map_err(|err| format!("Couldn't block shell extension: {err}"))?;
            Ok(BlockedScope::Machine)
        } else {
            let (key, _) = hkcu
                .create_subkey_with_flags(BLOCKED_KEY, KEY_READ | KEY_SET_VALUE)
                .map_err(|err| format!("Couldn't open user Blocked key: {err}"))?;
            key.set_value(clsid, &"Blocked by ce-desktop-tools")
                .map_err(|err| format!("Couldn't block shell extension: {err}"))?;
            Ok(BlockedScope::User)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ShellExType, canonical_clsid, primary_extension_type};

    #[test]
    fn validates_and_normalizes_clsids() {
        assert_eq!(
            canonical_clsid(" {a1b2c3d4-e5f6-7890-abcd-ef0123456789} ").as_deref(),
            Some("{A1B2C3D4-E5F6-7890-ABCD-EF0123456789}")
        );
        assert_eq!(canonical_clsid("not-a-clsid"), None);
        assert_eq!(
            canonical_clsid("{A1B2C3D4-E5F6-7890-ABCD-EF012345678Z}"),
            None
        );
    }

    #[test]
    fn prefers_concrete_handler_over_approved_type() {
        assert_eq!(
            primary_extension_type(&[ShellExType::Approved, ShellExType::ContextMenu]),
            ShellExType::ContextMenu
        );
        assert_eq!(
            primary_extension_type(&[ShellExType::Approved]),
            ShellExType::Approved
        );
    }
}
