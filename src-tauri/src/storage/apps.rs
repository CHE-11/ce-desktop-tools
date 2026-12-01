//! Installed programs from the Windows uninstall list, with their size and a
//! way to start their uninstaller.

use serde::Serialize;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    /// `hive|view|key`, used to find the uninstaller again.
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    /// `YYYY-MM-DD`, or empty when the app did not record it.
    pub install_date: String,
    pub size: u64,
    /// `measured` from the last scan, `estimated` by the installer, or `unknown`.
    pub size_source: String,
    pub install_location: String,
    pub per_machine: bool,
}

/// Values read from one uninstall key.
#[derive(Clone, Debug, Default)]
pub struct RawApp {
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub install_date: String,
    pub estimated_kb: u32,
    pub install_location: String,
    pub uninstall: String,
    pub system_component: bool,
    pub parent_key: String,
    pub release_type: String,
}

pub fn format_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() == 8 && raw.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("{}-{}-{}", &raw[..4], &raw[4..6], &raw[6..])
    } else {
        String::new()
    }
}

/// Turns one key into a listed app, or leaves out updates, hidden parts, and entries with no uninstaller.
pub fn entry(
    raw: &RawApp,
    hive: &str,
    per_machine: bool,
    measured: Option<u64>,
) -> Option<InstalledApp> {
    let name = raw.name.trim();
    if name.is_empty()
        || raw.system_component
        || !raw.parent_key.trim().is_empty()
        || raw.uninstall.trim().is_empty()
    {
        return None;
    }
    if ["update", "hotfix", "security update", "service pack"]
        .iter()
        .any(|kind| raw.release_type.trim().eq_ignore_ascii_case(kind))
    {
        return None;
    }
    let location = raw
        .install_location
        .trim()
        .trim_matches('"')
        .trim_end_matches('\\')
        .to_string();
    let (size, size_source) = match (measured, raw.estimated_kb) {
        (Some(size), _) if size > 0 => (size, "measured"),
        (_, kb) if kb > 0 => (u64::from(kb) * 1024, "estimated"),
        _ => (0, "unknown"),
    };
    Some(InstalledApp {
        id: format!("{hive}|{}", raw.key),
        name: name.to_string(),
        publisher: raw.publisher.trim().to_string(),
        version: raw.version.trim().to_string(),
        install_date: format_date(&raw.install_date),
        size,
        size_source: size_source.into(),
        install_location: location,
        per_machine,
    })
}

/// Splits an uninstall command into the program and its arguments.
pub fn split_command(command: &str) -> (String, String) {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
    }
    let lower = command.to_ascii_lowercase();
    if let Some(at) = lower.find(".exe") {
        let end = at + 4;
        return (
            command[..end].to_string(),
            command[end..].trim().to_string(),
        );
    }
    match command.split_once(' ') {
        Some((program, args)) => (program.to_string(), args.trim().to_string()),
        None => (command.to_string(), String::new()),
    }
}

/// `MsiExec /I{...}` opens the installer's change screen. `/X` uninstalls.
pub fn uninstall_args(program: &str, args: &str) -> String {
    let is_msi = program.rsplit(['\\', '/']).next().is_some_and(|name| {
        name.eq_ignore_ascii_case("msiexec.exe") || name.eq_ignore_ascii_case("msiexec")
    });
    if is_msi {
        let trimmed = args.trim_start();
        if let Some(rest) = trimmed
            .strip_prefix("/I")
            .or_else(|| trimmed.strip_prefix("/i"))
        {
            return format!("/X{rest}");
        }
    }
    args.to_string()
}

/// Some installers record a shared folder such as `C:\Program Files` as their
/// location. Measuring that would give the app the size of every program.
pub fn is_own_folder(location: &str) -> bool {
    let parts: Vec<&str> = location
        .trim_end_matches('\\')
        .split('\\')
        .filter(|part| !part.is_empty())
        .collect();
    let shared = [
        "program files",
        "program files (x86)",
        "programdata",
        "users",
        "windows",
        "appdata",
        "local",
        "roaming",
        "programs",
    ];
    parts.len() >= 2
        && parts[0].len() == 2
        && !shared.contains(&parts[parts.len() - 1].to_ascii_lowercase().as_str())
}

#[cfg(windows)]
fn hives() -> Vec<(&'static str, winreg::RegKey, u32, bool)> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    vec![
        (
            "hklm64",
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_64KEY,
            true,
        ),
        (
            "hklm32",
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_32KEY,
            true,
        ),
        ("hkcu", RegKey::predef(HKEY_CURRENT_USER), 0, false),
    ]
}

#[cfg(windows)]
fn read_raw(key: &winreg::RegKey, name: &str) -> RawApp {
    let text = |value: &str| key.get_value::<String, _>(value).unwrap_or_default();
    RawApp {
        key: name.to_string(),
        name: text("DisplayName"),
        publisher: text("Publisher"),
        version: text("DisplayVersion"),
        install_date: text("InstallDate"),
        estimated_kb: key.get_value::<u32, _>("EstimatedSize").unwrap_or(0),
        install_location: text("InstallLocation"),
        uninstall: text("UninstallString"),
        system_component: key.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1,
        parent_key: text("ParentKeyName"),
        release_type: text("ReleaseType"),
    }
}

#[cfg(windows)]
pub fn list(measured: impl Fn(&str) -> Option<u64>) -> Vec<InstalledApp> {
    use winreg::enums::KEY_READ;

    let mut apps: Vec<InstalledApp> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (hive, root, view, per_machine) in hives() {
        let Ok(list) = root.open_subkey_with_flags(UNINSTALL, KEY_READ | view) else {
            continue;
        };
        for name in list.enum_keys().filter_map(Result::ok) {
            let Ok(key) = list.open_subkey_with_flags(&name, KEY_READ | view) else {
                continue;
            };
            let raw = read_raw(&key, &name);
            let location = raw.install_location.trim().trim_matches('"').to_string();
            let size = if is_own_folder(&location) {
                measured(&location)
            } else {
                None
            };
            let Some(app) = entry(&raw, hive, per_machine, size) else {
                continue;
            };
            if seen.insert((app.name.to_lowercase(), app.version.to_lowercase())) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|left, right| {
        right
            .size
            .cmp(&left.size)
            .then_with(|| left.name.cmp(&right.name))
    });
    apps
}

#[cfg(windows)]
pub fn uninstall(id: &str) -> Result<String, String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};
    use winreg::enums::KEY_READ;

    let mut parts = id.splitn(2, '|');
    let (Some(hive), Some(key_name)) = (parts.next(), parts.next()) else {
        return Err("That app is not in the list any more.".into());
    };
    let (_, root, view, per_machine) = hives()
        .into_iter()
        .find(|(name, ..)| *name == hive)
        .ok_or("That app is not in the list any more.")?;
    let key = root
        .open_subkey_with_flags(format!(r"{UNINSTALL}\{key_name}"), KEY_READ | view)
        .map_err(|_| "That app was already uninstalled.".to_string())?;
    let raw = read_raw(&key, key_name);
    if raw.uninstall.trim().is_empty() {
        return Err(format!("{} has no uninstaller.", raw.name));
    }
    let (program, args) = split_command(&raw.uninstall);
    let args = uninstall_args(&program, &args);
    let program_wide = super::wide(&program);
    let args_wide = super::wide(&args);
    let code = unsafe {
        ShellExecuteW(
            None,
            if per_machine { w!("runas") } else { w!("open") },
            PCWSTR(program_wide.as_ptr()),
            if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args_wide.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = code.0 as isize;
    if code <= 32 {
        return Err(match code {
            5 => "Administrator rights were not granted.".into(),
            2 | 3 => format!("The uninstaller for {} is missing.", raw.name),
            other => format!("Couldn't start the uninstaller (Windows error {other})."),
        });
    }
    Ok(raw.name)
}

#[cfg(not(windows))]
pub fn list(_measured: impl Fn(&str) -> Option<u64>) -> Vec<InstalledApp> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn uninstall(_id: &str) -> Result<String, String> {
    Err("Uninstalling only works on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str) -> RawApp {
        RawApp {
            key: "{ABC}".into(),
            name: name.into(),
            uninstall: r#""C:\Program Files\App\unins000.exe" /SILENT"#.into(),
            estimated_kb: 2048,
            install_date: "20240115".into(),
            ..RawApp::default()
        }
    }

    #[test]
    fn listed_apps_need_a_name_and_an_uninstaller() {
        let app = entry(&raw("App"), "hkcu", false, None).unwrap();
        assert_eq!(app.id, "hkcu|{ABC}");
        assert_eq!(app.size, 2 * 1024 * 1024);
        assert_eq!(app.size_source, "estimated");
        assert_eq!(app.install_date, "2024-01-15");

        let measured = entry(&raw("App"), "hkcu", false, Some(5000)).unwrap();
        assert_eq!(
            (measured.size, measured.size_source.as_str()),
            (5000, "measured")
        );

        assert!(entry(&raw(" "), "hkcu", false, None).is_none());
        let hidden = RawApp {
            system_component: true,
            ..raw("Runtime")
        };
        assert!(entry(&hidden, "hkcu", false, None).is_none());
        let update = RawApp {
            release_type: "Security Update".into(),
            ..raw("KB123")
        };
        assert!(entry(&update, "hkcu", false, None).is_none());
        let child = RawApp {
            parent_key: "Office".into(),
            ..raw("Office part")
        };
        assert!(entry(&child, "hkcu", false, None).is_none());
        let orphan = RawApp {
            uninstall: String::new(),
            ..raw("Gone")
        };
        assert!(entry(&orphan, "hkcu", false, None).is_none());
    }

    #[test]
    fn uninstall_commands_split_into_program_and_arguments() {
        assert_eq!(
            split_command(r#""C:\Program Files\App\unins000.exe" /SILENT"#),
            (
                r"C:\Program Files\App\unins000.exe".into(),
                "/SILENT".into()
            )
        );
        assert_eq!(
            split_command(r"C:\Program Files\Tool\uninstall.exe --remove"),
            (
                r"C:\Program Files\Tool\uninstall.exe".into(),
                "--remove".into()
            )
        );
        assert_eq!(
            split_command("MsiExec.exe /I{1234-ABCD}"),
            ("MsiExec.exe".into(), "/I{1234-ABCD}".into())
        );
        assert_eq!(
            uninstall_args("MsiExec.exe", "/I{1234-ABCD}"),
            "/X{1234-ABCD}"
        );
        assert_eq!(uninstall_args(r"C:\App\unins.exe", "/I"), "/I");
        assert_eq!(format_date("2024"), "");
        assert!(is_own_folder(r"C:\Program Files\App\"));
        assert!(is_own_folder(r"D:\Python312"));
        assert!(!is_own_folder(r"C:\Program Files"));
        assert!(!is_own_folder(r"C:\Users\me\AppData\Local\Programs"));
        assert!(!is_own_folder(r"C:\"));
    }
}
