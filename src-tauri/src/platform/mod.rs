//! What differs between operating systems. Each OS module offers:
//!
//! - keys: `watch_keys` and `Output`, which presses them for the user; `watches_keys` and
//!   `can_watch_keys`, for whether it does and could; `untypable`, for what it cannot type;
//!   and the `Clipboard`, with all its `Contents`, and whether it is `clipboard_in_reach`;
//! - windows: `Foreground`, `app_in_front`, `raise`, and `can_raise` where that does
//!   anything; `start`, `place_window` and `keep_on_top`, and `bring_up`
//!   for one of this app;
//! - apps: `listed_apps`, and `launch`, which takes their `Start`;
//! - the screen: `monitors`, `Capture`, and for its brightness `display_in_front` and
//!   `panel_of`;
//! - sound: `Recording`, `set_volume`, `loudness`, `VolumeWatcher`, `sound_outputs`,
//!   `use_sound_output`, and `streams` for what each program plays;
//! - the microphone: `microphone`, `turn_microphone`, and for a certain one
//!   `usual_microphones`, `is_muted` and `mute_microphone`;
//! - the end: `on_ending`, on Linux only;
//! - the computer: `Sensors`, `Watcher` for what is under way, `Alerts` for programs
//!   that want attention, `Presence`, `clock`, `power`, `Awake` and `on_wayland`;
//! - what keys write: `Languages`, `layouts`, `use_layout`, `writing`, `legends` and
//!   `caps_lock`.

use std::ffi::OsStr;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Error, Result, anyhow, ensure};
use serde::Serialize;

use crate::actions::{self, Act, Move, Part, Turn};
use crate::engine::Step;
use crate::lock;
use crate::macros::Fill;
use crate::profiles::app_id;
use crate::worker::{Asker, Task};
use round::Round;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub mod about;
mod apps;
use apps::Program;
pub use apps::{App, installed_apps};
mod layouts;
use layouts::switch_layout;
pub use layouts::{Layout, Layouts, Legends, Letter, Writing};
mod app_sound;
use app_sound::program_behind;
pub use app_sound::{app_loudness, set_app_volume};
mod audio;
pub use audio::Audio;
mod brightness;
pub use brightness::{Shine, brightness_now, change_brightness, read_brightness};

#[cfg(any(windows, test))]
mod hardware_monitor;
#[cfg(any(windows, test))]
mod line;
mod opening;
use opening::Computer;
mod round;
#[cfg(any(windows, test))]
mod start_menu;
#[cfg(any(windows, test))]
mod store_apps;

/// The title of the window in front. It may name people, mails and pages, so it is only
/// compared: it has no `Debug` and no `Serialize`, so that it gets into no message or file.
pub struct Title {
    /// Tells windows apart.
    pub window: u64,
    pub text: String,
}

/// Why key bindings cannot work right now, for the UI.
pub type Problem = Arc<Mutex<Option<String>>>;

/// Whether hotkeys work with every keyboard, or with the VIA keyboard only.
pub const ANY_KEYBOARD: bool = cfg!(windows);
/// What to tell the user when it is not there then.
pub const NO_KEYBOARD: &str = "Hotkeys work with the VIA keyboard only, while it is on its cable.";

static TYPED: Mutex<Option<bool>> = Mutex::new(None);

/// Whether the system took the last keys that were pressed for the user; `None` while none
/// were.
pub fn typed() -> Option<bool> {
    *lock(&TYPED)
}

fn note_typed(taken: Option<bool>) {
    *lock(&TYPED) = taken;
}

static ON_TOP: Mutex<Option<bool>> = Mutex::new(None);

/// Whether the window that was last to be kept above the others is; `None` while none was.
pub fn kept_on_top() -> Option<bool> {
    *lock(&ON_TOP)
}

/// This app's own window is in the way of what the user does elsewhere.
const NOT_OWN_WINDOW: &str = "rust-via does not keep its own window on top";
const NO_WINDOW: &str = "no window is in front";

/// Waits for an app or the desktop to do what it was asked. `false` when it does not.
fn soon(is_done: impl Fn() -> bool) -> bool {
    const PATIENCE: Duration = Duration::from_millis(400);
    const LOOK: Duration = Duration::from_millis(10);
    (0..PATIENCE.as_millis() / LOOK.as_millis()).any(|_| {
        let done = is_done();
        if !done {
            thread::sleep(LOOK);
        }
        done
    })
}

/// A display the keyboard's colour can follow.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Display {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// How warm and how busy a chip is, as far as the computer tells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Chip {
    /// Degrees Celsius.
    pub temperature: Option<f32>,
    /// Percent.
    pub load: Option<f32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Vitals {
    pub cpu: Chip,
    pub gpu: Chip,
}

/// Something under way, such as a download or a song.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// The program or the title.
    pub name: String,
    /// From 0 to 1; `None` while it cannot tell how far it is.
    pub done: Option<f32>,
}

/// Signs that nobody is at the computer, as far as it can tell.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Away {
    pub locked: bool,
    pub screen_off: bool,
    /// Since the last key or movement of the mouse, where the system tells.
    pub idle: Option<Duration>,
}

/// Whether something listens to the computer's microphone, and hears anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Microphone {
    pub used: bool,
    pub muted: bool,
}

/// A device that plays sound, such as speakers or a headset.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SoundOutput {
    /// What the system calls it.
    #[serde(skip)]
    pub id: String,
    pub name: String,
    /// The one in use.
    pub current: bool,
}

/// How loud the computer is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Linux goes beyond 100.
    pub percent: u16,
    pub muted: bool,
}

/// A language the computer can type in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Language {
    /// Such as `en-US`, or `us` on Linux.
    pub code: String,
    pub name: String,
}

/// The time here and now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

impl Clock {
    /// Minutes since midnight.
    pub fn minute_of_day(self) -> u16 {
        u16::from(self.hour) * 60 + u16::from(self.minute)
    }

    /// Text that is only known now; `None` for what no clock tells.
    pub fn fill(self, fill: Fill) -> Option<String> {
        let (year, month, day) = (self.year, self.month, self.day);
        Some(match fill {
            Fill::Date => format!("{year}-{month:02}-{day:02}"),
            Fill::Time => format!("{:02}:{:02}", self.hour, self.minute),
            Fill::Year => format!("{year}"),
            Fill::Month => format!("{month:02}"),
            Fill::Day => format!("{day:02}"),
            Fill::Clipboard => return None,
        })
    }
}

/// Minutes since midnight, now.
pub fn minute_of_day() -> u16 {
    clock().minute_of_day()
}

/// Minutes since midnight at a time such as `22:30`.
pub fn minutes(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Where a display or a window is on the desktop, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn lower_half(self) -> Self {
        let height = (self.height / 2).max(1);
        Self {
            y: self.y + self.height - height,
            height,
            ..self
        }
    }

    fn part(self, [left, top, width, height]: Part) -> Self {
        let x = |halves| self.x + self.width * halves / 2;
        let y = |halves| self.y + self.height * halves / 2;
        Self {
            x: x(left),
            y: y(top),
            width: x(left + width) - x(left),
            height: y(top + height) - y(top),
        }
    }

    #[cfg(target_os = "linux")]
    fn within(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Self {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width) - x,
            height: (self.y + self.height).min(other.y + other.height) - y,
        }
    }

    /// The same place on another display, and the same share of it.
    fn carried(self, from: Self, to: Self) -> Self {
        Self {
            x: to.x + (self.x - from.x) * to.width / from.width,
            y: to.y + (self.y - from.y) * to.height / from.height,
            width: self.width * to.width / from.width,
            height: self.height * to.height / from.height,
        }
    }

    fn overlap(self, other: Self) -> i64 {
        let shared = |a: i32, a_size: i32, b: i32, b_size: i32| {
            i64::from(((a + a_size).min(b + b_size) - a.max(b)).max(0))
        };
        shared(self.x, self.width, other.x, other.width)
            * shared(self.y, self.height, other.y, other.height)
    }
}

/// Where a window goes, given the usable part of each display.
fn destination(window: Area, displays: &[Area], to: Move) -> Option<Area> {
    let on = (0..displays.len()).max_by_key(|&i| displays[i].overlap(window))?;
    match to {
        Move::To(part) => Some(displays[on].part(part)),
        Move::NextDisplay => {
            let next = displays[(on + 1) % displays.len()];
            Some(window.carried(displays[on], next))
        }
        Move::Maximize(_) | Move::Minimize => None,
    }
}

/// The displays, in the order used to choose one: the primary first, then left to right.
pub fn displays() -> Result<Vec<Display>> {
    Ok(ordered()?.into_iter().map(|(display, _)| display).collect())
}

/// Where a display is, chosen by its place in `displays`.
pub fn area(index: usize) -> Result<Area> {
    ordered()?
        .into_iter()
        .nth(index)
        .map(|(_, area)| area)
        .ok_or_else(|| anyhow!("display {} is not connected", index + 1))
}

fn ordered() -> Result<Vec<(Display, Area)>> {
    let mut found = monitors()?;
    found.sort_by_key(|(display, area)| (!display.primary, area.x, area.y));
    Ok(found)
}

/// The top-left corners of `size`-pixel patches centred on a grid over `area`.
#[cfg(any(target_os = "linux", test))]
fn grid(area: Area, (columns, rows): (i32, i32), size: i32) -> impl Iterator<Item = (i32, i32)> {
    (0..rows).flat_map(move |row| {
        (0..columns).map(move |column| {
            let x = area.x + (2 * column + 1) * area.width / (2 * columns) - size / 2;
            let y = area.y + (2 * row + 1) * area.height / (2 * rows) - size / 2;
            (x, y)
        })
    })
}

/// Carries out one step about keys. Others go to whoever knows about them.
pub fn perform(output: &mut Output, step: Step) {
    match step {
        Step::Key(key, press) => output.key(key, press),
        Step::Text(text) => output.text(&text),
        Step::Mask => output.mask(),
        Step::Wait(time) => thread::sleep(time),
        Step::Fill(_) | Step::Act(_) | Step::Later(_) | Step::Playing(_) => {}
    }
}

/// Carries out steps at once, so remapped keys keep their place among other keys
/// and Win or Alt is masked before it is let go. What takes time goes to the worker.
fn dispatch(steps: Vec<Step>, output: &mut Output, later: &Sender<Task>) {
    for step in steps {
        match step {
            Step::Later(steps) => {
                let asker = Asker::Key;
                let _ = later.send(Task { steps, asker });
            }
            step => perform(output, step),
        }
    }
}

/// Does something to the computer. Returns acts that are about this app. `report`
/// hears about what turns out later not to work: a command, or a display.
pub fn act(act: Act, report: impl FnOnce(&Error) + Send + 'static) -> Result<Option<Act>> {
    match act {
        Act::Run(command) => run(command, report)?,
        Act::Open(app) => opening::open(&app, &Opener { by_key: false })?,
        Act::OpenNext(app) => opening::open(&app, &Opener { by_key: true })?,
        Act::Volume(volume) => set_volume(volume)?,
        Act::Brightness(change) => change_brightness(change, report),
        Act::Output(name) => switch_sound_output(&name)?,
        Act::Language(name) => switch_layout(&name)?,
        Act::Window(to) => place_window(to)?,
        Act::OnTop(turn) => keep_on_top_now(turn)?,
        Act::System(what) => power(what)?,
        act => return Ok(Some(act)),
    }
    Ok(None)
}

/// Keeps the window in front above the others, or no longer, and notes which it is now.
fn keep_on_top_now(turn: Turn) -> Result<()> {
    let is_on_top = keep_on_top(turn)?;
    *lock(&ON_TOP) = Some(is_on_top);
    Ok(())
}

/// Plays sound through the device with this name, or through the `next` one.
fn switch_sound_output(wanted: &str) -> Result<()> {
    let all = sound_outputs()?;
    ensure!(!all.is_empty(), "there is no sound device");
    let names: Vec<&str> = all.iter().map(|output| output.name.as_str()).collect();
    let current = all.iter().find(|output| output.current);
    let name = actions::pick(&names, wanted, current.map(|output| output.name.as_str()));
    let output = all.iter().find(|output| Some(output.name.as_str()) == name);
    use_sound_output(output.with_context(|| format!("\"{wanted}\" is not connected"))?)
}

/// This computer, to open things on.
struct Opener {
    /// A key goes on to the next window with each press. Nobody looks at what others do, so
    /// they bring up the one used last.
    by_key: bool,
}

impl Computer for Opener {
    fn named(&self, name: &str) -> Option<App> {
        apps::named(name)
    }

    fn look_again(&self, wanted: &str) -> Option<App> {
        apps::look_again(wanted)
    }

    fn bring(&self, program: &Program) -> Result<bool> {
        static ROUND: Mutex<Round> = Mutex::new(Round::new());
        raise(program, |windows| match self.by_key {
            true => lock(&ROUND).press(windows),
            false => windows.last_used(),
        })
    }

    fn start(&self, wanted: &str) -> Result<()> {
        start(wanted)
    }

    fn launch(&self, app: &App) -> Result<()> {
        launch(app)
    }
}

/// Runs a command line without waiting for it. The shell starts even when there is
/// no such command, so how it ends says whether it was written right.
fn run(command: String, report: impl FnOnce(&Error) + Send + 'static) -> Result<()> {
    let failed = || format!("could not run \"{command}\"");
    let mut child = shell(&command).spawn().with_context(failed)?;
    let begun = Instant::now();
    thread::spawn(move || {
        let ended = child.wait();
        if let Some(code) = ended.ok().and_then(|status| status.code())
            && let Some(problem) = complaint(&command, code, begun.elapsed())
        {
            report(&problem);
        }
    });
    Ok(())
}

/// What to say about a command that ended with this code after some time.
fn complaint(command: &str, code: i32, after: Duration) -> Option<Error> {
    /// What ran for longer did run: how it ends is up to the user.
    const AT_ONCE: Duration = Duration::from_secs(5);
    // Explorer opens a folder and answers 1 all the same.
    let program = command.split_whitespace().next().unwrap_or_default();
    let program = program.trim_matches('"').rsplit(['/', '\\']).next();
    let explorer = cfg!(windows) && program.is_some_and(|name| app_id(name) == "explorer");
    let failed = code != 0 && after < AT_ONCE && !explorer;
    failed.then(|| anyhow!("\"{command}\" ended with error {code}; is it written right?"))
}

/// Starts a program without waiting for it.
#[cfg(target_os = "linux")]
fn spawn(mut command: Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    // Reap it when it ends.
    thread::spawn(move || child.wait());
    Ok(())
}

/// A program that runs without a console window.
#[cfg(windows)]
pub fn background_command(program: impl AsRef<OsStr>) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// A program that runs without a console window.
#[cfg(not(windows))]
pub fn background_command(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}

#[cfg(windows)]
pub fn codex_command() -> Command {
    // Also find the npm shim, which Windows does not run by its bare name.
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&paths)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["codex.exe", "codex.cmd"].map(|name| dir.join(name)))
        .find(|path| path.is_file());
    background_command(found.unwrap_or_else(|| "codex".into()))
}

#[cfg(not(windows))]
pub fn codex_command() -> Command {
    background_command("codex")
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut shell = background_command("cmd");
    shell.arg("/C").raw_arg(command);
    shell
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = background_command("sh");
    shell.arg("-c").arg(command);
    shell
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn hears_about_commands_that_do_not_work() {
        let (tell, told) = mpsc::channel();
        let run = |command: &str| {
            let tell = tell.clone();
            let report = move |error: &Error| tell.send(error.to_string()).unwrap();
            run(command.into(), report).unwrap();
        };
        run("exit 0");
        run("exit 3");
        let first = told.recv().unwrap();
        assert_eq!(first, "\"exit 3\" ended with error 3; is it written right?");
        run("no-such-program-here");
        assert!(told.recv().unwrap().contains("no-such-program-here"));

        let complaint = |code, seconds| complaint("a", code, Duration::from_secs(seconds));
        assert!(complaint(1, 4).is_some());
        assert!(complaint(1, 60).is_none(), "it did run");
        assert!(complaint(0, 0).is_none());
    }

    #[test]
    fn does_not_wait_for_a_command() {
        let begun = Instant::now();
        run("sleep 3".into(), |_| ()).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn spreads_samples_over_the_display() {
        let area = Area {
            x: 1920,
            y: 0,
            width: 1600,
            height: 900,
        };
        let corners: Vec<_> = grid(area, (16, 9), 8).collect();
        assert_eq!(corners.len(), 16 * 9);
        assert_eq!(corners[0], (1920 + 50 - 4, 50 - 4));
        assert_eq!(corners[16 * 9 - 1], (1920 + 1550 - 4, 850 - 4));

        let lower = area.lower_half();
        assert_eq!((lower.x, lower.y, lower.height), (1920, 450, 450));
    }

    #[test]
    fn tells_the_time() {
        let now = Clock {
            year: 2026,
            month: 3,
            day: 7,
            hour: 9,
            minute: 5,
        };
        let at = |fill| now.fill(fill).unwrap();
        assert_eq!(at(Fill::Date), "2026-03-07");
        assert_eq!(at(Fill::Time), "09:05");
        let day = [Fill::Day, Fill::Month, Fill::Year].map(at);
        assert_eq!(day.join("."), "07.03.2026");
        assert!(clock().year >= 2026);
        assert!(minute_of_day() < 24 * 60);
    }

    #[test]
    #[ignore = "uses the clipboard of the computer; run it by hand with --ignored"]
    fn puts_everything_back_into_the_clipboard() {
        let mut clipboard = Clipboard::default();
        let before = clipboard.keep().unwrap();
        clipboard.put("é→👍").unwrap();
        assert_eq!(clipboard.text().unwrap().as_deref(), Some("é→👍"));
        clipboard.put_back(&before).unwrap();
        let after = clipboard.keep().unwrap();
        assert!(before.iter().all(|form| after.contains(form)));
    }

    #[test]
    fn places_windows() {
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let displays = [area(0, 0, 1921, 1040), area(1921, 0, 1000, 520)];
        let window = area(100, 104, 960, 520);
        let to = |to| destination(window, &displays, to);
        let left = to(Move::To([0, 0, 1, 2])).unwrap();
        let right = to(Move::To([1, 0, 1, 2])).unwrap();
        assert_eq!(left, area(0, 0, 960, 1040));
        assert_eq!(right, area(960, 0, 961, 1040), "no gap between halves");
        assert_eq!(
            to(Move::NextDisplay),
            Some(area(1921 + 52, 52, 499, 260)),
            "as large a part of the smaller display"
        );
        let there = area(2000, 0, 100, 100);
        let back = destination(there, &displays, Move::NextDisplay).unwrap();
        assert!(back.x < 1921);
        assert_eq!(to(Move::Maximize(Turn::Flip)), None);
        assert_eq!(destination(window, &[], Move::NextDisplay), None);
    }
}
