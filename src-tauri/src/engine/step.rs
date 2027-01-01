//! What the engine has done for the user: keys, text and whatever else a hotkey can do.

use std::sync::Arc;
use std::time::Duration;

use crate::actions::Act;
use crate::keys::Key;
use crate::macros::Fill;
use crate::platform;
use crate::text::Change;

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
    /// Does nothing. As long as it exists, the engine knows that what came before it is
    /// still under way.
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
