//! Linux: X11 says which app is in front; the keyboard's keys are taken over
//! with evdev and passed on, changed or not, through a uinput virtual keyboard.
//!
//! Wayland does not tell apps which window is in front, so there only the
//! default profile applies.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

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

    fn emit(&self, events: &[InputEvent]) {
        if let Some(device) = lock(&self.0).as_mut() {
            let _ = device.emit(events);
        }
    }
}

fn key_event(key: Key, value: i32) -> InputEvent {
    InputEvent::new(EventType::KEY.0, key.evdev(), value)
}

/// Takes over the connected keyboard's keys whenever a profile binds any, and
/// sends the steps of bound keys to `steps`.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    keyboard: Arc<Connection>,
    steps: Sender<Vec<Step>>,
) -> Output {
    let virtual_keyboard: Virtual = Arc::default();
    let output = Output(virtual_keyboard.clone());
    thread::spawn(move || {
        let mut stop: Option<Arc<AtomicBool>> = None;
        let mut last_error = String::new();
        loop {
            // Readers stop by themselves when the keyboard goes away.
            if stop.as_ref().is_some_and(|s| s.load(Ordering::Relaxed)) {
                stop = None;
            }
            let wanted = lock(&engine)
                .wants_keys()
                .then(|| keyboard.info())
                .flatten();
            match (&wanted, &stop) {
                (Some(info), None) => match grab(
                    info.vendor_id,
                    info.product_id,
                    &engine,
                    &steps,
                    &virtual_keyboard,
                ) {
                    Ok(started) => stop = Some(started),
                    Err(error) if error.to_string() != last_error => {
                        last_error = error.to_string();
                        eprintln!("key bindings are off: {error}");
                    }
                    Err(_) => {}
                },
                (None, Some(running)) => {
                    running.store(true, Ordering::Relaxed);
                    stop = None;
                }
                _ => {}
            }
            if stop.is_none() {
                *lock(&virtual_keyboard) = None;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    output
}

fn grab(
    vendor: u16,
    product: u16,
    engine: &Arc<Mutex<Engine>>,
    steps: &Sender<Vec<Step>>,
    virtual_keyboard: &Virtual,
) -> Result<Arc<AtomicBool>> {
    let mut devices: Vec<Device> = evdev::enumerate()
        .map(|(_, device)| device)
        .filter(|d| d.input_id().vendor() == vendor && d.input_id().product() == product)
        .filter(|d| {
            d.supported_keys()
                .is_some_and(|keys| keys.contains(KeyCode::KEY_A))
        })
        .collect();
    if devices.is_empty() {
        bail!("cannot read the keyboard's keys; install the udev rule from the README");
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
    let device = VirtualDevice::builder()?
        .name("rust-via virtual keyboard")
        .with_keys(&supported)?
        .build()?;
    // Grab all before reading any: if one fails, dropping them all lets go again.
    for device in &mut devices {
        device.grab()?;
    }
    *lock(virtual_keyboard) = Some(device);

    let stop = Arc::new(AtomicBool::new(false));
    for device in devices {
        let (stop, engine, steps, out) = (
            stop.clone(),
            engine.clone(),
            steps.clone(),
            virtual_keyboard.clone(),
        );
        thread::spawn(move || read_keys(device, &stop, &engine, &steps, &out));
    }
    Ok(stop)
}

fn read_keys(
    mut device: Device,
    stop: &AtomicBool,
    engine: &Mutex<Engine>,
    steps: &Sender<Vec<Step>>,
    out: &Virtual,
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
        let Ok(events) = device.fetch_events() else {
            break;
        };
        let mut passed = Vec::new();
        for event in events.filter(|e| e.event_type() == EventType::KEY) {
            let handled = Key::from_evdev(event.code())
                .and_then(|key| lock(engine).on_key(key, event.value() != 0));
            match handled {
                None => passed.push(event),
                Some(todo) if !todo.is_empty() => {
                    let _ = steps.send(todo);
                }
                Some(_) => {}
            }
        }
        if !passed.is_empty()
            && let Some(out) = lock(out).as_mut()
        {
            let _ = out.emit(&passed);
        }
    }
    // The keyboard is gone or no longer watched: stop the other readers too.
    // Dropping `device` lets go of the keyboard.
    stop.store(true, Ordering::Relaxed);
}
