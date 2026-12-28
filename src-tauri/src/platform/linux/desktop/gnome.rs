//! GNOME on Wayland tells programs nothing about windows. The extension "Focused
//! Window D-Bus" does; without it, only the default profile applies.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde_json::Value;
use zbus::blocking::{Connection, connection};

use super::{Desktop, program, program_of};
use crate::platform::Title;

const EXTENSION: &str = "org.gnome.shell.extensions.FocusedWindow";

pub struct Gnome(Connection);

impl Gnome {
    pub fn connect() -> Result<Self> {
        let bus = connection::Builder::session()?
            .method_timeout(Duration::from_millis(500))
            .build()?;
        let gnome = Self(bus);
        ensure!(
            gnome.ask().is_ok(),
            "this Wayland desktop does not tell which app is in front. On GNOME, install the \
             extension \"Focused Window D-Bus\" and start rust-via again"
        );
        Ok(gnome)
    }

    fn ask(&self) -> Result<String> {
        let answer = self.0.call_method(
            Some("org.gnome.Shell"),
            "/org/gnome/shell/extensions/FocusedWindow",
            Some(EXTENSION),
            "Get",
            &(),
        )?;
        Ok(answer.body().deserialize()?)
    }
}

impl Desktop for Gnome {
    fn app(&mut self) -> Option<String> {
        name(&self.ask().ok()?)
    }

    fn title(&mut self) -> Option<Title> {
        title(&self.ask().ok()?)
    }
}

/// Not every version of the extension tells.
fn title(window: &str) -> Option<Title> {
    let window: Value = serde_json::from_str(window).ok()?;
    Some(Title {
        text: window["title"].as_str()?.to_owned(),
        window: window["id"].as_u64().unwrap_or_default(),
    })
}

fn name(window: &str) -> Option<String> {
    let window: Value = serde_json::from_str(window).ok()?;
    let pid = window["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok());
    let class = window["wm_class"]
        .as_str()
        .map(|class| program(class).to_owned());
    pid.and_then(program_of).or(class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_extension_tells() {
        let nobody = r#"{ "wm_class": "org.gnome.Nautilus", "pid": 4294967290 }"#;
        assert_eq!(name(nobody).as_deref(), Some("Nautilus"));
        let own = format!(r#"{{ "wm_class": "x", "pid": {} }}"#, std::process::id());
        assert!(name(&own).unwrap().starts_with("rust_via"));
        assert_eq!(name("{}"), None);
        let window = title(r#"{ "title": "Mail", "id": 7 }"#).unwrap();
        assert_eq!((window.text.as_str(), window.window), ("Mail", 7));
        assert!(title(nobody).is_none());
    }
}
