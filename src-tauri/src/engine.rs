//! Decides what happens to each key press, given the profile of the app in front.
//! Pure logic: the platform code feeds it key events and the time, and carries
//! out the steps.
//!
//! This file knows the profiles and what a key does. `gestures` finds out how a key is
//! pressed, `modifiers` has some let go for a while, `microphone` knows which keys hold it, and
//! `going_on` what a held key does again and again.

use std::collections::HashMap;
#[cfg(any(windows, test))]
use std::mem;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::actions::Act;
use crate::color::Rgb;
use crate::keys::{Key, Mods};
use crate::last_word::{LastWord, Word};
use crate::profiles::{Bound, Combo, Compiled, Front, Gestures, Setting};
use crate::rules::Rules;
use crate::screen::ScreenSettings;
use crate::snippets::Typed;
use crate::talk::Button;
use crate::typing::Typing;

mod gestures;
mod going_on;
mod held;
mod microphone;
mod modifiers;
mod step;

use gestures::{Leader, Waiting};
use going_on::GoesOn;
use held::Held;
pub use step::{Press, Step};

/// A held key repeats at least this often, until another key is pressed. It never
/// starts again after a longer break.
const REPEATS: Duration = Duration::from_secs(3);

/// What watching the keys is for.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    See,
    Change,
}

#[cfg(any(windows, test))]
const ALT_GR: Key = Key(0xE6);

#[derive(Debug, Default)]
pub struct Engine {
    profiles: Compiled,
    front: Front,
    /// While this app's own window is in front, profiles rest: keys pass and
    /// the keyboard shows its own lighting, so it can be edited and recorded.
    resting: bool,
    held: HashMap<Key, Held>,
    /// When each key last went down, or repeated.
    downs: HashMap<Key, Instant>,
    waiting: Option<Waiting>,
    leaders: Vec<Leader>,
    /// Shared with the macros that still play without the modifiers held for them.
    playing: Arc<()>,
    goes_on: GoesOn,
    /// Hears which keys are held for the microphone.
    pub microphone: Arc<Button>,
    pub typing: Typing,
    typed: Typed,
    last_word: LastWord,
    /// See `keeps_ctrl_of_alt_gr`.
    #[cfg(any(windows, test))]
    kept_ctrl: bool,
}

impl Engine {
    pub fn set_profiles(&mut self, profiles: Compiled) {
        // The hotkey may be gone, or do something else now. It goes on while others are edited.
        let same =
            |key| self.profiles.on_key(&self.front, key) == profiles.on_key(&self.front, key);
        if !self.goes_on.key().is_some_and(same) {
            self.goes_on.end();
        }
        self.profiles = profiles;
        self.last_word.need(self.profiles.retype());
        if self.profiles.paused {
            self.stop_talking();
        }
    }

    /// Sets the app in front.
    pub fn set_app(&mut self, app: Option<String>) {
        if self.front.app != app {
            // The window of an administrator does not tell when they are let go. Better
            // they have to be pressed again than that they come back for good.
            self.held.retain(|_, held| !matches!(held, Held::Lifted(_)));
            // The user meant the app that was there, and may not expect this one.
            self.goes_on.end();
        }
        self.front.app = app;
        self.forget_typed();
    }

    /// Sets what is known of the window in front: its app, and the words that its title has.
    /// What was typed is only forgotten when it is another app.
    pub fn follow(&mut self, app: Option<&str>, words: Option<String>) {
        if self.front.app.as_deref() != app {
            self.set_app(app.map(str::to_owned));
        }
        self.set_words(words);
    }

    /// The app in front, unless it is this one or nobody can tell.
    pub fn app_in_front(&self) -> Option<&str> {
        self.front.app.as_deref().filter(|_| !self.resting)
    }

    /// Sets the words of a profile that the title of the window in front has.
    pub fn set_words(&mut self, words: Option<String>) {
        if self.front.words != words {
            self.goes_on.end();
        }
        self.front.words = words;
    }

    /// Whether this app's own window is in front, and no hotkey is tried out there.
    pub fn is_resting(&self) -> bool {
        self.resting
    }

    pub fn set_resting(&mut self, resting: bool) {
        self.resting = resting;
        if resting {
            self.goes_on.end();
            self.forget_typed();
        }
    }

    /// The cursor may be somewhere else now.
    fn forget_typed(&mut self) {
        self.typed.forget();
        self.last_word.forget();
    }

    /// Whether a hotkey types the last word again, so that it has to be followed.
    pub fn follows_last_word(&self) -> bool {
        self.last_word.is_needed()
    }

    /// The word just before the cursor, if there is one.
    pub fn last_word(&self, now: Instant) -> Option<Word> {
        self.last_word.get(now)
    }

    /// The user clicked somewhere.
    pub fn forget_last_word(&mut self) {
        self.last_word.forget();
    }

    /// Another program typed something.
    #[cfg(any(windows, test))]
    pub fn meet_others(&mut self) {
        self.last_word.meet_others();
    }

    /// Hears of a step that the worker is about to do. Whatever it types comes after the
    /// last word.
    pub fn hear_of(&mut self, step: &Step) {
        if step.types() && !step.retypes() {
            self.last_word.forget();
        }
    }

    /// Notes which keyboard layout is in use, by its id.
    pub fn look_at_layout(&mut self, layout: Option<u64>, now: Instant) {
        self.last_word.look(layout, now);
    }

    /// The last word is there in this layout now: see `LastWord::retyped`.
    pub fn retyped(&mut self, kept: &[usize], of: usize, layout: u64, now: Instant) {
        self.last_word.retyped(kept, of, layout, now);
    }

    /// Stays with a profile, whatever app is in front; `None` follows apps again.
    pub fn pin(&mut self, profile: Option<String>) {
        if self.front.pinned != profile {
            self.goes_on.end();
        }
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

    /// Whether any profile is for windows with some title only.
    pub fn follows_titles(&self) -> bool {
        self.profiles.follow_titles(None)
    }

    /// Whether it matters now what the title of this app's window is.
    pub fn wants_title(&self, app: &str) -> bool {
        self.pinned().is_none() && self.profiles.follow_titles(Some(app))
    }

    /// The words that profiles ask for and a title of this app has.
    pub fn words_in(&self, app: &str, title: &str) -> Option<String> {
        self.profiles.words_in(app, title)
    }

    pub fn profile_name(&self) -> Option<&str> {
        self.profiles.profile_name(&self.front)
    }

    /// Whether only the hotkeys of the profile in use work, and no text shortcuts.
    pub fn only_own(&self) -> bool {
        self.profiles.only_own(&self.front)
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

    /// How to show the screen's colour, while the profile in use matches it.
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
        self.leaders
            .retain(|leader| self.held.contains_key(&leader.key));
    }

    /// Forgets every held key, such as when the keyboard is taken over or let go.
    #[cfg(any(target_os = "linux", test))]
    pub fn forget_held(&mut self) {
        self.held.clear();
        self.waiting = None;
        self.leaders.clear();
        self.last_word.forget();
        self.tell_microphone();
    }

    /// Lets go of every key: they came up where nobody saw it.
    #[cfg(any(windows, test))]
    pub fn let_go_of_all(&mut self, now: Instant) -> Vec<Step> {
        self.leaders.clear();
        let mut steps = Vec::new();
        while self.waiting.is_some() {
            steps.extend(self.decide(true, now));
        }
        self.last_word.forget();
        let mut keys: Vec<Key> = self.held.keys().copied().collect();
        // Modifiers first, or they would come back after what they were lifted for.
        let is_modifier = |key: &Key| {
            let held = self.held[key];
            let seen = held.seen_as(*key).or(held.lifted(*key));
            seen.is_some_and(|seen| seen.modifier().is_some())
        };
        keys.sort_by_key(|key| (!is_modifier(key), *key));
        for key in keys {
            let up = || vec![Step::Key(key, Press::Up)];
            steps.extend(self.release(key, now).unwrap_or_else(up));
        }
        self.tell_microphone();
        steps
    }

    /// Whether the computer has this key down as far as the engine knows.
    #[cfg(any(windows, test))]
    pub fn holds(&self, key: Key) -> bool {
        self.held
            .iter()
            .any(|(&pressed, held)| held.seen_as(pressed) == Some(key))
    }

    /// Handles a key going down (again, when held) or up. `None` lets it through
    /// unchanged; otherwise it is blocked and the steps run in its place.
    pub fn on_key(&mut self, key: Key, down: bool, now: Instant) -> Option<Vec<Step>> {
        let missed = match down && self.missed_release(key, now) {
            true => self.handle(key, false, now).unwrap_or_default(),
            false => Vec::new(),
        };
        let another = down && !self.held.contains_key(&key);
        let twice = (another || !down) && self.typing.note(key, down, now);
        if twice && !self.profiles.paused {
            self.held.insert(key, Held::Swallowed);
            self.tell_microphone();
            return Some(missed);
        }
        let press = self.kind(key, down);
        let own = self.handle(key, down, now);
        self.tell_microphone();
        after(missed, own, key, press)
    }

    /// Where the right Alt is AltGr, Windows sends a left Ctrl of its own ahead of it. It has
    /// to stay away when a hotkey takes the key, or the next one comes with Ctrl.
    #[cfg(any(windows, test))]
    pub fn keeps_ctrl_of_alt_gr(&mut self, down: bool) -> bool {
        if !down {
            return mem::take(&mut self.kept_ctrl);
        }
        // A key that repeats stays what it was.
        if !self.held.contains_key(&ALT_GR) {
            let combo = Combo::plain(self.mods(None), ALT_GR);
            self.kept_ctrl = self.binding(combo).is_some();
        }
        self.kept_ctrl
    }

    /// When to call `on_time`, unless another key comes first.
    pub fn deadline(&self) -> Option<Instant> {
        let decided = self.waiting.as_ref().map(|waiting| waiting.until);
        decided.into_iter().chain(self.falls_silent()).min()
    }

    /// Decides about a key that has been held, or let go, for long enough.
    pub fn on_time(&mut self, now: Instant) -> Vec<Step> {
        if self.falls_silent().is_some_and(|at| now >= at) {
            self.stop_talking();
        }
        let mut steps = self.restore();
        steps.extend(self.due(now));
        self.tell_microphone();
        steps
    }

    /// Whether a key that counts as held goes down anew, instead of repeating.
    fn missed_release(&mut self, key: Key, now: Instant) -> bool {
        let last = self.downs.insert(key, now);
        let long_ago = last.is_some_and(|at| now.saturating_duration_since(at) > REPEATS);
        long_ago && self.held.contains_key(&key)
    }

    fn kind(&self, key: Key, down: bool) -> Press {
        match (down, self.held.contains_key(&key)) {
            (false, _) => Press::Up,
            (true, true) => Press::Repeat,
            (true, false) => Press::Down,
        }
    }

    fn handle(&mut self, key: Key, down: bool, now: Instant) -> Option<Vec<Step>> {
        let press = self.kind(key, down);
        match press {
            Press::Up => self.expect_no_repeats(),
            Press::Down => self.goes_on.end(),
            Press::Repeat => {}
        }
        // A modifier that is let go now must not come back first.
        let mut steps = match self.held.get(&key) {
            Some(Held::Lifted(_)) => Vec::new(),
            _ => self.restore(),
        };
        let (settled, waits) = self.settle(key, press, now);
        steps.extend(settled);
        if waits {
            return Some(steps);
        }
        let own = match press {
            Press::Up => self.release(key, now),
            _ if self.held.contains_key(&key) => self.repeat(key),
            _ => self.press(key, now),
        };
        after(steps, own, key, press)
    }

    fn binding(&self, combo: Combo) -> Option<&Gestures> {
        let found = self.profiles.binding(&self.front, combo);
        found.filter(|_| !self.resting)
    }

    fn press(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        if let Some(steps) = self.second_tap(key, now) {
            return Some(steps);
        }
        self.go_down(key, now).or_else(|| self.pass(key, now))
    }

    fn repeat(&mut self, key: Key) -> Option<Vec<Step>> {
        let held = self.held.get_mut(&key)?;
        if let Held::Talk { repeats, .. } = held {
            *repeats = true;
        }
        let held = *held;
        // Nobody counts how often it repeats.
        if held
            .seen_as(key)
            .is_some_and(|key| key.modifier().is_none())
        {
            self.forget_typed();
        }
        match held {
            Held::Passed => self.with_lifted(key, Press::Repeat),
            Held::Remapped(target) | Held::Alone(target) => {
                Some(vec![Step::Key(target, Press::Repeat)])
            }
            _ => Some(self.goes_on.repeat(key).into_iter().collect()),
        }
    }

    fn release(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        let leader = self.end_leading(key);
        // Decided at press time, so switching apps mid-press cannot leave a key stuck.
        let held = self.held.remove(&key)?;
        if let Some(leader) = leader {
            return Some(self.by_itself(&leader, Self::tap, now));
        }
        match held {
            Held::Passed => None,
            Held::Undecided => Some(self.let_go(now)),
            held => {
                let mut steps = held.end(key);
                steps.extend(self.restore());
                Some(steps)
            }
        }
    }

    /// Lets a key be what it is, unless it completes a text shortcut.
    fn pass(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        let active = !self.resting && !self.profiles.paused && !self.only_own();
        if !active {
            self.typed.forget();
        }
        let mods = self.mods(None);
        if active && let Some(steps) = self.typed.press(key, mods, now, &self.profiles.snippets) {
            return Some(self.begin(key, Some(&Bound::Macro(steps)), now));
        }
        if active {
            self.last_word.press(key, mods, now);
        }
        self.held.insert(key, Held::Passed);
        self.with_lifted(key, Press::Down)
    }

    /// Starts what a key does, until it is let go. Without anything to do it is still
    /// the key it is.
    fn begin(&mut self, key: Key, bound: Option<&Bound>, now: Instant) -> Vec<Step> {
        let Some(bound) = bound else {
            let itself = || vec![Step::Key(key, Press::Down)];
            return self.pass(key, now).unwrap_or_else(itself);
        };
        self.typed.forget();
        if self.mods(Some(key)) != Mods::default() {
            self.last_word.leave_modifiers();
        }
        match bound {
            // It comes without the modifiers.
            Bound::Remap(target) => self.last_word.press(*target, Mods::default(), now),
            bound if bound.leaves_last_word() => {}
            _ => self.last_word.forget(),
        }
        let mut steps = match bound {
            Bound::Remap(_) => self.lift(),
            Bound::Macro(steps) if steps.iter().any(Step::types) => self.lift(),
            // A swallowed key leaves Win or Alt pressed and released alone.
            _ => self.mask().into_iter().collect(),
        };
        let lifted = !self.modifiers(Held::lifted).is_empty();
        let held = match bound {
            Bound::Remap(target) => {
                steps.push(Step::Key(*target, Press::Down));
                match lifted {
                    true => Held::Alone(*target),
                    false => Held::Remapped(*target),
                }
            }
            Bound::Overlay => {
                steps.push(Step::Later(vec![Step::Act(Act::Overlay(true))]));
                Held::Overlay
            }
            Bound::Talk(talk) => Held::Talk {
                talk: *talk,
                repeats: false,
            },
            Bound::Act(act) => {
                steps.push(self.goes_on.begin(key, act.clone().by_key()));
                Held::Swallowed
            }
            Bound::Macro(all) if all.iter().any(Step::takes_time) => {
                let playing = lifted.then(|| Step::Playing(self.playing.clone()));
                // The worker may be busy, and by then something else would be there to erase.
                let erases = |step: &&Step| matches!(step, Step::Key(Key::BACKSPACE, _));
                let (now, later) = all.split_at(all.iter().take_while(erases).count());
                steps.extend_from_slice(now);
                steps.push(Step::Later(later.iter().cloned().chain(playing).collect()));
                Held::Swallowed
            }
            Bound::Macro(all) => {
                steps.extend(all.iter().cloned());
                Held::Swallowed
            }
        };
        self.held.insert(key, held);
        steps.extend(self.restore());
        steps
    }
}

/// What has to come before a key means that the key has to follow, not pass by.
fn after(first: Vec<Step>, own: Option<Vec<Step>>, key: Key, press: Press) -> Option<Vec<Step>> {
    if first.is_empty() {
        return own;
    }
    let own = own.unwrap_or_else(|| vec![Step::Key(key, press)]);
    Some([first, own].concat())
}

#[cfg(test)]
mod arrives;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, Switch, Turn, Volume};
    use crate::macros::Fill;
    use crate::profiles::{Binding, Config, Profile, When};
    use crate::snippets::Snippet;
    use crate::text::Change;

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
        assert_eq!(desk.up("C"), None);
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
        assert_eq!(desk.up("CAPS"), None);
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
        // Shift is let go first, and the time is looked up by the worker. That one may be
        // busy while the user types on, so what was typed is taken away at once.
        let later = vec![
            Step::Text("at ".into()),
            Step::Fill(Fill::Time),
            Step::Playing(Arc::default()),
        ];
        let expected = Some(vec![
            up("LSFT"),
            down("BSPC"),
            up("BSPC"),
            Step::Later(later),
        ]);
        assert_eq!(type_it(&mut engine), expected);
        assert_eq!(type_it(&mut engine), expected, "again");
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
                Step::Text("hi".into()),
                Step::Key(k("RCTL"), Press::Down),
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
                Step::Text("b".into()),
                Step::Key(k("RALT"), Press::Down),
                Step::Mask,
            ])
        );
    }

    /// Without another key in between, they would change the keyboard layout for some.
    #[test]
    fn masks_ctrl_and_shift_together() {
        let mut engine = engine(
            &[
                ("Ctrl+Shift+F1", Action::Run, "a"),
                ("Ctrl+F2", Action::Run, "b"),
            ],
            &[],
        );
        engine.on_key(k("LCTL"), true, now());
        assert_eq!(engine.on_key(k("F2"), true, now()), Some(vec![run("b")]));
        engine.on_key(k("LSFT"), true, now());
        let steps = engine.on_key(k("F1"), true, now());
        assert_eq!(steps, Some(vec![Step::Mask, run("a")]));
    }

    #[test]
    fn toggles_features_once_per_press() {
        let mut engine = engine(&[("F1", Action::Toggle, "rgb")], &[]);
        let toggle = vec![later(Act::Toggle(Switch::Rgb, Turn::Flip))];
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(toggle));
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(vec![]));
    }

    #[test]
    fn only_a_key_goes_on_to_the_next_window() {
        let bindings = [
            ("F1", Action::Open, "zoom"),
            ("F2", Action::Macro, "{do open zoom}"),
        ];
        let mut engine = engine(&bindings, &[]);
        let next = vec![later(Act::OpenNext("zoom".into()))];
        assert_eq!(engine.on_key(k("F1"), true, now()), Some(next));
        let open = vec![later(Act::Open("zoom".into()))];
        assert_eq!(engine.on_key(k("F2"), true, now()), Some(open));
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
        // Ctrl does not wait for its turn: the worker may be busy.
        let [let_go, Step::Later(steps)] = &steps[..] else {
            panic!("not left to the worker: {steps:?}");
        };
        assert_eq!(*let_go, up("LCTL"));
        assert_eq!(steps[..3].len(), steps.len() - 1);
        assert_eq!(steps[3], Step::Playing(Arc::default()));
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
    fn changes_text_without_the_shortcut_modifiers() {
        let mut engine = engine(&[("Ctrl+U", Action::Text, "upper")], &[]);
        engine.on_key(k("LCTL"), true, now());
        let changed = Step::Act(Act::Text(Change::Upper));
        let later = Step::Later(vec![changed, Step::Playing(Arc::default())]);
        let steps = engine.on_key(k("U"), true, now());
        // It presses Ctrl+C itself, and Ctrl comes back once it is done.
        assert_eq!(steps, Some(vec![up("LCTL"), later]));
        assert_eq!(engine.on_time(now()), []);
        drop(steps);
        assert_eq!(engine.on_time(now()), [down("LCTL")]);
    }

    /// Windows types any character. Elsewhere some have to be pasted, which takes time.
    #[test]
    #[cfg(target_os = "linux")]
    fn leaves_what_no_key_types_to_the_worker() {
        let mut engine = engine(&[("F1", Action::Macro, "Grüße")], &[]);
        let steps = vec![Step::Text("Grüße".into())];
        assert_eq!(
            engine.on_key(k("F1"), true, now()),
            Some(vec![Step::Later(steps)])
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
        assert_eq!(engine.app_in_front(), Some("Game.exe"));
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

    #[test]
    fn a_key_held_while_the_title_changes_ends_what_it_began() {
        let web = |name: &str, words: &[&str], acts_as: &str| Profile {
            name: name.into(),
            apps: vec!["web".into()],
            title_words: words.iter().map(|words| words.to_string()).collect(),
            bindings: to_bindings(&[("F1", Action::Remap, acts_as)], When::Press),
            ..Profile::default()
        };
        let config = Config {
            profiles: vec![web("Web", &[], "F2"), web("Video", &["Film"], "F3")],
            ..Config::default()
        };
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        engine.set_app(Some("web".into()));
        let key = |engine: &mut Engine, down| engine.on_key(k("F1"), down, now()).unwrap();
        assert_eq!(key(&mut engine, true), [Step::Key(k("F2"), Press::Down)]);
        engine.set_words(engine.words_in("web", "A film"));
        assert_eq!(engine.profile_name(), Some("Video"));
        assert_eq!(key(&mut engine, false), [Step::Key(k("F2"), Press::Up)]);
        assert_eq!(key(&mut engine, true), [Step::Key(k("F3"), Press::Down)]);
    }
}
