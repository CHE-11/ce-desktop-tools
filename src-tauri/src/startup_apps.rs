//! Programs Windows starts at sign-in or boot, from every place it looks.
//!
//! Task Manager's Startup tab only reads the Run keys and the Startup folders.
//! This also lists RunOnce, policy Run keys, logon and boot scheduled tasks,
//! automatic services, Winlogon and pending Active Setup commands.
//!
//! Each switch uses the setting Windows itself reads where one exists:
//! StartupApproved for Run keys and Startup folders, the task's Enabled flag,
//! the service start type, and Active Setup's IsInstalled. RunOnce and policy
//! Run values have no such setting, so turning one off parks the value under
//! this app's own key until it is turned back on.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Run,
    RunOnce,
    StartupFolder,
    ScheduledTask,
    Service,
    Winlogon,
    ActiveSetup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    User,
    Machine,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub path: String,
    pub publisher: String,
    pub source: Source,
    pub location: String,
    pub scope: Scope,
    pub enabled: bool,
    pub can_toggle: bool,
    pub needs_admin: bool,
    pub is_microsoft: bool,
    pub file_missing: bool,
    pub in_task_manager: bool,
    pub trigger: String,
}

impl StartupItem {
    fn new(id: String, name: String, command: String, source: Source, location: String) -> Self {
        Self {
            id,
            name,
            command,
            path: String::new(),
            publisher: String::new(),
            source,
            location,
            scope: Scope::User,
            enabled: true,
            can_toggle: true,
            needs_admin: false,
            is_microsoft: false,
            file_missing: false,
            in_task_manager: false,
            trigger: String::new(),
        }
    }
}

const ADMIN_NEEDED: &str = "Windows needs administrator rights to change this entry. Restart the app as administrator and try again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hive {
    User,
    Machine,
}

impl Hive {
    fn tag(self) -> &'static str {
        match self {
            Hive::User => "hkcu",
            Hive::Machine => "hklm",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Hive::User => "HKCU",
            Hive::Machine => "HKLM",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "hkcu" => Some(Hive::User),
            "hklm" => Some(Hive::Machine),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunKind {
    Run,
    RunOnce,
    Policy,
}

impl RunKind {
    fn tag(self) -> &'static str {
        match self {
            RunKind::Run => "run",
            RunKind::RunOnce => "runonce",
            RunKind::Policy => "policy",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "run" => Some(RunKind::Run),
            "runonce" => Some(RunKind::RunOnce),
            "policy" => Some(RunKind::Policy),
            _ => None,
        }
    }

    fn subkey(self) -> &'static str {
        match self {
            RunKind::Run => "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            RunKind::RunOnce => "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            RunKind::Policy => {
                "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer\\Run"
            }
        }
    }
}

/// Every Run-style key Windows reads at sign-in. HKCU has no 32-bit view.
const RUN_KEYS: [(Hive, bool, RunKind); 8] = [
    (Hive::User, false, RunKind::Run),
    (Hive::User, false, RunKind::RunOnce),
    (Hive::User, false, RunKind::Policy),
    (Hive::Machine, false, RunKind::Run),
    (Hive::Machine, false, RunKind::RunOnce),
    (Hive::Machine, false, RunKind::Policy),
    (Hive::Machine, true, RunKind::Run),
    (Hive::Machine, true, RunKind::RunOnce),
];

fn run_key_label(hive: Hive, wow32: bool, kind: RunKind) -> String {
    let subkey = kind.subkey();
    let shown = if wow32 {
        subkey.replacen("Software\\", "Software\\WOW6432Node\\", 1)
    } else {
        subkey.to_string()
    };
    format!("{}\\{shown}", hive.label())
}

fn parked_subkey(hive: Hive, wow32: bool, kind: RunKind) -> String {
    format!(
        "Software\\ce-desktop-tools\\StartupApps\\Parked\\{}-{}-{}",
        hive.tag(),
        view_tag(wow32),
        kind.tag()
    )
}

const SERVICE_BACKUP_KEY: &str = "Software\\ce-desktop-tools\\StartupApps\\Services";
const SERVICES_KEY: &str = "SYSTEM\\CurrentControlSet\\Services";
const RESTART_NOTE: &str = "This service belongs to a packaged app, so Windows' service manager won't change it directly. The start type was saved in the service's registry settings instead and takes effect after you restart Windows.";
const APPROVED_ROOT: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";
const WINLOGON_KEY: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon";
const ACTIVE_SETUP_KEY: &str = "Software\\Microsoft\\Active Setup\\Installed Components";

fn view_tag(wow32: bool) -> &'static str {
    if wow32 { "32" } else { "64" }
}

/// Which StartupApproved list Task Manager keeps for a Run key.
fn approved_subkey(hive: Hive, wow32: bool) -> String {
    let list = if hive == Hive::Machine && wow32 {
        "Run32"
    } else {
        "Run"
    };
    format!("{APPROVED_ROOT}\\{list}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ItemId {
    Registry {
        hive: Hive,
        wow32: bool,
        kind: RunKind,
        name: String,
    },
    Folder {
        common: bool,
        file: String,
    },
    Task {
        path: String,
    },
    Service {
        name: String,
    },
    Winlogon {
        hive: Hive,
        value: String,
        index: usize,
    },
    ActiveSetup {
        wow32: bool,
        guid: String,
    },
}

impl ItemId {
    fn encode(&self) -> String {
        match self {
            ItemId::Registry {
                hive,
                wow32,
                kind,
                name,
            } => format!(
                "reg:{}:{}:{}:{name}",
                hive.tag(),
                view_tag(*wow32),
                kind.tag()
            ),
            ItemId::Folder { common, file } => {
                format!("folder:{}:{file}", if *common { "common" } else { "user" })
            }
            ItemId::Task { path } => format!("task:{path}"),
            ItemId::Service { name } => format!("svc:{name}"),
            ItemId::Winlogon { hive, value, index } => {
                format!("winlogon:{}:{value}:{index}", hive.tag())
            }
            ItemId::ActiveSetup { wow32, guid } => {
                format!("activesetup:{}:{guid}", view_tag(*wow32))
            }
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let (kind, rest) = text.split_once(':')?;
        let view = |tag: &str| match tag {
            "64" => Some(false),
            "32" => Some(true),
            _ => None,
        };
        match kind {
            "reg" => {
                let mut parts = rest.splitn(4, ':');
                let hive = Hive::parse(parts.next()?)?;
                let wow32 = view(parts.next()?)?;
                let kind = RunKind::parse(parts.next()?)?;
                let name = parts.next()?.to_string();
                Some(ItemId::Registry {
                    hive,
                    wow32,
                    kind,
                    name,
                })
            }
            "folder" => {
                let (scope, file) = rest.split_once(':')?;
                let common = match scope {
                    "user" => false,
                    "common" => true,
                    _ => return None,
                };
                (!file.is_empty()).then(|| ItemId::Folder {
                    common,
                    file: file.to_string(),
                })
            }
            "task" => (!rest.is_empty()).then(|| ItemId::Task {
                path: rest.to_string(),
            }),
            "svc" => (!rest.is_empty()).then(|| ItemId::Service {
                name: rest.to_string(),
            }),
            "winlogon" => {
                let mut parts = rest.splitn(3, ':');
                let hive = Hive::parse(parts.next()?)?;
                let value = parts.next()?.to_string();
                let index = parts.next()?.parse().ok()?;
                Some(ItemId::Winlogon { hive, value, index })
            }
            "activesetup" => {
                let (tag, guid) = rest.split_once(':')?;
                Some(ItemId::ActiveSetup {
                    wow32: view(tag)?,
                    guid: guid.to_string(),
                })
            }
            _ => None,
        }
    }
}

/// StartupApproved data: 12 bytes. An even first byte means enabled. A
/// disabled entry stores when it was turned off as a FILETIME at offset 4.
fn approved_bytes(enabled: bool, filetime: u64) -> Vec<u8> {
    let mut bytes = vec![0u8; 12];
    if enabled {
        bytes[0] = 0x02;
    } else {
        bytes[0] = 0x03;
        bytes[4..12].copy_from_slice(&filetime.to_le_bytes());
    }
    bytes
}

fn approved_enabled(bytes: &[u8]) -> bool {
    bytes.first().is_none_or(|first| first & 1 == 0)
}

fn now_filetime() -> u64 {
    const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_EPOCH_AS_FILETIME + since.as_secs() * 10_000_000 + u64::from(since.subsec_nanos() / 100)
}

/// Active Setup versions look like `1,0,2,3` or `10.0.1`.
fn version_newer(machine: &str, user: &str) -> bool {
    let parts = |text: &str| -> Vec<u64> {
        text.split([',', '.'])
            .map(|part| part.trim().parse().unwrap_or(0))
            .collect()
    };
    let machine = parts(machine);
    let user = parts(user);
    let len = machine.len().max(user.len());
    for index in 0..len {
        let left = machine.get(index).copied().unwrap_or(0);
        let right = user.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn expand_env_with(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match lookup(name) {
                    Some(value) => out.push_str(&value),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn expand_env(text: &str) -> String {
    expand_env_with(text, |name| std::env::var(name).ok())
}

const PROGRAM_EXTENSIONS: [&str; 10] = [
    ".exe", ".dll", ".bat", ".cmd", ".com", ".vbs", ".js", ".ps1", ".lnk", ".scr",
];

/// Splits a command line into the program and its arguments. An unquoted
/// program path may contain spaces, so it ends after the first known program
/// extension when there is one.
fn split_command(command: &str) -> (String, String) {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return match quoted.find('"') {
            Some(end) => (
                quoted[..end].trim().to_string(),
                quoted[end + 1..].trim().to_string(),
            ),
            None => (quoted.trim().to_string(), String::new()),
        };
    }
    let lower = command.to_ascii_lowercase();
    let mut best: Option<usize> = None;
    for extension in PROGRAM_EXTENSIONS {
        let mut from = 0;
        while let Some(found) = lower[from..].find(extension) {
            let end = from + found + extension.len();
            let boundary = lower[end..]
                .chars()
                .next()
                .is_none_or(|next| next.is_whitespace() || next == ',');
            if boundary {
                best = Some(best.map_or(end, |current| current.min(end)));
                break;
            }
            from = end;
        }
    }
    let end = best.unwrap_or_else(|| command.find(char::is_whitespace).unwrap_or(command.len()));
    (
        command[..end].trim().to_string(),
        command[end..].trim_start_matches(',').trim().to_string(),
    )
}

fn program_stem(program: &str) -> String {
    let name = program
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    name.strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(name)
}

/// The command a launcher program runs, so the list shows the real program
/// rather than `rundll32`, `cmd` or a script host.
fn inner_command(program: &str, args: &str) -> Option<String> {
    let lower = args.to_ascii_lowercase();
    let inner = match program_stem(program).as_str() {
        "rundll32" => {
            let (dll, _) = split_command(args);
            dll.split(',').next().unwrap_or_default().trim().to_string()
        }
        "cmd" => {
            let at = ["/c ", "/k "]
                .iter()
                .filter_map(|flag| lower.find(flag))
                .min()?;
            args[at + 3..].trim().to_string()
        }
        "powershell" | "pwsh" => {
            let at = lower.find("-file ")?;
            let (script, _) = split_command(&args[at + 6..]);
            quote_if_spaced(&script)
        }
        "start" => {
            let mut rest = args.trim();
            if let Some(after) = rest.strip_prefix("\"\"") {
                rest = after.trim_start();
            }
            while rest.starts_with('/') {
                rest = rest
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, tail)| tail.trim_start());
            }
            rest.to_string()
        }
        "wscript" | "cscript" | "mshta" => {
            let mut rest = args.trim();
            while rest.starts_with('/') {
                rest = rest
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, tail)| tail.trim_start());
            }
            let (script, _) = split_command(rest);
            quote_if_spaced(&script)
        }
        _ => return None,
    };
    (!inner.is_empty()).then_some(inner)
}

fn quote_if_spaced(path: &str) -> String {
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path.to_string()
    }
}

/// The program file a command line ends up running.
fn command_target(command: &str) -> String {
    let mut current = expand_env(command);
    for _ in 0..4 {
        let (program, args) = split_command(&current);
        match inner_command(&program, &args) {
            Some(inner) => current = inner,
            None => return resolve_program(&program),
        }
    }
    let (program, _) = split_command(&current);
    resolve_program(&program)
}

fn resolve_program(program: &str) -> String {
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

fn is_microsoft(publisher: &str) -> bool {
    publisher.to_ascii_lowercase().contains("microsoft")
}

const PROTECTED: &str = "Windows protects this entry, so even an administrator can't change it here. Turn it off in the program's own settings, or uninstall the program.";

/// Access denied means different things depending on whether this app is elevated.
fn denied_message() -> String {
    if crate::storage::is_admin() {
        PROTECTED.into()
    } else {
        ADMIN_NEEDED.into()
    }
}

fn io_error(context: &str, error: std::io::Error) -> String {
    if error.raw_os_error() == Some(5) || error.kind() == std::io::ErrorKind::PermissionDenied {
        denied_message()
    } else {
        format!("{context}: {error}")
    }
}

pub fn list() -> Result<Vec<StartupItem>, String> {
    imp::list()
}

/// Returns a note when the change only applies after Windows restarts.
pub fn set_enabled(id: &str, enabled: bool) -> Result<Option<String>, String> {
    let parsed =
        ItemId::parse(id).ok_or_else(|| "That startup entry isn't recognised.".to_string())?;
    imp::set_enabled(&parsed, enabled)
}

/// Deletes the entry itself, for programs that were uninstalled but left their
/// startup entry behind.
pub fn remove(id: &str) -> Result<(), String> {
    let parsed =
        ItemId::parse(id).ok_or_else(|| "That startup entry isn't recognised.".to_string())?;
    imp::remove(&parsed)
}

#[cfg(not(windows))]
mod imp {
    use super::{ItemId, StartupItem};

    pub fn list() -> Result<Vec<StartupItem>, String> {
        Err("Startup Apps only works on Windows.".into())
    }

    pub fn set_enabled(_id: &ItemId, _enabled: bool) -> Result<Option<String>, String> {
        Err("Startup Apps only works on Windows.".into())
    }

    pub fn remove(_id: &ItemId) -> Result<(), String> {
        Err("Startup Apps only works on Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};
    use winreg::RegKey;
    use winreg::RegValue;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ALL_ACCESS, KEY_READ, KEY_SET_VALUE,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY, RegType,
    };
    use winreg::types::FromRegValue;

    fn root(hive: Hive) -> RegKey {
        RegKey::predef(match hive {
            Hive::User => HKEY_CURRENT_USER,
            Hive::Machine => HKEY_LOCAL_MACHINE,
        })
    }

    fn view_flag(wow32: bool) -> u32 {
        if wow32 {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        }
    }

    fn open(hive: Hive, path: &str, wow32: bool) -> Option<RegKey> {
        root(hive)
            .open_subkey_with_flags(path, KEY_READ | view_flag(wow32))
            .ok()
    }

    fn open_for_write(hive: Hive, path: &str, wow32: bool) -> Result<RegKey, String> {
        root(hive)
            .create_subkey_with_flags(path, KEY_ALL_ACCESS | view_flag(wow32))
            .map(|(key, _)| key)
            .map_err(|error| io_error("Couldn't open the registry key", error))
    }

    fn string_values(key: &RegKey) -> Vec<(String, String)> {
        key.enum_values()
            .flatten()
            .filter(|(_, value)| matches!(value.vtype, RegType::REG_SZ | RegType::REG_EXPAND_SZ))
            .filter_map(|(name, value)| {
                let text = String::from_reg_value(&value).ok()?;
                let text = text.trim().to_string();
                (!text.is_empty()).then_some((name, text))
            })
            .collect()
    }

    #[derive(Default)]
    struct Publishers {
        by_path: HashMap<String, String>,
    }

    impl Publishers {
        fn of(&mut self, path: &str) -> String {
            if path.is_empty() {
                return String::new();
            }
            self.by_path
                .entry(path.to_lowercase())
                .or_insert_with(|| {
                    crate::desktop_app_details::read_file_version(Path::new(path))
                        .0
                        .unwrap_or_default()
                })
                .clone()
        }
    }

    fn describe(item: &mut StartupItem, publishers: &mut Publishers) {
        if item.path.is_empty() && !item.command.is_empty() {
            item.path = command_target(&item.command);
        }
        if !item.path.contains(['\\', '/']) {
            item.path.clear();
        }
        if !item.path.is_empty() {
            item.file_missing = !Path::new(&item.path).exists();
            let publisher = publishers.of(&item.path);
            if !publisher.is_empty() {
                item.publisher = publisher;
            }
        }
        item.is_microsoft = item.is_microsoft || is_microsoft(&item.publisher);
    }

    pub fn list() -> Result<Vec<StartupItem>, String> {
        crate::processes::with_com(|| {
            let mut items = Vec::new();
            run_keys(&mut items);
            startup_folders(&mut items);
            winlogon(&mut items);
            active_setup(&mut items);
            scheduled_tasks(&mut items);
            services(&mut items);
            let mut publishers = Publishers::default();
            for item in &mut items {
                describe(item, &mut publishers);
            }
            items.sort_by(|left, right| {
                left.name
                    .to_lowercase()
                    .cmp(&right.name.to_lowercase())
                    .then_with(|| left.id.cmp(&right.id))
            });
            items
        })
    }

    fn run_keys(items: &mut Vec<StartupItem>) {
        for (hive, wow32, kind) in RUN_KEYS {
            let location = run_key_label(hive, wow32, kind);
            let approved = (kind == RunKind::Run)
                .then(|| open(hive, &approved_subkey(hive, wow32), false))
                .flatten();
            let mut seen = HashSet::new();
            if let Some(key) = open(hive, kind.subkey(), wow32) {
                for (name, command) in string_values(&key) {
                    let enabled = approved
                        .as_ref()
                        .and_then(|list| list.get_raw_value(&name).ok())
                        .is_none_or(|value| approved_enabled(&value.bytes));
                    seen.insert(name.to_lowercase());
                    items.push(run_item(
                        hive, wow32, kind, name, command, &location, enabled,
                    ));
                }
            }
            if kind != RunKind::Run
                && let Some(parked) = open(Hive::User, &parked_subkey(hive, wow32, kind), false)
            {
                for (name, command) in string_values(&parked) {
                    if seen.contains(&name.to_lowercase()) {
                        continue;
                    }
                    items.push(run_item(hive, wow32, kind, name, command, &location, false));
                }
            }
        }
    }

    fn run_item(
        hive: Hive,
        wow32: bool,
        kind: RunKind,
        name: String,
        command: String,
        location: &str,
        enabled: bool,
    ) -> StartupItem {
        let id = ItemId::Registry {
            hive,
            wow32,
            kind,
            name: name.clone(),
        };
        let source = if kind == RunKind::RunOnce {
            Source::RunOnce
        } else {
            Source::Run
        };
        let display = if name.is_empty() {
            "(Default)".to_string()
        } else {
            name
        };
        let mut item =
            StartupItem::new(id.encode(), display, command, source, location.to_string());
        item.scope = if hive == Hive::Machine {
            Scope::Machine
        } else {
            Scope::User
        };
        item.needs_admin = hive == Hive::Machine;
        item.enabled = enabled;
        item.in_task_manager = kind == RunKind::Run;
        item.trigger = match kind {
            RunKind::RunOnce => "Next sign-in, once".into(),
            RunKind::Run | RunKind::Policy => "At sign-in".into(),
        };
        item
    }

    fn known_folder(guid: &windows::core::GUID) -> Option<PathBuf> {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};

        let wide = unsafe { SHGetKnownFolderPath(guid, KF_FLAG_DEFAULT, None) }.ok()?;
        let text = unsafe { wide.to_string() };
        unsafe { CoTaskMemFree(Some(wide.as_ptr().cast())) };
        let text = text.ok()?;
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    fn startup_folder(common: bool) -> Option<PathBuf> {
        use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};
        known_folder(if common {
            &FOLDERID_CommonStartup
        } else {
            &FOLDERID_Startup
        })
    }

    fn wide_text(buffer: &[u16]) -> String {
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end]).trim().to_string()
    }

    /// The target and arguments of a shortcut.
    fn read_shortcut(path: &Path) -> Option<(String, String)> {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{HSTRING, Interface};

        let link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
        let file: IPersistFile = link.cast().ok()?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        unsafe { file.Load(&HSTRING::from_wide(&wide), STGM_READ) }.ok()?;
        let mut target = vec![0u16; 1024];
        let _ = unsafe { link.GetPath(&mut target, std::ptr::null_mut(), 0) };
        let mut args = vec![0u16; 2048];
        let _ = unsafe { link.GetArguments(&mut args) };
        Some((wide_text(&target), wide_text(&args)))
    }

    fn startup_folders(items: &mut Vec<StartupItem>) {
        for common in [false, true] {
            let Some(folder) = startup_folder(common) else {
                continue;
            };
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            let hive = if common { Hive::Machine } else { Hive::User };
            let approved = open(hive, &format!("{APPROVED_ROOT}\\StartupFolder"), false);
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    continue;
                }
                let file = entry.file_name().to_string_lossy().into_owned();
                if file.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let is_link = path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
                let (command, target) = if is_link {
                    match read_shortcut(&path) {
                        Some((target, args)) if !target.is_empty() => {
                            let quoted = quote_if_spaced(&target);
                            let command = if args.is_empty() {
                                quoted
                            } else {
                                format!("{quoted} {args}")
                            };
                            (command, target)
                        }
                        _ => {
                            let shown = path.to_string_lossy().into_owned();
                            (shown.clone(), shown)
                        }
                    }
                } else {
                    let shown = path.to_string_lossy().into_owned();
                    (quote_if_spaced(&shown), shown)
                };
                let name = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.clone());
                let enabled = approved
                    .as_ref()
                    .and_then(|list| list.get_raw_value(&file).ok())
                    .is_none_or(|value| approved_enabled(&value.bytes));
                let id = ItemId::Folder {
                    common,
                    file: file.clone(),
                };
                let mut item = StartupItem::new(
                    id.encode(),
                    name,
                    command,
                    Source::StartupFolder,
                    path.to_string_lossy().into_owned(),
                );
                item.path = target;
                item.scope = if common { Scope::Machine } else { Scope::User };
                item.needs_admin = common;
                item.enabled = enabled;
                item.in_task_manager = true;
                item.trigger = "At sign-in".into();
                items.push(item);
            }
        }
    }

    fn winlogon(items: &mut Vec<StartupItem>) {
        for hive in [Hive::Machine, Hive::User] {
            let Some(key) = open(hive, WINLOGON_KEY, false) else {
                continue;
            };
            for value in ["Shell", "Userinit"] {
                let Ok(text) = key.get_value::<String, _>(value) else {
                    continue;
                };
                let programs = text
                    .split(',')
                    .map(str::trim)
                    .filter(|program| !program.is_empty());
                for (index, command) in programs.enumerate() {
                    let id = ItemId::Winlogon {
                        hive,
                        value: value.to_string(),
                        index,
                    };
                    let name = format!("{} ({value})", program_stem(&split_command(command).0));
                    let mut item = StartupItem::new(
                        id.encode(),
                        name,
                        command.to_string(),
                        Source::Winlogon,
                        format!("{}\\{WINLOGON_KEY}\\{value}", hive.label()),
                    );
                    item.scope = if hive == Hive::Machine {
                        Scope::Machine
                    } else {
                        Scope::User
                    };
                    item.can_toggle = false;
                    item.needs_admin = hive == Hive::Machine;
                    item.trigger = "At sign-in".into();
                    items.push(item);
                }
            }
        }
    }

    fn active_setup(items: &mut Vec<StartupItem>) {
        for wow32 in [false, true] {
            let Some(components) = open(Hive::Machine, ACTIVE_SETUP_KEY, wow32) else {
                continue;
            };
            for guid in components.enum_keys().flatten() {
                let Ok(component) = components.open_subkey_with_flags(&guid, KEY_READ) else {
                    continue;
                };
                let Ok(stub) = component.get_value::<String, _>("StubPath") else {
                    continue;
                };
                let stub = stub.trim().to_string();
                if stub.is_empty() {
                    continue;
                }
                let installed = component.get_value::<u32, _>("IsInstalled").unwrap_or(1);
                let version = component
                    .get_value::<String, _>("Version")
                    .unwrap_or_default();
                let user_path = if wow32 {
                    ACTIVE_SETUP_KEY.replacen("Software\\", "Software\\WOW6432Node\\", 1)
                } else {
                    ACTIVE_SETUP_KEY.to_string()
                };
                let user_version = open(Hive::User, &format!("{user_path}\\{guid}"), false)
                    .map(|key| key.get_value::<String, _>("Version").unwrap_or_default());
                let pending = match user_version {
                    None => true,
                    Some(done) => !version.is_empty() && version_newer(&version, &done),
                };
                if !pending {
                    continue;
                }
                let name = component
                    .get_value::<String, _>("")
                    .ok()
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty() && !text.starts_with('@'))
                    .unwrap_or_else(|| guid.clone());
                let id = ItemId::ActiveSetup {
                    wow32,
                    guid: guid.clone(),
                };
                let shown = if wow32 {
                    ACTIVE_SETUP_KEY.replacen("Software\\", "Software\\WOW6432Node\\", 1)
                } else {
                    ACTIVE_SETUP_KEY.to_string()
                };
                let mut item = StartupItem::new(
                    id.encode(),
                    name,
                    stub,
                    Source::ActiveSetup,
                    format!("HKLM\\{shown}\\{guid}"),
                );
                item.scope = Scope::Machine;
                item.needs_admin = true;
                item.enabled = installed != 0;
                item.trigger = "Next sign-in, once per user".into();
                items.push(item);
            }
        }
    }

    fn variant_index(index: i32) -> windows::Win32::System::Variant::VARIANT {
        use windows::Win32::System::Variant::{VARIANT, VT_I4};
        let mut variant = VARIANT::default();
        unsafe {
            let inner = &mut *variant.Anonymous.Anonymous;
            inner.vt = VT_I4;
            inner.Anonymous.lVal = index;
        }
        variant
    }

    fn task_service() -> Result<windows::Win32::System::TaskScheduler::ITaskService, String> {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
        use windows::Win32::System::TaskScheduler::{ITaskService, TaskScheduler};
        use windows::Win32::System::Variant::VARIANT;

        let service: ITaskService =
            unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
                .map_err(|error| format!("Couldn't open Task Scheduler: {error}"))?;
        let empty = VARIANT::default();
        unsafe { service.Connect(&empty, &empty, &empty, &empty) }
            .map_err(|error| format!("Couldn't connect to Task Scheduler: {error}"))?;
        Ok(service)
    }

    fn current_user() -> (String, String) {
        (
            std::env::var("USERNAME").unwrap_or_default().to_lowercase(),
            std::env::var("USERDOMAIN")
                .unwrap_or_default()
                .to_lowercase(),
        )
    }

    fn is_current_user(user_id: &str, (name, domain): &(String, String)) -> bool {
        let user_id = user_id.trim().to_lowercase();
        if user_id.is_empty() || name.is_empty() {
            return false;
        }
        match user_id.split_once('\\') {
            Some((their_domain, their_name)) => their_name == name && their_domain == domain,
            None => user_id == *name,
        }
    }

    fn scheduled_tasks(items: &mut Vec<StartupItem>) {
        use windows::core::BSTR;

        let Ok(service) = task_service() else {
            return;
        };
        let Ok(root) = (unsafe { service.GetFolder(&BSTR::from("\\")) }) else {
            return;
        };
        let user = current_user();
        walk_tasks(&root, &user, items, 0);
    }

    fn walk_tasks(
        folder: &windows::Win32::System::TaskScheduler::ITaskFolder,
        user: &(String, String),
        items: &mut Vec<StartupItem>,
        depth: u8,
    ) {
        use windows::Win32::System::TaskScheduler::TASK_ENUM_HIDDEN;

        if depth > 16 {
            return;
        }
        if let Ok(tasks) = unsafe { folder.GetTasks(TASK_ENUM_HIDDEN.0) } {
            let count = unsafe { tasks.Count() }.unwrap_or(0);
            for index in 1..=count {
                if let Ok(task) = unsafe { tasks.get_Item(&variant_index(index)) }
                    && let Some(item) = task_item(&task, user)
                {
                    items.push(item);
                }
            }
        }
        if let Ok(folders) = unsafe { folder.GetFolders(0) } {
            let count = unsafe { folders.Count() }.unwrap_or(0);
            for index in 1..=count {
                if let Ok(child) = unsafe { folders.get_Item(&variant_index(index)) } {
                    walk_tasks(&child, user, items, depth + 1);
                }
            }
        }
    }

    fn task_item(
        task: &windows::Win32::System::TaskScheduler::IRegisteredTask,
        user: &(String, String),
    ) -> Option<StartupItem> {
        use windows::Win32::System::TaskScheduler::{
            IExecAction, TASK_TRIGGER_BOOT, TASK_TRIGGER_LOGON, TASK_TRIGGER_SESSION_STATE_CHANGE,
            TASK_TRIGGER_TYPE2,
        };
        use windows::core::{BSTR, Interface};

        let definition = unsafe { task.Definition() }.ok()?;
        let triggers = unsafe { definition.Triggers() }.ok()?;
        let mut count = 0;
        unsafe { triggers.Count(&mut count) }.ok()?;
        let mut labels: Vec<&str> = Vec::new();
        for index in 1..=count {
            let Ok(trigger) = (unsafe { triggers.get_Item(index) }) else {
                continue;
            };
            let mut kind = TASK_TRIGGER_TYPE2::default();
            if unsafe { trigger.Type(&mut kind) }.is_err() {
                continue;
            }
            let label = match kind {
                TASK_TRIGGER_LOGON => "At sign-in",
                TASK_TRIGGER_BOOT => "At startup",
                TASK_TRIGGER_SESSION_STATE_CHANGE => "On sign-in or unlock",
                _ => continue,
            };
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        if labels.is_empty() {
            return None;
        }

        let mut command = String::new();
        if let Ok(actions) = unsafe { definition.Actions() } {
            let mut count = 0;
            let _ = unsafe { actions.Count(&mut count) };
            for index in 1..=count {
                let Ok(action) = (unsafe { actions.get_Item(index) }) else {
                    continue;
                };
                let Ok(exec) = action.cast::<IExecAction>() else {
                    continue;
                };
                let mut path = BSTR::new();
                let mut args = BSTR::new();
                let _ = unsafe { exec.Path(&mut path) };
                let _ = unsafe { exec.Arguments(&mut args) };
                let path = path.to_string();
                if path.trim().is_empty() {
                    continue;
                }
                let quoted = quote_if_spaced(path.trim().trim_matches('"'));
                let args = args.to_string();
                command = if args.trim().is_empty() {
                    quoted
                } else {
                    format!("{quoted} {}", args.trim())
                };
                break;
            }
        }

        let name = unsafe { task.Name() }.ok()?.to_string();
        let task_path = unsafe { task.Path() }.ok()?.to_string();
        let enabled = unsafe { task.Enabled() }.is_ok_and(|value| value.as_bool());
        let mut user_id = BSTR::new();
        if let Ok(principal) = unsafe { definition.Principal() } {
            let _ = unsafe { principal.UserId(&mut user_id) };
        }
        let mut author = BSTR::new();
        if let Ok(info) = unsafe { definition.RegistrationInfo() } {
            let _ = unsafe { info.Author(&mut author) };
        }
        let author = author.to_string();
        let folder = task_path
            .rsplit_once('\\')
            .map(|(folder, _)| if folder.is_empty() { "\\" } else { folder })
            .unwrap_or("\\")
            .to_string();

        let id = ItemId::Task {
            path: task_path.clone(),
        };
        let mut item = StartupItem::new(
            id.encode(),
            name,
            command,
            Source::ScheduledTask,
            format!("Task Scheduler {folder}"),
        );
        let mine = is_current_user(&user_id.to_string(), user);
        item.scope = if mine { Scope::User } else { Scope::Machine };
        item.needs_admin = !mine;
        item.enabled = enabled;
        item.trigger = labels.join(", ");
        if !author.starts_with('$') && !author.starts_with('@') {
            item.publisher = author.trim().to_string();
        }
        item.is_microsoft =
            task_path.to_ascii_lowercase().starts_with("\\microsoft\\") || is_microsoft(&author);
        Some(item)
    }

    struct ScHandle(windows::Win32::System::Services::SC_HANDLE);

    impl Drop for ScHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = windows::Win32::System::Services::CloseServiceHandle(self.0);
            }
        }
    }

    fn open_manager() -> Result<ScHandle, String> {
        use windows::Win32::System::Services::{
            OpenSCManagerW, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE,
        };
        use windows::core::PCWSTR;

        unsafe {
            OpenSCManagerW(
                PCWSTR::null(),
                PCWSTR::null(),
                SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
            )
        }
        .map(ScHandle)
        .map_err(|error| win_error("Couldn't open the service list", error))
    }

    fn open_service(manager: &ScHandle, name: &str, access: u32) -> Result<ScHandle, String> {
        use windows::Win32::System::Services::OpenServiceW;
        use windows::core::HSTRING;

        unsafe { OpenServiceW(manager.0, &HSTRING::from(name), access) }
            .map(ScHandle)
            .map_err(|error| win_error("Couldn't open the service", error))
    }

    fn win_error(context: &str, error: windows::core::Error) -> String {
        use windows::Win32::Foundation::E_ACCESSDENIED;
        if error.code() == E_ACCESSDENIED {
            denied_message()
        } else {
            format!("{context}: {}", error.message())
        }
    }

    /// An 8-byte aligned buffer, since the service structs hold pointers.
    fn aligned(bytes: usize) -> Vec<u64> {
        vec![0u64; bytes.div_ceil(8).max(1)]
    }

    fn as_bytes(buffer: &mut [u64]) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast(), buffer.len() * 8) }
    }

    struct ServiceConfig {
        start_type: u32,
        service_type: u32,
        binary: String,
    }

    fn service_config(service: &ScHandle) -> Option<ServiceConfig> {
        use windows::Win32::System::Services::{QUERY_SERVICE_CONFIGW, QueryServiceConfigW};

        let mut needed = 0u32;
        let _ = unsafe { QueryServiceConfigW(service.0, None, 0, &mut needed) };
        if needed == 0 {
            return None;
        }
        let mut buffer = aligned(needed as usize);
        let config = buffer.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        unsafe { QueryServiceConfigW(service.0, Some(config), needed, &mut needed) }.ok()?;
        let config = unsafe { &*config };
        let binary = if config.lpBinaryPathName.is_null() {
            String::new()
        } else {
            unsafe { config.lpBinaryPathName.to_string() }.unwrap_or_default()
        };
        Some(ServiceConfig {
            start_type: config.dwStartType.0,
            service_type: config.dwServiceType.0,
            binary,
        })
    }

    fn delayed_start(service: &ScHandle) -> bool {
        use windows::Win32::System::Services::{
            QueryServiceConfig2W, SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
            SERVICE_DELAYED_AUTO_START_INFO,
        };

        let mut buffer = aligned(64);
        let mut needed = 0u32;
        let ok = unsafe {
            QueryServiceConfig2W(
                service.0,
                SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                Some(as_bytes(&mut buffer)),
                &mut needed,
            )
        };
        ok.is_ok()
            && unsafe { &*buffer.as_ptr().cast::<SERVICE_DELAYED_AUTO_START_INFO>() }
                .fDelayedAutostart
                .as_bool()
    }

    /// For a service hosted by svchost, the DLL that holds its code.
    fn service_dll(name: &str) -> Option<String> {
        let base = format!("SYSTEM\\CurrentControlSet\\Services\\{name}");
        let read = |path: &str| {
            open(Hive::Machine, path, false)
                .and_then(|key| key.get_value::<String, _>("ServiceDll").ok())
                .filter(|text| !text.trim().is_empty())
        };
        read(&format!("{base}\\Parameters"))
            .or_else(|| read(&base))
            .map(|dll| resolve_program(&expand_env(&dll)))
    }

    /// The start type and delayed flag Windows will use at the next boot.
    fn registry_start(name: &str) -> Option<(u32, bool)> {
        let key = open(Hive::Machine, &format!("{SERVICES_KEY}\\{name}"), false)?;
        let start = key.get_value::<u32, _>("Start").ok()?;
        let delayed = key.get_value::<u32, _>("DelayedAutostart").unwrap_or(0) != 0;
        Some((start, delayed))
    }

    fn service_backups() -> HashMap<String, String> {
        open(Hive::User, SERVICE_BACKUP_KEY, false)
            .map(|key| {
                string_values(&key)
                    .into_iter()
                    .map(|(name, value)| (name.to_lowercase(), value))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn services(items: &mut Vec<StartupItem>) {
        use windows::Win32::Foundation::ERROR_MORE_DATA;
        use windows::Win32::System::Services::{
            ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, SC_ENUM_PROCESS_INFO,
            SERVICE_AUTO_START, SERVICE_DEMAND_START, SERVICE_QUERY_CONFIG, SERVICE_STATE_ALL,
            SERVICE_WIN32,
        };
        use windows::core::{HRESULT, PCWSTR};

        const USER_SERVICE: u32 = 0x40;

        let Ok(manager) = open_manager() else {
            return;
        };
        let backups = service_backups();
        let mut buffer = aligned(256 * 1024);
        let mut resume = 0u32;
        loop {
            let mut needed = 0u32;
            let mut returned = 0u32;
            let result = unsafe {
                EnumServicesStatusExW(
                    manager.0,
                    SC_ENUM_PROCESS_INFO,
                    SERVICE_WIN32,
                    SERVICE_STATE_ALL,
                    Some(as_bytes(&mut buffer)),
                    &mut needed,
                    &mut returned,
                    Some(&mut resume),
                    PCWSTR::null(),
                )
            };
            let entries = unsafe {
                std::slice::from_raw_parts(
                    buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                    returned as usize,
                )
            };
            for entry in entries {
                let name = unsafe { entry.lpServiceName.to_string() }.unwrap_or_default();
                let display = unsafe { entry.lpDisplayName.to_string() }.unwrap_or_default();
                if name.is_empty() {
                    continue;
                }
                let Ok(service) = open_service(&manager, &name, SERVICE_QUERY_CONFIG) else {
                    continue;
                };
                let Some(config) = service_config(&service) else {
                    continue;
                };
                if config.service_type & USER_SERVICE != 0 {
                    continue;
                }
                let backup = backups.get(&name.to_lowercase());
                let next_boot = registry_start(&name);
                let pending = next_boot.is_some_and(|(start, _)| start != config.start_type);
                let start_type = match next_boot {
                    Some((start, _)) if pending => start,
                    _ => config.start_type,
                };
                let after_restart = if pending { ", after restart" } else { "" };
                let (enabled, trigger) = if start_type == SERVICE_AUTO_START.0 {
                    let delayed = match next_boot {
                        Some((_, delayed)) if pending => delayed,
                        _ => delayed_start(&service),
                    };
                    let label = if delayed {
                        "At startup, delayed"
                    } else {
                        "At startup"
                    };
                    (true, format!("{label}{after_restart}"))
                } else if start_type == SERVICE_DEMAND_START.0 && backup.is_some() {
                    (false, format!("Manual{after_restart}, was automatic"))
                } else {
                    continue;
                };
                let (program, _) = split_command(&config.binary);
                let mut path = resolve_program(&expand_env(&program));
                if program_stem(&path) == "svchost"
                    && let Some(dll) = service_dll(&name)
                {
                    path = dll;
                }
                let id = ItemId::Service { name: name.clone() };
                let shown = if display.is_empty() {
                    name.clone()
                } else {
                    display
                };
                let mut item = StartupItem::new(
                    id.encode(),
                    shown,
                    config.binary,
                    Source::Service,
                    format!("Services\\{name}"),
                );
                item.path = path;
                item.scope = Scope::Machine;
                item.needs_admin = true;
                item.enabled = enabled;
                item.trigger = trigger;
                items.push(item);
            }
            match result {
                Err(error) if error.code() == HRESULT::from_win32(ERROR_MORE_DATA.0) => {
                    if needed as usize > buffer.len() * 8 {
                        buffer = aligned(needed as usize);
                    }
                }
                _ => break,
            }
        }
    }

    pub fn set_enabled(id: &ItemId, enabled: bool) -> Result<Option<String>, String> {
        if let ItemId::Service { name } = id {
            return set_service(name, enabled);
        }
        set_entry(id, enabled).map(|()| None)
    }

    fn set_entry(id: &ItemId, enabled: bool) -> Result<(), String> {
        match id {
            ItemId::Registry {
                hive,
                wow32,
                kind: RunKind::Run,
                name,
            } => write_approved(*hive, &approved_subkey(*hive, *wow32), name, enabled),
            ItemId::Registry {
                hive,
                wow32,
                kind,
                name,
            } => park_value(*hive, *wow32, *kind, name, enabled),
            ItemId::Folder { common, file } => {
                let hive = if *common { Hive::Machine } else { Hive::User };
                write_approved(hive, &format!("{APPROVED_ROOT}\\StartupFolder"), file, enabled)
            }
            ItemId::Task { path } => crate::processes::with_com(|| set_task(path, enabled))?,
            ItemId::Service { name } => set_service(name, enabled).map(|_| ()),
            ItemId::Winlogon { .. } => Err(
                "Winlogon entries can't be switched off here. Changing Shell or Userinit can stop Windows from signing in."
                    .into(),
            ),
            ItemId::ActiveSetup { wow32, guid } => {
                let key = root(Hive::Machine)
                    .open_subkey_with_flags(
                        format!("{ACTIVE_SETUP_KEY}\\{guid}"),
                        KEY_SET_VALUE | view_flag(*wow32),
                    )
                    .map_err(|error| io_error("Couldn't open the Active Setup entry", error))?;
                key.set_value("IsInstalled", &u32::from(enabled))
                    .map_err(|error| io_error("Couldn't update the Active Setup entry", error))
            }
        }
    }

    pub fn remove(id: &ItemId) -> Result<(), String> {
        match id {
            ItemId::Registry {
                hive,
                wow32,
                kind,
                name,
            } => {
                let live = delete_value(*hive, kind.subkey(), *wow32, name);
                if *kind == RunKind::Run {
                    let _ = delete_value(*hive, &approved_subkey(*hive, *wow32), false, name);
                    live
                } else {
                    let parked = delete_value(Hive::User, &parked_subkey(*hive, *wow32, *kind), false, name);
                    live.and(parked)
                }
            }
            ItemId::Folder { common, file } => {
                let folder = startup_folder(*common)
                    .ok_or_else(|| "Couldn't find the Startup folder.".to_string())?;
                match std::fs::remove_file(folder.join(file)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(io_error("Couldn't delete the shortcut", error)),
                }
                let hive = if *common { Hive::Machine } else { Hive::User };
                let _ = delete_value(hive, &format!("{APPROVED_ROOT}\\StartupFolder"), false, file);
                Ok(())
            }
            ItemId::Task { path } => crate::processes::with_com(|| delete_task(path))?,
            ItemId::Service { name } => delete_service(name),
            ItemId::Winlogon { .. } => Err(
                "Winlogon entries can't be removed here. Changing Shell or Userinit can stop Windows from signing in."
                    .into(),
            ),
            ItemId::ActiveSetup { wow32, guid } => {
                let components = root(Hive::Machine)
                    .open_subkey_with_flags(ACTIVE_SETUP_KEY, KEY_ALL_ACCESS | view_flag(*wow32))
                    .map_err(|error| io_error("Couldn't open Active Setup", error))?;
                components
                    .delete_subkey_all(guid)
                    .map_err(|error| io_error("Couldn't delete the Active Setup entry", error))
            }
        }
    }

    /// Deletes a value. A value that is already gone counts as deleted.
    fn delete_value(hive: Hive, subkey: &str, wow32: bool, name: &str) -> Result<(), String> {
        let key = match root(hive).open_subkey_with_flags(subkey, KEY_SET_VALUE | view_flag(wow32))
        {
            Ok(key) => key,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error("Couldn't open the registry key", error)),
        };
        match key.delete_value(name) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(io_error("Couldn't delete the startup entry", error))
            }
            _ => Ok(()),
        }
    }

    fn delete_task(path: &str) -> Result<(), String> {
        use windows::core::BSTR;

        let (folder, name) = path
            .rsplit_once('\\')
            .ok_or_else(|| "That task path isn't valid.".to_string())?;
        let folder = if folder.is_empty() { "\\" } else { folder };
        let service = task_service()?;
        let folder = unsafe { service.GetFolder(&BSTR::from(folder)) }
            .map_err(|error| win_error("Couldn't open the task folder", error))?;
        unsafe { folder.DeleteTask(&BSTR::from(name), 0) }
            .map_err(|error| win_error("Couldn't delete the task", error))
    }

    fn delete_service(name: &str) -> Result<(), String> {
        use windows::Win32::System::Services::DeleteService;

        const DELETE: u32 = 0x0001_0000;
        let manager = open_manager()?;
        let service = open_service(&manager, name, DELETE)?;
        unsafe { DeleteService(service.0) }
            .map_err(|error| win_error("Couldn't delete the service", error))?;
        let _ = delete_value(Hive::User, SERVICE_BACKUP_KEY, false, name);
        Ok(())
    }

    fn write_approved(hive: Hive, subkey: &str, name: &str, enabled: bool) -> Result<(), String> {
        let key = open_for_write(hive, subkey, false)?;
        let value = RegValue {
            bytes: approved_bytes(enabled, now_filetime()),
            vtype: RegType::REG_BINARY,
        };
        key.set_raw_value(name, &value)
            .map_err(|error| io_error("Couldn't update the startup setting", error))
    }

    /// Moves a value between its Run key and this app's parking key.
    fn park_value(
        hive: Hive,
        wow32: bool,
        kind: RunKind,
        name: &str,
        enabled: bool,
    ) -> Result<(), String> {
        let parked_path = parked_subkey(hive, wow32, kind);
        let (from, to) = if enabled {
            (
                open_for_write(Hive::User, &parked_path, false)?,
                open_for_write(hive, kind.subkey(), wow32)?,
            )
        } else {
            (
                open_for_write(hive, kind.subkey(), wow32)?,
                open_for_write(Hive::User, &parked_path, false)?,
            )
        };
        let value = from
            .get_raw_value(name)
            .map_err(|error| io_error("Couldn't read the startup entry", error))?;
        to.set_raw_value(name, &value)
            .map_err(|error| io_error("Couldn't move the startup entry", error))?;
        from.delete_value(name)
            .map_err(|error| io_error("Couldn't move the startup entry", error))
    }

    fn set_task(path: &str, enabled: bool) -> Result<(), String> {
        use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
        use windows::core::BSTR;

        let service = task_service()?;
        let root = unsafe { service.GetFolder(&BSTR::from("\\")) }
            .map_err(|error| win_error("Couldn't open Task Scheduler", error))?;
        let task = unsafe { root.GetTask(&BSTR::from(path)) }
            .map_err(|error| win_error("Couldn't find the task", error))?;
        unsafe { task.SetEnabled(if enabled { VARIANT_TRUE } else { VARIANT_FALSE }) }
            .map_err(|error| win_error("Couldn't change the task", error))
    }

    /// Packaged (MSIX) services only grant SERVICE_CHANGE_CONFIG to the
    /// package's own service SID, so the service manager refuses even an
    /// administrator. Their registry key still lets administrators write, and
    /// Windows reads the start type from it at boot.
    fn set_service(name: &str, enabled: bool) -> Result<Option<String>, String> {
        use windows::Win32::Foundation::E_ACCESSDENIED;
        use windows::Win32::System::Services::SERVICE_QUERY_CONFIG;

        let backups = open_for_write(Hive::User, SERVICE_BACKUP_KEY, false)?;
        let manager = open_manager()?;
        let delayed = if enabled {
            backups
                .get_value::<String, _>(name)
                .is_ok_and(|value| value == "delayed")
        } else {
            registry_start(name).is_some_and(|(_, delayed)| delayed)
                || open_service(&manager, name, SERVICE_QUERY_CONFIG)
                    .is_ok_and(|service| delayed_start(&service))
        };
        let note = match change_through_manager(&manager, name, enabled, delayed) {
            Ok(()) => None,
            Err(error) if error.code() == E_ACCESSDENIED && crate::storage::is_admin() => {
                change_through_registry(name, enabled, delayed)?;
                Some(RESTART_NOTE.to_string())
            }
            Err(error) => return Err(win_error("Couldn't change the service", error)),
        };
        if enabled {
            match backups.delete_value(name) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(io_error("Couldn't clear the saved start type", error));
                }
                _ => {}
            }
        } else {
            backups
                .set_value(name, &if delayed { "delayed" } else { "auto" })
                .map_err(|error| io_error("Couldn't save the old start type", error))?;
        }
        Ok(note)
    }

    fn change_through_manager(
        manager: &ScHandle,
        name: &str,
        enabled: bool,
        delayed: bool,
    ) -> windows::core::Result<()> {
        use windows::Win32::System::Services::{
            ChangeServiceConfig2W, ChangeServiceConfigW, ENUM_SERVICE_TYPE, OpenServiceW,
            SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG, SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
            SERVICE_DELAYED_AUTO_START_INFO, SERVICE_DEMAND_START, SERVICE_ERROR,
            SERVICE_NO_CHANGE,
        };
        use windows::core::{HSTRING, PCWSTR};

        let service = ScHandle(unsafe {
            OpenServiceW(manager.0, &HSTRING::from(name), SERVICE_CHANGE_CONFIG)
        }?);
        unsafe {
            ChangeServiceConfigW(
                service.0,
                ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                if enabled {
                    SERVICE_AUTO_START
                } else {
                    SERVICE_DEMAND_START
                },
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                PCWSTR::null(),
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
            )
        }?;
        if enabled && delayed {
            let info = SERVICE_DELAYED_AUTO_START_INFO {
                fDelayedAutostart: true.into(),
            };
            unsafe {
                ChangeServiceConfig2W(
                    service.0,
                    SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                    Some(std::ptr::from_ref(&info).cast()),
                )
            }?;
        }
        Ok(())
    }

    fn change_through_registry(name: &str, enabled: bool, delayed: bool) -> Result<(), String> {
        const AUTO_START: u32 = 2;
        const DEMAND_START: u32 = 3;

        let key = root(Hive::Machine)
            .open_subkey_with_flags(
                format!("{SERVICES_KEY}\\{name}"),
                KEY_SET_VALUE | KEY_WOW64_64KEY,
            )
            .map_err(|error| io_error("Couldn't open the service's registry key", error))?;
        key.set_value("Start", &if enabled { AUTO_START } else { DEMAND_START })
            .map_err(|error| io_error("Couldn't change the service's start type", error))?;
        if enabled && delayed {
            key.set_value("DelayedAutostart", &1u32)
                .map_err(|error| io_error("Couldn't restore delayed start", error))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_and_unquoted_commands() {
        assert_eq!(
            split_command("\"C:\\Program Files\\App\\app.exe\" --tray"),
            ("C:\\Program Files\\App\\app.exe".into(), "--tray".into())
        );
        assert_eq!(
            split_command("C:\\Program Files\\App\\app.exe /background"),
            (
                "C:\\Program Files\\App\\app.exe".into(),
                "/background".into()
            )
        );
        assert_eq!(
            split_command("notepad file.txt"),
            ("notepad".into(), "file.txt".into())
        );
        assert_eq!(
            split_command("C:\\Windows\\system32\\shell32.dll,Control_RunDLL"),
            (
                "C:\\Windows\\system32\\shell32.dll".into(),
                "Control_RunDLL".into()
            )
        );
    }

    #[test]
    fn unwraps_launcher_programs() {
        assert_eq!(
            inner_command("rundll32.exe", "\"C:\\Program Files\\x\\y.dll\",Start"),
            Some("C:\\Program Files\\x\\y.dll".into())
        );
        assert_eq!(
            inner_command(
                "C:\\Windows\\System32\\cmd.exe",
                "/d /c start \"\" C:\\tools\\a.exe"
            ),
            Some("start \"\" C:\\tools\\a.exe".into())
        );
        assert_eq!(
            inner_command(
                "powershell.exe",
                "-NoProfile -File \"C:\\My Scripts\\go.ps1\" -x"
            ),
            Some("\"C:\\My Scripts\\go.ps1\"".into())
        );
        assert_eq!(
            inner_command("wscript.exe", "//B //Nologo C:\\s\\run.vbs"),
            Some("C:\\s\\run.vbs".into())
        );
        assert_eq!(
            inner_command("start", "\"\" /min C:\\tools\\a.exe -q"),
            Some("C:\\tools\\a.exe -q".into())
        );
        assert_eq!(inner_command("app.exe", "--flag"), None);
    }

    #[test]
    fn expands_known_variables_only() {
        let lookup =
            |name: &str| (name == "APPDATA").then(|| "C:\\Users\\me\\AppData\\Roaming".to_string());
        assert_eq!(
            expand_env_with("%APPDATA%\\app.exe %MISSING% 50%", lookup),
            "C:\\Users\\me\\AppData\\Roaming\\app.exe %MISSING% 50%"
        );
    }

    #[test]
    fn startup_approved_round_trips() {
        let on = approved_bytes(true, 123);
        assert_eq!(on.len(), 12);
        assert!(approved_enabled(&on));
        let off = approved_bytes(false, 0x0102_0304_0506_0708);
        assert_eq!(off[0], 0x03);
        assert_eq!(&off[4..12], &0x0102_0304_0506_0708u64.to_le_bytes());
        assert!(!approved_enabled(&off));
        assert!(approved_enabled(&[0x06, 0, 0, 0]));
        assert!(!approved_enabled(&[0x07, 0, 0, 0]));
        assert!(approved_enabled(&[]));
    }

    #[test]
    fn compares_active_setup_versions() {
        assert!(version_newer("1,0,2", "1,0,1"));
        assert!(!version_newer("1,0,1", "1,0,1"));
        assert!(!version_newer("1.0", "1,0,0,1"));
        assert!(version_newer("10", "9,9,9"));
    }

    #[test]
    fn ids_round_trip() {
        let ids = [
            ItemId::Registry {
                hive: Hive::Machine,
                wow32: true,
                kind: RunKind::RunOnce,
                name: "Odd:name".into(),
            },
            ItemId::Folder {
                common: false,
                file: "App.lnk".into(),
            },
            ItemId::Task {
                path: "\\Vendor\\Updater".into(),
            },
            ItemId::Service {
                name: "VendorSvc".into(),
            },
            ItemId::Winlogon {
                hive: Hive::User,
                value: "Shell".into(),
                index: 1,
            },
            ItemId::ActiveSetup {
                wow32: false,
                guid: "{ABC}".into(),
            },
        ];
        for id in ids {
            assert_eq!(ItemId::parse(&id.encode()), Some(id));
        }
        assert_eq!(ItemId::parse("nope:1"), None);
    }

    #[test]
    fn labels_32_bit_run_keys() {
        assert_eq!(
            run_key_label(Hive::Machine, true, RunKind::Run),
            "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run"
        );
        assert_eq!(
            approved_subkey(Hive::Machine, true),
            format!("{APPROVED_ROOT}\\Run32")
        );
        assert_eq!(
            approved_subkey(Hive::User, false),
            format!("{APPROVED_ROOT}\\Run")
        );
    }
}
