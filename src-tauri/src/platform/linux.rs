//! Linux: X11 says which app is in front; the keyboard's keys are taken over
//! with evdev and passed on, changed or not, through a uinput virtual keyboard.
//!
//! Wayland does not tell apps which window is in front, so there only the
//! default profile applies.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Result, bail};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

use super::Problem;
use crate::device::Connection;
use crate::engine::{Engine, Press, Step};
use crate::keys::{self, Key};
use crate::lock;

pub struct Foreground(Option<X11>);

struct X11 {
    connection: RustConnection,
    root: Window,
    active_window: u32,
    window_pid: u32,
}

impl Foreground {
    pub fn new() -> Self {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Self(None);
        }
        Self(X11::connect().ok())
    }

    /// The program file name of the app in front, such as `firefox`.
    pub fn app(&self) -> Option<String> {
        self.0.as_ref()?.app()
    }
}

impl X11 {
    fn connect() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let atom =
            |name: &[u8]| -> Result<u32> { Ok(connection.intern_atom(false, name)?.reply()?.atom) };
        let (active_window, window_pid) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_PID")?);
        Ok(Self {
            connection,
            root,
            active_window,
            window_pid,
        })
    }

    fn app(&self) -> Option<String> {
        let window = self.property(self.root, self.active_window, AtomEnum::WINDOW)?;
        let pid = self.property(window, self.window_pid, AtomEnum::CARDINAL)?;
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        Some(exe.file_name()?.to_string_lossy().into_owned())
    }

    fn property(&self, window: Window, name: u32, kind: AtomEnum) -> Option<u32> {
        let reply = self
            .connection
            .get_property(false, window, name, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        reply.value32()?.next()
    }
}

/// The virtual keyboard, present while the real one is taken over.
type Virtual = Arc<Mutex<Option<VirtualDevice>>>;

/// Presses keys for the user.
#[derive(Clone)]
pub struct Output(Virtual);

impl Output {
    pub fn key(&mut self, key: Key, press: Press) {
        let value = match press {
            Press::Up => 0,
            Press::Down => 1,
            Press::Repeat => 2,
        };
        self.emit(&[key_event(key, value)]);
    }

    /// Types ASCII text as a US layout would; other characters are skipped.
    pub fn text(&mut self, text: &str) {
        for (key, shift) in text.chars().filter_map(keys::ascii) {
            let shift = shift.then_some(Key::LSHIFT);
            let downs: Vec<_> = shift
                .into_iter()
                .chain([key])
                .map(|k| key_event(k, 1))
                .collect();
            let ups: Vec<_> = [key]
                .into_iter()
                .chain(shift)
                .map(|k| key_event(k, 0))
                .collect();
            self.emit(&downs);
            self.emit(&ups);
        }
    }

    /// Taps Ctrl, which desktops take as "not a lone Super or Alt press".
    pub fn mask(&mut self) {
        self.emit(&[key_event(Key::LCTRL, 1)]);
        self.emit(&[key_event(Key::LCTRL, 0)]);
    }

    fn emit(&self, events: &[InputEvent]) {
        if !events.is_empty()
            && let Some(device) = lock(&self.0).as_mut()
        {
            let _ = device.emit(events);
        }
    }
}

fn key_event(key: Key, value: i32) -> InputEvent {
    InputEvent::new(EventType::KEY.0, key.evdev(), value)
}

/// The keyboard taken over: one reader thread per input device.
struct Grab {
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

/// Takes over the connected keyboard's keys whenever a profile binds any.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    keyboard: Arc<Connection>,
    later: Sender<Vec<Step>>,
    problem: Problem,
) -> Output {
    let output = Output(Arc::default());
    let out = output.clone();
    thread::spawn(move || {
        let mut grab: Option<Grab> = None;
        loop {
            let wants_keys = lock(&engine).wants_keys();
            let wanted = if wants_keys { keyboard.info() } else { None };
            if let Some(current) = grab.take_if(|g| g.ended() || wanted.is_none()) {
                current.release();
                *lock(&out.0) = None;
                lock(&engine).forget_held();
            }
            match (&wanted, &grab) {
                (Some(info), None) => {
                    match take_over(info.vendor_id, info.product_id, &engine, &later, &out) {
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

/// Grabs the keyboard's input devices; `None` while keys are held, to try again later.
fn take_over(
    vendor: u16,
    product: u16,
    engine: &Arc<Mutex<Engine>>,
    later: &Sender<Vec<Step>>,
    out: &Output,
) -> Result<Option<Grab>> {
    let mut devices: Vec<Device> = evdev::enumerate()
        .map(|(_, device)| device)
        .filter(|d| d.input_id().vendor() == vendor && d.input_id().product() == product)
        // Keys and media keys, but not its mouse: only key events are passed on.
        .filter(|d| {
            d.supported_keys().is_some()
                && d.supported_relative_axes().is_none()
                && d.supported_absolute_axes().is_none()
        })
        .collect();
    if devices.is_empty() {
        bail!("cannot read the keyboard's keys; install the udev rule from the README");
    }
    // A key held now would be released on the virtual keyboard, which never
    // pressed it, and repeat forever: wait until every key is up.
    if devices.iter().any(|d| {
        d.get_key_state()
            .is_ok_and(|keys| keys.iter().next().is_some())
    }) {
        return Ok(None);
    }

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
    for device in &mut devices {
        device.grab()?;
    }
    *lock(&out.0) = Some(virtual_keyboard);
    lock(engine).forget_held();

    let stop = Arc::new(AtomicBool::new(false));
    let readers = devices
        .into_iter()
        .map(|device| {
            let (stop, engine, later, out) =
                (stop.clone(), engine.clone(), later.clone(), out.clone());
            thread::spawn(move || read_keys(device, &stop, &engine, &later, out))
        })
        .collect();
    Ok(Some(Grab { stop, readers }))
}

fn read_keys(
    mut device: Device,
    stop: &AtomicBool,
    engine: &Mutex<Engine>,
    later: &Sender<Vec<Step>>,
    mut out: Output,
) {
    let mut poll = libc::pollfd {
        fd: device.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    while !stop.load(Ordering::Relaxed) {
        // Wakes up now and then to notice `stop`.
        // SAFETY: `poll` points at one valid pollfd for the duration of the call.
        if unsafe { libc::poll(&mut poll, 1, 200) } <= 0 {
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
            match key.and_then(|key| lock(engine).on_key(key, event.value() != 0)) {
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
