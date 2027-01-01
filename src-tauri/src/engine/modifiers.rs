//! The modifiers the user holds, and those that are let go for the computer meanwhile, so
//! that what a shortcut does comes without them.

use std::sync::Arc;

use super::{Engine, Held, Press, Step};
use crate::keys::{Key, Mods};

impl Engine {
    /// Whether modifiers are to be pressed again as soon as nothing goes without them.
    #[cfg(any(windows, test))]
    pub fn has_lifted(&self) -> bool {
        !self.modifiers(Held::lifted).is_empty()
    }

    /// Lets go of the modifiers for the computer, although the user holds them: they
    /// belong to the shortcut, or "Ctrl+M" would type Ctrl+letters.
    pub(super) fn lift(&mut self) -> Vec<Step> {
        let mut steps: Vec<Step> = self.mask().into_iter().collect();
        for (seen, key) in self.modifiers(Held::seen_as) {
            self.held.insert(key, Held::Lifted(seen));
            steps.push(Step::Key(seen, Press::Up));
        }
        steps
    }

    /// Brings back the modifiers that are still held, once nothing goes without them.
    pub(super) fn restore(&mut self) -> Vec<Step> {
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
    pub(super) fn with_lifted(&self, key: Key, press: Press) -> Option<Vec<Step>> {
        let lifted = self.modifiers(Held::lifted);
        if lifted.is_empty() || key.modifier().is_some() {
            return None;
        }
        let all = |press| lifted.iter().map(move |(seen, _)| Step::Key(*seen, press));
        let own = [Step::Key(key, press)];
        Some(all(Press::Down).chain(own).chain(all(Press::Up)).collect())
    }

    /// Taps nothing in particular when Win or Alt could be let go alone.
    pub(super) fn mask(&self) -> Option<Step> {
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
    pub(super) fn modifiers(&self, which: fn(Held, Key) -> Option<Key>) -> Vec<(Key, Key)> {
        let held = self.held.iter();
        let mut found: Vec<(Key, Key)> = held
            .filter_map(|(&key, &held)| Some((which(held, key)?, key)))
            .filter(|(seen, _)| seen.modifier().is_some())
            .collect();
        found.sort_unstable();
        found
    }

    /// The modifiers the user holds, after remapping, not counting one key.
    pub(super) fn mods(&self, without: Option<Key>) -> Mods {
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
