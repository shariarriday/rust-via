//! Decides what happens to each key press, given the profile of the app in front.
//! Pure logic: the platform code feeds it key events and the time, and carries
//! out the steps.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::actions::Act;
use crate::color::Rgb;
use crate::keys::{Key, Mods};
use crate::last_word::{LastWord, Word};
use crate::macros::Fill;
use crate::platform;
use crate::profiles::{Bound, Combo, Compiled, Front, Gestures, Setting};
use crate::rules::Rules;
use crate::screen::ScreenSettings;
use crate::snippets::Typed;
use crate::talk::{Button, Talk};
use crate::text::Change;
use crate::typing::Typing;

/// A held key repeats at least this often, until another key is pressed. It never
/// starts again after a longer break.
const REPEATS: Duration = Duration::from_secs(3);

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
    /// Does nothing. As long as it exists, the engine knows that its macro still plays.
    Playing(Arc<()>),
}

impl Step {
    /// Whether it presses keys, which must not come with the modifiers of a shortcut.
    pub fn types(&self) -> bool {
        match self {
            Self::Key(..) | Self::Text(_) | Self::Fill(_) => true,
            Self::Act(act) => act.types(),
            _ => false,
        }
    }

    /// Whether it types the last word again.
    pub fn retypes(&self) -> bool {
        matches!(self, Self::Act(Act::Text(Change::Retype)))
    }

    /// Whether it is for the worker.
    pub fn takes_time(&self) -> bool {
        match self {
            Self::Wait(_) | Self::Fill(_) | Self::Act(_) => true,
            Self::Text(text) => platform::untypable(text).is_some(),
            _ => false,
        }
    }
}

/// What watching the keys is for.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    See,
    Change,
}

/// What became of a key that is held down.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    /// The computer has it as it is, and gets its release, too.
    Passed,
    Remapped(Key),
    /// Remapped by a shortcut, whose modifiers stay away as long as it is held.
    Alone(Key),
    /// A modifier the user holds, let go for the computer. See `lift`.
    Lifted(Key),
    Swallowed,
    /// Shows the hotkeys until it is let go.
    Overlay,
    /// Turns the microphone on or mutes it until it is let go. `repeats` once it has
    /// done so.
    Talk {
        talk: Talk,
        repeats: bool,
    },
    /// See `Waiting`.
    Undecided,
}

/// A key that does something else when tapped, held, tapped twice or held for others,
/// until it is clear which of them it is. There is one at most: another key decides
/// it, or waits with it.
#[derive(Debug)]
struct Waiting {
    key: Key,
    gestures: Gestures,
    /// Hotkeys use it as a modifier.
    leads: bool,
    /// The modifiers held when it went down.
    with: Vec<Key>,
    /// Let go once: a second tap may follow.
    tapped: bool,
    /// Decided by then, whatever happens.
    until: Instant,
    /// Other keys that went down or up meanwhile, and when.
    then: Vec<(Key, bool, Instant)>,
}

impl Waiting {
    /// While typing fast, the next key often goes down before this one is up.
    fn is_careful(&self) -> bool {
        self.leads && self.key.is_for_typing()
    }
}

/// What another key says about the one that is waiting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Verdict {
    /// The two may belong together: it waits, too.
    Wait,
    Held,
    /// It is what it always was.
    Typed,
}

/// A key that is held like a modifier.
#[derive(Debug)]
struct Leader {
    key: Key,
    /// What it does when let go without another key.
    tap: Option<Bound>,
    /// The modifiers held when it went down. Later ones are for something else.
    with: Vec<Key>,
    /// It has done something by now, so letting go does nothing more.
    used: bool,
}

/// Starts, or does at once, what a key is bound to.
type Does = fn(&mut Engine, Key, Option<&Bound>, Instant) -> Vec<Step>;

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
        }
        self.front.app = app;
        self.forget_typed();
    }

    /// The app in front, unless it is this one or nobody can tell.
    pub fn app_in_front(&self) -> Option<&str> {
        self.front.app.as_deref().filter(|_| !self.resting)
    }

    /// Sets the words of a profile that the title of the window in front has.
    pub fn set_words(&mut self, words: Option<String>) {
        self.front.words = words;
    }

    pub fn set_resting(&mut self, resting: bool) {
        self.resting = resting;
        if resting {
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
            return std::mem::take(&mut self.kept_ctrl);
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

    /// Whether a key holds the microphone.
    #[cfg(any(windows, test))]
    pub fn talks(&self) -> bool {
        self.held_for_microphone().is_some()
    }

    /// Takes the microphone from the keys that hold it, as if they were let go: nobody
    /// may see that they are. They have to be pressed again.
    pub fn stop_talking(&mut self) {
        for held in self.held.values_mut() {
            if matches!(held, Held::Talk { .. }) {
                *held = Held::Swallowed;
            }
        }
        // Nor may one begin that is still undecided.
        let waiting = self.waiting.as_mut();
        if let Some(hold @ Bound::Talk(_)) = waiting.and_then(|it| it.gestures.hold.as_mut()) {
            *hold = Bound::Macro(Vec::new());
        }
        self.tell_microphone();
    }

    fn tell_microphone(&self) {
        self.microphone.hold(self.held_for_microphone());
    }

    /// With several keys, muting goes first.
    fn held_for_microphone(&self) -> Option<Talk> {
        let is_held = |wanted: &Talk| {
            let mut all = self.held.values();
            all.any(|held| matches!(held, Held::Talk { talk, .. } if talk == wanted))
        };
        [Talk::Off, Talk::On].into_iter().find(is_held)
    }

    /// When a key that holds the microphone counts as let go. Once it repeats, it goes on
    /// doing so until something happens to another key: if it stops, its release went unseen.
    fn falls_silent(&self) -> Option<Instant> {
        let (key, last) = self.downs.iter().max_by_key(|(_, at)| **at)?;
        let repeats = matches!(self.held.get(key), Some(Held::Talk { repeats: true, .. }));
        repeats.then(|| *last + REPEATS)
    }

    /// Whether modifiers are to be pressed again as soon as nothing goes without them.
    #[cfg(any(windows, test))]
    pub fn has_lifted(&self) -> bool {
        !self.modifiers(Held::lifted).is_empty()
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
        if press == Press::Up {
            // Linux stops to repeat the key that is still held when any other one comes up.
            for held in self.held.values_mut() {
                if let Held::Talk { repeats, .. } = held {
                    *repeats = false;
                }
            }
        }
        // A modifier that is let go now must not come back first.
        let mut steps = match self.held.get(&key) {
            Some(Held::Lifted(_)) => Vec::new(),
            _ => self.restore(),
        };
        steps.extend(self.due(now));
        while let Some(verdict) = self.weigh(key, press) {
            if verdict == Verdict::Wait {
                steps.extend(self.put_off(key, press, now));
                return Some(steps);
            }
            steps.extend(self.decide(verdict == Verdict::Typed, now));
        }
        match press {
            // They went down first, so they come first.
            Press::Down if key.modifier().is_none() && self.together(key).is_none() => {
                steps.extend(self.give_up_leading(now, |_| true));
            }
            Press::Up => {
                steps.extend(self.give_up_leading(now, |leader| leader.with.contains(&key)));
            }
            _ => {}
        }
        let own = match press {
            Press::Up => self.release(key, now),
            _ => self.press(key, now),
        };
        after(steps, own, key, press)
    }

    fn due(&mut self, now: Instant) -> Vec<Step> {
        let mut steps = Vec::new();
        while self.waiting.as_ref().is_some_and(|it| now >= it.until) {
            steps.extend(self.decide(false, now));
        }
        steps
    }

    /// What a key means for another one that is waiting, if anything.
    fn weigh(&self, key: Key, press: Press) -> Option<Verdict> {
        let waiting = self.waiting.as_ref().filter(|waiting| waiting.key != key)?;
        let modifier = key.modifier().is_some();
        match press {
            Press::Repeat => None,
            Press::Up => match self.held.get(&key)? {
                Held::Undecided => Some(Verdict::Wait),
                // Held for this one, so this one must not come after its release.
                _ => (waiting.is_careful() && modifier).then_some(Verdict::Typed),
            },
            Press::Down if waiting.tapped || !waiting.leads => Some(Verdict::Held),
            Press::Down => {
                let others = waiting
                    .then
                    .iter()
                    .any(|(key, ..)| key.modifier().is_none());
                let meant = waiting.gestures.hold.is_some() || self.pairs(waiting.key, key);
                Some(match modifier || others || meant {
                    true => Verdict::Wait,
                    false => Verdict::Typed,
                })
            }
        }
    }

    /// Has a key wait together with the one that is waiting, unless it settles things.
    fn put_off(&mut self, key: Key, press: Press, now: Instant) -> Vec<Step> {
        let Some(waiting) = &mut self.waiting else {
            return Vec::new();
        };
        waiting.then.push((key, press != Press::Up, now));
        match press {
            Press::Up => _ = self.held.remove(&key),
            _ => _ = self.held.insert(key, Held::Undecided),
        }
        if key.modifier().is_some() {
            return Vec::new();
        }
        // Pressed and let go while the other one is held: nobody types like that.
        if press == Press::Up || !waiting.is_careful() {
            return self.decide(false, now);
        }
        // Until then, the two may only overlap.
        waiting.until = now + self.profiles.tap_time;
        Vec::new()
    }

    /// Ends the waiting: the key was tapped, or it is held. While `typed`, it is what
    /// it would be when tapped. What waited with it follows.
    fn decide(&mut self, typed: bool, now: Instant) -> Vec<Step> {
        let Some(waiting) = self.waiting.take() else {
            return Vec::new();
        };
        let (key, Gestures { tap, mut hold, .. }) = (waiting.key, waiting.gestures);
        let mut steps = if waiting.tapped {
            self.tap(key, tap.as_ref(), now)
        } else if typed {
            self.begin(key, tap.as_ref(), now)
        } else if waiting.leads {
            // Held for another key, it does nothing else, or a quick press would do both.
            // As Ctrl or the like it may be for more keys to come.
            let modifier =
                |bound: &Bound| matches!(bound, Bound::Remap(to) if to.modifier().is_some());
            if waiting
                .then
                .iter()
                .any(|(other, ..)| self.pairs(key, *other))
            {
                hold = hold.filter(modifier);
            }
            let (with, used) = (waiting.with, hold.is_some());
            self.leaders.push(Leader {
                key,
                tap,
                with,
                used,
            });
            self.held.insert(key, Held::Swallowed);
            hold.map_or(Vec::new(), |hold| self.begin(key, Some(&hold), now))
        } else {
            self.begin(key, hold.or(tap).as_ref(), now)
        };
        for (key, ..) in &waiting.then {
            self.held.remove(key);
        }
        for (key, down, at) in waiting.then {
            let press = self.kind(key, down);
            let own = self.handle(key, down, at);
            steps.extend(own.unwrap_or_else(|| vec![Step::Key(key, press)]));
        }
        steps
    }

    /// Has keys that were held for others be what they always were, when what comes next
    /// is nothing they are held for.
    fn give_up_leading(&mut self, now: Instant, which: impl Fn(&Leader) -> bool) -> Vec<Step> {
        let mut steps = Vec::new();
        for leader in mem::take(&mut self.leaders) {
            if leader.used || !which(&leader) {
                self.leaders.push(leader);
            } else if leader.key.is_lock() {
                // It would change what comes next, which is not what it was held for.
                let used = true;
                self.leaders.push(Leader { used, ..leader });
            } else {
                steps.extend(self.by_itself(&leader, Self::begin, now));
            }
        }
        steps
    }

    /// Does what a leader does by itself. Modifiers that went down after it stay away.
    fn by_itself(&mut self, leader: &Leader, act: Does, now: Instant) -> Vec<Step> {
        let mut later = self.modifiers(Held::seen_as);
        later.retain(|(_, key)| leader.tap.is_none() && !leader.with.contains(key));
        let all = |press| later.iter().map(move |(seen, _)| Step::Key(*seen, press));
        let mask = self.mask().filter(|_| !later.is_empty());
        let mut steps: Vec<Step> = mask.clone().into_iter().chain(all(Press::Up)).collect();
        steps.extend(act(self, leader.key, leader.tap.as_ref(), now));
        steps.extend(all(Press::Down).chain(mask));
        steps
    }

    /// What a key does with one that is held for it, and which.
    fn together(&self, key: Key) -> Option<(usize, &Gestures)> {
        self.leaders.iter().enumerate().find_map(|(at, leader)| {
            // It may be held as Ctrl at the same time, which does not count here.
            let mods = self.mods(Some(leader.key));
            let with = Some(leader.key);
            Some((at, self.binding(Combo { mods, with, key })?))
        })
    }

    fn binding(&self, combo: Combo) -> Option<&Gestures> {
        let found = self.profiles.binding(&self.front, combo);
        found.filter(|_| !self.resting)
    }

    fn pairs(&self, with: Key, key: Key) -> bool {
        !self.resting && self.profiles.pairs(&self.front, with, key)
    }

    fn press(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        if let Some(held) = self.held.get_mut(&key) {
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
            return match held {
                Held::Passed => self.with_lifted(key, Press::Repeat),
                Held::Remapped(target) | Held::Alone(target) => {
                    Some(vec![Step::Key(target, Press::Repeat)])
                }
                _ => Some(Vec::new()),
            };
        }
        let second = self.waiting.take_if(|waiting| waiting.key == key);
        if let Some(bound) = second.and_then(|waiting| waiting.gestures.double) {
            return Some(self.begin(key, Some(&bound), now));
        }
        let mods = self.mods(None);
        let together = self.together(key);
        let together = together.map(|(leader, gestures)| (leader, gestures.clone()));
        let leads =
            together.is_none() && !self.resting && self.profiles.leads(&self.front, mods, key);
        let mut gestures = match together {
            Some((leader, gestures)) => {
                self.leaders[leader].used = true;
                gestures
            }
            None => match self.binding(Combo::plain(mods, key)) {
                Some(gestures) => gestures.clone(),
                None if leads => Gestures::default(),
                None => return self.pass(key, now),
            },
        };
        if leads {
            // What another profile has it do at once has to wait, too.
            let press = gestures.press.take();
            let later = match press {
                // Nobody can talk in a tap.
                Some(Bound::Talk(_)) => &mut gestures.hold,
                _ => &mut gestures.tap,
            };
            *later = later.take().or(press);
        }
        if let Some(bound) = &gestures.press {
            return Some(self.begin(key, Some(bound), now));
        }
        let with = [Held::seen_as, Held::lifted].map(|which| self.modifiers(which));
        let with = with.into_iter().flatten().map(|(_, key)| key).collect();
        self.held.insert(key, Held::Undecided);
        self.waiting = Some(Waiting {
            key,
            gestures,
            leads,
            with,
            tapped: false,
            until: now + self.profiles.tap_time,
            then: Vec::new(),
        });
        Some(self.mask().into_iter().collect())
    }

    fn release(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        let leader = self.leaders.iter().position(|leader| leader.key == key);
        let leader = leader.map(|at| self.leaders.remove(at));
        // Decided at press time, so switching apps mid-press cannot leave a key stuck.
        let held = self.held.remove(&key)?;
        if let Some(leader) = leader.filter(|leader| !leader.used) {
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

    /// The undecided key was let go in time: it was tapped.
    fn let_go(&mut self, now: Instant) -> Vec<Step> {
        let Some(waiting) = &mut self.waiting else {
            return Vec::new();
        };
        waiting.tapped = true;
        if waiting.gestures.double.is_some() && waiting.then.is_empty() {
            waiting.until = now + self.profiles.tap_time;
            return Vec::new();
        }
        self.decide(false, now)
    }

    /// Presses a key and lets it go.
    fn tap(&mut self, key: Key, bound: Option<&Bound>, now: Instant) -> Vec<Step> {
        let mut steps = self.begin(key, bound, now);
        if let Some(held) = self.held.remove(&key) {
            steps.extend(held.end(key));
        }
        steps.extend(self.restore());
        steps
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
                steps.push(Step::Later(vec![Step::Act(act.clone().by_key())]));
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

    /// Lets go of the modifiers for the computer, although the user holds them: they
    /// belong to the shortcut, or "Ctrl+M" would type Ctrl+letters.
    fn lift(&mut self) -> Vec<Step> {
        let mut steps: Vec<Step> = self.mask().into_iter().collect();
        for (seen, key) in self.modifiers(Held::seen_as) {
            self.held.insert(key, Held::Lifted(seen));
            steps.push(Step::Key(seen, Press::Up));
        }
        steps
    }

    /// Brings back the modifiers that are still held, once nothing goes without them.
    fn restore(&mut self) -> Vec<Step> {
        let alone = |held: &Held| matches!(held, Held::Alone(_));
        let lifted = self.modifiers(Held::lifted);
        let needed = self.held.values().any(alone) || Arc::strong_count(&self.playing) > 1;
        if lifted.is_empty() || needed {
            return Vec::new();
        }
        let mut steps = Vec::new();
        for (seen, key) in lifted {
            let held = match seen == key {
                true => Held::Passed,
                false => Held::Remapped(seen),
            };
            self.held.insert(key, held);
            steps.push(Step::Key(seen, Press::Down));
        }
        // They may well be let go next, without another key.
        steps.extend(self.mask());
        steps
    }

    /// A key of the user's own comes with the modifiers held for it, even while they
    /// stay away from something else. `None` when they do not.
    fn with_lifted(&self, key: Key, press: Press) -> Option<Vec<Step>> {
        let lifted = self.modifiers(Held::lifted);
        if lifted.is_empty() || key.modifier().is_some() {
            return None;
        }
        let all = |press| lifted.iter().map(move |(seen, _)| Step::Key(*seen, press));
        let own = [Step::Key(key, press)];
        Some(all(Press::Down).chain(own).chain(all(Press::Up)).collect())
    }

    /// Taps nothing in particular when Win or Alt could be let go alone.
    fn mask(&self) -> Option<Step> {
        let down = total(&self.modifiers(Held::seen_as));
        // Some switch between keyboard layouts with these two. Linux does so when they go
        // down, so there it is too late, and one more Ctrl would do it again.
        let both = Mods::CTRL.with(Mods::SHIFT);
        let switches = cfg!(any(windows, test)) && down.0 & both.0 == both.0;
        let alone = down.0 & (Mods::WIN.0 | Mods::ALT.0) != 0 || switches;
        alone.then_some(Step::Mask)
    }

    /// Modifiers that are held, as `which` tells: the key they stand for, and the one
    /// that is pressed.
    fn modifiers(&self, which: fn(Held, Key) -> Option<Key>) -> Vec<(Key, Key)> {
        let held = self.held.iter();
        let mut found: Vec<(Key, Key)> = held
            .filter_map(|(&key, &held)| Some((which(held, key)?, key)))
            .filter(|(seen, _)| seen.modifier().is_some())
            .collect();
        found.sort_unstable();
        found
    }

    /// The modifiers the user holds, after remapping, not counting one key.
    fn mods(&self, without: Option<Key>) -> Mods {
        let mut held = self.modifiers(Held::seen_as);
        held.extend(self.modifiers(Held::lifted));
        held.retain(|(_, key)| Some(*key) != without);
        total(&held)
    }
}

fn total(modifiers: &[(Key, Key)]) -> Mods {
    let mods = modifiers.iter().filter_map(|(seen, _)| seen.modifier());
    mods.fold(Mods::default(), Mods::with)
}

/// What has to come before a key means that the key has to follow, not pass by.
fn after(first: Vec<Step>, own: Option<Vec<Step>>, key: Key, press: Press) -> Option<Vec<Step>> {
    if first.is_empty() {
        return own;
    }
    let own = own.unwrap_or_else(|| vec![Step::Key(key, press)]);
    Some([first, own].concat())
}

impl Held {
    /// The key the computer has down for it, if any.
    fn seen_as(self, key: Key) -> Option<Key> {
        match self {
            Held::Passed => Some(key),
            Held::Remapped(target) | Held::Alone(target) => Some(target),
            _ => None,
        }
    }

    /// The modifier the user holds, but the computer does not have down.
    fn lifted(self, _: Key) -> Option<Key> {
        match self {
            Held::Lifted(modifier) => Some(modifier),
            _ => None,
        }
    }

    /// What letting go does.
    fn end(self, key: Key) -> Vec<Step> {
        match self {
            Held::Overlay => vec![Step::Later(vec![Step::Act(Act::Overlay(false))])],
            held => {
                let seen = held.seen_as(key);
                seen.map(|seen| Step::Key(seen, Press::Up))
                    .into_iter()
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod arrives;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, Switch, Turn, Volume};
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
