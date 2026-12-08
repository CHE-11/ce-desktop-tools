//! The floating controls for a steps recording: one always-on-top window at the top of the
//! screen the pointer is on. It is left out of screen capture, so screenshots never show it.

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};

pub const CONTROLS: &str = "steps-controls";

fn logical_size(mode: &str) -> (f64, f64) {
    match mode {
        "comment" => (440.0, 156.0),
        "hidden" => (176.0, 48.0),
        _ => (440.0, 56.0),
    }
}

pub fn open(app: &AppHandle) -> Result<(), String> {
    close(app);
    let window = crate::dev_webview(
        tauri::WebviewWindowBuilder::new(app, CONTROLS, WebviewUrl::App("index.html".into()))
            .title("Recorder - Steps")
            .inner_size(440.0, 56.0)
            .decorations(false)
            .shadow(false)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(false)
            .always_on_top(true)
            .transparent(true)
            .disable_drag_drop_handler()
            .initialization_script("window.__STEPS_CONTROLS__ = true"),
        CONTROLS,
    )
    .build()
    .map_err(|error| error.to_string())?;
    exclude(&window);
    place(&window, "pill");
    let _ = window.show();
    exclude(&window);
    Ok(())
}

pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CONTROLS) {
        let _ = window.destroy();
    }
}

/// Grows the bar to hold the comment box, keeping its top edge where it is.
pub fn set_mode(app: &AppHandle, mode: &str) -> Result<(), String> {
    let Some(window) = app.get_webview_window(CONTROLS) else {
        return Ok(());
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let (logical_w, logical_h) = logical_size(mode);
    let width = (logical_w * scale).round().max(1.0) as u32;
    let height = (logical_h * scale).round().max(1.0) as u32;
    let outer = window.outer_position().map_err(|error| error.to_string())?;
    let outer_size = window.outer_size().map_err(|error| error.to_string())?;
    let x = outer.x + (outer_size.width as i32 - width as i32) / 2;
    let _ = window.set_position(PhysicalPosition::new(x, outer.y));
    let _ = window.set_size(PhysicalSize::new(width, height));
    if mode == "comment" {
        crate::force_foreground(&window);
        let _ = window.set_focus();
    }
    Ok(())
}

fn place(window: &WebviewWindow, mode: &str) {
    let (x, y) = crate::screen_capture::cursor();
    let work = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        info.rcWork
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let (logical_w, logical_h) = logical_size(mode);
    let width = (logical_w * scale).round() as i32;
    let height = (logical_h * scale).round() as i32;
    let left = work.left + ((work.right - work.left) - width) / 2;
    let top = work.top + (12.0 * scale).round() as i32;
    let _ = window.set_position(PhysicalPosition::new(left, top));
    let _ = window.set_size(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
}

fn exclude(window: &WebviewWindow) {
    let Ok(raw) = window.hwnd() else {
        return;
    };
    unsafe {
        let _ = SetWindowDisplayAffinity(HWND(raw.0), WDA_EXCLUDEFROMCAPTURE);
    }
}
