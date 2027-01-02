//! Hears from Windows when something is plugged in or out.

use std::ffi::c_void;
use std::ptr;

use anyhow::{Result, ensure};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
    CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_0, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
    CM_Register_Notification, CR_SUCCESS, HCMNOTIFICATION,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;

type Tell = Box<dyn Fn() + Send + Sync>;

/// Calls `tell` each time a keyboard, a mouse or the like comes or goes, for as long as the
/// app runs. It has to be quick: Windows waits for it.
pub fn watch_plugs(tell: impl Fn() + Send + Sync + 'static) -> Result<()> {
    unsafe extern "system" fn changed(
        _: HCMNOTIFICATION,
        tell: *const c_void,
        what: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        let (came, went) = (
            CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
            CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL,
        );
        if [came, went].contains(&what) {
            // SAFETY: the box that was registered below, which is freed only if that failed.
            // Any thread may call what is in it.
            unsafe { (*tell.cast::<Tell>())() };
        }
        ERROR_SUCCESS
    }
    let filter = CM_NOTIFY_FILTER {
        cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        u: CM_NOTIFY_FILTER_0 {
            DeviceInterface: CM_NOTIFY_FILTER_0_0 {
                ClassGuid: GUID_DEVINTERFACE_HID,
            },
        },
        ..CM_NOTIFY_FILTER::default()
    };
    let tell: *mut Tell = Box::into_raw(Box::new(Box::new(tell)));
    let mut handle = ptr::null_mut();
    // SAFETY: the filter says how large it is, and is only read during the call. `tell` lives
    // as long as the app, as does the callback, which has the required signature.
    let told =
        unsafe { CM_Register_Notification(&filter, tell.cast(), Some(changed), &mut handle) };
    if told != CR_SUCCESS {
        // SAFETY: made above, and as nothing was registered, nobody else has it.
        drop(unsafe { Box::from_raw(tell) });
    }
    ensure!(
        told == CR_SUCCESS,
        "Windows does not tell what is plugged in (error {told})"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_tells_what_is_plugged_in() {
        watch_plugs(|| ()).unwrap();
    }
}
