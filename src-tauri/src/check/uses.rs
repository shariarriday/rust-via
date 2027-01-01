//! What the user has set up, as far as it relies on some part of the computer.

use crate::actions::{Act, Action, Switch};
use crate::engine::Step;
use crate::macros::Fill;
use crate::platform;
use crate::profiles::Config;
use crate::text::Change;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Uses {
    /// Something is to happen when keys are pressed.
    pub keys: bool,
    /// Which app is in front matters.
    pub apps: bool,
    pub titles: bool,
    pub layouts: bool,
    pub sound: bool,
    pub microphone: bool,
    pub brightness: bool,
    pub clipboard: bool,
}

impl Uses {
    /// `is_on` tells which plugins are.
    pub fn of(config: &Config, is_on: impl Fn(&str) -> bool) -> Self {
        let config = &config.finished();
        let bindings = config.profiles.iter().flat_map(|p| &p.bindings);
        let bindings = || bindings.clone().filter(|binding| binding.enabled);
        let snippets = config.snippets.iter().filter(|snippet| snippet.enabled);
        let rules = config.rules.iter().filter(|rule| rule.enabled);

        let asked = bindings().map(|b| (b.action, &b.value));
        let asked = asked.chain(snippets.clone().map(|s| (Action::Macro, &s.text)));
        let asked = asked.chain(rules.map(|r| (r.action, &r.value)));
        // Those that only a key can do have no steps.
        let steps = asked.flat_map(|(action, value)| config.steps(action, value));

        // What is paused counts, too: it is to work afterwards.
        let paused = false;
        let ready = Config {
            paused,
            ..config.clone()
        };
        let ready = ready.compile().unwrap_or_default();
        let mut uses = Self {
            keys: bindings().next().is_some() || snippets.clone().next().is_some(),
            apps: ready.follow_apps(),
            titles: ready.follow_titles(None),
            layouts: is_on("language"),
            sound: is_on("volume"),
            microphone: is_on("microphone")
                || ready.rules.needs().microphone
                || bindings().any(|binding| binding.action == Action::Talk),
            brightness: false,
            clipboard: false,
        };
        steps.flatten().for_each(|step| uses.add(&step));
        uses
    }

    fn add(&mut self, step: &Step) {
        match step {
            Step::Act(Act::Volume(_) | Act::Output(_)) => self.sound = true,
            Step::Act(Act::AppVolume(_)) => (self.sound, self.apps) = (true, true),
            Step::Act(Act::Brightness(_)) => self.brightness = true,
            Step::Act(Act::Language(_)) => self.layouts = true,
            Step::Act(Act::Text(change)) => {
                self.clipboard = true;
                self.layouts |= *change == Change::Retype;
            }
            Step::Act(Act::Toggle(Switch::Microphone, _)) => self.microphone = true,
            Step::Fill(Fill::Clipboard) => self.clipboard = true,
            // Pasted where no key types it.
            Step::Text(text) => self.clipboard |= platform::untypable(text).is_some(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uses(config: &str) -> Uses {
        let config: Config = serde_json::from_str(config).unwrap();
        config.compile().unwrap();
        Uses::of(&config, |_| false)
    }

    fn hotkey(action: &str, value: &str) -> Uses {
        let binding = serde_json::json!({ "trigger": "F5", "action": action, "value": value });
        let config = serde_json::json!({
            "profiles": [{ "name": "Default", "bindings": [binding] }],
            "macros": [{ "name": "Loud", "text": "a{do volume app 40}" }],
        });
        uses(&config.to_string())
    }

    #[test]
    fn knows_what_hotkeys_rely_on() {
        let keys = Uses {
            keys: true,
            ..Uses::default()
        };
        assert_eq!(uses("{}"), Uses::default());
        assert_eq!(hotkey("remap", "ESC"), keys);
        assert_eq!(hotkey("macro", "Hello"), keys);
        let sound = true;
        assert_eq!(hotkey("volume", "+5"), Uses { sound, ..keys });
        let (keys_and, apps) = (|| hotkey("remap", "ESC"), true);
        let loud = Uses {
            sound,
            apps,
            ..keys_and()
        };
        assert_eq!(hotkey("play", "Loud"), loud, "what a macro does counts");
        for (action, value) in [("talk", "push"), ("toggle", "microphone")] {
            assert!(hotkey(action, value).microphone, "{action}");
        }
        assert!(hotkey("language", "next").layouts);
        assert!(hotkey("macro", "{do brightness 40}").brightness);
        assert!(hotkey("macro", "{clipboard}").clipboard);
        let retype = hotkey("text", "retype");
        assert!(retype.clipboard && retype.layouts);
        let upper = hotkey("text", "upper");
        assert!(upper.clipboard && !upper.layouts);
    }

    #[test]
    fn counts_only_what_is_on() {
        let off = r#"{ "profiles": [{ "name": "Default", "bindings": [
            { "trigger": "F5", "action": "volume", "value": "+5", "enabled": false }
        ] }], "snippets": [{ "typed": ";a", "text": "{clipboard}", "enabled": false }] }"#;
        assert_eq!(uses(off), Uses::default());
        let paused = r#"{ "paused": true, "profiles": [
            { "name": "Default" },
            { "name": "Mail", "apps": ["chrome"], "titleWords": ["Mail"] }
        ], "rules": [{ "trigger": { "on": "callBegan" }, "action": "volume", "value": "20" }] }"#;
        let expected = Uses {
            apps: true,
            titles: true,
            sound: true,
            microphone: true,
            ..Uses::default()
        };
        assert_eq!(uses(paused), expected);
        let begun = r#"{ "profiles": [{ "name": "Default", "bindings": [
            { "trigger": "", "action": "volume", "value": "+5" }
        ] }] }"#;
        assert_eq!(uses(begun), Uses::default(), "it does nothing yet");
        let plugins = Uses::of(&Config::default(), |id| id == "language");
        assert!(plugins.layouts && !plugins.sound);
    }
}
