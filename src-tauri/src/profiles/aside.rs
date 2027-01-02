//! What is kept aside: what the user has only begun, such as a hotkey without keys, and what is
//! wrong, such as one with the keys of another. It is kept, does nothing, and holds up nothing
//! else. What counts as that is decided here and nowhere else: the UI asks while the user
//! edits, and what this leaves out never gets to the engine.

use std::collections::HashSet;
use std::path::Path;
use std::{mem, slice};

use anyhow::{Error, Result, anyhow, ensure};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Binding, Bound, Combo, Compiled, Config, Known, Named, Names, Owners, Profile};
use super::{Ready, Taken, app_id};
use crate::actions::Action;
use crate::rules::{Rule, Rules, Trigger};
use crate::snippets::{Snippet, Snippets};
use crate::{macros, store};

/// Where an entry is, in the order they are put back: a hotkey before the profiles that do not
/// work, as the place of its own is among the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "list", rename_all = "lowercase")]
pub enum Place {
    Macros { at: usize },
    Bindings { profile: usize, at: usize },
    Snippets { at: usize },
    Rules { at: usize },
    Profiles { at: usize },
}

/// Profiles as the UI edits them and backups keep them: each entry in its place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Whole {
    #[serde(flatten)]
    pub config: Config,
    /// What was not active when they were like this: it goes last again, so that going back
    /// to it gives no key to another one. Empty when nobody knows, as in an older backup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inactive: Vec<Place>,
}

impl From<Config> for Whole {
    fn from(config: Config) -> Self {
        let inactive = Vec::new();
        Self { config, inactive }
    }
}

impl Whole {
    /// See `Config::matters`.
    pub fn matters(&self, before: &Parted) -> Vec<Matter> {
        self.config.judge(before, &self.inactive)
    }

    /// See `Config::part`.
    pub fn part(&self, before: &Parted) -> Parted {
        self.config.part_by(&self.matters(before))
    }
}

/// Why an entry is not at work.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Matter {
    #[serde(flatten)]
    pub place: Place,
    /// It only lacks something. Otherwise it is wrong.
    pub unfinished: bool,
    pub text: String,
}

/// An entry that is not at work. A hotkey names its profile by the place among those that are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    place: Place,
    entry: Value,
    /// Of a profile: the places of its hotkeys that would not work either.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    inactive: Vec<usize>,
}

/// Profiles, with what works apart from the rest. The settings file has them like this, so
/// that a version from before this can use it: that would refuse it whole for a hotkey without
/// keys among the others, and leaves a list alone that it does not know. It also tells which
/// of two that clash was there first.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Parted {
    #[serde(flatten)]
    works: Config,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unfinished: Vec<Kept>,
    /// Apart from those, as versions that know them would refuse the file for what is wrong.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    aside: Vec<Kept>,
    /// Where all of that is once it is in its place again.
    #[serde(skip)]
    inactive: Vec<Place>,
}

/// Why an entry cannot work.
enum Fault {
    Lacks(String),
    Wrong(Error),
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Wrong(error)
    }
}

type Verdict<T = ()> = Result<T, Fault>;

fn lacks(does: bool, what: &str) -> Verdict {
    match does {
        true => Err(Fault::Lacks(what.into())),
        false => Ok(()),
    }
}

/// Finds out about each entry what keeps it from working.
struct Judge<'a> {
    /// What works, as far as that is clear by now.
    known: Known<'a>,
    /// The names of every profile, also of those that do not work.
    names: Names<'a>,
    /// Macros that cannot be played.
    unread: HashSet<&'a str>,
}

impl<'a> Judge<'a> {
    /// Judges by what works. When only a profile is in the way that does not, it says so.
    fn judge<T>(&mut self, about: impl Fn(&Known) -> Verdict<T>) -> Verdict<T> {
        about(&self.known).map_err(|fault| {
            mem::swap(&mut self.known.names, &mut self.names);
            let would_work = about(&self.known).is_ok();
            mem::swap(&mut self.known.names, &mut self.names);
            match would_work {
                true => anyhow!("it needs a profile that is not active").into(),
                false => fault,
            }
        })
    }

    /// Checks a macro, and has the entries after it know it.
    fn learn(&mut self, Named { name, text }: &'a Named) -> Verdict {
        lacks(name.trim().is_empty(), "it has no name yet")?;
        if self.known.macros.contains_key(name.as_str()) {
            Err(anyhow!("two macros are called \"{name}\""))?;
        }
        let steps = self.judge(|known| Ok(macros::parse(text, &known.names)?));
        match steps {
            Ok(steps) => _ = self.known.macros.insert(name, steps),
            Err(fault) => {
                self.unread.insert(name);
                return Err(fault);
            }
        }
        Ok(())
    }

    /// Whether a macro that is to be played is there, but does not work.
    fn plays(&self, action: Action, value: &str) -> Verdict {
        let known = self.known.macros.contains_key(value);
        if action == Action::Play && !known && self.unread.contains(value) {
            Err(anyhow!("the macro \"{value}\" is not active"))?;
        }
        Ok(())
    }

    fn hotkey(&mut self, binding: &Binding) -> Verdict<(Combo, Bound)> {
        let key = binding.trigger.rsplit('+').next().unwrap_or_default();
        lacks(key.trim().is_empty(), "it has no keys yet")?;
        self.plays(binding.action, &binding.value)?;
        self.judge(|known| {
            known.has_all(binding.action, &binding.value)?;
            Ok(known.binding(binding)?)
        })
    }

    fn automation(&mut self, rule: &Rule) -> Verdict {
        match &rule.trigger {
            Trigger::Time { at, days } => {
                lacks(at.trim().is_empty(), "choose a time")?;
                lacks(days.is_empty(), "choose at least one day")?;
            }
            Trigger::AppFront { app } | Trigger::AppLeft { app } => {
                lacks(app_id(app).is_empty(), "choose the app")?;
            }
            _ => {}
        }
        self.plays(rule.action, &rule.value)?;
        self.judge(|known| {
            known.has_all(rule.action, &rule.value)?;
            let steps = |action, value: &_| known.steps(action, value);
            Rules::compile(slice::from_ref(rule), steps)?;
            Ok(())
        })
    }

    /// `others` are those it could be mixed up with.
    fn snippet(&mut self, snippet: &Snippet, others: &[&Snippet]) -> Verdict {
        lacks(snippet.typed.trim().is_empty(), "say what you type for it")?;
        lacks(snippet.text.is_empty(), "say what takes its place")?;
        self.judge(|known| {
            Snippets::compile(slice::from_ref(snippet), &known.names)?;
            Ok(())
        })?;
        Ok(snippet.fits(others)?)
    }
}

impl Known<'_> {
    /// Whether an action has what it needs: a value, and what that names.
    fn has_all(&self, action: Action, value: &str) -> Verdict {
        let is_blank = value.trim().is_empty();
        let refused = || match self.bind(action, value) {
            Ok(_) => Ok(()),
            Err(error) => Err(Fault::Lacks(error.to_string())),
        };
        match action {
            Action::Macro => lacks(value.is_empty(), "say what it types"),
            Action::Remap => lacks(is_blank, "choose the key it acts as"),
            Action::Play if is_blank => lacks(true, "choose the macro to play"),
            Action::Play if self.macros.get(value).is_some_and(Vec::is_empty) => {
                lacks(true, &format!("the macro \"{value}\" is empty"))
            }
            Action::Volume => lacks(no_number(value.trim_start_matches("app")), "say how loud"),
            Action::Brightness => lacks(no_number(value), "say how bright"),
            // What they name may be gone.
            Action::Play | Action::Profile | Action::Scene => refused(),
            _ if is_blank => refused(),
            _ => Ok(()),
        }
    }
}

/// Whether the user has only said which way, as in `+`.
fn no_number(value: &str) -> bool {
    value.trim().trim_matches(['+', '-', '%']).trim().is_empty()
}

/// Gives a profile its windows, or says why it cannot have them.
fn give_windows<'a>(outline: &'a Result<Ready>, owners: &mut Owners<'a>) -> Verdict {
    let ready = outline.as_ref().map_err(|error| anyhow!("{error:#}"))?;
    let given = owners.give(ready);
    lacks(
        given.is_err() && ready.apps.is_empty(),
        "add the apps it is for, as only one profile can have none",
    )?;
    Ok(given?)
}

/// The order in which entries get what they want, by their places: first those that `worked`,
/// and last those that already `waited` for it. Where it is known which were `inactive`, that
/// counts alone.
fn in_turn<'a, T>(
    all: &'a [T],
    inactive: &[Place],
    place: impl Fn(usize) -> Place,
    worked: impl Fn(&T) -> bool,
    waited: impl Fn(&T) -> bool,
) -> Vec<(usize, &'a T)> {
    let mut all: Vec<(usize, &T)> = all.iter().enumerate().collect();
    all.sort_by_cached_key(|&(at, one)| match inactive {
        [] if worked(one) => 0,
        [] if waited(one) => 2,
        [] => 1,
        _ => 2 * u8::from(inactive.contains(&place(at))),
    });
    all
}

/// Whether a profile is among what does not work.
fn is_aside(matters: &[Matter], profile: usize) -> bool {
    let place = Place::Profiles { at: profile };
    matters.iter().any(|matter| matter.place == place)
}

impl Parted {
    pub fn works(&self) -> &Config {
        &self.works
    }

    /// The places of what does not work, among everything.
    pub fn inactive(&self) -> &[Place] {
        &self.inactive
    }

    pub fn compile(&self) -> Result<Compiled> {
        self.works.compile_all()
    }

    pub fn pause(&mut self, paused: bool) {
        self.works.paused = paused;
    }

    /// Everything in its place again.
    pub fn whole(&self) -> Config {
        let mut whole = self.works.clone();
        let mut kept: Vec<&Kept> = self.unfinished.iter().chain(&self.aside).collect();
        // From the beginning of each list: see `Place`.
        kept.sort_by_key(|kept| kept.place);
        kept.into_iter().for_each(|kept| whole.put_back(kept));
        whole
    }

    /// Reads the settings file; `None` when there is none yet. What is wrong among those that
    /// are to work has it refused, as somebody wrote it by hand.
    pub fn read(path: &Path) -> Result<Option<Self>> {
        let Some(mut works) = store::load::<Config>(path)? else {
            return Ok(None);
        };
        // Not in the others, as those are what the user has not filled in yet.
        works.empty_macros_do_nothing();
        works.compile()?;
        let file: Value = store::load(path)?.unwrap_or_default();
        // One that a later version wrote may mean nothing to this one. It did nothing, and is
        // no reason to do without the rest.
        let read = |list: &str| -> Vec<Kept> {
            let all = file[list].as_array().into_iter().flatten();
            all.filter_map(|one| Kept::deserialize(one).ok()).collect()
        };
        let mut parted = Self {
            works,
            unfinished: read("unfinished"),
            aside: read("aside"),
            inactive: Vec::new(),
        };
        let whole = parted.whole();
        // Any of them may be fine by now. None was at work, so that none goes first.
        parted.works = parted.works.finished();
        Ok(Some(whole.part(&parted)))
    }

    /// Whether a profile worked for these windows.
    fn has_profile(&self, profile: &Profile) -> bool {
        let what = |p: &Profile| (p.name.clone(), p.apps.clone(), p.title_words.clone());
        let mut all = self.works.profiles.iter();
        all.any(|other| what(other) == what(profile))
    }

    fn has_hotkey(&self, profile: &str, binding: &Binding) -> bool {
        let mut all = self.works.profiles.iter().filter(|p| p.name == profile);
        all.any(|profile| profile.bindings.contains(binding))
    }

    fn keeps(&self, entry: &impl Serialize) -> bool {
        let entry = json!(entry);
        let mut all = self.unfinished.iter().chain(&self.aside);
        all.any(|kept| kept.entry == entry)
    }

    /// Whether a hotkey already waited, also in a profile that does not work itself.
    fn keeps_hotkey(&self, profile: &str, binding: &Binding) -> bool {
        let entry = json!(binding);
        let waits = |kept: &Kept| {
            let own = |&at: &usize| kept.entry["bindings"][at] == entry;
            kept.entry["name"] == profile && kept.inactive.iter().any(own)
        };
        self.keeps(binding) || self.aside.iter().any(waits)
    }
}

impl Config {
    /// What keeps each entry from working, for the place where the user edits it. Of two that
    /// clash it is the one that did not work `before`, or else the later one.
    pub fn matters(&self, before: &Parted) -> Vec<Matter> {
        self.judge(before, &[])
    }

    fn judge(&self, before: &Parted, inactive: &[Place]) -> Vec<Matter> {
        let mut found = Vec::new();
        let mut note = |place, verdict: Verdict| {
            let (unfinished, text) = match verdict {
                Ok(()) => return true,
                Err(Fault::Lacks(what)) => (true, what),
                // Everything around it says which entry it is.
                Err(Fault::Wrong(error)) => (false, error.root_cause().to_string()),
            };
            found.push(Matter {
                place,
                unfinished,
                text,
            });
            false
        };

        let outlines: Vec<Result<Ready>> = self.profiles.iter().map(Profile::outline).collect();
        let mut owners = Owners::default();
        let mut working = self.names();
        working.profiles.clear();
        let place = |at| Place::Profiles { at };
        let worked = |one: &Profile| before.has_profile(one);
        let waited = |one: &Profile| before.keeps(one);
        for (at, profile) in in_turn(&self.profiles, inactive, place, worked, waited) {
            let given = give_windows(&outlines[at], &mut owners);
            if note(place(at), given) {
                working.profiles.push(&profile.name);
            }
        }

        let mut judge = Judge {
            known: Known {
                macros: Default::default(),
                names: working,
            },
            names: self.names(),
            unread: HashSet::new(),
        };
        let place = |at| Place::Macros { at };
        let worked = |one: &Named| before.works.macros.contains(one);
        let waited = |one: &Named| before.keeps(one);
        for (at, named) in in_turn(&self.macros, inactive, place, worked, waited) {
            note(place(at), judge.learn(named));
        }
        for (profile, of) in self.profiles.iter().enumerate() {
            let mut taken = Taken::default();
            let place = |at| Place::Bindings { profile, at };
            let worked = |one: &Binding| before.has_hotkey(&of.name, one);
            let waited = |one: &Binding| before.keeps_hotkey(&of.name, one);
            for (at, binding) in in_turn(&of.bindings, inactive, place, worked, waited) {
                let verdict = judge.hotkey(binding).and_then(|(combo, bound)| {
                    if binding.enabled {
                        taken.add(binding, combo, bound)?;
                    }
                    Ok(())
                });
                note(place(at), verdict);
            }
        }
        let mut fine = Vec::new();
        let place = |at| Place::Snippets { at };
        let worked = |one: &Snippet| before.works.snippets.contains(one);
        let waited = |one: &Snippet| before.keeps(one);
        for (at, snippet) in in_turn(&self.snippets, inactive, place, worked, waited) {
            if note(place(at), judge.snippet(snippet, &fine)) {
                fine.push(snippet);
            }
        }
        for (at, rule) in self.rules.iter().enumerate() {
            note(Place::Rules { at }, judge.automation(rule));
        }
        found.sort_by_key(|matter| matter.place);
        found
    }

    /// Takes what works apart from the rest. See `matters` for `before`.
    pub fn part(&self, before: &Parted) -> Parted {
        self.part_by(&self.matters(before))
    }

    fn part_by(&self, matters: &[Matter]) -> Parted {
        let mut works = self.clone();
        let (mut unfinished, mut aside) = (Vec::new(), Vec::new());
        let gone = |profile| is_aside(matters, profile);
        let inactive: Vec<Place> = matters.iter().map(|matter| matter.place).collect();
        // Its hotkeys stay in a profile, and which of them wait is known once it works again.
        let waiting = |of| {
            let own = inactive.iter().filter_map(|place| match place {
                Place::Bindings { profile, at } if Place::Profiles { at: *profile } == of => {
                    Some(*at)
                }
                _ => None,
            });
            own.collect()
        };
        // From the end, so that the places of the others stay as they are. Profiles go first.
        for matter in matters.iter().rev() {
            let place = match matter.place {
                // It stays in its profile.
                Place::Bindings { profile, .. } if gone(profile) => continue,
                Place::Bindings { profile, at } => Place::Bindings {
                    profile: (0..profile).filter(|&other| !gone(other)).count(),
                    at,
                },
                place => place,
            };
            let inactive = waiting(place);
            let entry = works.take(place);
            // Other versions know no profiles that are unfinished.
            let list = match matter.unfinished && !matches!(place, Place::Profiles { .. }) {
                true => &mut unfinished,
                false => &mut aside,
            };
            let kept = Kept {
                place,
                entry,
                inactive,
            };
            list.insert(0, kept);
        }
        Parted {
            works,
            unfinished,
            aside,
            inactive,
        }
    }

    /// Everything but the entries that are unfinished.
    pub fn finished(&self) -> Self {
        let mut rest = self.clone();
        for matter in self.matters(&Parted::default()).into_iter().rev() {
            if matter.unfinished && !matches!(matter.place, Place::Profiles { .. }) {
                rest.take(matter.place);
            }
        }
        rest
    }

    fn take(&mut self, place: Place) -> Value {
        match place {
            Place::Macros { at } => json!(self.macros.remove(at)),
            Place::Bindings { profile, at } => json!(self.profiles[profile].bindings.remove(at)),
            Place::Snippets { at } => json!(self.snippets.remove(at)),
            Place::Rules { at } => json!(self.rules.remove(at)),
            Place::Profiles { at } => json!(self.profiles.remove(at)),
        }
    }

    fn put_back(&mut self, Kept { place, entry, .. }: &Kept) {
        match *place {
            Place::Macros { at } => insert(&mut self.macros, at, entry),
            Place::Bindings { profile, at } => {
                // Somebody may have edited the file.
                let last = self.profiles.len().saturating_sub(1);
                if let Some(profile) = self.profiles.get_mut(profile.min(last)) {
                    insert(&mut profile.bindings, at, entry);
                }
            }
            Place::Snippets { at } => insert(&mut self.snippets, at, entry),
            Place::Rules { at } => insert(&mut self.rules, at, entry),
            Place::Profiles { at } => insert(&mut self.profiles, at, entry),
        }
    }

    /// Before there was `nothing`, a macro without text was how to have a key do nothing. The
    /// UI does the same with older backups and profiles (`src/lib/profiles/older.ts`).
    fn empty_macros_do_nothing(&mut self) {
        let Self {
            profiles, macros, ..
        } = self;
        let is_empty = |name: &str| {
            let mut all = macros.iter();
            all.any(|one| one.name == name && one.text.is_empty())
        };
        for binding in profiles.iter_mut().flat_map(|of| &mut of.bindings) {
            let plays_nothing = match binding.action {
                Action::Macro => binding.value.is_empty(),
                Action::Play => is_empty(&binding.value),
                _ => false,
            };
            if plays_nothing {
                binding.action = Action::Nothing;
                binding.value.clear();
            }
        }
    }

    /// Refuses what would not be at work from now on. For what is saved at once, such as
    /// somebody's profile: nobody is about to see to it. What was not before may stay.
    pub fn check_added(&self, before: &Parted) -> Result<()> {
        let matters = self.matters(before);
        for Matter { place, text, .. } in &matters {
            // One in a profile that does not work is part of that.
            let along =
                matches!(place, Place::Bindings { profile, .. } if is_aside(&matters, *profile));
            let is_known = along || before.keeps(&self.clone().take(*place));
            ensure!(is_known, "{}{text}", self.whose(*place));
        }
        Ok(())
    }

    /// The beginning of a message about an entry, as `compile` has it.
    fn whose(&self, place: Place) -> String {
        match place {
            Place::Macros { at } => format!("macro \"{}\": ", self.macros[at].name),
            Place::Bindings { profile, at } => {
                let profile = &self.profiles[profile];
                let keys = &profile.bindings[at].trigger;
                format!("profile \"{}\": binding \"{keys}\": ", profile.name)
            }
            Place::Snippets { at } => format!("text shortcut \"{}\": ", self.snippets[at].typed),
            Place::Rules { at } => format!("automation \"{}\": ", self.rules[at].trigger),
            Place::Profiles { at } => format!("profile \"{}\": ", self.profiles[at].name),
        }
    }
}

fn insert<T: DeserializeOwned>(list: &mut Vec<T>, at: usize, entry: &Value) {
    if let Ok(entry) = T::deserialize(entry) {
        list.insert(at.min(list.len()), entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Press, Step};
    use crate::keys::Key;
    use crate::profiles::{Bound, Front, NOTHING, parse_trigger};

    /// Every list has entries that work, some that are only begun, and none that is wrong.
    const BEGUN: &str = r#"{
        "profiles": [
            { "name": "Default", "bindings": [
                { "trigger": "", "action": "open", "value": "" },
                { "trigger": "F1", "action": "play", "value": "Greet" },
                { "trigger": "F1", "action": "run", "value": " " },
                { "trigger": "Ctrl+", "action": "remap", "value": "ESC", "enabled": false }
            ] },
            { "name": "Code", "apps": ["code"], "bindings": [
                { "trigger": "F2", "action": "play", "value": "Gone" }
            ] }
        ],
        "macros": [
            { "name": " ", "text": "a" },
            { "name": "Greet", "text": "hi" },
            { "name": "Empty", "text": "" }
        ],
        "snippets": [
            { "typed": "", "text": "me@example.com" },
            { "typed": ";hi", "text": "Hello" },
            { "typed": ";h", "text": "" }
        ],
        "rules": [
            { "trigger": { "on": "appFront", "app": " " }, "action": "run", "value": "calc" },
            { "trigger": { "on": "locked" }, "action": "volume", "value": "mute on" },
            { "trigger": { "on": "time", "at": "09:00", "days": [] }, "action": "open", "value": "a" }
        ]
    }"#;

    fn config(text: &str) -> Config {
        serde_json::from_str(text).unwrap()
    }

    /// What is said about each entry of a config, and whether that is all it lacks.
    fn said(config: &Config) -> Vec<(bool, String)> {
        let all = config.matters(&Parted::default()).into_iter();
        all.map(|matter| (matter.unfinished, matter.text)).collect()
    }

    /// As it is saved for the first time.
    fn parted(config: &Config) -> Parted {
        config.part(&Parted::default())
    }

    fn triggers(of: &Profile) -> Vec<&str> {
        of.bindings.iter().map(|b| b.trigger.as_str()).collect()
    }

    fn of_binding(trigger: &str, action: &str, value: &str) -> Option<(bool, String)> {
        let binding = json!({ "trigger": trigger, "action": action, "value": value });
        let macros = json!([{ "name": "Empty", "text": "" }, { "name": "Wrong", "text": "{x" }]);
        let config =
            json!({ "profiles": [{ "name": "A", "bindings": [binding] }], "macros": macros });
        let found = config_matters(&config);
        // The wrong macro comes first.
        found.into_iter().nth(1)
    }

    fn config_matters(json: &Value) -> Vec<(bool, String)> {
        said(&serde_json::from_value(json.clone()).unwrap())
    }

    #[test]
    fn says_what_is_missing() {
        let lacks = |action, value| match of_binding("F1", action, value) {
            Some((true, what)) => what,
            other => panic!("{action} {value:?}: {other:?}"),
        };
        for trigger in ["", " ", "Ctrl+", "CAPS + "] {
            let no_keys = Some((true, "it has no keys yet".to_owned()));
            assert_eq!(of_binding(trigger, "run", ""), no_keys, "{trigger:?}");
        }
        assert_eq!(lacks("remap", " "), "choose the key it acts as");
        assert_eq!(lacks("macro", ""), "say what it types");
        assert_eq!(lacks("run", " "), "the command is empty");
        assert_eq!(lacks("open", ""), "choose the program to open");
        assert_eq!(lacks("output", ""), "choose where sound should play");
        assert_eq!(lacks("language", ""), "choose a keyboard layout");
        assert_eq!(lacks("play", ""), "choose the macro to play");
        assert_eq!(lacks("play", "Hi"), "there is no macro called \"Hi\"");
        assert_eq!(lacks("play", "Empty"), "the macro \"Empty\" is empty");
        assert_eq!(lacks("profile", "B"), "there is no profile called \"B\"");
        let gone = "there is no lighting scene called \"Red on\"";
        assert_eq!(lacks("scene", "Red on"), gone);
        for level in ["", "+", "-", "app ", "app +"] {
            assert_eq!(lacks("volume", level), "say how loud");
        }
        for level in ["", "+", "- %"] {
            assert_eq!(lacks("brightness", level), "say how bright");
        }
        for (action, value) in [
            ("nothing", ""),
            ("overlay", ""),
            ("macro", " "),
            ("volume", "app +5"),
            ("brightness", "-10"),
            ("profile", "none"),
        ] {
            assert_eq!(of_binding("F1", action, value), None, "{action}");
        }
    }

    #[test]
    fn says_what_is_wrong() {
        let wrong = |trigger, action, value| match of_binding(trigger, action, value) {
            Some((false, what)) => what,
            other => panic!("{trigger} {action} {value:?}: {other:?}"),
        };
        let unknown = "unknown key \"nope\" in \"Ctrl+nope\"";
        assert_eq!(wrong("Ctrl+nope", "remap", "ESC"), unknown);
        assert_eq!(wrong("F1", "remap", "nope"), "unknown key \"nope\"");
        assert_eq!(
            wrong("F1", "play", "Wrong"),
            "the macro \"Wrong\" is not active"
        );
        assert!(wrong("F1", "volume", "loud").starts_with("the volume can be"));
        assert!(wrong("F1", "macro", "{do scene Red}").contains("called \"Red\""));

        let found = config_matters(&json!({
            "macros": [
                { "name": "Hi", "text": "a" },
                { "name": "Hi", "text": "b" }
            ],
            "snippets": [
                { "typed": ";mail", "text": "a" },
                { "typed": ";", "text": "a" },
                { "typed": ";MAILS", "text": "a" },
                { "typed": ";mail", "text": "a", "enabled": false }
            ],
            "rules": [
                { "trigger": { "on": "time", "at": "25:00" }, "action": "open", "value": "a" },
                { "trigger": { "on": "locked" }, "action": "volume", "value": "mute" }
            ]
        }));
        let beginnings = [
            "two macros are called \"Hi\"",
            "text shortcut \";\": use 2 to 32",
            "text shortcut \";mails\" cannot be typed, because \";mail\" comes first",
            "\"25:00\" is not a time",
            "say which way to turn it",
        ];
        assert_eq!(found.len(), beginnings.len(), "{found:?}");
        for ((unfinished, text), beginning) in found.iter().zip(beginnings) {
            assert!(!unfinished && text.starts_with(beginning), "{text}");
        }
    }

    #[test]
    fn finds_every_entry_that_is_only_begun() {
        let matters = config(BEGUN).matters(&Parted::default());
        assert!(matters.iter().all(|matter| matter.unfinished));
        let places: Vec<Place> = matters.iter().map(|matter| matter.place).collect();
        let hotkey = |profile, at| Place::Bindings { profile, at };
        assert_eq!(
            places,
            [
                Place::Macros { at: 0 },
                hotkey(0, 0),
                hotkey(0, 2),
                hotkey(0, 3),
                hotkey(1, 0),
                Place::Snippets { at: 0 },
                Place::Snippets { at: 2 },
                Place::Rules { at: 0 },
                Place::Rules { at: 2 },
            ]
        );
        assert_eq!(
            json!(matters[1]),
            json!({ "list": "bindings", "profile": 0, "at": 0, "unfinished": true,
                "text": "it has no keys yet" })
        );
    }

    #[test]
    fn has_the_others_work_without_them() {
        let config = config(BEGUN);
        let compiled = config.compile().unwrap();
        let bound = |keys| {
            let combo = parse_trigger(keys).unwrap();
            let front = Front {
                app: Some("code".into()),
                ..Front::default()
            };
            compiled
                .binding(&front, combo)
                .and_then(|on| on.press.clone())
        };
        // The keys of the unfinished one are used twice, which matters once it is finished.
        let greets = Bound::Macro(vec![Step::Text("hi".into())]);
        assert_eq!(bound("F1"), Some(greets));
        assert_eq!(bound("F2"), None, "the key is an ordinary one");
        assert!(!compiled.snippets.is_empty());
        let needs = compiled.rules.needs();
        assert!(!needs.app && !needs.clock, "nothing half typed runs");
        // A script is not held up either, and cannot get at them.
        let greet = config.steps(Action::Play, "Greet").unwrap();
        assert_eq!(greet, [Step::Text("hi".into())]);
        assert!(config.steps(Action::Play, " ").is_err());
        assert!(config.steps(Action::Open, "").is_err());
    }

    #[test]
    fn begins_to_work_once_what_it_names_is_back() {
        let mut config = config(BEGUN);
        config.macros[2].name = "Gone".into();
        config.macros[2].text = "{KC_A}".into();
        let compiled = config.compile().unwrap();
        let front = Front {
            app: Some("code".into()),
            ..Front::default()
        };
        let a = Key::parse("A").unwrap();
        let taps = [Press::Down, Press::Up].map(|press| Step::Key(a, press));
        let gestures = compiled.binding(&front, parse_trigger("F2").unwrap());
        let press = gestures.unwrap().press.clone();
        assert_eq!(press, Some(Bound::Macro(taps.to_vec())));
    }

    #[test]
    fn still_refuses_what_is_wrong() {
        let mut config = config(BEGUN);
        config.profiles[0].bindings[1].trigger = "nope".into();
        let error = format!("{:#}", config.compile().unwrap_err());
        assert_eq!(
            error,
            "profile \"Default\": unknown key \"nope\" in \"nope\""
        );
    }

    #[test]
    fn an_older_version_can_use_the_file() {
        let config = config(BEGUN);
        let file = json!(parted(&config));
        // It reads what it knows, and refuses the whole file when anything there is amiss.
        let older: Config = serde_json::from_value(file.clone()).unwrap();
        assert!(older.compile_all().is_ok());
        assert_eq!(older.profiles[0].bindings.len(), 1);
        assert_eq!(file["unfinished"].as_array().unwrap().len(), 9);

        let whole = json!(parted(&config.finished()));
        assert!(whole.get("unfinished").is_none(), "as it always was");
    }

    #[test]
    fn keeps_them_in_their_places() {
        let dir = std::env::temp_dir().join(format!("rust-via-places-{}", std::process::id()));
        let path = dir.join("profiles.json");
        let read = || Parted::read(&path).unwrap().unwrap().whole();
        assert!(Parted::read(&path).unwrap().is_none());
        let begun = config(BEGUN);
        store::save(&path, &parted(&begun)).unwrap();
        assert_eq!(read(), begun);
        // Somebody wrote them among the others by hand.
        store::save(&path, &begun).unwrap();
        assert_eq!(read(), begun);

        // Edited by hand, or by a later version.
        let mut file = json!(parted(&begun));
        file["profiles"] = json!([{ "name": "Default" }]);
        file["unfinished"][1]["entry"]["action"] = json!("dance");
        file["unfinished"][2]["list"] = json!("dances");
        store::save(&path, &file).unwrap();
        assert_eq!(triggers(&read().profiles[0]), ["F2", "Ctrl+"]);
        file["unfinished"] = json!("?");
        store::save(&path, &file).unwrap();
        assert!(read().profiles[0].bindings.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn leaves_keys_switched_off_that_an_older_version_switched_off() {
        let dir = std::env::temp_dir().join(format!("rust-via-older-{}", std::process::id()));
        let path = dir.join("profiles.json");
        let older = json!({
            "profiles": [
                { "name": "Default", "bindings": [
                    { "trigger": "CAPS", "when": "hold", "action": "remap", "value": "LCTL" },
                    { "trigger": "CAPS", "when": "tap", "action": "macro", "value": "" },
                    { "trigger": "F1", "action": "run", "value": "calc" },
                    { "trigger": "F2", "action": "play", "value": "Gone" }
                ] },
                { "name": "Game", "apps": ["game"], "bindings": [
                    { "trigger": "F1", "action": "play", "value": "Empty" }
                ] }
            ],
            "macros": [{ "name": "Empty", "text": "" }]
        });
        store::save(&path, &older).unwrap();
        let read = || Parted::read(&path).unwrap().unwrap();
        let compiled = read().compile().unwrap();
        let mut config = read().whole();
        let front = Front {
            app: Some("game".into()),
            ..Front::default()
        };
        let bound = |keys| compiled.binding(&front, parse_trigger(keys).unwrap());
        assert_eq!(bound("CAPS").unwrap().tap, Some(NOTHING));
        // It still stands in for the one in the default profile.
        assert_eq!(bound("F1").unwrap().press, Some(NOTHING));
        assert_eq!(said(&config).len(), 1, "one whose macro is gone is no such");

        // From now on, one without text is one that the user has not filled in yet.
        let begun = [("F3", "macro", ""), ("F4", "play", "Empty")].map(|(trigger, action, value)| {
            json!({ "trigger": trigger, "action": action, "value": value })
        });
        let begun = begun.map(|entry| serde_json::from_value(entry).unwrap());
        config.profiles[0].bindings.extend(begun);
        store::save(&path, &parted(&config)).unwrap();
        let again = read().whole();
        assert_eq!(again, config);
        assert_eq!(said(&again).len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_to_add_what_nobody_will_finish() {
        let before = config(BEGUN);
        let refused = |change: &dyn Fn(&mut Config)| {
            let mut after = before.clone();
            change(&mut after);
            let checked = after.check_added(&parted(&before));
            checked.map_err(|error| error.to_string())
        };
        // Those there were may stay, also in another place.
        let reversed = |config: &mut Config| config.profiles[0].bindings.reverse();
        assert_eq!(refused(&reversed), Ok(()));
        let theirs = r#"{ "profiles": [{ "name": "Theirs", "apps": ["x"], "bindings":
            [{ "trigger": "F5", "action": "open", "value": "" }] }] }"#;
        let import = |after: &mut Config| after.profiles.extend(config(theirs).profiles);
        assert_eq!(
            refused(&import).unwrap_err(),
            "profile \"Theirs\": binding \"F5\": choose the program to open"
        );
        // A hotkey that worked would be left without its macro.
        let error = refused(&|config| config.macros[1].name = "Hi".into()).unwrap_err();
        let gone = "profile \"Default\": binding \"F1\": there is no macro called \"Greet\"";
        assert_eq!(error, gone);
        // What is wrong is no better.
        let twice = |config: &mut Config| {
            let mut another = config.profiles[0].bindings[1].clone();
            another.action = Action::Nothing;
            config.profiles[0].bindings.push(another);
        };
        let error = refused(&twice).unwrap_err();
        assert_eq!(
            error,
            "profile \"Default\": binding \"F1\": \"F1\" is bound twice"
        );
        let second = |config: &mut Config| {
            let none = Profile::default();
            config.profiles.push(none);
        };
        assert!(refused(&second).unwrap_err().contains("add the apps"));
    }

    /// Every list has an entry that works and some that are wrong, and so have the profiles.
    const WRONG: &str = r#"{
        "profiles": [
            { "name": "Default", "bindings": [
                { "trigger": "F1", "action": "run", "value": "calc" },
                { "trigger": "f1", "action": "run", "value": "notepad" },
                { "trigger": "Ctrl+nope", "action": "run", "value": "calc" },
                { "trigger": "F2", "action": "play", "value": "Broken" },
                { "trigger": "F3", "action": "profile", "value": "New" },
                { "trigger": "", "action": "run", "value": "calc" }
            ] },
            { "name": "New", "bindings": [
                { "trigger": "", "action": "run", "value": "calc" },
                { "trigger": "F1", "action": "run", "value": "calc" }
            ] },
            { "name": "Code", "apps": ["code", "vim"], "bindings": [
                { "trigger": "nope", "action": "run", "value": "calc" },
                { "trigger": "F5", "action": "play", "value": "Greet" }
            ] },
            { "name": "Rival", "apps": ["gimp", "Code.exe"] },
            { "name": "Lost", "titleWords": ["Mail"] }
        ],
        "macros": [
            { "name": "Broken", "text": "{x" },
            { "name": "Greet", "text": "hi" },
            { "name": "Greet", "text": "{KC_A}" },
            { "name": "Calls", "text": "{do profile New}" }
        ],
        "snippets": [
            { "typed": ";mail", "text": "me@example.com" },
            { "typed": ";mai", "text": "Hello" },
            { "typed": ";ok", "text": "{do scene Gone}" }
        ],
        "rules": [
            { "trigger": { "on": "locked" }, "action": "volume", "value": "mute on" },
            { "trigger": { "on": "locked" }, "action": "volume", "value": "mute" },
            { "trigger": { "on": "unlocked" }, "action": "play", "value": "Calls" }
        ]
    }"#;

    #[test]
    fn has_the_others_work_without_what_is_wrong() {
        let config = config(WRONG);
        assert!(config.compile().is_err(), "in a file, it is refused");
        let parted = parted(&config);
        let works = parted.works();
        assert!(parted.compile().is_ok());
        let names: Vec<&str> = works.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Default", "Code"]);
        assert_eq!(triggers(&works.profiles[0]), ["F1"]);
        assert_eq!(triggers(&works.profiles[1]), ["F5"]);
        assert_eq!(
            (works.macros.len(), works.macros[0].text.as_str()),
            (1, "hi")
        );
        assert_eq!((works.snippets.len(), works.rules.len()), (1, 1));
        assert!(works.steps(Action::Play, "Greet").is_ok(), "for a script");
        assert_eq!(parted.whole(), config);

        let said = |list: &str| -> Vec<String> {
            let all = config.matters(&Parted::default()).into_iter();
            let own = all.filter(|matter| json!(matter.place)["list"] == *list);
            own.map(|matter| matter.text).collect()
        };
        assert_eq!(
            said("bindings")[..4],
            [
                "\"f1\" is bound twice",
                "unknown key \"nope\" in \"Ctrl+nope\"",
                "the macro \"Broken\" is not active",
                "it needs a profile that is not active",
            ]
        );
        assert_eq!(
            said("profiles"),
            [
                "add the apps it is for, as only one profile can have none",
                "\"code\" is in both \"Code\" and \"Rival\"",
                "words for the title of a window need an app; add the one they are for",
            ]
        );
        assert_eq!(said("macros")[2], "it needs a profile that is not active");
        assert_eq!(said("rules")[1], "the macro \"Calls\" is not active");
    }

    #[test]
    fn keeps_what_is_wrong_in_its_place() {
        let dir = std::env::temp_dir().join(format!("rust-via-wrong-{}", std::process::id()));
        let path = dir.join("profiles.json");
        let all = parted(&config(WRONG));
        store::save(&path, &all).unwrap();
        assert_eq!(Parted::read(&path).unwrap().unwrap(), all);

        let file = json!(all);
        let older: Config = serde_json::from_value(file.clone()).unwrap();
        assert!(older.compile_all().is_ok());
        // One that knows what is unfinished, and nothing else, puts only that back.
        let begun = file["unfinished"].as_array().unwrap();
        assert_eq!(begun.len(), 1);
        assert_eq!(begun[0]["profile"], 0);

        // By hand, the same is refused among the others, and told as clearly as ever.
        store::save(&path, &config(WRONG)).unwrap();
        assert!(Parted::read(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn has_what_was_there_first_go_on_working() {
        let mut config = config(
            r#"{ "profiles": [
                { "name": "Code", "apps": ["code"], "bindings": [
                    { "trigger": "F1", "action": "run", "value": "a" },
                    { "trigger": "F2", "action": "run", "value": "b" }
                ] },
                { "name": "All" }
            ], "snippets": [{ "typed": ";a", "text": "1" }, { "typed": ";b", "text": "2" }] }"#,
        );
        let at_work = |parted: &Parted| -> Vec<String> {
            let all = parted.works().profiles[0].bindings.iter();
            all.map(|binding| binding.value.clone()).collect()
        };
        let before = parted(&config);
        // The first in the list is the one that is edited.
        config.profiles[0].bindings[0].trigger = "F2".into();
        config.snippets[0].typed = ";B".into();
        let clash = config.part(&before);
        assert_eq!(at_work(&clash), ["b"]);
        assert_eq!(clash.works().snippets[0].text, "2");

        // It stays so after another start, and while either of them is edited.
        let dir = std::env::temp_dir().join(format!("rust-via-clash-{}", std::process::id()));
        let path = dir.join("profiles.json");
        store::save(&path, &clash).unwrap();
        let clash = Parted::read(&path).unwrap().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(at_work(&clash), ["b"]);
        config.profiles[0].bindings[1].value = "c".into();
        let edited = config.part(&clash);
        assert_eq!(at_work(&edited), ["c"]);
        config.profiles[0].bindings[0].value = "d".into();
        assert_eq!(at_work(&config.part(&edited)), ["c"]);
        // Once that is off, the other has the keys, and keeps them.
        config.profiles[0].bindings[1].enabled = false;
        let other = config.part(&edited);
        assert_eq!(at_work(&other), ["d", "c"]);
        config.profiles[0].bindings[1].enabled = true;
        assert_eq!(at_work(&config.part(&other)), ["d"]);

        // So do the windows of profiles.
        let before = config.part(&other);
        config.profiles[0].apps.clear();
        let names = |parted: Parted| {
            let all = parted.works().profiles.iter();
            all.map(|profile| profile.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(config.part(&before)), ["All"]);
        assert_eq!(names(parted(&config)), ["Code"], "nobody knows better");
    }

    /// Two hotkeys on one key, two profiles for one app, and so on, the later ones first at work.
    fn rivals() -> (Config, Parted) {
        let config = config(
            r#"{ "profiles": [
                { "name": "Late", "apps": ["code"], "bindings": [
                    { "trigger": "F2", "action": "run", "value": "late" }
                ] },
                { "name": "Code", "apps": ["code"], "bindings": [
                    { "trigger": "F1", "action": "run", "value": "b" },
                    { "trigger": "F1", "action": "run", "value": "a" }
                ] }
            ],
            "macros": [{ "name": "Hi", "text": "b" }, { "name": "Hi", "text": "a" }],
            "snippets": [{ "typed": ";x", "text": "b" }, { "typed": ";x", "text": "a" }] }"#,
        );
        let mut first = config.clone();
        first.profiles.remove(0);
        first.profiles[0].bindings.remove(0);
        first.macros.remove(0);
        first.snippets.remove(0);
        let parted = config.part(&parted(&first));
        (config, parted)
    }

    /// What is at work of each list.
    fn at_work(parted: &Parted) -> Vec<String> {
        let works = parted.works();
        let profiles = works.profiles.iter();
        let hotkeys = profiles.flat_map(|profile| {
            let own = profile.bindings.iter().map(|binding| &binding.value);
            [&profile.name].into_iter().chain(own)
        });
        let macros = works.macros.iter().map(|named| &named.text);
        let snippets = works.snippets.iter().map(|snippet| &snippet.text);
        hotkeys.chain(macros).chain(snippets).cloned().collect()
    }

    #[test]
    fn has_the_same_ones_at_work_after_going_back() {
        let (config, before) = rivals();
        assert_eq!(at_work(&before), ["Code", "a", "a", "a"]);
        let step = Whole {
            config: config.clone(),
            inactive: before.inactive().to_vec(),
        };
        let places = json!(step)["inactive"].clone();
        assert_eq!(places.as_array().unwrap().len(), 4);
        assert_eq!(
            places[1],
            json!({ "list": "bindings", "profile": 1, "at": 0 })
        );
        // As the UI and a backup have it.
        let step: Whole = serde_json::from_value(json!(step)).unwrap();

        // The others take their places, whether those are deleted or only changed.
        let mut deleted = config.clone();
        deleted.profiles.remove(1);
        deleted.macros.remove(1);
        deleted.snippets.remove(1);
        let deleted = deleted.part(&before);
        assert_eq!(at_work(&deleted), ["Late", "late", "b", "b"]);
        let mut changed = config.clone();
        changed.profiles[1].bindings[1].enabled = false;
        changed.profiles[0].apps = vec!["vim".into()];
        let changed = changed.part(&before);
        assert_eq!(at_work(&changed)[..4], ["Late", "late", "Code", "b"]);

        for other in [deleted, changed, Parted::default()] {
            let back = step.part(&other);
            assert_eq!(back, before);
            assert_eq!(step.matters(&other), config.matters(&before));
        }
        // An older backup does not say, and then it is the first in the list.
        let older = Whole::from(config).part(&Parted::default());
        assert_eq!(at_work(&older), ["Late", "late", "b", "b"]);
    }

    #[test]
    fn remembers_which_hotkey_worked_in_a_profile_that_does_not() {
        let (mut config, before) = rivals();
        config.profiles[1].apps = vec!["vim".into()];
        let works = config.part(&before);
        assert_eq!(at_work(&works)[..4], ["Late", "late", "Code", "a"]);
        config.profiles[1].apps = vec!["code".into()];
        let aside = config.part(&works);
        assert_eq!(at_work(&aside)[..2], ["Late", "late"]);

        let dir = std::env::temp_dir().join(format!("rust-via-inner-{}", std::process::id()));
        let path = dir.join("profiles.json");
        store::save(&path, &aside).unwrap();
        let read = Parted::read(&path).unwrap().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(read, aside);
        config.profiles[1].apps = vec!["vim".into()];
        assert_eq!(at_work(&config.part(&read))[2..4], ["Code", "a"]);
    }

    #[test]
    fn finds_what_gets_in_the_way_whichever_comes_first() {
        let with = |bindings: &[(&str, &str)]| {
            let all = bindings.iter().map(|(trigger, when)| {
                json!({ "trigger": trigger, "when": when, "action": "run", "value": "a" })
            });
            let all: Vec<Value> = all.collect();
            config_matters(&json!({ "profiles": [{ "name": "A", "bindings": all }] }))
        };
        for pair in [
            [("CAPS", "press"), ("CAPS+T", "press")],
            [("F1", "press"), ("F1", "hold")],
            [("F1", "tap"), ("F1", "tap")],
        ] {
            let [one, other] = pair;
            assert_eq!(with(&[one, other]).len(), 1, "{pair:?}");
            assert_eq!(with(&[other, one]), with(&[one, other]), "{pair:?}");
        }
        assert_eq!(with(&[("CAPS", "tap"), ("CAPS+T", "press")]), []);
        assert_eq!(with(&[("F1", "tap"), ("F1", "hold")]), []);
    }
}
