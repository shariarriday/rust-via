//! Sway, Hyprland, labwc and others, through wlroots' protocol for taskbars.

use anyhow::{Context, Result, bail};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self as handle, ZwlrForeignToplevelHandleV1 as Handle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self as manager, ZwlrForeignToplevelManagerV1 as Manager,
};

use super::{Desktop, program};
use crate::actions::Move;
use crate::platform::Title;
use crate::platform::apps::Program;
use crate::platform::round::{Go, Windows as Own};

struct Window {
    handle: Handle,
    app: String,
    title: String,
    active: bool,
    maximized: bool,
    /// The window that a dialogue belongs to.
    owner: Option<Handle>,
}

/// Numbers are given anew for whoever asks anew, but in the same order.
fn number(handle: &Handle) -> u64 {
    handle.id().protocol_id().into()
}

/// The windows, as the desktop told so far.
#[derive(Default)]
struct Windows {
    all: Vec<Window>,
    /// The desktop tells every title. They are private, so only kept once they matter.
    titled: bool,
}

pub struct Wlr {
    windows: Windows,
    queue: EventQueue<Windows>,
    seat: WlSeat,
}

impl Wlr {
    pub fn connect() -> Result<Self> {
        Self::listen(false)
    }

    fn listen(titled: bool) -> Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<Windows>(&connection)?;
        let handle = queue.handle();
        let _: Manager = globals.bind(&handle, 1..=3, ())?;
        let seat = globals.bind(&handle, 1..=1, ())?;
        let mut windows = Windows {
            titled,
            ..Windows::default()
        };
        // First the desktop tells which windows there are, then about each.
        queue.roundtrip(&mut windows)?;
        queue.roundtrip(&mut windows)?;
        Ok(Self {
            windows,
            queue,
            seat,
        })
    }

    /// Takes in the news, and sends what was asked for.
    fn sync(&mut self) -> Result<()> {
        let synced = self.queue.roundtrip(&mut self.windows);
        synced.context("the desktop does not answer")?;
        Ok(())
    }

    fn active(&self) -> Option<&Window> {
        self.windows.all.iter().find(|window| window.active)
    }
}

impl Desktop for Wlr {
    fn app(&mut self) -> Option<String> {
        self.sync().ok()?;
        Some(program(&self.active()?.app).to_owned())
    }

    fn title(&mut self) -> Option<Title> {
        if !self.windows.titled {
            // Each title is told once, so this has to start over.
            *self = Self::listen(true).ok()?;
        }
        let front = self.active();
        Some(Title {
            window: front.map_or(0, |window| number(&window.handle)),
            text: front.map_or_else(String::new, |window| window.title.clone()),
        })
    }

    fn forget_titles(&mut self) {
        self.windows.titled = false;
        for window in &mut self.windows.all {
            window.title.clear();
        }
    }

    /// Not the last used first, as the desktop does not tell.
    fn windows(&mut self, app: &Program) -> Result<Own> {
        let ours = |window: &&Window| app.is(program(&window.app)) && window.owner.is_none();
        let all = self.windows.all.iter().filter(ours);
        let all: Vec<u64> = all.map(|window| number(&window.handle)).collect();
        let front = self.active();
        let front = front.map(|front| number(front.owner.as_ref().unwrap_or(&front.handle)));
        Ok(Own {
            front: front.filter(|front| all.contains(front)),
            all,
        })
    }

    fn go(&mut self, to: Go) -> Result<()> {
        let (Go::Show(wanted) | Go::Minimize(wanted)) = to;
        let mut all = self.windows.all.iter();
        if let Some(window) = all.find(|window| number(&window.handle) == wanted) {
            match to {
                Go::Show(_) => window.handle.activate(&self.seat),
                Go::Minimize(_) => window.handle.set_minimized(),
            }
        }
        self.sync()
    }

    fn place(&mut self, to: Move) -> Result<()> {
        let window = self.active().context("no window is in front")?;
        match to {
            Move::Minimize => window.handle.set_minimized(),
            Move::Maximize(turn) if turn.after(window.maximized) => window.handle.set_maximized(),
            Move::Maximize(_) => window.handle.unset_maximized(),
            _ => bail!("this desktop only lets programs maximise and minimise windows"),
        }
        self.sync()
    }
}

impl Dispatch<Manager, ()> for Windows {
    fn event(
        windows: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            windows.all.push(Window {
                handle: toplevel,
                app: String::new(),
                title: String::new(),
                active: false,
                maximized: false,
                owner: None,
            });
        }
    }

    event_created_child!(Self, Manager, [
        manager::EVT_TOPLEVEL_OPCODE => (Handle, ()),
    ]);
}

impl Dispatch<Handle, ()> for Windows {
    fn event(
        windows: &mut Self,
        handle: &Handle,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let same = |window: &Window| window.handle.id() == handle.id();
        let Some(at) = windows.all.iter().position(same) else {
            return;
        };
        let window = &mut windows.all[at];
        match event {
            handle::Event::AppId { app_id } => window.app = app_id,
            handle::Event::Title { title } if windows.titled => window.title = title,
            handle::Event::State { state } => {
                let states: Vec<u32> = state
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&state| u32::from_ne_bytes(state))
                    .collect();
                let is = |state: handle::State| states.contains(&state.into());
                window.active = is(handle::State::Activated);
                window.maximized = is(handle::State::Maximized);
            }
            handle::Event::Parent { parent } => window.owner = parent,
            handle::Event::Closed => {
                windows.all.remove(at).handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Windows {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Windows {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
