//! Raw HID access to VIA keyboards.
//!
//! VIA uses a vendor-defined HID interface (usage page 0xFF60, usage 0x61) and
//! fixed 32-byte reports. Every request gets one reply that starts with the same
//! command id, or with 0xFF when the firmware does not know the command.

use std::ffi::CString;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice, HidError};
use serde::Serialize;

use crate::lock;

pub const REPORT_SIZE: usize = 32;
pub const UNHANDLED: u8 = 0xFF;
const VIA_USAGE_PAGE: u16 = 0xFF60;
const VIA_USAGE: u16 = 0x61;
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
const PLUG_POLL: Duration = Duration::from_secs(1);

pub type Report = [u8; REPORT_SIZE];

/// A VIA keyboard that is plugged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
}

/// Anything that answers VIA commands. Lets the engine run against a fake in tests.
pub trait Via {
    fn request(&self, command: &[u8]) -> Result<Report>;
}

/// Lists the VIA interfaces of the keyboards that are plugged in.
pub fn list(api: &mut HidApi) -> Result<Vec<DeviceInfo>> {
    api.refresh_devices()?;
    Ok(api
        .device_list()
        .filter(|d| d.usage_page() == VIA_USAGE_PAGE && d.usage() == VIA_USAGE)
        .map(|d| DeviceInfo {
            path: d.path().to_string_lossy().into_owned(),
            vendor_id: d.vendor_id(),
            product_id: d.product_id(),
            name: d.product_string().unwrap_or("VIA keyboard").to_owned(),
        })
        .collect())
}

/// An open VIA keyboard.
pub struct Keyboard {
    device: HidDevice,
    pub info: DeviceInfo,
    opened_at: Instant,
}

impl Keyboard {
    pub fn open(api: &HidApi, info: DeviceInfo) -> Result<Self> {
        let path = CString::new(info.path.clone())?;
        let device = api
            .open_path(&path)
            .with_context(|| format!("could not open {}", info.name))?;
        Ok(Self {
            device,
            info,
            opened_at: Instant::now(),
        })
    }
}

impl Via for Keyboard {
    fn request(&self, command: &[u8]) -> Result<Report> {
        // hidapi expects the report id first; VIA's reports are unnumbered (id 0).
        let mut out = [0u8; REPORT_SIZE + 1];
        out[1..].copy_from_slice(&pad(command)?);
        self.device.write(&out)?;

        let deadline = Instant::now() + REPLY_TIMEOUT;
        let mut reply = [0u8; REPORT_SIZE];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                bail!("the keyboard did not answer command 0x{:02X}", command[0]);
            }
            let read = self
                .device
                .read_timeout(&mut reply, left.as_millis().max(1) as i32)?;
            // Skip stray reports, such as a late answer to an earlier request.
            if read > 0 && is_reply(command, &reply) {
                return Ok(reply);
            }
        }
    }
}

/// Pads a command to a full report.
pub fn pad(command: &[u8]) -> Result<Report> {
    if command.is_empty() || command.len() > REPORT_SIZE {
        bail!(
            "a VIA command must be 1-{REPORT_SIZE} bytes, got {}",
            command.len()
        );
    }
    let mut report = [0u8; REPORT_SIZE];
    report[..command.len()].copy_from_slice(command);
    Ok(report)
}

/// Whether `reply` answers `command`.
pub fn is_reply(command: &[u8], reply: &[u8]) -> bool {
    let (Some((&id, args)), Some((&answer, echo))) = (command.split_first(), reply.split_first())
    else {
        return false;
    };
    // Custom values echo their channel and id: a late answer about another
    // setting must not be taken for this one.
    let checked = if (0x07..=0x09).contains(&id) {
        args.len().min(2)
    } else {
        0
    };
    (answer == id || answer == UNHANDLED) && echo.get(..checked) == Some(&args[..checked])
}

/// The keyboard the app is connected to, shared by the UI and the background
/// engine. The lock also keeps their commands from interleaving.
#[derive(Default)]
pub struct Connection {
    keyboard: Mutex<Option<Keyboard>>,
    /// Kept apart, so asking which keyboard it is never waits for a command.
    info: Mutex<Option<DeviceInfo>>,
}

impl Connection {
    /// Check the model and issue the overlay request on the same connection,
    /// even if a different keyboard arrives between two monitor ticks.
    pub fn on_nut65<T>(&self, f: impl FnOnce(&dyn Via, Instant) -> Result<T>) -> Result<Option<T>> {
        let mut current = lock(&self.keyboard);
        let Some(k) = current
            .as_ref()
            .filter(|k| (k.info.vendor_id, k.info.product_id) == (0x342d, 0xe51a))
        else {
            return Ok(None);
        };
        let result = f(k, k.opened_at);
        if result.as_ref().is_err_and(|e| e.is::<HidError>()) {
            *current = None;
            *lock(&self.info) = None;
        }
        result.map(Some)
    }
    pub fn info(&self) -> Option<DeviceInfo> {
        lock(&self.info).clone()
    }

    pub fn set(&self, keyboard: Option<Keyboard>) {
        let mut current = lock(&self.keyboard);
        *lock(&self.info) = keyboard.as_ref().map(|k| k.info.clone());
        *current = keyboard;
    }
}

impl Via for Connection {
    fn request(&self, command: &[u8]) -> Result<Report> {
        let mut current = lock(&self.keyboard);
        let keyboard = current
            .as_ref()
            .ok_or_else(|| anyhow!("no keyboard is connected"))?;
        let reply = keyboard.request(command);
        // The device failed, not just stayed quiet: let go, so it is opened afresh.
        if reply.as_ref().is_err_and(|error| error.is::<HidError>()) {
            *current = None;
            *lock(&self.info) = None;
        }
        reply
    }
}

/// Keeps `connection` attached to a plugged-in keyboard: connects to the first
/// one found and lets go when it is unplugged. Calls `on_change` on every change.
pub fn watch(connection: Arc<Connection>, on_change: impl Fn(Option<DeviceInfo>) + Send + 'static) {
    thread::spawn(move || {
        let mut api = match HidApi::new() {
            Ok(api) => api,
            Err(error) => return eprintln!("HID is unavailable: {error}"),
        };
        let mut announced = None;
        loop {
            let present = list(&mut api).unwrap_or_default();
            if connection
                .info()
                .is_some_and(|info| !present.contains(&info))
            {
                connection.set(None);
            }
            if connection.info().is_none() {
                // Opening fails without permission (e.g. no udev rule on Linux); retry later.
                let opened = present
                    .into_iter()
                    .find_map(|info| Keyboard::open(&api, info).ok());
                connection.set(opened);
            }
            let now = connection.info();
            if now != announced {
                announced = now.clone();
                on_change(now);
            }
            thread::sleep(PLUG_POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_commands_to_a_full_report() {
        let report = pad(&[0x01, 0x02]).unwrap();
        assert_eq!(report[..3], [0x01, 0x02, 0x00]);
        assert_eq!(report.len(), REPORT_SIZE);
        assert!(pad(&[]).is_err());
        assert!(pad(&[0; REPORT_SIZE + 1]).is_err());
    }

    #[test]
    fn matches_replies_by_command_id() {
        assert!(is_reply(&[0x08, 3, 1], &[0x08, 3, 1, 200]));
        assert!(is_reply(&[0x08, 3, 1], &[UNHANDLED, 3, 1]));
        assert!(!is_reply(&[0x08, 3, 1], &[0x07, 3, 1]));
        assert!(!is_reply(&[0x08], &[]));
        // A late answer about another setting.
        assert!(!is_reply(&[0x08, 3, 1], &[0x08, 3, 2, 9]));
        assert!(is_reply(&[0x09, 3], &[0x09, 3]));
        // Other commands are matched by id alone.
        assert!(is_reply(&[0x02, 1], &[0x02, 0, 5]));
    }

    #[test]
    fn fails_without_a_keyboard() {
        let connection = Connection::default();
        assert!(connection.info().is_none());
        assert!(connection.request(&[0x01]).is_err());
    }
}
