//! Locking the computer, sending it to sleep, and keeping it awake.

use std::time::Duration;
use std::{io, thread};

use anyhow::{Result, ensure};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Power::{
    PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
    SetSuspendState,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows_sys::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};
use windows_sys::w;

use crate::actions::Power;

pub fn power(what: Power) -> Result<()> {
    /// Asks the screen to turn off, rather than to save power.
    const OFF: isize = 2;
    if what == Power::ScreenOff {
        // Letting go of the key would turn it on again.
        thread::sleep(Duration::from_millis(700));
    }
    // SAFETY: plain calls without pointers.
    let done = unsafe {
        match what {
            Power::Lock => LockWorkStation() != 0,
            Power::Sleep => SetSuspendState(0, 0, 0) != 0,
            Power::ScreenOff => {
                PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, OFF) != 0
            }
        }
    };
    ensure!(done, "Windows refused: {}", io::Error::last_os_error());
    Ok(())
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
