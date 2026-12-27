//! Linux: X11 says which app is in front and shows the screen; the keyboard's
//! keys are taken over with evdev and passed on, changed or not, through a
//! uinput virtual keyboard.
//!
//! Wayland neither tells apps which window is in front nor lets them read the
//! screen, so there only the default profile applies, without screen colours.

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
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, ImageFormat, ImageOrder, Window};
use x11rb::rust_connection::RustConnection;

use super::{Area, Display, Problem};
use crate::color::Rgb;
use crate::device::Connection;
use crate::engine::{Engine, Press, Step};
use crate::keys::{self, Key};
use crate::lock;

mod activity;
mod audio;
mod sensors;
pub use activity::Watcher;
pub use audio::Recording;
pub use sensors::{CPU_TEMPERATURE_HELP, Sensors};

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

/// Pixels across each sampled patch of the screen.
const PATCH: i32 = 8;

fn x11() -> Result<(RustConnection, Window)> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        bail!("following the screen needs an X11 session; Wayland does not allow it");
    }
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    Ok((connection, root))
}

/// The displays, as X11 (RandR) knows them.
pub fn monitors() -> Result<Vec<(Display, Area)>> {
    let (connection, root) = x11()?;
    let monitors = connection.randr_get_monitors(root, true)?.reply()?.monitors;
    monitors
        .iter()
        .map(|m| {
            let name = connection.get_atom_name(m.name)?.reply()?.name;
            let display = Display {
                name: String::from_utf8_lossy(&name).into_owned(),
                width: m.width.into(),
                height: m.height.into(),
                primary: m.primary,
            };
            let area = Area {
                x: m.x.into(),
                y: m.y.into(),
                width: m.width.into(),
                height: m.height.into(),
            };
            Ok((display, area))
        })
        .collect()
}

/// Samples a display: the average colour of small patches spread over it.
pub struct Capture {
    connection: RustConnection,
    root: Window,
    area: Area,
    grid: (i32, i32),
}

impl Capture {
    /// Samples `grid` places across and down `area`.
    pub fn new(area: Area, grid: (i32, i32)) -> Result<Self> {
        let (connection, root) = x11()?;
        if connection.setup().image_byte_order != ImageOrder::LSB_FIRST {
            bail!("this screen's pixel format is not supported");
        }
        Ok(Self {
            connection,
            root,
            area,
            grid,
        })
    }

    /// One colour per grid cell, row by row. Only the patches are read, all
    /// requests are sent before any answer is awaited, so it stays cheap.
    pub fn sample(&mut self) -> Result<Vec<Rgb>> {
        let size = PATCH as u16;
        let requests = super::grid(self.area, self.grid, PATCH)
            .map(|(x, y)| {
                let image = self.connection.get_image(
                    ImageFormat::Z_PIXMAP,
                    self.root,
                    x as i16,
                    y as i16,
                    size,
                    size,
                    !0,
                );
                Ok(image?)
            })
            .collect::<Result<Vec<_>>>()?;
        requests
            .into_iter()
            .map(|request| {
                let image = request.reply()?;
                // 24-bit colour comes as 32-bit pixels: blue, green, red, unused.
                if image.data.len() != (PATCH * PATCH * 4) as usize {
                    bail!("this screen's pixel format is not supported");
                }
                Ok(average_bgrx(&image.data))
            })
            .collect()
    }
}

fn average_bgrx(pixels: &[u8]) -> Rgb {
    let mut sum = [0u32; 3];
    for &[blue, green, red, _] in pixels.as_chunks::<4>().0 {
        [red, green, blue]
            .iter()
            .zip(&mut sum)
            .for_each(|(&c, total)| *total += u32::from(c));
    }
    let count = (pixels.len() / 4).max(1) as u32;
    sum.map(|c| (c / count) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_x11_pixels() {
        // Blue, green, red, unused: one red pixel and one blue one.
        assert_eq!(average_bgrx(&[0, 0, 200, 0, 100, 0, 0, 0]), [100, 0, 50]);
    }
}
