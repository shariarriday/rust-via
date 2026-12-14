//! What differs between operating systems: which app is in front, watching the
//! keyboard's keys, and pressing keys for the user. Each OS module offers
//! `Foreground`, `Output` and `watch_keys`.

use std::process::Command;
use std::{io, thread};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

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
