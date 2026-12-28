//! X11, through the hints every window manager follows (EWMH).

use anyhow::{Context, Result, ensure};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window};
use x11rb::rust_connection::RustConnection;

use super::{Desktop, program_of};
use crate::actions::{Move, Turn};
use crate::platform::linux::screen::x11::monitors;
use crate::platform::{Area, Title, destination};
use crate::profiles::app_id;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_MOVERESIZE_WINDOW,
        _NET_WORKAREA,
        _NET_FRAME_EXTENTS,
        _GTK_FRAME_EXTENTS,
        WM_CHANGE_STATE,
    }
}

/// Who asks: a tool the user controls, rather than an ordinary program.
const FROM_USER: u32 = 2;

pub struct X11 {
    connection: RustConnection,
    root: Window,
    atoms: Atoms,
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

    fn active(&self) -> Option<Window> {
        let active = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW);
        active.first().copied().filter(|&window| window != 0)
    }

    fn program(&self, window: Window) -> Option<String> {
        let pid = *self.numbers(window, self.atoms._NET_WM_PID).first()?;
        program_of(pid)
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
        self.program(self.active()?)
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

    fn raise(&mut self, app: &str) -> Result<bool> {
        let windows = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING);
        let ours = |&window: &Window| self.program(window).is_some_and(|p| app_id(&p) == app);
        // The last one is on top.
        let Some(window) = windows.into_iter().rev().find(ours) else {
            return Ok(false);
        };
        self.ask(
            window,
            self.atoms._NET_ACTIVE_WINDOW,
            [FROM_USER, 0, 0, 0, 0],
        )?;
        Ok(true)
    }

    fn place(&mut self, to: Move) -> Result<()> {
        const ICONIC: u32 = 3;
        let window = self.active().context("no window is in front")?;
        match to {
            Move::Minimize => {
                return self.ask(window, self.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0]);
            }
            Move::Maximize(turn) => {
                let how = match turn {
                    Turn::Off => 0,
                    Turn::On => 1,
                    Turn::Flip => 2,
                };
                return self.maximize(window, how);
            }
            _ => {}
        }
        let state = self.numbers(window, self.atoms._NET_WM_STATE);
        let maximized = state.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_HORZ);
        if maximized {
            self.maximize(window, 0)?;
        }
        let displays = self.usable()?;
        ensure!(!displays.is_empty(), "there is no display to move it to");
        if let Some(goal) = destination(self.area(window)?, &displays, to) {
            // The frame's corner, and the size inside the frame.
            let shadow = self.extents(window, self.atoms._GTK_FRAME_EXTENTS);
            let [left, right, top, bottom] = self.border(window);
            const CORNER_AND_SIZE: u32 = 0xF << 8;
            const TOP_LEFT: u32 = 1;
            let how = TOP_LEFT | CORNER_AND_SIZE | FROM_USER << 12;
            let place = [
                goal.x - shadow[0],
                goal.y - shadow[2],
                goal.width - left - right,
                goal.height - top - bottom,
            ];
            let [x, y, width, height] = place.map(|n| n as u32);
            self.ask(
                window,
                self.atoms._NET_MOVERESIZE_WINDOW,
                [how, x, y, width, height],
            )?;
        }
        if maximized && to == Move::NextDisplay {
            self.maximize(window, 1)?;
        }
        Ok(())
    }
}
