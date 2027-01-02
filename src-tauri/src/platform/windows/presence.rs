//! Whether somebody is at the computer.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{mem, ptr};

use windows_sys::Win32::System::Power::{POWERBROADCAST_SETTING, PowerSettingRegisterNotification};
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;

use crate::platform::{Away, Clock};

static SCREEN_OFF: AtomicBool = AtomicBool::new(false);

pub struct Presence;

/// `DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS`.
#[repr(C)]
struct Subscription {
    callback: unsafe extern "system" fn(*const c_void, u32, *const c_void) -> u32,
    context: *const c_void,
}

impl Presence {
    pub fn new() -> Self {
        unsafe extern "system" fn changed(_: *const c_void, _: u32, news: *const c_void) -> u32 {
            // SAFETY: Windows passes the setting asked for below, whose data is
            // a number: 0 is off, 1 on and 2 dimmed.
            let state = unsafe { (*news.cast::<POWERBROADCAST_SETTING>()).Data[0] };
            SCREEN_OFF.store(state == 0, Ordering::Relaxed);
            0
        }
        let subscription = Subscription {
            callback: changed,
            context: ptr::null(),
        };
        let mut handle = ptr::null_mut();
        // SAFETY: Windows copies the subscription. It lasts as long as the app, as
        // does the callback. Windows calls it at once with how the screen is now.
        unsafe {
            PowerSettingRegisterNotification(
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_CALLBACK,
                (&raw const subscription).cast_mut().cast(),
                &mut handle,
            );
        }
        Self
    }

    pub fn read(&mut self) -> Away {
        Away {
            locked: locked().unwrap_or(false),
            screen_off: SCREEN_OFF.load(Ordering::Relaxed),
            idle: Some(idle()),
        }
    }
}

fn locked() -> Option<bool> {
    let (mut info, mut size) = (ptr::null_mut(), 0);
    // SAFETY: on success `info` points at a WTSINFOEXW, which is freed after a look.
    unsafe {
        let found = WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut size,
        );
        if found == 0 || info.is_null() {
            return None;
        }
        let whole = size as usize >= mem::size_of::<WTSINFOEXW>();
        let locked = whole && {
            let session = &(*info.cast::<WTSINFOEXW>()).Data.WTSInfoExLevel1;
            session.SessionFlags as u32 == WTS_SESSIONSTATE_LOCK
        };
        WTSFreeMemory(info.cast());
        Some(locked)
    }
}

fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: plain queries; `last` says how large it is.
    let ms = unsafe {
        match GetLastInputInfo(&mut last) {
            0 => 0,
            // Both start again from zero after 49 days.
            _ => GetTickCount().wrapping_sub(last.dwTime),
        }
    };
    Duration::from_millis(ms.into())
}

/// The time here and now.
pub fn clock() -> Clock {
    // SAFETY: a plain query that fills in the time.
    let now = unsafe {
        let mut now = mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    Clock {
        year: now.wYear,
        month: now.wMonth as u8,
        day: now.wDay as u8,
        hour: now.wHour as u8,
        minute: now.wMinute as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_whether_somebody_is_there() {
        let away = Presence::new().read();
        println!("{away:?}, and {:?}", clock());
        assert!(away.idle.is_some());
        let now = clock();
        assert!((1..=12).contains(&now.month) && (1..=31).contains(&now.day));
    }
}
