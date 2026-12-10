use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

const MAX_FILES: usize = 2_000;
const MAX_BYTES: u64 = 500 * 1024 * 1024;
const MAX_DEPTH: usize = 40;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileToolsEntry {
    pub path: String,
    pub name: String,
    pub relative_path: String,
}

/// The File Tools page lives in a cross-origin iframe. On Windows, Tauri's drop
/// target takes the files before that page can see them, and a paste from
/// Explorer does not show up on the page clipboard. This script runs inside the
/// page and accepts the files from the shell.
pub fn install(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    install_bridge(window);
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
fn install_bridge(window: &tauri::WebviewWindow) {
    let installed = window.with_webview(|webview| unsafe {
        use webview2_com::{AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoTaskMemPWSTR};

        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let script = CoTaskMemPWSTR::from(include_str!("file_tools_bridge.js"));
        let handler =
            AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
        if let Err(error) =
            core.AddScriptToExecuteOnDocumentCreated(*script.as_ref().as_pcwstr(), &handler)
        {
            eprintln!("ce-desktop-tools file drop bridge did not install: {error}");
        }
    });
    if let Err(error) = installed {
        eprintln!("ce-desktop-tools file drop bridge did not install: {error}");
    }
}

pub fn expand(paths: Vec<String>) -> Result<Vec<FileToolsEntry>, String> {
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut seen = HashSet::new();
    for raw in paths {
        let path = PathBuf::from(raw.trim());
        if path.as_os_str().is_empty() {
            continue;
        }
        walk(&path, None, 0, &mut out, &mut total, &mut seen)?;
    }
    if out.is_empty() {
        return Err("No files were found in that drop.".into());
    }
    Ok(out)
}

fn walk(
    path: &Path,
    relative: Option<String>,
    depth: usize,
    out: &mut Vec<FileToolsEntry>,
    total: &mut u64,
    seen: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("That folder is nested too deeply.".into());
    }
    if !seen.insert(identity(path)) {
        return Ok(());
    }
    let meta = std::fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if meta.is_dir() {
        let prefix = relative.unwrap_or_else(|| file_name(path));
        let children =
            std::fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
        for child in children {
            let child = child.map_err(|error| format!("{}: {error}", path.display()))?;
            let child_path = child.path();
            let relative_path = format!("{prefix}/{}", file_name(&child_path));
            walk(
                &child_path,
                Some(relative_path),
                depth + 1,
                out,
                total,
                seen,
            )?;
        }
        return Ok(());
    }
    if !meta.is_file() {
        return Ok(());
    }
    let name = file_name(path);
    let relative_path = relative.unwrap_or_else(|| name.clone());
    *total += meta.len();
    if out.len() >= MAX_FILES {
        return Err("Choose 2,000 files or fewer.".into());
    }
    if *total > MAX_BYTES {
        return Err("These files are larger than 500 MB.".into());
    }
    out.push(FileToolsEntry {
        path: path.to_string_lossy().into_owned(),
        name,
        relative_path,
    });
    Ok(())
}

pub fn read(path: String) -> Result<Vec<u8>, String> {
    let path = PathBuf::from(path.trim());
    if path.as_os_str().is_empty() {
        return Err("There is no file to open.".into());
    }
    let meta = std::fs::metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file.", path.display()));
    }
    if meta.len() > MAX_BYTES {
        return Err("These files are larger than 500 MB.".into());
    }
    std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn identity(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "files".to_string())
}

/// Files copied from Explorer. An empty list means the clipboard has no file drop.
#[cfg(windows)]
pub fn clipboard_paths() -> Result<Vec<String>, String> {
    use clipboard_win::Getter;

    let _gate = crate::clipboard::clipboard_gate();
    let _clip = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|_| "Couldn't read the clipboard.".to_string())?;
    if !clipboard_win::is_format_avail(clipboard_win::formats::CF_HDROP) {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    clipboard_win::formats::FileList
        .read_clipboard(&mut paths)
        .map_err(|_| "Couldn't read the copied files.".to_string())?;
    Ok(paths)
}

#[cfg(not(windows))]
pub fn clipboard_paths() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// A copied image, as PNG bytes. Empty when the clipboard has no image.
#[cfg(windows)]
pub fn clipboard_png() -> Result<Vec<u8>, String> {
    let copied = {
        let _gate = crate::clipboard::clipboard_gate();
        let _clip = clipboard_win::Clipboard::new_attempts(10)
            .map_err(|_| "Couldn't read the clipboard.".to_string())?;
        read_clipboard_image()
    }?;
    match copied {
        ClipboardImage::None => Ok(Vec::new()),
        ClipboardImage::Png(bytes) => Ok(bytes),
        ClipboardImage::Dib(bytes) => dib_to_png(&bytes),
    }
}

#[cfg(not(windows))]
pub fn clipboard_png() -> Result<Vec<u8>, String> {
    Ok(Vec::new())
}

#[cfg(windows)]
enum ClipboardImage {
    None,
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

#[cfg(windows)]
fn read_clipboard_image() -> Result<ClipboardImage, String> {
    use windows::Win32::System::DataExchange::{
        IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };
    use windows::core::w;

    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;

    unsafe {
        let png_format = RegisterClipboardFormatW(w!("PNG"));
        if png_format != 0 && IsClipboardFormatAvailable(png_format).is_ok() {
            if let Some(bytes) = read_open_format(png_format)? {
                if let Some(png) = trim_png(&bytes) {
                    return Ok(ClipboardImage::Png(png.to_vec()));
                }
            }
        }
        for format in [CF_DIBV5, CF_DIB] {
            if IsClipboardFormatAvailable(format).is_err() {
                continue;
            }
            if let Some(bytes) = read_open_format(format)? {
                return Ok(ClipboardImage::Dib(bytes));
            }
        }
        Ok(ClipboardImage::None)
    }
}

#[cfg(windows)]
unsafe fn read_open_format(format: u32) -> Result<Option<Vec<u8>>, String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        let handle = match GetClipboardData(format) {
            Ok(handle) => handle,
            Err(_) => return Ok(None),
        };
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        if size == 0 {
            return Ok(None);
        }
        if size > MAX_BYTES as usize {
            return Err("These files are larger than 500 MB.".into());
        }
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return Err("Couldn't read the clipboard.".into());
        }
        let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), size).to_vec();
        let _ = GlobalUnlock(global);
        Ok(Some(bytes))
    }
}

fn trim_png(bytes: &[u8]) -> Option<&[u8]> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < SIGNATURE.len() + 12 || !bytes.starts_with(SIGNATURE) {
        return None;
    }
    let mut offset = SIGNATURE.len();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().ok()?) as usize;
        let kind = bytes.get(offset + 4..offset + 8)?;
        let next = offset.checked_add(12)?.checked_add(length)?;
        if next > bytes.len() {
            return None;
        }
        if kind == b"IEND" {
            return Some(&bytes[..next]);
        }
        offset = next;
    }
    None
}

#[cfg(windows)]
fn dib_to_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let rgba = dib_rgba(bytes).ok_or_else(|| "Couldn't read the copied image.".to_string())?;
    let mut png = Vec::new();
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &rgba.pixels,
            rgba.width,
            rgba.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "Couldn't read the copied image.".to_string())?;
    Ok(png)
}

#[cfg(windows)]
struct RgbaImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

#[cfg(windows)]
fn dib_rgba(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    if header_size < 40 || bytes.len() < header_size as usize {
        return None;
    }
    let width = i32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height_raw = i32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let planes = u16::from_le_bytes(bytes[12..14].try_into().ok()?);
    let bit_count = u16::from_le_bytes(bytes[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    let colors_used = u32::from_le_bytes(bytes[32..36].try_into().ok()?);
    if planes != 1 || width <= 0 || height_raw == 0 || (bit_count != 24 && bit_count != 32) {
        return None;
    }
    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    if compression != BI_RGB && compression != BI_BITFIELDS {
        return None;
    }
    let top_down = height_raw < 0;
    let width = width as u32;
    let height = height_raw.unsigned_abs();
    if width > 20_000 || height > 20_000 {
        return None;
    }
    let pixel_bytes = (width as u64) * (height as u64) * 4;
    if pixel_bytes > MAX_BYTES {
        return None;
    }
    let (masks, pixel_offset) = dib_masks(bytes, header_size, bit_count, compression, colors_used)?;
    let stride = ((width as usize * bit_count as usize + 31) / 32) * 4;
    let pixels_end = pixel_offset.checked_add(stride.checked_mul(height as usize)?)?;
    if pixels_end > bytes.len() {
        return None;
    }
    let mut pixels = vec![0u8; pixel_bytes as usize];
    let mut any_alpha = false;
    for row in 0..height as usize {
        let source_row = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        let row_start = pixel_offset + source_row * stride;
        for column in 0..width as usize {
            let index = (row * width as usize + column) * 4;
            let (red, green, blue, alpha) = if bit_count == 24 {
                let pixel = row_start + column * 3;
                (bytes[pixel + 2], bytes[pixel + 1], bytes[pixel], 255)
            } else {
                let pixel = row_start + column * 4;
                let packed = u32::from_le_bytes(bytes[pixel..pixel + 4].try_into().ok()?);
                (
                    mask_channel(packed, masks[0]),
                    mask_channel(packed, masks[1]),
                    mask_channel(packed, masks[2]),
                    mask_channel(packed, masks[3]),
                )
            };
            any_alpha |= alpha != 0;
            pixels[index] = red;
            pixels[index + 1] = green;
            pixels[index + 2] = blue;
            pixels[index + 3] = alpha;
        }
    }
    if bit_count == 32 && !any_alpha {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
    Some(RgbaImage {
        width,
        height,
        pixels,
    })
}

#[cfg(windows)]
fn dib_masks(
    bytes: &[u8],
    header_size: u32,
    bit_count: u16,
    compression: u32,
    colors_used: u32,
) -> Option<([u32; 4], usize)> {
    const BI_BITFIELDS: u32 = 3;
    let mut offset = header_size as usize;
    if bit_count <= 8 {
        let colors = if colors_used == 0 {
            1usize << bit_count
        } else {
            colors_used as usize
        };
        offset = offset.checked_add(colors * 4)?;
    }
    let masks = if bit_count == 24 {
        [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]
    } else if compression == BI_BITFIELDS && header_size == 40 {
        if bytes.len() < offset + 12 {
            return None;
        }
        let red = u32::from_le_bytes(bytes[offset..offset + 4].try_into().ok()?);
        let green = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?);
        let blue = u32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().ok()?);
        offset += 12;
        [red, green, blue, 0xFF00_0000]
    } else if compression == BI_BITFIELDS && header_size >= 108 {
        let red = u32::from_le_bytes(bytes[40..44].try_into().ok()?);
        let green = u32::from_le_bytes(bytes[44..48].try_into().ok()?);
        let blue = u32::from_le_bytes(bytes[48..52].try_into().ok()?);
        let alpha = u32::from_le_bytes(bytes[52..56].try_into().ok()?);
        [red, green, blue, alpha]
    } else if bit_count == 32 {
        [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000]
    } else {
        return None;
    };
    Some((masks, offset))
}

#[cfg(windows)]
fn mask_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 255;
    }
    let shift = mask.trailing_zeros();
    let bits = (mask >> shift).count_ones();
    if bits == 0 {
        return 255;
    }
    let value = (pixel >> shift) & ((1u32 << bits) - 1);
    if bits >= 8 {
        (value >> (bits - 8)) as u8
    } else {
        (value * 255 / ((1u32 << bits) - 1)) as u8
    }
}

#[cfg(windows)]
#[cfg(test)]
mod tests {
    use super::{dib_to_png, trim_png};

    #[test]
    fn png_trim_drops_bytes_after_iend() {
        let png = dib_to_png(&sample_dib()).unwrap();
        let mut padded = png.clone();
        padded.extend_from_slice(&[1, 2, 3, 4]);
        assert_eq!(trim_png(&padded), Some(png.as_slice()));
    }

    #[test]
    fn dib_rows_come_out_top_down_and_opaque() {
        let png = dib_to_png(&sample_dib()).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (1, 2));
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(image.get_pixel(0, 1).0, [255, 0, 0, 255]);
    }

    #[test]
    fn zero_alpha_bitmap_stays_visible() {
        let mut bytes = vec![0u8; 44];
        bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&1i32.to_le_bytes());
        bytes[8..12].copy_from_slice(&1i32.to_le_bytes());
        bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
        bytes[40..44].copy_from_slice(&[0, 0, 255, 0]);
        let png = dib_to_png(&bytes).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }

    fn sample_dib() -> Vec<u8> {
        let mut bytes = vec![0u8; 40 + 8];
        bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&1i32.to_le_bytes());
        bytes[8..12].copy_from_slice(&2i32.to_le_bytes());
        bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&24u16.to_le_bytes());
        bytes[40..43].copy_from_slice(&[0, 0, 255]);
        bytes[44..47].copy_from_slice(&[255, 0, 0]);
        bytes
    }
}
