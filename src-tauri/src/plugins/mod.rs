//! Plugins: independent features that draw on the keyboard's lights.
//!
//! `Plugin` is what the host works with. Most plugins implement the simpler
//! `Effect`, and `Builtin` turns one into a `Plugin` by looking after its
//! settings. `external` runs programs as plugins, so new ones need no rebuild.

mod ambient;
mod external;
mod host;
mod music;
mod progress;
mod system;
pub mod usage;

use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::lighting::Paint;
pub use host::{Host, Status};

/// Every plugin, most important first: when several want the same lights, the
/// first one with something to show gets them. So those that show something now
/// and then come before those that always do. This is only the order to begin
/// with: the user can change it. Add new built-in plugins here.
pub fn all(external: &Path) -> Vec<Box<dyn Plugin>> {
    let mut plugins = vec![
        Builtin::<progress::Progress>::boxed(),
        Builtin::<usage::Usage>::boxed(),
    ];
    plugins.extend(external::find(external));
    plugins.push(Builtin::<music::Music>::boxed());
    plugins.push(Builtin::<system::System>::boxed());
    plugins.push(Builtin::<ambient::Ambient>::boxed());
    plugins
}

/// What a plugin is, for the UI and the settings file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The program an external plugin runs; `None` for built-in ones.
    pub program: Option<String>,
}

/// What is going on around the keyboard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    /// The program in front, such as `Code.exe`.
    pub app: Option<String>,
    /// Everything the app does in the background is paused.
    pub paused: bool,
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
            program: None,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_plugin_has_its_own_id_and_accepts_its_defaults() {
        let mut plugins = all(Path::new("/nowhere"));
        let ids: Vec<String> = plugins.iter().map(|p| p.manifest().id).collect();
        assert_eq!(ids, ["progress", "usage", "music", "system", "ambient"]);
        for plugin in &mut plugins {
            let defaults = plugin.settings();
            assert!(defaults.is_object());
            plugin.configure(defaults).unwrap();
        }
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
