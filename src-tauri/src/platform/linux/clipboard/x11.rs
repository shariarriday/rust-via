//! X11's clipboard: a "selection" that a window owns, and hands out to other windows.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property,
    SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use super::{Access, Contents};
use crate::lock;
use crate::platform::linux::on_wayland;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        INCR,
        // Where others put what this app asked for.
        RUST_VIA_CLIPBOARD,
    }
}

/// How long GNOME takes to tell Wayland programs what X11 has in the clipboard. It does not
/// say when it has.
const PASSED_ON: Duration = Duration::from_millis(100);

/// A window nobody sees.
struct Hidden {
    connection: RustConnection,
    window: Window,
    atoms: Atoms,
}

impl Hidden {
    fn open() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id()?;
        connection.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(Self {
            connection,
            window,
            atoms,
        })
    }

    fn atom(&self, name: &str) -> Result<Atom> {
        let atom = self.connection.intern_atom(false, name.as_bytes())?;
        Ok(atom.reply()?.atom)
    }

    fn owner(&self) -> Result<Window> {
        let owner = self.connection.get_selection_owner(self.atoms.CLIPBOARD)?;
        Ok(owner.reply()?.owner)
    }

    fn next_event(&self, until: Instant) -> Result<Event> {
        while Instant::now() < until {
            if let Some(event) = self.connection.poll_for_event()? {
                return Ok(event);
            }
            thread::sleep(Duration::from_millis(1));
        }
        bail!("the program that has the clipboard does not answer")
    }

    /// Asks for one form: how many bits its items have, and what it holds.
    fn ask(&self, form: Atom, until: Instant) -> Result<Option<(u8, Vec<u8>)>> {
        let Atoms {
            CLIPBOARD,
            INCR,
            RUST_VIA_CLIPBOARD: here,
            ..
        } = self.atoms;
        let (x11, window) = (&self.connection, self.window);
        x11.convert_selection(window, CLIPBOARD, form, here, CURRENT_TIME)?;
        x11.flush()?;
        // Large ones come in parts.
        let mut parts: Option<Vec<u8>> = None;
        loop {
            match self.next_event(until)? {
                Event::SelectionNotify(answer) if answer.target == form => {
                    if answer.property == NONE {
                        return Ok(None);
                    }
                }
                Event::PropertyNotify(change)
                    if parts.is_some()
                        && change.atom == here
                        && change.state == Property::NEW_VALUE => {}
                _ => continue,
            }
            // Deleting it asks for the next part.
            let found = x11.get_property(true, window, here, AtomEnum::ANY, 0, u32::MAX / 4)?;
            let found = found.reply()?;
            match &mut parts {
                None if found.type_ == INCR => parts = Some(Vec::new()),
                None => return Ok(Some((found.format, found.value))),
                Some(all) if found.value.is_empty() => {
                    return Ok(Some((found.format, std::mem::take(all))));
                }
                Some(all) => all.extend(found.value),
            }
        }
    }
}

pub fn in_reach() -> Result<()> {
    Hidden::open()?.owner().map(drop)
}

/// Hands out what this app put into the clipboard, for as long as it stays there.
struct Server {
    hidden: Hidden,
    contents: Mutex<Vec<(Atom, Vec<u8>)>>,
}

impl Server {
    fn serve(&self) -> Result<()> {
        loop {
            match self.hidden.connection.wait_for_event()? {
                // Whoever asked may be gone by now.
                Event::SelectionRequest(request) => _ = self.answer(&request),
                Event::SelectionClear(_) => {
                    let mut contents = lock(&self.contents);
                    if self.hidden.owner()? != self.hidden.window {
                        contents.clear();
                    }
                }
                _ => {}
            }
        }
    }

    fn answer(&self, request: &SelectionRequestEvent) -> Result<()> {
        let Hidden {
            connection, atoms, ..
        } = &self.hidden;
        let contents = lock(&self.contents);
        let (window, form) = (request.requestor, request.target);
        // Very old programs leave the property to others.
        let mut property = match request.property {
            NONE => form,
            property => property,
        };
        if form == atoms.TARGETS {
            let mut forms: Vec<Atom> = contents.iter().map(|(form, _)| *form).collect();
            forms.push(form);
            let kind = AtomEnum::ATOM;
            connection.change_property32(PropMode::REPLACE, window, property, kind, &forms)?;
        } else if let Some((_, bytes)) = contents.iter().find(|(known, _)| *known == form) {
            connection.change_property8(PropMode::REPLACE, window, property, form, bytes)?;
        } else {
            property = NONE;
        }
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: window,
            selection: request.selection,
            target: form,
            property,
        };
        connection.send_event(false, window, EventMask::NO_EVENT, answer)?;
        connection.flush()?;
        Ok(())
    }
}

pub struct X11(Arc<Server>);

impl X11 {
    pub fn connect() -> Result<Self> {
        let server = Arc::new(Server {
            hidden: Hidden::open()?,
            contents: Mutex::default(),
        });
        let served = server.clone();
        thread::spawn(move || served.serve());
        Ok(Self(server))
    }
}

impl Access for X11 {
    fn forms(&self, until: Instant) -> Result<Vec<String>> {
        let hidden = Hidden::open()?;
        if hidden.owner()? == NONE {
            return Ok(Vec::new());
        }
        let Some((_, atoms)) = hidden.ask(hidden.atoms.TARGETS, until)? else {
            // It is too old to tell. All have this one.
            return Ok(vec![super::LATIN.into()]);
        };
        let atoms = atoms.as_chunks::<4>().0.iter();
        let atoms = atoms.map(|&atom| u32::from_ne_bytes(atom));
        let asked: Vec<_> = atoms
            .filter_map(|atom| hidden.connection.get_atom_name(atom).ok())
            .collect();
        let names = asked.into_iter().filter_map(|asked| asked.reply().ok());
        Ok(names
            .map(|name| String::from_utf8_lossy(&name.name).into_owned())
            .collect())
    }

    fn read(&self, form: &str, until: Instant) -> Result<Option<Vec<u8>>> {
        let hidden = Hidden::open()?;
        let found = hidden.ask(hidden.atom(form)?, until)?;
        // Others are numbers that only mean something to the X server, such as its pictures.
        Ok(found.filter(|(bits, _)| *bits == 8).map(|(_, bytes)| bytes))
    }

    fn write(&self, contents: Contents) -> Result<()> {
        let hidden = &self.0.hidden;
        let named = contents.into_iter();
        let ready: Vec<(Atom, Vec<u8>)> = named
            .map(|(name, bytes)| Ok((hidden.atom(&name)?, bytes)))
            .collect::<Result<_>>()?;
        let owner = if ready.is_empty() {
            NONE
        } else {
            hidden.window
        };
        {
            // Held until X11 knows, or `serve` would take these for the ones before.
            let mut contents = lock(&self.0.contents);
            *contents = ready;
            let clipboard = hidden.atoms.CLIPBOARD;
            hidden
                .connection
                .set_selection_owner(owner, clipboard, CURRENT_TIME)?
                .check()?;
        }
        if on_wayland() {
            thread::sleep(PASSED_ON);
        }
        Ok(())
    }
}
