//! Tells a tap from a hold and a double tap, and finds out what a key is held for: some are
//! modifiers for others, like Ctrl. What a key does once that is clear is up to the engine.

use std::mem;
use std::time::Instant;

use super::{Engine, Held, Press, Step};
use crate::keys::Key;
use crate::profiles::{Bound, Combo, Gestures};

/// A key that does something else when tapped, held, tapped twice or held for others,
/// until it is clear which of them it is. There is one at most: another key decides
/// it, or waits with it.
#[derive(Debug)]
pub(super) struct Waiting {
    key: Key,
    pub(super) gestures: Gestures,
    /// Hotkeys use it as a modifier.
    leads: bool,
    /// The modifiers held when it went down.
    with: Vec<Key>,
    /// Let go once: a second tap may follow.
    tapped: bool,
    /// Decided by then, whatever happens.
    pub(super) until: Instant,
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
pub(super) struct Leader {
    pub(super) key: Key,
    /// What it does when let go without another key.
    tap: Option<Bound>,
    /// The modifiers held when it went down. Later ones are for something else.
    with: Vec<Key>,
    /// It has done something by now, so letting go does nothing more.
    used: bool,
}

/// Starts, or does at once, what a key is bound to.
type Does = fn(&mut Engine, Key, Option<&Bound>, Instant) -> Vec<Step>;

impl Engine {
    /// Finds out about the keys that went down before, now that something happens to this
    /// one. Tells what they do, and whether this one has to wait, too.
    pub(super) fn settle(&mut self, key: Key, press: Press, now: Instant) -> (Vec<Step>, bool) {
        let mut steps = self.due(now);
        while let Some(verdict) = self.weigh(key, press) {
            if verdict == Verdict::Wait {
                steps.extend(self.put_off(key, press, now));
                return (steps, true);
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
        (steps, false)
    }

    /// Decides about a key that has waited long enough.
    pub(super) fn due(&mut self, now: Instant) -> Vec<Step> {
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
    pub(super) fn decide(&mut self, typed: bool, now: Instant) -> Vec<Step> {
        let Some(waiting) = self.waiting.take() else {
            return Vec::new();
        };
        let (key, Gestures { tap, hold, .. }) = (waiting.key, &waiting.gestures);
        let mut steps = if waiting.tapped {
            self.tap(key, tap.as_ref(), now)
        } else if typed {
            self.begin(key, tap.as_ref(), now)
        } else if waiting.leads {
            self.lead(&waiting, now)
        } else {
            self.begin(key, hold.as_ref().or(tap.as_ref()), now)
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

    /// Holds a key for others from now on.
    fn lead(&mut self, waiting: &Waiting, now: Instant) -> Vec<Step> {
        let (key, Gestures { tap, hold, .. }) = (waiting.key, &waiting.gestures);
        // Held for another key, it does nothing else, or a quick press would do both.
        // As Ctrl or the like it may be for more keys to come.
        let paired = waiting.then.iter().any(|(it, ..)| self.pairs(key, *it));
        let modifier = |bound: &Bound| matches!(bound, Bound::Remap(to) if to.modifier().is_some());
        let hold = hold.as_ref().filter(|bound| !paired || modifier(bound));
        self.leaders.push(Leader {
            key,
            tap: tap.clone(),
            with: waiting.with.clone(),
            used: hold.is_some(),
        });
        self.held.insert(key, Held::Swallowed);
        hold.map_or(Vec::new(), |hold| self.begin(key, Some(hold), now))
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
    pub(super) fn by_itself(&mut self, leader: &Leader, act: Does, now: Instant) -> Vec<Step> {
        let mut later = self.modifiers(Held::seen_as);
        later.retain(|(_, key)| leader.tap.is_none() && !leader.with.contains(key));
        let all = |press| later.iter().map(move |(seen, _)| Step::Key(*seen, press));
        let mask = self.mask().filter(|_| !later.is_empty());
        let mut steps: Vec<Step> = mask.clone().into_iter().chain(all(Press::Up)).collect();
        steps.extend(act(self, leader.key, leader.tap.as_ref(), now));
        steps.extend(all(Press::Down).chain(mask));
        steps
    }

    /// Holds a key for others no longer. Returns it when it has done nothing yet.
    pub(super) fn end_leading(&mut self, key: Key) -> Option<Leader> {
        let at = self.leaders.iter().position(|leader| leader.key == key)?;
        Some(self.leaders.remove(at)).filter(|leader| !leader.used)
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

    fn pairs(&self, with: Key, key: Key) -> bool {
        !self.resting && self.profiles.pairs(&self.front, with, key)
    }

    /// Does what a key does when tapped twice, if this is the second time.
    pub(super) fn second_tap(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        let first = self.waiting.take_if(|waiting| waiting.key == key)?;
        let bound = first.gestures.double?;
        Some(self.begin(key, Some(&bound), now))
    }

    /// Starts what a key does, or has it wait until that is clear. `None` for a key that
    /// is only what it is.
    pub(super) fn go_down(&mut self, key: Key, now: Instant) -> Option<Vec<Step>> {
        let together = self.together(key);
        let together = together.map(|(leader, gestures)| (leader, gestures.clone()));
        let (gestures, leads) = match together {
            Some((leader, gestures)) => {
                self.leaders[leader].used = true;
                (gestures, false)
            }
            None => {
                let mods = self.mods(None);
                let leads = !self.resting && self.profiles.leads(&self.front, mods, key);
                let own = self.binding(Combo::plain(mods, key)).cloned();
                match (own, leads) {
                    (own, true) => (without_press(own.unwrap_or_default()), true),
                    (own, false) => (own?, false),
                }
            }
        };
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

    /// The undecided key was let go in time: it was tapped.
    pub(super) fn let_go(&mut self, now: Instant) -> Vec<Step> {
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
    pub(super) fn tap(&mut self, key: Key, bound: Option<&Bound>, now: Instant) -> Vec<Step> {
        let mut steps = self.begin(key, bound, now);
        if let Some(held) = self.held.remove(&key) {
            steps.extend(held.end(key));
        }
        steps.extend(self.restore());
        steps
    }
}

/// What another profile has a key do at once has to wait, too, when it is held for others.
fn without_press(mut gestures: Gestures) -> Gestures {
    let press = gestures.press.take();
    let later = match press {
        // Nobody can talk in a tap.
        Some(Bound::Talk(_)) => &mut gestures.hold,
        _ => &mut gestures.tap,
    };
    *later = later.take().or(press);
    gestures
}
