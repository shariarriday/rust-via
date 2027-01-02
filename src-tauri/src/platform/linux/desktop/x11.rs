//! X11, through the hints every window manager follows (EWMH).

use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use std::{iter, process, thread};

use anyhow::{Context, Result, ensure};
use x11rb::connection::Connection as _;
use x11rb::errors::ConnectionError;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt, EventMask, Window,
};
use x11rb::rust_connection::RustConnection;

use super::{Desktop, Output, file_of};
use crate::actions::{Move, Turn};
use crate::platform::apps::{Program, file_name};
use crate::platform::linux::screen::x11::monitors;
use crate::platform::places::{self, Movable};
use crate::platform::round::{Go, Windows};
use crate::platform::{Area, NO_WINDOW, NOT_OWN_WINDOW, Title, soon};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_SUPPORTED,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_MOVERESIZE_WINDOW,
        _NET_WORKAREA,
        _NET_FRAME_EXTENTS,
        _GTK_FRAME_EXTENTS,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        WM_CHANGE_STATE,
    }
}

/// Who asks: a tool the user controls, rather than an ordinary program.
const FROM_USER: u32 = 2;

pub struct X11 {
    connection: RustConnection,
    root: Window,
    atoms: Atoms,
    /// Whether X11 was asked to tell about the window in front.
    listens: bool,
}

impl X11 {
    pub fn connect() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(Self {
            connection,
            root,
            atoms,
            listens: false,
        })
    }

    /// The numbers a window has under `name`; none when it has no such property.
    fn numbers(&self, window: Window, name: u32) -> Vec<u32> {
        let any = AtomEnum::ANY;
        let asked = self
            .connection
            .get_property(false, window, name, any, 0, 1024);
        let reply = asked.ok().and_then(|asked| asked.reply().ok());
        let numbers = reply.and_then(|reply| Some(reply.value32()?.collect()));
        numbers.unwrap_or_default()
    }

    fn text(&self, window: Window, name: u32) -> Option<String> {
        const LONGEST: u32 = 1024;
        let any = AtomEnum::ANY;
        let asked = self
            .connection
            .get_property(false, window, name, any, 0, LONGEST)
            .ok()?;
        let value = asked.reply().ok()?.value;
        (!value.is_empty()).then(|| String::from_utf8_lossy(&value).into_owned())
    }

    /// Has X11 tell what changes about the desktop, such as the window in front.
    fn listen(&mut self) -> Result<(), ConnectionError> {
        if !self.listens {
            let news = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            self.connection.change_window_attributes(self.root, &news)?;
            self.connection.flush()?;
            self.listens = true;
        }
        Ok(())
    }

    /// Whether X11 has told of another window in front. Takes in all it told.
    fn has_other_front(&self) -> Result<bool, ConnectionError> {
        let front = self.atoms._NET_ACTIVE_WINDOW;
        let mut other = false;
        while let Some(event) = self.connection.poll_for_event()? {
            other |= matches!(event, Event::PropertyNotify(news) if news.atom == front);
        }
        Ok(other)
    }

    /// Waits for news of any kind, but not for longer than this.
    fn wait_for_news(&self, longest: Duration) {
        let mut poll = libc::pollfd {
            fd: self.connection.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `poll` points at one valid pollfd for the duration of the call.
        unsafe { libc::poll(&mut poll, 1, longest.as_millis() as i32 + 1) };
    }

    fn active(&self) -> Option<Window> {
        let active = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW);
        active.first().copied().filter(|&window| window != 0)
    }

    /// Its program, with the whole path.
    fn program(&self, window: Window) -> Option<String> {
        let pid = *self.numbers(window, self.atoms._NET_WM_PID).first()?;
        file_of(pid)
    }

    /// The window that a dialogue belongs to.
    fn owner(&self, window: Window) -> Option<Window> {
        let owner = self.numbers(window, AtomEnum::WM_TRANSIENT_FOR.into());
        owner.first().copied().filter(|&owner| owner != window)
    }

    /// All windows, the last one on top.
    fn every(&self) -> Vec<Window> {
        self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING)
    }

    /// The window in front, or the one that belongs to it when that is a dialogue.
    fn main_in_front(&self, every: &[Window]) -> Option<Window> {
        /// Dialogues can have dialogues, but should not go round in circles.
        const DEEPEST: usize = 8;
        let owner = |&window: &Window| self.owner(window).filter(|owner| every.contains(owner));
        iter::successors(self.active(), owner).take(DEEPEST).last()
    }

    fn is_on_top(&self, window: Window) -> bool {
        let state = self.numbers(window, self.atoms._NET_WM_STATE);
        state.contains(&self.atoms._NET_WM_STATE_ABOVE)
    }

    fn minimize(&self, window: Window) -> Result<()> {
        const ICONIC: u32 = 3;
        self.ask(window, self.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0])
    }

    /// Asks the window manager to do something with a window.
    fn ask(&self, window: Window, what: u32, data: [u32; 5]) -> Result<()> {
        let event = ClientMessageEvent::new(32, window, what, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection
            .send_event(false, self.root, mask, event)?
            .check()?;
        Ok(())
    }

    /// Left, right, top and bottom.
    fn extents(&self, window: Window, name: u32) -> [i32; 4] {
        let sides = self.numbers(window, name);
        let sides: Option<[u32; 4]> = sides.try_into().ok();
        sides.unwrap_or_default().map(|side| side as i32)
    }

    /// What is around a window's own area as far as the user sees: the window
    /// manager's frame, less the shadow a program draws itself.
    fn border(&self, window: Window) -> [i32; 4] {
        let frame = self.extents(window, self.atoms._NET_FRAME_EXTENTS);
        let shadow = self.extents(window, self.atoms._GTK_FRAME_EXTENTS);
        [0, 1, 2, 3].map(|side| frame[side] - shadow[side])
    }

    fn area(&self, window: Window) -> Result<Area> {
        let size = self.connection.get_geometry(window)?.reply()?;
        let place = self
            .connection
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        let [left, right, top, bottom] = self.border(window);
        Ok(Area {
            x: i32::from(place.dst_x) - left,
            y: i32::from(place.dst_y) - top,
            width: i32::from(size.width) + left + right,
            height: i32::from(size.height) + top + bottom,
        })
    }

    /// The displays without panels, as far as the window manager tells.
    fn usable(&self) -> Result<Vec<Area>> {
        let work = self.numbers(self.root, self.atoms._NET_WORKAREA);
        let work = work.first_chunk::<4>().map(|w| w.map(|n| n as i32));
        let monitors = monitors(&self.connection, self.root)?.into_iter();
        Ok(monitors
            .map(|(_, area)| match work {
                Some([x, y, width, height]) => area.within(Area {
                    x,
                    y,
                    width,
                    height,
                }),
                None => area,
            })
            .collect())
    }

    /// Adds (1), removes (0) or switches (2) "maximised".
    fn maximize(&self, window: Window, how: u32) -> Result<()> {
        let atoms = &self.atoms;
        let (across, down) = (
            atoms._NET_WM_STATE_MAXIMIZED_HORZ,
            atoms._NET_WM_STATE_MAXIMIZED_VERT,
        );
        self.ask(
            window,
            atoms._NET_WM_STATE,
            [how, across, down, FROM_USER, 0],
        )
    }
}

impl Desktop for X11 {
    fn app(&mut self) -> Option<String> {
        let program = self.program(self.active()?)?;
        Some(file_name(&program).to_owned())
    }

    fn title(&mut self) -> Option<Title> {
        // It may have closed since: then it has no title.
        let window = self.active().unwrap_or_default();
        // Old programs only have the second one.
        let names = [self.atoms._NET_WM_NAME, AtomEnum::WM_NAME.into()];
        let text = names.into_iter().find_map(|name| self.text(window, name));
        Some(Title {
            window: window.into(),
            text: text.unwrap_or_default(),
        })
    }

    fn wait(&mut self, longest: Duration) -> bool {
        let until = Instant::now() + longest;
        let left = || until.saturating_duration_since(Instant::now());
        let mut told = self.listen().and_then(|()| self.has_other_front());
        while let Ok(false) = told
            && !left().is_zero()
        {
            self.wait_for_news(left());
            told = self.has_other_front();
        }
        told.unwrap_or_else(|_| {
            // X11 is gone, and every window with it.
            thread::sleep(left());
            false
        })
    }

    fn windows(&mut self, app: &Program) -> Result<Windows> {
        let every = self.every();
        // Some windows belong to one that nobody sees.
        let owner = |&window: &Window| self.owner(window).filter(|owner| every.contains(owner));
        let is_listed = |&window: &Window| {
            let state = self.numbers(window, self.atoms._NET_WM_STATE);
            !state.contains(&self.atoms._NET_WM_STATE_SKIP_TASKBAR)
        };
        let ours = |&window: &Window| self.program(window).is_some_and(|file| app.is(&file));
        // The last one is on top.
        let all = every.iter().rev().copied().filter(ours);
        let all: Vec<Window> = all
            .filter(|window| owner(window).is_none() && is_listed(window))
            .collect();
        let front = self.main_in_front(&every);
        Ok(Windows {
            front: front.filter(|front| all.contains(front)).map(u64::from),
            all: all.into_iter().map(u64::from).collect(),
        })
    }

    fn go(&mut self, to: Go) -> Result<()> {
        match to {
            Go::Minimize(window) => self.minimize(window as Window),
            Go::Show(window) => self.ask(
                window as Window,
                self.atoms._NET_ACTIVE_WINDOW,
                [FROM_USER, 0, 0, 0, 0],
            ),
        }
    }

    fn keep_on_top(&mut self, turn: Turn) -> Result<bool> {
        let atoms = &self.atoms;
        let window = self.main_in_front(&self.every()).context(NO_WINDOW)?;
        let kind = self.numbers(window, atoms._NET_WM_WINDOW_TYPE);
        let no_window = [
            atoms._NET_WM_WINDOW_TYPE_DESKTOP,
            atoms._NET_WM_WINDOW_TYPE_DOCK,
        ];
        ensure!(!no_window.iter().any(|no| kind.contains(no)), NO_WINDOW);
        let process = self.numbers(window, atoms._NET_WM_PID);
        ensure!(process.first() != Some(&process::id()), NOT_OWN_WINDOW);
        let supported = self.numbers(self.root, atoms._NET_SUPPORTED);
        ensure!(
            supported.contains(&atoms._NET_WM_STATE_ABOVE),
            "this window manager does not keep windows on top"
        );
        let on = turn.after(self.is_on_top(window));
        let state = atoms._NET_WM_STATE_ABOVE;
        self.ask(
            window,
            atoms._NET_WM_STATE,
            [on.into(), state, 0, FROM_USER, 0],
        )?;
        ensure!(
            soon(|| self.is_on_top(window) == on),
            "the window manager did not do that to this window"
        );
        Ok(on)
    }

    fn output(&mut self) -> Option<Output> {
        let window = self.area(self.active()?).ok()?;
        let all = monitors(&self.connection, self.root).ok()?.into_iter();
        let (display, _) = all.max_by_key(|(_, area)| area.overlap(window))?;
        Some(Output {
            connector: display.name,
            model: String::new(),
        })
    }

    fn place(&mut self, to: Move) -> Result<()> {
        let window = self.active().context(NO_WINDOW)?;
        match to {
            Move::Minimize => self.minimize(window),
            Move::Maximize(turn) => {
                let how = match turn {
                    Turn::Off => 0,
                    Turn::On => 1,
                    Turn::Flip => 2,
                };
                self.maximize(window, how)
            }
            _ => places::place(&mut Front { x11: self, window }, &self.usable()?, to),
        }
    }
}

/// The window to move.
struct Front<'a> {
    x11: &'a X11,
    window: Window,
}

impl Movable for Front<'_> {
    /// The window manager does it, which does not say when.
    const PATIENCE: Duration = Duration::from_secs(1);
    /// X11 has one scale for all displays, or leaves it to each program, which goes by what
    /// it was given.
    const RESCALES: bool = false;

    fn id(&self) -> u64 {
        self.window.into()
    }

    fn area(&mut self) -> Result<Area> {
        self.x11.area(self.window)
    }

    fn is_maximized(&self, _: Area) -> bool {
        let atoms = &self.x11.atoms;
        let state = self.x11.numbers(self.window, atoms._NET_WM_STATE);
        state.contains(&atoms._NET_WM_STATE_MAXIMIZED_HORZ)
    }

    fn maximize(&mut self, on: bool) -> Result<()> {
        self.x11.maximize(self.window, on.into())
    }

    fn ask(&mut self, to: Area) -> Result<()> {
        // The frame's corner, and the size inside the frame.
        let shadow = self
            .x11
            .extents(self.window, self.x11.atoms._GTK_FRAME_EXTENTS);
        let [left, right, top, bottom] = self.x11.border(self.window);
        const CORNER_AND_SIZE: u32 = 0xF << 8;
        const TOP_LEFT: u32 = 1;
        let how = TOP_LEFT | CORNER_AND_SIZE | FROM_USER << 12;
        let place = [
            to.x - shadow[0],
            to.y - shadow[2],
            to.width - left - right,
            to.height - top - bottom,
        ];
        let [x, y, width, height] = place.map(|n| n as u32);
        self.x11.ask(
            self.window,
            self.x11.atoms._NET_MOVERESIZE_WINDOW,
            [how, x, y, width, height],
        )
    }
}

#[cfg(test)]
mod tests {
    use x11rb::protocol::xproto::PropMode;
    use x11rb::wrapper::ConnectionExt as _;

    use super::*;

    /// Stands in for the window manager, so there must be none.
    #[test]
    #[ignore = "needs X11 without a window manager; run it by hand with --ignored"]
    fn hears_of_another_window_in_front() {
        const LONG: Duration = Duration::from_secs(10);
        const SHORT: Duration = Duration::from_millis(50);
        let (mut x11, manager) = (X11::connect().unwrap(), X11::connect().unwrap());
        let set = |name, to: u32| {
            let (root, kind) = (manager.root, AtomEnum::WINDOW);
            let connection = &manager.connection;
            let set = connection.change_property32(PropMode::REPLACE, root, name, kind, &[to]);
            set.unwrap().check().unwrap();
        };
        let (front, list) = (
            manager.atoms._NET_ACTIVE_WINDOW,
            manager.atoms._NET_CLIENT_LIST_STACKING,
        );
        let begun = Instant::now();
        assert!(!x11.wait(SHORT) && begun.elapsed() >= SHORT);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(SHORT);
                set(front, 7);
            });
            assert!(x11.wait(LONG) && begun.elapsed() < LONG / 2);
        });
        // While somebody was still looking, and asked other things.
        (8..11).for_each(|window| set(front, window));
        assert_eq!(x11.active(), Some(10));
        assert!(x11.wait(LONG));
        set(list, 7);
        assert!(!x11.wait(SHORT), "other news");
    }
}
