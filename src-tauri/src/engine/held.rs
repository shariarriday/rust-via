//! What became of a key for as long as it is held.

use super::{Press, Step};
use crate::actions::Act;
use crate::keys::Key;
use crate::talk::Talk;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Held {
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

impl Held {
    /// The key the computer has down for it, if any.
    pub(super) fn seen_as(self, key: Key) -> Option<Key> {
        match self {
            Held::Passed => Some(key),
            Held::Remapped(target) | Held::Alone(target) => Some(target),
            _ => None,
        }
    }

    /// The modifier the user holds, but the computer does not have down.
    pub(super) fn lifted(self, _: Key) -> Option<Key> {
        match self {
            Held::Lifted(modifier) => Some(modifier),
            _ => None,
        }
    }

    /// What letting go does.
    pub(super) fn end(self, key: Key) -> Vec<Step> {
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
