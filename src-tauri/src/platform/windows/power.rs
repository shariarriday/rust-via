//! Locking the computer, sending it to sleep, and keeping it awake.

use std::time::Duration;
use std::{io, ptr, thread};

use anyhow::{Result, bail, ensure};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows_sys::Win32::System::Power::{
    GetPwrCapabilities, PowerCreateRequest, PowerRequestDisplayRequired,
    PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_CAPABILITIES, SetSuspendState,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcessToken, POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT,
    REASON_CONTEXT_0,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};
use windows_sys::w;

use crate::actions::Power;

pub fn power(what: Power) -> Result<()> {
    // SAFETY: plain calls without pointers.
    let done = unsafe {
        match what {
            Power::Lock => LockWorkStation() != 0,
            Power::Sleep => match way_to_sleep(&capabilities()?) {
                Some(Sleep::Suspend) => {
                    // Should this fail, Windows says below whether it goes without.
                    ask_for_sleep();
                    SetSuspendState(0, 0, 0) != 0
                }
                Some(Sleep::ScreenOff) => turn_screen_off(),
                None => bail!("this computer offers no way to sleep"),
            },
            Power::ScreenOff => turn_screen_off(),
        }
    };
    ensure!(done, "Windows refused: {}", io::Error::last_os_error());
    Ok(())
}

/// How a computer goes to sleep.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sleep {
    Suspend,
    /// With Modern Standby it refuses to be told to. Windows sends it to sleep once the time
    /// that the user chose for that is over, unless a program keeps it awake.
    ScreenOff,
}

/// Whether all that `Power::Sleep` can do here is to turn the screen off.
pub fn sleep_is_screen_off() -> bool {
    capabilities().is_ok_and(|can| way_to_sleep(&can) == Some(Sleep::ScreenOff))
}

fn way_to_sleep(can: &SYSTEM_POWER_CAPABILITIES) -> Option<Sleep> {
    if [can.SystemS1, can.SystemS2, can.SystemS3] != [0; 3] {
        return Some(Sleep::Suspend);
    }
    (can.AoAc != 0).then_some(Sleep::ScreenOff)
}

fn capabilities() -> Result<SYSTEM_POWER_CAPABILITIES> {
    let mut can = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: fills in the structure, which has the size Windows knows.
    let told = unsafe { GetPwrCapabilities(&mut can) != 0 };
    ensure!(told, "Windows refused: {}", io::Error::last_os_error());
    Ok(can)
}

/// Programs may send the computer to sleep, but have to say first that they want to.
fn ask_for_sleep() -> bool {
    let mut token = ptr::null_mut();
    let mut wish = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Attributes: SE_PRIVILEGE_ENABLED,
            ..LUID_AND_ATTRIBUTES::default()
        }],
    };
    // SAFETY: the name is a constant string, and `wish` has the one privilege it counts. The
    // token is that of this process, and is closed again.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) == 0 {
            return false;
        }
        let (known, none) = (&mut wish.Privileges[0].Luid, ptr::null_mut());
        let done = LookupPrivilegeValueW(ptr::null(), SE_SHUTDOWN_NAME, known) != 0
            && AdjustTokenPrivileges(token, 0, &wish, 0, none, ptr::null_mut()) != 0
            // It says yes, too, when the user may not do that.
            && GetLastError() == ERROR_SUCCESS;
        CloseHandle(token);
        done
    }
}

fn turn_screen_off() -> bool {
    /// Asks the screen to turn off, rather than to save power.
    const OFF: isize = 2;
    // Letting go of the key would turn it on again.
    thread::sleep(Duration::from_millis(700));
    // SAFETY: only posts a message.
    unsafe { PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, OFF) != 0 }
}

/// Keeps the computer awake for as long as it lives.
pub struct Awake(HANDLE);

// SAFETY: the handle belongs to this value alone, and any thread may close it.
unsafe impl Send for Awake {}

impl Awake {
    pub fn start() -> Result<Self> {
        let why = w!("rust-via was asked to keep the computer awake");
        // SAFETY: Windows copies the reason, which is a constant string. The
        // handle is closed by `drop`, also when a request fails.
        unsafe {
            let reason = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: why.cast_mut(),
                },
            };
            let request = PowerCreateRequest(&reason);
            ensure!(
                request != INVALID_HANDLE_VALUE,
                "Windows refused: {}",
                io::Error::last_os_error()
            );
            let this = Self(request);
            for need in [PowerRequestSystemRequired, PowerRequestDisplayRequired] {
                ensure!(
                    PowerSetRequest(request, need) != 0,
                    "Windows refused: {}",
                    io::Error::last_os_error()
                );
            }
            Ok(this)
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own. Closing it ends its requests.
        unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeps_in_the_way_the_computer_has() {
        let none = SYSTEM_POWER_CAPABILITIES::default();
        assert_eq!(way_to_sleep(&none), None);
        let suspends = SYSTEM_POWER_CAPABILITIES {
            SystemS3: 1,
            ..none
        };
        assert_eq!(way_to_sleep(&suspends), Some(Sleep::Suspend));
        let modern = SYSTEM_POWER_CAPABILITIES { AoAc: 1, ..none };
        assert_eq!(way_to_sleep(&modern), Some(Sleep::ScreenOff));
    }

    #[test]
    #[ignore = "allows itself to send the computer to sleep, but does not; run it by hand with --ignored"]
    fn may_ask_for_sleep() {
        assert!(ask_for_sleep());
    }

    #[test]
    fn windows_tells_how_this_computer_sleeps() {
        let way = way_to_sleep(&capabilities().unwrap());
        println!("way to sleep: {way:?}");
        assert_eq!(sleep_is_screen_off(), way == Some(Sleep::ScreenOff));
    }
}
