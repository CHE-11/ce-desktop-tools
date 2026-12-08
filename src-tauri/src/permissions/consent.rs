//! Windows privacy consent store for the current user.
//!
//! Each capability is a key under `ConsentStore`. Its `Value` is the switch for
//! the whole capability. A Store app has a subkey named for its package family
//! with its own `Value`. Desktop apps share `NonPackaged\Value`, and each one
//! that used the capability has a `NonPackaged` subkey named for its path with
//! `#` in place of `\`, holding `LastUsedTimeStart` and `LastUsedTimeStop`.
//! Windows ignores a `Value` on one desktop app, so those rules are enforced by
//! the watcher.

use serde::Serialize;

pub const ROOT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const NON_PACKAGED: &str = "NonPackaged";
/// 100 ns ticks between 1601-01-01 and 1970-01-01, in milliseconds.
const EPOCH_GAP_MS: u64 = 11_644_473_600_000;

const CAPABILITIES: &[(&str, &str)] = &[
    ("location", "Location"),
    ("webcam", "Camera"),
    ("microphone", "Microphone"),
    ("contacts", "Contacts"),
    ("appointments", "Calendar"),
    ("phoneCallHistory", "Call history"),
    ("phoneCall", "Phone calls"),
    ("email", "Email"),
    ("chat", "Messaging"),
    ("userNotificationListener", "Notifications"),
    ("userAccountInformation", "Account info"),
    ("radios", "Radios"),
    ("bluetoothSync", "Other devices"),
    ("broadFileSystemAccess", "File system"),
    ("documentsLibrary", "Documents"),
    ("picturesLibrary", "Pictures"),
    ("videosLibrary", "Videos"),
    ("musicLibrary", "Music library"),
    ("downloadsFolder", "Downloads folder"),
    ("graphicsCaptureProgrammatic", "Screenshots"),
    ("graphicsCaptureWithoutBorder", "Screenshot borders"),
    ("activity", "Motion"),
    ("humanPresence", "Presence sensing"),
    ("cellularData", "Cellular data"),
    ("gazeInput", "Eye tracker"),
    ("appDiagnostics", "App diagnostics"),
    ("userDataTasks", "Tasks"),
    ("voiceActivation", "Voice activation"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionApp {
    /// Subkey name: a package family name, or a desktop path with `#` for `\`.
    pub key: String,
    /// `packaged` or `desktop`.
    pub kind: String,
    pub name: String,
    /// Full path for a desktop app. Package family name for a Store app.
    pub path: String,
    /// `None` when Windows has no value for this app.
    pub allowed: Option<bool>,
    pub in_use: bool,
    pub last_used_start: u64,
    pub last_used_stop: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionCapability {
    pub id: String,
    pub label: String,
    pub allowed: Option<bool>,
    pub desktop_allowed: Option<bool>,
    pub apps: Vec<PermissionApp>,
}

/// One desktop app's use of one capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopUse {
    pub path: String,
    pub start: u64,
    pub in_use: bool,
}

pub fn label(id: &str) -> String {
    CAPABILITIES
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| id.to_string())
}

pub fn is_known(id: &str) -> bool {
    CAPABILITIES.iter().any(|(known, _)| *known == id)
}

pub fn value_flag(value: Option<&str>) -> Option<bool> {
    match value.map(str::trim) {
        Some(text) if text.eq_ignore_ascii_case("allow") => Some(true),
        Some(text) if text.eq_ignore_ascii_case("deny") => Some(false),
        _ => None,
    }
}

pub fn decode_desktop_key(key: &str) -> String {
    key.replace('#', "\\")
}

/// Package family names look like `Microsoft.WindowsCamera_8wekyb3d8bbwe`.
pub fn package_label(family: &str) -> String {
    let base = family.split('_').next().unwrap_or(family);
    let short = base.rsplit('.').next().unwrap_or(base);
    if short.is_empty() {
        family.to_string()
    } else {
        short.to_string()
    }
}

pub fn file_label(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(path)
        .to_string()
}

pub fn filetime_millis(ticks: u64) -> u64 {
    if ticks == 0 {
        0
    } else {
        (ticks / 10_000).saturating_sub(EPOCH_GAP_MS)
    }
}

pub fn in_use(start: u64, stop: u64) -> bool {
    start > 0 && (stop == 0 || start > stop)
}

fn valid_key(key: &str) -> bool {
    !key.trim().is_empty()
        && key.chars().count() <= 512
        && !key.contains('\\')
        && !key.chars().any(char::is_control)
        && !key.eq_ignore_ascii_case(NON_PACKAGED)
}

fn check_capability(capability: &str) -> Result<(), String> {
    if is_known(capability) {
        Ok(())
    } else {
        Err(format!("{capability} is not a Windows permission."))
    }
}

fn flag_value(allowed: bool) -> &'static str {
    if allowed { "Allow" } else { "Deny" }
}

#[cfg(windows)]
mod registry {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    fn root() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    fn capability_path(capability: &str) -> String {
        format!(r"{ROOT}\{capability}")
    }

    fn read_value(key: &RegKey) -> Option<String> {
        key.get_value::<String, _>("Value").ok()
    }

    fn read_time(key: &RegKey, name: &str) -> u64 {
        key.get_value::<u64, _>(name).unwrap_or(0)
    }

    pub fn list() -> Result<Vec<PermissionCapability>, String> {
        let store = root()
            .open_subkey_with_flags(ROOT, KEY_READ)
            .map_err(|error| format!("Couldn't read Windows privacy settings: {error}"))?;
        let mut capabilities = Vec::new();
        for (id, label) in CAPABILITIES {
            let Ok(key) = store.open_subkey_with_flags(id, KEY_READ) else {
                continue;
            };
            let mut apps = Vec::new();
            let mut desktop_allowed = None;
            for name in key.enum_keys().flatten() {
                let Ok(child) = key.open_subkey_with_flags(&name, KEY_READ) else {
                    continue;
                };
                if name.eq_ignore_ascii_case(NON_PACKAGED) {
                    desktop_allowed = value_flag(read_value(&child).as_deref());
                    for desktop in child.enum_keys().flatten() {
                        let Ok(entry) = child.open_subkey_with_flags(&desktop, KEY_READ) else {
                            continue;
                        };
                        let start = read_time(&entry, "LastUsedTimeStart");
                        let stop = read_time(&entry, "LastUsedTimeStop");
                        let path = decode_desktop_key(&desktop);
                        apps.push(PermissionApp {
                            name: file_label(&path),
                            path,
                            key: desktop,
                            kind: "desktop".into(),
                            allowed: value_flag(read_value(&entry).as_deref()),
                            in_use: in_use(start, stop),
                            last_used_start: filetime_millis(start),
                            last_used_stop: filetime_millis(stop),
                        });
                    }
                    continue;
                }
                let start = read_time(&child, "LastUsedTimeStart");
                let stop = read_time(&child, "LastUsedTimeStop");
                apps.push(PermissionApp {
                    name: package_label(&name),
                    path: name.clone(),
                    key: name,
                    kind: "packaged".into(),
                    allowed: value_flag(read_value(&child).as_deref()),
                    in_use: in_use(start, stop),
                    last_used_start: filetime_millis(start),
                    last_used_stop: filetime_millis(stop),
                });
            }
            apps.sort_by(|left, right| {
                right
                    .in_use
                    .cmp(&left.in_use)
                    .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            });
            capabilities.push(PermissionCapability {
                id: (*id).to_string(),
                label: (*label).to_string(),
                allowed: value_flag(read_value(&key).as_deref()),
                desktop_allowed,
                apps,
            });
        }
        Ok(capabilities)
    }

    pub fn set_capability(capability: &str, target: &str, allowed: bool) -> Result<(), String> {
        let path = match target {
            "all" => capability_path(capability),
            "desktop" => format!(r"{}\{NON_PACKAGED}", capability_path(capability)),
            _ => return Err("Choose all apps or desktop apps.".into()),
        };
        let (key, _) = root()
            .create_subkey_with_flags(&path, KEY_WRITE)
            .map_err(|error| format!("Couldn't change {}: {error}", label(capability)))?;
        key.set_value("Value", &flag_value(allowed))
            .map_err(|error| format!("Couldn't change {}: {error}", label(capability)))
    }

    pub fn app_value(capability: &str, key: &str) -> Option<String> {
        root()
            .open_subkey_with_flags(format!(r"{}\{key}", capability_path(capability)), KEY_READ)
            .ok()
            .and_then(|entry| read_value(&entry))
    }

    pub fn write_app_value(capability: &str, key: &str, value: Option<&str>) -> Result<(), String> {
        let path = format!(r"{}\{key}", capability_path(capability));
        let failed = |error: std::io::Error| {
            format!(
                "Couldn't change {} for {}: {error}",
                label(capability),
                package_label(key)
            )
        };
        match value {
            Some(value) => {
                let (entry, _) = root()
                    .create_subkey_with_flags(&path, KEY_WRITE)
                    .map_err(failed)?;
                entry.set_value("Value", &value).map_err(failed)
            }
            None => match root().open_subkey_with_flags(&path, KEY_WRITE) {
                Ok(entry) => match entry.delete_value("Value") {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        Err(failed(error))
                    }
                    _ => Ok(()),
                },
                Err(_) => Ok(()),
            },
        }
    }

    pub fn desktop_uses(capability: &str) -> Vec<DesktopUse> {
        let path = format!(r"{}\{NON_PACKAGED}", capability_path(capability));
        let Ok(key) = root().open_subkey_with_flags(path, KEY_READ) else {
            return Vec::new();
        };
        key.enum_keys()
            .flatten()
            .filter_map(|name| {
                let entry = key.open_subkey_with_flags(&name, KEY_READ).ok()?;
                let start = read_time(&entry, "LastUsedTimeStart");
                let stop = read_time(&entry, "LastUsedTimeStop");
                Some(DesktopUse {
                    path: decode_desktop_key(&name),
                    start,
                    in_use: in_use(start, stop),
                })
            })
            .collect()
    }
}

pub fn list() -> Result<Vec<PermissionCapability>, String> {
    #[cfg(windows)]
    {
        registry::list()
    }
    #[cfg(not(windows))]
    {
        Err("Permissions only works on Windows.".into())
    }
}

pub fn set_capability(capability: &str, target: &str, allowed: bool) -> Result<(), String> {
    check_capability(capability)?;
    #[cfg(windows)]
    {
        registry::set_capability(capability, target, allowed)
    }
    #[cfg(not(windows))]
    {
        let _ = (target, allowed);
        Err("Permissions only works on Windows.".into())
    }
}

/// Sets one Store app's switch. Desktop apps are not honored by Windows.
pub fn set_app(capability: &str, key: &str, allowed: bool) -> Result<(), String> {
    write_app_value(capability, key, Some(flag_value(allowed)))
}

pub fn app_value(capability: &str, key: &str) -> Option<String> {
    if !is_known(capability) || !valid_key(key) {
        return None;
    }
    #[cfg(windows)]
    {
        registry::app_value(capability, key)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Writes or, with `None`, removes one Store app's `Value`.
pub fn write_app_value(capability: &str, key: &str, value: Option<&str>) -> Result<(), String> {
    check_capability(capability)?;
    if !valid_key(key) {
        return Err("That app has no package name.".into());
    }
    #[cfg(windows)]
    {
        registry::write_app_value(capability, key, value)
    }
    #[cfg(not(windows))]
    {
        let _ = value;
        Err("Permissions only works on Windows.".into())
    }
}

pub fn desktop_uses(capability: &str) -> Vec<DesktopUse> {
    if !is_known(capability) {
        return Vec::new();
    }
    #[cfg(windows)]
    {
        registry::desktop_uses(capability)
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_desktop_key() {
        let path = decode_desktop_key("C:#Program Files#Zoom#bin#Zoom.exe");
        assert_eq!(path, r"C:\Program Files\Zoom\bin\Zoom.exe");
        assert_eq!(file_label(&path), "Zoom.exe");
    }

    #[test]
    fn shortens_a_package_family() {
        assert_eq!(
            package_label("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            "WindowsCamera"
        );
        assert_eq!(package_label("Zoom"), "Zoom");
    }

    #[test]
    fn converts_filetime_and_detects_use() {
        assert_eq!(filetime_millis(0), 0);
        assert_eq!(filetime_millis(116_444_736_000_000_000), 0);
        assert_eq!(filetime_millis(116_444_736_000_000_000 + 10_000_000), 1000);
        assert!(in_use(5, 0));
        assert!(in_use(9, 5));
        assert!(!in_use(5, 9));
        assert!(!in_use(0, 0));
    }

    #[test]
    fn reads_allow_and_deny() {
        assert_eq!(value_flag(Some("Allow")), Some(true));
        assert_eq!(value_flag(Some("deny")), Some(false));
        assert_eq!(value_flag(Some("Prompt")), None);
        assert_eq!(value_flag(None), None);
    }

    #[test]
    fn rejects_unknown_capabilities_and_bad_keys() {
        assert!(is_known("microphone"));
        assert!(!is_known("teleport"));
        assert!(!valid_key(r"a\b"));
        assert!(!valid_key("NonPackaged"));
        assert!(valid_key("Microsoft.WindowsCamera_8wekyb3d8bbwe"));
        assert!(set_capability("teleport", "all", true).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn lists_this_computers_consent_store() {
        let capabilities = list().expect("consent store");
        assert!(
            capabilities
                .iter()
                .any(|capability| capability.id == "microphone" || capability.id == "location"),
            "expected microphone or location, got {:?}",
            capabilities
                .iter()
                .map(|capability| &capability.id)
                .collect::<Vec<_>>()
        );
        for capability in &capabilities {
            assert!(capability.apps.iter().all(|app| !app.key.is_empty()));
            assert!(
                capability
                    .apps
                    .iter()
                    .filter(|app| app.kind == "desktop")
                    .all(|app| !app.path.contains('#'))
            );
        }
    }
}
