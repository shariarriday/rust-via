//! Which keys are held for the microphone, and when one counts as let go although nobody
//! saw it come up.

use std::time::Instant;

use super::{Engine, Held, REPEATS};
use crate::profiles::Bound;
use crate::talk::Talk;

impl Engine {
    /// Whether a key holds the microphone.
    #[cfg(any(windows, test))]
    pub fn talks(&self) -> bool {
        self.held_for_microphone().is_some()
    }

    /// Takes the microphone from the keys that hold it, and ends what else goes on, as if
    /// they were let go: nobody may see that they are. They have to be pressed again.
    pub fn stop_talking(&mut self) {
        self.goes_on.end();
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

    pub(super) fn tell_microphone(&self) {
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

    /// A key came up. Linux stops to repeat the one that is still held then.
    pub(super) fn expect_no_repeats(&mut self) {
        for held in self.held.values_mut() {
            if let Held::Talk { repeats, .. } = held {
                *repeats = false;
            }
        }
    }

    /// When a key that holds the microphone counts as let go. Once it repeats, it goes on
    /// doing so until something happens to another key: if it stops, its release went unseen.
    pub(super) fn falls_silent(&self) -> Option<Instant> {
        let (key, last) = self.downs.iter().max_by_key(|(_, at)| **at)?;
        let repeats = matches!(self.held.get(key), Some(Held::Talk { repeats: true, .. }));
        repeats.then(|| *last + REPEATS)
    }
}
