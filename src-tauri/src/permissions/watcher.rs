//! Wakes on a change anywhere under the consent store and runs the rules.
//! Without that notice it checks every two seconds.

use std::time::Duration;

use super::Permissions;

const POLL: Duration = Duration::from_secs(2);
/// Windows reports every change, so this only covers a report that never came.
const SAFETY_POLL: Duration = Duration::from_secs(30);

pub fn spawn(permissions: Permissions) {
    let _ = std::thread::Builder::new()
        .name("permissions".into())
        .spawn(move || {
            let mut notifier = Notifier::open();
            loop {
                match notifier.as_mut() {
                    Some(notifier) => notifier.wait(),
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
    fn arm(&mut self) {
        use windows::Win32::System::Registry::{
            REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RegNotifyChangeKeyValue,
        };

        if !self.armed {
            unsafe {
                self.armed = RegNotifyChangeKeyValue(
                    self.key,
                    true,
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                    Some(self.event),
                    true,
                )
                .is_ok();
            }
        }
    }

    fn wait(&mut self) {
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::System::Threading::WaitForSingleObject;

        self.arm();
        if !self.armed {
            std::thread::sleep(POLL);
            return;
        }
        let limit = SAFETY_POLL.as_millis() as u32;
        if unsafe { WaitForSingleObject(self.event, limit) } == WAIT_OBJECT_0 {
            self.armed = false;
            // Apps write start and stop times in bursts. One pass covers the burst.
            std::thread::sleep(Duration::from_millis(150));
            // Armed again before the rules read the store, so a change made
            // while they run starts another pass.
            self.arm();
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

    fn wait(&mut self) {
        std::thread::sleep(POLL);
    }
}
