//! Hotkeys at work in this app's own window, where they rest otherwise.
//!
//! While its box has the focus, the window asks for them again and again, and gets them for
//! a moment each time. So nobody has to turn anything off: when the window crashes, hangs or
//! is loaded anew, it asks no more, and they rest.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::platform::NO_KEYBOARD;
use crate::profiles::Profile;
use crate::titles::fold;

/// How long they work after each time the window asked. It asks a few times as often
/// (`src/lib/state/trial.svelte.ts`).
pub const LEASE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Trial {
    /// The profile whose app stands in for this one, and until when.
    running: Option<(String, Instant)>,
}

impl Trial {
    /// Goes on for a moment longer. Tells whether it begins, or goes on with another profile.
    pub fn ask(&mut self, profile: &str, now: Instant) -> bool {
        let before = self.running.replace((profile.to_owned(), now + LEASE));
        before.is_none_or(|(name, _)| name != profile)
    }

    /// Whether hotkeys may work in the own window.
    pub fn is_on(&self) -> bool {
        self.running.is_some()
    }

    /// Whether nobody asked in time.
    pub fn is_over(&self, now: Instant) -> bool {
        self.running
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
    }

    /// Tells whether there was anything to end.
    pub fn end(&mut self) -> bool {
        self.running.take().is_some()
    }
}

/// Calls `over` once nobody has `asked` for as long as `lease`, each time again.
pub fn watch(asked: &Receiver<()>, lease: Duration, over: impl Fn()) {
    while asked.recv().is_ok() {
        while asked.recv_timeout(lease).is_ok() {}
        over();
    }
}

/// Why no hotkey can work, wherever it is pressed. `problem` is why keys do not arrive.
/// `keyboard` tells whether the VIA keyboard is there, which matters unless hotkeys work
/// with `any_keyboard`.
pub fn hindrance(problem: Option<String>, keyboard: bool, any_keyboard: bool) -> Option<String> {
    let missing = !keyboard && !any_keyboard;
    problem.or_else(|| missing.then(|| NO_KEYBOARD.into()))
}

/// An app that a profile is for, and words that the title of its window has.
pub fn front_of(profile: &Profile) -> (Option<String>, Option<String>) {
    let words = profile.title_words.first();
    (
        profile.apps.first().cloned(),
        words.map(|words| fold(words)),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    #[test]
    fn lasts_as_long_as_the_window_asks() {
        let mut trial = Trial::default();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        assert!(!trial.is_on() && !trial.is_over(start) && !trial.end());
        assert!(trial.ask("Code", start));
        assert!(!trial.ask("Code", after(900)), "goes on");
        assert!(trial.is_on() && !trial.is_over(after(1800)));
        assert!(trial.is_over(after(1900)));
        assert!(trial.ask("Games", after(1000)), "another profile");
        assert!(trial.end() && !trial.is_on());
        assert!(trial.ask("Games", after(1100)), "begins anew");
    }

    #[test]
    fn notices_that_nobody_asks_any_more() {
        let (ask, asked) = mpsc::channel();
        let (tell, over) = mpsc::channel();
        let lease = Duration::from_millis(200);
        let watcher = thread::spawn(move || watch(&asked, lease, || tell.send(()).unwrap()));
        assert!(
            over.recv_timeout(lease * 2).is_err(),
            "nobody has asked yet"
        );
        for _ in 0..2 {
            ask.send(()).unwrap();
            assert!(over.recv_timeout(Duration::from_secs(5)).is_ok());
        }
        assert!(over.recv_timeout(lease * 2).is_err(), "said once each time");
        drop(ask);
        watcher.join().unwrap();
    }

    #[test]
    fn says_what_keeps_hotkeys_from_working() {
        for any_keyboard in [true, false] {
            assert_eq!(hindrance(None, true, any_keyboard), None);
            let refused = || Some("Key bindings are off: refused".to_owned());
            assert_eq!(hindrance(refused(), true, any_keyboard), refused());
        }
        assert_eq!(hindrance(None, false, true), None);
        let missing = hindrance(None, false, false);
        assert_eq!(missing.as_deref(), Some(NO_KEYBOARD));
    }

    #[test]
    fn stands_in_for_a_window_of_the_profile() {
        let profile = |apps: &[&str], words: &[&str]| Profile {
            apps: apps.iter().map(|&app| app.into()).collect(),
            title_words: words.iter().map(|&words| words.into()).collect(),
            ..Profile::default()
        };
        assert_eq!(front_of(&profile(&[], &[])), (None, None), "every app");
        assert_eq!(
            front_of(&profile(&["Chrome.exe", "firefox"], &[" YouTube ", "Mail"])),
            (Some("Chrome.exe".into()), Some("youtube".into()))
        );
    }
}
