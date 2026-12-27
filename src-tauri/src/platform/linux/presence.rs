//! Whether somebody is at the computer: the session manager knows whether it is
//! locked, and X11 or the desktop how long nothing was pressed.

use std::time::Duration;

use x11rb::protocol::dpms::{ConnectionExt as _, DPMSMode};
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::Window;
use x11rb::rust_connection::RustConnection;
use zbus::blocking::Connection;

use super::idle::Idle;
use super::on_wayland;
use crate::platform::{Away, Clock};

pub struct Presence {
    system: Option<Connection>,
    session: Option<Connection>,
    x11: Option<(RustConnection, Window)>,
    wayland: Option<Idle>,
}

impl Presence {
    pub fn new() -> Self {
        let x11 = || super::screen::x11::connect().ok();
        Self {
            system: Connection::system().ok(),
            session: Connection::session().ok(),
            x11: if on_wayland() { None } else { x11() },
            wayland: Idle::connect().ok(),
        }
    }

    pub fn read(&mut self) -> Away {
        Away {
            locked: self.locked(),
            screen_off: self.screen_off().unwrap_or(false),
            idle: self.idle(),
        }
    }

    fn locked(&self) -> bool {
        // Most desktops tell the session manager, and older lockers answer for themselves.
        let hint = self.system.as_ref().and_then(|bus| {
            let session = zbus::blocking::Proxy::new(
                bus,
                "org.freedesktop.login1",
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
            );
            session.ok()?.get_property::<bool>("LockedHint").ok()
        });
        hint == Some(true) || self.ask("org.freedesktop.ScreenSaver", "GetActive") == Some(true)
    }

    fn ask<T: zbus::zvariant::Type + serde::de::DeserializeOwned>(
        &self,
        service: &str,
        question: &str,
    ) -> Option<T> {
        let path = match service {
            "org.gnome.Mutter.IdleMonitor" => "/org/gnome/Mutter/IdleMonitor/Core",
            _ => "/org/freedesktop/ScreenSaver",
        };
        let bus = self.session.as_ref()?;
        let answer = bus.call_method(Some(service), path, Some(service), question, &());
        answer.ok()?.body().deserialize().ok()
    }

    fn screen_off(&self) -> Option<bool> {
        let (connection, _) = self.x11.as_ref()?;
        let screen = connection.dpms_info().ok()?.reply().ok()?;
        Some(screen.state && screen.power_level != DPMSMode::ON)
    }

    fn idle(&mut self) -> Option<Duration> {
        if let Some(idle) = &mut self.wayland {
            return idle.read();
        }
        if let Some((connection, root)) = &self.x11 {
            let info = connection
                .screensaver_query_info(*root)
                .ok()?
                .reply()
                .ok()?;
            return Some(Duration::from_millis(info.ms_since_user_input.into()));
        }
        let ms = self.ask::<u64>("org.gnome.Mutter.IdleMonitor", "GetIdletime")?;
        Some(Duration::from_millis(ms))
    }
}

/// The time here and now.
pub fn clock() -> Clock {
    // SAFETY: both calls only fill in what they are given.
    let now = unsafe {
        let (mut now, seconds) = (std::mem::zeroed(), libc::time(std::ptr::null_mut()));
        libc::localtime_r(&seconds, &mut now);
        now
    };
    Clock {
        year: (now.tm_year + 1900) as u16,
        month: (now.tm_mon + 1) as u8,
        day: now.tm_mday as u8,
        hour: now.tm_hour as u8,
        minute: now.tm_min as u8,
    }
}
