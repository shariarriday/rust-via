//! Programs that want attention: they ask the desktop to show a notification, and
//! the message bus lets others listen. Only who asked is looked at.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use anyhow::{Context, Result};
use zbus::blocking::fdo::MonitoringProxy;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, Message};

/// What a notification says: app, id it replaces, icon, title, text, buttons, hints
/// and how long to show it.
type Notification = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);

pub struct Alerts {
    bus: Connection,
    heard: Receiver<String>,
}

impl Alerts {
    pub fn open() -> Result<Self> {
        let bus = Connection::session().context("cannot reach the desktop's message bus")?;
        let rule = MatchRule::builder()
            .msg_type(Type::MethodCall)
            .interface("org.freedesktop.Notifications")?
            .member("Notify")?
            .build();
        MonitoringProxy::new(&bus)?
            .become_monitor(&[rule], 0)
            .context("the message bus does not let others listen")?;
        let (tell, heard) = mpsc::channel();
        let messages = MessageIterator::from(&bus);
        // Ends when the connection is closed.
        thread::spawn(move || {
            for message in messages.flatten() {
                if let Some(app) = sender(&message)
                    && tell.send(app).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self { bus, heard })
    }

    /// The programs that asked for attention since the last call.
    pub fn take(&mut self) -> Vec<String> {
        self.heard.try_iter().collect()
    }
}

impl Drop for Alerts {
    fn drop(&mut self) {
        let _ = self.bus.clone().close();
    }
}

fn sender(message: &Message) -> Option<String> {
    let header = message.header();
    if header.member()?.as_str() != "Notify" {
        return None;
    }
    let (app, _, _, _, _, _, hints, _) = message.body().deserialize::<Notification>().ok()?;
    // Closer to the name of its program than what it calls itself.
    let entry = hints.get("desktop-entry").and_then(|entry| {
        let entry: &str = entry.downcast_ref().ok()?;
        Some(entry.to_owned())
    });
    Some(entry.unwrap_or(app)).filter(|name| !name.is_empty())
}
