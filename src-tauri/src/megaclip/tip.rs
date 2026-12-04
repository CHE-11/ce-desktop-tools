//! A small tooltip beside the cursor. It never takes focus and clicks pass through it.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, DIB_RGB_COLORS,
    DT_CALCRECT, DT_EXPANDTABS, DT_LEFT, DT_NOPREFIX, DT_WORDBREAK, DeleteDC, DeleteObject,
    DrawTextW, GdiFlush, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, HTTRANSPARENT, HWND_TOPMOST, NONCLIENTMETRICSW,
    RegisterClassW, SPI_GETNONCLIENTMETRICS, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetWindowPos, ShowWindow, SystemParametersInfoW, ULW_ALPHA,
    UpdateLayeredWindow, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_sys::w;

const BACKGROUND: u32 = 0x18_18_1B;
const BORDER: u32 = 0x52_52_5B;
/// COLORREF is 0x00BBGGRR.
const TEXT: u32 = 0x00_F5_F4_F4;
const MAX_WIDTH: f32 = 420.0;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

fn window() -> HWND {
    let existing = WINDOW.get();
    if !existing.is_null() {
        return existing;
    }
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("CeDesktopToolsMegaClipTip");
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(tip_proc),
            hInstance: instance,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        RegisterClassW(&window_class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        WINDOW.set(hwnd);
        hwnd
    }
}

unsafe extern "system" fn tip_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCHITTEST {
        return HTTRANSPARENT as LRESULT;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

pub fn hide() {
    let hwnd = WINDOW.get();
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn show(text: &str) {
    let hwnd = window();
    if hwnd.is_null() || text.is_empty() {
        return;
    }
    unsafe {
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) < 0 {
            dpi = GetDpiForSystem();
        }
        let scale = dpi.max(96) as f32 / 96.0;
        let px = |value: f32| (value * scale).round() as i32;

        let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
        metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        let mut font_info = if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&mut metrics as *mut NONCLIENTMETRICSW).cast(),
            0,
        ) != 0
        {
            metrics.lfStatusFont
        } else {
            std::mem::zeroed()
        };
        let system = GetDpiForSystem().max(96) as f32;
        font_info.lfHeight = if font_info.lfHeight == 0 {
            -px(12.0)
        } else {
            (font_info.lfHeight as f32 * dpi.max(96) as f32 / system).round() as i32
        };
        font_info.lfQuality = ANTIALIASED_QUALITY;
        let font = CreateFontIndirectW(&font_info);
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            DeleteObject(font);
            return;
        }
        let old_font = SelectObject(dc, font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let format = DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS;
        let mut measure = RECT {
            left: 0,
            top: 0,
            right: px(MAX_WIDTH),
            bottom: 0,
        };
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut measure,
            format | DT_CALCRECT,
        );
        let pad_x = px(8.0);
        let pad_y = px(5.0);
        let width = (measure.right + pad_x * 2).max(1);
        let height = (measure.bottom + pad_y * 2).max(1);

        let mut bitmap_info: BITMAPINFO = std::mem::zeroed();
        bitmap_info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            SelectObject(dc, old_font);
            DeleteObject(font);
            DeleteDC(dc);
            return;
        }
        let old_bitmap = SelectObject(dc, bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        pixels.fill(BACKGROUND);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, TEXT);
        let mut area = RECT {
            left: pad_x,
            top: pad_y,
            right: width - pad_x,
            bottom: height - pad_y,
        };
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut area, format);
        GdiFlush();
        finish_pixels(pixels, width, height, px(4.0) as f32);

        let mut x = cursor.x + px(16.0);
        let mut y = cursor.y + px(20.0);
        let work = info.rcWork;
        if x + width > work.right {
            x = work.right - width;
        }
        if y + height > work.bottom {
            y = cursor.y - height - px(4.0);
        }
        x = x.max(work.left);
        y = y.max(work.top);
        let destination = POINT { x, y };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            std::ptr::null_mut(),
            &destination,
            &size,
            dc,
            &source,
            0,
            &blend,
            ULW_ALPHA,
        );
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        SelectObject(dc, old_bitmap);
        SelectObject(dc, old_font);
        DeleteObject(bitmap);
        DeleteObject(font);
        DeleteDC(dc);
    }
}

/// GDI leaves alpha at zero. Make the box opaque, draw its border, and cut rounded corners.
fn finish_pixels(pixels: &mut [u32], width: i32, height: i32, radius: f32) {
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (radius - fx).max(fx - (width as f32 - radius)).max(0.0);
            let dy = (radius - fy).max(fy - (height as f32 - radius)).max(0.0);
            let corner = dx > 0.0 && dy > 0.0;
            let distance = (dx * dx + dy * dy).sqrt();
            if corner && distance > radius {
                pixels[index] = 0;
                continue;
            }
            let edge = x == 0
                || y == 0
                || x == width - 1
                || y == height - 1
                || (corner && distance > radius - 1.0);
            let color = if edge {
                BORDER
            } else {
                pixels[index] & 0x00FF_FFFF
            };
            pixels[index] = color | 0xFF00_0000;
        }
    }
}
