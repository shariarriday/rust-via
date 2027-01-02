//! Wakes a thread that looks at something when there may be something new: a keyboard, or
//! another window in front.

use std::mem;
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::lock;

/// A keyboard is several devices, which come one after the other.
const GATHER: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Bell {
    rung: Mutex<bool>,
    heard: Condvar,
}

impl Bell {
    pub fn ring(&self) {
        *lock(&self.rung) = true;
        self.heard.notify_all();
    }

    /// Waits until it rings, but no longer than this. Tells whether it rang.
    pub fn wait(&self, longest: Duration) -> bool {
        let quiet = |rung: &mut bool| !*rung;
        let waited = self
            .heard
            .wait_timeout_while(lock(&self.rung), longest, quiet);
        mem::take(&mut *waited.unwrap_or_else(|poisoned| poisoned.into_inner()).0)
    }

    /// The same, with all that rings right after it.
    pub fn wait_for_all(&self, longest: Duration) -> bool {
        let rung = self.wait(longest);
        if rung {
            thread::sleep(GATHER);
            *lock(&self.rung) = false;
        }
        rung
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);
    const SHORT: Duration = Duration::from_millis(1);

    #[test]
    fn wakes_whoever_waits() {
        let bell = Arc::new(Bell::default());
        assert!(!bell.wait(SHORT), "nobody rang");
        let (begun, rings) = (Instant::now(), bell.clone());
        let ringing = thread::spawn(move || rings.ring());
        assert!(bell.wait(LONG));
        assert!(begun.elapsed() < LONG / 2);
        ringing.join().unwrap();
        assert!(!bell.wait(SHORT));
    }

    #[test]
    fn what_came_together_is_one_reason_to_look() {
        let bell = Bell::default();
        // While somebody was still looking.
        (0..3).for_each(|_| bell.ring());
        assert!(bell.wait(LONG));
        assert!(!bell.wait(SHORT));
    }

    #[test]
    fn waits_for_what_comes_right_after() {
        let bell = Arc::new(Bell::default());
        assert!(!bell.wait_for_all(SHORT), "nobody rang");
        bell.ring();
        let more = bell.clone();
        let ringing = thread::spawn(move || {
            thread::sleep(GATHER / 10);
            more.ring();
        });
        assert!(bell.wait_for_all(LONG));
        ringing.join().unwrap();
        assert!(!bell.wait(SHORT), "that belongs to it");
    }
}
