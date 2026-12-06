//! Wakes on a change anywhere under the consent store, or every two seconds,
//! and runs the rules.

use std::time::Duration;

use super::Permissions;

const POLL: Duration = Duration::from_secs(2);

pub fn spawn(permissions: Permissions) {
    let _ = std::thread::Builder::new()
        .name("permissions".into())
        .spawn(move || {
            let mut notifier = Notifier::open();
            loop {
                match notifier.as_mut() {
                    Some(notifier) => notifier.wait(POLL),
                    None => std::thread::sleep(POLL),
                }
                permissions.enforce();
            }
        });
}

#[cfg(windows)]
struct Notifier {
    key: windows::Win32::System::Registry::HKEY,
    event: windows::Win32::Foundation::HANDLE,
    armed: bool,
}

#[cfg(windows)]
impl Notifier {
    fn open() -> Option<Self> {
        use windows::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, RegOpenKeyExW,
        };
        use windows::Win32::System::Threading::CreateEventW;
        use windows::core::{HSTRING, PCWSTR};

        let path = HSTRING::from(super::consent::ROOT);
        let mut key = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                KEY_NOTIFY,
                &mut key,
            )
            .is_err()
            {
                return None;
            }
            let event = CreateEventW(None, false, false, PCWSTR::null()).ok()?;
            Some(Self {
                key,
                event,
                armed: false,
            })
        }
    }

    /// Registration fires once, so it is renewed only after it fired.
    fn wait(&mut self, timeout: Duration) {
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::System::Registry::{
            REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RegNotifyChangeKeyValue,
        };
        use windows::Win32::System::Threading::WaitForSingleObject;

        unsafe {
            if !self.armed {
                self.armed = RegNotifyChangeKeyValue(
                    self.key,
                    true,
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                    Some(self.event),
                    true,
                )
                .is_ok();
            }
            if !self.armed {
                std::thread::sleep(timeout);
                return;
            }
            if WaitForSingleObject(self.event, timeout.as_millis() as u32) == WAIT_OBJECT_0 {
                self.armed = false;
                // Apps write start and stop times in bursts. One pass covers the burst.
                std::thread::sleep(Duration::from_millis(150));
            }
        }
    }
}

#[cfg(windows)]
impl Drop for Notifier {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Registry::RegCloseKey;
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

#[cfg(not(windows))]
struct Notifier;

#[cfg(not(windows))]
impl Notifier {
    fn open() -> Option<Self> {
        None
    }

    fn wait(&mut self, timeout: Duration) {
        std::thread::sleep(timeout);
    }
}
