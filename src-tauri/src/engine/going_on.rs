//! What goes on for as long as its key is held: louder and quieter. The key's own repeat sets
//! the pace, which the user may have chosen, and whoever carries it out sets the limit.

use std::sync::Arc;

use super::Step;
use crate::actions::Act;
use crate::keys::Key;

#[derive(Debug, Default)]
pub(super) struct GoesOn {
    /// There is one at most, as only the key that went down last repeats.
    held: Option<(Key, Act)>,
    /// Shared with what was asked for last, until that is done.
    under_way: Arc<()>,
}

impl GoesOn {
    /// What a key does as it goes down.
    pub(super) fn begin(&mut self, key: Key, act: Act) -> Step {
        if !act.goes_on() {
            return Step::Later(vec![Step::Act(act)]);
        }
        self.held = Some((key, act.clone()));
        self.ask(act)
    }

    /// The key repeats. That counts for nothing while the last time is still under way, or
    /// it would pile up and go on after the key is let go.
    pub(super) fn repeat(&self, key: Key) -> Option<Step> {
        let (held, act) = self.held.as_ref()?;
        let is_done = Arc::strong_count(&self.under_way) == 1;
        (*held == key && is_done).then(|| self.ask(act.clone()))
    }

    /// The key that is held for it.
    pub(super) fn key(&self) -> Option<Key> {
        self.held.as_ref().map(|(key, _)| *key)
    }

    /// Until a key is pressed for it anew: this one is let go, or what it was pressed for is
    /// not there any more.
    pub(super) fn end(&mut self) {
        self.held = None;
    }

    fn ask(&self, act: Act) -> Step {
        Step::Later(vec![Step::Act(act), Step::Playing(self.under_way.clone())])
    }
}
