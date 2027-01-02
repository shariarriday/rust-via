//! Raw HID access to VIA keyboards.
//!
//! VIA uses a vendor-defined HID interface (usage page 0xFF60, usage 0x61) and
//! fixed 32-byte reports. Every request gets one reply that starts with the same
//! command id, or with 0xFF when the firmware does not know the command.

mod bell;
mod driver;
pub mod keymap;
mod nut65;

use std::ffi::CString;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice, HidError};
use serde::{Deserialize, Serialize};

pub use bell::Bell;
pub use driver::{Backlight, KeyLights, Strip, driver_for, probe, qmk_hue};
pub use nut65::MAX_COLORS;

use crate::{lock, platform};

pub const REPORT_SIZE: usize = 32;
/// VIA's commands for custom values, addressed by channel and id.
pub const SET_VALUE: u8 = 0x07;
pub const GET_VALUE: u8 = 0x08;
/// Writes all values of a channel to the keyboard's memory.
pub const SAVE_VALUES: u8 = 0x09;
/// VIA's question every keyboard answers.
const GET_PROTOCOL_VERSION: u8 = 0x01;
/// The reply to a command the firmware does not know.
pub const UNHANDLED: u8 = 0xFF;
const VIA_USAGE_PAGE: u16 = 0xFF60;
const VIA_USAGE: u16 = 0x61;
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// How often to look for keyboards while one may be about to appear, or to let itself be opened.
const PLUG_POLL: Duration = Duration::from_secs(1);
/// How often to look although the system told of nothing new. Each look opens every HID device.
const SELDOM: Duration = Duration::from_secs(30);
/// How long a keyboard may take after the system told of it, until it can be used.
const SETTLING: Duration = Duration::from_secs(5);

pub type Report = [u8; REPORT_SIZE];

pub const NO_KEYBOARD: &str = "no keyboard is connected";

/// A VIA keyboard that is plugged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
    /// Tells two of one model apart. Most keyboards have none.
    pub serial: Option<String>,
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
            serial: d.serial_number().map(str::trim).and_then(non_empty),
        })
        .collect())
}

fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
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
        let keyboard = Self {
            device,
            info,
            opened_at: Instant::now(),
        };
        // On Windows, a keyboard that another program keeps to itself still opens, and
        // refuses only once it is talked to. One that just stays quiet is not refusing.
        match keyboard.request(&[GET_PROTOCOL_VERSION]) {
            Err(error) if error.is::<HidError>() => Err(error),
            _ => Ok(keyboard),
        }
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

/// A model of keyboard, by its USB ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub vendor_id: u16,
    pub product_id: u16,
}

impl DeviceInfo {
    pub fn model(&self) -> Model {
        Model {
            vendor_id: self.vendor_id,
            product_id: self.product_id,
        }
    }

    /// The UI learns a moment later than the core that another keyboard is in use. What it
    /// writes until then must not end up in that one, which may have been given the same path.
    pub fn expect(&self, path: &str, model: Model) -> Result<()> {
        if self.path != path || self.model() != model {
            bail!("another keyboard is in use now");
        }
        Ok(())
    }
}

/// Why no keyboard is in use, although there may be one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    /// The keyboard that cannot be opened; `None` when none can even be looked for.
    pub keyboard: Option<DeviceInfo>,
    /// In the system's own words.
    pub reason: String,
    /// What helps depends on the system: `linux` or `windows`.
    system: &'static str,
}

impl Refusal {
    fn new(keyboard: Option<DeviceInfo>, error: &anyhow::Error) -> Self {
        let reason = error.root_cause().to_string();
        Self {
            keyboard,
            reason: reason.trim_start_matches("hidapi error: ").to_owned(),
            system: std::env::consts::OS,
        }
    }

    #[cfg(test)]
    pub fn for_tests(keyboard: Option<DeviceInfo>, reason: &str) -> Self {
        Self::new(keyboard, &anyhow!("{reason}"))
    }
}

/// The keyboard the app is connected to, shared by the UI and the background
/// services. The lock also keeps their commands from interleaving.
#[derive(Default)]
pub struct Connection {
    keyboard: Mutex<Option<Keyboard>>,
    /// Kept apart, so asking about keyboards never waits for a command.
    known: Mutex<Known>,
    /// Rings when it is time to look for keyboards.
    bell: Bell,
}

#[derive(Default)]
struct Known {
    connected: Option<DeviceInfo>,
    present: Vec<DeviceInfo>,
    /// The keyboard to use when several are plugged in.
    preferred: Option<Model>,
    refusal: Option<Refusal>,
}

impl Known {
    /// The keyboards to try, best first: the preferred one, then the one in use.
    fn candidates(&self) -> Vec<DeviceInfo> {
        let mut found = self.present.clone();
        found.sort_by_key(|info| {
            let preferred = self.preferred.is_some_and(|model| info.model() == model);
            (!preferred, self.connected.as_ref() != Some(info))
        });
        found
    }
}

impl Connection {
    pub fn info(&self) -> Option<DeviceInfo> {
        lock(&self.known).connected.clone()
    }

    /// Every VIA keyboard that is plugged in.
    pub fn present(&self) -> Vec<DeviceInfo> {
        lock(&self.known).present.clone()
    }

    /// Why no keyboard is in use, if one was found that cannot be.
    pub fn refusal(&self) -> Option<Refusal> {
        lock(&self.known).refusal.clone()
    }

    /// Chooses the keyboard to use when several are plugged in.
    pub fn prefer(&self, model: Option<Model>) {
        lock(&self.known).preferred = model;
        self.bell.ring();
    }

    /// Runs several commands on one keyboard, with none in between. `None` when
    /// no keyboard is connected. The time it was opened tells connections apart.
    pub fn with<T>(
        &self,
        run: impl FnOnce(&dyn Via, &DeviceInfo, Instant) -> Result<T>,
    ) -> Result<Option<T>> {
        let mut current = lock(&self.keyboard);
        let Some(keyboard) = current.as_ref() else {
            return Ok(None);
        };
        let result = run(keyboard, &keyboard.info, keyboard.opened_at);
        // The device failed, not just stayed quiet: let go, so it is opened afresh.
        if result.as_ref().is_err_and(|error| error.is::<HidError>()) {
            *current = None;
            lock(&self.known).connected = None;
            self.bell.ring();
        }
        result.map(Some)
    }

    fn set(&self, keyboard: Option<Keyboard>) {
        let mut current = lock(&self.keyboard);
        lock(&self.known).connected = keyboard.as_ref().map(|k| k.info.clone());
        *current = keyboard;
    }
}

impl Via for Connection {
    fn request(&self, command: &[u8]) -> Result<Report> {
        self.with(|via, _, _| via.request(command))?
            .ok_or_else(|| anyhow!(NO_KEYBOARD))
    }
}

/// What is known about keyboards at some moment.
#[derive(Clone, PartialEq)]
pub struct Seen {
    /// The one in use.
    pub active: Option<DeviceInfo>,
    /// All that are plugged in.
    pub present: Vec<DeviceInfo>,
    pub refusal: Option<Refusal>,
}

/// Keeps `connection` attached to a plugged-in keyboard: connects to the best
/// one found and lets go when it is unplugged. Tells `on_change` what is known whenever
/// that changes.
pub fn watch(connection: Arc<Connection>, on_change: impl Fn(Seen) + Send + 'static) {
    let plugged = connection.clone();
    let told = platform::watch_plugs(move || plugged.bell.ring()).is_ok();
    thread::spawn(move || {
        let mut settled = Instant::now() + SETTLING;
        let mut api = None;
        let mut announced = None;
        let mut refused = None;
        loop {
            let refusal = match look(&mut api, &connection) {
                Ok(refusal) => refusal,
                Err(error) => Some(Refusal::new(None, &error)),
            };
            let in_use = connection.info();
            lock(&connection.known).refusal = complaint(&refusal, &refused, in_use.is_some());
            refused = refusal;

            let now = Some(Seen {
                active: in_use,
                present: connection.present(),
                refusal: connection.refusal(),
            });
            if now != announced {
                announced = now.clone();
                now.into_iter().for_each(&on_change);
            }
            let is_settled = refused.is_none() && Instant::now() > settled;
            if connection.bell.wait_for_all(pause(told, is_settled)) {
                settled = Instant::now() + SETTLING;
            }
        }
    });
}

/// What to tell about a keyboard that is refused: nothing while another one is in use. One that
/// was just plugged in is often refused for a moment, until the system has settled who may use
/// it, so it has to be the same as the time before.
fn complaint(
    now: &Option<Refusal>,
    before: &Option<Refusal>,
    has_keyboard: bool,
) -> Option<Refusal> {
    now.clone().filter(|_| now == before && !has_keyboard)
}

/// How long to wait before looking again. `told` says whether the system tells of what is
/// plugged in, and `is_settled` that nothing is expected to change by itself.
fn pause(told: bool, is_settled: bool) -> Duration {
    if told && is_settled {
        SELDOM
    } else {
        PLUG_POLL
    }
}

/// Looks for keyboards once, and connects to the best one that can be used. Returns why one that
/// comes before it cannot.
fn look(api: &mut Option<HidApi>, connection: &Connection) -> Result<Option<Refusal>> {
    let api = match api {
        Some(api) => api,
        None => api.insert(HidApi::new()?),
    };
    let found = list(api);
    let present = found.as_deref().unwrap_or_default().to_vec();
    if connection
        .info()
        .is_some_and(|info| !present.contains(&info))
    {
        connection.set(None);
    }
    let candidates = {
        let mut known = lock(&connection.known);
        known.present = present;
        known.candidates()
    };
    found?;
    let in_use = connection.info();
    let (opened, refusal) = open_best(candidates, in_use, |info| Keyboard::open(api, info));
    if opened.is_some() {
        connection.set(opened);
    }
    Ok(refusal)
}

/// Opens the first keyboard that can be, unless that is the one in use. Opening can fail,
/// for example without permission: then the next one is tried, and all of them again later.
/// Tells why the first one cannot be opened, also when another can.
fn open_best<T>(
    candidates: Vec<DeviceInfo>,
    in_use: Option<DeviceInfo>,
    open: impl Fn(DeviceInfo) -> Result<T>,
) -> (Option<T>, Option<Refusal>) {
    let mut refusal = None;
    for info in candidates {
        if in_use.as_ref() == Some(&info) {
            break;
        }
        match open(info.clone()) {
            Ok(keyboard) => return (Some(keyboard), refusal),
            Err(error) => _ = refusal.get_or_insert_with(|| Refusal::new(Some(info), &error)),
        }
    }
    (None, refusal)
}

/// A keyboard for tests.
#[cfg(test)]
pub mod fake {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use super::keymap::{
        GET_KEYBOARD_VALUE, GET_KEYMAP, GET_LAYER_COUNT, GET_PROTOCOL_VERSION, ROW_OFFSET, SWITCHES,
    };
    use super::*;

    /// Answers for the custom values and the keys it has, and logs every change to them.
    /// Like QMK it confirms brightness and colour while its lights are off, but ignores them.
    #[derive(Default)]
    pub struct FakeKeyboard {
        pub values: RefCell<HashMap<Vec<u8>, Vec<u8>>>,
        pub sets: RefCell<Vec<Vec<u8>>>,
        pub keys: RefCell<FakeKeys>,
        /// The commands it was sent, by id.
        asked: RefCell<Vec<u8>>,
        /// What a channel held each time it was saved.
        pub saved: RefCell<Vec<HashMap<Vec<u8>, Vec<u8>>>>,
        /// Commands that begin like this get no answer.
        pub silent: RefCell<Option<Vec<u8>>>,
        /// Its cable is out.
        pub gone: Cell<bool>,
        /// Rounds brightness as QMK does for the NUT65, whose highest is 160.
        pub rounds: Cell<bool>,
    }

    const HIGHEST: u16 = 160;

    #[derive(Default)]
    pub struct FakeKeys {
        /// The VIA protocol it speaks.
        pub version: u16,
        pub cols: usize,
        /// Keycodes by layer, row after row. Without any it tells nothing about keys.
        pub keymap: Vec<Vec<u16>>,
        /// The places of the keys that are down.
        pub down: Vec<usize>,
        /// Its firmware does not tell which keys are down.
        pub secret: bool,
    }

    impl FakeKeys {
        fn answer(&self, command: &[u8]) -> Option<Report> {
            let mut reply = pad(command).ok()?;
            let mut put = |at: usize, bytes: &[u8]| {
                reply[at..at + bytes.len()].copy_from_slice(bytes);
            };
            match *command {
                [GET_PROTOCOL_VERSION] => put(1, &self.version.to_be_bytes()),
                [GET_LAYER_COUNT] => put(1, &[self.keymap.len() as u8]),
                [GET_KEYMAP, high, low, size] => {
                    let codes = self.keymap.iter().flatten();
                    let bytes: Vec<u8> = codes.flat_map(|code| code.to_be_bytes()).collect();
                    let start = usize::from(u16::from_be_bytes([high, low]));
                    put(4, bytes.get(start..start + usize::from(size))?);
                }
                [GET_KEYBOARD_VALUE, SWITCHES, ..] if self.secret => return None,
                [GET_KEYBOARD_VALUE, SWITCHES, ref row @ ..] => {
                    assert_eq!(row.len(), usize::from(self.version >= ROW_OFFSET));
                    let first = row.first().map_or(0, |&row| row.into());
                    put(command.len(), &self.switches(first));
                }
                _ => return None,
            }
            Some(reply)
        }

        /// As many rows as fit in one report, from the `first` on.
        fn switches(&self, first: usize) -> Vec<u8> {
            let width = self.cols.div_ceil(8);
            let mut bytes = vec![0; 28 / width * width];
            for place in &self.down {
                let (row, col) = (place / self.cols, place % self.cols);
                let at = row
                    .checked_sub(first)
                    .map(|row| row * width + width - 1 - col / 8);
                if let Some(byte) = at.and_then(|at| bytes.get_mut(at)) {
                    *byte |= 1 << (col % 8);
                }
            }
            bytes
        }
    }

    impl FakeKeyboard {
        pub fn with(values: &[(&[u8], &[u8])]) -> Self {
            let values = values.iter().map(|(id, v)| (id.to_vec(), v.to_vec()));
            Self {
                values: RefCell::new(values.collect()),
                ..Self::default()
            }
        }

        pub fn with_keys(keys: FakeKeys) -> Self {
            Self {
                keys: RefCell::new(keys),
                ..Self::default()
            }
        }

        /// How often it was sent this command.
        pub fn asked(&self, id: u8) -> usize {
            self.asked
                .borrow()
                .iter()
                .filter(|asked| **asked == id)
                .count()
        }

        pub fn value(&self, id: [u8; 2]) -> Vec<u8> {
            self.values.borrow()[&id.to_vec()].clone()
        }
    }

    impl Via for FakeKeyboard {
        fn request(&self, command: &[u8]) -> Result<Report> {
            if self.gone.get() {
                let message = "it is gone".into();
                bail!(HidError::HidApiError { message });
            }
            if (self.silent.borrow().as_ref()).is_some_and(|silent| command.starts_with(silent)) {
                bail!("the keyboard did not answer command 0x{:02X}", command[0]);
            }
            self.asked.borrow_mut().push(command[0]);
            if let Some(answer) = self.keys.borrow().answer(command) {
                return Ok(answer);
            }
            let mut reply = pad(command)?;
            if command[0] == SAVE_VALUES {
                let mut channel = self.values.borrow().clone();
                channel.retain(|id, _| id[0] == command[1]);
                self.saved.borrow_mut().push(channel);
                return Ok(reply);
            }
            let id = command.get(1..3).unwrap_or_default();
            let rounds = self.rounds.get() && id.ends_with(&[1]);
            if command[0] == SET_VALUE && matches!(*id, [2 | 3, 1 | 4]) {
                let values = self.values.borrow();
                if values.contains_key(id) && values.get(&vec![id[0], 2]) == Some(&vec![0]) {
                    return Ok(reply);
                }
            }
            match self.values.borrow_mut().get_mut(id) {
                None => reply[0] = UNHANDLED,
                Some(value) if command[0] == SET_VALUE => {
                    // The UI pads its commands.
                    let end = match command.len() {
                        REPORT_SIZE => 3 + value.len(),
                        end => end,
                    };
                    *value = command[3..end].to_vec();
                    if rounds {
                        value[0] = (u16::from(value[0]) * (HIGHEST + 1) / 256) as u8;
                    }
                    self.sets.borrow_mut().push(command.to_vec());
                }
                Some(value) if rounds => reply[3] = (u16::from(value[0]) * 255 / HIGHEST) as u8,
                Some(value) => reply[3..3 + value.len()].copy_from_slice(value),
            }
            Ok(reply)
        }
    }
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

    fn keyboard(product_id: u16) -> DeviceInfo {
        DeviceInfo {
            path: product_id.to_string(),
            vendor_id: 1,
            product_id,
            name: String::new(),
            serial: None,
        }
    }

    #[test]
    fn keeps_what_is_meant_for_another_keyboard_from_this_one() {
        let (one, other) = (keyboard(1), keyboard(2));
        assert!(one.expect("1", one.model()).is_ok());
        assert!(other.expect("1", one.model()).is_err());
        // Linux has given it the path of the one that was unplugged.
        let path = one.path.clone();
        let there_now = DeviceInfo { path, ..other };
        assert!(there_now.expect("1", one.model()).is_err());
    }

    #[test]
    fn tells_why_no_keyboard_can_be_opened() {
        let denied = |info: DeviceInfo| -> Result<u16> {
            let message = format!("no access to {}", info.product_id);
            Err(HidError::HidApiError { message }).context("could not open it")
        };
        let all = || vec![keyboard(1), keyboard(2)];
        let (opened, refusal) = open_best(all(), None, denied);
        assert_eq!(opened, None);
        let refusal = refusal.unwrap();
        assert_eq!(refusal.keyboard, Some(keyboard(1)), "the one to use first");
        assert_eq!(refusal.reason, "no access to 1");
        assert_eq!(refusal.system, std::env::consts::OS);

        // Another one works, or is in use already. The first one is still wanted.
        let second = |info: DeviceInfo| match info.product_id {
            2 => Ok(2),
            _ => denied(info),
        };
        let first = Some(refusal);
        assert_eq!(open_best(all(), None, second), (Some(2), first.clone()));
        let in_use = |id| open_best(all(), Some(keyboard(id)), denied);
        assert_eq!(in_use(2), (None, first));
        assert_eq!(in_use(1), (None, None), "no other comes before it");
        assert_eq!(open_best(Vec::new(), None, denied), (None, None));
    }

    #[test]
    fn complains_only_when_no_keyboard_works_and_not_at_once() {
        let refused = |id| Some(Refusal::for_tests(Some(keyboard(id)), "no access"));
        assert_eq!(complaint(&refused(1), &refused(1), false), refused(1));
        assert_eq!(complaint(&refused(1), &refused(1), true), None);
        for before in [None, refused(2)] {
            assert_eq!(complaint(&refused(1), &before, false), None);
        }
        assert_eq!(complaint(&None, &None, false), None);
    }

    #[test]
    fn looks_seldom_only_where_the_system_tells_what_is_plugged_in() {
        assert_eq!(pause(true, true), SELDOM);
        for (told, is_settled) in [(false, true), (true, false), (false, false)] {
            assert_eq!(pause(told, is_settled), PLUG_POLL);
        }
    }

    #[test]
    fn another_choice_is_looked_at_soon() {
        let connection = Connection::default();
        assert!(!connection.bell.wait(Duration::ZERO));
        connection.prefer(None);
        assert!(connection.bell.wait(Duration::ZERO));
    }

    /// Only asks each HID device who it is, as the app does.
    #[cfg(windows)]
    #[test]
    fn lists_the_keyboards_that_are_plugged_in() {
        let mut api = HidApi::new().unwrap();
        let found = list(&mut api).unwrap();
        println!("{} VIA keyboards", found.len());
        // What they are is not said.
        assert!(
            found
                .iter()
                .all(|info| !info.path.is_empty() && !info.name.is_empty())
        );
        assert!(list(&mut api).unwrap() == found, "not the same twice");
    }

    #[test]
    fn tries_the_preferred_keyboard_first() {
        let mut known = Known {
            present: vec![keyboard(1), keyboard(2), keyboard(3)],
            ..Known::default()
        };
        let order = |known: &Known| -> Vec<u16> {
            let found = known.candidates();
            found.iter().map(|info| info.product_id).collect()
        };
        assert_eq!(order(&known), [1, 2, 3]);
        // Plugging in another keyboard does not take over from the one in use.
        known.connected = Some(keyboard(2));
        assert_eq!(order(&known), [2, 1, 3]);
        known.preferred = Some(Model {
            vendor_id: 1,
            product_id: 3,
        });
        assert_eq!(order(&known), [3, 2, 1]);
    }
}
