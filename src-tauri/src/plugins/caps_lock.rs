//! Caps Lock: the lights show that it is on.

use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::fields::Field;
use super::{Context, Effect, Settings, Tick};
use crate::color;
use crate::keys::Key;
use crate::lighting::{Frame, Marks, Paint};
use crate::platform;

const LOOK: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CapsLockSettings {
    pub color: String,
    pub bar: bool,
    pub keys: bool,
    /// Lights the Caps Lock key by itself.
    pub key: bool,
}

impl Default for CapsLockSettings {
    fn default() -> Self {
        Self {
            color: "#ffffff".into(),
            bar: true,
            keys: true,
            key: false,
        }
    }
}

impl Settings for CapsLockSettings {
    fn check(&self) -> Result<()> {
        color::check([&self.color])
    }
}

#[derive(Default)]
pub struct CapsLock;

impl Effect for CapsLock {
    type Settings = CapsLockSettings;
    const ID: &'static str = "caps-lock";
    const NAME: &'static str = "Caps Lock";
    const DESCRIPTION: &'static str = "The lights change colour while Caps Lock is on.";

    fn fields() -> Vec<Field> {
        vec![
            Field::color("color", "Colour"),
            Field::switch("bar", "Light the bar"),
            Field::switch("keys", "Light all keys"),
            Field::switch(
                "key",
                "Light the Caps Lock key (needs the firmware extension)",
            ),
        ]
    }

    fn tick(&mut self, settings: &CapsLockSettings, _: &Context) -> Result<Tick> {
        let paint = match platform::caps_lock() {
            true => draw(settings),
            false => Paint::default(),
        };
        Ok(Tick::new(paint, LOOK))
    }
}

fn draw(settings: &CapsLockSettings) -> Paint {
    const CAPS: Key = Key(0x39);
    let color = color::parse_hex(&settings.color).unwrap_or_default();
    Paint {
        strip: settings.bar.then(|| Frame::Colors(vec![color])),
        keys: settings.keys.then_some(color),
        marks: match settings.key {
            true => Marks::from_iter([(CAPS, color)]),
            false => Marks::default(),
        },
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_what_was_chosen() {
        let mut settings = CapsLockSettings::default();
        let paint = draw(&settings);
        assert_eq!(paint.keys, Some([255; 3]));
        assert!(paint.strip.is_some() && paint.marks.is_empty());
        (settings.bar, settings.keys, settings.key) = (false, false, true);
        let paint = draw(&settings);
        assert_eq!((paint.keys, paint.strip), (None, None));
        assert_eq!(
            paint.marks.get(&Key::parse("CAPS").unwrap()),
            Some(&[255; 3])
        );
    }
}
