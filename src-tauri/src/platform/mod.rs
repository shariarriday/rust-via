//! What differs between operating systems: which app is in front, watching the
//! keyboard's keys, and pressing keys for the user. Each OS module offers
//! `Foreground`, `Output` and `watch_keys`.

use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::{io, thread};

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
