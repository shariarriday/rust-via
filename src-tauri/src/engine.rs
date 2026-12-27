//! Decides what happens to each key press, given the profile of the app in front.
//! Pure logic: the platform code feeds it key events and carries out the steps.

use std::collections::HashMap;
use std::time::Duration;

use crate::keys::{Key, Mods};
use crate::profiles::{Bound, Compiled, Setting, Switch};
use crate::screen::ScreenSettings;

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
    /// Turns a feature of this app on or off.
    Toggle(Switch),
    /// Taps a key that does nothing, so releasing Win or Alt alone does not
    /// open the Start menu or a menu bar.
    Mask,
}

/// Whether the steps can be carried out at once, inside the key handler:
/// they neither wait nor start or change anything beyond keys.
pub fn instant(steps: &[Step]) -> bool {
    !steps
        .iter()
        .any(|step| matches!(step, Step::Wait(_) | Step::Run(_) | Step::Toggle(_)))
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
    /// While this app's own window is in front, profiles rest: keys pass and
    /// the keyboard shows its own lighting, so it can be edited and recorded.
    resting: bool,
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

    pub fn set_resting(&mut self, resting: bool) {
        self.resting = resting;
    }

    pub fn profile_name(&self) -> Option<&str> {
        self.profiles.profile_name(self.app.as_deref())
    }

    pub fn lighting(&self) -> Vec<Setting> {
        if self.resting {
            return Vec::new();
        }
        self.profiles.lighting(self.app.as_deref())
    }

    /// How to follow the screen, while the profile in use matches it.
    pub fn screen(&self) -> Option<ScreenSettings> {
        if self.resting {
            return None;
        }
        self.profiles.screen(self.app.as_deref()).cloned()
    }

    #[cfg(any(target_os = "linux", test))]
    /// Whether any key could be changed, so keys need watching at all.
    pub fn wants_keys(&self) -> bool {
        self.profiles.has_bindings()
    }

    /// Forgets modifiers the system says are up: their release went to a
    /// screen the keyboard hook cannot see, such as the lock screen.
    #[cfg(any(windows, test))]
    pub fn forget_released(&mut self, is_down: impl Fn(Key) -> bool) {
        self.held.retain(|&key, held| {
            let seen = match held {
                Held::Passed => key,
                Held::Remapped(target) => *target,
                Held::Swallowed => return true,
            };
            seen.modifier().is_none() || is_down(seen)
        });
    }

    /// Forgets every held key, such as when the keyboard is taken over or let go.
    #[cfg(any(target_os = "linux", test))]
    pub fn forget_held(&mut self) {
        self.held.clear();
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
        let mods = self.mods();
        let bound = match self.resting {
            true => None,
            false => self.profiles.binding(self.app.as_deref(), mods, key),
        };
        // A swallowed key leaves Win or Alt pressed and released alone.
        let mask = (mods.0 & (Mods::WIN.0 | Mods::ALT.0) != 0).then_some(Step::Mask);
        let (held, steps) = match bound {
            None => (Held::Passed, None),
            Some(Bound::Remap(target)) => (
                Held::Remapped(*target),
                Some(vec![Step::Key(*target, Press::Down)]),
            ),
            Some(Bound::Run(command)) => {
                let steps = mask.into_iter().chain([Step::Run(command.clone())]);
                (Held::Swallowed, Some(steps.collect()))
            }
            Some(Bound::Toggle(switch)) => {
                let steps = mask.into_iter().chain([Step::Toggle(switch.clone())]);
                (Held::Swallowed, Some(steps.collect()))
            }
            Some(Bound::Macro(steps)) => {
                // Let go of the shortcut's modifiers first, or "Ctrl+M" would type Ctrl+letters.
                let release = self.held_modifiers().map(|m| Step::Key(m, Press::Up));
                let steps = mask.into_iter().chain(release).chain(steps.iter().cloned());
                (Held::Swallowed, Some(steps.collect()))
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
                    enabled: true,
                })
                .collect()
        };
        let config = Config {
            paused: false,
            macros: Vec::new(),
            screen: Default::default(),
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
    fn masks_win_and_alt_for_swallowed_keys() {
        let mut engine = engine(
            &[("Win+F1", Action::Run, "a"), ("Alt+F2", Action::Macro, "b")],
            &[],
        );
        engine.on_key(k("LGUI"), true);
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Mask, Step::Run("a".into())])
        );
        engine.on_key(k("LGUI"), false);
        engine.on_key(k("RALT"), true);
        assert_eq!(
            engine.on_key(k("F2"), true),
            Some(vec![
                Step::Mask,
                Step::Key(k("RALT"), Press::Up),
                Step::Text("b".into())
            ])
        );
    }

    #[test]
    fn toggles_features_once_per_press() {
        let mut engine = engine(&[("F1", Action::Toggle, "rgb")], &[]);
        let toggle = vec![Step::Toggle(Switch::Rgb)];
        assert!(!instant(&toggle), "it saves a file");
        assert_eq!(engine.on_key(k("F1"), true), Some(toggle));
        assert_eq!(engine.on_key(k("F1"), true), Some(vec![]));
    }

    #[test]
    fn rests_while_its_own_window_is_in_front() {
        let mut engine = engine(&[("F1", Action::Run, "help")], &[]);
        engine.set_resting(true);
        assert_eq!(engine.on_key(k("F1"), true), None);
        assert_eq!(engine.on_key(k("F1"), false), None);
        engine.set_resting(false);
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Run("help".into())])
        );
    }

    #[test]
    fn stops_following_the_screen_while_resting() {
        let mut config = Config::default();
        config.profiles[0].match_screen = true;
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        assert!(engine.screen().is_some());
        engine.set_resting(true);
        assert!(engine.screen().is_none());
        assert!(engine.lighting().is_empty());
    }

    #[test]
    fn forgets_keys_released_out_of_sight() {
        let mut engine = engine(&[("F1", Action::Run, "help")], &[]);
        engine.on_key(k("LCTL"), true);
        engine.on_key(k("A"), true);
        // Ctrl's release went to the lock screen: F1 alone must still work.
        engine.forget_released(|_| false);
        assert_eq!(
            engine.on_key(k("F1"), true),
            Some(vec![Step::Run("help".into())])
        );
        // Ordinary keys stay, so their release is still recognised.
        assert_eq!(engine.on_key(k("A"), true), None);
        engine.forget_held();
        assert_eq!(engine.on_key(k("F1"), false), None);
    }

    #[test]
    fn tells_instant_steps_apart() {
        assert!(instant(&[Step::Mask, Step::Text("a".into())]));
        assert!(!instant(&[Step::Run("a".into())]));
        assert!(!instant(&[Step::Wait(Duration::from_millis(1))]));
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
