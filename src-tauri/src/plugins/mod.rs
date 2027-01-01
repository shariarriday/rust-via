//! Plugins: independent features that draw on the keyboard's lights.
//!
//! `Plugin` is what the host works with. Most plugins implement the simpler
//! `Effect`, and `Builtin` turns one into a `Plugin` by looking after its
//! settings. `external` runs programs as plugins, so new ones need no rebuild.

mod ambient;
mod breaks;
mod caps_lock;
mod external;
mod fields;
mod host;
mod language;
mod microphone;
mod music;
mod notifications;
mod progress;
pub mod signals;
mod system;
mod timer;
pub mod usage;
mod volume;

use std::time::Duration;

use anyhow::{Context as _, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::color::{self, Rgb};
use crate::keys::Key;
use crate::lighting::{Marks, Meter, Paint};
use crate::listening::Listening;
use crate::screen::Displays;
use fields::Field;
pub use host::{Beginning, Brief, Folder, Host, Status};

/// Every built-in plugin, most important first: when several want the same
/// lights, the first one with something to show gets them. So those that show
/// something now and then come before those that always do. This is only the order
/// to begin with: the user can change it. Add new built-in plugins here.
pub fn all() -> Vec<Box<dyn Plugin>> {
    vec![
        Builtin::<signals::Signals>::boxed(),
        Builtin::<volume::Volume>::boxed(),
        Builtin::<microphone::Microphone>::boxed(),
        Builtin::<notifications::Notifications>::boxed(),
        Builtin::<caps_lock::CapsLock>::boxed(),
        Builtin::<timer::Timer>::boxed(),
        Builtin::<breaks::Breaks>::boxed(),
        Builtin::<progress::Progress>::boxed(),
        Builtin::<usage::Usage>::boxed(),
        Builtin::<music::Music>::boxed(),
        Builtin::<system::System>::boxed(),
        Builtin::<language::Language>::boxed(),
        Builtin::<ambient::Ambient>::boxed(),
    ]
}

/// The place after which plugins of the user's own go to begin with: `usage`.
const EXTERNAL_PLACE: usize = 8;

/// The plugin that has the settings of the screen light.
pub const SCREEN_LIGHT: &str = <ambient::Ambient as Effect>::ID;

/// The path of this app, for scripts that run it to leave word.
fn this_program() -> Value {
    let program = std::env::current_exe().unwrap_or_default();
    program.to_string_lossy().into()
}

/// On or off, for lights that flash a few times; `None` once they are done.
fn flash(elapsed: Duration, times: u8) -> Option<bool> {
    const ON: u128 = 350;
    const OFF: u128 = 200;
    let elapsed = elapsed.as_millis();
    (elapsed / (ON + OFF) < times.into()).then_some(elapsed % (ON + OFF) < ON)
}

/// A colour for the keys that brightens from dim to full, as `part` goes to 1.
fn shaded(color: Rgb, part: f32) -> Rgb {
    const DIM: f32 = 0.15;
    let light = DIM + (1.0 - DIM) * part;
    color::from_unit(color::to_unit(color).map(|c| c * light))
}

/// Meters on the keys 1 to 0, side by side as on a light bar.
fn number_row(meters: &[Meter]) -> Marks {
    const FIRST: u8 = 0x1E;
    const KEYS: usize = 10;
    let width = KEYS / meters.len().max(1);
    let lit = |meter: &Meter, at: usize| match meter.fill {
        // The last key brightens as its tenth fills up.
        Some(fill) => (f32::from(fill) / 100.0 * width as f32 - at as f32).clamp(0.0, 1.0),
        None => 0.3,
    };
    let keys = meters.iter().take(KEYS).enumerate().flat_map(|(i, meter)| {
        (0..width).map(move |at| {
            let color = color::to_unit(meter.color).map(|c| c * lit(meter, at));
            (Key(FIRST + (i * width + at) as u8), color::from_unit(color))
        })
    });
    keys.collect()
}

/// What a plugin is, for the UI and the settings file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The program an external plugin runs; `None` for built-in ones.
    pub program: Option<String>,
    /// Describes the settings, unless the UI has a form of its own for them.
    pub fields: Vec<Field>,
}

/// What is going on around the keyboard.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The program in front, such as `Code.exe`.
    pub app: Option<String>,
    /// Everything the app does in the background is paused.
    pub paused: bool,
    /// Nothing a plugin paints can be seen: the lights are off, or there is no keyboard.
    pub dark: bool,
    /// Tells whether a program listens to the microphone.
    pub listening: Listening,
    /// What the displays show.
    pub displays: Displays,
}

/// What a plugin wants for now, and when to ask it again.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub paint: Paint,
    pub next: Duration,
    /// Something the user should know, although the plugin carries on.
    pub problem: Option<String>,
}

impl Tick {
    pub fn new(paint: Paint, next: Duration) -> Self {
        Self {
            paint,
            next,
            problem: None,
        }
    }
}

pub trait Plugin: Send {
    fn manifest(&self) -> Manifest;
    fn settings(&self) -> Value;
    /// Checks and takes on edited settings. Refused ones change nothing.
    fn configure(&mut self, settings: Value) -> Result<()>;
    /// Called again and again while the plugin is on, on a thread of its own. An
    /// error is shown to the user, and the plugin is tried again a little later.
    fn tick(&mut self, context: &Context) -> Result<Tick>;
    /// Live data for the plugin's settings page.
    fn readings(&self) -> Value {
        Value::Null
    }
    /// Lets go of what it holds, such as an open microphone, while it is off.
    fn rest(&mut self) {}
    /// Whether it does nothing but light the keyboard, so it can rest while that is dark.
    /// Others go on counting or listening, to be right when the lights are back.
    fn rests_in_the_dark(&self) -> bool {
        false
    }
}

/// Settings of a built-in plugin, stored as JSON.
pub trait Settings: Clone + Default + Serialize + DeserializeOwned + Send {
    fn check(&self) -> Result<()>;
}

/// The part of a built-in plugin that differs from one to the next.
pub trait Effect: Default + Send + 'static {
    type Settings: Settings;
    const ID: &'static str;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    /// See `Plugin::rests_in_the_dark`.
    const RESTS_IN_THE_DARK: bool = false;

    /// Describes the settings when they need no form of their own in the UI.
    fn fields() -> Vec<Field> {
        Vec::new()
    }

    fn tick(&mut self, settings: &Self::Settings, context: &Context) -> Result<Tick>;

    fn readings(&self) -> Value {
        Value::Null
    }
}

/// A built-in plugin: an effect and its settings.
#[derive(Default)]
pub struct Builtin<E: Effect> {
    effect: E,
    settings: E::Settings,
}

impl<E: Effect> Builtin<E> {
    fn boxed() -> Box<dyn Plugin> {
        Box::new(Self::default())
    }
}

impl<E: Effect> Plugin for Builtin<E> {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: E::ID.into(),
            name: E::NAME.into(),
            description: E::DESCRIPTION.into(),
            fields: E::fields(),
            ..Manifest::default()
        }
    }

    fn settings(&self) -> Value {
        serde_json::to_value(&self.settings).unwrap_or_default()
    }

    fn configure(&mut self, settings: Value) -> Result<()> {
        let settings: E::Settings =
            serde_json::from_value(settings).context("these settings are not valid")?;
        settings.check()?;
        self.settings = settings;
        Ok(())
    }

    fn tick(&mut self, context: &Context) -> Result<Tick> {
        self.effect.tick(&self.settings, context)
    }

    fn readings(&self) -> Value {
        self.effect.readings()
    }

    fn rest(&mut self) {
        self.effect = E::default();
    }

    fn rests_in_the_dark(&self) -> bool {
        E::RESTS_IN_THE_DARK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_plugin_has_its_own_id_and_accepts_its_defaults() {
        let mut plugins = all();
        let ids: Vec<String> = plugins.iter().map(|p| p.manifest().id).collect();
        let expected = [
            "signals",
            "volume",
            "microphone",
            "notifications",
            "caps-lock",
            "timer",
            "breaks",
            "progress",
            "usage",
            "music",
            "system",
            "language",
            "ambient",
        ];
        assert_eq!(ids, expected);
        assert_eq!(ids[EXTERNAL_PLACE], "usage");
        for plugin in &mut plugins {
            let defaults = plugin.settings();
            assert!(defaults.is_object());
            plugin.configure(defaults).unwrap();
        }
    }

    #[test]
    fn shows_meters_on_the_number_row() {
        let meter = |fill| Meter {
            fill,
            color: [200, 0, 0],
        };
        let red = |meters: &[Meter]| -> Vec<u8> {
            number_row(meters).values().map(|color| color[0]).collect()
        };
        assert_eq!(
            red(&[meter(Some(25))]),
            [200, 200, 100, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            red(&[meter(Some(100)), meter(None)]),
            [200, 200, 200, 200, 200, 60, 60, 60, 60, 60]
        );
        let keys: Vec<Key> = number_row(&[meter(None)]).into_keys().collect();
        assert_eq!(
            (keys[0], keys[9]),
            (Key::parse("1").unwrap(), Key::parse("0").unwrap())
        );
        assert!(number_row(&[]).is_empty());
    }

    #[test]
    fn refused_settings_change_nothing() {
        let mut plugin = Builtin::<ambient::Ambient>::default();
        let before = plugin.settings();
        assert!(plugin.configure(json!({ "rate": 0 })).is_err());
        assert!(plugin.configure(json!({ "rate": "fast" })).is_err());
        assert_eq!(plugin.settings(), before);
        plugin.configure(json!({ "rate": 5 })).unwrap();
        assert_eq!(plugin.settings()["rate"], 5);
    }
}
