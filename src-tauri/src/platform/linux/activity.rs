//! What is under way, from the desktop's message bus. Programs announce the
//! progress of downloads and copies to docks and taskbars (the "launcher entry"
//! that began with Unity), and players offer theirs to media controls (MPRIS).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator, Proxy, connection, proxy};
use zbus::message::Type;
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, Message};

use crate::lock;
use crate::platform::Progress;

const TIMEOUT: Duration = Duration::from_millis(500);
const PLAYERS: &str = "org.mpris.MediaPlayer2.";

type Properties = HashMap<String, OwnedValue>;

/// What one program last announced. Announcements only hold what changed.
#[derive(Debug, Default, PartialEq)]
struct Entry {
    /// The program's name on the bus while it runs.
    sender: String,
    name: String,
    visible: bool,
    done: f64,
}

pub struct Watcher {
    bus: Connection,
    entries: Arc<Mutex<Vec<Entry>>>,
}

impl Watcher {
    pub fn open() -> Result<Self> {
        let bus = connection::Builder::session()
            .and_then(|bus| bus.method_timeout(TIMEOUT).build())
            .context("cannot reach the desktop's message bus")?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("com.canonical.Unity.LauncherEntry")?
            .member("Update")?
            .build();
        let announcements = MessageIterator::for_match_rule(rule, &bus, None)?;
        let entries = Arc::new(Mutex::new(Vec::new()));
        let noted = entries.clone();
        // Ends when the connection is closed.
        thread::spawn(move || {
            for message in announcements.flatten() {
                note(&mut lock(&noted), &message);
            }
        });
        Ok(Self { bus, entries })
    }

    /// What programs announce progress for, in the order they began.
    pub fn tasks(&mut self) -> Vec<Progress> {
        let running = self.names();
        let mut entries = lock(&self.entries);
        // A program that quit cannot take its progress back any more.
        entries.retain(|entry| running.contains(&entry.sender));
        let shown = entries.iter().filter(|entry| entry.visible);
        shown
            .map(|entry| Progress {
                name: entry.name.clone(),
                done: Some(entry.done.clamp(0.0, 1.0) as f32),
            })
            .collect()
    }

    /// The song or film that plays now, if its length is known.
    pub fn media(&mut self) -> Option<Progress> {
        let names = self.names();
        let mut players = names.into_iter().filter(|name| name.starts_with(PLAYERS));
        players.find_map(|player| self.playing(player).ok().flatten())
    }

    fn names(&self) -> Vec<String> {
        let names = DBusProxy::new(&self.bus).and_then(|bus| Ok(bus.list_names()?));
        let names = names.into_iter().flatten();
        names.map(|name| name.to_string()).collect()
    }

    fn playing(&self, player: String) -> zbus::Result<Option<Progress>> {
        let player: Proxy = proxy::Builder::new(&self.bus)
            .destination(player)?
            .path("/org/mpris/MediaPlayer2")?
            .interface("org.mpris.MediaPlayer2.Player")?
            // The position changes without notice.
            .cache_properties(CacheProperties::No)
            .build()?;
        if player.get_property::<String>("PlaybackStatus")? != "Playing" {
            return Ok(None);
        }
        let about: Properties = player.get_property("Metadata")?;
        let position: i64 = player.get_property("Position")?;
        Ok(played(position, &about))
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.bus.clone().close();
    }
}

fn note(entries: &mut Vec<Entry>, message: &Message) {
    let header = message.header();
    let Some(sender) = header.sender().map(|sender| sender.to_string()) else {
        return;
    };
    if let Ok((app, changes)) = message.body().deserialize::<(String, Properties)>() {
        update(entries, sender, &app, &changes);
    }
}

fn update(entries: &mut Vec<Entry>, sender: String, app: &str, changes: &Properties) {
    // Such as `application://firefox.desktop`.
    let name = app.strip_prefix("application://").unwrap_or(app);
    let name = name.strip_suffix(".desktop").unwrap_or(name);
    let known = |entry: &Entry| entry.sender == sender && entry.name == name;
    let index = entries.iter().position(known).unwrap_or_else(|| {
        entries.push(Entry {
            sender: sender.clone(),
            name: name.to_owned(),
            ..Entry::default()
        });
        entries.len() - 1
    });
    let entry = &mut entries[index];
    if let Some(done) = changes.get("progress").and_then(|v| f64::try_from(v).ok()) {
        entry.done = done;
    }
    if let Some(visible) = changes.get("progress-visible") {
        entry.visible = bool::try_from(visible).unwrap_or(false);
    }
}

/// `position` and the length are in microseconds. A live stream has no length.
fn played(position: i64, about: &Properties) -> Option<Progress> {
    let length = about.get("mpris:length")?;
    // Players disagree about its type.
    let length = i64::try_from(length)
        .or_else(|_| u64::try_from(length).map(|length| length as i64))
        .ok()
        .filter(|&length| length > 0)?;
    let title = about.get("xesam:title");
    Some(Progress {
        name: title
            .and_then(|title| String::try_from(title.clone()).ok())
            .unwrap_or_default(),
        done: Some((position as f64 / length as f64).clamp(0.0, 1.0) as f32),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{Str, Value};

    fn properties(items: &[(&str, Value)]) -> Properties {
        let own = |(name, value): &(&str, Value)| {
            (name.to_string(), value.try_to_owned().expect("no files"))
        };
        items.iter().map(own).collect()
    }

    #[test]
    fn follows_what_programs_announce() {
        let mut entries = Vec::new();
        let mut announce = |sender: &str, app: &str, changes: &[(&str, Value)]| {
            update(&mut entries, sender.into(), app, &properties(changes));
        };
        let app = "application://firefox.desktop";
        announce(
            ":1.5",
            app,
            &[("progress-visible", true.into()), ("progress", 0.25.into())],
        );
        // Only what changed.
        announce(":1.5", app, &[("progress", 0.5.into())]);
        announce(
            ":1.9",
            "application://nautilus.desktop",
            &[("count", 3_i64.into())],
        );
        let firefox = Entry {
            sender: ":1.5".into(),
            name: "firefox".into(),
            visible: true,
            done: 0.5,
        };
        assert_eq!(entries[0], firefox);
        assert!(!entries[1].visible, "a count is not progress");
        update(
            &mut entries,
            ":1.5".into(),
            app,
            &properties(&[("progress-visible", false.into())]),
        );
        assert!(!entries[0].visible);
    }

    #[test]
    fn works_out_how_far_a_song_is() {
        let title = ("xesam:title", Value::from(Str::from("Song")));
        let song = |length: Value| {
            played(
                30_000_000,
                &properties(&[title.clone(), ("mpris:length", length)]),
            )
        };
        let expected = Progress {
            name: "Song".into(),
            done: Some(0.25),
        };
        assert_eq!(song(120_000_000_i64.into()), Some(expected.clone()));
        assert_eq!(song(120_000_000_u64.into()), Some(expected));
        assert_eq!(song(0_i64.into()), None);
        assert_eq!(played(5, &properties(&[title])), None, "a live stream");
    }
}
