//! Decides what happens to each key press, given the profile of the app in front.
//! Pure logic: the platform code feeds it key events and the time, and carries
//! out the steps.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::actions::Act;
use crate::color::Rgb;
use crate::keys::{Key, Mods};
use crate::macros::Fill;
use crate::profiles::{Bound, Compiled, Front, Gestures, Setting};
use crate::rules::Rules;
use crate::screen::ScreenSettings;
use crate::snippets::Typed;
use crate::typing::Typing;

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
    /// Types what is only known by then.
    Fill(Fill),
    Wait(Duration),
    Act(Act),
    /// Taps a key that does nothing, so releasing Win or Alt alone does not
    /// open the Start menu or a menu bar.
    Mask,
    /// Steps that take time, for the worker: the key handler must not wait.
    Later(Vec<Step>),
}

/// What watching the keys is for.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    See,
    Change,
}

/// What became of a key that is held down.
#[derive(Debug, Clone, Copy)]
enum Held {
    Passed,
    Remapped(Key),
    Swallowed,
    /// Shows the hotkeys until it is let go.
    Overlay,
    /// See `Waiting`.
    Undecided,
}

/// A key that does something else when tapped, held or tapped twice, until it is
/// clear which of them it is. There is one at most: another key decides it.
#[derive(Debug)]
struct Waiting {
    key: Key,
    gestures: Gestures,
    /// Let go once: a second tap may follow.
    tapped: bool,
    /// Decided by then, whatever happens.
    until: Instant,
}

#[derive(Debug, Default)]
pub struct Engine {
    profiles: Compiled,
    front: Front,
    /// While this app's own window is in front, profiles rest: keys pass and
    /// the keyboard shows its own lighting, so it can be edited and recorded.
    resting: bool,
    held: HashMap<Key, Held>,
    waiting: Option<Waiting>,
    pub typing: Typing,
    typed: Typed,
}

impl Engine {
    pub fn set_profiles(&mut self, profiles: Compiled) {
        self.profiles = profiles;
    }

    /// Sets the app in front.
    pub fn set_app(&mut self, app: Option<String>) {
        self.front.app = app;
        self.typed.forget();
    }

    pub fn set_resting(&mut self, resting: bool) {
        self.resting = resting;
        if resting {
            self.typed.forget();
        }
    }

    /// Stays with a profile, whatever app is in front; `None` follows apps again.
    pub fn pin(&mut self, profile: Option<String>) {
        self.front.pinned = profile;
    }

    /// The profile to stay with, unless it is gone.
    pub fn pinned(&self) -> Option<&str> {
        let name = self.front.pinned.as_deref();
        name.filter(|name| self.profiles.has_profile(name))
    }

    /// Shows a lighting scene over the profile's lighting; `None` ends it.
    pub fn show_scene(&mut self, scene: Option<String>) {
        self.front.scene = scene;
    }

    /// The scene shown, unless it is gone.
    pub fn scene(&self) -> Option<&str> {
        self.profiles
            .scene(&self.front)
            .map(|scene| scene.name.as_str())
    }

    pub fn scene_names(&self) -> Vec<&str> {
        self.profiles.scene_names()
    }

    /// Whether it matters which app is in front.
    pub fn follows_apps(&self) -> bool {
        self.profiles.follow_apps()
    }

    pub fn profile_name(&self) -> Option<&str> {
        self.profiles.profile_name(&self.front)
    }

    pub fn lighting(&self) -> Vec<Setting> {
        if self.resting {
            return Vec::new();
        }
        self.profiles.lighting(&self.front)
    }

    /// The keys with hotkeys, to light them: their colour, and whether to keep
    /// the others dark.
    pub fn hotkey_light(&self) -> Option<(Vec<Key>, Rgb, bool)> {
        if self.resting {
            return None;
        }
        self.profiles.hotkey_light(&self.front)
    }

    /// How to follow the screen, while the profile in use matches it.
    pub fn screen(&self) -> Option<ScreenSettings> {
        if self.resting {
            return None;
        }
        self.profiles.screen(&self.front).cloned()
    }

    /// The automations in use.
    pub fn rules(&self) -> &Rules {
        &self.profiles.rules
    }

    /// Whether any key could be changed, or only seen, so keys need watching at all.
    #[cfg(any(target_os = "linux", test))]
    pub fn wants_keys(&self) -> Option<Watch> {
        let fixes = self.typing.fixes() && !self.profiles.paused;
        if self.profiles.changes_keys() || fixes {
            return Some(Watch::Change);
        }
        self.typing.is_on().then_some(Watch::See)
    }

    /// Forgets modifiers the system says are up: their release went to a
    /// screen the keyboard hook cannot see, such as the lock screen.
    #[cfg(any(windows, test))]
    pub fn forget_released(&mut self, is_down: impl Fn(Key) -> bool) {
        self.held.retain(|&key, held| {
            let Some(seen) = held.seen_as(key) else {
                return true;
            };
            seen.modifier().is_none() || is_down(seen)
        });
    }

    /// Forgets every held key, such as when the keyboard is taken over or let go.
    #[cfg(any(target_os = "linux", test))]
    pub fn forget_held(&mut self) {
        self.held.clear();
        self.waiting = None;
    }

    /// Handles a key going down (again, when held) or up. `None` lets it through
    /// unchanged; otherwise it is blocked and the steps run in its place.
    pub fn on_key(&mut self, key: Key, down: bool, now: Instant) -> Option<Vec<Step>> {
        let another = down && !self.held.contains_key(&key);
        let twice = (another || !down) && self.typing.note(key, down, now);
        if twice && !self.profiles.paused {
            self.held.insert(key, Held::Swallowed);
            return Some(Vec::new());
        }
        let decided = match &self.waiting {
            Some(waiting) if now >= waiting.until || (another && waiting.key != key) => {
                self.decide()
            }
            _ => Vec::new(),
        };
        let own = match down {
            true => self.press(key, now),
            false => self.release(key, now),
        };
        if decided.is_empty() {
            return own;
        }
        // What was decided goes first, so this key has to follow it, not pass by.
        let own = own.unwrap_or_else(|| {
            let press = match (down, another) {
                (false, _) => Press::Up,
                (true, false) => Press::Repeat,
                (true, true) => {
                    self.held.insert(key, Held::Remapped(key));
                    Press::Down
                }
            };
            vec![Step::Key(key, press)]
        });
        Some([decided, own].concat())
    }

    /// When to call `on_time`, unless another key comes first.
    pub fn deadline(&self) -> Option<Instant> {
        self.waiting.as_ref().map(|waiting| waiting.until)
    }

    /// Decides about a key that has been held, or let go, for long enough.
    pub fn on_time(&mut self, now: Instant) -> Vec<Step> {
        match self.deadline() {
            Some(until) if now >= until => self.decide(),
            _ => Vec::new(),
        }
    }

    fn press(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        if let Some(held) = self.held.get(&key) {
            return match held {
                Held::Passed => {
                    // Nobody counts how often it repeats.
                    if key.modifier().is_none() {
                        self.typed.forget();
                    }
                    None
                }
                Held::Remapped(target) => Some(vec![Step::Key(*target, Press::Repeat)]),
                _ => Some(Vec::new()),
            };
        }
        let second = self.waiting.take_if(|waiting| waiting.key == key);
        if let Some(bound) = second.and_then(|waiting| waiting.gestures.double) {
            return Some(self.begin(key, &bound));
        }
        let mods = self.mods();
        let gestures = match self.resting {
            true => None,
            false => self.profiles.binding(&self.front, mods, key).cloned(),
        };
        let Some(gestures) = gestures else {
            let active = !self.resting && !self.profiles.paused;
            if active && let Some(steps) = self.typed.press(key, mods, now, &self.profiles.snippets)
            {
                return Some(self.begin(key, &Bound::Macro(steps)));
            }
            self.held.insert(key, Held::Passed);
            return None;
        };
        self.typed.forget();
        if let Some(bound) = &gestures.press {
            return Some(self.begin(key, bound));
        }
        self.held.insert(key, Held::Undecided);
        self.waiting = Some(Waiting {
            key,
            gestures,
            tapped: false,
            until: now + self.profiles.tap_time,
        });
        Some(self.mask().collect())
    }

    fn release(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        // Decided at press time, so switching apps mid-press cannot leave a key stuck.
        match self.held.remove(&key)? {
            Held::Passed => None,
            Held::Undecided => Some(self.let_go(now)),
            held => Some(held.end()),
        }
    }

    /// The undecided key was let go in time: it was tapped.
    fn let_go(&mut self, now: Instant) -> Vec<Step> {
        match &mut self.waiting {
            Some(waiting) if waiting.gestures.double.is_some() => {
                (waiting.tapped, waiting.until) = (true, now + self.profiles.tap_time);
                Vec::new()
            }
            Some(waiting) => {
                waiting.tapped = true;
                self.decide()
            }
            None => Vec::new(),
        }
    }

    /// Ends the waiting: the key was tapped, or is held.
    fn decide(&mut self) -> Vec<Step> {
        let Some(waiting) = self.waiting.take() else {
            return Vec::new();
        };
        let Gestures { tap, hold, .. } = waiting.gestures;
        // Without anything else to do it is still the key it is.
        let tap = tap.unwrap_or(Bound::Remap(waiting.key));
        if !waiting.tapped {
            return self.begin(waiting.key, &hold.unwrap_or(tap));
        }
        let (held, mut steps) = self.start(&tap);
        steps.extend(held.end());
        steps
    }

    /// Starts what a key does, until it is let go.
    fn begin(&mut self, key: Key, bound: &Bound) -> Vec<Step> {
        let (held, steps) = self.start(bound);
        self.held.insert(key, held);
        steps
    }

    fn start(&self, bound: &Bound) -> (Held, Vec<Step>) {
        let later = |act: Act| Step::Later(vec![Step::Act(act)]);
        let (held, steps) = match bound {
            Bound::Remap(target) => {
                let down = Step::Key(*target, Press::Down);
                return (Held::Remapped(*target), vec![down]);
            }
            Bound::Overlay => (Held::Overlay, vec![later(Act::Overlay(true))]),
            Bound::Act(act) => (Held::Swallowed, vec![later(act.clone())]),
            Bound::Macro(steps) => {
                // Let go of the shortcut's modifiers first, or "Ctrl+M" would type Ctrl+letters.
                let release = self.held_modifiers().map(|m| Step::Key(m, Press::Up));
                let steps: Vec<Step> = release.chain(steps.iter().cloned()).collect();
                let takes_time =
                    |step: &Step| matches!(step, Step::Wait(_) | Step::Fill(_) | Step::Act(_));
                let steps = if steps.iter().any(takes_time) {
                    vec![Step::Later(steps)]
                } else {
                    steps
                };
                (Held::Swallowed, steps)
            }
        };
        (held, self.mask().chain(steps).collect())
    }

    /// A swallowed key leaves Win or Alt pressed and released alone.
    fn mask(&self) -> impl Iterator<Item = Step> + use<> {
        let lone = self.mods().0 & (Mods::WIN.0 | Mods::ALT.0) != 0;
        lone.then_some(Step::Mask).into_iter()
    }

    /// Modifier keys held down, as the system sees them (after remapping).
    fn held_modifiers(&self) -> impl Iterator<Item = Key> + '_ {
        let seen = self
            .held
            .iter()
            .filter_map(|(&key, held)| held.seen_as(key));
        seen.filter(|key| key.modifier().is_some())
    }

    fn mods(&self) -> Mods {
        self.held_modifiers()
            .filter_map(Key::modifier)
            .fold(Mods::default(), Mods::with)
    }
}

impl Held {
    /// The key the system sees held down, if any.
    fn seen_as(self, key: Key) -> Option<Key> {
        match self {
            Held::Passed => Some(key),
            Held::Remapped(target) => Some(target),
            _ => None,
        }
    }

    /// What letting go does.
    fn end(self) -> Vec<Step> {
        match self {
            Held::Remapped(target) => vec![Step::Key(target, Press::Up)],
            Held::Overlay => vec![Step::Later(vec![Step::Act(Act::Overlay(false))])],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, Switch, Turn, Volume};
    use crate::profiles::{Binding, Config, Profile, When};
    use crate::snippets::Snippet;

    fn k(name: &str) -> Key {
        Key::parse(name).unwrap()
    }

    type Bindings<'a> = &'a [(&'a str, Action, &'a str)];

    fn to_bindings(list: Bindings, when: When) -> Vec<Binding> {
        list.iter()
            .map(|(trigger, action, value)| Binding {
                trigger: trigger.to_string(),
                action: *action,
                value: value.to_string(),
                when,
                enabled: true,
            })
            .collect()
    }

    fn with(default: Vec<Binding>, app: Vec<Binding>) -> Engine {
        let config = Config {
            profiles: vec![
                Profile {
                    name: "Default".into(),
                    bindings: default,
                    ..Profile::default()
                },
                Profile {
                    name: "Game".into(),
                    apps: vec!["game.exe".into()],
                    bindings: app,
                    ..Profile::default()
                },
            ],
            ..Config::default()
        };
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        engine
    }

    fn engine(bindings: Bindings, app_bindings: Bindings) -> Engine {
        let press = |list| to_bindings(list, When::Press);
        with(press(bindings), press(app_bindings))
    }

    /// An engine with a clock that only moves when told.
    struct Desk {
        engine: Engine,
        now: Instant,
    }

    impl Desk {
        /// Caps Lock does something else when tapped, held or tapped twice.
        fn caps(gestures: &[(When, Action, &str)]) -> Self {
            let caps = |&(when, action, value): &(When, Action, &str)| {
                to_bindings(&[("CAPS", action, value)], when)
            };
            Self {
                engine: with(gestures.iter().flat_map(caps).collect(), Vec::new()),
                now: Instant::now(),
            }
        }

        fn wait(&mut self, ms: u64) -> Vec<Step> {
            self.now += Duration::from_millis(ms);
            self.engine.on_time(self.now)
        }

        fn down(&mut self, name: &str) -> Option<Vec<Step>> {
            self.engine.on_key(k(name), true, self.now)
        }

        fn up(&mut self, name: &str) -> Option<Vec<Step>> {
            self.engine.on_key(k(name), false, self.now)
        }
    }

    fn now() -> Instant {
        Instant::now()
    }

    fn down(name: &str) -> Step {
        Step::Key(k(name), Press::Down)
    }

    fn up(name: &str) -> Step {
        Step::Key(k(name), Press::Up)
    }

    fn later(act: Act) -> Step {
        Step::Later(vec![Step::Act(act)])
    }

    fn run(command: &str) -> Step {
        later(Act::Run(command.into()))
    }

    const ESC_OR_CTRL: &[(When, Action, &str)] = &[
        (When::Tap, Action::Remap, "ESC"),
        (When::Hold, Action::Remap, "LCTL"),
    ];

    #[test]
    fn tells_a_tap_from_a_hold() {
        let mut desk = Desk::caps(ESC_OR_CTRL);
        assert_eq!(desk.down("CAPS"), Some(vec![]));
        assert_eq!(desk.wait(100), []);
        assert_eq!(desk.up("CAPS"), Some(vec![down("ESC"), up("ESC")]));
        assert_eq!(desk.engine.deadline(), None);

        desk.down("CAPS");
        assert_eq!(desk.down("CAPS"), Some(vec![]), "repeats while undecided");
        assert_eq!(desk.wait(200), [down("LCTL")]);
        assert_eq!(desk.wait(200), []);
        assert_eq!(desk.up("CAPS"), Some(vec![up("LCTL")]));
    }

    #[test]
    fn another_key_makes_it_a_hold() {
        let mut desk = Desk::caps(ESC_OR_CTRL);
        desk.down("CAPS");
        // Ctrl first, then the key, although it would pass by itself.
        assert_eq!(desk.down("C"), Some(vec![down("LCTL"), down("C")]));
        assert_eq!(desk.up("C"), Some(vec![up("C")]));
        assert_eq!(desk.up("CAPS"), Some(vec![up("LCTL")]));
        assert_eq!(desk.down("C"), None);
    }

    #[test]
    fn a_key_let_go_meanwhile_decides_nothing() {
        let mut desk = Desk::caps(ESC_OR_CTRL);
        desk.down("A");
        desk.down("CAPS");
        assert_eq!(desk.up("A"), None);
        assert_eq!(desk.up("CAPS"), Some(vec![down("ESC"), up("ESC")]));
    }

    #[test]
    fn time_decides_even_when_nobody_called() {
        let mut desk = Desk::caps(ESC_OR_CTRL);
        desk.down("CAPS");
        desk.now += Duration::from_millis(300);
        // Held for long, although the clock was not looked at before it came up.
        assert_eq!(desk.up("CAPS"), Some(vec![down("LCTL"), up("LCTL")]));
    }

    #[test]
    fn waits_for_a_second_tap() {
        let mut desk = Desk::caps(&[(When::Double, Action::Run, "calc")]);
        desk.down("CAPS");
        assert_eq!(desk.up("CAPS"), Some(vec![]));
        assert_eq!(desk.down("CAPS"), Some(vec![run("calc")]));
        assert_eq!(desk.up("CAPS"), Some(vec![]));

        // Once is the key itself, a little later or with the next key.
        desk.down("CAPS");
        desk.up("CAPS");
        assert_eq!(desk.wait(200), [down("CAPS"), up("CAPS")]);
        desk.down("CAPS");
        desk.up("CAPS");
        assert_eq!(
            desk.down("A"),
            Some(vec![down("CAPS"), up("CAPS"), down("A")])
        );
        // Held, it stays down like any key.
        desk.down("CAPS");
        assert_eq!(desk.wait(200), [down("CAPS")]);
        assert_eq!(desk.up("CAPS"), Some(vec![up("CAPS")]));
    }

    #[test]
    fn shows_the_hotkeys_while_held() {
        let mut desk = Desk::caps(&[(When::Hold, Action::Overlay, "")]);
        desk.down("CAPS");
        assert_eq!(desk.wait(200), [later(Act::Overlay(true))]);
        assert_eq!(desk.up("CAPS"), Some(vec![later(Act::Overlay(false))]));
    }

    #[test]
    fn masks_win_at_once_although_it_waits() {
        let tap = to_bindings(&[("Win+F1", Action::Run, "a")], When::Tap);
        let (mut engine, now) = (with(tap, Vec::new()), Instant::now());
        engine.on_key(k("LGUI"), true, now);
        assert_eq!(engine.on_key(k("F1"), true, now), Some(vec![Step::Mask]));
        // Win comes up first: it must not open the Start menu.
        assert_eq!(engine.on_key(k("LGUI"), false, now), None);
        assert_eq!(engine.on_key(k("F1"), false, now), Some(vec![run("a")]));
    }

    #[test]
    fn stays_with_a_profile_until_told_otherwise() {
        let mut engine = engine(&[], &[("F1", Action::Remap, "F2")]);
        engine.pin(Some("Game".into()));
        assert_eq!(
            (engine.pinned(), engine.profile_name()),
            (Some("Game"), Some("Game"))
        );
        assert!(engine.on_key(k("F1"), true, Instant::now()).is_some());
        engine.pin(Some("Gone".into()));
        assert_eq!(
            (engine.pinned(), engine.profile_name()),
            (None, Some("Default"))
        );
    }

    #[test]
    fn replaces_text_shortcuts_while_typing() {
        let snippet = Snippet {
            typed: "a:".into(),
            text: "at {time}".into(),
            enabled: true,
        };
        let config = Config {
            snippets: vec![snippet],
            ..Config::default()
        };
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        assert_eq!(engine.wants_keys(), Some(Watch::Change));
        let type_it = |engine: &mut Engine| {
            assert_eq!(engine.on_key(k("A"), true, now()), None);
            engine.on_key(k("A"), false, now());
            engine.on_key(k("LSFT"), true, now());
            let steps = engine.on_key(k("SCLN"), true, now());
            engine.on_key(k("SCLN"), false, now());
            engine.on_key(k("LSFT"), false, now());
            steps
        };
        // Shift is let go first, and the time is looked up by the worker.
        let expected = vec![
            up("LSFT"),
            down("BSPC"),
            up("BSPC"),
            Step::Text("at ".into()),
            Step::Fill(Fill::Time),
        ];
        assert_eq!(
            type_it(&mut engine),
            Some(vec![Step::Later(expected.clone())])
        );
        assert_eq!(
            type_it(&mut engine),
            Some(vec![Step::Later(expected)]),
            "again"
        );
        engine.set_resting(true);
        assert_eq!(type_it(&mut engine), None);
        engine.set_resting(false);
        engine.profiles.paused = true;
        assert_eq!(type_it(&mut engine), None);
    }

    #[test]
    fn lets_unbound_keys_through() {
        let mut engine = engine(&[], &[]);
        assert_eq!(engine.wants_keys(), None);
        assert_eq!(engine.on_key(k("A"), true, now()), None);
        assert_eq!(engine.on_key(k("A"), true, now()), None);
        assert_eq!(engine.on_key(k("A"), false, now()), None);
        assert_eq!(engine.on_key(k("B"), false, now()), None);
        assert_eq!(engine.profile_name(), Some("Default"));
    }

    #[test]
    fn remaps_keys_including_repeats() {
        let mut engine = engine(&[("CAPS", Action::Remap, "ESC")], &[]);
        assert_eq!(engine.wants_keys(), Some(Watch::Change));
        assert_eq!(
            engine.on_key(k("CAPS"), true, now()),
            Some(vec![Step::Key(k("ESC"), Press::Down)])
        );
        assert_eq!(
            engine.on_key(k("CAPS"), true, now()),
            Some(vec![Step::Key(k("ESC"), Press::Repeat)])
        );
        assert_eq!(
            engine.on_key(k("CAPS"), false, now()),
            Some(vec![Step::Key(k("ESC"), Press::Up)])
        );
    }

    #[test]
    fn plays_macros_without_the_shortcut_modifiers() {
        let mut engine = engine(&[("Ctrl+M", Action::Macro, "hi")], &[]);
        assert_eq!(engine.on_key(k("M"), true, now()), None);
        assert_eq!(engine.on_key(k("M"), false, now()), None);

        assert_eq!(engine.on_key(k("RCTL"), true, now()), None);
        assert_eq!(
            engine.on_key(k("M"), true, now()),
            Some(vec![
                Step::Key(k("RCTL"), Press::Up),
                Step::Text("hi".into())
            ])
        );
        // Repeats and the release of the trigger are swallowed.
        assert_eq!(engine.on_key(k("M"), true, now()), Some(vec![]));
        assert_eq!(engine.on_key(k("M"), false, now()), Some(vec![]));
        assert_eq!(engine.on_key(k("RCTL"), false, now()), None);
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
        engine.on_key(k("CAPS"), true, now());
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![run("calc")]));
    }

    #[test]
    fn masks_win_and_alt_for_swallowed_keys() {
        let mut engine = engine(
            &[("Win+F1", Action::Run, "a"), ("Alt+F2", Action::Macro, "b")],
            &[],
        );
        engine.on_key(k("LGUI"), true, now());
        assert_eq!(
            engine.on_key(k("F1"), true, now()),
            Some(vec![Step::Mask, run("a")])
        );
        engine.on_key(k("LGUI"), false, now());
        engine.on_key(k("RALT"), true, now());
        assert_eq!(
            engine.on_key(k("F2"), true, now()),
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
        let toggle = vec![later(Act::Toggle(Switch::Rgb, Turn::Flip))];
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(toggle));
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![]));
    }

    #[test]
    fn rests_while_its_own_window_is_in_front() {
        let mut engine = engine(&[("F1", Action::Run, "help")], &[]);
        engine.set_resting(true);
        assert_eq!(engine.on_key(k("F1"), true, now()), None);
        assert_eq!(engine.on_key(k("F1"), false, now()), None);
        engine.set_resting(false);
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![run("help")]));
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
        engine.on_key(k("LCTL"), true, now());
        engine.on_key(k("A"), true, now());
        // Ctrl's release went to the lock screen: F1 alone must still work.
        engine.forget_released(|_| false);
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![run("help")]));
        // Ordinary keys stay, so their release is still recognised.
        assert_eq!(engine.on_key(k("A"), true, now()), None);
        engine.forget_held();
        assert_eq!(engine.on_key(k("F1"), false, now()), None);
    }

    #[test]
    fn leaves_what_takes_time_to_the_worker() {
        let mut engine = engine(&[("Ctrl+M", Action::Macro, "a{50}b")], &[]);
        engine.on_key(k("LCTL"), true, now());
        let steps = engine.on_key(k("M"), true, now()).unwrap();
        let [Step::Later(steps)] = &steps[..] else {
            panic!("not left to the worker: {steps:?}");
        };
        assert_eq!(steps[0], up("LCTL"));
        assert_eq!(steps.len(), 4);
    }

    #[test]
    fn leaves_what_macros_do_to_the_worker() {
        let mut engine = engine(&[("F1", Action::Macro, "a{do volume mute on}b")], &[]);
        let mute = Step::Act(Act::Volume(Volume::Mute(Turn::On)));
        let steps = vec![Step::Text("a".into()), mute, Step::Text("b".into())];
        assert_eq!(
            engine.on_key(k("F1"), true, now()),
            Some(vec![Step::Later(steps)]),
            "in one piece, or the text would come first"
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
            engine.on_key(k("F1"), true, now()),
            Some(vec![Step::Key(k("F2"), Press::Down)])
        );

        // Released after switching apps: still releases what it pressed.
        engine.set_app(None);
        assert_eq!(
            engine.on_key(k("F1"), false, now()),
            Some(vec![Step::Key(k("F2"), Press::Up)])
        );
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![run("help")]));
    }
}
