//! Rests a webview while its window is hidden or minimized.
//!
//! Hiding a Tauri window does not tell WebView2. The page still counts itself
//! as visible, so it keeps drawing and its live pages keep polling from the
//! tray. This follows the window and passes the change on. After a short wait
//! it also asks WebView2 to give memory back.
//!
//! A minimized page stays visible to itself, because Record and Present
//! minimize the main window while they work.

/// Reopening the launcher straight away should not have to load memory back in.
#[cfg(windows)]
const TRIM_AFTER_MS: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    Awake,
    Minimized,
    Hidden,
}

fn rest_for(visible: bool, minimized: bool, busy: bool) -> Rest {
    if busy {
        Rest::Awake
    } else if !visible {
        Rest::Hidden
    } else if minimized {
        Rest::Minimized
    } else {
        Rest::Awake
    }
}

/// Follows `window` until it is destroyed. Call it once, after the window is built.
pub fn follow(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let raw = hwnd.0 as isize;
        // The controller and the subclass both belong to the window's own thread.
        if let Err(error) = window.with_webview(move |webview| {
            win::attach(raw, webview.controller());
        }) {
            eprintln!("ce-desktop-tools could not follow a window: {error}");
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
mod win {
    use std::cell::Cell;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19, ICoreWebView2Controller,
    };
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        InSendMessage, IsIconic, IsWindowVisible, KillTimer, PostMessageW, SWP_HIDEWINDOW,
        SWP_SHOWWINDOW, SetTimer, WINDOWPOS, WM_APP, WM_NCDESTROY, WM_SIZE, WM_TIMER,
        WM_WINDOWPOSCHANGED,
    };
    use windows_core_webview::Interface;

    use super::{Rest, TRIM_AFTER_MS, rest_for};

    const SUBCLASS_ID: usize = 0xCE70_0912;
    const TIMER_ID: usize = 0xCE70_0912;
    const SETTLE: u32 = WM_APP + 0x391;

    struct Followed {
        controller: ICoreWebView2Controller,
        rest: Cell<Rest>,
        trimmed: Cell<bool>,
    }

    pub fn attach(raw: isize, controller: ICoreWebView2Controller) {
        let hwnd = HWND(raw as *mut _);
        let followed = Box::into_raw(Box::new(Followed {
            controller,
            rest: Cell::new(Rest::Awake),
            trimmed: Cell::new(false),
        }));
        unsafe {
            if SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, followed as usize).as_bool() {
                settle(hwnd, &*followed);
            } else {
                drop(Box::from_raw(followed));
            }
        }
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        // Freed in WM_NCDESTROY, the last message a window gets.
        let followed = data as *mut Followed;
        unsafe {
            match message {
                // ShowWindow and SetWindowPos both end here. WM_SHOWWINDOW skips the second.
                WM_WINDOWPOSCHANGED => {
                    let position = lparam.0 as *const WINDOWPOS;
                    if !position.is_null()
                        && ((*position).flags.contains(SWP_SHOWWINDOW)
                            || (*position).flags.contains(SWP_HIDEWINDOW))
                    {
                        changed(hwnd, &*followed);
                    }
                }
                WM_SIZE => changed(hwnd, &*followed),
                SETTLE => {
                    settle(hwnd, &*followed);
                    return LRESULT(0);
                }
                WM_TIMER if wparam.0 == TIMER_ID => {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                    timed(hwnd, &*followed);
                    return LRESULT(0);
                }
                WM_NCDESTROY => {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                    let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
                    drop(Box::from_raw(followed));
                }
                _ => {}
            }
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
    }

    /// COM refuses calls made while another thread waits on this message, and
    /// Pantherbar places its window from a worker thread. Those wait their turn.
    fn changed(hwnd: HWND, followed: &Followed) {
        unsafe {
            if InSendMessage().as_bool() {
                let _ = PostMessageW(Some(hwnd), SETTLE, WPARAM(0), LPARAM(0));
            } else {
                settle(hwnd, followed);
            }
        }
    }

    fn current(hwnd: HWND, busy: bool) -> Rest {
        unsafe {
            rest_for(
                IsWindowVisible(hwnd).as_bool(),
                IsIconic(hwnd).as_bool(),
                busy,
            )
        }
    }

    fn settle(hwnd: HWND, followed: &Followed) {
        // A camera export draws each frame in the page, so it needs a live page.
        let busy = crate::record::exporting();
        let rest = current(hwnd, busy);
        let before = followed.rest.replace(rest);
        if (before == Rest::Hidden) != (rest == Rest::Hidden) {
            unsafe {
                let _ = followed.controller.SetIsVisible(rest != Rest::Hidden);
            }
        }
        if rest == Rest::Awake {
            trim(followed, false);
        }
        unsafe {
            if rest == Rest::Awake && (!busy || current(hwnd, false) == Rest::Awake) {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
            } else if rest != before || busy {
                SetTimer(Some(hwnd), TIMER_ID, TRIM_AFTER_MS, None);
            }
        }
    }

    fn timed(hwnd: HWND, followed: &Followed) {
        settle(hwnd, followed);
        if followed.rest.get() != Rest::Awake {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
            }
            trim(followed, true);
        }
    }

    fn trim(followed: &Followed, low: bool) {
        if followed.trimmed.replace(low) == low {
            return;
        }
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // An older WebView2 runtime has no such setting. The page still rests.
        unsafe {
            if let Ok(core) = followed.controller.CoreWebView2()
                && let Ok(core) = core.cast::<ICoreWebView2_19>()
            {
                let _ = core.SetMemoryUsageTargetLevel(level);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Rest, rest_for};

    #[test]
    fn a_window_rests_only_when_nobody_can_see_it() {
        assert_eq!(rest_for(true, false, false), Rest::Awake);
        assert_eq!(rest_for(true, true, false), Rest::Minimized);
        assert_eq!(rest_for(false, false, false), Rest::Hidden);
        assert_eq!(rest_for(false, true, false), Rest::Hidden);
    }

    #[test]
    fn an_export_keeps_the_page_awake() {
        assert_eq!(rest_for(false, false, true), Rest::Awake);
        assert_eq!(rest_for(true, true, true), Rest::Awake);
    }
}
