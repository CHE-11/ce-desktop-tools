use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value as JsonValue, json};
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const POINTER_STORE: &str = "settings.json";
const POINTER_KEY: &str = "settingsFolder";
const SETTINGS_FILE_NAME: &str = "ce-desktop-tools.json";
const DEFAULT_ZOOM: u32 = 100;
const MIN_ZOOM: u32 = 60;
const MAX_ZOOM: u32 = 160;
const ZOOM_STEP: u32 = 5;
const DEFAULT_THEME: &str = "zinc";
const DEFAULT_COLOR_MODE: &str = "dark";
const DEFAULT_DENSITY: &str = "100";
const MIN_DENSITY: u32 = 50;
const MAX_DENSITY: u32 = 150;
const DENSITY_STEP: u32 = 5;
const DEFAULT_FONT_FAMILY: &str = "Segoe UI";
const FONT_FAMILIES: &[&str] = &[
    "Segoe UI",
    "Arial",
    "Calibri",
    "Candara",
    "Consolas",
    "Courier New",
    "Georgia",
    "Segoe UI Variable",
    "Tahoma",
    "Times New Roman",
    "Trebuchet MS",
    "Verdana",
];
const THEMES: &[&str] = &[
    "zinc",
    "nord",
    "catppuccin",
    "solarized",
    "dracula",
    "gruvbox",
    "tokyo",
    "rosepine",
    "github",
    "onedark",
];
const THEME_CSS_FILE_NAME: &str = "ce-desktop-tools.css";
const MAX_THEME_CSS_BYTES: u64 = 256 * 1024;
const THEME_CSS_TEMPLATE: &str = "\
/*
ce-desktop-tools loads this file on top of the selected theme.
Uncomment a block, edit the colors, and save.
This file is read when ce-desktop-tools starts and when its window is focused.

Rules on html[data-theme][data-mode] override the built-in palette.
Shade numbers are roles: 950 is the page, 900 is a raised surface, 800 is hover,
700 is a border, 500 is muted text, and 100 is primary text.
sky is the main accent, violet is a second accent, emerald is success,
amber is a warning, and red is an error. 600 is the solid button color.
*/

/*
html[data-theme][data-mode=\"dark\"] {
  --app-zinc-950: #09090b;
  --app-zinc-900: #18181b;
  --app-zinc-800: #27272a;
  --app-zinc-700: #3f3f46;
  --app-zinc-500: #71717a;
  --app-zinc-300: #d4d4d8;
  --app-zinc-100: #f4f4f5;
  --app-sky-400: #38bdf8;
  --app-sky-500: #0ea5e9;
  --app-sky-600: #0284c7;
  --app-violet-300: #c4b5fd;
  --app-violet-600: #7c3aed;
  --app-emerald-400: #34d399;
  --app-emerald-600: #059669;
  --app-amber-300: #fcd34d;
  --app-red-400: #f87171;
  --app-red-600: #dc2626;
}
*/

/*
html[data-theme][data-mode=\"light\"] {
  --app-zinc-950: #fafafa;
  --app-zinc-900: #f4f4f5;
  --app-zinc-800: #e4e4e7;
  --app-zinc-700: #d4d4d8;
  --app-zinc-500: #71717a;
  --app-zinc-300: #3f3f46;
  --app-zinc-100: #18181b;
  --app-sky-400: #0369a1;
  --app-sky-500: #0284c7;
  --app-sky-600: #0284c7;
  --app-violet-300: #6d28d9;
  --app-violet-600: #7c3aed;
  --app-emerald-400: #059669;
  --app-emerald-600: #059669;
  --app-amber-300: #b45309;
  --app-red-400: #dc2626;
  --app-red-600: #dc2626;
}
*/
";
const COLOR_MODES: &[&str] = &["dark", "light", "system"];

/// An unlock lasts 12 hours unless the settings file says otherwise.
pub const DEFAULT_VAULT_LOCK_MINUTES: u32 = 12 * 60;
pub const MIN_VAULT_LOCK_MINUTES: u32 = 1;
/// Seven days. Longer values fall back to the default.
pub const MAX_VAULT_LOCK_MINUTES: u32 = 7 * 24 * 60;

pub fn normalize_vault_lock_minutes(minutes: u32) -> u32 {
    if (MIN_VAULT_LOCK_MINUTES..=MAX_VAULT_LOCK_MINUTES).contains(&minutes) {
        minutes
    } else {
        DEFAULT_VAULT_LOCK_MINUTES
    }
}

pub fn vault_lock_minutes(app: &AppHandle) -> u32 {
    app_settings(app)
        .map(|settings| settings.vault_lock_minutes)
        .unwrap_or(DEFAULT_VAULT_LOCK_MINUTES)
}

static SETTINGS_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub settings_folder: String,
    pub settings_file: String,
    pub shared: bool,
    pub warning: Option<String>,
    pub font_zoom: u32,
    pub density: String,
    pub font_family: String,
    pub sidebar_zoom: u32,
    pub sidebar_density: String,
    pub theme: String,
    pub color_mode: String,
    pub toolbar_labels: bool,
    pub run_at_startup: bool,
    pub vault_lock_minutes: u32,
    /// Module ids hidden from the sidebar. An empty list shows every module.
    pub hidden_modules: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettingsPatch {
    pub font_zoom: Option<u32>,
    #[serde(default)]
    pub density: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    pub sidebar_zoom: Option<u32>,
    #[serde(default)]
    pub sidebar_density: Option<String>,
    pub hidden_modules: Option<Vec<String>>,
}

impl Default for AppSettingsPatch {
    fn default() -> Self {
        Self {
            font_zoom: None,
            density: None,
            font_family: None,
            sidebar_zoom: None,
            sidebar_density: None,
            hidden_modules: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PortableFile {
    font_zoom: u32,
    #[serde(default)]
    density: String,
    #[serde(default)]
    font_family: String,
    #[serde(default)]
    sidebar_zoom: u32,
    #[serde(default)]
    sidebar_density: String,
    theme: String,
    color_mode: String,
    toolbar_labels: bool,
    run_at_startup: bool,
    /// Minutes an unlock lasts. Missing or out-of-range values become [`DEFAULT_VAULT_LOCK_MINUTES`].
    #[serde(default)]
    vault_lock_minutes: u32,
    /// Module ids hidden from the sidebar. Missing, blank, and non-string entries are ignored.
    /// Unknown ids are kept so a later build can still honor them.
    #[serde(default, deserialize_with = "deserialize_hidden_modules")]
    hidden_modules: Vec<String>,
    #[serde(default)]
    pantherbar: crate::pantherbar::PantherbarFile,
    #[serde(default)]
    launcher: crate::launcher::LauncherFile,
    #[serde(default)]
    terminal: TerminalSettings,
    #[serde(default)]
    always_on_top: crate::always_on_top::AlwaysOnTopFile,
    #[serde(default)]
    screen_ruler: crate::screen_ruler::ScreenRulerFile,
    #[serde(default)]
    color_picker: crate::color_picker::ColorPickerFile,
    #[serde(default)]
    clip_cleaner: crate::clipboard::ClipCleanerFile,
    #[serde(default)]
    record: crate::record::RecordFile,
    #[serde(default)]
    present: crate::present::PresentFile,
    #[serde(default)]
    storage: crate::storage::StorageFile,
    #[serde(default)]
    deep_search: crate::deep_search::DeepSearchFile,
    #[serde(default)]
    mega_clip: crate::megaclip::MegaClipFile,
    #[serde(default)]
    steps: crate::steps::StepsFile,
    #[serde(default)]
    screen_dimmer: crate::screen_dimmer::ScreenDimmerFile,
    /// A bad value falls back to the default.
    #[serde(
        default,
        deserialize_with = "crate::virtual_desktops::deserialize_file"
    )]
    virtual_desktops: crate::virtual_desktops::VirtualDesktopsFile,
    /// Per-computer MEGA Sync watch state. A bad value falls back to the default.
    #[serde(default, deserialize_with = "crate::mega_sync::deserialize_file")]
    mega_sync: crate::mega_sync::MegaSyncFile,
}

const TERMINAL_SHELLS: &[&str] = &["cmd", "powershell", "pwsh"];
const DEFAULT_TERMINAL_FONT: u32 = 14;

const TERMINAL_SCRIPT_EXTENSIONS: &[&str] = &["ps1", "cmd", "bat"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TerminalScript {
    pub id: String,
    pub name: String,
    /// Without the leading dot — `ps1` for PowerShell, `cmd`/`bat` for Command Prompt.
    pub extension: String,
    pub body: String,
}

impl Default for TerminalScript {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            extension: "ps1".into(),
            body: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TerminalSettings {
    pub default_shell: String,
    pub copy_on_select: bool,
    pub confirm_multiline_paste: bool,
    pub font_size: u32,
    pub show_scripts: bool,
    pub scripts: Vec<TerminalScript>,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            default_shell: "powershell".into(),
            copy_on_select: false,
            confirm_multiline_paste: true,
            font_size: DEFAULT_TERMINAL_FONT,
            show_scripts: false,
            scripts: Vec::new(),
        }
    }
}

impl TerminalSettings {
    fn normalize(&mut self) {
        if !TERMINAL_SHELLS.contains(&self.default_shell.as_str()) {
            self.default_shell = TerminalSettings::default().default_shell;
        }
        if !(8..=32).contains(&self.font_size) {
            self.font_size = DEFAULT_TERMINAL_FONT;
        }
        self.scripts.retain(|script| !script.id.trim().is_empty());
        for script in &mut self.scripts {
            script.id = script.id.trim().to_string();
            script.name = script.name.trim().to_string();
            if script.name.is_empty() {
                script.name = "Untitled".into();
            }
            let extension = script
                .extension
                .trim()
                .trim_start_matches('.')
                .to_ascii_lowercase();
            script.extension = if TERMINAL_SCRIPT_EXTENSIONS.contains(&extension.as_str()) {
                extension
            } else {
                "ps1".into()
            };
            script.body = script.body.replace("\r\n", "\n").replace('\r', "\n");
        }
    }
}

impl Default for PortableFile {
    fn default() -> Self {
        Self {
            font_zoom: DEFAULT_ZOOM,
            density: DEFAULT_DENSITY.to_string(),
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            sidebar_zoom: DEFAULT_ZOOM,
            sidebar_density: DEFAULT_DENSITY.to_string(),
            theme: DEFAULT_THEME.to_string(),
            color_mode: DEFAULT_COLOR_MODE.to_string(),
            toolbar_labels: false,
            run_at_startup: false,
            vault_lock_minutes: DEFAULT_VAULT_LOCK_MINUTES,
            hidden_modules: Vec::new(),
            pantherbar: crate::pantherbar::PantherbarFile::default(),
            launcher: crate::launcher::LauncherFile::default(),
            terminal: TerminalSettings::default(),
            always_on_top: crate::always_on_top::AlwaysOnTopFile::default(),
            screen_ruler: crate::screen_ruler::ScreenRulerFile::default(),
            color_picker: crate::color_picker::ColorPickerFile::default(),
            clip_cleaner: crate::clipboard::ClipCleanerFile::default(),
            record: crate::record::RecordFile::default(),
            present: crate::present::PresentFile::default(),
            storage: crate::storage::StorageFile::default(),
            deep_search: crate::deep_search::DeepSearchFile::default(),
            mega_clip: crate::megaclip::MegaClipFile::default(),
            steps: crate::steps::StepsFile::default(),
            screen_dimmer: crate::screen_dimmer::ScreenDimmerFile::default(),
            virtual_desktops: crate::virtual_desktops::VirtualDesktopsFile::default(),
            mega_sync: crate::mega_sync::MegaSyncFile::default(),
        }
    }
}

struct Loaded {
    folder: String,
    shared: bool,
    warning: Option<String>,
    file: PortableFile,
}

#[derive(Debug, PartialEq, Eq)]
enum FolderPlan {
    Local,
    Adopt,
    Write,
}

pub fn app_settings(app: &AppHandle) -> Result<AppSettings, String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        Ok(view_of(&loaded))
    })
}

pub fn settings_folder(app: &AppHandle) -> Result<String, String> {
    let settings = app_settings(app)?;
    if settings.shared {
        Ok(settings.settings_folder)
    } else {
        Ok(String::new())
    }
}

pub fn preview_app_settings(settings_folder: String) -> Result<AppSettings, String> {
    with_settings_lock(|| preview_folder(&settings_folder))
}

pub fn save_app_settings(
    app: &AppHandle,
    settings_folder: String,
    font_zoom: u32,
    density: String,
    font_family: String,
    sidebar_zoom: u32,
    sidebar_density: String,
    theme: String,
    color_mode: String,
    toolbar_labels: bool,
    run_at_startup: bool,
    vault_lock_minutes: u32,
    hidden_modules: Vec<String>,
) -> Result<AppSettings, String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        let next_folder = normalize_folder(&settings_folder);
        if !next_folder.is_empty() {
            validate_folder(&next_folder)?;
        }
        if loaded.warning.is_some()
            && same_folder(&loaded.folder, &next_folder)
            && settings_path(&next_folder).is_file()
        {
            return Err(loaded.warning.clone().unwrap_or_else(|| {
                "Couldn't read the settings file, so it was left unchanged.".into()
            }));
        }

        let zoom = clamp_zoom(font_zoom);
        let density = normalize_density(&density);
        let font_family = normalize_font_family(&font_family);
        let sidebar_zoom = clamp_zoom(sidebar_zoom);
        let sidebar_density = normalize_density(&sidebar_density);
        let theme = normalize_theme(&theme);
        let color_mode = normalize_color_mode(&color_mode);
        let vault_lock_minutes = normalize_vault_lock_minutes(vault_lock_minutes);
        let hidden_modules = normalize_hidden_modules(hidden_modules);
        let destination_exists = !next_folder.is_empty() && settings_path(&next_folder).is_file();
        let plan = folder_plan(&loaded.folder, &next_folder, destination_exists);

        let saved = match plan {
            FolderPlan::Local => {
                let mut file = loaded.file;
                file.font_zoom = zoom;
                file.density = density;
                file.font_family = font_family;
                file.sidebar_zoom = sidebar_zoom;
                file.sidebar_density = sidebar_density;
                file.theme = theme;
                file.color_mode = color_mode;
                file.toolbar_labels = toolbar_labels;
                file.run_at_startup = run_at_startup;
                file.vault_lock_minutes = vault_lock_minutes;
                file.hidden_modules = hidden_modules;
                write_local(app, &file)?;
                view_of(&Loaded {
                    folder: String::new(),
                    shared: false,
                    warning: None,
                    file,
                })
            }
            FolderPlan::Adopt => {
                let path = settings_path(&next_folder);
                let file = read_portable_file(&path)?.normalize();
                write_pointer(app, &next_folder)?;
                view_of(&Loaded {
                    folder: next_folder,
                    shared: true,
                    warning: None,
                    file,
                })
            }
            FolderPlan::Write => {
                let mut file = loaded.file;
                file.font_zoom = zoom;
                file.density = density;
                file.font_family = font_family;
                file.sidebar_zoom = sidebar_zoom;
                file.sidebar_density = sidebar_density;
                file.theme = theme;
                file.color_mode = color_mode;
                file.toolbar_labels = toolbar_labels;
                file.run_at_startup = run_at_startup;
                file.vault_lock_minutes = vault_lock_minutes;
                file.hidden_modules = hidden_modules;
                file.normalize_in_place();
                let path = settings_path(&next_folder);
                write_portable_file(&path, &file)?;
                write_pointer(app, &next_folder)?;
                view_of(&Loaded {
                    folder: next_folder,
                    shared: true,
                    warning: None,
                    file,
                })
            }
        };
        crate::startup::sync_run_at_startup(saved.run_at_startup)?;
        Ok(saved)
    })
}

pub fn patch_app_settings(app: &AppHandle, patch: AppSettingsPatch) -> Result<(), String> {
    if patch.font_zoom.is_none()
        && patch.density.is_none()
        && patch.font_family.is_none()
        && patch.sidebar_zoom.is_none()
        && patch.sidebar_density.is_none()
        && patch.hidden_modules.is_none()
    {
        return Ok(());
    }
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        let zoom = patch.font_zoom.map(clamp_zoom);
        let density = patch.density.as_deref().map(normalize_density);
        let font_family = patch.font_family.as_deref().map(normalize_font_family);
        let sidebar_zoom = patch.sidebar_zoom.map(clamp_zoom);
        let sidebar_density = patch.sidebar_density.as_deref().map(normalize_density);
        let hidden_modules = patch.hidden_modules.map(normalize_hidden_modules);
        if !loaded.shared {
            if let Some(zoom) = zoom {
                write_local_value(app, "fontZoom", json!(zoom))?;
            }
            if let Some(density) = density {
                write_local_value(app, "density", json!(density))?;
            }
            if let Some(font_family) = font_family {
                write_local_value(app, "fontFamily", json!(font_family))?;
            }
            if let Some(sidebar_zoom) = sidebar_zoom {
                write_local_value(app, "sidebarZoom", json!(sidebar_zoom))?;
            }
            if let Some(ids) = hidden_modules {
                write_local_value(app, "hiddenModules", json!(ids))?;
            }
            if let Some(sidebar_density) = sidebar_density {
                write_local_value(app, "sidebarDensity", json!(sidebar_density))?;
            }
            return Ok(());
        }
        let path = settings_path(&loaded.folder);
        let mut file = read_portable_file(&path)?.normalize();
        if let Some(zoom) = zoom {
            file.font_zoom = zoom;
        }
        if let Some(density) = &density {
            file.density = density.clone();
        }
        if let Some(font_family) = &font_family {
            file.font_family = font_family.clone();
        }
        if let Some(sidebar_zoom) = sidebar_zoom {
            file.sidebar_zoom = sidebar_zoom;
        }
        if let Some(ids) = hidden_modules {
            file.hidden_modules = ids;
        }
        if let Some(sidebar_density) = &sidebar_density {
            file.sidebar_density = sidebar_density.clone();
        }
        write_portable_file(&path, &file)
    })
}

fn with_settings_lock<T>(body: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = SETTINGS_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    body()
}

fn preview_folder(settings_folder: &str) -> Result<AppSettings, String> {
    let folder = normalize_folder(settings_folder);
    if folder.is_empty() {
        return Err("Choose a folder.".into());
    }
    validate_folder(&folder)?;
    let path = settings_path(&folder);
    if !path.is_file() {
        return Ok(view_of(&Loaded {
            folder,
            shared: false,
            warning: None,
            file: PortableFile::default(),
        }));
    }
    match read_portable_file(&path) {
        Ok(file) => Ok(view_of(&Loaded {
            folder,
            shared: true,
            warning: None,
            file: file.normalize(),
        })),
        Err(error) => Ok(view_of(&Loaded {
            folder,
            shared: false,
            warning: Some(error),
            file: PortableFile::default(),
        })),
    }
}

fn load_locked(app: &AppHandle) -> Result<Loaded, String> {
    let folder = read_pointer(app)?;
    if folder.is_empty() {
        return Ok(Loaded {
            folder,
            shared: false,
            warning: None,
            file: read_local(app)?,
        });
    }

    let path = settings_path(&folder);
    if !path.is_file() {
        return Ok(Loaded {
            warning: Some(format!("Settings file not found: {}", path.display())),
            folder,
            shared: false,
            file: read_local(app)?,
        });
    }

    match read_portable_file(&path) {
        Ok(file) => Ok(Loaded {
            folder,
            shared: true,
            warning: None,
            file: file.normalize(),
        }),
        Err(error) => Ok(Loaded {
            folder,
            shared: false,
            warning: Some(error),
            file: read_local(app)?,
        }),
    }
}

fn view_of(loaded: &Loaded) -> AppSettings {
    let file = &loaded.file;
    AppSettings {
        settings_file: if loaded.folder.is_empty() {
            String::new()
        } else {
            settings_path(&loaded.folder).display().to_string()
        },
        settings_folder: loaded.folder.clone(),
        shared: loaded.shared,
        warning: loaded.warning.clone(),
        font_zoom: file.font_zoom,
        density: file.density.clone(),
        font_family: file.font_family.clone(),
        sidebar_zoom: file.sidebar_zoom,
        sidebar_density: file.sidebar_density.clone(),
        theme: file.theme.clone(),
        color_mode: file.color_mode.clone(),
        toolbar_labels: file.toolbar_labels,
        run_at_startup: file.run_at_startup,
        vault_lock_minutes: file.vault_lock_minutes,
        hidden_modules: file.hidden_modules.clone(),
    }
}

fn read_local(app: &AppHandle) -> Result<PortableFile, String> {
    let settings = app
        .store(POINTER_STORE)
        .map_err(|error| error.to_string())?;
    let mut file = PortableFile {
        font_zoom: json_u32(settings.get("fontZoom")).unwrap_or(DEFAULT_ZOOM),
        density: json_string(settings.get("density"))
            .unwrap_or_else(|| DEFAULT_DENSITY.to_string()),
        font_family: json_string(settings.get("fontFamily"))
            .unwrap_or_else(|| DEFAULT_FONT_FAMILY.to_string()),
        sidebar_zoom: json_u32(settings.get("sidebarZoom")).unwrap_or(DEFAULT_ZOOM),
        sidebar_density: json_string(settings.get("sidebarDensity"))
            .unwrap_or_else(|| DEFAULT_DENSITY.to_string()),
        theme: json_string(settings.get("theme")).unwrap_or_else(|| DEFAULT_THEME.to_string()),
        color_mode: json_string(settings.get("colorMode"))
            .unwrap_or_else(|| DEFAULT_COLOR_MODE.to_string()),
        toolbar_labels: json_bool(settings.get("toolbarLabels")).unwrap_or(false),
        run_at_startup: json_bool(settings.get("runAtStartup")).unwrap_or(false),
        vault_lock_minutes: normalize_vault_lock_minutes(
            json_u32(settings.get("vaultLockMinutes")).unwrap_or(DEFAULT_VAULT_LOCK_MINUTES),
        ),
        hidden_modules: json_string_list(settings.get("hiddenModules")),
        pantherbar: settings
            .get("pantherbar")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        launcher: settings
            .get("launcher")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        terminal: settings
            .get("terminal")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        always_on_top: settings
            .get("alwaysOnTop")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        screen_ruler: settings
            .get("screenRuler")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        color_picker: settings
            .get("colorPicker")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        clip_cleaner: settings
            .get("clipCleaner")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        record: settings
            .get("record")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        present: settings
            .get("present")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        storage: settings
            .get("storage")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        deep_search: settings
            .get("deepSearch")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        mega_clip: settings
            .get("megaClip")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        steps: settings
            .get("steps")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        screen_dimmer: settings
            .get("screenDimmer")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        virtual_desktops: settings
            .get("virtualDesktops")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        mega_sync: settings
            .get("megaSync")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
    };
    file.normalize_in_place();
    Ok(file)
}

fn write_local(app: &AppHandle, file: &PortableFile) -> Result<(), String> {
    let store = app
        .store(POINTER_STORE)
        .map_err(|error| error.to_string())?;
    store.delete("vaultPath");
    store.delete("alwaysOnTopHotkey");
    store.delete("hibernateHotkey");
    store.set("fontZoom", json!(file.font_zoom));
    store.set("density", json!(file.density));
    store.set("fontFamily", json!(file.font_family));
    store.set("sidebarZoom", json!(file.sidebar_zoom));
    store.set("sidebarDensity", json!(file.sidebar_density));
    store.set("theme", json!(file.theme));
    store.set("colorMode", json!(file.color_mode));
    store.set("toolbarLabels", json!(file.toolbar_labels));
    store.set("runAtStartup", json!(file.run_at_startup));
    store.set("vaultLockMinutes", json!(file.vault_lock_minutes));
    store.set("hiddenModules", json!(file.hidden_modules));
    store.set("pantherbar", json!(file.pantherbar));
    store.set("launcher", json!(file.launcher));
    store.set("terminal", json!(file.terminal));
    store.set("alwaysOnTop", json!(file.always_on_top));
    store.set("screenRuler", json!(file.screen_ruler));
    store.set("colorPicker", json!(file.color_picker));
    store.set("clipCleaner", json!(file.clip_cleaner));
    store.set("record", json!(file.record));
    store.set("present", json!(file.present));
    store.set("storage", json!(file.storage));
    store.set("deepSearch", json!(file.deep_search));
    store.set("megaClip", json!(file.mega_clip));
    store.set("steps", json!(file.steps));
    store.set("screenDimmer", json!(file.screen_dimmer));
    store.set("virtualDesktops", json!(file.virtual_desktops));
    store.set("megaSync", json!(file.mega_sync));
    store.set(POINTER_KEY, "");
    store.save().map_err(|error| error.to_string())
}

fn write_local_value(app: &AppHandle, key: &str, value: JsonValue) -> Result<(), String> {
    let store = app
        .store(POINTER_STORE)
        .map_err(|error| error.to_string())?;
    store.set(key, value);
    store.save().map_err(|error| error.to_string())
}

fn write_pointer(app: &AppHandle, folder: &str) -> Result<(), String> {
    write_local_value(app, POINTER_KEY, json!(folder))
}

fn read_pointer(app: &AppHandle) -> Result<String, String> {
    let store = app
        .store(POINTER_STORE)
        .map_err(|error| error.to_string())?;
    Ok(json_string(store.get(POINTER_KEY))
        .map(|value| normalize_folder(&value))
        .unwrap_or_default())
}

fn settings_path(folder: &str) -> PathBuf {
    Path::new(folder).join(SETTINGS_FILE_NAME)
}

pub fn theme_css(app: &AppHandle) -> Result<String, String> {
    with_settings_lock(|| {
        let folder = read_pointer(app)?;
        read_theme_css_file(&folder)
    })
}

fn theme_css_path(folder: &str) -> PathBuf {
    Path::new(folder).join(THEME_CSS_FILE_NAME)
}

fn ensure_theme_css_file(folder: &str) -> Result<(), String> {
    if folder.is_empty() || !Path::new(folder).is_dir() {
        return Ok(());
    }
    let path = theme_css_path(folder);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => file
            .write_all(THEME_CSS_TEMPLATE.as_bytes())
            .map_err(|error| {
                let _ = fs::remove_file(&path);
                format!("Couldn't create {}: {error}", path.display())
            }),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(format!("Couldn't create {}: {error}", path.display())),
    }
}

fn read_theme_css_file(folder: &str) -> Result<String, String> {
    if folder.is_empty() {
        return Ok(String::new());
    }
    ensure_theme_css_file(folder)?;
    let path = theme_css_path(folder);
    if !path.is_file() {
        return Ok(String::new());
    }
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    if metadata.len() > MAX_THEME_CSS_BYTES {
        return Err(format!(
            "{} is larger than 256 KB, so it was not loaded.",
            path.display()
        ));
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    if bytes.contains(&0) {
        return Err(format!("{} is not a text stylesheet.", path.display()));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8.", path.display()))?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

fn read_portable_file(path: &Path) -> Result<PortableFile, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "{} is not valid ce-desktop-tools settings: {error}",
            path.display()
        )
    })
}

fn write_portable_file(path: &Path, file: &PortableFile) -> Result<(), String> {
    let mut payload = serde_json::to_vec_pretty(file)
        .map_err(|error| format!("Couldn't save settings: {error}"))?;
    payload.push(b'\n');
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, &payload)
        .map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
    if fs::rename(&temporary, path).is_ok() {
        return Ok(());
    }
    let wrote = fs::write(path, &payload);
    let _ = fs::remove_file(&temporary);
    wrote.map_err(|error| format!("Couldn't save {}: {error}", path.display()))
}

fn validate_folder(folder: &str) -> Result<(), String> {
    let path = Path::new(folder);
    if path.is_dir() {
        return Ok(());
    }
    if path.exists() {
        return Err(format!("{folder} is not a folder."));
    }
    Err(format!("Folder does not exist: {folder}"))
}

fn json_string(value: Option<JsonValue>) -> Option<String> {
    let text = value?.as_str()?.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn json_u32(value: Option<JsonValue>) -> Option<u32> {
    let number = value?.as_u64()?;
    u32::try_from(number).ok()
}

fn json_bool(value: Option<JsonValue>) -> Option<bool> {
    value?.as_bool()
}

fn json_string_list(value: Option<JsonValue>) -> Vec<String> {
    let Some(items) = value.as_ref().and_then(JsonValue::as_array) else {
        return Vec::new();
    };
    normalize_hidden_modules(
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string)),
    )
}

fn normalize_hidden_modules(ids: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut next = Vec::new();
    for id in ids {
        let trimmed = id.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_string()) {
            continue;
        }
        next.push(trimmed.to_string());
    }
    next
}

fn deserialize_hidden_modules<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = JsonValue::deserialize(deserializer)?;
    Ok(json_string_list(Some(value)))
}

impl PortableFile {
    fn normalize(mut self) -> Self {
        self.normalize_in_place();
        self
    }

    fn normalize_in_place(&mut self) {
        self.font_zoom = clamp_zoom(self.font_zoom);
        self.density = normalize_density(&self.density);
        self.font_family = normalize_font_family(&self.font_family);
        self.sidebar_zoom = clamp_zoom(self.sidebar_zoom);
        self.sidebar_density = normalize_density(&self.sidebar_density);
        self.theme = normalize_theme(&self.theme);
        self.color_mode = normalize_color_mode(&self.color_mode);
        self.vault_lock_minutes = normalize_vault_lock_minutes(self.vault_lock_minutes);
        self.hidden_modules = normalize_hidden_modules(self.hidden_modules.clone());
        self.pantherbar.normalize();
        self.launcher.normalize();
        self.terminal.normalize();
        self.always_on_top.normalize();
        self.screen_ruler.normalize();
        self.color_picker.normalize();
        self.clip_cleaner.normalize();
        self.record.normalize();
        self.present.normalize();
        self.storage.normalize();
        self.deep_search.normalize();
        self.mega_clip.normalize();
        self.steps.normalize();
        self.screen_dimmer.normalize();
        self.virtual_desktops.normalize();
        self.mega_sync.normalize();
    }
}

pub fn load_storage(app: &AppHandle) -> Result<crate::storage::StorageFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.storage;
        file.normalize();
        Ok(file)
    })
}

pub fn save_storage(
    app: &AppHandle,
    mut next: crate::storage::StorageFile,
) -> Result<crate::storage::StorageFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.storage = next)?;
    Ok(saved)
}

pub fn load_record(app: &AppHandle) -> Result<crate::record::RecordFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.record;
        file.normalize();
        Ok(file)
    })
}

pub fn save_record(
    app: &AppHandle,
    mut next: crate::record::RecordFile,
) -> Result<crate::record::RecordFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.record = next)?;
    Ok(saved)
}

pub fn load_steps(app: &AppHandle) -> Result<crate::steps::StepsFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.steps;
        file.normalize();
        Ok(file)
    })
}

pub fn save_steps(
    app: &AppHandle,
    mut next: crate::steps::StepsFile,
) -> Result<crate::steps::StepsFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.steps = next)?;
    Ok(saved)
}

pub fn load_present(app: &AppHandle) -> Result<crate::present::PresentFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.present;
        file.normalize();
        Ok(file)
    })
}

pub fn save_present(
    app: &AppHandle,
    mut next: crate::present::PresentFile,
) -> Result<crate::present::PresentFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.present = next)?;
    Ok(saved)
}

pub fn load_mega_clip(app: &AppHandle) -> Result<crate::megaclip::MegaClipFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.mega_clip;
        file.normalize();
        Ok(file)
    })
}

pub fn save_mega_clip(
    app: &AppHandle,
    mut next: crate::megaclip::MegaClipFile,
) -> Result<crate::megaclip::MegaClipFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.mega_clip = next)?;
    Ok(saved)
}

pub fn load_always_on_top(
    app: &AppHandle,
) -> Result<crate::always_on_top::AlwaysOnTopFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.always_on_top;
        file.normalize();
        Ok(file)
    })
}

pub fn save_always_on_top(
    app: &AppHandle,
    mut next: crate::always_on_top::AlwaysOnTopFile,
) -> Result<crate::always_on_top::AlwaysOnTopFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.always_on_top = next)?;
    Ok(saved)
}

pub fn load_screen_dimmer(
    app: &AppHandle,
) -> Result<crate::screen_dimmer::ScreenDimmerFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.screen_dimmer;
        file.normalize();
        Ok(file)
    })
}

pub fn save_screen_dimmer(
    app: &AppHandle,
    mut next: crate::screen_dimmer::ScreenDimmerFile,
) -> Result<crate::screen_dimmer::ScreenDimmerFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.screen_dimmer = next)?;
    Ok(saved)
}

pub fn load_virtual_desktops(
    app: &AppHandle,
) -> Result<crate::virtual_desktops::VirtualDesktopsFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.virtual_desktops;
        file.normalize();
        Ok(file)
    })
}

pub fn save_virtual_desktops(
    app: &AppHandle,
    mut next: crate::virtual_desktops::VirtualDesktopsFile,
) -> Result<crate::virtual_desktops::VirtualDesktopsFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.virtual_desktops = next)?;
    Ok(saved)
}

pub fn load_screen_ruler(app: &AppHandle) -> Result<crate::screen_ruler::ScreenRulerFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.screen_ruler;
        file.normalize();
        Ok(file)
    })
}

pub fn save_screen_ruler(
    app: &AppHandle,
    mut next: crate::screen_ruler::ScreenRulerFile,
) -> Result<crate::screen_ruler::ScreenRulerFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.screen_ruler = next)?;
    Ok(saved)
}

pub fn load_color_picker(app: &AppHandle) -> Result<crate::color_picker::ColorPickerFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.color_picker;
        file.normalize();
        Ok(file)
    })
}

pub fn save_color_picker(
    app: &AppHandle,
    mut next: crate::color_picker::ColorPickerFile,
) -> Result<crate::color_picker::ColorPickerFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.color_picker = next)?;
    Ok(saved)
}

pub fn load_clip_cleaner(app: &AppHandle) -> Result<crate::clipboard::ClipCleanerFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.clip_cleaner;
        file.normalize();
        Ok(file)
    })
}

pub fn save_clip_cleaner(
    app: &AppHandle,
    mut next: crate::clipboard::ClipCleanerFile,
) -> Result<crate::clipboard::ClipCleanerFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.clip_cleaner = next)?;
    Ok(saved)
}

pub fn load_mega_sync(app: &AppHandle) -> Result<crate::mega_sync::MegaSyncFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.mega_sync;
        file.normalize();
        Ok(file)
    })
}

/// Changes the MEGA Sync section in place, so a list another computer just
/// synced in is kept.
pub fn update_mega_sync(
    app: &AppHandle,
    apply: impl FnOnce(&mut crate::mega_sync::MegaSyncFile),
) -> Result<(), String> {
    save_section(app, move |file| apply(&mut file.mega_sync))
}

/// Machine-local values in `settings.json` that never go to the portable file.
pub fn read_local_value(app: &AppHandle, key: &str) -> Option<JsonValue> {
    let store = app.store(POINTER_STORE).ok()?;
    store.get(key)
}

pub fn write_machine_value(app: &AppHandle, key: &str, value: JsonValue) -> Result<(), String> {
    with_settings_lock(|| write_local_value(app, key, value))
}

pub fn load_deep_search(app: &AppHandle) -> Result<crate::deep_search::DeepSearchFile, String> {
    with_settings_lock(|| {
        let mut file = load_locked(app)?.file.deep_search;
        file.normalize();
        Ok(file)
    })
}

pub fn save_deep_search(
    app: &AppHandle,
    mut next: crate::deep_search::DeepSearchFile,
) -> Result<crate::deep_search::DeepSearchFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.deep_search = next)?;
    Ok(saved)
}

pub fn load_terminal(app: &AppHandle) -> Result<TerminalSettings, String> {
    with_settings_lock(|| {
        let mut settings = load_locked(app)?.file.terminal;
        settings.normalize();
        Ok(settings)
    })
}

pub fn save_terminal(
    app: &AppHandle,
    mut next: TerminalSettings,
) -> Result<TerminalSettings, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.terminal = next)?;
    Ok(saved)
}

pub fn load_launcher(app: &AppHandle) -> Result<crate::launcher::LauncherFile, String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        let mut file = loaded.file.launcher;
        file.normalize();
        Ok(file)
    })
}

pub fn save_launcher(
    app: &AppHandle,
    mut next: crate::launcher::LauncherFile,
) -> Result<crate::launcher::LauncherFile, String> {
    next.normalize();
    let saved = next.clone();
    save_section(app, move |file| file.launcher = next)?;
    Ok(saved)
}

/// Writes one section of the settings to wherever settings live now, and
/// keeps every other value already in the file.
fn save_section(app: &AppHandle, apply: impl FnOnce(&mut PortableFile)) -> Result<(), String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        if loaded.warning.is_some()
            && !loaded.folder.is_empty()
            && settings_path(&loaded.folder).is_file()
        {
            return Err(loaded.warning.unwrap_or_else(|| {
                "Couldn't read the settings file, so it was left unchanged.".into()
            }));
        }
        if loaded.shared {
            let path = settings_path(&loaded.folder);
            let mut file = read_portable_file(&path)?.normalize();
            apply(&mut file);
            file.normalize_in_place();
            return write_portable_file(&path, &file);
        }
        let mut file = loaded.file;
        apply(&mut file);
        file.normalize_in_place();
        if loaded.folder.is_empty() {
            return write_local(app, &file);
        }
        write_portable_file(&settings_path(&loaded.folder), &file)
    })
}

pub fn load_pantherbar(app: &AppHandle) -> Result<crate::pantherbar::PantherbarFile, String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        let mut file = loaded.file.pantherbar;
        file.normalize();
        Ok(file)
    })
}

pub fn save_pantherbar(
    app: &AppHandle,
    next: crate::pantherbar::PantherbarFile,
) -> Result<crate::pantherbar::PantherbarFile, String> {
    with_settings_lock(|| {
        let loaded = load_locked(app)?;
        if loaded.warning.is_some()
            && !loaded.folder.is_empty()
            && settings_path(&loaded.folder).is_file()
        {
            return Err(loaded.warning.unwrap_or_else(|| {
                "Couldn't read the settings file, so it was left unchanged.".into()
            }));
        }
        let next = next.prepare()?;
        if loaded.shared {
            let path = settings_path(&loaded.folder);
            let mut file = read_portable_file(&path)?.normalize();
            file.pantherbar = next.clone();
            write_portable_file(&path, &file)?;
            return Ok(next);
        }
        if loaded.folder.is_empty() {
            let mut file = loaded.file;
            file.pantherbar = next.clone();
            write_local(app, &file)?;
            return Ok(next);
        }
        let mut file = loaded.file;
        file.pantherbar = next.clone();
        file.normalize_in_place();
        write_portable_file(&settings_path(&loaded.folder), &file)?;
        Ok(next)
    })
}

fn normalize_theme(value: &str) -> String {
    let value = value.trim();
    if THEMES.contains(&value) {
        value.to_string()
    } else {
        DEFAULT_THEME.to_string()
    }
}

fn normalize_font_family(value: &str) -> String {
    let value = value.trim();
    if FONT_FAMILIES
        .iter()
        .any(|family| family.eq_ignore_ascii_case(value))
    {
        FONT_FAMILIES
            .iter()
            .find(|family| family.eq_ignore_ascii_case(value))
            .map(|family| (*family).to_string())
            .unwrap_or_else(|| DEFAULT_FONT_FAMILY.to_string())
    } else {
        DEFAULT_FONT_FAMILY.to_string()
    }
}

fn normalize_density(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    let percent = match value.as_str() {
        "cozy" => 125,
        "default" => 100,
        "compact" => 75,
        other => match other.parse::<u32>() {
            Ok(parsed) if parsed > 0 => parsed,
            _ => return DEFAULT_DENSITY.to_string(),
        },
    };
    clamp_density(percent).to_string()
}

fn clamp_density(value: u32) -> u32 {
    let stepped = value.saturating_add(DENSITY_STEP / 2) / DENSITY_STEP * DENSITY_STEP;
    stepped.clamp(MIN_DENSITY, MAX_DENSITY)
}

fn normalize_color_mode(value: &str) -> String {
    let value = value.trim();
    if COLOR_MODES.contains(&value) {
        value.to_string()
    } else {
        DEFAULT_COLOR_MODE.to_string()
    }
}

fn clamp_zoom(value: u32) -> u32 {
    if value == 0 {
        return DEFAULT_ZOOM;
    }
    let stepped = value.saturating_add(ZOOM_STEP / 2) / ZOOM_STEP * ZOOM_STEP;
    stepped.clamp(MIN_ZOOM, MAX_ZOOM)
}

fn normalize_folder(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed.trim_end_matches(['/', '\\']);
    if stripped.is_empty() {
        return trimmed.to_string();
    }
    let bytes = stripped.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return format!("{stripped}\\");
    }
    stripped.to_string()
}

fn same_folder(left: &str, right: &str) -> bool {
    normalize_folder(left).eq_ignore_ascii_case(&normalize_folder(right))
}

fn folder_plan(previous: &str, next: &str, destination_exists: bool) -> FolderPlan {
    if next.is_empty() {
        return FolderPlan::Local;
    }
    if !same_folder(previous, next) && destination_exists {
        return FolderPlan::Adopt;
    }
    FolderPlan::Write
}

#[cfg(test)]
mod tests {
    use super::{
        AppSettingsPatch, DEFAULT_VAULT_LOCK_MINUTES, DEFAULT_ZOOM, FolderPlan, PortableFile, clamp_zoom,
        folder_plan, normalize_folder, same_folder, write_portable_file,
    };

    #[test]
    fn zoom_stays_on_the_five_percent_steps() {
        assert_eq!(clamp_zoom(0), DEFAULT_ZOOM);
        assert_eq!(clamp_zoom(50), 60);
        assert_eq!(clamp_zoom(60), 60);
        assert_eq!(clamp_zoom(80), 80);
        assert_eq!(clamp_zoom(82), 80);
        assert_eq!(clamp_zoom(83), 85);
        assert_eq!(clamp_zoom(100), 100);
        assert_eq!(clamp_zoom(160), 160);
        assert_eq!(clamp_zoom(1000), 160);
    }

    #[test]
    fn folder_paths_ignore_case_and_a_trailing_slash() {
        assert!(same_folder(r"C:\Settings", r"c:\settings\"));
        assert!(same_folder(r"\\server\share\app", r"\\server\share\app\"));
        assert!(same_folder(r"C:\", r"C:"));
        assert!(!same_folder(r"C:\Settings", r"C:\Settings2"));
        assert_eq!(normalize_folder("  "), "");
    }

    #[test]
    fn preview_reads_an_existing_settings_file() {
        let directory = std::env::temp_dir().join(format!(
            "ce-desktop-tools-preview-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("ce-desktop-tools.json");
        std::fs::write(
            &path,
            br#"{"rootPaths":["C:\\Repos"],"fontZoom":130,"theme":"nord","colorMode":"light"}"#,
        )
        .unwrap();

        let preview = super::preview_folder(&directory.to_string_lossy()).unwrap();
        assert!(preview.shared);
        assert_eq!(preview.font_zoom, 130);
        assert_eq!(preview.theme, "nord");
        assert_eq!(preview.color_mode, "light");
        assert_eq!(preview.vault_lock_minutes, DEFAULT_VAULT_LOCK_MINUTES);
        assert!(preview.settings_file.ends_with("ce-desktop-tools.json"));
        assert_eq!(
            preview.settings_folder,
            super::normalize_folder(&directory.to_string_lossy())
        );

        let missing = directory.join("missing-folder");
        assert!(super::preview_folder(&missing.to_string_lossy()).is_err());

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn an_existing_file_in_a_new_folder_is_adopted() {
        assert_eq!(folder_plan("", "", false), FolderPlan::Local);
        assert_eq!(folder_plan(r"C:\Old", "", true), FolderPlan::Local);
        assert_eq!(
            folder_plan(r"C:\Settings\", r"C:\Settings", true),
            FolderPlan::Write
        );
        assert_eq!(
            folder_plan(r"C:\Old", r"D:\Shared", true),
            FolderPlan::Adopt
        );
        assert_eq!(
            folder_plan(r"C:\Old", r"D:\Shared", false),
            FolderPlan::Write
        );
    }

    #[test]
    fn an_old_git_settings_file_loads_and_saves_the_current_shape() {
        let directory = std::env::temp_dir().join(format!(
            "ce-desktop-tools-settings-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("ce-desktop-tools.json");
        std::fs::write(
            &path,
            br#"{"rootPaths":["\\\\server\\share\\repos"],"vaultPath":"D:\\OldVault","fontZoom":130,"commitVerbosity":"descriptive","model":"gpt-test","alwaysOnTopHotkey":"Ctrl+Space","hibernateHotkey":"Shift+F1"}"#,
        )
        .unwrap();

        let loaded: PortableFile = super::read_portable_file(&path).unwrap().normalize();
        assert_eq!(loaded.font_zoom, 130);
        assert_eq!(loaded.density, "100");
        assert_eq!(loaded.font_family, "Segoe UI");
        assert_eq!(loaded.sidebar_zoom, 100);
        assert_eq!(loaded.sidebar_density, "100");
        assert_eq!(loaded.theme, "zinc");
        assert_eq!(loaded.color_mode, "dark");
        assert!(!loaded.toolbar_labels);
        assert!(!loaded.run_at_startup);
        assert_eq!(loaded.vault_lock_minutes, DEFAULT_VAULT_LOCK_MINUTES);
        assert!(loaded.hidden_modules.is_empty());
        assert!(!loaded.pantherbar.enabled);
        assert!(loaded.pantherbar.installed.is_none());
        assert!(loaded.pantherbar.custom.is_empty());
        assert!(loaded.pantherbar.excluded_apps.is_empty());
        assert!(loaded.launcher.enabled);
        assert_eq!(loaded.launcher.hotkey, "Win+Space");
        assert_eq!(loaded.terminal.default_shell, "powershell");
        assert!(!loaded.terminal.show_scripts);
        assert!(loaded.terminal.scripts.is_empty());
        assert!(loaded.always_on_top.enabled);
        assert_eq!(loaded.always_on_top.hotkey, "Ctrl+Space");
        assert!(loaded.always_on_top.show_border);
        assert_eq!(loaded.screen_ruler.hotkey, "Ctrl+Shift+Win+M");
        assert_eq!(loaded.screen_ruler.default_measure_style, "none");
        assert_eq!(loaded.color_picker.hotkey, "Shift+Win+C");
        assert_eq!(loaded.color_picker.default_format, "HEX");
        assert!(!loaded.clip_cleaner.enabled);
        assert!(loaded.clip_cleaner.rules.is_empty());
        assert!(loaded.storage.exclude.is_empty());
        assert!(loaded.deep_search.ignore.is_empty());
        assert!(loaded.deep_search.show_ignore);
        assert_eq!(loaded.mega_clip, crate::megaclip::MegaClipFile::default());
        assert_eq!(loaded.steps, crate::steps::StepsFile::default());
        assert_eq!(
            loaded.screen_dimmer,
            crate::screen_dimmer::ScreenDimmerFile::default()
        );
        assert_eq!(
            loaded.virtual_desktops,
            crate::virtual_desktops::VirtualDesktopsFile::default()
        );
        assert_eq!(loaded.mega_sync, crate::mega_sync::MegaSyncFile::default());
        assert!(
            loaded
                .color_picker
                .formats
                .iter()
                .any(|format| format.name == "CIELAB" && !format.visible)
        );

        let mut next = loaded;
        next.always_on_top.border_thickness = 4;
        next.screen_ruler.pixel_tolerance = 12;
        next.color_picker.show_color_name = true;
        next.clip_cleaner.enabled = true;
        next.clip_cleaner.rules.push(crate::clipboard::ClipRule {
            id: "trim".into(),
            enabled: true,
            find: "\\s+$".into(),
            replace: String::new(),
            case_insensitive: false,
            purpose: "Trim trailing whitespace".into(),
        });
        next.theme = "nord".into();
        next.color_mode = "light".into();
        next.toolbar_labels = true;
        next.run_at_startup = true;
        next.vault_lock_minutes = 45;
        next.hidden_modules = vec![
            " clipboard ".into(),
            "clipboard".into(),
            String::new(),
            "rename".into(),
        ];
        next.storage.exclude = "node_modules/\r\n*.iso".into();
        next.deep_search.ignore = "node_modules/\r\n*.log".into();
        next.deep_search.show_ignore = true;
        next.mega_clip.restore_delay_ms = 300;
        next.mega_clip.show_tips = false;
        next.steps.scope = "window".into();
        next.steps.mask_all_text = true;
        next.steps.excluded_apps.push("secret.exe".into());
        next.screen_dimmer.enabled = true;
        next.screen_dimmer.master_brightness = 55;
        next.screen_dimmer.master_temperature = 3800;
        next.virtual_desktops.reverse_scroll = true;
        next.virtual_desktops.taskbar_scroll = false;
        next.virtual_desktops.drag_edge = "left".into();
        next.virtual_desktops.drag_position = 20;
        next.mega_sync.not_installed_on = vec![" WORK ".into(), "work".into(), "HOME".into()];
        next.normalize_in_place();
        write_portable_file(&path, &next).unwrap();
        let saved: PortableFile = super::read_portable_file(&path).unwrap().normalize();
        assert_eq!(saved.font_zoom, 130);
        assert_eq!(saved.density, "100");
        assert_eq!(saved.theme, "nord");
        assert_eq!(saved.color_mode, "light");
        assert!(saved.toolbar_labels);
        assert!(saved.run_at_startup);
        assert_eq!(saved.vault_lock_minutes, 45);
        assert_eq!(
            saved.hidden_modules,
            vec!["clipboard".to_string(), "rename".to_string()]
        );
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("hiddenModules"));
        assert!(!raw.contains("vaultPath"));
        assert!(!raw.contains("rootPaths"));
        assert!(!raw.contains("commitVerbosity"));
        assert!(raw.contains("density"));
        assert!(raw.contains("runAtStartup"));
        assert!(raw.contains("vaultLockMinutes"));
        assert!(raw.contains("\"launcher\""));
        assert_eq!(saved.launcher.hotkey, "Win+Space");
        assert!(!raw.contains("alwaysOnTopHotkey"));
        assert!(!raw.contains("hibernateHotkey"));
        assert!(raw.contains("\"alwaysOnTop\""));
        assert!(raw.contains("\"screenRuler\""));
        assert!(raw.contains("\"colorPicker\""));
        assert!(raw.contains("\"clipCleaner\""));
        assert!(raw.contains("\"storage\""));
        assert_eq!(saved.storage.exclude, "node_modules/\n*.iso");
        assert!(raw.contains("\"deepSearch\""));
        assert_eq!(saved.deep_search.ignore, "node_modules/\n*.log");
        assert!(saved.deep_search.show_ignore);
        assert!(saved.clip_cleaner.enabled);
        assert_eq!(saved.clip_cleaner.rules.len(), 1);
        assert_eq!(saved.clip_cleaner.rules[0].find, "\\s+$");
        assert_eq!(saved.always_on_top.border_thickness, 4);
        assert_eq!(saved.screen_ruler.pixel_tolerance, 12);
        assert!(saved.color_picker.show_color_name);
        assert!(raw.contains("\"megaClip\""));
        assert_eq!(saved.mega_clip.restore_delay_ms, 300);
        assert!(!saved.mega_clip.show_tips);
        assert!(raw.contains("\"steps\""));
        assert_eq!(saved.steps.scope, "window");
        assert!(saved.steps.mask_all_text);
        assert!(
            saved
                .steps
                .excluded_apps
                .iter()
                .any(|app| app == "secret.exe")
        );
        assert!(raw.contains("\"screenDimmer\""));
        assert!(saved.screen_dimmer.enabled);
        assert_eq!(saved.screen_dimmer.master_brightness, 55);
        assert_eq!(saved.screen_dimmer.master_temperature, 3800);
        assert!(raw.contains("\"virtualDesktops\""));
        assert!(saved.virtual_desktops.reverse_scroll);
        assert!(!saved.virtual_desktops.taskbar_scroll);
        assert_eq!(saved.virtual_desktops.drag_edge, "left");
        assert_eq!(saved.virtual_desktops.drag_position, 20);
        assert!(raw.contains("\"megaSync\""));
        assert_eq!(
            saved.mega_sync.not_installed_on,
            vec!["WORK".to_string(), "HOME".to_string()]
        );
        let again = saved.clone().normalize();
        assert_eq!(again, saved);

        let mut kept = saved.clone();
        kept.density = "compact".into();
        assert_eq!(kept.normalize().density, "75");

        let mut cozy = saved.clone();
        cozy.density = "cozy".into();
        assert_eq!(cozy.normalize().density, "125");

        let mut percent = saved.clone();
        percent.density = "110".into();
        assert_eq!(percent.normalize().density, "110");

        let mut invalid = saved;
        invalid.theme = "nope".into();
        invalid.color_mode = "sepia".into();
        invalid.density = "roomy".into();
        invalid.vault_lock_minutes = 0;
        let normalized = invalid.normalize();
        assert_eq!(normalized.theme, "zinc");
        assert_eq!(normalized.color_mode, "dark");
        assert_eq!(normalized.density, "100");
        assert_eq!(normalized.vault_lock_minutes, DEFAULT_VAULT_LOCK_MINUTES);

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn sidebar_patch_and_retired_module_settings_are_compatible() {
        let old: PortableFile = serde_json::from_str(
            r#"{"aiUsage":{"refreshMinutes":15},"hiddenModules":["clipboard"],"fontZoom":110}"#,
        )
        .unwrap();
        assert_eq!(old.hidden_modules, ["clipboard"]);
        assert_eq!(old.font_zoom, 110);
        let patch: AppSettingsPatch = serde_json::from_str(r#"{"hiddenModules":[]}"#).unwrap();
        assert_eq!(patch.hidden_modules, Some(vec![]));
        assert!(patch.font_zoom.is_none());
        let other: AppSettingsPatch = serde_json::from_str(r#"{"fontZoom":110}"#).unwrap();
        assert!(other.hidden_modules.is_none());
    }

    #[test]
    fn hidden_modules_keep_ids_and_ignore_bad_values() {
        let missing: PortableFile = serde_json::from_str("{}").unwrap();
        assert!(missing.hidden_modules.is_empty());

        let bad: PortableFile = serde_json::from_str(r#"{"hiddenModules":"clipboard"}"#).unwrap();
        assert!(bad.normalize().hidden_modules.is_empty());

        let mixed = serde_json::from_str::<PortableFile>(
            r#"{"hiddenModules":[" clipboard ","","clipboard",4,"rename"]}"#,
        )
        .unwrap()
        .normalize();
        assert_eq!(
            mixed.hidden_modules,
            vec!["clipboard".to_string(), "rename".to_string()]
        );
    }

    #[test]
    fn known_themes_are_kept_and_unknown_themes_fall_back() {
        for theme in [
            "zinc",
            "nord",
            "catppuccin",
            "solarized",
            "dracula",
            "gruvbox",
            "tokyo",
            "rosepine",
            "github",
            "onedark",
        ] {
            let mut file = PortableFile::default();
            file.theme = theme.into();
            assert_eq!(file.normalize().theme, theme);
        }
    }

    #[test]
    fn theme_css_reads_a_stylesheet_from_the_settings_folder() {
        let directory = std::env::temp_dir().join(format!(
            "ce-desktop-tools-theme-css-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let folder = directory.to_string_lossy().to_string();

        assert_eq!(super::read_theme_css_file("").unwrap(), "");
        let missing = directory.join("missing");
        assert_eq!(
            super::read_theme_css_file(&missing.to_string_lossy()).unwrap(),
            ""
        );
        assert!(!missing.join("ce-desktop-tools.css").exists());

        let created = super::read_theme_css_file(&folder).unwrap();
        assert_eq!(created, super::THEME_CSS_TEMPLATE);
        assert_eq!(super::read_theme_css_file(&folder).unwrap(), created);

        let path = directory.join("ce-desktop-tools.css");
        std::fs::write(&path, "\u{feff}html { color: red; }").unwrap();
        assert_eq!(
            super::read_theme_css_file(&folder).unwrap(),
            "html { color: red; }"
        );

        std::fs::write(&path, b"html { color: red; }\0").unwrap();
        assert!(
            super::read_theme_css_file(&folder)
                .unwrap_err()
                .contains("not a text stylesheet")
        );

        std::fs::write(&path, vec![b'a'; (256 * 1024) + 1]).unwrap();
        assert!(
            super::read_theme_css_file(&folder)
                .unwrap_err()
                .contains("256 KB")
        );

        let _ = std::fs::remove_dir_all(&directory);
    }
}
