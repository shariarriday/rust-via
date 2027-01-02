//! Windows drops a keyboard hook that answers too late, and has no way to ask whether it did. So
//! the app renews the hook in any case. One that Windows then does not know any more was most
//! likely dropped. Each time is noted here, for the list of what works.

use std::sync::Mutex;
use std::time::Instant;

use crate::lock;

/// How often it seems to have happened since the app started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dropped {
    pub times: u32,
    /// When it was last noticed, and the hook put back.
    pub last: Instant,
}

static DROPPED: Mutex<Option<Dropped>> = Mutex::new(None);

/// `None` while there was no sign of it.
pub fn dropped() -> Option<Dropped> {
    *lock(&DROPPED)
}

#[cfg(any(windows, test))]
pub fn note_dropped() {
    let mut dropped = lock(&DROPPED);
    let times = dropped.map_or(0, |dropped| dropped.times) + 1;
    let last = Instant::now();
    *dropped = Some(Dropped { times, last });
}

/// Whether the answer to a key took so long that Windows may have dropped the hook. It waits
/// 300 ms unless told otherwise. Both are times in milliseconds that start again after 49 days.
#[cfg(any(windows, test))]
pub fn is_late(pressed: u32, answered: u32) -> bool {
    const LATE: i32 = 200;
    answered.wrapping_sub(pressed) as i32 >= LATE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_how_often_the_hook_was_dropped() {
        assert_eq!(dropped(), None);
        let begun = Instant::now();
        note_dropped();
        note_dropped();
        let dropped = dropped().unwrap();
        assert_eq!(dropped.times, 2);
        assert!(dropped.last >= begun);
    }

    #[test]
    fn notices_a_late_answer() {
        assert!(!is_late(1000, 1000) && !is_late(1000, 1199));
        assert!(is_late(1000, 1200));
        assert!(is_late(u32::MAX - 99, 100) && !is_late(u32::MAX, 0));
        assert!(!is_late(1000, 990), "the two clocks may differ a little");
    }
}
