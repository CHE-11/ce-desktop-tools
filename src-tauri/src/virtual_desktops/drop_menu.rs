//! The menu of desktops that opens while a window is dragged to a spot on the screen edge.
//!
//! Windows reports when any window starts and stops moving. In between, this thread reads the
//! pointer on a timer: the window being dragged has the mouse, so no other window hears from it.
//! Dropping on a tile puts the window back where it was picked up, then sends it to that desktop.

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_VISIBLE, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmSetWindowAttribute, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, HDC, InvalidateRect,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSORINFO, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, EnumWindows, GA_ROOT, GWL_EXSTYLE,
    GetAncestor, GetCursorInfo, GetMessageW, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
    IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IsIconic, IsWindow, IsWindowVisible,
    IsZoomed, KillTimer, LoadCursorW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
    RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetTimer, SetWindowPlacement,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOWPLACEMENT, WINEVENT_OUTOFCONTEXT, WM_APP,
    WM_ERASEBKGND, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, w};

use super::VirtualDesktopsFile;
use super::shell::{Com, Desktop, Target};
use crate::overlay::{colorref, fill};
use crate::screen_capture::{Monitor, Rect, Surface, cursor, monitor_at, rect_of};

const CLASS_NAME: PCWSTR = w!("CeDesktopToolsDropMenu");
/// Held while the menu is open. A second running copy of the app would open its own menu on top
/// and act on the same drop.
const MENU_LOCK: PCWSTR = w!("Local\\CeDesktopToolsDropMenu");

const SYNC: u32 = WM_APP + 62;
const MOVE_STARTED: u32 = WM_APP + 63;
const MOVE_ENDED: u32 = WM_APP + 64;
const TICK_MS: u32 = 15;
/// Long enough that crossing the edge on the way to another monitor opens nothing.
const OPEN_MS: u64 = 200;
const CLOSE_MS: u64 = 400;
/// A window that closes while it is dragged never reports the end.
const LOST_END: Duration = Duration::from_secs(2);

// Sizes at 100% scaling.
/// How far the spot reaches in from the edge. The tiles start right after it, so letting go at
/// the very edge still snaps the window the way Windows does.
const SPOT_DEPTH: i32 = 24;
const INSET: i32 = 14;
const PAD: i32 = SPOT_DEPTH - INSET;
const GAP: i32 = 8;
const TILE_WIDTH: i32 = 196;
const TILE_MARGIN: i32 = 7;
const LABEL: i32 = 24;
const MAX_PREVIEW: i32 = 150;
const MIN_PREVIEW: i32 = 20;

const PANEL_COLOR: [u8; 3] = [24, 24, 27];
const TILE_COLOR: [u8; 3] = [39, 39, 42];
const HOVER_COLOR: [u8; 3] = [12, 74, 110];
const HOVER_BORDER: [u8; 3] = [56, 189, 248];
const PREVIEW_COLOR: [u8; 3] = [9, 9, 11];
const TEXT_COLOR: [u8; 3] = [244, 244, 245];
const DIM_COLOR: [u8; 3] = [161, 161, 170];

static THREAD: AtomicU32 = AtomicU32::new(0);
static PLACE: Mutex<Option<Place>> = Mutex::new(None);

thread_local! {
    /// The finished picture of the open menu. Kept apart from the rest, because Windows can ask
    /// for a repaint in the middle of any other call.
    static BACK: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Where the user wants the menu: an edge, and percent along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    edge: Edge,
    position: i32,
}

pub fn spawn() {
    let _ = std::thread::Builder::new()
        .name("virtual-desktops-drop".into())
        .spawn(run);
}

pub fn set(file: &VirtualDesktopsFile) {
    if let Ok(mut place) = PLACE.lock() {
        *place = place_of(file);
    }
    // Before the thread is ready there is no one to tell. It reads the value when it starts.
    let thread = THREAD.load(Ordering::SeqCst);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, SYNC, WPARAM(0), LPARAM(0));
        }
    }
}

fn place_of(file: &VirtualDesktopsFile) -> Option<Place> {
    (file.enabled && file.drag_menu).then(|| Place {
        edge: match file.drag_edge.as_str() {
            "top" => Edge::Top,
            "bottom" => Edge::Bottom,
            "left" => Edge::Left,
            _ => Edge::Right,
        },
        position: file.drag_position.min(100) as i32,
    })
}

fn run() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _com = Com::enter();
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(menu_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        // Posted messages are lost until the thread has a queue.
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        // Read after the thread id is public, so a change is seen here or posted.
        let mut watcher = Watcher::default();
        watcher.sync();
        loop {
            let status = GetMessageW(&mut message, None, 0, 0);
            if status.0 == 0 || status.0 == -1 {
                break;
            }
            if !message.hwnd.0.is_null() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
                continue;
            }
            let window = HWND(message.wParam.0 as *mut _);
            match message.message {
                SYNC => watcher.sync(),
                MOVE_STARTED => watcher.begin(window),
                MOVE_ENDED => watcher.end(window),
                WM_TIMER => watcher.tick(),
                _ => {}
            }
        }
        THREAD.store(0, Ordering::SeqCst);
    }
}

/// Only passes the event on, so the drag is never handled from inside another call.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let message = match event {
        EVENT_SYSTEM_MOVESIZESTART => MOVE_STARTED,
        EVENT_SYSTEM_MOVESIZEEND => MOVE_ENDED,
        _ => return,
    };
    unsafe {
        let _ = PostThreadMessageW(
            GetCurrentThreadId(),
            message,
            WPARAM(window.0 as usize),
            LPARAM(0),
        );
    }
}

#[derive(Default)]
struct Watcher {
    place: Option<Place>,
    hook: Option<HWINEVENTHOOK>,
    drag: Option<Drag>,
}

impl Watcher {
    fn sync(&mut self) {
        let place = PLACE.lock().map(|place| *place).unwrap_or(None);
        if place != self.place {
            self.drag = None;
            self.place = place;
        }
        if place.is_some() && self.hook.is_none() {
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_MOVESIZESTART,
                    EVENT_SYSTEM_MOVESIZEEND,
                    None,
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if hook.is_invalid() {
                eprintln!("ce-desktop-tools could not watch for dragged windows");
            } else {
                self.hook = Some(hook);
            }
        } else if place.is_none()
            && let Some(hook) = self.hook.take()
        {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
    }

    fn begin(&mut self, window: HWND) {
        self.drag = None;
        let Some(place) = self.place else {
            return;
        };
        // Resizing reports the same event, and so do the child windows of some older programs.
        let whole = unsafe { GetAncestor(window, GA_ROOT) } == window;
        if whole && button_down() && !resizing() {
            self.drag = Some(Drag::new(window, place));
        }
    }

    fn tick(&mut self) {
        if let Some(drag) = &mut self.drag
            && !drag.tick()
        {
            self.drag = None;
        }
    }

    fn end(&mut self, window: HWND) {
        if let Some(drag) = self.drag.take_if(|drag| drag.window == window)
            // Esc ends a drag with the button still held.
            && !button_down()
        {
            drag.drop_window();
        }
    }
}

struct Lock(HANDLE);

impl Lock {
    fn claim() -> Option<Self> {
        unsafe {
            let handle = CreateMutexW(None, false, MENU_LOCK).ok()?;
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let lock = Self(handle);
            (!taken).then_some(lock)
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Drag {
    window: HWND,
    place: Place,
    before: Before,
    began: Instant,
    released: Option<Instant>,
    dwell: Dwell,
    menu: Option<Menu>,
    /// The menu could not open for this window, so there is no point in asking again.
    refused: bool,
    timer: usize,
}

impl Drag {
    fn new(window: HWND, place: Place) -> Self {
        Self {
            window,
            place,
            before: Before::read(window),
            began: Instant::now(),
            released: None,
            dwell: Dwell::default(),
            menu: None,
            refused: false,
            timer: unsafe { SetTimer(None, 0, TICK_MS, None) },
        }
    }

    /// False when the drag is over but Windows never said so.
    fn tick(&mut self) -> bool {
        if !button_down() {
            // The highlighted tile stays as it was when the button went up.
            let released = self.released.get_or_insert_with(Instant::now);
            return released.elapsed() < LOST_END;
        }
        self.released = None;
        if !unsafe { IsWindow(Some(self.window)) }.as_bool() {
            return false;
        }
        let (x, y) = cursor();
        let inside = match &self.menu {
            Some(menu) => menu.reaches(x, y),
            None if self.refused => false,
            None => contains(spot(&monitor_at(x, y), self.place), x, y),
        };
        let open = self
            .dwell
            .step(inside, self.began.elapsed().as_millis() as u64);
        if !open {
            self.menu = None;
        } else if self.menu.is_none() && !self.refused {
            self.menu = Menu::open(self.window, &monitor_at(x, y), self.place);
            self.refused = self.menu.is_none();
        }
        if let Some(menu) = &mut self.menu {
            menu.hover(x, y);
        }
        true
    }

    fn drop_window(mut self) {
        let Some(target) = self.menu.take().and_then(|menu| menu.target()) else {
            return;
        };
        // Putting it back first matters: bringing back a maximized window also activates it, and
        // that would switch to the desktop it had already moved to.
        self.before.restore(self.window);
        if let Err(error) = super::input::move_window(self.window.0 as isize, target) {
            eprintln!("ce-desktop-tools could not move that window: {error}");
        }
    }
}

impl Drop for Drag {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(None, self.timer);
        }
    }
}

/// Where a window was when it was picked up.
struct Before {
    rect: Rect,
    maximized: Option<WINDOWPLACEMENT>,
}

impl Before {
    fn read(window: HWND) -> Self {
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let maximized = unsafe {
            IsZoomed(window).as_bool() && GetWindowPlacement(window, &mut placement).is_ok()
        };
        Self {
            rect: window_rect(window),
            maximized: maximized.then_some(placement),
        }
    }

    fn restore(&self, window: HWND) {
        if let Some(placement) = &self.maximized {
            unsafe {
                let _ = SetWindowPlacement(window, placement);
            }
            return;
        }
        // Crossing to a monitor with other scaling makes the window resize itself once, so the
        // first try can land on the wrong size.
        for _ in 0..2 {
            if self.rect.width <= 0 || window_rect(window) == self.rect {
                return;
            }
            unsafe {
                let _ = SetWindowPos(
                    window,
                    None,
                    self.rect.left,
                    self.rect.top,
                    self.rect.width,
                    self.rect.height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// When the menu opens and closes. Times are milliseconds since the drag began.
#[derive(Debug, Default)]
struct Dwell {
    open: bool,
    since: Option<u64>,
}

impl Dwell {
    /// `inside` means the pointer is where it opens the menu, or where it keeps it open.
    fn step(&mut self, inside: bool, now: u64) -> bool {
        if inside == self.open {
            self.since = None;
            return self.open;
        }
        let since = *self.since.get_or_insert(now);
        let wait = if self.open { CLOSE_MS } else { OPEN_MS };
        if now.saturating_sub(since) >= wait {
            self.open = inside;
            self.since = None;
        }
        self.open
    }
}

/// Parts are relative to the panel, which is in screen coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    panel: Rect,
    tiles: Vec<Tile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Tile {
    area: Rect,
    /// None when there are so many desktops that only the names fit.
    preview: Option<Rect>,
    label: Rect,
}

fn px(screen: &Monitor, size: i32) -> i32 {
    (size * screen.dpi as i32 + 48) / 96
}

fn contains(rect: Rect, x: i32, y: i32) -> bool {
    (rect.left..rect.left + rect.width).contains(&x)
        && (rect.top..rect.top + rect.height).contains(&y)
}

fn grown(rect: Rect, by: i32) -> Rect {
    Rect {
        left: rect.left - by,
        top: rect.top - by,
        width: rect.width + by * 2,
        height: rect.height + by * 2,
    }
}

fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let width = (a.left + a.width).min(b.left + b.width) - left;
    let height = (a.top + a.height).min(b.top + b.height) - top;
    (width > 0 && height > 0).then_some(Rect {
        left,
        top,
        width,
        height,
    })
}

/// Where something `length` long starts, centered on the chosen position and kept on the screen.
fn start_at(position: i32, start: i32, room: i32, length: i32) -> i32 {
    let center = start + room * position / 100;
    (center - length / 2).min(start + room - length).max(start)
}

/// The part of the edge that opens the menu. It covers a taskbar on that edge too.
fn spot(screen: &Monitor, place: Place) -> Rect {
    let (work, all) = (screen.work, screen.bounds);
    let depth = px(screen, SPOT_DEPTH);
    let (work_right, work_bottom) = (work.left + work.width, work.top + work.height);
    let (mut left, mut top) = (all.left, all.top);
    let (mut right, mut bottom) = (all.left + all.width, all.top + all.height);
    if place.edge.vertical() {
        let length = work.height / 4;
        top = start_at(place.position, work.top, work.height, length);
        bottom = top + length;
    } else {
        let length = work.width / 4;
        left = start_at(place.position, work.left, work.width, length);
        right = left + length;
    }
    match place.edge {
        Edge::Top => bottom = work.top + depth,
        Edge::Bottom => top = work_bottom - depth,
        Edge::Left => right = work.left + depth,
        Edge::Right => left = work_right - depth,
    }
    Rect {
        left,
        top,
        width: right - left,
        height: bottom - top,
    }
}

/// Lines the tiles up along the edge, and makes them smaller when there are too many to fit.
fn layout(screen: &Monitor, place: Place, count: usize) -> Layout {
    let size = |value| px(screen, value);
    let (work, all) = (screen.work, screen.bounds);
    let (inset, pad, gap) = (size(INSET), size(PAD), size(GAP));
    let (margin, label) = (size(TILE_MARGIN), size(LABEL));
    let count = count.max(1) as i32;
    let vertical = place.edge.vertical();

    let mut width = size(TILE_WIDTH);
    let preview = ((width - margin * 2) * all.height / all.width.max(1)).min(size(MAX_PREVIEW));
    let mut height = margin + preview + label;
    let edge = if vertical { work.height } else { work.width };
    let room = ((edge - (inset + pad) * 2 - gap * (count - 1)) / count).max(1);
    if vertical {
        height = height.min(room);
    } else {
        width = width.min(room);
    }

    let along = |each: i32| pad * 2 + each * count + gap * (count - 1);
    let (panel_width, panel_height) = if vertical {
        (width + pad * 2, along(height))
    } else {
        (along(width), height + pad * 2)
    };
    let start = |from: i32, room: i32, length: i32| {
        start_at(place.position, from + inset, room - inset * 2, length)
    };
    let panel = Rect {
        left: match place.edge {
            Edge::Left => work.left + inset,
            Edge::Right => work.left + work.width - inset - panel_width,
            _ => start(work.left, work.width, panel_width),
        },
        top: match place.edge {
            Edge::Top => work.top + inset,
            Edge::Bottom => work.top + work.height - inset - panel_height,
            _ => start(work.top, work.height, panel_height),
        },
        width: panel_width,
        height: panel_height,
    };

    let tiles = (0..count)
        .map(|index| {
            let (across, down) = if vertical { (0, 1) } else { (1, 0) };
            let area = Rect {
                left: pad + across * index * (width + gap),
                top: pad + down * index * (height + gap),
                width,
                height,
            };
            let space = Rect {
                left: area.left + margin,
                top: area.top + margin,
                width: width - margin * 2,
                height: height - margin - label,
            };
            let preview = (space.height >= size(MIN_PREVIEW) && space.width > 0)
                .then(|| fit_inside(space, all));
            let label_height = if preview.is_some() { label } else { height };
            Tile {
                area,
                preview,
                label: Rect {
                    left: space.left,
                    top: area.top + height - label_height,
                    width: space.width.max(0),
                    height: label_height,
                },
            }
        })
        .collect();
    Layout { panel, tiles }
}

/// The largest picture of `screen` that fits in `space`, centered.
fn fit_inside(space: Rect, screen: Rect) -> Rect {
    let (wide, tall) = (screen.width.max(1), screen.height.max(1));
    let width = space.width.min(space.height * wide / tall).max(1);
    let height = space.height.min(width * tall / wide).max(1);
    Rect {
        left: space.left + (space.width - width) / 2,
        top: space.top + (space.height - height) / 2,
        width,
        height,
    }
}

/// Which part of a window shows on `screen`, relative to the window, and where that part goes in
/// the small `preview` of the screen.
fn preview_of(window: Rect, screen: Rect, preview: Rect) -> Option<(Rect, Rect)> {
    let part = overlap(window, screen)?;
    let across = |x: i32| preview.left + (x - screen.left) * preview.width / screen.width;
    let down = |y: i32| preview.top + (y - screen.top) * preview.height / screen.height;
    let (left, top) = (across(part.left), down(part.top));
    let (right, bottom) = (across(part.left + part.width), down(part.top + part.height));
    (right > left && bottom > top).then_some((
        Rect {
            left: part.left - window.left,
            top: part.top - window.top,
            ..part
        },
        Rect {
            left,
            top,
            width: right - left,
            height: bottom - top,
        },
    ))
}

struct Menu {
    hwnd: HWND,
    desktops: Vec<Desktop>,
    layout: Layout,
    /// Moving between these two keeps the menu open.
    spot: Rect,
    near: Rect,
    screen: Monitor,
    hovered: Option<usize>,
    _lock: Lock,
}

impl Menu {
    fn open(window: HWND, screen: &Monitor, place: Place) -> Option<Self> {
        let lock = Lock::claim()?;
        let desktops = match super::shell::desktops_for(window.0 as isize) {
            Ok(desktops) => desktops?,
            Err(error) => {
                eprintln!("ce-desktop-tools could not open the desktop menu: {error}");
                return None;
            }
        };
        let layout = layout(screen, place, desktops.len() + 1);
        let panel = layout.panel;
        let back = Surface::new(panel.width, panel.height)?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS_NAME,
                PCWSTR::null(),
                WS_POPUP,
                panel.left,
                panel.top,
                panel.width,
                panel.height,
                None,
                None,
                GetModuleHandleW(None).ok().map(Into::into),
                None,
            )
        }
        .ok()?;
        BACK.set(Some(back));
        let menu = Self {
            hwnd,
            desktops,
            spot: spot(screen, place),
            near: grown(panel, px(screen, SPOT_DEPTH)),
            layout,
            screen: *screen,
            hovered: None,
            _lock: lock,
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &DWMWCP_ROUND as *const _ as *const _,
                std::mem::size_of_val(&DWMWCP_ROUND) as u32,
            );
        }
        menu.draw();
        menu.add_previews();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Some(menu)
    }

    fn reaches(&self, x: i32, y: i32) -> bool {
        contains(self.near, x, y) || contains(self.spot, x, y)
    }

    fn hover(&mut self, x: i32, y: i32) {
        let (x, y) = (x - self.layout.panel.left, y - self.layout.panel.top);
        let over = self
            .layout
            .tiles
            .iter()
            .position(|tile| contains(tile.area, x, y));
        if over != self.hovered {
            self.hovered = over;
            self.draw();
        }
    }

    /// What the highlighted tile stands for. The one after the last desktop is a new desktop.
    fn target(&self) -> Option<Target> {
        let index = self.hovered?;
        Some(
            self.desktops
                .get(index)
                .map_or(Target::New, |desktop| Target::Desktop(desktop.id)),
        )
    }

    fn draw(&self) {
        BACK.with_borrow(|back| {
            if let Some(back) = back {
                self.paint(back.dc);
            }
        });
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn paint(&self, dc: HDC) {
        let size = |value| px(&self.screen, value);
        let panel = self.layout.panel;
        fill(dc, 0, 0, panel.width, panel.height, PANEL_COLOR);
        let font = unsafe {
            CreateFontW(
                -size(12),
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            )
        };
        let previous = unsafe {
            SetBkMode(dc, TRANSPARENT);
            SelectObject(dc, font.into())
        };
        for (index, tile) in self.layout.tiles.iter().enumerate() {
            let (color, border) = if self.hovered == Some(index) {
                (HOVER_COLOR, HOVER_BORDER)
            } else {
                (TILE_COLOR, TILE_COLOR)
            };
            rounded(dc, tile.area, size(8), color, border, size(2));
            if let Some(preview) = tile.preview {
                let (right, bottom) = (preview.left + preview.width, preview.top + preview.height);
                fill(dc, preview.left, preview.top, right, bottom, PREVIEW_COLOR);
            }
            let Some(desktop) = self.desktops.get(index) else {
                if let Some(preview) = tile.preview {
                    plus(dc, preview, size(22), size(2));
                }
                text(dc, "New desktop", tile.label, TEXT_COLOR, DT_LEFT);
                continue;
            };
            let mut name = tile.label;
            let here = size(52);
            if desktop.current && name.width > here * 2 {
                name.width -= here;
                let right = Rect {
                    left: name.left + name.width,
                    width: here,
                    ..name
                };
                text(dc, "Current", right, DIM_COLOR, DT_RIGHT);
            }
            text(dc, &desktop.name, name, TEXT_COLOR, DT_LEFT);
        }
        unsafe {
            SelectObject(dc, previous);
            let _ = DeleteObject(font.into());
        }
    }

    /// Live pictures of the windows on each desktop, drawn by Windows over the tiles. They go away
    /// with the menu's window.
    fn add_previews(&self) {
        let Ok(manager) = (unsafe {
            CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL)
        }) else {
            return;
        };
        // A later picture covers an earlier one, so the front window goes last.
        for window in open_windows().into_iter().rev() {
            let Ok(id) = (unsafe { manager.GetWindowDesktopId(window) }) else {
                continue;
            };
            let Some(index) = self.desktops.iter().position(|desktop| desktop.id == id) else {
                continue;
            };
            // On this desktop, that is a suspended Store app with nothing on the screen.
            if self.desktops[index].current && super::input::cloaked(window) {
                continue;
            }
            let Some(preview) = self.layout.tiles[index].preview else {
                continue;
            };
            let frame = frame_of(window);
            if let Some((source, place)) = preview_of(frame, self.screen.bounds, preview) {
                let _ = add_thumbnail(self.hwnd, window, frame, source, place);
            }
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        BACK.set(None);
    }
}

unsafe extern "system" fn menu_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                BACK.with_borrow(|back| {
                    if let Some(back) = back {
                        let source = Some(back.dc);
                        let _ = BitBlt(dc, 0, 0, back.width, back.height, source, 0, 0, SRCCOPY);
                    }
                });
                let _ = EndPaint(window, &paint);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn rect32(rect: Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.left + rect.width,
        bottom: rect.top + rect.height,
    }
}

fn rounded(dc: HDC, area: Rect, radius: i32, color: [u8; 3], border: [u8; 3], thickness: i32) {
    let half = thickness / 2;
    let area = rect32(grown(area, -half));
    unsafe {
        let pen = CreatePen(PS_SOLID, thickness, colorref(border));
        let brush = CreateSolidBrush(colorref(color));
        let previous_pen = SelectObject(dc, pen.into());
        let previous_brush = SelectObject(dc, brush.into());
        let _ = RoundRect(
            dc,
            area.left,
            area.top,
            area.right,
            area.bottom,
            radius,
            radius,
        );
        SelectObject(dc, previous_brush);
        SelectObject(dc, previous_pen);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }
}

fn plus(dc: HDC, area: Rect, length: i32, thickness: i32) {
    let length = length.min(area.width / 2).min(area.height / 2);
    let left = area.left + (area.width - length) / 2;
    let top = area.top + (area.height - length) / 2;
    let middle = (length - thickness) / 2;
    let (x, y) = (left + middle, top + middle);
    fill(dc, left, y, left + length, y + thickness, TEXT_COLOR);
    fill(dc, x, top, x + thickness, top + length, TEXT_COLOR);
}

fn text(dc: HDC, value: &str, area: Rect, color: [u8; 3], align: DRAW_TEXT_FORMAT) {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    let mut area = rect32(area);
    unsafe {
        SetTextColor(dc, colorref(color));
        DrawTextW(
            dc,
            &mut wide,
            &mut area,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// `source` is measured on `frame`. The picture Windows keeps can have another size.
fn add_thumbnail(
    menu: HWND,
    window: HWND,
    frame: Rect,
    source: Rect,
    place: Rect,
) -> windows::core::Result<()> {
    unsafe {
        let thumbnail = DwmRegisterThumbnail(menu, window)?;
        let full = DwmQueryThumbnailSourceSize(thumbnail)?;
        let across = |x: i32| x * full.cx / frame.width.max(1);
        let down = |y: i32| y * full.cy / frame.height.max(1);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_RECTSOURCE
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY,
            rcDestination: rect32(place),
            rcSource: RECT {
                left: across(source.left),
                top: down(source.top),
                right: across(source.left + source.width),
                bottom: down(source.top + source.height),
            },
            opacity: 255,
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
        };
        DwmUpdateThumbnailProperties(thumbnail, &properties)
    }
}

/// Every window that could be on a desktop, front to back.
fn open_windows() -> Vec<HWND> {
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        let found = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        let listed = unsafe {
            IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
        };
        if listed {
            found.push(window);
        }
        BOOL(1)
    }

    let mut found = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut Vec<HWND> as isize));
    }
    found
}

fn window_rect(window: HWND) -> Rect {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(window, &mut rect);
    }
    rect_of(rect)
}

/// The visible frame, without the invisible border Windows adds for resizing.
fn frame_of(window: HWND) -> Rect {
    let mut rect = RECT::default();
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if read.is_ok() {
        rect_of(rect)
    } else {
        window_rect(window)
    }
}

/// Either button: with the buttons swapped, Windows still reports the physical one here.
fn button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8000 != 0)
}

/// Resizing and moving report the same event. The pointer tells them apart.
fn resizing() -> bool {
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetCursorInfo(&mut info).is_ok()
            && [IDC_SIZENS, IDC_SIZEWE, IDC_SIZENWSE, IDC_SIZENESW]
                .into_iter()
                .any(|name| LoadCursorW(None, name).is_ok_and(|shape| shape == info.hCursor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2560x1600 screen at 150% with the taskbar at the bottom, right of another monitor.
    const SCREEN: Monitor = Monitor {
        bounds: Rect {
            left: 1920,
            top: 0,
            width: 2560,
            height: 1600,
        },
        work: Rect {
            left: 1920,
            top: 0,
            width: 2560,
            height: 1528,
        },
        dpi: 144,
    };
    const EDGES: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    fn within(inner: Rect, outer: Rect) -> bool {
        overlap(inner, outer) == Some(inner)
    }

    #[test]
    fn settings_choose_the_place_or_turn_it_off() {
        let mut file = VirtualDesktopsFile::default();
        let right = Place {
            edge: Edge::Right,
            position: 50,
        };
        assert_eq!(place_of(&file), Some(right));
        file.drag_edge = "top".into();
        file.drag_position = 10;
        let top = Place {
            edge: Edge::Top,
            position: 10,
        };
        assert_eq!(place_of(&file), Some(top));
        file.drag_menu = false;
        assert_eq!(place_of(&file), None);
        file.drag_menu = true;
        file.enabled = false;
        assert_eq!(place_of(&file), None);
    }

    #[test]
    fn the_spot_is_on_the_chosen_edge_and_covers_a_taskbar() {
        let at = |edge, position| spot(&SCREEN, Place { edge, position });
        let right = at(Edge::Right, 50);
        assert!(contains(right, 4479, 764));
        assert!(!contains(right, 4400, 764));
        assert!(!contains(right, 4479, 100));
        assert!(contains(at(Edge::Right, 0), 4479, 0));
        assert!(contains(at(Edge::Left, 100), 1920, 1527));
        assert!(contains(at(Edge::Top, 50), 3200, 0));
        assert!(contains(at(Edge::Bottom, 50), 3200, 1599));
    }

    #[test]
    fn every_menu_fits_the_screen_and_keeps_its_tiles_apart() {
        for edge in EDGES {
            for position in [0, 50, 100] {
                for count in [2, 5, 12, 30] {
                    let place = Place { edge, position };
                    let layout = layout(&SCREEN, place, count);
                    let case = format!("{edge:?} {position} {count}");
                    assert!(within(layout.panel, SCREEN.work), "{case}");
                    assert_eq!(layout.tiles.len(), count, "{case}");
                    let whole = Rect {
                        left: 0,
                        top: 0,
                        ..layout.panel
                    };
                    for (index, tile) in layout.tiles.iter().enumerate() {
                        assert!(within(tile.area, whole), "{case}");
                        if let Some(preview) = tile.preview {
                            assert!(within(preview, tile.area), "{case}");
                            assert_eq!(overlap(preview, tile.label), None, "{case}");
                        }
                        if let Some(next) = layout.tiles.get(index + 1) {
                            assert_eq!(overlap(tile.area, next.area), None, "{case}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_tile_is_under_the_pointer_when_the_menu_opens() {
        for edge in EDGES {
            let place = Place { edge, position: 50 };
            let (spot, layout) = (spot(&SCREEN, place), layout(&SCREEN, place, 3));
            for tile in &layout.tiles {
                let area = Rect {
                    left: layout.panel.left + tile.area.left,
                    top: layout.panel.top + tile.area.top,
                    ..tile.area
                };
                assert_eq!(overlap(area, spot), None, "{edge:?}");
            }
        }
    }

    #[test]
    fn the_menu_waits_before_opening_and_closing() {
        let mut dwell = Dwell::default();
        assert!(!dwell.step(true, 1000));
        assert!(!dwell.step(true, 1100));
        // Passing through starts the wait over.
        assert!(!dwell.step(false, 1150));
        assert!(!dwell.step(true, 1160));
        assert!(!dwell.step(true, 1300));
        assert!(dwell.step(true, 1360));
        assert!(dwell.step(false, 1400));
        assert!(dwell.step(true, 1700));
        assert!(dwell.step(false, 1800));
        assert!(!dwell.step(false, 2200));
    }

    #[test]
    fn previews_show_the_part_of_a_window_on_this_screen() {
        let preview = Rect {
            left: 10,
            top: 20,
            width: 256,
            height: 160,
        };
        let window = Rect {
            left: 1420,
            top: 100,
            width: 1500,
            height: 800,
        };
        let (source, place) = preview_of(window, SCREEN.bounds, preview).unwrap();
        let shown = Rect {
            left: 500,
            top: 0,
            width: 1000,
            height: 800,
        };
        assert_eq!(source, shown);
        let small = Rect {
            left: 10,
            top: 30,
            width: 100,
            height: 80,
        };
        assert_eq!(place, small);
        let elsewhere = Rect { left: 0, ..window };
        assert_eq!(preview_of(elsewhere, SCREEN.bounds, preview), None);
    }

    /// Drags real windows with the real pointer: onto another desktop, onto a new one (removed
    /// again after), let go with Esc, resized, and picked up while maximized. Needs two desktops,
    /// and hands off the mouse for about 15 seconds.
    /// Run with `cargo test --lib live_drop -- --ignored --nocapture`.
    #[test]
    #[ignore = "takes over the mouse on this computer"]
    fn live_drop() {
        use crate::virtual_desktops::live::CharacterMap;
        use crate::virtual_desktops::shell;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE,
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
            MOUSEINPUT, SendInput, VK_ESCAPE,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetForegroundWindow, SW_MAXIMIZE, SetForegroundWindow, WM_QUIT,
            WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        fn wait(ms: u64) {
            std::thread::sleep(Duration::from_millis(ms));
        }
        fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32) {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx,
                        dy,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        }
        fn point_at(x: i32, y: i32) {
            let all = crate::screen_capture::virtual_screen();
            let units = |value: i32, size: i32| (value * 65536 + 32768) / size;
            mouse(
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                units(x - all.left, all.width),
                units(y - all.top, all.height),
            );
        }
        fn glide(to: (i32, i32)) {
            let from = cursor();
            for step in 1..=12 {
                let along = |a: i32, b: i32| a + (b - a) * step / 12;
                point_at(along(from.0, to.0), along(from.1, to.1));
                wait(15);
            }
        }
        fn grab(window: HWND, x: i32, y: i32) {
            crate::hotkeys::tap_mask_key();
            let _ = unsafe { SetForegroundWindow(window) };
            wait(250);
            assert_eq!(unsafe { GetForegroundWindow() }, window);
            point_at(x, y);
            wait(100);
            mouse(MOUSEEVENTF_LEFTDOWN, 0, 0);
            wait(60);
        }
        fn menu() -> Option<Rect> {
            unsafe { FindWindowW(CLASS_NAME, None) }
                .ok()
                .map(window_rect)
        }
        struct Pointer(i32, i32);
        impl Drop for Pointer {
            fn drop(&mut self) {
                mouse(MOUSEEVENTF_LEFTUP, 0, 0);
                point_at(self.0, self.1);
            }
        }
        struct Plain(HWND, u32);
        impl Plain {
            fn open() -> Self {
                let (sender, opened) = std::sync::mpsc::channel();
                std::thread::spawn(move || unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                    unsafe extern "system" fn plain(
                        window: HWND,
                        message: u32,
                        wparam: WPARAM,
                        lparam: LPARAM,
                    ) -> LRESULT {
                        unsafe { DefWindowProcW(window, message, wparam, lparam) }
                    }
                    let class = WNDCLASSW {
                        lpfnWndProc: Some(plain),
                        hCursor: LoadCursorW(
                            None,
                            windows::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                        )
                        .unwrap(),
                        lpszClassName: w!("CeDropMenuTest"),
                        ..Default::default()
                    };
                    RegisterClassW(&class);
                    let window = CreateWindowExW(
                        Default::default(),
                        class.lpszClassName,
                        w!("Drop menu test"),
                        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        200,
                        200,
                        800,
                        500,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap();
                    sender
                        .send((window.0 as isize, GetCurrentThreadId()))
                        .unwrap();
                    let mut message = MSG::default();
                    while GetMessageW(&mut message, None, 0, 0).as_bool() {
                        DispatchMessageW(&message);
                    }
                    let _ = DestroyWindow(window);
                });
                let (window, thread) = opened.recv().unwrap();
                wait(400);
                Self(HWND(window as *mut _), thread)
            }
        }
        impl Drop for Plain {
            fn drop(&mut self) {
                let _ = unsafe { PostThreadMessageW(self.1, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
        }

        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let _com = Com::enter();
        let manager: IVirtualDesktopManager =
            unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.unwrap();
        let desktop_of = |window: HWND| unsafe { manager.GetWindowDesktopId(window) }.unwrap();
        set(&VirtualDesktopsFile::default());
        spawn();
        let start = cursor();
        let _pointer = Pointer(start.0, start.1);

        let screen = monitor_at(start.0, start.1);
        let place = place_of(&VirtualDesktopsFile::default()).unwrap();
        let edge = {
            let spot = spot(&screen, place);
            (spot.left + spot.width - 2, spot.top + spot.height / 2)
        };
        let center_of = |index: usize, count: usize| {
            let layout = layout(&screen, place, count);
            let area = layout.tiles[index].area;
            (
                layout.panel.left + area.left + area.width / 2,
                layout.panel.top + area.top + area.height / 2,
            )
        };
        // Drags to the edge and on to a tile, and leaves the button down.
        let carry = |window: HWND, index: usize, count: usize| {
            let rect = window_rect(window);
            grab(
                window,
                rect.left + rect.width / 3,
                rect.top + px(&screen, 14),
            );
            glide(edge);
            let held = Instant::now();
            let panel = loop {
                if let Some(panel) = menu() {
                    break panel;
                }
                let at = cursor();
                assert!(
                    held.elapsed() < Duration::from_secs(2),
                    "the menu did not open. The pointer was put at {edge:?} and is at {at:?}"
                );
                wait(20);
            };
            println!(
                "opened {} ms after reaching the edge",
                held.elapsed().as_millis()
            );
            assert_eq!(panel, layout(&screen, place, count).panel);
            glide(center_of(index, count));
            wait(200);
            rect
        };

        let map = CharacterMap::open();
        let before = shell::desktops_for(map.window).unwrap().unwrap();
        println!("desktops: {before:?}");
        assert!(before.len() > 1, "add a second desktop first");
        let here = before.iter().position(|desktop| desktop.current).unwrap();
        let other = before.iter().position(|desktop| !desktop.current).unwrap();
        let tiles = before.len() + 1;

        // Esc with the button held calls the drag off.
        let _ = carry(map.window(), other, tiles);
        let keys = [
            crate::virtual_desktops::input::key(VK_ESCAPE, false, false),
            crate::virtual_desktops::input::key(VK_ESCAPE, false, true),
        ];
        unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) };
        wait(300);
        assert_eq!(menu(), None, "Esc left the menu open");
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        wait(300);
        assert_eq!(desktop_of(map.window()), before[here].id);
        println!("esc: stayed");

        // The tile of another desktop.
        let rect = carry(map.window(), other, tiles);
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        wait(600);
        assert_eq!(menu(), None, "the drop left the menu open");
        assert_eq!(desktop_of(map.window()), before[other].id);
        assert_eq!(window_rect(map.window()), rect, "it was not put back");
        assert_ne!(unsafe { GetForegroundWindow() }, map.window());
        println!("other desktop: moved and put back");

        // Resizing to the same spot is not a drag.
        let plain = Plain::open();
        let window = plain.0;
        let frame = frame_of(window);
        grab(
            window,
            frame.left + frame.width,
            frame.top + frame.height / 2,
        );
        glide(edge);
        wait(500);
        let opened = menu();
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        wait(300);
        let resized = frame_of(window).width > frame.width;
        println!("resize: resized {resized}, menu {opened:?}");
        assert!(resized && opened.is_none());

        // A maximized window, dropped on a new desktop.
        let _ = unsafe { ShowWindow(window, SW_MAXIMIZE) };
        wait(500);
        let _ = carry(window, before.len(), tiles);
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        wait(800);
        let after = shell::desktops_for(window.0 as isize).unwrap().unwrap();
        let added: Vec<&Desktop> = after
            .iter()
            .filter(|desktop| before.iter().all(|old| old.id != desktop.id))
            .collect();
        let landed = desktop_of(window);
        let maximized = unsafe { IsZoomed(window) }.as_bool();
        // Cleaned up before anything can fail.
        for desktop in &added {
            shell::remove_desktop(desktop.id).unwrap();
        }
        println!("new desktop: {added:?}, maximized {maximized}");
        assert_eq!(added.len(), 1);
        assert_eq!(landed, added[0].id);
        assert!(maximized);
        assert!(after[here].current, "it switched away");
    }
}
