//! Virtual desktop shortcuts Windows does not have.
//!
//! The wheel over a taskbar, or Win and the wheel anywhere, switches desktops. Two hotkeys move
//! the window in front to the desktop beside it. Dragging a window to a spot on the screen edge
//! opens a menu of every desktop to drop it on.
//!
//! Switching types Windows' own Ctrl+Win+arrow shortcut, so the animation and focus are the ones
//! Windows does itself. Moving another app's window has no public call: the documented
//! `MoveWindowToDesktop` refuses windows this process does not own. That part asks Explorer
//! through the interface Task View uses, and reports an error when this Windows build lacks it.

use std::sync::Mutex;

use serde::{Deserialize, Deserializer, Serialize};
use tauri::AppHandle;

use crate::hotkeys::{HotkeyId, usable_hotkey};

#[cfg(windows)]
mod drop_menu;

pub const DEFAULT_PREVIOUS_HOTKEY: &str = "Ctrl+Shift+Win+Left";
pub const DEFAULT_NEXT_HOTKEY: &str = "Ctrl+Shift+Win+Right";
const EDGES: [&str; 4] = ["top", "bottom", "left", "right"];
/// Windows opens its own snap menu at the top center.
const DEFAULT_EDGE: &str = "right";

/// One notch of a wheel. Precision wheels and touchpads report smaller steps that add up to it.
const NOTCH: i32 = 120;
/// A pause this long starts a new scroll, so leftover travel does not count toward it.
const SCROLL_GAP_MS: u32 = 400;
/// The shortest time between two switches. One touchpad flick would otherwise cross every desktop.
const SWITCH_GAP_MS: u32 = 150;

static SETTINGS: Mutex<Option<VirtualDesktopsFile>> = Mutex::new(None);
static SHELL: Mutex<ShellStatus> = Mutex::new(ShellStatus {
    desktop_count: None,
    move_error: None,
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VirtualDesktopsFile {
    pub enabled: bool,
    pub taskbar_scroll: bool,
    pub win_scroll: bool,
    /// Swaps the direction of both wheel shortcuts.
    pub reverse_scroll: bool,
    pub move_window: bool,
    pub move_previous_hotkey: String,
    pub move_next_hotkey: String,
    /// The menu that opens while a window is dragged to the chosen spot.
    pub drag_menu: bool,
    pub drag_edge: String,
    /// How far along the edge the spot is, in percent from the top or the left.
    pub drag_position: u32,
}

impl Default for VirtualDesktopsFile {
    fn default() -> Self {
        Self {
            enabled: true,
            taskbar_scroll: true,
            win_scroll: true,
            reverse_scroll: false,
            move_window: true,
            move_previous_hotkey: DEFAULT_PREVIOUS_HOTKEY.into(),
            move_next_hotkey: DEFAULT_NEXT_HOTKEY.into(),
            drag_menu: true,
            drag_edge: DEFAULT_EDGE.into(),
            drag_position: 50,
        }
    }
}

impl VirtualDesktopsFile {
    pub fn normalize(&mut self) {
        self.move_previous_hotkey = usable_hotkey(&self.move_previous_hotkey)
            .unwrap_or_else(|| DEFAULT_PREVIOUS_HOTKEY.into());
        self.move_next_hotkey =
            usable_hotkey(&self.move_next_hotkey).unwrap_or_else(|| DEFAULT_NEXT_HOTKEY.into());
        if self.move_previous_hotkey == self.move_next_hotkey {
            self.move_previous_hotkey = DEFAULT_PREVIOUS_HOTKEY.into();
            self.move_next_hotkey = DEFAULT_NEXT_HOTKEY.into();
        }
        if !EDGES.contains(&self.drag_edge.as_str()) {
            self.drag_edge = DEFAULT_EDGE.into();
        }
        self.drag_position = self.drag_position.min(100);
    }
}

/// Reads the section without failing the settings file on a bad value.
pub fn deserialize_file<'de, D>(deserializer: D) -> Result<VirtualDesktopsFile, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Clone, Debug, Default)]
struct ShellStatus {
    desktop_count: Option<u32>,
    move_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualDesktopsState {
    pub settings: VirtualDesktopsFile,
    pub desktop_count: Option<u32>,
    /// Why windows cannot be moved on this computer.
    pub move_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    {
        input::spawn();
        drop_menu::spawn();
    }
    reload(app);
}

pub fn reload(app: &AppHandle) {
    let mut file = crate::app_settings::load_virtual_desktops(app).unwrap_or_default();
    file.normalize();
    apply(file);
}

/// Asks Explorer for the desktop count, so call it off the webview thread.
pub fn refresh() -> VirtualDesktopsState {
    let status = shell_status();
    if let Ok(mut slot) = SHELL.lock() {
        *slot = status;
    }
    state()
}

pub fn save(
    app: &AppHandle,
    mut next: VirtualDesktopsFile,
) -> Result<VirtualDesktopsState, String> {
    let usable = |hotkey: &str| {
        usable_hotkey(hotkey)
            .ok_or_else(|| "Pick a shortcut that uses Ctrl, Alt, or Win.".to_string())
    };
    next.move_previous_hotkey = usable(&next.move_previous_hotkey)?;
    next.move_next_hotkey = usable(&next.move_next_hotkey)?;
    if next.move_previous_hotkey == next.move_next_hotkey {
        return Err("Use a different shortcut for each direction.".into());
    }
    if next.enabled && next.move_window {
        crate::hotkeys::check_free(HotkeyId::MoveToPreviousDesktop, &next.move_previous_hotkey)?;
        crate::hotkeys::check_free(HotkeyId::MoveToNextDesktop, &next.move_next_hotkey)?;
    }
    apply(crate::app_settings::save_virtual_desktops(app, next)?);
    Ok(state())
}

/// Runs on the hotkey thread. The window is read now, before anything else can take focus.
pub fn hotkey(direction: Direction) {
    #[cfg(windows)]
    input::move_foreground(direction);
    #[cfg(not(windows))]
    let _ = direction;
}

fn state() -> VirtualDesktopsState {
    let settings = SETTINGS
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default();
    let status = SHELL.lock().map(|slot| slot.clone()).unwrap_or_default();
    VirtualDesktopsState {
        settings,
        desktop_count: status.desktop_count,
        move_error: status.move_error,
    }
}

fn apply(file: VirtualDesktopsFile) {
    let moves = file.enabled && file.move_window;
    crate::hotkeys::publish(
        HotkeyId::MoveToPreviousDesktop,
        moves,
        &file.move_previous_hotkey,
    );
    crate::hotkeys::publish(HotkeyId::MoveToNextDesktop, moves, &file.move_next_hotkey);
    #[cfg(windows)]
    {
        input::set_scroll(&file);
        drop_menu::set(&file);
    }
    if let Ok(mut slot) = SETTINGS.lock() {
        *slot = Some(file);
    }
}

#[cfg(windows)]
fn shell_status() -> ShellStatus {
    match shell::desktop_count() {
        Ok(count) => ShellStatus {
            desktop_count: Some(count),
            move_error: None,
        },
        Err(error) => ShellStatus {
            desktop_count: None,
            move_error: Some(error),
        },
    }
}

#[cfg(not(windows))]
fn shell_status() -> ShellStatus {
    ShellStatus {
        desktop_count: None,
        move_error: Some("Virtual desktop shortcuts need Windows.".into()),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Mods {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

/// Whether a wheel event belongs to this module. Win+wheel needs Win alone, and a taskbar scroll
/// needs no other modifier, so combinations other programs use still reach them.
#[cfg_attr(not(windows), allow(dead_code))]
fn claims(
    mods: Mods,
    win_scroll: bool,
    taskbar_scroll: bool,
    over_taskbar: impl FnOnce() -> bool,
) -> bool {
    if mods.ctrl || mods.alt || mods.shift {
        return false;
    }
    (mods.win && win_scroll) || (taskbar_scroll && over_taskbar())
}

/// Wheel up goes to the previous desktop unless the direction is reversed.
#[cfg_attr(not(windows), allow(dead_code))]
fn direction_of(delta: i32, reverse: bool) -> Direction {
    if (delta > 0) != reverse {
        Direction::Previous
    } else {
        Direction::Next
    }
}

/// Adds wheel events up to whole notches. Times are the hook's millisecond tick, which wraps.
#[cfg_attr(not(windows), allow(dead_code))]
struct Wheel {
    travel: i32,
    last: Option<u32>,
    switched: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Scrolled {
    /// The first event of a scroll.
    began: bool,
    /// A whole notch is complete.
    notch: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Wheel {
    const fn new() -> Self {
        Self {
            travel: 0,
            last: None,
            switched: None,
        }
    }

    fn push(&mut self, delta: i32, now: u32) -> Scrolled {
        let began = self
            .last
            .is_none_or(|last| now.wrapping_sub(last) > SCROLL_GAP_MS);
        self.last = Some(now);
        if began || (self.travel > 0) != (delta > 0) {
            self.travel = 0;
        }
        self.travel += delta;
        if self.travel.abs() < NOTCH {
            return Scrolled {
                began,
                notch: false,
            };
        }
        self.travel = 0;
        let waiting = self
            .switched
            .is_some_and(|at| now.wrapping_sub(at) < SWITCH_GAP_MS);
        if !waiting {
            self.switched = Some(now);
        }
        Scrolled {
            began,
            notch: !waiting,
        }
    }
}

/// The mouse hook, and the thread that acts on what it and the hotkeys report.
#[cfg(windows)]
mod input {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, IsWindowEnabled, KEYBD_EVENT_FLAGS,
        KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LCONTROL,
        VK_LEFT, VK_LWIN, VK_RIGHT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, EnumWindows, GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE,
        GetAncestor, GetClassNameW, GetForegroundWindow, GetMessageW, GetShellWindow,
        GetWindowLongPtrW, HHOOK, IsIconic, IsWindowVisible, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
        PeekMessageW, PostThreadMessageW, SetForegroundWindow, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_MOUSEWHEEL, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WindowFromPoint,
    };
    use windows::core::BOOL;

    use super::shell::Target;
    use super::{Direction, Mods, VirtualDesktopsFile, Wheel, claims, direction_of};

    /// Inside the range the other hooks in this app recognize as their own typing.
    const INJECT_MARK: usize = 0xCE70_0E0D;
    const SYNC_HOOK: u32 = WM_APP + 61;
    const TASKBAR_CLASSES: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

    static TASKBAR_SCROLL: AtomicBool = AtomicBool::new(false);
    static WIN_SCROLL: AtomicBool = AtomicBool::new(false);
    static REVERSE: AtomicBool = AtomicBool::new(false);
    static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
    static WHEEL: Mutex<Wheel> = Mutex::new(Wheel::new());
    static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

    enum Job {
        Switch(Direction),
        Move {
            window: isize,
            direction: Direction,
        },
        /// Win is held for a scroll, so letting go of it must not open Start.
        MaskWin,
    }

    pub fn spawn() {
        let (sender, jobs) = mpsc::channel();
        if JOBS.set(sender).is_err() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("virtual-desktops".into())
            .spawn(move || work(jobs));
        let _ = std::thread::Builder::new()
            .name("virtual-desktops-hook".into())
            .spawn(run_hook);
    }

    pub fn set_scroll(file: &VirtualDesktopsFile) {
        TASKBAR_SCROLL.store(file.enabled && file.taskbar_scroll, Ordering::SeqCst);
        WIN_SCROLL.store(file.enabled && file.win_scroll, Ordering::SeqCst);
        REVERSE.store(file.reverse_scroll, Ordering::SeqCst);
        // Before the thread is ready there is no one to tell. It reads the values when it starts.
        let thread = HOOK_THREAD.load(Ordering::SeqCst);
        if thread != 0 {
            unsafe {
                let _ = PostThreadMessageW(thread, SYNC_HOOK, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn move_foreground(direction: Direction) {
        let window = unsafe { GetForegroundWindow() };
        if !window.0.is_null() {
            send(Job::Move {
                window: window.0 as isize,
                direction,
            });
        }
    }

    fn send(job: Job) {
        if let Some(jobs) = JOBS.get() {
            let _ = jobs.send(job);
        }
    }

    fn work(jobs: Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Switch(direction) => switch(direction),
                Job::Move { window, direction } => {
                    if let Err(error) = move_window(window, Target::Beside(direction)) {
                        eprintln!("ce-desktop-tools could not move that window: {error}");
                    }
                }
                Job::MaskWin => crate::hotkeys::tap_mask_key(),
            }
        }
    }

    /// Moves the window, then gives its focus to one still on this desktop. Windows leaves focus
    /// on the window that left, and the next keys would be typed into it out of sight.
    pub fn move_window(window: isize, target: Target) -> Result<bool, String> {
        let moved = super::shell::move_window(window, target)?;
        let owner = |window| unsafe { GetAncestor(window, GA_ROOTOWNER) };
        let gone = owner(HWND(window as *mut _));
        if moved && owner(unsafe { GetForegroundWindow() }) == gone {
            let next = next_window(gone).unwrap_or_else(|| unsafe { GetShellWindow() });
            // Windows only lets the process that sent the latest input choose the front window.
            crate::hotkeys::tap_mask_key();
            unsafe {
                let _ = SetForegroundWindow(next);
            }
        }
        Ok(moved)
    }

    /// The topmost window on this desktop that can take focus, leaving out `gone` and its dialogs.
    fn next_window(gone: HWND) -> Option<HWND> {
        struct Search {
            gone: HWND,
            found: Option<HWND>,
        }

        unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
            let search = unsafe { &mut *(data.0 as *mut Search) };
            if can_focus(window) && unsafe { GetAncestor(window, GA_ROOTOWNER) } != search.gone {
                search.found = Some(window);
                return BOOL(0);
            }
            BOOL(1)
        }

        let mut search = Search { gone, found: None };
        // Stopping early is reported as an error.
        let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
        search.found
    }

    fn can_focus(window: HWND) -> bool {
        let skipped = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0;
        unsafe {
            IsWindowVisible(window).as_bool()
                && IsWindowEnabled(window).as_bool()
                && !IsIconic(window).as_bool()
                && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & skipped == 0
                && !cloaked(window)
        }
    }

    /// Windows on other desktops, and suspended Store apps, count as visible but are cloaked.
    pub fn cloaked(window: HWND) -> bool {
        let mut reason = 0u32;
        let read = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                &mut reason as *mut u32 as *mut core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            )
        };
        read.is_ok() && reason != 0
    }

    fn run_hook() {
        unsafe {
            // Every mouse move waits for this thread, and Windows drops a hook that answers late.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            // Posted messages are lost until the thread has a queue.
            let mut message = MSG::default();
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
            // Read after the thread id is public, so a change is seen here or posted.
            let mut hook = None;
            sync_hook(&mut hook);
            loop {
                let status = GetMessageW(&mut message, None, 0, 0);
                if status.0 == 0 || status.0 == -1 {
                    break;
                }
                if message.hwnd.0.is_null() && message.message == SYNC_HOOK {
                    sync_hook(&mut hook);
                    continue;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if let Some(hook) = hook {
                let _ = UnhookWindowsHookEx(hook);
            }
            HOOK_THREAD.store(0, Ordering::SeqCst);
        }
    }

    /// The hook hears every mouse move, so it is only installed while a wheel shortcut is on.
    fn sync_hook(hook: &mut Option<HHOOK>) {
        let wanted = TASKBAR_SCROLL.load(Ordering::SeqCst) || WIN_SCROLL.load(Ordering::SeqCst);
        if wanted && hook.is_none() {
            match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
                Ok(active) => *hook = Some(active),
                Err(error) => {
                    eprintln!("ce-desktop-tools desktop scrolling did not start: {error}");
                }
            }
        } else if !wanted && let Some(active) = hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(active);
            }
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let delta = i32::from((info.mouseData >> 16) as u16 as i16);
            if on_wheel(delta, info.pt, info.time) {
                return LRESULT(1);
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    /// True when the event was used here and must not scroll anything else.
    fn on_wheel(delta: i32, point: POINT, time: u32) -> bool {
        let mods = Mods {
            ctrl: down(0x11),
            alt: down(0x12),
            shift: down(0x10),
            win: win_down(),
        };
        let claimed = claims(
            mods,
            WIN_SCROLL.load(Ordering::SeqCst),
            TASKBAR_SCROLL.load(Ordering::SeqCst),
            || over_taskbar(point),
        );
        if !claimed || delta == 0 {
            return claimed;
        }
        let scrolled = match WHEEL.lock() {
            Ok(mut wheel) => wheel.push(delta, time),
            Err(poisoned) => poisoned.into_inner().push(delta, time),
        };
        if scrolled.notch {
            send(Job::Switch(direction_of(
                delta,
                REVERSE.load(Ordering::SeqCst),
            )));
        } else if scrolled.began && mods.win {
            send(Job::MaskWin);
        }
        true
    }

    fn over_taskbar(point: POINT) -> bool {
        let root = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        if root.0.is_null() {
            return false;
        }
        TASKBAR_CLASSES.contains(&class_of(root).as_str())
    }

    fn class_of(window: HWND) -> String {
        let mut buffer = [0u16; 64];
        let length = unsafe { GetClassNameW(window, &mut buffer) };
        String::from_utf16_lossy(&buffer[..length.max(0) as usize])
    }

    fn down(key: u16) -> bool {
        unsafe { GetAsyncKeyState(i32::from(key)) as u16 & 0x8000 != 0 }
    }

    fn win_down() -> bool {
        down(0x5B) || down(0x5C)
    }

    /// Types Ctrl+Win+arrow. A Win key that is already held stays held, so the next notch still
    /// counts as Win+wheel.
    fn switch(direction: Direction) {
        let arrow = match direction {
            Direction::Previous => VK_LEFT,
            Direction::Next => VK_RIGHT,
        };
        let add_win = !win_down();
        let mut inputs = Vec::with_capacity(6);
        if add_win {
            inputs.push(key(VK_LWIN, true, false));
        }
        inputs.push(key(VK_LCONTROL, false, false));
        inputs.push(key(arrow, true, false));
        inputs.push(key(arrow, true, true));
        inputs.push(key(VK_LCONTROL, false, true));
        if add_win {
            inputs.push(key(VK_LWIN, true, true));
        }
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn key(vk: VIRTUAL_KEY, extended: bool, up: bool) -> INPUT {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECT_MARK,
                },
            },
        }
    }
}

/// Explorer's own virtual desktop service.
///
/// Undocumented, but looked up by interface id, so a Windows build with another interface is
/// refused instead of called wrongly. These ids and method orders are the ones in
/// MScholtes/VirtualDesktop and Ciantic/VirtualDesktopAccessor for Windows 11 23H2 and later.
///
/// The id alone is not enough past `switch_desktop`: 24H2 put a method in front of
/// `create_desktop` and kept the id. Anything from there on is chosen by build number.
#[cfg(windows)]
mod shell {
    use std::ffi::c_void;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IServiceProvider,
    };
    use windows::Win32::UI::Shell::Common::IObjectArray;
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GA_ROOTOWNER, GetAncestor};
    use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface};

    use super::Direction;

    const IMMERSIVE_SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
    const MANAGER_SERVICE: GUID = GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B);

    #[windows::core::interface("53F5CA0B-158F-4124-900C-057158060B27")]
    unsafe trait IVirtualDesktopManagerInternal: IUnknown {
        unsafe fn get_count(&self, count: *mut u32) -> HRESULT;
        unsafe fn move_view_to_desktop(&self, view: *mut c_void, desktop: *mut c_void) -> HRESULT;
        unsafe fn can_move_view(&self, view: *mut c_void, can_move: *mut i32) -> HRESULT;
        unsafe fn get_current_desktop(&self, desktop: *mut *mut c_void) -> HRESULT;
        unsafe fn get_desktops(&self, desktops: *mut *mut c_void) -> HRESULT;
        unsafe fn get_adjacent_desktop(
            &self,
            from: *mut c_void,
            direction: u32,
            desktop: *mut *mut c_void,
        ) -> HRESULT;
        unsafe fn switch_desktop(&self, desktop: *mut c_void) -> HRESULT;
    }

    /// The same object on 23H2.
    #[windows::core::interface("53F5CA0B-158F-4124-900C-057158060B27")]
    unsafe trait IVirtualDesktopManagerInternal23H2: IVirtualDesktopManagerInternal {
        unsafe fn create_desktop(&self, desktop: *mut *mut c_void) -> HRESULT;
    }

    /// The same object on 24H2 and later.
    #[windows::core::interface("53F5CA0B-158F-4124-900C-057158060B27")]
    unsafe trait IVirtualDesktopManagerInternal24H2: IVirtualDesktopManagerInternal {
        unsafe fn switch_desktop_and_move_view(&self, desktop: *mut c_void) -> HRESULT;
        unsafe fn create_desktop(&self, desktop: *mut *mut c_void) -> HRESULT;
        unsafe fn move_desktop(&self, desktop: *mut c_void, index: u32) -> HRESULT;
        unsafe fn remove_desktop(&self, desktop: *mut c_void, fallback: *mut c_void) -> HRESULT;
    }

    #[windows::core::interface("3F07F4BE-B107-441A-AF0F-39D82529072C")]
    unsafe trait IVirtualDesktop: IUnknown {
        unsafe fn is_view_visible(&self, view: *mut c_void, visible: *mut i32) -> HRESULT;
        unsafe fn get_id(&self, id: *mut GUID) -> HRESULT;
        unsafe fn get_name(&self, name: *mut HSTRING) -> HRESULT;
    }

    #[windows::core::interface("1841C6D7-4F9D-42C0-AF41-8747538F10E5")]
    unsafe trait IApplicationViewCollection: IUnknown {
        unsafe fn get_views(&self, views: *mut *mut c_void) -> HRESULT;
        unsafe fn get_views_by_z_order(&self, views: *mut *mut c_void) -> HRESULT;
        unsafe fn get_views_by_app_id(
            &self,
            app_id: *const u16,
            views: *mut *mut c_void,
        ) -> HRESULT;
        unsafe fn get_view_for_hwnd(&self, window: HWND, view: *mut *mut c_void) -> HRESULT;
    }

    /// Where a window goes.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Target {
        Beside(Direction),
        Desktop(GUID),
        New,
    }

    #[derive(Clone, Debug)]
    pub struct Desktop {
        pub id: GUID,
        pub name: String,
        pub current: bool,
    }

    pub struct Com(bool);

    impl Com {
        pub fn enter() -> Self {
            Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Connected for each use. Explorer can restart, and a kept pointer would go dead with it.
    fn connect() -> Result<(IServiceProvider, IVirtualDesktopManagerInternal), String> {
        let shell: IServiceProvider =
            unsafe { CoCreateInstance(&IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER) }
                .map_err(|error| format!("Windows Explorer did not answer: {error}"))?;
        let manager = unsafe { shell.QueryService(&MANAGER_SERVICE) }.map_err(|error| {
            format!("This version of Windows does not let another app move windows: {error}")
        })?;
        Ok((shell, manager))
    }

    pub fn desktop_count() -> Result<u32, String> {
        let _com = Com::enter();
        let (_, manager) = connect()?;
        let mut count = 0;
        unsafe { manager.get_count(&mut count) }
            .ok()
            .map_err(|error| format!("Couldn't count the desktops: {error}"))?;
        Ok(count)
    }

    /// Every desktop `window` can go to, in order. None when it cannot be moved at all.
    pub fn desktops_for(window: isize) -> Result<Option<Vec<Desktop>>, String> {
        let _com = Com::enter();
        let (shell, manager) = connect()?;
        if movable_view(&shell, &manager, window)?.is_none() {
            return Ok(None);
        }
        let current = id_of(&current_desktop(&manager)?)?;
        let mut desktops = Vec::new();
        for (index, desktop) in all_desktops(&manager)?.iter().enumerate() {
            let id = id_of(desktop)?;
            let mut name = HSTRING::new();
            // Windows numbers a desktop that has no name, and leaves the name empty.
            let named = unsafe { desktop.get_name(&mut name) }.is_ok() && !name.is_empty();
            desktops.push(Desktop {
                id,
                name: if named {
                    name.to_string_lossy()
                } else {
                    format!("Desktop {}", index + 1)
                },
                current: id == current,
            });
        }
        Ok(Some(desktops))
    }

    /// False when there is nowhere to go: the first or last desktop, the desktop it is already on,
    /// or a window that belongs to the desktop itself, such as the taskbar.
    pub fn move_window(window: isize, target: Target) -> Result<bool, String> {
        let _com = Com::enter();
        let (shell, manager) = connect()?;
        let Some(view) = movable_view(&shell, &manager, window)? else {
            return Ok(false);
        };
        let current = current_desktop(&manager)?;
        let desktop = match target {
            Target::Beside(direction) => {
                let side = match direction {
                    Direction::Previous => 3,
                    Direction::Next => 4,
                };
                received(|out| unsafe { manager.get_adjacent_desktop(current.as_raw(), side, out) })
                    .and_then(|desktop| desktop.cast().ok())
            }
            Target::Desktop(id) if id == id_of(&current)? => None,
            Target::Desktop(id) => all_desktops(&manager)?
                .into_iter()
                .find(|desktop| id_of(desktop) == Ok(id)),
            Target::New => Some(create_desktop(&manager)?),
        };
        let Some(desktop) = desktop else {
            return Ok(false);
        };
        unsafe { manager.move_view_to_desktop(view.as_raw(), desktop.as_raw()) }
            .ok()
            .map_err(|error| format!("Windows refused the move: {error}"))?;
        Ok(true)
    }

    /// The object Explorer moves for this window, if it may leave its desktop.
    fn movable_view(
        shell: &IServiceProvider,
        manager: &IVirtualDesktopManagerInternal,
        window: isize,
    ) -> Result<Option<IUnknown>, String> {
        let views: IApplicationViewCollection =
            unsafe { shell.QueryService(&IApplicationViewCollection::IID) }
                .map_err(|error| format!("Couldn't list the open windows: {error}"))?;
        let window = HWND(window as *mut c_void);
        // A dialog has no view of its own. It moves with the window that opened it.
        let Some(view) = view_of(&views, unsafe { GetAncestor(window, GA_ROOT) })
            .or_else(|| view_of(&views, unsafe { GetAncestor(window, GA_ROOTOWNER) }))
        else {
            return Ok(None);
        };
        let mut can_move = 0;
        unsafe { manager.can_move_view(view.as_raw(), &mut can_move) }
            .ok()
            .map_err(|error| format!("Couldn't check that window: {error}"))?;
        Ok((can_move != 0).then_some(view))
    }

    fn current_desktop(
        manager: &IVirtualDesktopManagerInternal,
    ) -> Result<IVirtualDesktop, String> {
        received(|out| unsafe { manager.get_current_desktop(out) })
            .and_then(|desktop| desktop.cast().ok())
            .ok_or_else(|| "Couldn't read the current desktop.".into())
    }

    fn all_desktops(
        manager: &IVirtualDesktopManagerInternal,
    ) -> Result<Vec<IVirtualDesktop>, String> {
        let failed = |error: windows::core::Error| format!("Couldn't list the desktops: {error}");
        let list: IObjectArray = received(|out| unsafe { manager.get_desktops(out) })
            .ok_or_else(|| "Couldn't list the desktops.".to_string())?
            .cast()
            .map_err(failed)?;
        let count = unsafe { list.GetCount() }.map_err(failed)?;
        (0..count)
            .map(|index| unsafe { list.GetAt(index) }.map_err(failed))
            .collect()
    }

    fn id_of(desktop: &IVirtualDesktop) -> Result<GUID, String> {
        let mut id = GUID::zeroed();
        unsafe { desktop.get_id(&mut id) }
            .ok()
            .map_err(|error| format!("Couldn't identify a desktop: {error}"))?;
        Ok(id)
    }

    fn create_desktop(manager: &IVirtualDesktopManagerInternal) -> Result<IVirtualDesktop, String> {
        let failed = |error: windows::core::Error| format!("Couldn't add a desktop: {error}");
        let created = match windows_build() {
            26100.. => {
                let manager: IVirtualDesktopManagerInternal24H2 = manager.cast().map_err(failed)?;
                received(|out| unsafe { manager.create_desktop(out) })
            }
            22621..=22999 => {
                let manager: IVirtualDesktopManagerInternal23H2 = manager.cast().map_err(failed)?;
                received(|out| unsafe { manager.create_desktop(out) })
            }
            build => {
                return Err(format!(
                    "This app cannot add a desktop on Windows build {build}."
                ));
            }
        };
        created
            .and_then(|desktop| desktop.cast().ok())
            .ok_or_else(|| "Windows did not add a desktop.".into())
    }

    fn windows_build() -> u32 {
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuild"))
            .ok()
            .and_then(|build| build.parse().ok())
            .unwrap_or(0)
    }

    /// Takes away a desktop a live test added. Its windows go to the current one.
    #[cfg(test)]
    pub fn remove_desktop(id: GUID) -> Result<(), String> {
        assert!(windows_build() >= 26100, "the slot differs before 24H2");
        let _com = Com::enter();
        let (_, manager) = connect()?;
        let current = current_desktop(&manager)?;
        let desktop = all_desktops(&manager)?
            .into_iter()
            .find(|desktop| id_of(desktop) == Ok(id))
            .ok_or("that desktop is already gone")?;
        let manager: IVirtualDesktopManagerInternal24H2 =
            manager.cast().map_err(|error| error.to_string())?;
        unsafe { manager.remove_desktop(desktop.as_raw(), current.as_raw()) }
            .ok()
            .map_err(|error| error.to_string())
    }

    fn view_of(views: &IApplicationViewCollection, window: HWND) -> Option<IUnknown> {
        if window.0.is_null() {
            return None;
        }
        received(|out| unsafe { views.get_view_for_hwnd(window, out) })
    }

    /// Takes ownership of the object a call hands back.
    fn received(call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Option<IUnknown> {
        let mut raw = std::ptr::null_mut();
        let result = call(&mut raw);
        if raw.is_null() {
            return None;
        }
        let object = unsafe { IUnknown::from_raw(raw) };
        result.is_ok().then_some(object)
    }
}

/// A throwaway window for the live tests.
#[cfg(all(test, windows))]
mod live {
    use std::process::{Child, Command};
    use std::time::Duration;

    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;

    pub struct CharacterMap {
        process: Child,
        pub window: isize,
    }

    impl CharacterMap {
        pub fn open() -> Self {
            let process = Command::new("charmap.exe").spawn().unwrap();
            let mut opened = Self { process, window: 0 };
            let mut found = (opened.process.id(), 0isize);
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(200));
                let _ = unsafe { EnumWindows(Some(find), LPARAM(&mut found as *mut _ as isize)) };
                if found.1 != 0 {
                    break;
                }
            }
            assert_ne!(found.1, 0, "Character Map did not open");
            opened.window = found.1;
            std::thread::sleep(Duration::from_millis(500));
            opened
        }

        pub fn window(&self) -> HWND {
            HWND(self.window as *mut _)
        }
    }

    impl Drop for CharacterMap {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    unsafe extern "system" fn find(window: HWND, data: LPARAM) -> BOOL {
        let wanted = unsafe { &mut *(data.0 as *mut (u32, isize)) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid == wanted.0 && unsafe { IsWindowVisible(window) }.as_bool() {
            wanted.1 = window.0 as isize;
            return BOOL(0);
        }
        BOOL(1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, Mods, Scrolled, VirtualDesktopsFile, Wheel, claims, direction_of};

    const NONE: Mods = Mods {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    };
    const WIN: Mods = Mods { win: true, ..NONE };

    #[test]
    fn an_old_file_without_the_section_gets_the_defaults() {
        let mut file: VirtualDesktopsFile = serde_json::from_str("{}").unwrap();
        file.normalize();
        assert_eq!(file, VirtualDesktopsFile::default());
        assert!(!file.reverse_scroll);
        assert_eq!(file.move_previous_hotkey, "Ctrl+Shift+Win+Left");
        assert_eq!(file.move_next_hotkey, "Ctrl+Shift+Win+Right");
    }

    #[test]
    fn bad_or_matching_hotkeys_fall_back() {
        let mut file: VirtualDesktopsFile = serde_json::from_str(
            r#"{"reverseScroll":true,"movePreviousHotkey":"Left","moveNextHotkey":"alt+win+n"}"#,
        )
        .unwrap();
        file.normalize();
        assert!(file.reverse_scroll);
        assert_eq!(file.move_previous_hotkey, "Ctrl+Shift+Win+Left");
        assert_eq!(file.move_next_hotkey, "Alt+Win+N");

        file.move_previous_hotkey = "Alt+Win+N".into();
        file.normalize();
        assert_eq!(file.move_previous_hotkey, "Ctrl+Shift+Win+Left");
        assert_eq!(file.move_next_hotkey, "Ctrl+Shift+Win+Right");
    }

    #[test]
    fn a_bad_menu_spot_falls_back() {
        let mut file: VirtualDesktopsFile =
            serde_json::from_str(r#"{"dragMenu":false,"dragEdge":"corner","dragPosition":900}"#)
                .unwrap();
        file.normalize();
        assert!(!file.drag_menu);
        assert_eq!(file.drag_edge, "right");
        assert_eq!(file.drag_position, 100);

        // A value of the wrong kind resets this section and leaves the settings file readable.
        let broken = serde_json::json!({ "dragPosition": "middle" });
        assert_eq!(
            super::deserialize_file(broken).unwrap(),
            VirtualDesktopsFile::default()
        );
    }

    #[test]
    fn wheel_up_is_previous_until_reversed() {
        assert_eq!(direction_of(120, false), Direction::Previous);
        assert_eq!(direction_of(-120, false), Direction::Next);
        assert_eq!(direction_of(120, true), Direction::Next);
        assert_eq!(direction_of(-120, true), Direction::Previous);
    }

    #[test]
    fn only_the_two_wheel_shortcuts_are_claimed() {
        assert!(claims(NONE, true, true, || true));
        assert!(!claims(NONE, true, true, || false));
        assert!(claims(WIN, true, true, || false));
        assert!(!claims(WIN, false, true, || false));
        assert!(!claims(NONE, true, false, || true));
        for extra in [
            Mods { ctrl: true, ..WIN },
            Mods { alt: true, ..WIN },
            Mods { shift: true, ..WIN },
            Mods { ctrl: true, ..NONE },
        ] {
            assert!(!claims(extra, true, true, || true));
        }
    }

    #[test]
    fn small_steps_add_up_to_a_notch() {
        let mut wheel = Wheel::new();
        let notches: Vec<bool> = (0..4)
            .map(|i| wheel.push(30, 1000 + i * 10).notch)
            .collect();
        assert_eq!(notches, [false, false, false, true]);
    }

    #[test]
    fn a_turn_back_or_a_pause_drops_the_partial_notch() {
        let mut wheel = Wheel::new();
        assert!(!wheel.push(90, 1000).notch);
        assert!(!wheel.push(-90, 1010).notch);
        assert!(wheel.push(-30, 1020).notch);

        let mut wheel = Wheel::new();
        assert!(!wheel.push(90, 1000).notch);
        assert_eq!(
            wheel.push(90, 2000),
            Scrolled {
                began: true,
                notch: false
            }
        );
    }

    #[test]
    fn a_fast_spin_switches_at_a_steady_pace() {
        let mut wheel = Wheel::new();
        let switched = (0..10)
            .filter(|i| wheel.push(-120, 1000 + i * 30).notch)
            .count();
        assert_eq!(switched, 2);
        // The tick count wraps after 49 days.
        let mut wheel = Wheel::new();
        assert!(wheel.push(120, u32::MAX - 10).notch);
        assert!(!wheel.push(120, 20).notch);
        assert!(wheel.push(120, 200).notch);
    }

    /// Opens Character Map, moves it to a neighboring desktop, and closes it. Needs two desktops.
    /// Run with `cargo test --lib live_move -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "moves a real window on this computer"]
    fn live_move() {
        use std::time::Duration;
        use windows::Win32::System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        };
        use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

        use super::shell::Target;

        let count = super::shell::desktop_count().unwrap();
        println!("desktops: {count}");
        assert!(count > 1, "add a second desktop first");
        let opened = super::live::CharacterMap::open();

        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let manager: IVirtualDesktopManager =
            unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.unwrap();
        let window = opened.window();
        let here = || {
            unsafe { manager.IsWindowOnCurrentVirtualDesktop(window) }
                .unwrap()
                .as_bool()
        };
        let in_front = || unsafe { GetForegroundWindow() } == window;
        assert!(here());
        // The hotkey always acts on the window in front, so put this one there. Windows only
        // allows that from the process that sent the latest input.
        crate::hotkeys::tap_mask_key();
        unsafe {
            let _ = SetForegroundWindow(window);
        }
        std::thread::sleep(Duration::from_millis(200));
        assert!(in_front(), "Character Map did not take focus");

        let moved = super::input::move_window(opened.window, Target::Beside(Direction::Previous))
            .unwrap()
            || super::input::move_window(opened.window, Target::Beside(Direction::Next)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        println!(
            "moved: {moved}, still here: {}, still in front: {}",
            here(),
            in_front()
        );
        assert!(moved);
        assert!(!here());
        assert!(!in_front(), "the moved window kept the keyboard");
    }

    /// Scrolls to a neighboring desktop and back, with Win held and then over the taskbar. Needs
    /// two desktops. Run with `cargo test --lib live_scroll -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "switches desktops on this computer"]
    fn live_scroll() {
        use std::time::Duration;
        use windows::Win32::Foundation::{POINT, RECT};
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VK_LWIN,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetCursorPos, GetWindowRect, SetCursorPos,
        };
        use windows::core::w;

        fn current() -> Vec<u8> {
            winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
                .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops")
                .and_then(|key| key.get_raw_value("CurrentVirtualDesktop"))
                .unwrap()
                .bytes
        }
        fn send(input: INPUT) {
            unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        }
        fn wheel(delta: i32, with_win: bool) -> Vec<u8> {
            if with_win {
                send(super::input::key(VK_LWIN, true, false));
                std::thread::sleep(Duration::from_millis(60));
            }
            send(INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        mouseData: delta as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        ..Default::default()
                    },
                },
            });
            std::thread::sleep(Duration::from_millis(250));
            if with_win {
                send(super::input::key(VK_LWIN, true, true));
            }
            std::thread::sleep(Duration::from_millis(700));
            current()
        }

        assert!(
            super::shell::desktop_count().unwrap() > 1,
            "add a second desktop first"
        );
        super::input::spawn();
        super::input::set_scroll(&VirtualDesktopsFile::default());
        std::thread::sleep(Duration::from_millis(300));

        let mut cursor = POINT::default();
        let mut bar = RECT::default();
        unsafe {
            GetCursorPos(&mut cursor).unwrap();
            GetWindowRect(FindWindowW(w!("Shell_TrayWnd"), None).unwrap(), &mut bar).unwrap();
        }
        let start = current();
        let mut results = Vec::new();
        for with_win in [true, false] {
            if !with_win {
                let _ = unsafe { SetCursorPos(bar.left + 4, (bar.top + bar.bottom) / 2) };
                std::thread::sleep(Duration::from_millis(100));
            }
            // Down goes to the next desktop, or nowhere from the last one. Then up goes back.
            let mut steps = [-120, 120];
            let mut away = wheel(steps[0], with_win);
            if away == start {
                steps.reverse();
                away = wheel(steps[0], with_win);
            }
            let back = wheel(steps[1], with_win);
            println!(
                "win: {with_win}, left: {}, came back: {}",
                away != start,
                back == start
            );
            results.push((away != start, back == start));
        }
        let _ = unsafe { SetCursorPos(cursor.x, cursor.y) };
        assert_eq!(results, [(true, true), (true, true)]);
    }
}
