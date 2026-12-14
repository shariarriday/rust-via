//! Decides what happens to each key press, given the profile of the app in front.
//! Pure logic: the platform code feeds it key events and carries out the steps.

use std::collections::HashMap;
use std::time::Duration;

use crate::keys::{Key, Mods};
use crate::profiles::{Bound, Compiled, Setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Down,
    /// Auto-repeat while held.
    Repeat,
    Up,
}

/// Something to do for the user, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Key(Key, Press),
    Text(String),
    Wait(Duration),
    Run(String),
}

/// What became of a key that is held down.
#[derive(Debug, Clone, Copy)]
enum Held {
    Passed,
    Remapped(Key),
    Swallowed,
}

#[derive(Debug, Default)]
pub struct Engine {
    profiles: Compiled,
    app: Option<String>,
    held: HashMap<Key, Held>,
}

impl Engine {
    pub fn set_profiles(&mut self, profiles: Compiled) {
        self.profiles = profiles;
    }

    /// Sets the app in front.
    pub fn set_app(&mut self, app: Option<String>) {
        self.app = app;
    }

    pub fn profile_name(&self) -> Option<&str> {
        self.profiles.profile_name(self.app.as_deref())
    }

    pub fn lighting(&self) -> Vec<Setting> {
        self.profiles.lighting(self.app.as_deref())
    }

    #[cfg(any(target_os = "linux", test))]
    /// Whether any key could be changed, so keys need watching at all.
    pub fn wants_keys(&self) -> bool {
        self.profiles.has_bindings()
    }

    /// Handles a key going down (again, when held) or up. `None` lets it through
    /// unchanged; otherwise it is blocked and the steps run in its place.
    pub fn on_key(&mut self, key: Key, down: bool) -> Option<Vec<Step>> {
        if !down {
            // Decided at press time, so switching apps mid-press cannot leave a key stuck.
            return match self.held.remove(&key)? {
                Held::Passed => None,
                Held::Remapped(target) => Some(vec![Step::Key(target, Press::Up)]),
                Held::Swallowed => Some(Vec::new()),
            };
        }
        if let Some(&held) = self.held.get(&key) {
            return match held {
                Held::Passed => None,
                Held::Remapped(target) => Some(vec![Step::Key(target, Press::Repeat)]),
                Held::Swallowed => Some(Vec::new()),
            };
        }
        let (held, steps) = match self.profiles.binding(self.app.as_deref(), self.mods(), key) {
            None => (Held::Passed, None),
            Some(Bound::Remap(target)) => (
                Held::Remapped(*target),
                Some(vec![Step::Key(*target, Press::Down)]),
            ),
            Some(Bound::Run(command)) => (Held::Swallowed, Some(vec![Step::Run(command.clone())])),
            Some(Bound::Macro(steps)) => {
                // Let go of the shortcut's modifiers first, or "Ctrl+M" would type Ctrl+letters.
                let release = self.held_modifiers().map(|m| Step::Key(m, Press::Up));
                (
                    Held::Swallowed,
                    Some(release.chain(steps.iter().cloned()).collect()),
                )
            }
        };
        self.held.insert(key, held);
        steps
    }

    /// Modifier keys held down, as the system sees them (after remapping).
    fn held_modifiers(&self) -> impl Iterator<Item = Key> + '_ {
        self.held.iter().filter_map(|(&key, held)| {
            let seen = match held {
                Held::Passed => key,
                Held::Remapped(target) => *target,
                Held::Swallowed => return None,
            };
            seen.modifier().map(|_| seen)
        })
    }

    fn mods(&self) -> Mods {
        self.held_modifiers()
            .filter_map(Key::modifier)
            .fold(Mods::default(), Mods::with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Action, Binding, Config, Profile};

    fn k(name: &str) -> Key {
        Key::parse(name).unwrap()
    }

    fn engine(bindings: &[(&str, Action, &str)], app_bindings: &[(&str, Action, &str)]) -> Engine {
        let to_bindings = |list: &[(&str, Action, &str)]| {
            list.iter()
                .map(|(trigger, action, value)| Binding {
                    trigger: trigger.to_string(),
                    action: *action,
                    value: value.to_string(),
                })
                .collect()
        };
        let config = Config {
            paused: false,
            profiles: vec![
                Profile {
                    name: "Default".into(),
                    bindings: to_bindings(bindings),
                    ..Profile::default()
                },
                Profile {
                    name: "Game".into(),
                    apps: vec!["game.exe".into()],
                    bindings: to_bindings(app_bindings),
                    ..Profile::default()
                },
            ],
        };
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        engine
    }

    #[test]
    fn lets_unbound_keys_through() {
        let mut engine = engine(&[], &[]);
        assert!(!engine.wants_keys());
        assert_eq!(engine.on_key(k("A"), true), None);
        assert_eq!(engine.on_key(k("A"), true), None);
        assert_eq!(engine.on_key(k("A"), false), None);
        assert_eq!(engine.on_key(k("B"), false), None);
        assert_eq!(engine.profile_name(), Some("Default"));
    }

    #[test]
    fn remaps_keys_including_repeats() {
        let mut engine = engine(&[("CAPS", Action::Remap, "ESC")], &[]);
        assert!(engine.wants_keys());
        assert_eq!(
            engine.on_key(k("CAPS"), true),
            Some(vec![Step::Key(k("ESC"), Press::Down)])
        );
        assert_eq!(
            engine.on_key(k("CAPS"), true),
            Some(vec![Step::Key(k("ESC"), Press::Repeat)])
        );
        assert_eq!(
            engine.on_key(k("CAPS"), false),
            Some(vec![Step::Key(k("ESC"), Press::Up)])
        );
    }

    #[test]
    fn plays_macros_without_the_shortcut_modifiers() {
        let mut engine = engine(&[("Ctrl+M", Action::Macro, "hi")], &[]);
        assert_eq!(engine.on_key(k("M"), true), None);
        assert_eq!(engine.on_key(k("M"), false), None);

        assert_eq!(engine.on_key(k("RCTL"), true), None);
        assert_eq!(
            engine.on_key(k("M"), true),
            Some(vec![
                Step::Key(k("RCTL"), Press::Up),
                Step::Text("hi".into())
            ])
        );
        // Repeats and the release of the trigger are swallowed.
        assert_eq!(engine.on_key(k("M"), true), Some(vec![]));
        assert_eq!(engine.on_key(k("M"), false), Some(vec![]));
        assert_eq!(engine.on_key(k("RCTL"), false), None);
    }

    #[test]
    fn counts_remapped_modifiers_for_shortcuts() {
        let mut engine = engine(
            &[
                ("CAPS", Action::Remap, "LCTL"),
                ("Ctrl+F1", Action::Run, "calc"),
            ],
            &[],
        );
        engine.on_key(k("CAPS"), true);
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Run("calc".into())])
        );
    }

    #[test]
    fn follows_the_app_in_front() {
        let mut engine = engine(
            &[("F1", Action::Run, "help")],
            &[("F1", Action::Remap, "F2")],
        );
        engine.set_app(Some("Game.exe".into()));
        assert_eq!(engine.profile_name(), Some("Game"));
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Key(k("F2"), Press::Down)])
        );

        // Released after switching apps: still releases what it pressed.
        engine.set_app(None);
        assert_eq!(
            engine.on_key(k("F1"), false),
            Some(vec![Step::Key(k("F2"), Press::Up)])
        );
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Run("help".into())])
        );
    }
}
