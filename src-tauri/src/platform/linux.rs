//! Linux: the keyboard's keys are taken over with evdev and passed on, changed
//! or not, through a uinput virtual keyboard.

use std::fs::File;
use std::ops::Range;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode};

use super::{Problem, note_typed};
use crate::device::Connection;
use crate::engine::{Engine, Press, Watch};
use crate::keys::{self, Key};
use crate::lock;
use crate::worker::Task;
use clicks::Clicks;

mod activity;
mod alerts;
mod apps;
mod audio;
mod brightness;
mod clicks;
mod clipboard;
mod desktop;
mod ending;
mod idle;
mod language;
mod overlay;
mod plugs;
mod power;
mod presence;
mod screen;
mod sensors;
mod sound;
pub use activity::Watcher;
pub use alerts::Alerts;
pub use apps::{Start, launch, listed_apps};
pub use audio::Recording;
pub use brightness::{display_in_front, panel_of};
pub use clipboard::{Clipboard, Contents, clipboard_in_reach};
pub use desktop::{Foreground, app_in_front, can_raise, keep_on_top, place_window, raise, start};
pub use ending::on_ending;
pub use language::{Languages, caps_lock, composes, layouts, legends, use_layout, writing};
pub use overlay::{hide_overlay, show_overlay};
pub use plugs::watch_plugs;
pub use power::{Awake, power, sleep_is_screen_off};
pub use presence::{Presence, clock};
pub use screen::{Capture, monitors};
pub use sensors::{CPU_TEMPERATURE_HELP, Sensors};
pub use sound::{
    Stream, VolumeWatcher, is_muted, loudness, microphone, mute_microphone, set_volume,
    sound_outputs, streams, turn_microphone, use_sound_output, usual_microphones,
};

/// There, the desktop decides where windows go and which one gets the keys.
pub fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// The virtual keyboard.
struct Virtual {
    device: VirtualDevice,
    ctrl: LeftCtrl,
}

/// Whether the left Ctrl is down.
#[derive(Default)]
struct LeftCtrl(bool);

impl LeftCtrl {
    fn note(&mut self, events: &[InputEvent]) {
        let ctrl = |event: &&InputEvent| event.code() == Key::LCTRL.evdev();
        if let Some(last) = events.iter().rfind(ctrl) {
            self.0 = last.value() != 0;
        }
    }

    /// A Ctrl to tap: not the one that is held, which would be let go.
    fn free(&self) -> Key {
        if self.0 { Key::RCTRL } else { Key::LCTRL }
    }
}

/// Presses keys for the user, while the real keyboard is taken over.
#[derive(Clone)]
pub struct Output(Arc<Mutex<Option<Virtual>>>);

impl Output {
    pub fn key(&mut self, key: Key, press: Press) {
        let value = match press {
            Press::Up => 0,
            Press::Down => 1,
            Press::Repeat => 2,
        };
        self.emit(&[key_event(key, value)]);
    }

    /// Whether keys pressed now would arrive anywhere.
    pub fn check(&self) -> Result<()> {
        ensure!(
            lock(&self.0).is_some(),
            "rust-via can press keys only while it has taken over the keyboard, for which it needs a hotkey"
        );
        Ok(())
    }

    /// Presses keys together.
    pub fn chord(&mut self, keys: &[Key]) {
        let downs: Vec<_> = keys.iter().map(|&key| key_event(key, 1)).collect();
        let ups: Vec<_> = keys.iter().rev().map(|&key| key_event(key, 0)).collect();
        self.emit(&downs);
        self.emit(&ups);
    }

    /// Types ASCII text as a US layout would; other characters are skipped.
    pub fn text(&mut self, text: &str) {
        for (key, shift) in text.chars().filter_map(keys::ascii) {
            match shift {
                true => self.chord(&[Key::LSHIFT, key]),
                false => self.chord(&[key]),
            }
        }
    }

    /// Taps Ctrl, which desktops take as "not a lone Super or Alt press".
    pub fn mask(&mut self) {
        let ctrl = lock(&self.0).as_ref().map(|keyboard| keyboard.ctrl.free());
        if let Some(ctrl) = ctrl {
            self.emit(&[key_event(ctrl, 1)]);
            self.emit(&[key_event(ctrl, 0)]);
        }
    }

    fn emit(&self, events: &[InputEvent]) {
        if !events.is_empty()
            && let Some(keyboard) = lock(&self.0).as_mut()
        {
            keyboard.ctrl.note(events);
            note_typed(Some(keyboard.device.emit(events).is_ok()));
        }
    }
}

/// The part of a text to paste, as no key of a US layout types all of it: from the first
/// word with such a character to the last such character. An accent may be a character of
/// its own, and must not come apart from its letter.
pub fn untypable(text: &str) -> Option<Range<usize>> {
    let strange = |c: char| !c.is_control() && keys::ascii(c).is_none();
    let first = text.find(strange)?;
    let last = text.rfind(strange)?;
    let word = text[..first].rfind(char::is_whitespace);
    let begin = word.map_or(0, |space| text.ceil_char_boundary(space + 1));
    Some(begin..text.ceil_char_boundary(last + 1))
}

fn key_event(key: Key, value: i32) -> InputEvent {
    InputEvent::new(EventType::KEY.0, key.evdev(), value)
}

/// The keyboard being read: one reader thread per input device.
struct Grab {
    watch: Watch,
    stop: Arc<AtomicBool>,
    readers: Vec<JoinHandle<()>>,
}

impl Grab {
    /// Readers stop by themselves when the keyboard goes away.
    fn ended(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Lets go of the keyboard, returning once no reader uses it.
    fn release(self) {
        self.stop.store(true, Ordering::Relaxed);
        for reader in self.readers {
            let _ = reader.join();
        }
    }
}

/// Takes over the connected keyboard's keys whenever a profile binds any. For
/// counting them, reading along is enough.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    keyboard: Arc<Connection>,
    later: Sender<Task>,
    problem: Problem,
) -> Output {
    let output = Output(Arc::default());
    let out = output.clone();
    thread::spawn(move || {
        let mut grab: Option<Grab> = None;
        loop {
            let wanted = lock(&engine).wants_keys().zip(keyboard.info());
            let watch = wanted.as_ref().map(|(watch, _)| *watch);
            if let Some(current) = grab.take_if(|g| g.ended() || Some(g.watch) != watch) {
                current.release();
                *lock(&out.0) = None;
                note_typed(None);
                lock(&engine).forget_held();
            }
            match (&wanted, &grab) {
                (Some((watch, info)), None) => {
                    let model = (info.vendor_id, info.product_id);
                    match take_over(model, *watch, &engine, &later, &out) {
                        Ok(taken) => grab = taken,
                        Err(error) => {
                            *lock(&problem) = Some(format!("Key bindings are off: {error}"))
                        }
                    }
                }
                (None, _) => *lock(&problem) = None,
                _ => {}
            }
            if grab.is_some() {
                *lock(&problem) = None;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    output
}

/// Whether keys are watched: only while something needs them, and those of the VIA keyboard.
pub fn watches_keys(engine: &Engine) -> bool {
    engine.wants_keys().is_some()
}

/// Whether the keys of a keyboard could be watched, and passed on. Changes nothing.
pub fn can_watch_keys(model: (u16, u16)) -> Result<()> {
    ensure!(!devices_of(model).is_empty(), OUT_OF_REACH);
    let virtual_keyboard = File::options().write(true).open("/dev/uinput");
    virtual_keyboard.context("cannot press keys for you")?;
    Ok(())
}

const OUT_OF_REACH: &str = "cannot read the keyboard's keys; install the udev rule from the README";

/// The input devices of a keyboard that this user may read.
fn devices_of(model: (u16, u16)) -> Vec<Device> {
    evdev::enumerate()
        .map(|(_, device)| device)
        .filter(|d| (d.input_id().vendor(), d.input_id().product()) == model)
        // Keys and media keys, but not its mouse: only key events are passed on.
        .filter(|d| {
            d.supported_keys().is_some()
                && d.supported_relative_axes().is_none()
                && d.supported_absolute_axes().is_none()
        })
        .collect()
}

/// Reads the keyboard's input devices, and keeps their keys from everyone else to
/// change them; `None` while keys are held, to try again later.
fn take_over(
    model: (u16, u16),
    watch: Watch,
    engine: &Arc<Mutex<Engine>>,
    later: &Sender<Task>,
    out: &Output,
) -> Result<Option<Grab>> {
    let mut devices = devices_of(model);
    ensure!(!devices.is_empty(), OUT_OF_REACH);
    // A key held now would be released on the virtual keyboard, which never
    // pressed it, and repeat forever: wait until every key is up.
    if devices.iter().any(|d| {
        d.get_key_state()
            .is_ok_and(|keys| keys.iter().next().is_some())
    }) {
        return Ok(None);
    }

    if watch == Watch::Change {
        let device = grab(&mut devices)?;
        let ctrl = LeftCtrl::default();
        *lock(&out.0) = Some(Virtual { device, ctrl });
    }
    lock(engine).forget_held();

    let stop = Arc::new(AtomicBool::new(false));
    let turn = Arc::new(Mutex::new(()));
    let readers = devices
        .into_iter()
        .map(|device| {
            let (stop, turn) = (stop.clone(), turn.clone());
            let (engine, later, out) = (engine.clone(), later.clone(), out.clone());
            thread::spawn(move || read_keys(device, &stop, &turn, &engine, &later, out))
        })
        .collect();
    Ok(Some(Grab {
        watch,
        stop,
        readers,
    }))
}

/// Keeps the keys from everyone else. Returns the keyboard that passes them on.
fn grab(devices: &mut [Device]) -> Result<VirtualDevice> {
    // The virtual keyboard can press every key the real one has, and every key a macro may use.
    let mut supported = AttributeSet::<KeyCode>::new();
    for code in devices
        .iter()
        .flat_map(|d| d.supported_keys().into_iter().flat_map(|keys| keys.iter()))
    {
        supported.insert(code);
    }
    for key in keys::all() {
        supported.insert(KeyCode(key.evdev()));
    }
    let virtual_keyboard = VirtualDevice::builder()?
        .name("rust-via virtual keyboard")
        .with_keys(&supported)?
        .build()?;
    // Grab all before reading any: if one fails, dropping them all lets go again.
    for device in devices {
        device.grab()?;
    }
    Ok(virtual_keyboard)
}

/// Reads one of the keyboard's devices. Whoever has the `turn` carries out what the engine
/// decided before the next one asks it, so a key cannot come up before it went down.
fn read_keys(
    mut device: Device,
    stop: &AtomicBool,
    turn: &Mutex<()>,
    engine: &Mutex<Engine>,
    later: &Sender<Task>,
    mut out: Output,
) {
    let mut poll = libc::pollfd {
        fd: device.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut clicks = None;
    while !stop.load(Ordering::Relaxed) {
        let deadline = lock(engine).deadline();
        let left = deadline.map(|at| at.saturating_duration_since(Instant::now()));
        // Wakes up now and then to notice `stop`, and when a held key is due.
        let wait = left.map_or(200, |left| left.as_millis().min(199) as i32 + 1);
        // SAFETY: `poll` points at one valid pollfd for the duration of the call.
        let ready = unsafe { libc::poll(&mut poll, 1, wait) } > 0;
        let _turn = lock(turn);
        let decided = lock(engine).on_time(Instant::now());
        super::dispatch(decided, &mut out, later);
        if !ready {
            continue;
        }
        let events: Vec<InputEvent> = match device.fetch_events() {
            Ok(events) => events
                .filter(|e| e.event_type() == EventType::KEY)
                .collect(),
            Err(_) => break,
        };
        let mut passed = Vec::new();
        for event in events {
            let key = Key::from_evdev(event.code());
            let down = event.value() != 0;
            if !lock(engine).follows_last_word() {
                clicks = None;
            } else if down && clicks.get_or_insert_with(Clicks::new).any() {
                lock(engine).forget_last_word();
            }
            match key.and_then(|key| lock(engine).on_key(key, down, Instant::now())) {
                None => passed.push(event),
                Some(steps) => {
                    // Keys before this one go first.
                    out.emit(&std::mem::take(&mut passed));
                    super::dispatch(steps, &mut out, later);
                }
            }
        }
        out.emit(&passed);
    }
    // The keyboard is gone or no longer watched: stop the other readers too.
    // Dropping `device` lets go of it.
    stop.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paste::Writer;
    use crate::text::Change;

    #[test]
    fn pastes_only_what_no_key_types() {
        for (text, pasted) in [
            ("Hello\n\tworld", None),
            ("bell \u{7} and \r\n", None),
            ("", None),
            ("é", Some("é")),
            ("Un café, s'il vous plaît.\n", Some("café, s'il vous plaî")),
            ("a b\u{3000}→", Some("b\u{3000}→")),
            ("now: e\u{301}", Some("e\u{301}")),
            ("👍🏽 ok", Some("👍🏽")),
        ] {
            let part = untypable(text).map(|part| &text[part]);
            assert_eq!(part, pasted, "{text:?}");
        }
    }

    #[test]
    fn says_when_it_cannot_type_something() {
        let mut writer = Writer::new(Output(Arc::default()), Arc::default());
        assert!(writer.write("Hello", |_| {}).is_ok());
        let error = format!("{:#}", writer.write("Grüße", |_| {}).unwrap_err());
        assert!(error.contains("were left out"), "{error}");
        assert!(error.contains("taken over the keyboard"), "{error}");
        assert!(writer.change(Change::Upper, |_| {}).is_err());
    }

    #[test]
    fn never_taps_a_ctrl_that_is_held() {
        let mut ctrl = LeftCtrl::default();
        assert_eq!(ctrl.free(), Key::LCTRL);
        ctrl.note(&[key_event(Key::LCTRL, 1), key_event(Key::RCTRL, 0)]);
        assert_eq!(ctrl.free(), Key::RCTRL);
        ctrl.note(&[key_event(Key::LSHIFT, 0)]);
        assert_eq!(ctrl.free(), Key::RCTRL);
        ctrl.note(&[key_event(Key::LCTRL, 1), key_event(Key::LCTRL, 0)]);
        assert_eq!(ctrl.free(), Key::LCTRL);
    }
}
