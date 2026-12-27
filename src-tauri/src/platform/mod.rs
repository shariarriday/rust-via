//! What differs between operating systems: which app is in front, watching the
//! keyboard's keys, pressing keys for the user, sampling the screen, hearing the
//! sound, reading sensors and seeing what is under way. Each OS module offers
//! `Foreground`, `Output`, `watch_keys`, `Capture`, `monitors`, `Recording`,
//! `Sensors` and `Watcher`.

use std::ffi::OsStr;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::{io, thread};

use anyhow::{Result, anyhow};
use serde::Serialize;

use crate::engine::{self, Step};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

mod audio;
pub use audio::Audio;

#[cfg(any(windows, test))]
mod hardware_monitor;

/// Why key bindings cannot work right now, for the UI.
pub type Problem = Arc<Mutex<Option<String>>>;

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

/// Where a display is on the desktop, in pixels.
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

/// Carries out one step.
pub fn perform(output: &mut Output, step: Step) {
    match step {
        Step::Key(key, press) => output.key(key, press),
        Step::Text(text) => output.text(&text),
        Step::Mask => output.mask(),
        Step::Wait(time) => thread::sleep(time),
        Step::Run(command) => {
            if let Err(error) = run(&command) {
                eprintln!("could not run \"{command}\": {error}");
            }
        }
        // Not about keys: `background` does it.
        Step::Toggle(_) => {}
    }
}

/// Carries out quick steps at once, so remapped keys keep their place among
/// other keys and Win or Alt is masked before it is let go. Steps that wait or
/// start programs go to the worker instead.
fn dispatch(mut steps: Vec<Step>, output: &mut Output, later: &Sender<Vec<Step>>) {
    let quick = match engine::instant(&steps) {
        true => steps.len(),
        false => steps.iter().take_while(|step| **step == Step::Mask).count(),
    };
    let rest = steps.split_off(quick);
    steps.into_iter().for_each(|step| perform(output, step));
    if !rest.is_empty() {
        let _ = later.send(rest);
    }
}

/// Runs a command line through the system shell, without waiting for it.
pub fn run(command: &str) -> io::Result<()> {
    let mut child = shell(command).spawn()?;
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
    use super::*;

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
}
