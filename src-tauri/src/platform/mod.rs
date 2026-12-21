//! What differs between operating systems: which app is in front, watching the
//! keyboard's keys, pressing keys for the user, and sampling the screen. Each OS
//! module offers `Foreground`, `Output`, `watch_keys`, `Capture` and `monitors`.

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

/// Where a display is on the desktop, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Samples taken across and down the screen.
const GRID: (i32, i32) = (16, 9);

/// The displays, in the order used to choose one: the primary first, then left to right.
pub fn displays() -> Result<Vec<Display>> {
    Ok(ordered()?.into_iter().map(|(display, _)| display).collect())
}

/// Starts sampling a display, chosen by its place in `displays`.
pub fn capture(index: usize) -> Result<Capture> {
    let (_, area) = ordered()?
        .into_iter()
        .nth(index)
        .ok_or_else(|| anyhow!("display {} is not connected", index + 1))?;
    Capture::new(area)
}

fn ordered() -> Result<Vec<(Display, Area)>> {
    let mut found = monitors()?;
    found.sort_by_key(|(display, area)| (!display.primary, area.x, area.y));
    Ok(found)
}

/// The top-left corners of `size`-pixel patches centred on a grid over `area`.
#[cfg(any(target_os = "linux", test))]
fn grid(area: Area, size: i32) -> impl Iterator<Item = (i32, i32)> {
    let (columns, rows) = GRID;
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

pub fn codex_command() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("codex");
        // Also support the npm shim installed alongside the native CLI.
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths).filter(|p| p.is_absolute()) {
                if let Some(path) = ["codex.exe", "codex.cmd"]
                    .map(|name| dir.join(name))
                    .into_iter()
                    .find(|p| p.is_file())
                {
                    command = Command::new(path);
                    break;
                }
            }
        }
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    Command::new("codex")
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut shell = Command::new("cmd");
    shell
        .arg("/C")
        .raw_arg(command)
        .creation_flags(CREATE_NO_WINDOW);
    shell
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = Command::new("sh");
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
        let corners: Vec<_> = grid(area, 8).collect();
        assert_eq!(corners.len(), 16 * 9);
        assert_eq!(corners[0], (1920 + 50 - 4, 50 - 4));
        assert_eq!(corners[16 * 9 - 1], (1920 + 1550 - 4, 850 - 4));
    }
}
