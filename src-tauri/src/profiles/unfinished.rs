//! What the user has only begun, such as a hotkey without keys. It is kept, does nothing, and
//! holds up nothing else. What counts as that is decided here and nowhere else: the UI asks
//! while the user edits, and what this leaves out never gets to the engine.

use std::path::Path;
use std::slice;

use anyhow::{Error, Result, anyhow, ensure};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Binding, Config, Known, Named, app_id};
use crate::actions::Action;
use crate::engine::Step;
use crate::rules::{Rule, Rules, Trigger};
use crate::snippets::{Snippet, Snippets};
use crate::{macros, store};

/// Where an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "list", rename_all = "lowercase")]
pub enum Place {
    Bindings { profile: usize, at: usize },
    Macros { at: usize },
    Snippets { at: usize },
    Rules { at: usize },
}

/// What is the matter with an entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Matter {
    #[serde(flatten)]
    pub place: Place,
    /// It lacks something. Otherwise it is wrong, and nothing is saved until that is put right.
    pub unfinished: bool,
    pub text: String,
}

/// An unfinished entry in the file, apart from the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    place: Place,
    entry: Value,
}

/// The settings file. A version from before this would refuse it whole for a hotkey without
/// keys among the others. It does not know `unfinished`, and leaves that alone.
#[derive(Debug, Serialize)]
pub struct Written {
    #[serde(flatten)]
    config: Config,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unfinished: Vec<Kept>,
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

type Verdict = Result<(), Fault>;

fn lacks(does: bool, what: &str) -> Verdict {
    match does {
        true => Err(Fault::Lacks(what.into())),
        false => Ok(()),
    }
}

impl<'a> Known<'a> {
    fn hotkey(&self, binding: &Binding) -> Verdict {
        let key = binding.trigger.rsplit('+').next().unwrap_or_default();
        lacks(key.trim().is_empty(), "it has no keys yet")?;
        self.has_all(binding.action, &binding.value)?;
        self.binding(binding)?;
        Ok(())
    }

    fn automation(&self, rule: &Rule) -> Verdict {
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
        self.has_all(rule.action, &rule.value)?;
        Rules::compile(slice::from_ref(rule), |action, value| {
            self.steps(action, value)
        })?;
        Ok(())
    }

    /// `before` are those it could be mixed up with.
    fn snippet(&self, snippet: &Snippet, before: &[&Snippet]) -> Verdict {
        lacks(snippet.typed.trim().is_empty(), "say what you type for it")?;
        lacks(snippet.text.is_empty(), "say what takes its place")?;
        Snippets::compile(slice::from_ref(snippet), &self.names)?;
        Ok(snippet.fits(before)?)
    }

    /// Checks a macro, and has the entries after it know it. One that is wrong counts as there,
    /// so that whatever plays it is not at fault, too.
    fn learn(&mut self, Named { name, text }: &'a Named) -> Verdict {
        lacks(name.trim().is_empty(), "it has no name yet")?;
        let steps = macros::parse(text, &self.names);
        let there = match &steps {
            Ok(steps) => steps.clone(),
            Err(_) => vec![Step::Text(text.clone())],
        };
        if self.macros.insert(name, there).is_some() {
            Err(anyhow!("two macros are called \"{name}\""))?;
        }
        steps?;
        Ok(())
    }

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

impl Config {
    /// What is the matter with each entry, for the place where the user edits it. Keys that are
    /// used twice are no matter of a single one: `compile` refuses them, and the list of
    /// hotkeys marks both.
    pub fn matters(&self) -> Vec<Matter> {
        let mut found = Vec::new();
        let mut note = |place, verdict: Verdict| {
            let (unfinished, text) = match verdict {
                Ok(()) => return,
                Err(Fault::Lacks(what)) => (true, what),
                // Everything around it says which entry it is.
                Err(Fault::Wrong(error)) => (false, error.root_cause().to_string()),
            };
            found.push(Matter {
                place,
                unfinished,
                text,
            });
        };
        let mut known = Known {
            macros: Default::default(),
            names: self.names(),
        };
        for (at, named) in self.macros.iter().enumerate() {
            note(Place::Macros { at }, known.learn(named));
        }
        for (profile, of) in self.profiles.iter().enumerate() {
            for (at, binding) in of.bindings.iter().enumerate() {
                note(Place::Bindings { profile, at }, known.hotkey(binding));
            }
        }
        let mut fine = Vec::new();
        for (at, snippet) in self.snippets.iter().enumerate() {
            let verdict = known.snippet(snippet, &fine);
            fine.extend(verdict.is_ok().then_some(snippet));
            note(Place::Snippets { at }, verdict);
        }
        for (at, rule) in self.rules.iter().enumerate() {
            note(Place::Rules { at }, known.automation(rule));
        }
        found
    }

    /// Everything but what is unfinished.
    pub fn finished(&self) -> Self {
        self.apart().0
    }

    fn unfinished(&self) -> Vec<Matter> {
        let all = self.matters().into_iter();
        all.filter(|matter| matter.unfinished).collect()
    }

    fn apart(&self) -> (Self, Vec<Kept>) {
        let mut rest = self.clone();
        // From the end, so that the places of the others stay as they are.
        let places = self.unfinished().into_iter().rev();
        let mut kept: Vec<Kept> = places.map(|matter| rest.take(matter.place)).collect();
        kept.reverse();
        (rest, kept)
    }

    fn take(&mut self, place: Place) -> Kept {
        let entry = match place {
            Place::Bindings { profile, at } => json!(self.profiles[profile].bindings.remove(at)),
            Place::Macros { at } => json!(self.macros.remove(at)),
            Place::Snippets { at } => json!(self.snippets.remove(at)),
            Place::Rules { at } => json!(self.rules.remove(at)),
        };
        Kept { place, entry }
    }

    fn put_back(&mut self, Kept { place, entry }: Kept) {
        match place {
            Place::Bindings { profile, at } => {
                // Somebody may have edited the file.
                let last = self.profiles.len().saturating_sub(1);
                if let Some(profile) = self.profiles.get_mut(profile.min(last)) {
                    insert(&mut profile.bindings, at, entry);
                }
            }
            Place::Macros { at } => insert(&mut self.macros, at, entry),
            Place::Snippets { at } => insert(&mut self.snippets, at, entry),
            Place::Rules { at } => insert(&mut self.rules, at, entry),
        }
    }

    /// What goes into the settings file.
    pub fn written(&self) -> Written {
        let (config, unfinished) = self.apart();
        Written { config, unfinished }
    }

    /// Reads the settings file; `None` when there is none yet.
    pub fn read(path: &Path) -> Result<Option<Self>> {
        let Some(mut config) = store::load::<Self>(path)? else {
            return Ok(None);
        };
        // Among the others, as those the user has not filled in yet are kept apart.
        config.empty_macros_do_nothing();
        let file: Value = store::load(path)?.unwrap_or_default();
        for entry in file["unfinished"].as_array().into_iter().flatten() {
            // One that a later version wrote may mean nothing to this one. It did nothing, and
            // is no reason to do without the rest.
            if let Ok(kept) = Kept::deserialize(entry) {
                config.put_back(kept);
            }
        }
        Ok(Some(config))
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

    /// Refuses what would be unfinished from now on. For what is saved at once, such as
    /// somebody's profile: nobody is about to finish it. What was unfinished before may stay.
    pub fn check_added(&self, before: &Self) -> Result<()> {
        let known = before.apart().1;
        for (matter, kept) in self.unfinished().iter().zip(self.apart().1) {
            let is_known = known.iter().any(|other| other.entry == kept.entry);
            ensure!(is_known, "{}{}", self.whose(matter.place), matter.text);
        }
        Ok(())
    }

    /// The beginning of a message about an entry, as `compile` has it.
    fn whose(&self, place: Place) -> String {
        match place {
            Place::Bindings { profile, at } => {
                let profile = &self.profiles[profile];
                let keys = &profile.bindings[at].trigger;
                format!("profile \"{}\": binding \"{keys}\": ", profile.name)
            }
            Place::Macros { at } => format!("macro \"{}\": ", self.macros[at].name),
            Place::Snippets { at } => format!("text shortcut \"{}\": ", self.snippets[at].typed),
            Place::Rules { at } => format!("automation \"{}\": ", self.rules[at].trigger),
        }
    }
}

fn insert<T: DeserializeOwned>(list: &mut Vec<T>, at: usize, entry: Value) {
    if let Ok(entry) = serde_json::from_value(entry) {
        list.insert(at.min(list.len()), entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Press;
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
        let all = config.matters().into_iter();
        all.map(|matter| (matter.unfinished, matter.text)).collect()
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
            ("play", "Wrong"),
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
        let matters = config(BEGUN).matters();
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
        let file = json!(config.written());
        // It reads what it knows, and refuses the whole file when anything there is amiss.
        let older: Config = serde_json::from_value(file.clone()).unwrap();
        assert!(older.compile_all().is_ok());
        assert_eq!(older.profiles[0].bindings.len(), 1);
        assert_eq!(file["unfinished"].as_array().unwrap().len(), 9);

        let whole = json!(config.finished().written());
        assert!(whole.get("unfinished").is_none(), "as it always was");
    }

    #[test]
    fn keeps_them_in_their_places() {
        let dir = std::env::temp_dir().join(format!("rust-via-places-{}", std::process::id()));
        let path = dir.join("profiles.json");
        let read = || Config::read(&path).unwrap().unwrap();
        assert!(Config::read(&path).unwrap().is_none());
        let begun = config(BEGUN);
        store::save(&path, &begun.written()).unwrap();
        assert_eq!(read(), begun);
        // Somebody wrote them among the others by hand.
        store::save(&path, &begun).unwrap();
        assert_eq!(read(), begun);

        // Edited by hand, or by a later version.
        let mut file = json!(begun.written());
        file["profiles"] = json!([{ "name": "Default" }]);
        file["unfinished"][1]["entry"]["action"] = json!("dance");
        file["unfinished"][2]["list"] = json!("dances");
        store::save(&path, &file).unwrap();
        let bindings = &read().profiles[0].bindings;
        let triggers: Vec<&str> = bindings.iter().map(|b| b.trigger.as_str()).collect();
        assert_eq!(triggers, ["F2", "Ctrl+"]);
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
        let mut config = Config::read(&path).unwrap().unwrap();
        let compiled = config.compile().unwrap();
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
        store::save(&path, &config.written()).unwrap();
        let again = Config::read(&path).unwrap().unwrap();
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
            let checked = after.check_added(&before);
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
    }
}
