mod always_on_top;
mod app_calls;
mod app_settings;
mod app_shortcuts;
mod app_window;
mod ascii;
mod clipboard;
mod color_picker;
mod date_expand;
mod deep_search;
mod desktop_app_details;
mod desktop_apps;
mod detached;
mod dev_feedback;
mod env_editor;
mod excel;
mod expansion;
mod explorer_restart;
mod file_associations;
mod file_tools;
mod firewall;
mod folder_rules;
mod hotkeys;
mod launcher;
mod mega_sync;
mod megaclip;
mod misspell;
mod network_devices;
mod overlay;
mod pantherbar;
mod paste_plain;
mod path_discovery;
mod permissions;
mod present;
mod processes;
mod record;
mod recycle_bin;
mod rename;
mod screen_capture;
mod screen_dimmer;
mod screen_ruler;
mod shell_menu_view;
mod shellex_view;
mod shred;
mod sound_mixer;
mod startup;
mod startup_apps;
mod stay_awake;
mod steps;
mod storage;
mod system_optimizer;
mod symlink_creator;
mod taskbar;
mod terminal;
mod update;
mod vault_crypto;
mod virtual_desktops;
mod webview_rest;
mod window_pin;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};

use dev_feedback::{dev_feedback_probe, dev_feedback_push};
use expansion::{Expansion, ExpansionState, Snippet};

#[tauri::command]
fn app_settings(app: tauri::AppHandle) -> Result<app_settings::AppSettings, String> {
    app_settings::app_settings(&app)
}

#[tauri::command]
fn save_app_settings(
    app: tauri::AppHandle,
    expansion: tauri::State<'_, Expansion>,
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
) -> Result<app_settings::AppSettings, String> {
    let minutes = app_settings::normalize_vault_lock_minutes(vault_lock_minutes);
    let current = app_settings::app_settings(&app)?;
    if expansion.state().locked && current.vault_lock_minutes != minutes {
        return Err("Unlock the vault before changing how long it stays open.".into());
    }
    let saved = app_settings::save_app_settings(
        &app,
        settings_folder,
        font_zoom,
        density,
        font_family,
        sidebar_zoom,
        sidebar_density,
        theme,
        color_mode,
        toolbar_labels,
        run_at_startup,
        minutes,
        hidden_modules,
    )?;
    if let Some(expansion) = app.try_state::<Expansion>() {
        expansion.load_from_settings();
    }
    app_shortcuts::AppShortcuts::reload(&app);
    if let Some(launcher) = app.try_state::<launcher::Launcher>() {
        launcher.reload();
    }
    if let Some(rules) = app.try_state::<folder_rules::FolderRules>() {
        rules.reload();
    }
    if let Some(permissions) = app.try_state::<permissions::Permissions>() {
        let permissions = permissions.inner().clone();
        tauri::async_runtime::spawn_blocking(move || permissions.reload());
    }
    if let Some(pin) = app.try_state::<always_on_top::AlwaysOnTop>() {
        pin.reload();
    }
    if let Some(ruler) = app.try_state::<screen_ruler::ScreenRuler>() {
        ruler.reload();
    }
    if let Some(picker) = app.try_state::<color_picker::ColorPicker>() {
        picker.reload();
    }
    if let Some(clipboard) = app.try_state::<clipboard::Clipboard>() {
        clipboard.reload_cleaner();
    }
    if let Some(record) = app.try_state::<record::Record>() {
        record.reload();
    }
    if let Some(present) = app.try_state::<present::Present>() {
        present.reload();
    }
    if let Some(steps) = app.try_state::<steps::Steps>() {
        steps.reload();
    }
    if let Some(megaclip) = app.try_state::<megaclip::MegaClip>() {
        megaclip.reload();
    }
    if let Some(dimmer) = app.try_state::<screen_dimmer::ScreenDimmer>() {
        dimmer.reload();
    }
    virtual_desktops::reload(&app);
    Ok(saved)
}

#[tauri::command]
fn hotkeys_recording(on: bool) {
    hotkeys::set_recording(on);
}

#[tauri::command]
fn stay_awake_state() -> bool {
    stay_awake::is_on()
}

#[tauri::command]
fn set_stay_awake(app: tauri::AppHandle, on: bool) -> Result<bool, String> {
    stay_awake::set(&app, on)
}

#[tauri::command]
fn always_on_top_state(
    pin: tauri::State<'_, always_on_top::AlwaysOnTop>,
) -> always_on_top::AlwaysOnTopState {
    pin.state()
}

#[tauri::command]
fn always_on_top_save(
    pin: tauri::State<'_, always_on_top::AlwaysOnTop>,
    settings: always_on_top::AlwaysOnTopFile,
) -> Result<always_on_top::AlwaysOnTopState, String> {
    pin.save(settings)
}

#[tauri::command]
fn always_on_top_unpin_all(
    pin: tauri::State<'_, always_on_top::AlwaysOnTop>,
) -> always_on_top::AlwaysOnTopState {
    always_on_top::unpin_all();
    pin.state()
}

#[tauri::command]
fn screen_ruler_state(
    ruler: tauri::State<'_, screen_ruler::ScreenRuler>,
) -> screen_ruler::ScreenRulerFile {
    ruler.state()
}

#[tauri::command]
fn screen_ruler_save(
    ruler: tauri::State<'_, screen_ruler::ScreenRuler>,
    settings: screen_ruler::ScreenRulerFile,
) -> Result<screen_ruler::ScreenRulerFile, String> {
    ruler.save(settings)
}

#[tauri::command]
fn screen_ruler_style() -> String {
    screen_ruler::style()
}

#[tauri::command]
fn screen_ruler_measure(app: tauri::AppHandle, style: String) {
    screen_ruler::measure(&app, &style);
}

#[tauri::command]
async fn screen_ruler_open(app: tauri::AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || screen_ruler::open(&app)).await;
}

#[tauri::command]
fn screen_ruler_close(app: tauri::AppHandle) {
    screen_ruler::close(&app);
}

#[tauri::command]
fn color_picker_state(
    picker: tauri::State<'_, color_picker::ColorPicker>,
) -> color_picker::ColorPickerState {
    picker.state()
}

#[tauri::command]
fn color_picker_save(
    picker: tauri::State<'_, color_picker::ColorPicker>,
    settings: color_picker::ColorPickerFile,
) -> Result<color_picker::ColorPickerState, String> {
    picker.save(settings)
}

#[tauri::command]
fn color_picker_describe(color: String) -> Result<color_picker::ColorDescription, String> {
    color_picker::describe(&color)
}

#[tauri::command]
fn color_picker_render(template: String, color: String) -> Result<String, String> {
    color_picker::render(&template, &color)
}

#[tauri::command]
fn color_picker_set_history(
    app: tauri::AppHandle,
    history: Vec<String>,
) -> Result<Vec<String>, String> {
    color_picker::set_history(&app, history)
}

#[tauri::command]
fn color_picker_pick(app: tauri::AppHandle) {
    color_picker::pick_from_editor(&app);
}

#[tauri::command]
async fn color_picker_open_editor(app: tauri::AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || color_picker::open_editor(&app)).await;
}

#[tauri::command]
fn preview_app_settings(settings_folder: String) -> Result<app_settings::AppSettings, String> {
    app_settings::preview_app_settings(settings_folder)
}

#[tauri::command]
fn patch_app_settings(
    app: tauri::AppHandle,
    patch: app_settings::AppSettingsPatch,
) -> Result<(), String> {
    app_settings::patch_app_settings(&app, patch)
}

#[tauri::command]
fn theme_css(app: tauri::AppHandle) -> Result<String, String> {
    app_settings::theme_css(&app)
}

#[tauri::command]
fn always_on_top(window: tauri::WebviewWindow) -> bool {
    if window.label() == "main" {
        return window_pin::current(window.app_handle());
    }
    window.is_always_on_top().unwrap_or(false)
}

#[tauri::command]
fn set_always_on_top(window: tauri::WebviewWindow, on: bool) -> Result<bool, String> {
    if window.label() == "main" {
        return window_pin::set(window.app_handle(), on);
    }
    window
        .set_always_on_top(on)
        .map_err(|error| error.to_string())?;
    Ok(on)
}

#[tauri::command]
fn open_app_window(window: tauri::WebviewWindow) -> Result<(), String> {
    app_window::open(window.app_handle(), app_window::beside(&window))
}

#[tauri::command]
async fn app_release() -> Result<update::AppRelease, String> {
    update::app_release().await
}

#[tauri::command]
fn app_executable() -> Result<String, String> {
    std::env::current_exe()
        .map(|path| path.display().to_string())
        .map_err(|error| format!("Couldn't find this application: {error}"))
}

#[tauri::command]
fn megaclip_state(megaclip: tauri::State<'_, megaclip::MegaClip>) -> megaclip::MegaClipState {
    megaclip.state()
}

#[tauri::command]
fn megaclip_save(
    megaclip: tauri::State<'_, megaclip::MegaClip>,
    settings: megaclip::MegaClipFile,
) -> Result<megaclip::MegaClipState, String> {
    megaclip.save(settings)
}

#[tauri::command]
fn megaclip_clear(megaclip: tauri::State<'_, megaclip::MegaClip>) -> megaclip::MegaClipState {
    megaclip.clear()
}

#[tauri::command]
fn megaclip_select(
    megaclip: tauri::State<'_, megaclip::MegaClip>,
    index: usize,
) -> Result<megaclip::MegaClipState, String> {
    megaclip.select(index)
}

#[tauri::command]
fn megaclip_remove(
    megaclip: tauri::State<'_, megaclip::MegaClip>,
    index: usize,
) -> Result<megaclip::MegaClipState, String> {
    megaclip.remove(index)
}

#[tauri::command]
fn mega_sync_watch() -> bool {
    mega_sync::is_on()
}

#[tauri::command]
fn mega_sync_running() -> bool {
    mega_sync::running()
}

#[tauri::command]
fn set_mega_sync_watch(app: tauri::AppHandle, on: bool) -> Result<bool, String> {
    mega_sync::set_from_user(&app, on)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("That address needs to start with http:// or https://.".into());
    }
    // explorer.exe treats a search URL as a folder path. ShellExecute opens the browser.
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};

        let wide: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let code = code.0 as isize;
        if code > 32 {
            return Ok(());
        }
        return Err(format!("Couldn't open that link (Windows error {code})."));
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Opening a link only works on Windows.".into())
    }
}

#[tauri::command]
async fn file_tools_expand(paths: Vec<String>) -> Result<Vec<file_tools::FileToolsEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || file_tools::expand(paths))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn file_tools_read(path: String) -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || file_tools::read(path))
        .await
        .map_err(|error| error.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
async fn file_tools_clipboard_paths() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(file_tools::clipboard_paths)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn file_tools_clipboard_png() -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(file_tools::clipboard_png)
        .await
        .map_err(|error| error.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("There is no file to show.".into());
    }
    std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Couldn't open File Explorer: {error}"))
}

#[tauri::command]
fn expansion_state(expansion: tauri::State<'_, Expansion>) -> ExpansionState {
    expansion.state()
}

#[tauri::command]
fn save_expansions(
    expansion: tauri::State<'_, Expansion>,
    snippets: Vec<Snippet>,
) -> Result<ExpansionState, String> {
    expansion.save(snippets)
}

#[tauri::command]
async fn create_vault_pin(
    expansion: tauri::State<'_, Expansion>,
    pin: String,
) -> Result<ExpansionState, String> {
    let expansion = expansion.inner().clone();
    let state = tauri::async_runtime::spawn_blocking(move || expansion.create_pin(pin))
        .await
        .map_err(|error| error.to_string())??;
    Ok(state)
}

#[tauri::command]
async fn change_vault_pin(
    expansion: tauri::State<'_, Expansion>,
    current: String,
    next: String,
) -> Result<ExpansionState, String> {
    let expansion = expansion.inner().clone();
    let state = tauri::async_runtime::spawn_blocking(move || expansion.change_pin(current, next))
        .await
        .map_err(|error| error.to_string())??;
    Ok(state)
}

#[tauri::command]
async fn unlock_vault(
    expansion: tauri::State<'_, Expansion>,
    pin: String,
) -> Result<ExpansionState, String> {
    let expansion = expansion.inner().clone();
    let state = tauri::async_runtime::spawn_blocking(move || expansion.unlock(pin))
        .await
        .map_err(|error| error.to_string())??;
    Ok(state)
}

#[tauri::command]
async fn unlock_vault_and_send(
    expansion: tauri::State<'_, Expansion>,
    pin: String,
) -> Result<ExpansionState, String> {
    let expansion = expansion.inner().clone();
    tauri::async_runtime::spawn_blocking(move || expansion.unlock_and_send(pin))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn lock_vault(expansion: tauri::State<'_, Expansion>) -> ExpansionState {
    expansion.lock()
}

#[tauri::command]
fn clipboard_state(clipboard: tauri::State<'_, clipboard::Clipboard>) -> clipboard::ClipboardState {
    clipboard.state()
}

#[tauri::command]
fn clipboard_delete(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
    id: String,
) -> Result<clipboard::ClipboardState, String> {
    clipboard.delete(id)
}

#[tauri::command]
fn clipboard_copy(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
    id: String,
) -> Result<(), String> {
    clipboard.copy(id)
}

#[tauri::command]
fn clipboard_update(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
    id: String,
    text: String,
    html: String,
) -> Result<clipboard::ClipboardState, String> {
    clipboard.update(id, text, html)
}

#[tauri::command]
fn clipboard_place(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
    text: String,
    html: String,
) -> Result<(), String> {
    clipboard.place(text, html)
}

#[tauri::command]
fn clipboard_clear(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
) -> Result<clipboard::ClipboardState, String> {
    clipboard.clear()
}

#[tauri::command]
fn clipboard_clear_windows() -> Result<(), String> {
    clipboard::clear_clipboard()
}

#[tauri::command]
fn clipboard_cleaner_state(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
) -> clipboard::ClipCleanerFile {
    clipboard.cleaner()
}

#[tauri::command]
fn clipboard_cleaner_save(
    clipboard: tauri::State<'_, clipboard::Clipboard>,
    cleaner: clipboard::ClipCleanerFile,
) -> Result<clipboard::ClipCleanerFile, String> {
    clipboard.save_cleaner(cleaner)
}

#[tauri::command]
fn clipboard_cleaner_preview(
    cleaner: clipboard::ClipCleanerFile,
    text: String,
) -> clipboard::CleanerPreview {
    clipboard::preview_cleaner(cleaner, text)
}

#[tauri::command]
fn app_shortcuts_state(app: tauri::AppHandle) -> app_shortcuts::AppShortcutState {
    app_shortcuts::state(&app)
}

#[tauri::command]
fn app_shortcuts_save(
    app: tauri::AppHandle,
    apps: Vec<app_shortcuts::ShortcutApp>,
) -> Result<app_shortcuts::AppShortcutState, String> {
    app_shortcuts::save(&app, apps)
}

#[tauri::command]
fn misspell_state(expansion: tauri::State<'_, Expansion>) -> misspell::MisspellState {
    expansion.misspell_state()
}

#[tauri::command]
fn misspell_save(
    expansion: tauri::State<'_, Expansion>,
    entries: Vec<misspell::Entry>,
) -> Result<misspell::MisspellState, String> {
    expansion.save_misspells(entries)
}

#[tauri::command]
fn date_state(expansion: tauri::State<'_, Expansion>) -> date_expand::DateState {
    expansion.date_state()
}

#[tauri::command]
fn date_save(
    expansion: tauri::State<'_, Expansion>,
    entries: Vec<date_expand::Entry>,
    prefix: String,
) -> Result<date_expand::DateState, String> {
    expansion.save_dates(entries, prefix)
}

#[tauri::command]
fn ascii_state(expansion: tauri::State<'_, Expansion>) -> ascii::AsciiState {
    expansion.ascii_state()
}

#[tauri::command]
fn ascii_save(
    expansion: tauri::State<'_, Expansion>,
    entries: Vec<ascii::Entry>,
    prefix: String,
) -> Result<ascii::AsciiState, String> {
    expansion.save_ascii(entries, prefix)
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    clipboard::set_clipboard_text(&text)
}

#[tauri::command]
async fn restart_explorer() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(explorer_restart::restart)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn preview_rename(plan: rename::RenamePlan) -> Vec<rename::RenameRow> {
    rename::preview(plan)
}

#[tauri::command]
fn apply_rename(rows: Vec<rename::RenameRow>) -> Result<Vec<rename::RenameRow>, String> {
    rename::apply(rows)
}

#[tauri::command]
fn set_expansion_enabled(expansion: tauri::State<'_, Expansion>, enabled: bool) -> bool {
    expansion.set_enabled(enabled)
}

#[tauri::command]
fn pantherbar_state(
    pantherbar: tauri::State<'_, pantherbar::Pantherbar>,
) -> pantherbar::PantherbarState {
    pantherbar.state()
}

#[tauri::command]
fn pantherbar_save(
    pantherbar: tauri::State<'_, pantherbar::Pantherbar>,
    settings: pantherbar::PantherbarSave,
) -> Result<pantherbar::PantherbarState, String> {
    pantherbar.save(settings)
}

#[tauri::command]
fn pantherbar_run(
    pantherbar: tauri::State<'_, pantherbar::Pantherbar>,
    id: String,
) -> Result<Option<String>, String> {
    pantherbar.run(id)
}

#[tauri::command]
fn pantherbar_fit(pantherbar: tauri::State<'_, pantherbar::Pantherbar>, width: f64, height: f64) {
    pantherbar.fit(width, height);
}

#[tauri::command]
fn launcher_state(launcher: tauri::State<'_, launcher::Launcher>) -> launcher::LauncherState {
    launcher.state()
}

#[tauri::command]
fn launcher_save(
    launcher: tauri::State<'_, launcher::Launcher>,
    settings: launcher::LauncherSave,
) -> Result<launcher::LauncherState, String> {
    launcher.save(settings)
}

#[tauri::command]
fn calculator_eval(
    expression: String,
    previous: Vec<launcher::calculator::CalcRef>,
) -> launcher::calculator::CalcResult {
    launcher::calculator::evaluate(&expression, &previous)
}

#[tauri::command]
fn units_query(text: String) -> launcher::units::UnitsAnswer {
    launcher::units::interpret(&text)
}

#[tauri::command]
fn units_catalog() -> launcher::units::UnitsCatalog {
    launcher::units::catalog()
}

#[tauri::command]
async fn launcher_query(
    app: tauri::AppHandle,
    text: String,
) -> Result<Vec<launcher::LauncherResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.try_state::<launcher::Launcher>()
            .map(|launcher| launcher.query(&text))
            .unwrap_or_default()
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn launcher_run(app: tauri::AppHandle, id: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || launcher::run(&app, &id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn launcher_hide(launcher: tauri::State<'_, launcher::Launcher>) {
    launcher.hide();
}

#[tauri::command]
fn launcher_hide_if_outside(launcher: tauri::State<'_, launcher::Launcher>) {
    launcher.hide_if_outside();
}

#[tauri::command]
fn launcher_show(launcher: tauri::State<'_, launcher::Launcher>) {
    launcher.show();
}

#[tauri::command]
fn launcher_refresh_apps() {
    std::thread::spawn(launcher::apps::refresh);
}

#[tauri::command]
async fn desktop_apps() -> Result<Vec<desktop_apps::DesktopApp>, String> {
    tauri::async_runtime::spawn_blocking(desktop_apps::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn desktop_apps_refresh() -> Result<Vec<desktop_apps::DesktopApp>, String> {
    tauri::async_runtime::spawn_blocking(desktop_apps::refresh_list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn desktop_app_add(name: String, app_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || desktop_apps::add(&name, &app_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn folder_rules_state(
    rules: tauri::State<'_, folder_rules::FolderRules>,
) -> folder_rules::FolderRulesState {
    rules.state()
}

#[tauri::command]
async fn folder_rules_save(
    rules: tauri::State<'_, folder_rules::FolderRules>,
    enabled: bool,
    folders: Vec<folder_rules::WatchedFolder>,
) -> Result<folder_rules::FolderRulesState, String> {
    let rules = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || rules.save(enabled, folders))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn folder_rules_run(
    rules: tauri::State<'_, folder_rules::FolderRules>,
    folder_id: Option<String>,
    dry_run: bool,
) -> Result<Vec<folder_rules::ActivityEntry>, String> {
    let rules = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || rules.run(folder_id, dry_run))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn folder_rules_activity(
    rules: tauri::State<'_, folder_rules::FolderRules>,
) -> Vec<folder_rules::ActivityEntry> {
    rules.activity()
}

#[tauri::command]
async fn permissions_list() -> Result<Vec<permissions::PermissionCapability>, String> {
    tauri::async_runtime::spawn_blocking(permissions::consent::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn permissions_set_capability(
    capability: String,
    target: String,
    allowed: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        permissions::consent::set_capability(&capability, &target, allowed)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn permissions_set_app(capability: String, key: String, allowed: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        permissions::consent::set_app(&capability, &key, allowed)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn permissions_rules(
    permissions: tauri::State<'_, permissions::Permissions>,
) -> permissions::PermissionRulesState {
    permissions.state()
}

#[tauri::command]
async fn permissions_save_rule(
    permissions: tauri::State<'_, permissions::Permissions>,
    rule: permissions::PermissionRule,
) -> Result<permissions::PermissionRulesState, String> {
    let permissions = permissions.inner().clone();
    tauri::async_runtime::spawn_blocking(move || permissions.save_rule(rule))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn permissions_delete_rule(
    permissions: tauri::State<'_, permissions::Permissions>,
    id: String,
) -> Result<permissions::PermissionRulesState, String> {
    let permissions = permissions.inner().clone();
    tauri::async_runtime::spawn_blocking(move || permissions.delete_rule(&id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn permissions_activity(
    permissions: tauri::State<'_, permissions::Permissions>,
) -> Vec<permissions::BlockEvent> {
    permissions.activity()
}

#[tauri::command]
async fn file_assoc_list(
    app: tauri::AppHandle,
) -> Result<file_associations::FileAssociationsState, String> {
    tauri::async_runtime::spawn_blocking(move || file_associations::state(&app))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn file_assoc_apply(
    app: tauri::AppHandle,
    association: file_associations::FileAssociation,
) -> Result<file_associations::FileAssociationsState, String> {
    tauri::async_runtime::spawn_blocking(move || file_associations::apply(&app, association))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn file_assoc_remove(
    app: tauri::AppHandle,
    id: String,
) -> Result<file_associations::FileAssociationsState, String> {
    tauri::async_runtime::spawn_blocking(move || file_associations::remove(&app, &id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn file_assoc_lookup(
    extension: String,
) -> Result<file_associations::ExtensionHandler, String> {
    tauri::async_runtime::spawn_blocking(move || file_associations::lookup(&extension))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn file_assoc_preview(program_path: String, arguments: String, sample: String) -> String {
    file_associations::preview(&program_path, &arguments, &sample)
}

#[tauri::command]
fn file_assoc_open_default_apps() -> Result<(), String> {
    file_associations::open_default_apps()
}

#[tauri::command]
fn terminal_shells() -> Vec<terminal::ShellInfo> {
    terminal::shells()
}

#[tauri::command]
async fn terminal_spawn(
    app: tauri::AppHandle,
    terminals: tauri::State<'_, terminal::Terminals>,
    shell: String,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    admin: Option<bool>,
) -> Result<terminal::SpawnResult, String> {
    let terminals = terminals.inner().clone();
    let admin = admin.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        terminals.spawn(app, &shell, cwd, cols, rows, admin)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn terminal_open_windows_terminal_admin(cwd: Option<String>) -> Result<(), String> {
    terminal::open_windows_terminal_admin(cwd)
}

#[tauri::command]
fn terminal_open_powershell_admin(cwd: Option<String>) -> Result<(), String> {
    terminal::open_powershell_admin(cwd)
}

#[tauri::command]
fn terminal_write(
    terminals: tauri::State<'_, terminal::Terminals>,
    id: String,
    data: String,
) -> Result<(), String> {
    terminals.write(&id, &data)
}

#[tauri::command]
async fn terminal_prepare_script(body: String, extension: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || terminal::prepare_script(&body, &extension))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn terminal_resize(
    terminals: tauri::State<'_, terminal::Terminals>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    terminals.resize(&id, cols, rows)
}

#[tauri::command]
fn terminal_kill(terminals: tauri::State<'_, terminal::Terminals>, id: String) {
    terminals.kill(&id);
}

#[tauri::command]
fn terminal_list(
    terminals: tauri::State<'_, terminal::Terminals>,
) -> Vec<terminal::TerminalSession> {
    terminals.list()
}

#[tauri::command]
fn terminal_is_folder(path: String) -> bool {
    std::path::Path::new(&path).is_dir()
}

#[tauri::command]
fn terminal_clipboard_text() -> String {
    #[cfg(windows)]
    {
        clipboard_win::get_clipboard_string().unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

#[tauri::command]
fn terminal_settings(app: tauri::AppHandle) -> Result<app_settings::TerminalSettings, String> {
    app_settings::load_terminal(&app)
}

#[tauri::command]
async fn terminal_settings_save(
    app: tauri::AppHandle,
    settings: app_settings::TerminalSettings,
) -> Result<app_settings::TerminalSettings, String> {
    tauri::async_runtime::spawn_blocking(move || app_settings::save_terminal(&app, settings))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn process_list() -> Result<Vec<processes::ProcessInfo>, String> {
    tauri::async_runtime::spawn_blocking(processes::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn process_icons(paths: Vec<String>) -> Result<Vec<processes::ProcessIcon>, String> {
    tauri::async_runtime::spawn_blocking(move || processes::icons(&paths))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn process_kill(pid: u32, tree: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || processes::kill(pid, tree))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn port_owners(port: String) -> Result<Vec<processes::PortOwner>, String> {
    let pattern = processes::PortPattern::parse(&port)?;
    tauri::async_runtime::spawn_blocking(move || processes::port_owners(&pattern))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn file_lockers(path: String) -> Result<Vec<processes::FileLocker>, String> {
    tauri::async_runtime::spawn_blocking(move || processes::file_lockers(&path))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn sound_mixer_state() -> Result<sound_mixer::SoundMixerState, String> {
    tauri::async_runtime::spawn_blocking(sound_mixer::state)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn sound_mixer_set_volume(
    kind: String,
    device_id: String,
    session_id: String,
    volume: u32,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        sound_mixer::set_volume(&kind, &device_id, &session_id, volume)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn sound_mixer_set_mute(
    kind: String,
    device_id: String,
    session_id: String,
    muted: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        sound_mixer::set_mute(&kind, &device_id, &session_id, muted)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn sound_mixer_set_default(device_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || sound_mixer::set_default(&device_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn startup_apps_list() -> Result<Vec<startup_apps::StartupItem>, String> {
    tauri::async_runtime::spawn_blocking(startup_apps::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn startup_apps_set_enabled(id: String, enabled: bool) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || startup_apps::set_enabled(&id, enabled))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn startup_apps_remove(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || startup_apps::remove(&id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn app_calls() -> Result<app_calls::AppCallsSnapshot, String> {
    tauri::async_runtime::spawn_blocking(app_calls::snapshot)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn firewall_rules() -> Result<Vec<firewall::FirewallRule>, String> {
    tauri::async_runtime::spawn_blocking(firewall::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn firewall_save(rule: firewall::FirewallRule) -> Result<firewall::FirewallRule, String> {
    tauri::async_runtime::spawn_blocking(move || firewall::save(rule))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn firewall_delete(name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || firewall::delete(&name))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_wifi(scan: bool) -> Result<network_devices::WifiSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::wifi_snapshot(scan))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_wifi_connect(
    request: network_devices::WifiConnectRequest,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::wifi_connect(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_wifi_disconnect(interface_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::wifi_disconnect(&interface_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_bluetooth(
    inquiry: bool,
) -> Result<network_devices::BluetoothSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::bluetooth_snapshot(inquiry))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_lan() -> Result<network_devices::LanSnapshot, String> {
    tauri::async_runtime::spawn_blocking(network_devices::lan_snapshot)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_diagnose(
    request: network_devices::DiagnoseRequest,
) -> Result<network_devices::DeviceProbe, String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::diagnose_device(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_wake(
    request: network_devices::WakeRequest,
) -> Result<network_devices::WakeResult, String> {
    tauri::async_runtime::spawn_blocking(move || network_devices::wake_device(request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_check() -> Result<network_devices::NetworkCheck, String> {
    tauri::async_runtime::spawn_blocking(network_devices::check_network)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn virtual_desktops_state() -> Result<virtual_desktops::VirtualDesktopsState, String> {
    tauri::async_runtime::spawn_blocking(virtual_desktops::refresh)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn virtual_desktops_save(
    app: tauri::AppHandle,
    settings: virtual_desktops::VirtualDesktopsFile,
) -> Result<virtual_desktops::VirtualDesktopsState, String> {
    virtual_desktops::save(&app, settings)
}

#[tauri::command]
fn screen_dimmer_state(
    dimmer: tauri::State<'_, screen_dimmer::ScreenDimmer>,
) -> screen_dimmer::ScreenDimmerState {
    dimmer.state()
}

#[tauri::command]
fn screen_dimmer_save(
    dimmer: tauri::State<'_, screen_dimmer::ScreenDimmer>,
    settings: screen_dimmer::ScreenDimmerFile,
) -> Result<screen_dimmer::ScreenDimmerState, String> {
    dimmer.save(settings)
}

#[tauri::command]
fn screen_dimmer_toggle(
    dimmer: tauri::State<'_, screen_dimmer::ScreenDimmer>,
) -> Result<screen_dimmer::ScreenDimmerState, String> {
    dimmer.toggle()
}

#[tauri::command]
fn screen_dimmer_reset(
    dimmer: tauri::State<'_, screen_dimmer::ScreenDimmer>,
) -> Result<screen_dimmer::ScreenDimmerState, String> {
    dimmer.reset()
}

#[tauri::command]
fn screen_dimmer_refresh(
    dimmer: tauri::State<'_, screen_dimmer::ScreenDimmer>,
) -> screen_dimmer::ScreenDimmerState {
    dimmer.refresh()
}

#[tauri::command]
async fn shell_menu_list() -> Result<Vec<shell_menu_view::ShellMenuItem>, String> {
    tauri::async_runtime::spawn_blocking(shell_menu_view::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn shell_menu_set_enabled(id: String, enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || shell_menu_view::set_enabled(&id, enabled))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn shell_menu_set_extended(id: String, extended: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || shell_menu_view::set_extended(&id, extended))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn shell_open_regedit(registry_key: String) -> Result<(), String> {
    shell_menu_view::open_in_regedit(&registry_key)
}

#[tauri::command]
async fn shellex_list() -> Result<Vec<shellex_view::ShellExItem>, String> {
    tauri::async_runtime::spawn_blocking(shellex_view::list)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn shellex_set_enabled(
    clsid: String,
    bitness: String,
    enabled: bool,
) -> Result<shellex_view::BlockedScope, String> {
    tauri::async_runtime::spawn_blocking(move || {
        shellex_view::set_enabled(&clsid, &bitness, enabled)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn symlink_env_status() -> symlink_creator::SymlinkEnvStatus {
    symlink_creator::env_status()
}

#[tauri::command]
fn symlink_open_developer_settings() -> Result<(), String> {
    symlink_creator::open_developer_settings()
}

#[tauri::command]
async fn symlink_create(
    app: tauri::AppHandle,
    request: symlink_creator::CreateLinkRequest,
) -> Result<symlink_creator::CreateLinkResult, String> {
    tauri::async_runtime::spawn_blocking(move || symlink_creator::create_and_log(&app, request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn symlink_history(app: tauri::AppHandle) -> Result<Vec<symlink_creator::HistoryEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || symlink_creator::history(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn symlink_inspect(path: String) -> Result<symlink_creator::InspectLinkResult, String> {
    tauri::async_runtime::spawn_blocking(move || symlink_creator::inspect_path(&path))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn symlink_scan(
    folder: String,
    max_depth: u32,
) -> Result<Vec<symlink_creator::ScannedLink>, String> {
    tauri::async_runtime::spawn_blocking(move || symlink_creator::scan_folder(&folder, max_depth))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn symlink_delete(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || symlink_creator::delete_link(&path))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_snapshot() -> Result<env_editor::EnvSnapshot, String> {
    tauri::async_runtime::spawn_blocking(env_editor::snapshot)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_check_paths(
    requests: Vec<env_editor::PathCheckRequest>,
) -> Result<Vec<env_editor::PathCheck>, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::check_paths(requests))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_discover_paths() -> Result<path_discovery::PathDiscovery, String> {
    tauri::async_runtime::spawn_blocking(path_discovery::discover)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_save(
    write: env_editor::EnvVarWrite,
) -> Result<env_editor::EnvSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::save_var(write))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_delete(
    scope: env_editor::EnvScope,
    name: String,
) -> Result<env_editor::EnvSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::delete_var(scope, name))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_where(query: String) -> Result<Vec<env_editor::WhereMatch>, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::where_in_path(query))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_export(path: String, format: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::export_backup(path, format))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_preview_import(path: String) -> Result<env_editor::ImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || env_editor::preview_import(path))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn env_editor_apply_import(
    path: String,
    include_system: bool,
    include_user: bool,
) -> Result<env_editor::EnvSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        env_editor::apply_import(path, include_system, include_user)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn network_devices_flush_dns() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(network_devices::flush_dns)
        .await
        .map_err(|error| error.to_string())?
}

/// A debug build and the installed app share one Windows mutex and one WebView2
/// profile. Split those, and keep settings in the release folders.
#[cfg(all(windows, debug_assertions))]
fn separate_dev_instance(context: &mut tauri::Context<tauri::Wry>) {
    use tauri::utils::config::{AppDirectoriesOverride, AppDirectoryOverrides};
    const RELEASE_ID: &str = "com.ce.desktop-tools";
    let config = context.config_mut();
    config.identifier = format!("{RELEASE_ID}.dev");
    for window in &mut config.app.windows {
        window.data_directory = Some(std::path::PathBuf::from("webview-dev"));
        window.title = format!("{} (dev)", window.title);
    }
    let roaming = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let (Some(roaming), Some(local)) = (roaming, local) else {
        return;
    };
    config.app.app_directories_override =
        Some(AppDirectoriesOverride::Directories(AppDirectoryOverrides {
            config: Some(roaming.join(RELEASE_ID)),
            data: Some(roaming.join(RELEASE_ID)),
            local_data: Some(local.join(RELEASE_ID)),
            cache: None,
            log: None,
        }));
}

/// Windows created in code skip the config `dataDirectory`, so they would lock
/// the installed app's local data folder. A debug build uses its own profile.
pub(crate) fn dev_webview<'a, R, M>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
    label: &str,
) -> tauri::WebviewWindowBuilder<'a, R, M>
where
    R: tauri::Runtime,
    M: Manager<R>,
{
    #[cfg(all(windows, debug_assertions))]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return builder.data_directory(
                std::path::PathBuf::from(local)
                    .join(label)
                    .join("webview-dev"),
            );
        }
    }
    let _ = label;
    builder
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The Start menu shortcut has to exist before the process app id, or Windows drops toasts.
    clipboard::register_notifications();
    taskbar::set_process_app_id();
    #[cfg_attr(not(all(windows, debug_assertions)), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(all(windows, debug_assertions))]
    separate_dev_instance(&mut context);
    #[cfg(all(windows, debug_assertions))]
    if let Ok(icon) = taskbar::window_icon() {
        context.set_default_window_icon(Some(icon));
    }
    // Close hides the window and leaves this process in the tray. The
    // single-instance plugin has to be registered first so a later launch
    // from the taskbar exits before it can add another tray icon.
    tauri::Builder::default()
        // The terminal panel invokes `terminal_list` as soon as the window loads,
        // which can happen while `setup` is still running. Register this first.
        .manage(terminal::Terminals::default())
        // Tao registers for raw input while a window is focused, and that
        // registration stops Windows low-level hotkeys from receiving keys in
        // this window. Filtering device events removes that registration.
        // Text expansion watches the keyboard the same way, and pauses that
        // watch while one of this app's windows is in front.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|arg| arg == "--background") {
                return;
            }
            // Windows sends the relaunch synchronously. Let the single-instance
            // window procedure return before restoring or creating a webview.
            let launched = app.clone();
            let new_window = args.iter().any(|arg| arg == app_window::NEW_WINDOW_ARG);
            std::thread::spawn(move || {
                if new_window {
                    if let Err(error) =
                        app_window::open(&launched, app_window::beside_open(&launched))
                    {
                        eprintln!("ce-desktop-tools could not open a window: {error}");
                        show_main(&launched);
                    }
                } else {
                    show_main(&launched);
                }
            });
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if expansion::is_quitting() {
                        return;
                    }
                    // A popped-out window closes. The first window hides to the tray.
                    if app_window::is_popout(window.label()) {
                        expansion::sync_raw_keyboard();
                        return;
                    }
                    api.prevent_close();
                    // The vault stays unlocked in the tray. It locks on quit, a manual lock, or after the lock time in settings.
                    let _ = window.hide();
                    // Hiding does not always deliver a focus event, which left the
                    // keyboard watch off and expansion unable to notice a dead hook.
                    expansion::sync_raw_keyboard();
                }
                WindowEvent::Focused(_) => expansion::sync_raw_keyboard(),
                _ => {}
            }
        })
        .setup(|app| {
            let expansion = Expansion::new(app.handle().clone());
            let clipboard = clipboard::Clipboard::start(app.handle().clone());
            app.manage(clipboard);
            app.manage(app_shortcuts::AppShortcuts::start(app.handle()));
            let excel = excel::ExcelTools::start(app.handle().clone());
            app.manage(excel);
            expansion.load_from_settings();
            app.manage(expansion);

            let icon = taskbar::window_icon()?;
            if let Some(window) = app.get_webview_window("main") {
                window.set_icon(icon)?;
            }

            let show = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause", "Pause expansion", true, None::<&str>)?;
            #[cfg(windows)]
            let restart = MenuItem::with_id(
                app, "restart-expansion", "Restart expansion", true, None::<&str>,
            )?;
            let awake = MenuItem::with_id(app, "stay-awake", "Stay awake: on", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &pause])?;
            #[cfg(windows)]
            menu.append(&restart)?;
            menu.append_items(&[&awake, &quit])?;
            if let Some(expansion) = app.try_state::<Expansion>() {
                expansion.set_pause_item(pause);
            }
            stay_awake::set_tray_item(awake);
            // Stay Awake always starts with the process. The MEGA Sync watch does
            // too, unless the settings file marks this computer's name as not
            // having MEGA Sync, so a synced copy does not change another machine.
            if let Err(error) = stay_awake::set(app.handle(), true) {
                eprintln!("ce-desktop-tools Stay Awake did not start: {error}");
            }
            if let Err(error) = mega_sync::start_at_launch(app.handle()) {
                eprintln!("ce-desktop-tools MEGA Sync watch did not start: {error}");
            }
            let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?;
            TrayIconBuilder::with_id("tray")
                .icon(tray_icon)
                .menu(&menu)
                .tooltip("ce-desktop-tools")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "pause" => {
                        if let Some(expansion) = app.try_state::<Expansion>() {
                            expansion.toggle_enabled();
                        }
                    }
                    #[cfg(windows)]
                    "restart-expansion" => expansion::restart_hook(),
                    "stay-awake" => {
                        if let Err(error) = stay_awake::toggle(app) {
                            eprintln!("ce-desktop-tools Stay Awake did not change: {error}");
                        }
                    }
                    "quit" => {
                        expansion::request_quit();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            #[cfg(debug_assertions)]
            {
                let feedback = Arc::new(dev_feedback::DevFeedback::enabled());
                if let Err(error) = dev_feedback::start(Arc::clone(&feedback)) {
                    eprintln!("ce-desktop-tools dev feedback bridge did not start: {error}");
                }
                app.manage(feedback);
            }
            #[cfg(not(debug_assertions))]
            {
                app.manage(Arc::new(dev_feedback::DevFeedback::disabled()));
            }
            let pantherbar = pantherbar::Pantherbar::start(app.handle().clone())
                .map_err(std::io::Error::other)?;
            app.manage(pantherbar);
            app.manage(launcher::Launcher::start(app.handle().clone()));
            app.manage(always_on_top::AlwaysOnTop::start(app.handle().clone()));
            app.manage(screen_dimmer::ScreenDimmer::start(app.handle().clone()));
            virtual_desktops::start(app.handle());
            app.manage(screen_ruler::ScreenRuler::start(app.handle().clone()));
            app.manage(color_picker::ColorPicker::start(app.handle().clone()));
            app.manage(record::Record::start(app.handle().clone()));
            app.manage(present::Present::start(app.handle().clone()));
            app.manage(steps::Steps::start(app.handle().clone()));
            app.manage(megaclip::MegaClip::start(app.handle().clone()));
            hotkeys::spawn(app.handle().clone());
            app.manage(folder_rules::FolderRules::start(app.handle().clone()));
            app.manage(permissions::Permissions::start(app.handle().clone()));
            app.manage(storage::Storage::default());
            app.manage(system_optimizer::SystemOptimizer::default());
            app.manage(shred::Shredder::default());
            app.manage(deep_search::DeepSearch::default());
            if let Ok(settings) = app_settings::app_settings(app.handle()) {
                if let Err(error) = startup::sync_run_at_startup(settings.run_at_startup) {
                    eprintln!("ce-desktop-tools startup setting was not applied: {error}");
                }
            }
            window_pin::install(app.handle());
            app_window::install(app.handle());
            if let Some(window) = app.get_webview_window("main") {
                file_tools::install(&window);
                webview_rest::follow(&window);
                let hidden = cfg!(debug_assertions)
                    && std::env::var("CE_DESKTOP_TOOLS_DEV_HIDDEN").as_deref() == Ok("1");
                if !hidden && !startup::started_in_background() {
                    let _ = window.show();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_settings,
            save_app_settings,
            preview_app_settings,
            patch_app_settings,
            theme_css,
            always_on_top,
            set_always_on_top,
            open_app_window,
            app_release,
            app_executable,
            file_tools_expand,
            file_tools_read,
            file_tools_clipboard_paths,
            file_tools_clipboard_png,
            reveal_path,
            open_url,
            megaclip_state,
            megaclip_save,
            megaclip_clear,
            megaclip_select,
            megaclip_remove,
            mega_sync_watch,
            mega_sync_running,
            set_mega_sync_watch,
            expansion_state,
            save_expansions,
            create_vault_pin,
            change_vault_pin,
            unlock_vault,
            unlock_vault_and_send,
            lock_vault,
            clipboard_state,
            clipboard_delete,
            clipboard_copy,
            clipboard_update,
            clipboard_place,
            clipboard_clear,
            clipboard_clear_windows,
            clipboard_cleaner_state,
            clipboard_cleaner_save,
            clipboard_cleaner_preview,
            app_shortcuts_state,
            app_shortcuts_save,
            misspell_state,
            misspell_save,
            date_state,
            date_save,
            ascii_state,
            ascii_save,
            copy_text,
            restart_explorer,
            preview_rename,
            apply_rename,
            set_expansion_enabled,
            pantherbar_state,
            pantherbar_save,
            pantherbar_run,
            pantherbar_fit,
            launcher_state,
            launcher_save,
            calculator_eval,
            units_query,
            units_catalog,
            launcher_query,
            launcher_run,
            launcher_hide,
            launcher_hide_if_outside,
            launcher_show,
            launcher_refresh_apps,
            hotkeys_recording,
            stay_awake_state,
            set_stay_awake,
            always_on_top_state,
            always_on_top_save,
            always_on_top_unpin_all,
            screen_ruler_state,
            screen_ruler_save,
            screen_ruler_style,
            screen_ruler_measure,
            screen_ruler_open,
            screen_ruler_close,
            color_picker_state,
            color_picker_save,
            color_picker_describe,
            color_picker_render,
            color_picker_set_history,
            color_picker_pick,
            color_picker_open_editor,
            desktop_apps,
            desktop_apps_refresh,
            desktop_app_add,
            folder_rules_state,
            folder_rules_save,
            folder_rules_run,
            folder_rules_activity,
            permissions_list,
            permissions_set_capability,
            permissions_set_app,
            permissions_rules,
            permissions_save_rule,
            permissions_delete_rule,
            permissions_activity,
            file_assoc_list,
            file_assoc_apply,
            file_assoc_remove,
            file_assoc_lookup,
            file_assoc_preview,
            file_assoc_open_default_apps,
            terminal_shells,
            terminal_spawn,
            terminal_open_windows_terminal_admin,
            terminal_open_powershell_admin,
            terminal_write,
            terminal_prepare_script,
            terminal_resize,
            terminal_kill,
            terminal_list,
            terminal_clipboard_text,
            terminal_is_folder,
            terminal_settings,
            terminal_settings_save,
            process_list,
            process_icons,
            process_kill,
            port_owners,
            file_lockers,
            sound_mixer_state,
            sound_mixer_set_volume,
            sound_mixer_set_mute,
            sound_mixer_set_default,
            startup_apps_list,
            startup_apps_set_enabled,
            startup_apps_remove,
            app_calls,
            firewall_rules,
            firewall_save,
            firewall_delete,
            network_devices_wifi,
            network_devices_wifi_connect,
            network_devices_wifi_disconnect,
            network_devices_bluetooth,
            network_devices_lan,
            network_devices_diagnose,
            network_devices_wake,
            network_devices_check,
            network_devices_flush_dns,
            deep_search::deep_search_start,
            deep_search::deep_search_cancel,
            deep_search::deep_search_open,
            deep_search::deep_search_settings,
            deep_search::deep_search_settings_save,
            deep_search::deep_search_check_ignore,
            storage::commands::storage_drives,
            storage::commands::storage_is_admin,
            storage::commands::storage_relaunch_admin,
            storage::commands::storage_scan_start,
            storage::commands::storage_scan_cancel,
            storage::commands::storage_scan_status,
            storage::commands::storage_children,
            storage::commands::storage_largest_files,
            storage::commands::storage_old_files,
            storage::commands::storage_extensions,
            storage::commands::storage_dev_junk,
            storage::commands::storage_junk_list,
            storage::commands::storage_clean_junk,
            storage::commands::storage_measure,
            storage::commands::storage_remove,
            storage::commands::storage_empty_recycle_bin,
            storage::commands::storage_dupes_start,
            storage::commands::storage_dupes_cancel,
            storage::commands::storage_dupes_result,
            storage::commands::storage_apps,
            storage::commands::storage_uninstall,
            storage::commands::storage_settings,
            storage::commands::storage_save_settings,
            storage::commands::storage_check_rules,
            system_optimizer::commands::system_optimizer_snapshot,
            system_optimizer::commands::system_optimizer_leak_test_start,
            system_optimizer::commands::system_optimizer_leak_test_cancel,
            system_optimizer::commands::system_optimizer_leak_test_status,
            system_optimizer::commands::system_optimizer_openai_key_status,
            system_optimizer::commands::system_optimizer_openai_key_save,
            system_optimizer::commands::system_optimizer_openai_key_clear,
            system_optimizer::commands::system_optimizer_openai_models,
            system_optimizer::commands::system_optimizer_chat,
            system_optimizer::commands::system_optimizer_chat_run_script,
            system_optimizer::commands::system_optimizer_chat_stop_script,
            shred::shred_measure,
            shred::shred_paths,
            shred::shred_cancel,
            recycle_bin::recycle_bin_list,
            recycle_bin::recycle_bin_shred,
            recycle_bin::recycle_bin_restore,
            record::commands::record_state,
            record::commands::record_save,
            record::commands::record_targets,
            record::commands::record_pick_region,
            record::commands::record_start,
            record::commands::record_stop,
            record::commands::record_pause,
            record::commands::record_resume,
            record::commands::record_status,
            record::commands::record_set_mic_muted,
            record::commands::record_set_controls_mode,
            record::commands::record_set_camera_corner,
            record::commands::record_set_cursor,
            record::commands::record_set_camera,
            record::commands::record_set_drawing,
            record::commands::record_set_style,
            record::commands::record_erase,
            record::commands::record_add_stroke,
            record::commands::record_set_draft,
            record::commands::record_clear_strokes,
            record::commands::record_undo_stroke,
            record::commands::record_append_camera,
            record::commands::record_library,
            record::commands::record_update,
            record::commands::record_delete,
            record::commands::record_export,
            record::commands::record_media_url,
            record::commands::record_begin_export,
            record::commands::record_append_export,
            record::commands::record_finish_export,
            steps::commands::steps_state,
            steps::commands::steps_save,
            steps::commands::steps_start,
            steps::commands::steps_stop,
            steps::commands::steps_pause,
            steps::commands::steps_resume,
            steps::commands::steps_status,
            steps::commands::steps_set_mask,
            steps::commands::steps_add_comment,
            steps::commands::steps_add_screenshot,
            steps::commands::steps_controls_mode,
            steps::commands::steps_library,
            steps::commands::steps_session,
            steps::commands::steps_update_session,
            steps::commands::steps_rename,
            steps::commands::steps_insert_comment,
            steps::commands::steps_delete,
            steps::commands::steps_image,
            steps::commands::steps_targets,
            steps::commands::steps_export,
            steps::commands::steps_copy_text,
            present::commands::present_settings,
            present::commands::present_save,
            present::commands::present_state,
            present::commands::present_toggle,
            present::commands::present_close,
            present::commands::present_set_tool,
            present::commands::present_set_cursor,
            present::commands::present_set_color,
            present::commands::present_set_width,
            present::commands::present_set_dim,
            present::commands::present_set_radius,
            present::commands::present_set_spread,
            present::commands::present_set_circle,
            present::commands::present_push_mark,
            present::commands::present_undo,
            present::commands::present_clear,
            present::commands::present_finish_place,
            present::commands::present_hold_escape,
            present::commands::present_release_cursor,
            screen_dimmer_state,
            screen_dimmer_save,
            screen_dimmer_toggle,
            screen_dimmer_reset,
            screen_dimmer_refresh,
            virtual_desktops_state,
            virtual_desktops_save,
            shell_menu_list,
            shell_menu_set_enabled,
            shell_menu_set_extended,
            shell_open_regedit,
            shellex_list,
            shellex_set_enabled,
            symlink_env_status,
            symlink_open_developer_settings,
            symlink_create,
            symlink_history,
            symlink_inspect,
            symlink_scan,
            symlink_delete,
            env_editor_snapshot,
            env_editor_check_paths,
            env_editor_discover_paths,
            env_editor_save,
            env_editor_delete,
            env_editor_where,
            env_editor_export,
            env_editor_preview_import,
            env_editor_apply_import,
            dev_feedback_probe,
            dev_feedback_push
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(expansion) = app.try_state::<Expansion>() {
                    expansion.shutdown();
                }
                if let Some(terminals) = app.try_state::<terminal::Terminals>() {
                    terminals.kill_all();
                }
                always_on_top::unpin_all();
                if let Some(megaclip) = app.try_state::<megaclip::MegaClip>() {
                    megaclip.shutdown();
                }
                record::abandon();
                steps::abandon();
                present::shutdown();
                screen_dimmer::shutdown();
                if let Some(search) = app.try_state::<deep_search::DeepSearch>() {
                    search.cancel();
                }
                let _ = stay_awake::set(app, false);
                #[cfg(debug_assertions)]
                dev_feedback::clear_port_file();
            }
        });
}

pub(crate) fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        // A key typed in another app does not give this process the right to
        // take focus. Attaching to the foreground thread is what lets a
        // tray-hidden window actually open.
        force_foreground(&window);
        let _ = window.set_focus();
    }
}

/// Windows refuses focus to a background process unless it shares input
/// with the window in front, so attach to that thread for the switch.
pub(crate) fn force_foreground(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SW_SHOW,
            SetForegroundWindow, ShowWindow,
        };
        let Ok(raw) = window.hwnd() else {
            return;
        };
        let target = HWND(raw.0);
        let _ = ShowWindow(target, SW_SHOW);
        let foreground = GetForegroundWindow();
        let current = GetCurrentThreadId();
        let other = if foreground.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, None)
        };
        let attached =
            other != 0 && other != current && AttachThreadInput(current, other, true).as_bool();
        let _ = SetForegroundWindow(target);
        let _ = BringWindowToTop(target);
        if attached {
            let _ = AttachThreadInput(current, other, false);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}
