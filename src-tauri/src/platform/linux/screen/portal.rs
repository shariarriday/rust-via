//! Wayland: the desktop asks the user which screen to share, and hands over a
//! stream of it. GStreamer turns that into small pictures, so this app needs no
//! video code of its own.
//!
//! There is one stream for everybody, so the user is asked once. The desktop
//! remembers the answer.

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Value};

use crate::color::Rgb;
use crate::lock;
use crate::platform::{Area, Display, background_command};

/// The size of the pictures. Large enough that each sample is an average.
const WIDTH: usize = 160;
const HEIGHT: usize = 90;
/// Without anybody looking for this long, the stream ends.
const UNUSED: Duration = Duration::from_secs(10);
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
const SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Answers = HashMap<String, OwnedValue>;

/// The one display there is as far as this app knows: the one the user chose.
pub fn display() -> (Display, Area) {
    let display = Display {
        name: "the one your desktop asks for".into(),
        width: 0,
        height: 0,
        primary: true,
    };
    let area = Area {
        x: 0,
        y: 0,
        width: WIDTH as i32,
        height: HEIGHT as i32,
    };
    (display, area)
}

pub struct Capture {
    area: Area,
    grid: (i32, i32),
}

impl Capture {
    pub fn new(area: Area, grid: (i32, i32)) -> Self {
        Self { area, grid }
    }

    pub fn sample(&mut self) -> Result<Vec<Rgb>> {
        let stream = Stream::shared();
        *lock(&stream.used) = Instant::now();
        match &*lock(&stream.state) {
            State::Asking => bail!("choose the screen to follow in the window your desktop shows"),
            State::Failed(reason) => bail!("{reason}"),
            State::Showing(picture) => Ok(average(picture, self.area, self.grid)),
        }
    }
}

/// The average colour of each cell of a grid over `area` of a picture.
fn average(picture: &[u8], area: Area, (columns, rows): (i32, i32)) -> Vec<Rgb> {
    let cell = |column: i32, row: i32| {
        let left = area.x + column * area.width / columns;
        let right = (area.x + (column + 1) * area.width / columns).max(left + 1);
        let top = area.y + row * area.height / rows;
        let bottom = (area.y + (row + 1) * area.height / rows).max(top + 1);
        let mut sum = [0u32; 3];
        for y in top..bottom {
            for x in left..right {
                let at = (y as usize * WIDTH + x as usize) * 3;
                (0..3).for_each(|c| sum[c] += u32::from(picture[at + c]));
            }
        }
        let count = ((right - left) * (bottom - top)) as u32;
        sum.map(|c| (c / count) as u8)
    };
    let places = (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row)));
    places.map(|(column, row)| cell(column, row)).collect()
}

enum State {
    Asking,
    Showing(Vec<u8>),
    Failed(String),
}

struct Stream {
    state: Mutex<State>,
    used: Mutex<Instant>,
}

impl Stream {
    /// The stream there is, or a new one. One the user refused stays, so they are
    /// not asked again and again.
    fn shared() -> Arc<Self> {
        static SHARED: Mutex<Option<Arc<Stream>>> = Mutex::new(None);
        let mut shared = lock(&SHARED);
        if let Some(stream) = &*shared {
            return stream.clone();
        }
        let stream = Arc::new(Self {
            state: Mutex::new(State::Asking),
            used: Mutex::new(Instant::now()),
        });
        *shared = Some(stream.clone());
        let worker = stream.clone();
        thread::spawn(move || match worker.follow() {
            Err(error) => *lock(&worker.state) = State::Failed(format!("{error:#}")),
            Ok(()) => *lock(&SHARED) = None,
        });
        stream
    }

    /// Asks for a screen and keeps the last picture of it, until nobody looks.
    fn follow(&self) -> Result<()> {
        let bus = Connection::session().context("cannot reach the desktop's message bus")?;
        let session = Session::open(&bus)?;
        let mut pictures = Pictures::start(&session)?;
        let mut picture = vec![0; WIDTH * HEIGHT * 3];
        while lock(&self.used).elapsed() < UNUSED {
            let read = pictures.output.read_exact(&mut picture);
            read.context(
                "the screen cannot be read; install GStreamer with its PipeWire plugin \
                 (gstreamer1.0-tools and gstreamer1.0-pipewire) and start rust-via again",
            )?;
            *lock(&self.state) = State::Showing(picture.clone());
        }
        Ok(())
    }
}

/// What the user agreed to share.
struct Session<'a> {
    portal: Proxy<'a>,
    handle: OwnedObjectPath,
    /// The stream's number in PipeWire.
    node: u32,
}

impl<'a> Session<'a> {
    fn open(bus: &'a Connection) -> Result<Self> {
        let portal = Proxy::new(bus, PORTAL, DESKTOP, SCREENCAST)
            .context("this desktop cannot share its screen")?;
        let session = Options::from([("session_handle_token", Value::from("rustvia"))]);
        let answers = ask(bus, &portal, "CreateSession", &[], "", session)?;
        let handle = answers
            .get("session_handle")
            .and_then(|handle| String::try_from(handle.clone()).ok())
            .context("this desktop cannot share its screen")?;
        let handle = OwnedObjectPath::try_from(handle)?;

        const MONITOR: u32 = 1;
        const UNTIL_REVOKED: u32 = 2;
        let mut sources = Options::from([("types", Value::from(MONITOR))]);
        let version: u32 = portal.get_property("version").unwrap_or(0);
        if version >= 4 {
            sources.insert("persist_mode", Value::from(UNTIL_REVOKED));
            if let Ok(token) = std::fs::read_to_string(token_file()?) {
                sources.insert("restore_token", Value::from(token));
            }
        }
        ask(bus, &portal, "SelectSources", &[&handle], "", sources)?;
        let answers = ask(bus, &portal, "Start", &[&handle], "window", Options::new())?;
        if let Some(token) = answers.get("restore_token") {
            let file = token_file()?;
            std::fs::create_dir_all(file.parent().expect("in a folder"))?;
            std::fs::write(file, String::try_from(token.clone())?)?;
        }
        let streams = answers.get("streams").context("no screen was chosen")?;
        let streams: Vec<(u32, Answers)> = streams.clone().try_into()?;
        let (node, _) = streams.first().context("no screen was chosen")?;
        Ok(Self {
            node: *node,
            portal,
            handle,
        })
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let bus = self.portal.connection();
        let on = Some("org.freedesktop.portal.Session");
        let _ = bus.call_method(Some(PORTAL), &self.handle, on, "Close", &());
    }
}

/// Asks the portal something and waits for the user's answer. It comes as a
/// signal from an object whose name follows from the token.
fn ask(
    bus: &Connection,
    portal: &Proxy,
    question: &str,
    session: &[&OwnedObjectPath],
    window: &str,
    mut options: Options,
) -> Result<Answers> {
    let token = format!("rustvia{question}");
    options.insert("handle_token", Value::from(token.clone()));
    let own = bus.unique_name().context("no name on the bus")?;
    let own = own.trim_start_matches(':').replace('.', "_");
    let path = ObjectPath::try_from(format!("{DESKTOP}/request/{own}/{token}"))?;
    let request = Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    match (session, window) {
        ([], _) => portal.call_method(question, &(options,))?,
        ([session, ..], "") => portal.call_method(question, &(session, options))?,
        ([session, ..], _) => portal.call_method(question, &(session, "", options))?,
    };
    let answer = answers.next().context("the desktop does not answer")?;
    let (code, answers): (u32, Answers) = answer.body().deserialize()?;
    ensure!(
        code == 0,
        "the screen may not be read. Start rust-via again to be asked again"
    );
    Ok(answers)
}

/// Lets the desktop recognise what the user agreed to before.
fn token_file() -> Result<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let config = config.or_else(|| Some(std::env::home_dir()?.join(".config")));
    let config = config.context("there is no home folder")?;
    Ok(config.join("io.github.rustvia").join("screen-token"))
}

/// GStreamer, printing small pictures until it is dropped.
struct Pictures {
    child: Child,
    output: std::process::ChildStdout,
    /// Its access to the screen.
    _pipewire: OwnedFd,
}

impl Pictures {
    fn start(session: &Session) -> Result<Self> {
        let answer = session
            .portal
            .call_method("OpenPipeWireRemote", &(&session.handle, Options::new()))?;
        let pipewire: OwnedFd = answer.body().deserialize()?;
        let fd = pipewire.as_raw_fd();
        // SAFETY: only changes a flag of a file this function owns, so that the
        // program started below gets it too.
        ensure!(
            unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == 0,
            "cannot pass on the screen's stream"
        );
        let size = format!("video/x-raw,format=RGB,width={WIDTH},height={HEIGHT}");
        let mut child = background_command("gst-launch-1.0")
            .args(["-q", "pipewiresrc", &format!("fd={fd}")])
            .arg(format!("path={}", session.node))
            // A still screen sends nothing by itself.
            .args([
                "do-timestamp=true",
                "keepalive-time=500",
                "!",
                "video/x-raw",
            ])
            .args(["!", "videorate", "drop-only=true", "max-rate=30"])
            .args(["!", "videoconvert", "!", "videoscale", "!", &size])
            .args(["!", "fdsink", "fd=1", "sync=false"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot read the screen; install gst-launch-1.0 (gstreamer1.0-tools)")?;
        let output = child.stdout.take().expect("piped stdout");
        Ok(Self {
            child,
            output,
            _pipewire: pipewire,
        })
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_the_cells_of_an_area() {
        // The left half is red; the lowest rows are blue.
        let picture: Vec<u8> = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .flat_map(|(x, y)| match (x < WIDTH / 2, y >= HEIGHT - 45) {
                (_, true) => [0, 0, 200],
                (true, _) => [200, 0, 0],
                _ => [0, 0, 0],
            })
            .collect();
        let (_, whole) = display();
        let samples = average(&picture, whole, (2, 2));
        let (red, blue) = ([200, 0, 0], [0, 0, 200]);
        assert_eq!(samples, [red, [0, 0, 0], blue, blue]);
        let lower = average(&picture, whole.lower_half(), (16, 9));
        assert_eq!((lower.len(), lower[0]), (144, blue));
    }
}
