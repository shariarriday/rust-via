//! How long nothing was pressed or moved, on Wayland desktops that share the
//! protocol for it. X11 and GNOME have their own ways, see `presence`.

use std::time::{Duration, Instant};

use anyhow::Result;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    Event, ExtIdleNotificationV1 as Notification,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1 as Notifier;

/// The desktop only tells after a while without input. Anybody asks for longer.
const FIRST: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Quiet {
    since: Option<Instant>,
}

pub struct Idle {
    quiet: Quiet,
    queue: EventQueue<Quiet>,
}

impl Idle {
    pub fn connect() -> Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<Quiet>(&connection)?;
        let handle = queue.handle();
        let notifier: Notifier = globals.bind(&handle, 1..=1, ())?;
        let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
        notifier.get_idle_notification(FIRST.as_millis() as u32, &seat, &handle, ());
        Ok(Self {
            quiet: Quiet::default(),
            queue,
        })
    }

    pub fn read(&mut self) -> Option<Duration> {
        self.queue.roundtrip(&mut self.quiet).ok()?;
        Some(self.quiet.since.map_or(Duration::ZERO, |at| at.elapsed()))
    }
}

impl Dispatch<Notification, ()> for Quiet {
    fn event(
        quiet: &mut Self,
        _: &Notification,
        event: Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        quiet.since = match event {
            Event::Idled => Instant::now().checked_sub(FIRST),
            _ => None,
        };
    }
}

/// Things that tell nothing this needs.
macro_rules! ignore {
    ($($proxy:ty, $data:ty;)*) => {$(
        impl Dispatch<$proxy, $data> for Quiet {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &$data,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}

ignore! {
    Notifier, ();
    WlSeat, ();
    WlRegistry, GlobalListContents;
}
