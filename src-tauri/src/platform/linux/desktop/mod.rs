//! Windows on the desktop: which is in front, bringing one there and moving it.
//!
//! X11 lets any program do this. Wayland leaves it to each desktop: Sway,
//! Hyprland and others share a protocol, KDE runs scripts, and GNOME needs an
//! extension.

mod gnome;
mod kwin;
mod wlr;
mod x11;

use anyhow::{Context, Result, bail};

use super::on_wayland;
use crate::actions::Move;
use crate::platform::{Title, background_command, spawn};

/// A desktop this app can ask about its windows.
trait Desktop {
    /// The program in front, such as `firefox`.
    fn app(&mut self) -> Option<String>;
    /// The title of its window; `None` where the desktop does not tell.
    fn title(&mut self) -> Option<Title>;
    /// Listens for titles no longer, on desktops that tell them by themselves.
    fn forget_titles(&mut self) {}
    /// Brings the last used window of a program to the front. `false` when it
    /// has none, or the desktop does not say.
    fn raise(&mut self, _app: &str) -> Result<bool> {
        Ok(false)
    }
    /// Moves the window in front.
    fn place(&mut self, _to: Move) -> Result<()> {
        bail!("this desktop does not let programs move windows")
    }
}

fn connect() -> Result<Box<dyn Desktop>> {
    if !on_wayland() {
        return Ok(Box::new(x11::X11::connect()?));
    }
    if let Ok(desktop) = wlr::Wlr::connect() {
        return Ok(Box::new(desktop));
    }
    if let Ok(desktop) = kwin::KWin::connect() {
        return Ok(Box::new(desktop));
    }
    Ok(Box::new(gnome::Gnome::connect()?))
}

/// The program a Wayland app id stands for, as far as one can tell:
/// `org.gnome.Nautilus` is `Nautilus`.
pub(super) fn program(id: &str) -> &str {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    match id.matches('.').count() {
        0 => id,
        _ => id.rsplit('.').next().unwrap_or(id),
    }
}

/// The file name of a running program.
pub(super) fn program_of(pid: u32) -> Option<String> {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(exe.file_name()?.to_string_lossy().into_owned())
}

pub struct Foreground(Result<Box<dyn Desktop>>);

impl Foreground {
    pub fn new() -> Self {
        Self(connect())
    }

    /// The program file name of the app in front, such as `firefox`.
    pub fn app(&mut self) -> Option<String> {
        self.0.as_mut().ok()?.app()
    }

    /// The title of its window; `None` where the desktop does not tell.
    pub fn title(&mut self) -> Option<Title> {
        self.0.as_mut().ok()?.title()
    }

    /// No title is wanted any more.
    pub fn forget_titles(&mut self) {
        if let Ok(desktop) = &mut self.0 {
            desktop.forget_titles();
        }
    }

    /// Why the app in front cannot be told.
    pub fn problem(&self) -> Option<String> {
        let error = self.0.as_ref().err()?;
        Some(format!("Only the default profile applies: {error:#}"))
    }
}

/// The app in front right now, where a desktop answers at once.
pub fn app_in_front() -> Option<String> {
    match on_wayland() {
        true => wlr::Wlr::connect().ok()?.app(),
        false => x11::X11::connect().ok()?.app(),
    }
}

pub fn raise(app: &str) -> Result<bool> {
    connect().map_or(Ok(false), |mut desktop| desktop.raise(app))
}

pub fn place_window(to: Move) -> Result<()> {
    connect()?.place(to)
}

/// Starts a program by its name or path, or opens a link.
pub fn start(program: &str) -> Result<()> {
    if !program.contains("://") && spawn(background_command(program)).is_ok() {
        return Ok(());
    }
    let mut open = background_command("xdg-open");
    open.arg(program);
    spawn(open).context("there is no such program")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_programs_by_their_app_ids() {
        for (id, name) in [
            ("firefox", "firefox"),
            ("org.gnome.Nautilus", "Nautilus"),
            ("com.mitchellh.ghostty", "ghostty"),
            ("org.telegram.desktop", "telegram"),
        ] {
            assert_eq!(program(id), name);
        }
    }
}
