//! Extra copies of the app window.
//!
//! Right-clicking the taskbar icon offers New window. The toolbar button does
//! the same. The first window hides to the tray when it is closed. Later windows close.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use tauri::{AppHandle, Manager};

/// Passed to a second launch from the taskbar icon's menu.
pub const NEW_WINDOW_ARG: &str = "--new-window";

const SHIFT: i32 = 48;

static NEXT: AtomicU32 = AtomicU32::new(1);
static UI_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();
/// Owned `ICoreWebView2Environment` pointer, moved off the main webview on the UI thread.
#[cfg(windows)]
static ENV_RAW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn is_popout(label: &str) -> bool {
    label.starts_with("desk-")
}

pub fn install(app: &AppHandle) {
    let _ = UI_THREAD.set(std::thread::current().id());
    let _ = app;
    #[cfg(windows)]
    if let Err(error) = taskbar_menu() {
        eprintln!("ce-desktop-tools taskbar menu was not updated: {error}");
    }
}

pub fn open(app: &AppHandle, origin: Option<(i32, i32)>) -> Result<(), String> {
    let app = app.clone();
    if ui_thread() {
        // The toolbar click is delivered on the webview's UI thread. Building
        // the new window before that call returns never comes back.
        std::thread::spawn(move || {
            if let Err(error) = open_off_ui(&app, origin) {
                eprintln!("ce-desktop-tools could not open a window: {error}");
            }
        });
        return Ok(());
    }
    open_off_ui(&app, origin)
}

fn ui_thread() -> bool {
    UI_THREAD
        .get()
        .is_some_and(|id| *id == std::thread::current().id())
}

fn open_off_ui(app: &AppHandle, origin: Option<(i32, i32)>) -> Result<(), String> {
    let label = format!("desk-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let title = if cfg!(debug_assertions) {
        "ce-desktop-tools (dev)"
    } else {
        "ce-desktop-tools"
    };
    let builder =
        tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(1280.0, 840.0)
            .min_inner_size(960.0, 640.0)
            .decorations(false)
            .visible(false)
            .focused(true);
    #[cfg(debug_assertions)]
    let builder = builder.devtools(true);
    let builder = attach_webview(app, builder, &label);
    let window = builder
        .build()
        .map_err(|error| format!("Couldn't open a new window: {error}"))?;
    crate::webview_rest::follow(&window);
    if let Ok(icon) = crate::taskbar::window_icon() {
        let _ = window.set_icon(icon);
    }
    match origin {
        Some((x, y)) => {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
        None => {
            let _ = window.center();
        }
    }
    let _ = window.show();
    let _ = window.unminimize();
    crate::force_foreground(&window);
    let _ = window.set_focus();
    crate::expansion::sync_raw_keyboard();
    Ok(())
}

/// A second WebView2 environment registers keyboard raw input for this process,
/// and then neither window accepts keys. Extra windows use the main window's environment.
fn attach_webview<'a, R, M>(
    app: &AppHandle,
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
    label: &str,
) -> tauri::WebviewWindowBuilder<'a, R, M>
where
    R: tauri::Runtime,
    M: Manager<R>,
{
    #[cfg(windows)]
    if let Some(raw) = main_environment(app) {
        // The environment is one COM pointer. `with_environment` takes ownership of it.
        return builder.with_environment(unsafe { std::mem::transmute(raw) });
    }
    crate::dev_webview(builder, label)
}

/// Asks the UI thread for the main window's WebView2 environment, then returns here.
#[cfg(windows)]
fn main_environment(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    if ui_thread() {
        return environment_on_ui(app);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let app = app.clone();
    app.clone()
        .run_on_main_thread(move || {
            let raw = environment_on_ui(&app).map(|ptr| ptr as usize);
            let _ = tx.send(raw);
        })
        .ok()?;
    let raw = rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .ok()
        .flatten()?;
    Some(raw as *mut std::ffi::c_void)
}

/// The webview callback runs inline on this thread. Calling it from anywhere else posts the callback and returns first.
#[cfg(windows)]
fn environment_on_ui(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    let main = app.get_webview_window("main")?;
    ENV_RAW.store(std::ptr::null_mut(), Ordering::SeqCst);
    let hooked = main.with_webview(|webview| {
        let environment = webview.environment();
        // Same layout as `Interface::into_raw`: one owned COM pointer.
        let raw = unsafe { std::mem::transmute_copy(&environment) };
        std::mem::forget(environment);
        ENV_RAW.store(raw, Ordering::SeqCst);
    });
    if hooked.is_err() {
        return None;
    }
    let raw = ENV_RAW.swap(std::ptr::null_mut(), Ordering::SeqCst);
    if raw.is_null() { None } else { Some(raw) }
}

/// Where a window opened from `source` should sit, just down and to the right.
pub fn beside(source: &tauri::WebviewWindow) -> Option<(i32, i32)> {
    let pos = source.outer_position().ok()?;
    if pos.x < -1000 || pos.y < -1000 {
        return None;
    }
    Some((pos.x.saturating_add(SHIFT), pos.y.saturating_add(SHIFT)))
}

/// A spot beside a window that is already on screen.
pub fn beside_open(app: &AppHandle) -> Option<(i32, i32)> {
    let windows = app.webview_windows();
    let source = windows
        .values()
        .find(|window| is_desk(window.label()) && window.is_focused().unwrap_or(false))
        .or_else(|| {
            windows
                .values()
                .find(|window| is_desk(window.label()) && window.is_visible().unwrap_or(false))
        })?;
    beside(source)
}

fn is_desk(label: &str) -> bool {
    label == "main" || is_popout(label)
}

fn arguments_open_a_window(text: &str) -> bool {
    text.split_whitespace().any(|part| part == NEW_WINDOW_ARG)
}

#[cfg(windows)]
fn taskbar_menu() -> Result<(), String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList,
    };
    use windows::core::{HSTRING, Interface};

    unsafe {
        let list: ICustomDestinationList =
            CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| error.to_string())?;
        let app_id = HSTRING::from(crate::taskbar::app_user_model_id());
        list.SetAppID(&app_id).map_err(|error| error.to_string())?;
        let mut slots = 0u32;
        let removed: IObjectArray = list
            .BeginList(&mut slots)
            .map_err(|error| error.to_string())?;
        let built = (|| {
            if task_was_removed(&removed) {
                return Ok(());
            }
            let collection: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| error.to_string())?;
            collection
                .AddObject(&new_window_link()?)
                .map_err(|error| error.to_string())?;
            let tasks: IObjectArray = collection.cast().map_err(|error| error.to_string())?;
            list.AddUserTasks(&tasks).map_err(|error| error.to_string())
        })();
        if let Err(error) = built {
            let _ = list.AbortList();
            return Err(error);
        }
        list.CommitList().map_err(|error| error.to_string())
    }
}

#[cfg(windows)]
fn task_was_removed(removed: &windows::Win32::UI::Shell::Common::IObjectArray) -> bool {
    use windows::Win32::UI::Shell::IShellLinkW;

    let count = unsafe { removed.GetCount() }.unwrap_or(0);
    for index in 0..count {
        let Ok(link) = (unsafe { removed.GetAt::<IShellLinkW>(index) }) else {
            continue;
        };
        let mut args = [0u16; 1024];
        if unsafe { link.GetArguments(&mut args) }.is_err() {
            continue;
        }
        let end = args
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(args.len());
        let text = String::from_utf16_lossy(&args[..end]);
        if arguments_open_a_window(&text) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn new_window_link() -> Result<windows::Win32::UI::Shell::IShellLinkW, String> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{GUID, HSTRING, Interface};

    let exe =
        std::env::current_exe().map_err(|error| format!("Couldn't find this program: {error}"))?;
    let exe_text = exe.to_string_lossy().to_string();
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| error.to_string())?;
    unsafe {
        link.SetPath(&HSTRING::from(&exe_text))
            .map_err(|error| error.to_string())?;
        link.SetArguments(&HSTRING::from(NEW_WINDOW_ARG))
            .map_err(|error| error.to_string())?;
        link.SetDescription(&HSTRING::from("Open a new window"))
            .map_err(|error| error.to_string())?;
        link.SetIconLocation(&HSTRING::from(&exe_text), 0)
            .map_err(|error| error.to_string())?;
    }
    let store: IPropertyStore = link.cast().map_err(|error| error.to_string())?;
    store_text(&store, title_key(), "New window")?;
    store_text(
        &store,
        PROPERTYKEY {
            fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
            pid: 5,
        },
        crate::taskbar::app_user_model_id(),
    )?;
    unsafe { store.Commit() }.map_err(|error| error.to_string())?;
    Ok(link)
}

#[cfg(windows)]
fn title_key() -> windows::Win32::Foundation::PROPERTYKEY {
    windows::Win32::Foundation::PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9),
        pid: 2,
    }
}

#[cfg(windows)]
fn store_text(
    store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore,
    key: windows::Win32::Foundation::PROPERTYKEY,
    text: &str,
) -> Result<(), String> {
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;

    let mut variant = lpwstr(text)?;
    let stored = unsafe { store.SetValue(&key, &variant) };
    unsafe {
        let _ = PropVariantClear(&mut variant);
    }
    stored.map_err(|error| error.to_string())
}

/// A `VT_LPWSTR` the shell is allowed to free. The text is allocated with `CoTaskMemAlloc`.
#[cfg(windows)]
fn lpwstr(
    text: &str,
) -> Result<windows::Win32::System::Com::StructuredStorage::PROPVARIANT, String> {
    use windows::Win32::System::Com::CoTaskMemAlloc;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::core::PWSTR;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    let mem = unsafe { CoTaskMemAlloc(bytes) }.cast::<u16>();
    if mem.is_null() {
        return Err("Couldn't store the taskbar menu text.".into());
    }
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), mem, wide.len()) };
    let mut variant = PROPVARIANT::default();
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_LPWSTR;
        inner.Anonymous.pwszVal = PWSTR(mem);
    }
    Ok(variant)
}

#[cfg(test)]
mod tests {
    use super::{arguments_open_a_window, is_popout};

    #[test]
    fn only_later_windows_are_popouts() {
        assert!(!is_popout("main"));
        assert!(!is_popout("launcher"));
        assert!(is_popout("desk-1"));
    }

    #[test]
    fn the_taskbar_command_is_one_argument() {
        assert!(arguments_open_a_window("--new-window"));
        assert!(arguments_open_a_window("--new-window --other"));
        assert!(!arguments_open_a_window("--background"));
        assert!(!arguments_open_a_window("--new-windowed"));
    }
}
