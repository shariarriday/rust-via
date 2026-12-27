//! Per-app profiles: the settings file, and its checked, ready-to-use form.
//!
//! A profile without apps is the default: its bindings and lighting apply
//! everywhere, and the profile of the app in front adds to or overrides them.
//! Either may have the keyboard follow the screen's colour instead.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::engine::Step;
use crate::keys::{Key, Mods};
use crate::macros;
use crate::screen::ScreenSettings;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Turns every profile off without forgetting them.
    pub paused: bool,
    pub profiles: Vec<Profile>,
    /// Macros any profile can play by name.
    pub macros: Vec<Named>,
    /// How profiles that match the screen follow it.
    pub screen: ScreenSettings,
}

impl Default for Config {
    fn default() -> Self {
        let default = Profile {
            name: "Default".into(),
            ..Profile::default()
        };
        Self {
            paused: false,
            profiles: vec![default],
            macros: Vec::new(),
            screen: ScreenSettings::default(),
        }
    }
}

/// A macro in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    /// What it does, in the syntax of `macros`.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub name: String,
    /// Program file names it is for, such as `code.exe` or `firefox`.
    pub apps: Vec<String>,
    pub bindings: Vec<Binding>,
    pub lighting: Vec<Setting>,
    /// The keyboard's colour follows the screen while this profile is in use.
    pub match_screen: bool,
}

/// What a key or shortcut does, such as `{ "trigger": "Ctrl+Shift+M", "action": "macro", "value": "Hi{ENT}" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub trigger: String,
    pub action: Action,
    pub value: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Acts as another key (`value` is its name).
    Remap,
    /// Plays a macro (`value` is its text).
    Macro,
    /// Plays a macro from the library (`value` is its name).
    Play,
    /// Runs a command line.
    Run,
    /// Turns a feature of this app on or off (`value` is a `Switch`).
    Toggle,
}

/// A feature of this app that a key can turn on and off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// All the keyboard's lights: `rgb`.
    Rgb,
    /// A plugin, by its id: `plugin:music`.
    Plugin(String),
}

impl Switch {
    fn parse(text: &str) -> Option<Self> {
        match text.trim().split_once(':') {
            None if text.trim() == "rgb" => Some(Self::Rgb),
            Some(("plugin", id)) if !id.is_empty() => Some(Self::Plugin(id.to_owned())),
            _ => None,
        }
    }
}

/// A VIA custom value, as listed in the keyboard's VIA definition: `command`
/// is `[channel, id]`. The NUT65's lighting effect is `[3, 2]`, for example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub command: Vec<u8>,
    pub value: Vec<u8>,
}

impl Setting {
    pub fn new(command: [u8; 2], value: impl Into<Vec<u8>>) -> Self {
        Self {
            command: command.to_vec(),
            value: value.into(),
        }
    }
}

/// A binding, checked and ready to use.
#[derive(Debug, Clone, PartialEq)]
pub enum Bound {
    Remap(Key),
    Macro(Vec<Step>),
    Run(String),
    Toggle(Switch),
}

/// The macro library, ready to play.
type Library<'a> = HashMap<&'a str, Vec<Step>>;

/// The profiles, checked and ready to use.
#[derive(Debug, Default)]
pub struct Compiled {
    pub paused: bool,
    profiles: Vec<Ready>,
    screen: ScreenSettings,
}

#[derive(Debug)]
struct Ready {
    name: String,
    apps: Vec<String>,
    bindings: HashMap<(Mods, Key), Bound>,
    lighting: Vec<Setting>,
    match_screen: bool,
}

impl Config {
    /// Checks every profile; the error names the profile and binding at fault.
    pub fn compile(&self) -> Result<Compiled> {
        let library = self.library()?;
        let profiles: Vec<Ready> = self
            .profiles
            .iter()
            .map(|p| {
                p.compile(&library)
                    .with_context(|| format!("profile \"{}\"", p.name))
            })
            .collect::<Result<_>>()?;
        // Each app, and "every app", may belong to one profile only.
        let mut owners: HashMap<&str, &str> = HashMap::new();
        for profile in &profiles {
            let apps = profile.apps.iter().map(String::as_str);
            for app in apps.clone().chain(profile.apps.is_empty().then_some("")) {
                if let Some(other) = owners.insert(app, &profile.name) {
                    match app {
                        "" => bail!(
                            "\"{other}\" and \"{}\" both have no apps; add the apps each one is for",
                            profile.name
                        ),
                        app => bail!("\"{app}\" is in both \"{other}\" and \"{}\"", profile.name),
                    }
                }
            }
        }
        self.screen.check().context("screen colour")?;
        Ok(Compiled {
            paused: self.paused,
            profiles,
            screen: self.screen.clone(),
        })
    }

    fn library(&self) -> Result<Library<'_>> {
        let mut library = Library::new();
        for Named { name, text } in &self.macros {
            ensure!(
                !name.trim().is_empty(),
                "a macro in the library has no name"
            );
            let steps = macros::parse(text).with_context(|| format!("macro \"{name}\""))?;
            if library.insert(name, steps).is_some() {
                bail!("two macros are called \"{name}\"");
            }
        }
        Ok(library)
    }
}

impl Profile {
    fn compile(&self, library: &Library) -> Result<Ready> {
        let mut bindings = HashMap::new();
        for binding in &self.bindings {
            let trigger = parse_trigger(&binding.trigger)?;
            // Checked even when off, so turning it on cannot fail.
            let bound = binding
                .compile(library)
                .with_context(|| format!("binding \"{}\"", binding.trigger))?;
            if !binding.enabled {
                continue;
            }
            if bindings.insert(trigger, bound).is_some() {
                bail!("\"{}\" is bound twice", binding.trigger);
            }
        }
        for setting in &self.lighting {
            if setting.command.len() != 2 || !(1..=29).contains(&setting.value.len()) {
                bail!("lighting needs a [channel, id] command and 1-29 value bytes");
            }
        }
        Ok(Ready {
            name: self.name.clone(),
            apps: self.apps.iter().map(|app| app_id(app)).collect(),
            bindings,
            lighting: self.lighting.clone(),
            match_screen: self.match_screen,
        })
    }
}

impl Binding {
    fn compile(&self, library: &Library) -> Result<Bound> {
        Ok(match self.action {
            Action::Remap => Bound::Remap(
                Key::parse(&self.value).ok_or_else(|| anyhow!("unknown key \"{}\"", self.value))?,
            ),
            Action::Macro => Bound::Macro(macros::parse(&self.value)?),
            Action::Play => Bound::Macro(
                library
                    .get(self.value.as_str())
                    .cloned()
                    .ok_or_else(|| anyhow!("there is no macro called \"{}\"", self.value))?,
            ),
            Action::Run if self.value.trim().is_empty() => bail!("the command is empty"),
            Action::Run => Bound::Run(self.value.trim().to_owned()),
            Action::Toggle => Bound::Toggle(
                Switch::parse(&self.value)
                    .ok_or_else(|| anyhow!("cannot turn \"{}\" on or off", self.value))?,
            ),
        })
    }
}

impl Compiled {
    /// The profile used while `app` is in front.
    pub fn profile_name(&self, app: Option<&str>) -> Option<&str> {
        let (own, default) = self.matching(app);
        own.or(default).map(|p| p.name.as_str())
    }

    pub fn binding(&self, app: Option<&str>, mods: Mods, key: Key) -> Option<&Bound> {
        if self.paused {
            return None;
        }
        let (own, default) = self.matching(app);
        [own, default]
            .into_iter()
            .flatten()
            .find_map(|p| p.bindings.get(&(mods, key)))
    }

    /// The lighting wanted while `app` is in front.
    pub fn lighting(&self, app: Option<&str>) -> Vec<Setting> {
        if self.paused {
            return Vec::new();
        }
        let (own, default) = self.matching(app);
        let mut wanted: Vec<Setting> = default.map(|p| p.lighting.clone()).unwrap_or_default();
        overlay(
            &mut wanted,
            own.map(|p| p.lighting.clone()).unwrap_or_default(),
        );
        wanted
    }

    /// How to follow the screen, while `app`'s profile matches it. An app
    /// profile with lighting of its own decides; otherwise the default does.
    pub fn screen(&self, app: Option<&str>) -> Option<&ScreenSettings> {
        if self.paused {
            return None;
        }
        let (own, default) = self.matching(app);
        let deciding = own
            .filter(|p| p.match_screen || !p.lighting.is_empty())
            .or(default)?;
        deciding.match_screen.then_some(&self.screen)
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn has_bindings(&self) -> bool {
        !self.paused && self.profiles.iter().any(|p| !p.bindings.is_empty())
    }

    /// The app's own profile and the default one.
    fn matching(&self, app: Option<&str>) -> (Option<&Ready>, Option<&Ready>) {
        let app = app.map(app_id);
        let own = app.and_then(|app| self.profiles.iter().find(|p| p.apps.contains(&app)));
        let default = self.profiles.iter().find(|p| p.apps.is_empty());
        (own, default)
    }
}

/// Puts `top` over `base`: each of its settings replaces any for the same command.
pub fn overlay(base: &mut Vec<Setting>, top: Vec<Setting>) {
    for setting in top {
        base.retain(|s| s.command != setting.command);
        base.push(setting);
    }
}

/// Parses a trigger such as `Ctrl+Shift+F1` or `KC_CAPS`.
pub fn parse_trigger(text: &str) -> Result<(Mods, Key)> {
    let mut parts: Vec<&str> = text.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let key =
        Key::parse(name).ok_or_else(|| anyhow!("unknown key \"{}\" in \"{text}\"", name.trim()))?;
    let mods = parts.iter().try_fold(Mods::default(), |mods, part| {
        Mods::parse(part)
            .map(|m| mods.with(m))
            .ok_or_else(|| anyhow!("unknown modifier \"{}\" in \"{text}\"", part.trim()))
    })?;
    Ok((mods, key))
}

/// Apps match by program name, ignoring case and `.exe`, so a profile works on every OS.
pub fn app_id(name: &str) -> String {
    let name = name.trim().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(trigger: &str, action: Action, value: &str) -> Binding {
        Binding {
            trigger: trigger.into(),
            action,
            value: value.into(),
            enabled: true,
        }
    }

    fn profile(
        name: &str,
        apps: &[&str],
        bindings: Vec<Binding>,
        lighting: Vec<Setting>,
    ) -> Profile {
        Profile {
            name: name.into(),
            apps: apps.iter().map(|a| a.to_string()).collect(),
            bindings,
            lighting,
            match_screen: false,
        }
    }

    fn setting(command: [u8; 2], value: u8) -> Setting {
        Setting::new(command, [value])
    }

    fn config() -> Config {
        Config {
            paused: false,
            macros: Vec::new(),
            screen: ScreenSettings::default(),
            profiles: vec![
                profile(
                    "Default",
                    &[],
                    vec![
                        binding("F13", Action::Run, "notepad"),
                        binding("Ctrl+K", Action::Remap, "KC_UP"),
                    ],
                    vec![setting([3, 1], 200), setting([3, 2], 1)],
                ),
                profile(
                    "Code",
                    &["Code.exe"],
                    vec![binding("ctrl+k", Action::Macro, "hi")],
                    vec![setting([3, 2], 5)],
                ),
            ],
        }
    }

    #[test]
    fn parses_triggers() {
        let f1 = Key::parse("F1").unwrap();
        assert_eq!(parse_trigger("F1").unwrap(), (Mods::default(), f1));
        assert_eq!(parse_trigger("Ctrl + Shift+KC_F1").unwrap(), (Mods(3), f1));
        assert_eq!(
            parse_trigger("Hyper+F1").unwrap_err().to_string(),
            "unknown modifier \"Hyper\" in \"Hyper+F1\""
        );
        assert!(parse_trigger("Ctrl+").is_err());
    }

    #[test]
    fn picks_the_profile_of_the_app_in_front() {
        let compiled = config().compile().unwrap();
        let ctrl_k = (Mods::CTRL, Key::parse("K").unwrap());
        let f13 = Key::parse("F13").unwrap();

        assert_eq!(compiled.profile_name(Some("code")), Some("Code"));
        assert_eq!(compiled.profile_name(Some("firefox")), Some("Default"));
        assert_eq!(compiled.profile_name(None), Some("Default"));

        let in_code = |mods, key| compiled.binding(Some("CODE.EXE"), mods, key);
        assert_eq!(
            in_code(ctrl_k.0, ctrl_k.1),
            Some(&Bound::Macro(vec![Step::Text("hi".into())]))
        );
        assert_eq!(
            in_code(Mods::default(), f13),
            Some(&Bound::Run("notepad".into()))
        );
        assert_eq!(
            compiled.binding(None, ctrl_k.0, ctrl_k.1),
            Some(&Bound::Remap(Key::parse("UP").unwrap()))
        );
        assert_eq!(
            compiled.binding(None, Mods::default(), Key::parse("K").unwrap()),
            None
        );
        assert!(compiled.has_bindings());
    }

    #[test]
    fn layers_app_lighting_over_the_default() {
        let compiled = config().compile().unwrap();
        assert_eq!(
            compiled.lighting(None),
            vec![setting([3, 1], 200), setting([3, 2], 1)]
        );
        assert_eq!(
            compiled.lighting(Some("code")),
            vec![setting([3, 1], 200), setting([3, 2], 5)]
        );
    }

    #[test]
    fn follows_the_screen_where_profiles_ask() {
        let mut config = config();
        config
            .profiles
            .push(profile("Game", &["game"], vec![], vec![]));
        let screen_in =
            |config: &Config, app: &str| config.compile().unwrap().screen(Some(app)).is_some();
        assert!(!screen_in(&config, "game"));

        // The default's choice holds unless the app's profile has lighting of its own.
        config.profiles[0].match_screen = true;
        assert!(screen_in(&config, "game"));
        assert!(screen_in(&config, "other"));
        assert!(!screen_in(&config, "code"));

        config.profiles[0].match_screen = false;
        config.profiles[1].match_screen = true;
        assert!(screen_in(&config, "code"));
        assert!(!screen_in(&config, "game"));

        config.paused = true;
        assert!(!screen_in(&config, "code"));
    }

    #[test]
    fn checks_the_screen_settings() {
        let mut config = config();
        config.screen.rate = 0;
        assert_eq!(
            format!("{:#}", config.compile().unwrap_err()),
            "screen colour: updates per second must be 1 to 30"
        );
    }

    #[test]
    fn pausing_turns_everything_off() {
        let compiled = Config {
            paused: true,
            ..config()
        }
        .compile()
        .unwrap();
        assert!(compiled.lighting(None).is_empty());
        assert!(!compiled.has_bindings());
        assert_eq!(
            compiled.binding(None, Mods::default(), Key::parse("F13").unwrap()),
            None
        );
    }

    #[test]
    fn explains_what_is_wrong() {
        let error = |p: Profile| {
            let config = Config {
                profiles: vec![p],
                ..Config::default()
            };
            format!("{:#}", config.compile().unwrap_err())
        };
        assert_eq!(
            error(profile(
                "A",
                &[],
                vec![binding("F1", Action::Remap, "nope")],
                vec![]
            )),
            "profile \"A\": binding \"F1\": unknown key \"nope\""
        );
        assert_eq!(
            error(profile(
                "A",
                &[],
                vec![binding("F1", Action::Run, " ")],
                vec![]
            )),
            "profile \"A\": binding \"F1\": the command is empty"
        );
        assert_eq!(
            error(profile(
                "A",
                &[],
                vec![
                    binding("F1", Action::Run, "a"),
                    binding("f1", Action::Run, "b")
                ],
                vec![]
            )),
            "profile \"A\": \"f1\" is bound twice"
        );
        assert!(
            error(profile(
                "A",
                &[],
                vec![],
                vec![Setting {
                    command: vec![3],
                    value: vec![1]
                }]
            ))
            .contains("[channel, id]")
        );
        assert!(
            error(profile(
                "A",
                &[],
                vec![binding("F1", Action::Macro, "{x")],
                vec![]
            ))
            .contains("not closed")
        );
    }

    #[test]
    fn gives_each_app_one_profile() {
        let error = |profiles: Vec<Profile>| {
            let config = Config {
                profiles,
                ..Config::default()
            };
            config.compile().unwrap_err().to_string()
        };
        assert_eq!(
            error(vec![
                profile("A", &[], vec![], vec![]),
                profile("B", &[], vec![], vec![])
            ]),
            "\"A\" and \"B\" both have no apps; add the apps each one is for"
        );
        assert_eq!(
            error(vec![
                profile("A", &["Code.exe"], vec![], vec![]),
                profile("B", &["code"], vec![], vec![])
            ]),
            "\"code\" is in both \"A\" and \"B\""
        );
    }

    #[test]
    fn plays_macros_from_the_library() {
        let mut config = config();
        config.macros.push(Named {
            name: "Greet".into(),
            text: "hello".into(),
        });
        let greet = binding("F5", Action::Play, "Greet");
        config.profiles[0].bindings.push(greet.clone());
        config.profiles[1].bindings.push(greet);
        let f5 = Key::parse("F5").unwrap();
        let played = |config: &Config| {
            let compiled = config.compile().unwrap();
            compiled.binding(None, Mods::default(), f5).cloned()
        };
        let hello = Some(Bound::Macro(vec![Step::Text("hello".into())]));
        assert_eq!(played(&config), hello);

        config.profiles[0].bindings.last_mut().unwrap().enabled = false;
        assert_eq!(played(&config), None, "turned off");

        let error = |config: &Config| format!("{:#}", config.compile().unwrap_err());
        config.macros[0].name = "Hi".into();
        assert!(error(&config).contains("there is no macro called \"Greet\""));
        config.macros[0].text = "{x".into();
        assert!(error(&config).starts_with("macro \"Hi\": "));
        config.macros = vec![config.macros[0].clone(); 2];
        config.macros[0].text.clear();
        config.macros[1].text.clear();
        assert_eq!(error(&config), "two macros are called \"Hi\"");
    }

    #[test]
    fn turns_features_on_and_off() {
        assert_eq!(Switch::parse("rgb"), Some(Switch::Rgb));
        let music = Switch::Plugin("music".into());
        assert_eq!(Switch::parse("plugin:music"), Some(music));
        for wrong in ["", "plugin", "plugin:", "lights", "rgb:1"] {
            assert_eq!(Switch::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn reads_the_settings_file_of_an_older_version() {
        let old = r#"{ "profiles": [{ "name": "A", "bindings":
            [{ "trigger": "F1", "action": "macro", "value": "hi" }] }] }"#;
        let config: Config = serde_json::from_str(old).unwrap();
        let hi = binding("F1", Action::Macro, "hi");
        assert_eq!(config.profiles[0].bindings, [hi]);
        assert!(config.macros.is_empty());
    }

    #[test]
    fn fills_in_missing_fields() {
        let config: Config =
            serde_json::from_str(r#"{ "profiles": [{ "name": "Mine" }] }"#).unwrap();
        assert!(!config.paused);
        assert_eq!(config.profiles[0], profile("Mine", &[], vec![], vec![]));
        assert_eq!(Config::default().profiles[0].name, "Default");
    }
}
