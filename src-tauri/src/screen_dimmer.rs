//! Software screen dimmer and color warmth overlay across all monitors.
//!
//! Creates one click-through, topmost layered window per display on a dedicated
//! Win32 message-loop thread. Uses `SetLayeredWindowAttributes` + solid GDI
//! fill so dimming and warm tinting cost almost zero CPU/RAM and never flicker.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::hotkeys::{HotkeyId, usable_hotkey};

pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+Win+D";
pub const MIN_BRIGHTNESS: u32 = 10;
pub const MAX_BRIGHTNESS: u32 = 100;
pub const DEFAULT_BRIGHTNESS: u32 = 70;
pub const MIN_TEMPERATURE: u32 = 2000;
pub const MAX_TEMPERATURE: u32 = 6500;
pub const DEFAULT_TEMPERATURE: u32 = 6500;

static SETTINGS: Mutex<Option<ScreenDimmerFile>> = Mutex::new(None);
static THREAD_ID: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MonitorDimSetting {
    pub device_name: String,
    pub brightness: u32,
    pub temperature: u32,
    pub enabled: bool,
}

impl Default for MonitorDimSetting {
    fn default() -> Self {
        Self {
            device_name: String::new(),
            brightness: DEFAULT_BRIGHTNESS,
            temperature: DEFAULT_TEMPERATURE,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenDimmerFile {
    pub enabled: bool,
    pub hotkey_enabled: bool,
    pub hotkey: String,
    pub link_monitors: bool,
    pub master_brightness: u32,
    pub master_temperature: u32,
    pub dim_taskbar: bool,
    pub exclude_from_capture: bool,
    pub monitors: Vec<MonitorDimSetting>,
}

impl Default for ScreenDimmerFile {
    fn default() -> Self {
        Self {
            enabled: false,
            hotkey_enabled: true,
            hotkey: DEFAULT_HOTKEY.into(),
            link_monitors: true,
            master_brightness: DEFAULT_BRIGHTNESS,
            master_temperature: DEFAULT_TEMPERATURE,
            dim_taskbar: true,
            exclude_from_capture: true,
            monitors: Vec::new(),
        }
    }
}

impl ScreenDimmerFile {
    pub fn normalize(&mut self) {
        self.hotkey = usable_hotkey(&self.hotkey).unwrap_or_else(|| DEFAULT_HOTKEY.into());
        self.master_brightness = self.master_brightness.clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS);
        self.master_temperature = self
            .master_temperature
            .clamp(MIN_TEMPERATURE, MAX_TEMPERATURE);
        let mut seen = HashSet::new();
        let mut cleaned = Vec::new();
        for mut item in self.monitors.drain(..) {
            item.device_name = item.device_name.trim().to_string();
            if item.device_name.is_empty() || !seen.insert(item.device_name.to_lowercase()) {
                continue;
            }
            item.brightness = item.brightness.clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS);
            item.temperature = item.temperature.clamp(MIN_TEMPERATURE, MAX_TEMPERATURE);
            cleaned.push(item);
        }
        self.monitors = cleaned;
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimmerMonitor {
    pub device_name: String,
    pub friendly_name: String,
    pub primary: bool,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub brightness: u32,
    pub temperature: u32,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenDimmerState {
    pub settings: ScreenDimmerFile,
    pub monitors: Vec<DimmerMonitor>,
}

/// Computes the overlay `(RGB, alpha)` for a given brightness (`10..=100`) and
/// color temperature (`2000..=6500` K). Returns `None` when no dimming or tint
/// is needed (100% brightness and 6500K).
pub fn compute_overlay_color(brightness: u32, temperature: u32) -> Option<([u8; 3], u8)> {
    let b = brightness.clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS);
    let t = temperature.clamp(MIN_TEMPERATURE, MAX_TEMPERATURE);
    let dim = (100 - b) as f64 / 100.0;
    let warmth = (6500 - t) as f64 / 4500.0;
    if dim <= 0.001 && warmth <= 0.001 {
        return None;
    }
    let a_warm = 0.38 * warmth;
    let a = (1.0 - (1.0 - dim) * (1.0 - a_warm)).min(0.90);
    if a <= 0.001 {
        return None;
    }
    let w = (a_warm * (1.0 - dim)) / a;
    let r = (255.0 * w).round().clamp(0.0, 255.0) as u8;
    let g = (138.0 * w).round().clamp(0.0, 255.0) as u8;
    let bl = (18.0 * w).round().clamp(0.0, 255.0) as u8;
    let alpha = (a * 255.0).round().clamp(1.0, 230.0) as u8;
    Some(([r, g, bl], alpha))
}

#[derive(Clone, Debug)]
struct DisplayBounds {
    device_name: String,
    friendly_name: String,
    primary: bool,
    full: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
}

pub struct ScreenDimmer {
    app: AppHandle,
}

impl ScreenDimmer {
    pub fn start(app: AppHandle) -> Self {
        let this = Self { app };
        this.reload();
        #[cfg(windows)]
        {
            let _ = std::thread::Builder::new()
                .name("screen-dimmer".into())
                .spawn(worker::run);
        }
        this
    }

    pub fn state(&self) -> ScreenDimmerState {
        build_state(settings())
    }

    pub fn save(&self, mut next: ScreenDimmerFile) -> Result<ScreenDimmerState, String> {
        next.hotkey = usable_hotkey(&next.hotkey)
            .ok_or_else(|| "Pick a shortcut that uses Ctrl, Alt, or Win.".to_string())?;
        if next.hotkey_enabled {
            crate::hotkeys::check_free(HotkeyId::ScreenDimmer, &next.hotkey)?;
        }
        let saved = crate::app_settings::save_screen_dimmer(&self.app, next)?;
        apply(saved.clone());
        Ok(build_state(saved))
    }

    pub fn toggle(&self) -> Result<ScreenDimmerState, String> {
        let mut current = settings();
        current.enabled = !current.enabled;
        let saved = crate::app_settings::save_screen_dimmer(&self.app, current)?;
        apply(saved.clone());
        Ok(build_state(saved))
    }

    pub fn reset(&self) -> Result<ScreenDimmerState, String> {
        let mut current = settings();
        current.enabled = false;
        current.master_brightness = MAX_BRIGHTNESS;
        current.master_temperature = MAX_TEMPERATURE;
        for monitor in &mut current.monitors {
            monitor.brightness = MAX_BRIGHTNESS;
            monitor.temperature = MAX_TEMPERATURE;
            monitor.enabled = true;
        }
        let saved = crate::app_settings::save_screen_dimmer(&self.app, current)?;
        apply(saved.clone());
        Ok(build_state(saved))
    }

    pub fn refresh(&self) -> ScreenDimmerState {
        post(worker::APPLY);
        self.state()
    }

    pub fn reload(&self) {
        let mut file = crate::app_settings::load_screen_dimmer(&self.app).unwrap_or_default();
        file.normalize();
        apply(file);
    }
}

pub fn hotkey(app: &AppHandle) {
    use tauri::Manager;
    let Some(dimmer) = app.try_state::<ScreenDimmer>() else {
        return;
    };
    if let Ok(next) = dimmer.toggle() {
        let _ = app.emit("screen-dimmer-changed", next);
    }
}

pub fn shutdown() {
    post(worker::QUIT);
}

fn apply(file: ScreenDimmerFile) {
    crate::hotkeys::publish(HotkeyId::ScreenDimmer, file.hotkey_enabled, &file.hotkey);
    if let Ok(mut slot) = SETTINGS.lock() {
        *slot = Some(file);
    }
    post(worker::APPLY);
}

fn settings() -> ScreenDimmerFile {
    SETTINGS
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default()
}

fn post(message: u32) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
        let thread = THREAD_ID.load(Ordering::SeqCst);
        if thread != 0 {
            unsafe {
                let _ = PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = message;
    }
}

fn build_state(settings: ScreenDimmerFile) -> ScreenDimmerState {
    let displays = enumerate_displays();
    let monitors = displays
        .into_iter()
        .map(|display| {
            let saved = settings
                .monitors
                .iter()
                .find(|m| m.device_name.eq_ignore_ascii_case(&display.device_name));
            let enabled = saved.map(|m| m.enabled).unwrap_or(true);
            let brightness = if settings.link_monitors {
                settings.master_brightness
            } else {
                saved.map(|m| m.brightness).unwrap_or(settings.master_brightness)
            };
            let temperature = if settings.link_monitors {
                settings.master_temperature
            } else {
                saved
                    .map(|m| m.temperature)
                    .unwrap_or(settings.master_temperature)
            };
            DimmerMonitor {
                device_name: display.device_name,
                friendly_name: display.friendly_name,
                primary: display.primary,
                left: display.full.0,
                top: display.full.1,
                width: display.full.2 - display.full.0,
                height: display.full.3 - display.full.1,
                brightness,
                temperature,
                enabled,
            }
        })
        .collect();
    ScreenDimmerState { settings, monitors }
}

#[cfg(not(windows))]
fn enumerate_displays() -> Vec<DisplayBounds> {
    Vec::new()
}

#[cfg(windows)]
fn enumerate_displays() -> Vec<DisplayBounds> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
        MONITORINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    use windows::core::{BOOL, PCWSTR};

    unsafe extern "system" fn enum_proc(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<DisplayBounds>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut _) }
            .as_bool()
        {
            return BOOL(1);
        }
        let end = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..end]);
        let full = info.monitorInfo.rcMonitor;
        let work = info.monitorInfo.rcWork;
        let primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

        let mut friendly_name = String::new();
        let wide: Vec<u16> = info.szDevice[..end].iter().copied().chain(Some(0)).collect();
        let mut dev = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if unsafe { EnumDisplayDevicesW(PCWSTR(wide.as_ptr()), 0, &mut dev, 0) }.as_bool() {
            let fend = dev
                .DeviceString
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(dev.DeviceString.len());
            let name = String::from_utf16_lossy(&dev.DeviceString[..fend])
                .trim()
                .to_string();
            if !name.is_empty() && name != "Generic PnP Monitor" {
                friendly_name = name;
            }
        }
        if friendly_name.is_empty() {
            let index = list.len() + 1;
            friendly_name = if primary {
                format!("Display {index} (Primary)")
            } else {
                format!("Display {index}")
            };
        }

        list.push(DisplayBounds {
            device_name,
            friendly_name,
            primary,
            full: (full.left, full.top, full.right, full.bottom),
            work: (work.left, work.top, work.right, work.bottom),
        });
        BOOL(1)
    }

    let mut displays: Vec<DisplayBounds> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut displays as *mut Vec<DisplayBounds> as isize),
        );
    }
    displays.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then_with(|| a.full.0.cmp(&b.full.0))
            .then_with(|| a.full.1.cmp(&b.full.1))
    });
    displays
}

#[cfg(windows)]
mod worker {
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering;

    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
        PAINTSTRUCT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        HWND_TOPMOST, KillTimer, LWA_ALPHA, MSG, PostQuitMessage, RegisterClassW, SW_HIDE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
        SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage,
        WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_APP, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_PAINT,
        WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::{PCWSTR, w};

    use super::{compute_overlay_color, enumerate_displays, settings};

    pub const APPLY: u32 = WM_APP + 61;
    pub const QUIT: u32 = WM_APP + 62;
    const TOPMOST_TIMER: usize = 1;
    const TOPMOST_MS: u32 = 1500;
    const CLASS_NAME: PCWSTR = w!("CeDesktopToolsDimmer");

    struct OverlayWindow {
        hwnd: HWND,
        visible: bool,
    }

    thread_local! {
        static WINDOWS: RefCell<HashMap<String, OverlayWindow>> = RefCell::new(HashMap::new());
        static COLORS: RefCell<HashMap<isize, [u8; 3]>> = RefCell::new(HashMap::new());
        static ANCHOR_HWND: RefCell<Option<HWND>> = const { RefCell::new(None) };
        static TIMER_ON: RefCell<bool> = const { RefCell::new(false) };
    }

    pub fn run() {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let class = WNDCLASSW {
                lpfnWndProc: Some(dimmer_proc),
                hInstance: instance.into(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            RegisterClassW(&class);

            // Hidden anchor window to reliably receive WM_DISPLAYCHANGE and timers.
            if let Ok(anchor) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            ) {
                ANCHOR_HWND.with(|slot| *slot.borrow_mut() = Some(anchor));
            }

            super::THREAD_ID.store(
                windows::Win32::System::Threading::GetCurrentThreadId(),
                Ordering::SeqCst,
            );
            apply_all();

            let mut message = MSG::default();
            loop {
                let status = GetMessageW(&mut message, None, 0, 0);
                if status.0 == 0 || status.0 == -1 {
                    break;
                }
                match message.message {
                    APPLY => apply_all(),
                    QUIT => {
                        destroy_all();
                        PostQuitMessage(0);
                    }
                    _ => {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
            destroy_all();
        }
    }

    fn sync_timer(active: bool) {
        ANCHOR_HWND.with(|slot| {
            let Some(anchor) = *slot.borrow() else {
                return;
            };
            TIMER_ON.with(|timer| {
                let mut on = timer.borrow_mut();
                if active && !*on {
                    unsafe {
                        SetTimer(Some(anchor), TOPMOST_TIMER, TOPMOST_MS, None);
                    }
                    *on = true;
                } else if !active && *on {
                    unsafe {
                        let _ = KillTimer(Some(anchor), TOPMOST_TIMER);
                    }
                    *on = false;
                }
            });
        });
    }

    fn apply_all() {
        let current = settings();
        let displays = enumerate_displays();
        let active_devices: HashSet<String> = displays
            .iter()
            .map(|d| d.device_name.to_lowercase())
            .collect();

        WINDOWS.with(|windows_slot| {
            let mut map = windows_slot.borrow_mut();
            let stale: Vec<String> = map
                .keys()
                .filter(|key| !active_devices.contains(&key.to_lowercase()))
                .cloned()
                .collect();
            for key in stale {
                if let Some(win) = map.remove(&key) {
                    COLORS.with(|colors| colors.borrow_mut().remove(&(win.hwnd.0 as isize)));
                    unsafe {
                        let _ = DestroyWindow(win.hwnd);
                    }
                }
            }

            let mut any_visible = false;
            for display in &displays {
                let saved = current
                    .monitors
                    .iter()
                    .find(|m| m.device_name.eq_ignore_ascii_case(&display.device_name));
                let monitor_enabled = saved.map(|m| m.enabled).unwrap_or(true);
                let brightness = if current.link_monitors {
                    current.master_brightness
                } else {
                    saved
                        .map(|m| m.brightness)
                        .unwrap_or(current.master_brightness)
                };
                let temperature = if current.link_monitors {
                    current.master_temperature
                } else {
                    saved
                        .map(|m| m.temperature)
                        .unwrap_or(current.master_temperature)
                };

                let overlay_color = if current.enabled && monitor_enabled {
                    compute_overlay_color(brightness, temperature)
                } else {
                    None
                };

                let key = display.device_name.to_lowercase();
                if let Some((rgb, alpha)) = overlay_color {
                    any_visible = true;
                    let entry = map.entry(key).or_insert_with(|| OverlayWindow {
                        hwnd: create_overlay_window(),
                        visible: false,
                    });
                    if entry.hwnd.0.is_null() {
                        continue;
                    }
                    let (left, top, right, bottom) = if current.dim_taskbar {
                        display.full
                    } else {
                        display.work
                    };
                    let width = (right - left).max(1);
                    let height = (bottom - top).max(1);

                    COLORS.with(|colors| {
                        colors.borrow_mut().insert(entry.hwnd.0 as isize, rgb);
                    });
                    unsafe {
                        let _ = SetLayeredWindowAttributes(
                            entry.hwnd,
                            COLORREF(0),
                            alpha,
                            LWA_ALPHA,
                        );
                        let affinity = if current.exclude_from_capture {
                            WDA_EXCLUDEFROMCAPTURE
                        } else {
                            WDA_NONE
                        };
                        let _ = SetWindowDisplayAffinity(entry.hwnd, affinity);
                        let _ = SetWindowPos(
                            entry.hwnd,
                            Some(HWND_TOPMOST),
                            left,
                            top,
                            width,
                            height,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        let _ = InvalidateRect(Some(entry.hwnd), None, false);
                    }
                    entry.visible = true;
                } else if let Some(entry) = map.get_mut(&key) {
                    if entry.visible && !entry.hwnd.0.is_null() {
                        unsafe {
                            let _ = ShowWindow(entry.hwnd, SW_HIDE);
                        }
                        entry.visible = false;
                    }
                }
            }
            sync_timer(current.enabled && any_visible);
        });
    }

    fn restack_topmost() {
        WINDOWS.with(|windows_slot| {
            for win in windows_slot.borrow().values() {
                if win.visible && !win.hwnd.0.is_null() {
                    unsafe {
                        let _ = SetWindowPos(
                            win.hwnd,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        });
    }

    fn destroy_all() {
        sync_timer(false);
        WINDOWS.with(|windows_slot| {
            for (_, win) in windows_slot.borrow_mut().drain() {
                if !win.hwnd.0.is_null() {
                    unsafe {
                        let _ = DestroyWindow(win.hwnd);
                    }
                }
            }
        });
        COLORS.with(|colors| colors.borrow_mut().clear());
        ANCHOR_HWND.with(|slot| {
            if let Some(anchor) = slot.borrow_mut().take() {
                unsafe {
                    let _ = DestroyWindow(anchor);
                }
            }
        });
    }

    fn create_overlay_window() -> HWND {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                CLASS_NAME,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .unwrap_or_default()
        }
    }

    unsafe extern "system" fn dimmer_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let rgb = COLORS.with(|colors| {
                    colors
                        .borrow()
                        .get(&(hwnd.0 as isize))
                        .copied()
                        .unwrap_or([0, 0, 0])
                });
                let color = COLORREF(
                    u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16),
                );
                unsafe {
                    let dc = BeginPaint(hwnd, &mut paint);
                    let brush = CreateSolidBrush(color);
                    let rect = RECT {
                        left: paint.rcPaint.left,
                        top: paint.rcPaint.top,
                        right: paint.rcPaint.right,
                        bottom: paint.rcPaint.bottom,
                    };
                    FillRect(dc, &rect, brush);
                    let _ = DeleteObject(brush.into());
                    let _ = EndPaint(hwnd, &paint);
                }
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                apply_all();
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TOPMOST_TIMER {
                    restack_topmost();
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_HOTKEY, MAX_BRIGHTNESS, MAX_TEMPERATURE, MIN_BRIGHTNESS, MIN_TEMPERATURE,
        MonitorDimSetting, ScreenDimmerFile, compute_overlay_color,
    };

    #[test]
    fn overlay_color_is_none_at_full_brightness_and_neutral_temp() {
        assert_eq!(compute_overlay_color(100, 6500), None);
    }

    #[test]
    fn overlay_color_caps_alpha_at_90_percent_and_tints_warm() {
        let (rgb_dark, alpha_dark) = compute_overlay_color(10, 6500).unwrap();
        assert_eq!(rgb_dark, [0, 0, 0]);
        assert_eq!(alpha_dark, 230);

        let (rgb_warm, alpha_warm) = compute_overlay_color(100, 2000).unwrap();
        assert!(rgb_warm[0] > rgb_warm[1] && rgb_warm[1] > rgb_warm[2]);
        assert!(alpha_warm > 0 && alpha_warm < 230);
    }

    #[test]
    fn settings_normalize_clamps_values_and_deduplicates_monitors() {
        let mut file = ScreenDimmerFile {
            enabled: true,
            hotkey_enabled: true,
            hotkey: "invalid".into(),
            link_monitors: false,
            master_brightness: 0,
            master_temperature: 9999,
            dim_taskbar: true,
            exclude_from_capture: true,
            monitors: vec![
                MonitorDimSetting {
                    device_name: "  \\\\.\\DISPLAY1  ".into(),
                    brightness: 200,
                    temperature: 1000,
                    enabled: true,
                },
                MonitorDimSetting {
                    device_name: "\\\\.\\display1".into(),
                    brightness: 50,
                    temperature: 4000,
                    enabled: false,
                },
                MonitorDimSetting {
                    device_name: " ".into(),
                    brightness: 50,
                    temperature: 4000,
                    enabled: true,
                },
            ],
        };
        file.normalize();
        assert_eq!(file.hotkey, DEFAULT_HOTKEY);
        assert_eq!(file.master_brightness, MIN_BRIGHTNESS);
        assert_eq!(file.master_temperature, MAX_TEMPERATURE);
        assert_eq!(file.monitors.len(), 1);
        assert_eq!(file.monitors[0].device_name, "\\\\.\\DISPLAY1");
        assert_eq!(file.monitors[0].brightness, MAX_BRIGHTNESS);
        assert_eq!(file.monitors[0].temperature, MIN_TEMPERATURE);
    }
}
