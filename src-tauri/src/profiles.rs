//! Per-app profiles: the settings file, and its checked, ready-to-use form.
//!
//! A profile without apps is the default: its bindings and lighting apply
//! everywhere, and the profile of the app in front adds to or overrides them. That
//! can be one for windows with certain words in their title only.
//! Either may have the keyboard follow the screen's colour instead.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::actions::{Act, Action, Names};
use crate::color::{self, Rgb};
use crate::engine::Step;
use crate::keys::{Key, Mods};
use crate::macros;
use crate::rules::{Rule, Rules};
use crate::screen::ScreenSettings;
use crate::snippets::{Snippet, Snippets};
use crate::talk::Talk;
use crate::titles::fold;

mod aside;

pub use aside::{Matter, Parted, Place, Whole};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Turns every profile off without forgetting them.
    pub paused: bool,
    pub profiles: Vec<Profile>,
    /// Macros any profile can play by name.
    pub macros: Vec<Named>,
    /// Text that expands while typing, in every app.
    pub snippets: Vec<Snippet>,
    /// Lighting that hotkeys can show by name.
    pub scenes: Vec<Scene>,
    /// What happens by itself, without a key.
    pub rules: Vec<Rule>,
    /// How profiles that match the screen show its colour on this keyboard.
    pub screen: ScreenSettings,
    /// Milliseconds that tell a tap from a hold, and two taps from a double one.
    pub tap_time: u16,
}

const TAP_TIME: u16 = 200;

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
            snippets: Vec::new(),
            scenes: Vec::new(),
            rules: Vec::new(),
            screen: ScreenSettings::default(),
            tap_time: TAP_TIME,
        }
    }
}

/// Lighting with a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub lighting: Vec<Setting>,
}

/// A computer macro.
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
    /// Only for windows of these apps that have one of these texts in their title.
    pub title_words: Vec<String>,
    /// The default profile's hotkeys and the text shortcuts rest while this one is in
    /// use. Means nothing without apps.
    pub only_own_hotkeys: bool,
    pub bindings: Vec<Binding>,
    pub lighting: Vec<Setting>,
    /// The keyboard's colour follows the screen while this profile is in use.
    pub match_screen: bool,
    /// Lights the keys that have hotkeys, where the firmware can light single keys.
    pub hotkey_light: Option<HotkeyLight>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotkeyLight {
    pub color: String,
    /// Keeps the other keys dark.
    pub only: bool,
}

/// What a key or shortcut does, such as `{ "trigger": "Ctrl+Shift+M", "action": "macro", "value": "Hi{ENT}" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub trigger: String,
    pub action: Action,
    pub value: String,
    #[serde(default)]
    pub when: When,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// How the trigger has to be pressed. Only `Press` acts at once: the others have
/// to wait and see which one it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Press,
    Tap,
    /// Held for a while, or while another key is pressed.
    Hold,
    /// Tapped twice.
    Double,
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
    Act(Act),
    /// Shows the hotkeys while the key is held.
    Overlay,
    /// Turns the microphone on or mutes it while the key is held.
    Talk(Talk),
}

impl Bound {
    /// Whether it types the last word again, for which that has to be known.
    fn retypes(&self) -> bool {
        matches!(self, Self::Macro(steps) if steps.iter().any(Step::retypes))
    }

    /// Whether the last word still is just before the cursor when it does its work.
    pub fn leaves_last_word(&self) -> bool {
        match self {
            Self::Act(act) => matches!(act, Act::Language(_)),
            Self::Macro(steps) => steps
                .iter()
                .find(|step| step.types())
                .is_some_and(Step::retypes),
            _ => false,
        }
    }
}

/// Keeps the key from every app, and that is all.
const NOTHING: Bound = Bound::Macro(Vec::new());

/// What a trigger does, by how it is pressed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gestures {
    pub press: Option<Bound>,
    pub tap: Option<Bound>,
    pub hold: Option<Bound>,
    pub double: Option<Bound>,
}

impl Gestures {
    fn slot(&mut self, when: When) -> &mut Option<Bound> {
        match when {
            When::Press => &mut self.press,
            When::Tap => &mut self.tap,
            When::Hold => &mut self.hold,
            When::Double => &mut self.double,
        }
    }

    /// Whether it does more than keep the key from every app.
    fn does_something(&self) -> bool {
        let all = [&self.press, &self.tap, &self.hold, &self.double];
        all.into_iter().flatten().any(|bound| *bound != NOTHING)
    }

    fn contradict(&self) -> bool {
        self.press.is_some()
            && [&self.tap, &self.hold, &self.double]
                .iter()
                .any(|bound| bound.is_some())
    }
}

/// The keys of a hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Combo {
    pub mods: Mods,
    /// An ordinary key that is held like a modifier.
    pub with: Option<Key>,
    pub key: Key,
}

impl Combo {
    pub fn plain(mods: Mods, key: Key) -> Self {
        let with = None;
        Self { mods, with, key }
    }

    /// The same for the key that is held like a modifier.
    fn leader(self) -> Option<Self> {
        self.with.map(|key| Self::plain(self.mods, key))
    }
}

/// What decides which profile applies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Front {
    /// The app in front.
    pub app: Option<String>,
    /// The words of a profile that its window has in the title. Never the title itself.
    pub words: Option<String>,
    /// The profile the user chose to stay with, by name.
    pub pinned: Option<String>,
    /// The lighting scene the user chose, by name.
    pub scene: Option<String>,
}

/// What actions can refer to, checked: the macros ready to play, and names.
struct Known<'a> {
    macros: HashMap<&'a str, Vec<Step>>,
    names: Names<'a>,
}

/// The hotkeys of a profile that work together.
#[derive(Debug, Default)]
struct Taken {
    bindings: HashMap<Combo, Gestures>,
    /// What is held for others, and the keys of one of those.
    led: HashMap<Combo, String>,
}

impl Taken {
    /// Adds a hotkey, unless it cannot work together with those that are there.
    fn add(&mut self, binding: &Binding, combo: Combo, bound: Bound) -> Result<()> {
        let trigger = &binding.trigger;
        let mut gestures = self.bindings.get(&combo).cloned().unwrap_or_default();
        ensure!(
            gestures.slot(binding.when).replace(bound).is_none(),
            "\"{trigger}\" is bound twice"
        );
        ensure!(
            !gestures.contradict(),
            "\"{trigger}\" cannot act at once and also wait for a tap, a hold or a double tap"
        );
        let leader = combo.leader();
        let at_once = |keys: &Combo| self.bindings.get(keys).is_some_and(|g| g.press.is_some());
        let torn = match leader {
            Some(leader) if at_once(&leader) => Some(trigger),
            _ => self.led.get(&combo).filter(|_| gestures.press.is_some()),
        };
        if let Some(trigger) = torn {
            let held = trigger.rsplit_once('+').map_or("", |(held, _)| held);
            bail!(
                "\"{held}\" cannot act at once and also be held for \"{trigger}\"; let it act when tapped or held"
            );
        }
        self.led.extend(leader.map(|keys| (keys, trigger.clone())));
        self.bindings.insert(combo, gestures);
        Ok(())
    }
}

/// Which profile has which windows.
#[derive(Debug, Default)]
struct Owners<'a>(HashMap<(&'a str, &'a str), &'a str>);

impl<'a> Owners<'a> {
    /// Gives a profile its windows. Each app, and "every app", may belong to one profile only,
    /// or to several that ask for different words.
    fn give(&mut self, profile: &'a Ready) -> Result<()> {
        let name = profile.name.as_str();
        let mut all = profile.windows();
        let taken = all.find_map(|window| Some((window, *self.0.get(&window)?)));
        match taken {
            None => self
                .0
                .extend(profile.windows().map(|window| (window, name))),
            Some((("", _), other)) => {
                bail!("\"{other}\" and \"{name}\" both have no apps; add the apps each one is for")
            }
            Some(((app, ""), other)) => bail!("\"{app}\" is in both \"{other}\" and \"{name}\""),
            Some(((app, words), other)) => bail!(
                "\"{app}\" with \"{words}\" in the title is in both \"{other}\" and \"{name}\""
            ),
        }
        Ok(())
    }
}

/// The profiles, checked and ready to use.
#[derive(Debug, Default)]
pub struct Compiled {
    pub paused: bool,
    profiles: Vec<Ready>,
    screen: ScreenSettings,
    pub tap_time: Duration,
    pub snippets: Snippets,
    scenes: Vec<Scene>,
    /// None while paused.
    pub rules: Rules,
}

#[derive(Debug)]
struct Ready {
    name: String,
    apps: Vec<String>,
    /// None for every window of the apps.
    words: Vec<String>,
    only_own: bool,
    bindings: HashMap<Combo, Gestures>,
    lighting: Vec<Setting>,
    match_screen: bool,
    hotkey_light: Option<(Rgb, bool)>,
}

impl Ready {
    /// The windows it is for, by app and words in the title. Each is empty for any.
    fn windows(&self) -> impl Iterator<Item = (&str, &str)> {
        let or_any = |list: &'_ [String]| list.is_empty().then_some("");
        let words = move || {
            let words = self.words.iter().map(String::as_str);
            words.chain(or_any(&self.words))
        };
        let apps = self.apps.iter().map(String::as_str);
        let apps = apps.chain(or_any(&self.apps));
        apps.flat_map(move |app| words().map(move |words| (app, words)))
    }

    /// Whether a key does something at once.
    fn acts_at_once(&self, combo: Combo) -> bool {
        self.bindings
            .get(&combo)
            .is_some_and(|gestures| gestures.press.is_some())
    }

    /// Whether a key is a modifier here, with these held already. More may follow.
    fn leads(&self, mods: Mods, key: Key) -> bool {
        let fits = |combo: &Combo| combo.with == Some(key) && combo.mods.with(mods) == combo.mods;
        self.bindings.keys().any(fits)
    }
}

impl Config {
    /// Checks every profile, for whoever edits the file by hand: the error names the profile
    /// and binding at fault. What is unfinished is left out.
    pub fn compile(&self) -> Result<Compiled> {
        self.finished().compile_all()
    }

    fn compile_all(&self) -> Result<Compiled> {
        self.check_scenes()?;
        let known = self.known()?;
        let profiles: Vec<Ready> = self
            .profiles
            .iter()
            .map(|p| {
                p.compile(&known)
                    .with_context(|| format!("profile \"{}\"", p.name))
            })
            .collect::<Result<_>>()?;
        let mut owners = Owners::default();
        profiles.iter().try_for_each(|one| owners.give(one))?;
        let rules = Rules::compile(&self.rules, |action, value| known.steps(action, value))?;
        self.screen.check().context("screen colour")?;
        ensure!(
            (50..=1000).contains(&self.tap_time),
            "the time that tells a tap from a hold must be 50 to 1000 ms"
        );
        Ok(Compiled {
            paused: self.paused,
            profiles,
            screen: self.screen.clone(),
            tap_time: Duration::from_millis(self.tap_time.into()),
            snippets: Snippets::compile(&self.snippets, &known.names)?,
            scenes: self.scenes.clone(),
            rules: if self.paused { Rules::default() } else { rules },
        })
    }

    /// What an action does when a script asks for it instead of a key.
    pub fn steps(&self, action: Action, value: &str) -> Result<Vec<Step>> {
        self.known()?.steps(action, value)
    }

    fn check_scenes(&self) -> Result<()> {
        let mut names = HashSet::new();
        for Scene { name, lighting } in &self.scenes {
            ensure!(!name.trim().is_empty(), "a lighting scene has no name");
            ensure!(name != "next", "a lighting scene cannot be called \"next\"");
            ensure!(
                names.insert(name),
                "two lighting scenes are called \"{name}\""
            );
            check_lighting(lighting).with_context(|| format!("scene \"{name}\""))?;
        }
        Ok(())
    }

    fn names(&self) -> Names<'_> {
        Names {
            profiles: self.profiles.iter().map(|p| p.name.as_str()).collect(),
            scenes: self.scenes.iter().map(|s| s.name.as_str()).collect(),
        }
    }

    fn known(&self) -> Result<Known<'_>> {
        let names = self.names();
        let mut macros = HashMap::new();
        // One without a name yet cannot be played.
        let named = |named: &&Named| !named.name.trim().is_empty();
        for Named { name, text } in self.macros.iter().filter(named) {
            let steps = macros::parse(text, &names).with_context(|| format!("macro \"{name}\""))?;
            if macros.insert(name.as_str(), steps).is_some() {
                bail!("two macros are called \"{name}\"");
            }
        }
        Ok(Known { macros, names })
    }
}

impl Profile {
    fn compile(&self, known: &Known) -> Result<Ready> {
        let mut taken = Taken::default();
        for binding in &self.bindings {
            // Checked even when off, so turning it on cannot fail.
            let (combo, bound) = known.binding(binding)?;
            if binding.enabled {
                taken.add(binding, combo, bound)?;
            }
        }
        Ok(Ready {
            bindings: taken.bindings,
            ..self.outline()?
        })
    }

    /// Everything but its hotkeys.
    fn outline(&self) -> Result<Ready> {
        let hotkey_light = self.hotkey_light.as_ref().map(|light| {
            let color = color::parse_hex(&light.color)
                .ok_or_else(|| anyhow!("\"{}\" is not a colour", light.color))?;
            Ok::<_, anyhow::Error>((color, light.only))
        });
        check_lighting(&self.lighting)?;
        let words = distinct(&self.title_words, fold);
        ensure!(
            !words.iter().any(String::is_empty),
            "the words for the title of a window are empty"
        );
        ensure!(
            words.is_empty() || !self.apps.is_empty(),
            "words for the title of a window need an app; add the one they are for"
        );
        Ok(Ready {
            name: self.name.clone(),
            apps: distinct(&self.apps, app_id),
            words,
            only_own: self.only_own_hotkeys,
            bindings: HashMap::new(),
            lighting: self.lighting.clone(),
            match_screen: self.match_screen,
            hotkey_light: hotkey_light.transpose()?,
        })
    }
}

/// Names in the form they are compared in, each once: `Code.exe` and `code` are the same.
fn distinct(names: &[String], id: impl Fn(&str) -> String) -> Vec<String> {
    let mut seen = HashSet::new();
    let ids = names.iter().map(|name| id(name));
    ids.filter(|id| seen.insert(id.clone())).collect()
}

fn check_lighting(lighting: &[Setting]) -> Result<()> {
    let valid = |s: &Setting| s.command.len() == 2 && (1..=29).contains(&s.value.len());
    ensure!(
        lighting.iter().all(valid),
        "lighting needs a [channel, id] command and 1-29 value bytes"
    );
    Ok(())
}

impl Known<'_> {
    /// The keys of a hotkey, and what it does.
    fn binding(&self, binding: &Binding) -> Result<(Combo, Bound)> {
        let combo = parse_trigger(&binding.trigger)?;
        let bound = self
            .bind(binding.action, &binding.value)
            .with_context(|| format!("binding \"{}\"", binding.trigger))?;
        ensure!(
            binding.when != When::Tap || !matches!(bound, Bound::Talk(_)),
            "\"{}\" has to be held for the microphone; let it act when pressed or held",
            binding.trigger
        );
        Ok((combo, bound))
    }

    /// What a key does with this action and value.
    fn bind(&self, action: Action, value: &str) -> Result<Bound> {
        if let Some(act) = Act::parse(action, value, &self.names)? {
            return Ok(match act.types() {
                // Without the modifiers of the shortcut, like any macro.
                true => Bound::Macro(vec![Step::Act(act)]),
                false => Bound::Act(act),
            });
        }
        Ok(match action {
            Action::Remap => {
                Bound::Remap(Key::parse(value).ok_or_else(|| anyhow!("unknown key \"{value}\""))?)
            }
            Action::Macro => Bound::Macro(macros::parse(value, &self.names)?),
            Action::Play => Bound::Macro(
                self.macros
                    .get(value)
                    .cloned()
                    .ok_or_else(|| anyhow!("there is no macro called \"{value}\""))?,
            ),
            Action::Nothing => NOTHING,
            Action::Talk => {
                let talk = Talk::parse(value);
                let unknown = || anyhow!("say what the key does to the microphone: push or mute");
                Bound::Talk(talk.ok_or_else(unknown)?)
            }
            _ => Bound::Overlay,
        })
    }

    /// The same when no key is pressed for it.
    fn steps(&self, action: Action, value: &str) -> Result<Vec<Step>> {
        ensure!(action != Action::Nothing, "only a key can do that");
        match self.bind(action, value)? {
            Bound::Macro(steps) => Ok(steps),
            Bound::Act(act) => Ok(vec![Step::Act(act)]),
            Bound::Remap(_) | Bound::Overlay | Bound::Talk(_) => bail!("only a key can do that"),
        }
    }
}

impl Compiled {
    /// The profile in use.
    pub fn profile_name(&self, front: &Front) -> Option<&str> {
        let (own, default) = self.matching(front);
        own.or(default).map(|p| p.name.as_str())
    }

    pub fn binding(&self, front: &Front, combo: Combo) -> Option<&Gestures> {
        self.active(front).find_map(|p| p.bindings.get(&combo))
    }

    /// The hotkeys that work now and have this as their last key.
    pub fn on_key(&self, front: &Front, key: Key) -> HashMap<Combo, &Gestures> {
        let mut found = HashMap::new();
        for (combo, gestures) in self.active(front).flat_map(|p| &p.bindings) {
            if combo.key == key {
                found.entry(*combo).or_insert(gestures);
            }
        }
        found
    }

    /// Whether a key has to wait and see if it is held for others. In a profile where
    /// it acts at once it does not, whatever the default one says.
    pub fn leads(&self, front: &Front, mods: Mods, key: Key) -> bool {
        let decided = self.active(front).find_map(|p| {
            let at_once = p.acts_at_once(Combo::plain(mods, key));
            let decides = at_once || p.leads(mods, key);
            decides.then_some(!at_once)
        });
        decided == Some(true)
    }

    /// Whether one key does something while the other is held, with any modifiers.
    pub fn pairs(&self, front: &Front, with: Key, key: Key) -> bool {
        let both = |combo: &Combo| combo.with == Some(with) && combo.key == key;
        self.active(front).any(|p| p.bindings.keys().any(both))
    }

    /// The profiles whose hotkeys work now, the one that goes first before the other.
    fn active(&self, front: &Front) -> impl Iterator<Item = &Ready> {
        let (own, default) = match self.paused {
            true => (None, None),
            false => self.matching(front),
        };
        let default = default.filter(|_| !self.only_own(front));
        own.into_iter().chain(default)
    }

    /// Whether only the hotkeys of the profile in use work, and no text shortcuts.
    pub fn only_own(&self, front: &Front) -> bool {
        self.matching(front).0.is_some_and(|own| own.only_own)
    }

    /// The keys with hotkeys now, to light them: their colour, and whether to
    /// keep the others dark. Those that do nothing count as others.
    pub fn hotkey_light(&self, front: &Front) -> Option<(Vec<Key>, Rgb, bool)> {
        let (own, default) = self.matching(front);
        let mut used = [own, default].into_iter().flatten();
        let (color, only) = used.find_map(|p| p.hotkey_light)?;
        let does_something = |combo: &&Combo| {
            let gestures = self.binding(front, **combo);
            gestures.is_some_and(Gestures::does_something)
        };
        let combos = self.active(front).flat_map(|p| p.bindings.keys());
        let mut keys: Vec<Key> = combos
            .filter(does_something)
            .map(|combo| combo.key)
            .collect();
        keys.sort_unstable();
        keys.dedup();
        // Without any, keeping the others dark would only turn the lights out.
        (!keys.is_empty()).then_some((keys, color, only))
    }

    /// The lighting wanted now.
    pub fn lighting(&self, front: &Front) -> Vec<Setting> {
        if self.paused {
            return Vec::new();
        }
        let (own, default) = self.matching(front);
        let mut wanted: Vec<Setting> = default.map(|p| p.lighting.clone()).unwrap_or_default();
        overlay(
            &mut wanted,
            own.map(|p| p.lighting.clone()).unwrap_or_default(),
        );
        let scene = self.scene(front).map(|scene| scene.lighting.clone());
        overlay(&mut wanted, scene.unwrap_or_default());
        wanted
    }

    /// The scene shown over the profile's lighting.
    pub fn scene(&self, front: &Front) -> Option<&Scene> {
        let name = front.scene.as_ref()?;
        self.scenes.iter().find(|scene| scene.name == *name)
    }

    pub fn scene_names(&self) -> Vec<&str> {
        self.scenes
            .iter()
            .map(|scene| scene.name.as_str())
            .collect()
    }

    /// How to show the screen's colour, while the profile in use matches it. An app
    /// profile with lighting of its own decides; otherwise the default does.
    pub fn screen(&self, front: &Front) -> Option<&ScreenSettings> {
        if self.paused || self.scene(front).is_some() {
            return None;
        }
        let (own, default) = self.matching(front);
        let deciding = own
            .filter(|p| p.match_screen || !p.lighting.is_empty())
            .or(default)?;
        deciding.match_screen.then_some(&self.screen)
    }

    /// Whether any key could do something else than usual.
    #[cfg(any(target_os = "linux", test))]
    pub fn changes_keys(&self) -> bool {
        let bound = self.profiles.iter().any(|p| !p.bindings.is_empty());
        !self.paused && (bound || !self.snippets.is_empty() || self.rules.press_keys())
    }

    /// Whether any hotkey types the last word again.
    pub fn retype(&self) -> bool {
        let gestures = self.profiles.iter().flat_map(|p| p.bindings.values());
        let mut all = gestures.flat_map(|g| [&g.press, &g.tap, &g.hold, &g.double]);
        !self.paused && all.any(|bound| bound.as_ref().is_some_and(Bound::retypes))
    }

    /// Whether any profile, or an automation, is for some apps only.
    pub fn follow_apps(&self) -> bool {
        let profiles = self.profiles.iter().any(|p| !p.apps.is_empty());
        !self.paused && (profiles || self.rules.needs().app)
    }

    /// Whether a profile is for some windows only, of this app or of any.
    pub fn follow_titles(&self, app: Option<&str>) -> bool {
        let app = app.map(app_id);
        let of_app = |p: &Ready| app.as_ref().is_none_or(|app| p.apps.contains(app));
        !self.paused
            && self
                .profiles
                .iter()
                .any(|p| !p.words.is_empty() && of_app(p))
    }

    /// The words that profiles ask for and a title has. The longest say most.
    pub fn words_in(&self, app: &str, title: &str) -> Option<String> {
        let (app, title) = (app_id(app), fold(title));
        let of_app = self.profiles.iter().filter(|p| p.apps.contains(&app));
        let found = of_app
            .flat_map(|p| &p.words)
            .filter(|words| title.contains(words.as_str()));
        found
            .min_by_key(|words| Reverse(words.chars().count()))
            .cloned()
    }

    pub fn has_profile(&self, name: &str) -> bool {
        self.profiles.iter().any(|p| p.name == name)
    }

    /// The profile for the window in front, or the one to stay with, and the default one.
    /// One that asks for words in the title takes the place of the one for the whole app.
    fn matching(&self, front: &Front) -> (Option<&Ready>, Option<&Ready>) {
        let find = |wanted: &dyn Fn(&Ready) -> bool| self.profiles.iter().find(|p| wanted(p));
        let default = find(&|p| p.apps.is_empty());
        let pinned = front.pinned.as_ref();
        let own = match pinned.and_then(|name| find(&|p| p.name == *name)) {
            Some(pinned) => Some(pinned).filter(|p| !p.apps.is_empty()),
            None => {
                let app = front.app.as_deref().map(app_id);
                let of_app = |p: &Ready| app.as_ref().is_some_and(|app| p.apps.contains(app));
                let has_words =
                    |p: &Ready| front.words.as_ref().is_some_and(|w| p.words.contains(w));
                find(&|p| of_app(p) && has_words(p))
                    .or_else(|| find(&|p| of_app(p) && p.words.is_empty()))
            }
        };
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

/// Parses a trigger such as `Ctrl+Shift+F1`, `KC_CAPS` or `CAPS+T`.
pub fn parse_trigger(text: &str) -> Result<Combo> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let name = parts.pop().unwrap_or_default();
    let key = Key::parse(name).ok_or_else(|| anyhow!("unknown key \"{name}\" in \"{text}\""))?;
    let mut combo = Combo::plain(Mods::default(), key);
    for part in parts {
        if let Some(modifier) = Mods::parse(part) {
            combo.mods = combo.mods.with(modifier);
            continue;
        }
        let held =
            Key::parse(part).ok_or_else(|| anyhow!("unknown modifier \"{part}\" in \"{text}\""))?;
        ensure!(
            held.modifier().is_none(),
            "\"{part}\" in \"{text}\" is written Ctrl, Shift, Alt or Win"
        );
        ensure!(held != key, "\"{text}\": a key cannot be held for itself");
        ensure!(
            combo.with.replace(held).is_none(),
            "\"{text}\": only one key can be held besides Ctrl, Shift, Alt and Win"
        );
    }
    ensure!(
        combo.with.is_none() || key.modifier().is_none(),
        "\"{text}\": \"{name}\" has to come before the last key"
    );
    Ok(combo)
}

/// Apps match by program name, ignoring case and `.exe`, so a profile works on every OS.
pub fn app_id(name: &str) -> String {
    let name = name.trim().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Trigger;

    fn binding(trigger: &str, action: Action, value: &str) -> Binding {
        Binding {
            trigger: trigger.into(),
            action,
            value: value.into(),
            when: When::Press,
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
            ..Profile::default()
        }
    }

    fn front(app: &str) -> Front {
        Front {
            app: Some(app.into()),
            ..Front::default()
        }
    }

    fn press(bound: Bound) -> Gestures {
        Gestures {
            press: Some(bound),
            ..Gestures::default()
        }
    }

    fn setting(command: [u8; 2], value: u8) -> Setting {
        Setting::new(command, [value])
    }

    fn config() -> Config {
        Config {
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
            ..Config::default()
        }
    }

    #[test]
    fn parses_triggers() {
        let f1 = Key::parse("F1").unwrap();
        let plain = |mods| Combo::plain(Mods(mods), f1);
        assert_eq!(parse_trigger("F1").unwrap(), plain(0));
        assert_eq!(parse_trigger("Ctrl + Shift+KC_F1").unwrap(), plain(3));
        assert_eq!(
            parse_trigger("Hyper+F1").unwrap_err().to_string(),
            "unknown modifier \"Hyper\" in \"Hyper+F1\""
        );
        assert!(parse_trigger("Ctrl+").is_err());
    }

    #[test]
    fn takes_an_ordinary_key_as_a_modifier() {
        let key = |name| Key::parse(name).unwrap();
        let combo = |mods, with, last| Combo {
            mods: Mods(mods),
            with: Some(key(with)),
            key: key(last),
        };
        assert_eq!(parse_trigger("CAPS+T").unwrap(), combo(0, "CAPS", "T"));
        assert_eq!(
            parse_trigger("space + ctrl + kc_1").unwrap(),
            combo(1, "SPC", "1")
        );
        let error = |text| parse_trigger(text).unwrap_err().to_string();
        assert_eq!(
            error("CAPS+SPACE+J"),
            "\"CAPS+SPACE+J\": only one key can be held besides Ctrl, Shift, Alt and Win"
        );
        assert_eq!(error("A+A"), "\"A+A\": a key cannot be held for itself");
        assert_eq!(
            error("LCTL+T"),
            "\"LCTL\" in \"LCTL+T\" is written Ctrl, Shift, Alt or Win"
        );
        assert_eq!(
            error("CAPS+LSFT"),
            "\"CAPS+LSFT\": \"LSFT\" has to come before the last key"
        );
    }

    #[test]
    fn a_key_that_acts_at_once_cannot_be_held_for_others() {
        let compile = |first: &str, when| {
            let first = Binding {
                when,
                ..binding(first, Action::Remap, "ESC")
            };
            let mut config = config();
            let led = binding("Ctrl+CAPS+T", Action::Run, "calc");
            config.profiles[0].bindings = vec![led, first];
            config.compile().map_err(|error| format!("{error:#}"))
        };
        assert_eq!(
            compile("ctrl+KC_CAPS", When::Press).unwrap_err(),
            "profile \"Default\": \"Ctrl+CAPS\" cannot act at once and also be held for \
             \"Ctrl+CAPS+T\"; let it act when tapped or held"
        );
        assert!(compile("Ctrl+CAPS", When::Tap).is_ok());
        assert!(compile("CAPS", When::Press).is_ok(), "without Ctrl");
    }

    #[test]
    fn only_a_key_that_is_held_can_hold_the_microphone() {
        let compile = |value: &str, when| {
            let talk = Binding {
                when,
                ..binding("F13", Action::Talk, value)
            };
            let mut config = config();
            config.profiles[0].bindings = vec![talk];
            config.compile().map(drop).map_err(|e| format!("{e:#}"))
        };
        for when in [When::Press, When::Hold, When::Double] {
            assert_eq!(compile("push", when), Ok(()));
            assert_eq!(compile("mute", when), Ok(()));
        }
        let error = compile("push", When::Tap).unwrap_err();
        assert!(error.contains("\"F13\" has to be held for the microphone"));
        let error = compile("on", When::Press).unwrap_err();
        assert!(error.ends_with("the microphone: push or mute"));

        // Without a key, nobody would let go.
        let steps = Config::default().steps(Action::Talk, "push");
        assert_eq!(steps.unwrap_err().to_string(), "only a key can do that");
        let mut config = config();
        config.macros = vec![Named {
            name: "Talk".into(),
            text: "{do talk push}".into(),
        }];
        let error = format!("{:#}", config.compile().unwrap_err());
        assert!(error.contains("only works for a key, not in a macro"));
    }

    #[test]
    fn the_profile_in_front_says_whether_a_key_is_held_for_others() {
        let mut config = config();
        config.profiles[0].bindings = vec![
            binding("CAPS+T", Action::Run, "calc"),
            binding("Ctrl+SPC+J", Action::Run, "calc"),
        ];
        config.profiles[1].bindings = vec![binding("CAPS", Action::Remap, "LCTL")];
        let mut compiled = config.compile().unwrap();
        let key = |name| Key::parse(name).unwrap();
        let leads = |compiled: &Compiled, app: &str, mods, name| {
            compiled.leads(&front(app), mods, key(name))
        };
        assert!(leads(&compiled, "other", Mods::default(), "CAPS"));
        assert!(!leads(&compiled, "code", Mods::default(), "CAPS"));
        assert!(!leads(&compiled, "other", Mods::CTRL, "CAPS"));
        // Ctrl may still come after Space.
        assert!(leads(&compiled, "other", Mods::default(), "SPC"));
        assert!(leads(&compiled, "other", Mods::CTRL, "SPC"));
        assert!(!leads(&compiled, "other", Mods::SHIFT, "SPC"));
        assert!(compiled.pairs(&front("other"), key("SPC"), key("J")));
        assert!(!compiled.pairs(&front("other"), key("SPC"), key("T")));
        compiled.paused = true;
        assert!(!leads(&compiled, "other", Mods::default(), "CAPS"));
        assert!(!compiled.pairs(&front("other"), key("SPC"), key("J")));
    }

    #[test]
    fn picks_the_profile_of_the_app_in_front() {
        let compiled = config().compile().unwrap();
        let combo = |text| parse_trigger(text).unwrap();

        let nobody = Front::default();
        assert_eq!(compiled.profile_name(&front("code")), Some("Code"));
        assert_eq!(compiled.profile_name(&front("firefox")), Some("Default"));
        assert_eq!(compiled.profile_name(&nobody), Some("Default"));

        let code = front("CODE.EXE");
        let in_code = |text| compiled.binding(&code, combo(text)).cloned();
        assert_eq!(
            in_code("Ctrl+K"),
            Some(press(Bound::Macro(vec![Step::Text("hi".into())])))
        );
        assert_eq!(
            in_code("F13"),
            Some(press(Bound::Act(Act::Run("notepad".into()))))
        );
        assert_eq!(
            compiled.binding(&nobody, combo("Ctrl+K")),
            Some(&press(Bound::Remap(Key::parse("UP").unwrap())))
        );
        assert_eq!(compiled.binding(&nobody, combo("K")), None);
        assert!(compiled.changes_keys());
    }

    #[test]
    fn stays_with_a_chosen_profile() {
        let compiled = config().compile().unwrap();
        let pinned = |name: &str| Front {
            pinned: Some(name.into()),
            ..front("code")
        };
        let name = |name| compiled.profile_name(&pinned(name)).map(str::to_owned);
        assert_eq!(name("Default").unwrap(), "Default");
        assert_eq!(name("Gone").unwrap(), "Code", "follows the app instead");
        let elsewhere = Front {
            app: None,
            ..pinned("Code")
        };
        assert_eq!(compiled.profile_name(&elsewhere), Some("Code"));

        let mut config = config();
        let mut stay = |action, value| {
            config.profiles[0].bindings = vec![binding("F1", action, value)];
            config.compile().map_err(|error| format!("{error:#}"))
        };
        assert!(stay(Action::Profile, "Code").is_ok());
        let error = stay(Action::Macro, "{do profile Cod}").unwrap_err();
        assert!(error.ends_with("there is no profile called \"Cod\""));
    }

    #[test]
    fn tells_ways_to_press_a_key_apart() {
        let bind = |when, value: &str| Binding {
            when,
            ..binding("CAPS", Action::Remap, value)
        };
        let compile = |bindings| {
            let config = Config {
                profiles: vec![profile("A", &[], bindings, vec![])],
                ..Config::default()
            };
            config.compile().map_err(|error| format!("{error:#}"))
        };
        let both = compile(vec![bind(When::Tap, "ESC"), bind(When::Hold, "LCTL")]).unwrap();
        let caps = parse_trigger("CAPS").unwrap();
        let gestures = both.binding(&Front::default(), caps);
        let key = |name| Some(Bound::Remap(Key::parse(name).unwrap()));
        assert_eq!(
            gestures,
            Some(&Gestures {
                tap: key("ESC"),
                hold: key("LCTL"),
                ..Gestures::default()
            })
        );

        let twice = compile(vec![bind(When::Tap, "ESC"), bind(When::Tap, "TAB")]);
        assert!(twice.unwrap_err().ends_with("is bound twice"));
        let torn = compile(vec![bind(When::Press, "ESC"), bind(When::Hold, "TAB")]);
        assert!(torn.unwrap_err().contains("cannot act at once"));
    }

    #[test]
    fn lights_the_keys_that_have_hotkeys() {
        let mut config = config();
        assert_eq!(config.compile().unwrap().hotkey_light(&front("code")), None);
        config.profiles[0].hotkey_light = Some(HotkeyLight {
            color: "#ff0000".into(),
            only: true,
        });
        let keys = ["K", "F13"].map(|name| Key::parse(name).unwrap()).to_vec();
        assert_eq!(
            config.compile().unwrap().hotkey_light(&front("code")),
            Some((keys, [255, 0, 0], true)),
            "each once"
        );
        config.paused = true;
        assert_eq!(config.compile().unwrap().hotkey_light(&front("code")), None);
        config.profiles[0].hotkey_light.as_mut().unwrap().color = "red".into();
        let error = format!("{:#}", config.compile().unwrap_err());
        assert_eq!(error, "profile \"Default\": \"red\" is not a colour");
    }

    #[test]
    fn a_profile_can_be_alone_with_its_hotkeys() {
        let mut config = config();
        config.profiles[1].only_own_hotkeys = true;
        // Without apps it says nothing, or every app would lose the text shortcuts.
        config.profiles[0].only_own_hotkeys = true;
        config.profiles[0].hotkey_light = Some(HotkeyLight {
            color: "#ff0000".into(),
            only: true,
        });
        let key = |name| Key::parse(name).unwrap();
        let compiled = config.compile().unwrap();
        let bound = |front: &Front, text| {
            let combo = parse_trigger(text).unwrap();
            compiled.binding(front, combo).is_some()
        };
        let stay = Front {
            pinned: Some("Code".into()),
            ..front("firefox")
        };
        for front in [front("code"), stay] {
            assert!(compiled.only_own(&front));
            assert!(bound(&front, "Ctrl+K") && !bound(&front, "F13"));
            let lit = compiled.hotkey_light(&front);
            assert_eq!(lit, Some((vec![key("K")], [255, 0, 0], true)));
            // The lighting is another matter.
            assert_eq!(compiled.lighting(&front).len(), 2);
        }
        for front in [front("firefox"), Front::default()] {
            assert!(!compiled.only_own(&front) && bound(&front, "F13"));
        }

        // One without hotkeys does not turn the whole keyboard dark.
        config.profiles[1].bindings.clear();
        let compiled = config.compile().unwrap();
        assert_eq!(compiled.hotkey_light(&front("code")), None);
    }

    #[test]
    fn a_key_can_do_nothing() {
        let mut config = config();
        config.profiles[1].bindings = vec![binding("F13", Action::Nothing, "")];
        config.profiles[0].hotkey_light = Some(HotkeyLight {
            color: "#ff0000".into(),
            only: false,
        });
        let compiled = config.compile().unwrap();
        let f13 = parse_trigger("F13").unwrap();
        assert_eq!(
            compiled.binding(&front("code"), f13),
            Some(&press(Bound::Macro(vec![])))
        );
        let lit = |app| compiled.hotkey_light(&front(app)).unwrap().0;
        let keys = |names: &[&str]| -> Vec<Key> {
            names.iter().map(|name| Key::parse(name).unwrap()).collect()
        };
        assert_eq!(lit("code"), keys(&["K"]), "nobody has to find that one");
        assert_eq!(lit("firefox"), keys(&["K", "F13"]));

        // There has to be a key.
        let error = config.steps(Action::Nothing, "").unwrap_err();
        assert_eq!(error.to_string(), "only a key can do that");
        config.rules = vec![locked(Action::Nothing, "")];
        let error = format!("{:#}", config.compile().unwrap_err());
        assert!(error.starts_with("automation \"") && error.ends_with("only a key can do that"));
    }

    #[test]
    fn layers_app_lighting_over_the_default() {
        let compiled = config().compile().unwrap();
        assert_eq!(
            compiled.lighting(&Front::default()),
            vec![setting([3, 1], 200), setting([3, 2], 1)]
        );
        assert_eq!(
            compiled.lighting(&front("code")),
            vec![setting([3, 1], 200), setting([3, 2], 5)]
        );
    }

    #[test]
    fn shows_a_scene_over_the_profiles() {
        let mut config = config();
        config.profiles[0].match_screen = true;
        let scene = |name: &str, effect| Scene {
            name: name.into(),
            lighting: vec![setting([3, 2], effect)],
        };
        config.scenes = vec![scene("Calm", 9), scene("Party", 40)];
        let compiled = config.compile().unwrap();
        let shown = |name: &str| Front {
            scene: Some(name.into()),
            ..Front::default()
        };
        assert_eq!(
            compiled.lighting(&shown("Party")),
            vec![setting([3, 1], 200), setting([3, 2], 40)]
        );
        assert!(compiled.screen(&shown("Party")).is_none());
        assert!(compiled.screen(&shown("Gone")).is_some());

        config.profiles[0].bindings = vec![
            binding("F1", Action::Scene, "next"),
            binding("F2", Action::Macro, "{do scene Calm}"),
        ];
        assert!(config.compile().is_ok());
        config.scenes[0].name = "Quiet".into();
        let error = |config: &Config| format!("{:#}", config.compile().unwrap_err());
        assert!(error(&config).ends_with("there is no lighting scene called \"Calm\""));
        config.scenes[0].name = "Party".into();
        assert_eq!(error(&config), "two lighting scenes are called \"Party\"");
    }

    #[test]
    fn does_what_scripts_ask_for() {
        let mut config = config();
        config.macros = vec![Named {
            name: "Greeting".into(),
            text: "Hi".into(),
        }];
        assert_eq!(
            config.steps(Action::Play, "Greeting").unwrap(),
            vec![Step::Text("Hi".into())]
        );
        assert_eq!(
            config.steps(Action::Run, "calc").unwrap(),
            vec![Step::Act(Act::Run("calc".into()))]
        );
        assert_eq!(
            config.steps(Action::Macro, "{do run calc}").unwrap(),
            vec![Step::Act(Act::Run("calc".into()))]
        );
        assert!(config.steps(Action::Remap, "ESC").is_err());
        assert!(config.steps(Action::Profile, "Gone").is_err());
    }

    #[test]
    fn checks_names_wherever_macros_are_written() {
        let error = |change: &dyn Fn(&mut Config, String)| {
            let mut config = config();
            change(&mut config, "{do profile Code on}{do scene Gone}".into());
            format!("{:#}", config.compile().unwrap_err())
        };
        let gone = "there is no lighting scene called \"Gone\"";
        assert_eq!(
            error(&|config, text| {
                config.profiles[1].bindings = vec![binding("F1", Action::Macro, &text)];
            }),
            format!("profile \"Code\": binding \"F1\": {gone}")
        );
        assert_eq!(
            error(&|config, text| {
                let name = "Hi".into();
                config.macros = vec![Named { name, text }];
            }),
            format!("macro \"Hi\": {gone}")
        );
        assert_eq!(
            error(&|config, text| {
                config.snippets = vec![Snippet {
                    typed: ";hi".into(),
                    text,
                    enabled: false,
                }];
            }),
            format!("text shortcut \";hi\": {gone}")
        );
        assert_eq!(
            error(&|config, text| config.rules = vec![locked(Action::Macro, &text)]),
            format!("automation \"when the computer is locked\": {gone}")
        );
    }

    fn locked(action: Action, value: &str) -> Rule {
        Rule {
            trigger: Trigger::Locked,
            action,
            value: value.into(),
            enabled: true,
        }
    }

    #[test]
    fn automations_do_what_hotkeys_can() {
        let mut config = config();
        config.macros = vec![Named {
            name: "Bye".into(),
            text: "{do volume mute on}".into(),
        }];
        let compile = |config: &Config, rule| {
            let config = Config {
                rules: vec![rule],
                ..config.clone()
            };
            config.compile().map_err(|error| format!("{error:#}"))
        };
        let play = locked(Action::Play, "Bye");
        assert!(compile(&config, play.clone()).unwrap().rules.needs().locked);
        for action in [Action::Remap, Action::Overlay] {
            let error = compile(&config, locked(action, "ESC")).unwrap_err();
            assert!(error.ends_with("only a key can do that"));
        }

        // In the library it may be for a hotkey, but not for an automation.
        config.macros[0].text = "{do volume mute}".into();
        let error = compile(&config, play.clone()).unwrap_err();
        assert!(error.contains("say which way"), "{error}");
        config.macros[0].text = "{do text upper}".into();
        assert!(config.steps(Action::Play, "Bye").is_ok(), "for a script");
        for rule in [play.clone(), locked(Action::Text, "upper")] {
            let error = compile(&config, rule).unwrap_err();
            assert!(error.contains("nobody selects any"), "{error}");
        }
        config.macros[0].text = "hi".into();
        config.profiles.truncate(1);
        config.profiles[0].bindings.clear();
        assert!(!config.compile().unwrap().changes_keys());
        assert!(compile(&config, play.clone()).unwrap().changes_keys());
        config.paused = true;
        let paused = compile(&config, play).unwrap();
        assert!(!paused.changes_keys() && !paused.rules.needs().locked);
    }

    #[test]
    fn follows_the_screen_where_profiles_ask() {
        let mut config = config();
        config
            .profiles
            .push(profile("Game", &["game"], vec![], vec![]));
        let screen_in =
            |config: &Config, app: &str| config.compile().unwrap().screen(&front(app)).is_some();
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
        config.screen = serde_json::from_str(r#"{ "rate": 0 }"#).unwrap();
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
        let nobody = Front::default();
        assert!(compiled.lighting(&nobody).is_empty());
        assert!(!compiled.changes_keys());
        let f13 = parse_trigger("F13").unwrap();
        assert_eq!(compiled.binding(&nobody, f13), None);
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
                vec![binding("F1", Action::Volume, "loud")],
                vec![]
            )),
            "profile \"A\": binding \"F1\": the volume can be 0 to 100, +5, -5 or mute"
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
    fn a_profile_can_be_for_some_windows_of_an_app() {
        let with = |name: &str, words: &[&str]| Profile {
            title_words: words.iter().map(|w| w.to_string()).collect(),
            ..profile(name, &["chrome.exe", "Chrome"], vec![], vec![])
        };
        let compile = |profiles: &[Profile]| {
            let config = Config {
                profiles: profiles.to_vec(),
                ..Config::default()
            };
            config.compile().map_err(|error| format!("{error:#}"))
        };
        let default = profile("Default", &[], vec![], vec![]);
        let all = [
            default.clone(),
            with("Chrome", &[]),
            with("Video", &["YouTube", "Film"]),
            with("Music", &[" youtube MUSIC "]),
        ];
        let name = |compiled: &Compiled, app: &str, title: &str| {
            let words = compiled.words_in(app, title);
            let front = Front {
                words,
                ..front(app)
            };
            compiled.profile_name(&front).unwrap().to_owned()
        };
        // Whatever their order is, words go before none, and longer ones before others.
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2]] {
            let compiled = compile(&order.map(|at| all[at].clone())).unwrap();
            assert_eq!(name(&compiled, "chrome", "(3) A YOUTUBE film"), "Video");
            assert_eq!(name(&compiled, "chrome", "YouTube Music"), "Music");
            assert_eq!(name(&compiled, "chrome", "News"), "Chrome");
            assert_eq!(name(&compiled, "code", "YouTube"), "Default");
            assert!(compiled.follow_titles(Some("CHROME.exe")));
            assert!(!compiled.follow_titles(Some("code")));
        }
        let without = compile(&[default.clone(), with("Video", &["YouTube"])]).unwrap();
        assert_eq!(name(&without, "chrome", "News"), "Default");

        let error = |profiles: &[Profile]| compile(profiles).unwrap_err();
        assert_eq!(
            error(&[with("A", &["Mail", "News"]), with("B", &["news"])]),
            "\"chrome\" with \"news\" in the title is in both \"A\" and \"B\""
        );
        let general = Profile {
            apps: vec![],
            ..with("A", &["Mail"])
        };
        assert!(error(&[general]).starts_with("profile \"A\": words for the title of a window"));
        assert!(error(&[with("A", &[" "])]).ends_with("are empty"));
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
        let f5 = parse_trigger("F5").unwrap();
        let played = |config: &Config| {
            let compiled = config.compile().unwrap();
            let bound = compiled.binding(&Front::default(), f5);
            bound.cloned()
        };
        let hello = Some(press(Bound::Macro(vec![Step::Text("hello".into())])));
        assert_eq!(played(&config), hello);

        config.profiles[0].bindings.last_mut().unwrap().enabled = false;
        assert_eq!(played(&config), None, "turned off");

        let error = |config: &Config| format!("{:#}", config.compile().unwrap_err());
        config.macros[0].name = "Hi".into();
        config.macros[0].text = "{x".into();
        assert!(error(&config).starts_with("macro \"Hi\": "));
        config.macros = vec![config.macros[0].clone(); 2];
        config.macros[0].text.clear();
        config.macros[1].text.clear();
        assert_eq!(error(&config), "two macros are called \"Hi\"");
    }

    #[test]
    fn reads_the_settings_file_of_an_older_version() {
        let old = r#"{ "profiles": [{ "name": "A", "bindings":
            [{ "trigger": "F1", "action": "macro", "value": "hi" }] }] }"#;
        let config: Config = serde_json::from_str(old).unwrap();
        let hi = binding("F1", Action::Macro, "hi");
        assert_eq!(config.profiles[0].bindings, [hi]);
        assert!(config.profiles[0].title_words.is_empty());
        assert!(!config.profiles[0].only_own_hotkeys);
        assert!(config.macros.is_empty() && config.rules.is_empty());
        assert_eq!(config.tap_time, TAP_TIME);
    }

    #[test]
    fn fills_in_missing_fields() {
        let config: Config =
            serde_json::from_str(r#"{ "profiles": [{ "name": "Mine" }] }"#).unwrap();
        assert!(!config.paused);
        assert_eq!(config.profiles[0], profile("Mine", &[], vec![], vec![]));
        assert_eq!(Config::default().profiles[0].name, "Default");

        // As in the spec.
        let game = r#"{ "profiles": [{ "name": "Game", "apps": ["game.exe"], "onlyOwnHotkeys": true,
            "bindings": [{ "trigger": "LGUI", "action": "nothing", "value": "" }] }] }"#;
        let config: Config = serde_json::from_str(game).unwrap();
        assert!(config.compile().unwrap().only_own(&front("game")));
    }
}
