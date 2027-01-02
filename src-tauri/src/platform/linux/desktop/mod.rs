//! Windows on the desktop: which is in front, bringing one there and moving it.
//!
//! X11 lets any program do this. Wayland leaves it to each desktop: Sway,
//! Hyprland and others share a protocol, KDE runs scripts, and GNOME needs an
//! extension.

mod gnome;
mod kwin;
mod wlr;
mod x11;

use std::path::Path;
use std::time::Duration;
use std::{env, thread};

use anyhow::{Context, Result, bail};

use super::on_wayland;
use crate::actions::{Move, Turn};
use crate::platform::apps::{Program, file_name};
use crate::platform::opening::missing;
use crate::platform::round::{Go, Windows};
use crate::platform::{Title, background_command, spawn};

/// A desktop this app can ask about its windows.
trait Desktop {
    /// The program in front, such as `firefox`.
    fn app(&mut self) -> Option<String>;
    /// The title of its window; `None` where the desktop does not tell.
    fn title(&mut self) -> Option<Title>;
    /// Waits until another window may be in front, but no longer than this. Tells whether one
    /// may be. Not every desktop tells.
    fn wait(&mut self, longest: Duration) -> bool {
        thread::sleep(longest);
        false
    }
    /// Listens for titles no longer, on desktops that tell them by themselves.
    fn forget_titles(&mut self) {}
    /// The windows of a program; none where the desktop does not say.
    fn windows(&mut self, _app: &Program) -> Result<Windows> {
        Ok(Windows::default())
    }
    /// Brings one of them to the front, or minimises it.
    fn go(&mut self, _to: Go) -> Result<()> {
        bail!("this desktop does not let programs choose the window in front")
    }
    /// The display that the window in front is on; `None` where the desktop does not tell.
    fn output(&mut self) -> Option<Output> {
        None
    }
    /// Moves the window in front.
    fn place(&mut self, _to: Move) -> Result<()> {
        bail!("this desktop does not let programs move windows")
    }
    /// Keeps the window in front above all others, or lets go of it. Tells which it is then.
    fn keep_on_top(&mut self, _turn: Turn) -> Result<bool> {
        bail!("this desktop does not let programs keep a window on top")
    }
}

/// A display, as the desktop knows it.
#[derive(Debug, PartialEq)]
pub struct Output {
    /// Where it is plugged in, such as `DP-1`.
    pub connector: String,
    /// Empty where nobody tells, or where another display is of the same.
    pub model: String,
}

impl Output {
    pub fn is_built_in(&self) -> bool {
        is_built_in(&self.connector)
    }
}

/// Whether a display that is connected there is that of a laptop.
pub(super) fn is_built_in(connector: &str) -> bool {
    let kinds = ["eDP", "LVDS", "DSI"];
    kinds.iter().any(|kind| connector.starts_with(kind))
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
    file_of(pid).map(|file| file_name(&file).to_owned())
}

/// The same with its whole path.
fn file_of(pid: u32) -> Option<String> {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(exe.to_string_lossy().into_owned())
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

    /// Waits until another window may be in front, but no longer than this. Tells whether one
    /// may be.
    pub fn wait(&mut self, longest: Duration) -> bool {
        match &mut self.0 {
            Ok(desktop) => desktop.wait(longest),
            Err(_) => {
                thread::sleep(longest);
                false
            }
        }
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

/// Whether the desktop tells the id of the app in front, and not its program.
pub(super) fn knows_ids() -> bool {
    on_wayland() && wlr::Wlr::connect().is_ok()
}

/// Whether `raise` can do anything here. GNOME lets no program do it on Wayland. For KDE
/// its name will do, as asking takes a script.
pub fn can_raise() -> bool {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    !on_wayland() || desktops.split(':').any(|name| name == "KDE") || knows_ids()
}

/// Has `choose` pick one of a program's windows, and shows or minimises it. `false` when
/// there is none.
pub fn raise(
    app: &Program,
    _by_key: bool,
    choose: impl FnOnce(&Windows) -> Option<Go>,
) -> Result<bool> {
    let Ok(mut desktop) = connect() else {
        return Ok(false);
    };
    let Some(go) = choose(&desktop.windows(app)?) else {
        return Ok(false);
    };
    desktop.go(go)?;
    Ok(true)
}

/// The display that the window in front is on, if the desktop tells.
pub(super) fn output_in_front() -> Option<Output> {
    connect().ok()?.output()
}

pub fn place_window(to: Move) -> Result<()> {
    connect()?.place(to)
}

pub fn keep_on_top(turn: Turn) -> Result<bool> {
    connect()?.keep_on_top(turn)
}

/// Starts a program by its name or path, or opens a link.
pub fn start(program: &str, _by_key: bool) -> Result<()> {
    if !program.contains("://") && spawn(background_command(program)).is_ok() {
        return Ok(());
    }
    // `xdg-open` does not tell when there is nothing to open.
    let may_be = program.contains([':', '.']) || Path::new(program).exists();
    if !may_be {
        return Err(missing("there is no such program"));
    }
    let mut open = background_command("xdg-open");
    open.arg(program);
    spawn(open).context("this computer has no xdg-open")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_there_is_no_such_program() {
        for name in ["No such app", "/no/such/app"] {
            let error = start(name, true).unwrap_err().to_string();
            assert_eq!(error, "there is no such program");
        }
    }

    #[test]
    #[ignore = "needs a desktop with a window in front that it can keep on top; run it by hand with --ignored"]
    fn keeps_a_window_on_top() {
        for (turn, on) in [
            (Turn::On, true),
            (Turn::On, true),
            (Turn::Flip, false),
            (Turn::Flip, true),
            (Turn::Off, false),
        ] {
            assert_eq!(keep_on_top(turn).unwrap(), on, "{turn:?}");
        }
    }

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
