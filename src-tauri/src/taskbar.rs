//! Windows taskbar identity.
//!
//! The bundle id stays `com.ce.git` so this app still finds the settings
//! pointer that ce-git used. The taskbar id must be different, or pinning
//! this app replaces ce-git's taskbar icon.

/// A debug build uses its own id. The release id would show the pinned
/// install's icon, and pinning the debug exe would replace that pin.
pub fn app_user_model_id() -> &'static str {
    #[cfg(debug_assertions)]
    {
        "com.ce.desktop-tools.dev"
    }
    #[cfg(not(debug_assertions))]
    {
        "com.ce.desktop-tools"
    }
}

pub fn set_process_app_id() {
    #[cfg(windows)]
    unsafe {
        let id = windows::core::HSTRING::from(app_user_model_id());
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&id);
    }
}

/// The window icon. A debug build draws a yellow edge so its taskbar button
/// is distinct from the installed app.
pub fn window_icon() -> tauri::Result<tauri::image::Image<'static>> {
    let bytes: &[u8] = include_bytes!("../icons/icon.png");
    #[cfg(all(windows, debug_assertions))]
    if let Some(icon) = yellow_outline(bytes) {
        return Ok(icon);
    }
    tauri::image::Image::from_bytes(bytes).map(|icon| icon.to_owned())
}

#[cfg(all(windows, debug_assertions))]
fn yellow_outline(bytes: &[u8]) -> Option<tauri::image::Image<'static>> {
    let mut rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if width < 8 || height < 8 {
        return None;
    }
    // About three pixels once Windows scales this down to a taskbar button.
    let thickness = (width.min(height) / 10).clamp(4, 56);
    let yellow = image::Rgba([255, 204, 0, 255]);
    for y in 0..height {
        for x in 0..width {
            let on_edge =
                x < thickness || y < thickness || x + thickness >= width || y + thickness >= height;
            if on_edge {
                rgba.put_pixel(x, y, yellow);
            }
        }
    }
    Some(tauri::image::Image::new_owned(
        rgba.into_raw(),
        width,
        height,
    ))
}
