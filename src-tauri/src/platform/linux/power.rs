//! Locking the computer, sending it to sleep, and keeping it awake.

use std::time::Duration;
use std::{io, thread};

use anyhow::{Context, Result, ensure};
use x11rb::connection::Connection as _;
use x11rb::protocol::dpms::{ConnectionExt as _, DPMSMode};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

use super::on_wayland;
use crate::actions::Power;
use crate::platform::background_command;

pub fn power(what: Power) -> Result<()> {
    match what {
        Power::Lock => run("loginctl", &["lock-session"]),
        Power::Sleep => run("systemctl", &["suspend"]),
        Power::ScreenOff => screen_off(),
    }
}

/// Whether all that `Power::Sleep` can do here is to turn the screen off.
pub fn sleep_is_screen_off() -> bool {
    false
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    let answer = background_command(program).args(args).output();
    let answer = answer.with_context(|| format!("cannot run {program}"))?;
    let problem = String::from_utf8_lossy(&answer.stderr);
    ensure!(
        answer.status.success(),
        "{program} {}: {}",
        args.join(" "),
        problem.trim()
    );
    Ok(())
}

fn screen_off() -> Result<()> {
    ensure!(
        !on_wayland(),
        "on Wayland only the desktop itself can turn the screen off"
    );
    // Letting go of the key would turn it on again.
    thread::sleep(Duration::from_millis(700));
    let (connection, _) = super::screen::x11::connect()?;
    let refused = "this display cannot be turned off";
    connection.dpms_enable().context(refused)?.check()?;
    connection.dpms_force_level(DPMSMode::OFF)?.check()?;
    connection.flush()?;
    Ok(())
}

/// Keeps the computer awake for as long as it lives.
pub struct Awake {
    /// Desktops forget a wish when the program that had it is gone from the bus.
    _screen: Option<Connection>,
    /// The session manager does when this is closed.
    _idle: Option<OwnedFd>,
}

impl Awake {
    pub fn start() -> Result<Self> {
        let (screen, idle) = (keep_screen(), keep_session());
        if let (Err(error), Err(_)) = (&screen, &idle) {
            return Err(io::Error::other(error.to_string()))
                .context("this desktop cannot be kept awake");
        }
        Ok(Self {
            _screen: screen.ok(),
            _idle: idle.ok(),
        })
    }
}

const WHO: &str = "rust-via";
const WHY: &str = "Asked to stay awake";

fn keep_screen() -> zbus::Result<Connection> {
    let service = "org.freedesktop.ScreenSaver";
    let bus = Connection::session()?;
    bus.call_method(
        Some(service),
        "/org/freedesktop/ScreenSaver",
        Some(service),
        "Inhibit",
        &(WHO, WHY),
    )?;
    Ok(bus)
}

fn keep_session() -> zbus::Result<OwnedFd> {
    let answer = Connection::system()?.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        Some("org.freedesktop.login1.Manager"),
        "Inhibit",
        &("idle", WHO, WHY, "block"),
    )?;
    answer.body().deserialize()
}
