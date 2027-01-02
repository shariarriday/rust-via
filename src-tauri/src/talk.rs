//! The microphone while a key is held: push to talk, and muting for a cough.
//!
//! The engine says what the keys want, and a thread of its own does it. So neither a macro
//! that waits nor a sound service that hangs makes it forget that a key was let go: it goes
//! on trying until the microphone is as it should be.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use crate::actions::{Act, Switch, Turn};
use crate::label::Told;
use crate::{lock, platform, store};

/// How long to wait before trying again. Each time it is that much longer, up to a point.
const RETRY: Duration = Duration::from_secs(1);
const LONGEST: u32 = 10;
/// After this long without an answer, the user hears about it.
const PATIENCE: Duration = Duration::from_secs(4);

/// What a key does to the microphone while it is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Talk {
    /// Push to talk: on, and off afterwards, however it was before.
    On,
    /// Muted, and as before afterwards.
    Off,
}

impl Talk {
    /// As the settings file calls it.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "push" => Some(Self::On),
            "mute" => Some(Self::Off),
            _ => None,
        }
    }
}

/// What the keys want of the microphone now.
#[derive(Debug, Clone, Copy, Default)]
struct Wanted {
    held: Option<Talk>,
    /// It was held to talk, maybe for too short a time to be seen.
    talked: bool,
    /// How often `held` has changed, to tell a new wish from the same one.
    changes: u64,
}

#[derive(Debug, Default)]
struct State {
    wanted: Wanted,
    /// Since when something is still to be done.
    due: Option<Instant>,
    problem: Option<String>,
    /// The app quits, so nothing more begins.
    closed: bool,
}

/// Where the engine leaves word. It is never locked for longer than that takes.
#[derive(Debug, Default)]
pub struct Button {
    state: Mutex<State>,
    changed: Condvar,
}

impl Button {
    /// Notes what the keys that are held want. Without any, the microphone goes back.
    pub fn hold(&self, held: Option<Talk>) {
        let mut state = lock(&self.state);
        let held = held.filter(|_| !state.closed);
        if state.wanted.held == held {
            return;
        }
        state.wanted.held = held;
        state.wanted.talked |= held == Some(Talk::On);
        state.wanted.changes += 1;
        state.due.get_or_insert_with(Instant::now);
        self.changed.notify_all();
    }

    /// Lets go for good, and waits until that is done, but not for ever.
    pub fn close(&self) {
        lock(&self.state).closed = true;
        self.hold(None);
        let is_due = |state: &mut State| state.due.is_some();
        let mut state = lock(&self.state);
        if state.due.is_some() {
            // It may be waiting to try again, for longer than there is time now.
            state.wanted.changes += 1;
            self.changed.notify_all();
        }
        drop(self.changed.wait_timeout_while(state, PATIENCE, is_due));
    }

    /// Why the microphone may not be as the keys want it.
    pub fn problem(&self) -> Option<String> {
        let state = lock(&self.state);
        let hangs = state.due.is_some_and(|since| since.elapsed() > PATIENCE);
        let silent = || complaint(state.wanted.held, "the sound service does not answer");
        state.problem.clone().or_else(|| hangs.then(silent))
    }

    #[cfg(test)]
    pub fn held(&self) -> Option<Talk> {
        lock(&self.state).wanted.held
    }

    /// Waits for another wish than the one `seen` last, or for this long.
    fn next(&self, seen: Wanted, time: Duration) -> Wanted {
        let same = |state: &mut State| state.wanted.changes == seen.changes;
        let waited = self
            .changed
            .wait_timeout_while(lock(&self.state), time, same);
        waited
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0
            .wanted
    }

    /// Notes how a try went. What the keys want since then is still to be done.
    fn tried(&self, wanted: Wanted, problem: Option<String>) {
        let mut state = lock(&self.state);
        state.problem = problem;
        if state.problem.is_none() && state.wanted.changes == wanted.changes {
            state.wanted.talked = false;
            state.due = None;
        }
        self.changed.notify_all();
    }
}

fn complaint(held: Option<Talk>, why: &str) -> String {
    let what = match held {
        Some(Talk::On) => "The microphone could not be turned on",
        Some(Talk::Off) => "The microphone could not be muted",
        None => "The microphone may still be on",
    };
    format!("{what}: {why}")
}

/// The computer's microphones, by what the system calls them.
pub trait Microphones {
    /// Those programs use. There can be one for calls and one for everything else.
    fn usual(&self) -> Result<Vec<String>>;
    fn is_muted(&self, id: &str) -> Result<bool>;
    /// Mutes it or turns it on, and tells whether it is there.
    fn mute(&self, id: &str, muted: bool) -> Result<bool>;
}

/// Those of this computer.
pub struct Computer;

impl Microphones for Computer {
    fn usual(&self) -> Result<Vec<String>> {
        platform::usual_microphones()
    }

    fn is_muted(&self, id: &str) -> Result<bool> {
        platform::is_muted(id)
    }

    fn mute(&self, id: &str, muted: bool) -> Result<bool> {
        platform::mute_microphone(id, muted)
    }
}

/// The microphones to be muted once a key is let go, in a file: should the app be killed
/// before that, it mutes them at its next start.
pub struct Note(pub PathBuf);

impl Note {
    fn read(&self) -> BTreeMap<String, bool> {
        let ids: Vec<String> = store::load(&self.0).ok().flatten().unwrap_or_default();
        ids.into_iter().map(|id| (id, true)).collect()
    }

    /// The microphone matters more than this, so nobody hears when it fails.
    fn write(&self, after: &BTreeMap<String, bool>) {
        let to_mute = after.iter().filter(|(_, muted)| **muted);
        let ids: Vec<&String> = to_mute.map(|(id, _)| id).collect();
        let _ = match ids.is_empty() {
            true => fs::remove_file(&self.0).map_err(Into::into),
            false => store::save(&self.0, &ids),
        };
    }
}

/// Does what the keys want, for as long as the app runs. `tell` hears what became of it.
pub fn follow(button: &Button, microphones: impl Microphones, note: Note, tell: impl Fn(Told)) {
    let mut hand = Hand {
        microphones,
        after: note.read(),
        talked: false,
        note,
    };
    // Should this fail, it is tried again below.
    let _ = hand.leave();
    let (mut last, mut failures) = (Wanted::default(), 0);
    loop {
        let pause = match failures {
            0 if last.held.is_some() || hand.after.is_empty() => Duration::MAX,
            0 => RETRY * LONGEST,
            tries => RETRY * tries.min(LONGEST),
        };
        let wanted = button.next(last, pause);
        let (is_new, failed) = (wanted.changes != last.changes, failures > 0);
        if is_new {
            failures = 0;
        }
        last = wanted;
        let problem = hand.turn(wanted).err();
        let problem = problem.map(|error| complaint(wanted.held, &format!("{error:#}")));
        button.tried(wanted, problem.clone());
        match problem {
            Some(problem) => {
                if failures == 0 {
                    tell(Told::Failed(problem));
                }
                failures += 1;
            }
            None => {
                // Letting go after a failure is no news, but success after one is.
                if is_new != failed {
                    // Whoever hears it looks how it is now, not which way it went.
                    tell(Told::Done(Act::Toggle(Switch::Microphone, Turn::Flip)));
                }
                failures = 0;
            }
        }
    }
}

/// Turns microphones on and off, and remembers how to leave them.
struct Hand<M> {
    microphones: M,
    /// Those that keys were held for, and whether each is muted once they are let go. Not
    /// only the one in use: another may take its place meanwhile. One that was unplugged
    /// stays here until it is back.
    after: BTreeMap<String, bool>,
    /// A key was held to talk, so the microphone is off afterwards.
    talked: bool,
    note: Note,
}

impl<M: Microphones> Hand<M> {
    fn turn(&mut self, wanted: Wanted) -> Result<()> {
        self.talked |= wanted.talked;
        if wanted.held.is_none() && !self.talked {
            return self.leave();
        }
        let usual = self.microphones.usual()?;
        for id in &usual {
            if self.talked {
                self.after.insert(id.clone(), true);
            } else if !self.after.contains_key(id) {
                let muted = self.microphones.is_muted(id)?;
                self.after.insert(id.clone(), muted);
            }
        }
        let Some(talk) = wanted.held else {
            self.talked = false;
            return self.leave();
        };
        // One that fails does not hold up the others.
        let mute = |id: &String| self.microphones.mute(id, talk == Talk::Off);
        let tried: Vec<_> = usual.iter().map(mute).collect();
        // Afterwards, as it takes a moment, and the user is talking already.
        self.note.write(&self.after);
        let there = tried.into_iter().collect::<Result<Vec<_>>>()?;
        ensure!(there.contains(&true), "there is no microphone");
        Ok(())
    }

    /// Leaves them as they should be without a key. One that fails does not hold up the
    /// others.
    fn leave(&mut self) -> Result<()> {
        if self.after.is_empty() {
            return Ok(());
        }
        let mut failure = None;
        self.after.retain(|id, muted| {
            let there = self.microphones.mute(id, *muted);
            let done = matches!(there, Ok(true));
            failure = failure.take().or(there.err());
            !done
        });
        self.note.write(&self.after);
        failure.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread;

    use anyhow::bail;

    use super::*;

    /// A computer with microphones, of which one is in use.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Sound>>);

    /// A note in a file of its own for each test.
    fn note() -> Note {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("rust-via-talk-{}-{n}.json", std::process::id());
        Note(std::env::temp_dir().join(name))
    }

    #[derive(Default)]
    struct Sound {
        usual: &'static str,
        /// Another one for calls.
        calls: Option<&'static str>,
        muted: BTreeMap<&'static str, bool>,
        /// The service does not answer.
        broken: bool,
    }

    impl Fake {
        fn with(muted: &[(&'static str, bool)]) -> Self {
            Self(Arc::new(Mutex::new(Sound {
                usual: muted[0].0,
                calls: None,
                muted: muted.iter().copied().collect(),
                broken: false,
            })))
        }

        fn change(&self, change: impl FnOnce(&mut Sound)) {
            change(&mut lock(&self.0));
        }

        fn muted(&self, id: &str) -> bool {
            lock(&self.0).muted[id]
        }

        fn ask<T>(&self, answer: impl FnOnce(&mut Sound) -> T) -> Result<T> {
            let mut sound = lock(&self.0);
            ensure!(!sound.broken, "no answer");
            Ok(answer(&mut sound))
        }
    }

    impl Microphones for Fake {
        fn usual(&self) -> Result<Vec<String>> {
            self.ask(|sound| {
                let all = [sound.usual].into_iter().chain(sound.calls);
                all.filter(|id| !id.is_empty()).map(Into::into).collect()
            })
        }

        fn is_muted(&self, id: &str) -> Result<bool> {
            self.ask(|sound| sound.muted[id])
        }

        fn mute(&self, id: &str, muted: bool) -> Result<bool> {
            self.ask(|sound| match sound.muted.get_mut(id) {
                Some(now) => {
                    *now = muted;
                    true
                }
                None => false,
            })
        }
    }

    fn hand(fake: &Fake) -> Hand<Fake> {
        Hand {
            microphones: fake.clone(),
            after: BTreeMap::new(),
            talked: false,
            note: note(),
        }
    }

    impl Hand<Fake> {
        /// Holds keys one after the other, and looks at the first microphone after each.
        fn play(&mut self, id: &str, held: &[Option<Talk>]) -> Vec<bool> {
            let one = |&held: &Option<Talk>| {
                let talked = held == Some(Talk::On);
                let wanted = Wanted {
                    held,
                    talked,
                    changes: 0,
                };
                self.turn(wanted).unwrap();
                self.microphones.muted(id)
            };
            held.iter().map(one).collect()
        }
    }

    const ON: Option<Talk> = Some(Talk::On);
    const OFF: Option<Talk> = Some(Talk::Off);

    #[test]
    fn is_off_after_talking_and_as_before_after_a_cough() {
        for before in [true, false] {
            let play = |held: &[_]| hand(&Fake::with(&[("a", before)])).play("a", held);
            assert_eq!(play(&[ON, None]), [false, true]);
            assert_eq!(play(&[OFF, None]), [true, before]);
            // Both keys at once.
            assert_eq!(play(&[ON, OFF, ON, None]), [false, true, false, true]);
            assert_eq!(play(&[OFF, ON, OFF, None]), [true, false, true, true]);
            // One time says nothing about the next.
            assert_eq!(play(&[OFF, None, ON, None])[2..], [false, true]);
        }
    }

    #[test]
    fn mutes_what_was_talked_into_whatever_is_in_use_by_now() {
        let fake = Fake::with(&[("a", true), ("b", false)]);
        let mut hand = hand(&fake);
        hand.play("a", &[ON]);
        fake.change(|sound| sound.usual = "b");
        hand.play("b", &[None]);
        assert!(fake.muted("a") && fake.muted("b"));

        // Unplugged while it is on, it is muted once it is back.
        fake.change(|sound| sound.usual = "a");
        hand.play("a", &[ON]);
        fake.change(|sound| {
            sound.muted.remove("a");
            sound.usual = "b";
        });
        hand.play("b", &[None, ON, None]);
        fake.change(|sound| _ = sound.muted.insert("a", false));
        assert_eq!(hand.play("a", &[None]), [true]);
        assert!(hand.after.is_empty());
    }

    #[test]
    fn turns_the_one_for_calls_too() {
        let fake = Fake::with(&[("a", true), ("b", false)]);
        fake.change(|sound| sound.calls = Some("b"));
        let mut hand = hand(&fake);
        hand.play("a", &[OFF]);
        assert!(fake.muted("a") && fake.muted("b"));
        hand.play("a", &[None]);
        assert!(fake.muted("a") && !fake.muted("b"), "each as before");
        hand.play("a", &[ON]);
        assert!(!fake.muted("a") && !fake.muted("b"));
        hand.play("a", &[None]);
        assert!(fake.muted("a") && fake.muted("b"));
    }

    #[test]
    fn mutes_what_was_left_on_when_the_app_was_killed() {
        let fake = Fake::with(&[("a", true), ("b", false)]);
        let mut killed = hand(&fake);
        killed.play("a", &[ON]);
        let path = killed.note.0.clone();
        assert!(!fake.muted("a") && path.exists());

        let (tell, told) = channel();
        let (button, microphones, note) = (Button::default(), fake.clone(), Note(path.clone()));
        thread::spawn(move || follow(&button, microphones, note, move |news| _ = tell.send(news)));
        while path.exists() {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(
            fake.muted("a") && !fake.muted("b"),
            "only the one it was for"
        );
        assert!(told.try_recv().is_err(), "nobody did anything just now");

        // After a cough it is on again, as it was before.
        fake.change(|sound| sound.usual = "b");
        let mut hand = hand(&fake);
        hand.play("b", &[OFF]);
        assert!(!hand.note.0.exists());
    }

    #[test]
    fn says_when_there_is_no_microphone() {
        let fake = Fake::with(&[("", false)]);
        let mut hand = hand(&fake);
        let wanted = |held| Wanted {
            held,
            talked: true,
            changes: 0,
        };
        let error = hand.turn(wanted(ON)).unwrap_err();
        assert_eq!(error.to_string(), "there is no microphone");
        assert!(hand.turn(wanted(None)).is_ok(), "nothing to turn off");
    }

    /// The thread at work, and what it tells.
    fn at_work(microphones: impl Microphones + Send + 'static) -> (Arc<Button>, Receiver<Told>) {
        let button = Arc::<Button>::default();
        let (tell, told) = channel();
        let followed = button.clone();
        thread::spawn(move || {
            follow(&followed, microphones, note(), move |news| {
                _ = tell.send(news)
            })
        });
        (button, told)
    }

    fn next(told: &Receiver<Told>) -> Result<(), String> {
        match told.recv_timeout(Duration::from_secs(10)).unwrap() {
            Told::Done(_) => Ok(()),
            Told::Failed(why) => Err(why),
        }
    }

    #[test]
    fn goes_on_trying_until_the_microphone_is_off() {
        let fake = Fake::with(&[("a", true)]);
        let (button, told) = at_work(fake.clone());
        button.hold(ON);
        assert_eq!(next(&told), Ok(()));
        assert!(!fake.muted("a") && button.problem().is_none());

        // The sound service hangs just then.
        fake.change(|sound| sound.broken = true);
        button.hold(None);
        let problem = "The microphone may still be on: no answer";
        assert_eq!(next(&told), Err(problem.into()));
        assert_eq!(button.problem().as_deref(), Some(problem));
        fake.change(|sound| sound.broken = false);
        assert_eq!(next(&told), Ok(()), "without another key");
        assert!(fake.muted("a") && button.problem().is_none());
    }

    #[test]
    fn quitting_does_not_wait_for_the_next_try() {
        let fake = Fake::with(&[("a", true)]);
        let (button, told) = at_work(fake.clone());
        button.hold(ON);
        next(&told).unwrap();
        fake.change(|sound| sound.broken = true);
        button.hold(None);
        next(&told).unwrap_err();
        fake.change(|sound| sound.broken = false);
        let start = Instant::now();
        button.close();
        assert!(fake.muted("a") && start.elapsed() < RETRY / 2);
    }

    #[test]
    fn letting_go_does_not_hide_why_it_failed() {
        let fake = Fake::with(&[("", false)]);
        let (button, told) = at_work(fake.clone());
        button.hold(ON);
        let problem = "The microphone could not be turned on: there is no microphone";
        assert_eq!(next(&told), Err(problem.into()));
        button.hold(None);
        while button.problem().is_some() {
            thread::sleep(Duration::from_millis(1));
        }
        button.close();
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_short_press_turns_it_off_too() {
        let fake = Fake::with(&[("a", false)]);
        let button = Arc::<Button>::default();
        // Over before anybody looks.
        button.hold(ON);
        button.hold(None);
        let (tell, told) = channel();
        let (followed, microphones) = (button.clone(), fake.clone());
        thread::spawn(move || {
            follow(&followed, microphones, note(), move |news| {
                _ = tell.send(news)
            });
        });
        assert_eq!(next(&told), Ok(()));
        assert!(fake.muted("a"));
    }

    /// Takes until the test lets it go on, as a service that hangs.
    struct Slow {
        fake: Fake,
        asked: Sender<bool>,
        go_on: Receiver<()>,
    }

    impl Microphones for Slow {
        fn usual(&self) -> Result<Vec<String>> {
            self.fake.usual()
        }

        fn is_muted(&self, id: &str) -> Result<bool> {
            self.fake.is_muted(id)
        }

        fn mute(&self, id: &str, muted: bool) -> Result<bool> {
            self.asked.send(muted)?;
            if self.go_on.recv().is_err() {
                bail!("the test is over");
            }
            self.fake.mute(id, muted)
        }
    }

    #[test]
    fn a_key_let_go_while_the_service_hangs_counts() {
        let fake = Fake::with(&[("a", true)]);
        let ((asked, asks), (go_on, waits)) = (channel(), channel());
        let (button, _told) = at_work(Slow {
            fake: fake.clone(),
            asked,
            go_on: waits,
        });
        button.hold(ON);
        assert!(!asks.recv().unwrap());
        button.hold(None);
        go_on.send(()).unwrap();
        assert!(asks.recv().unwrap(), "muted as soon as it can be");
        // It may be asked once more, when the app quits before that is done.
        for _ in 0..2 {
            go_on.send(()).unwrap();
        }
        button.close();
        assert!(fake.muted("a"));
    }

    #[test]
    fn quitting_waits_until_it_is_off_and_nothing_begins_after_it() {
        let fake = Fake::with(&[("a", true)]);
        let (button, told) = at_work(fake.clone());
        button.hold(ON);
        next(&told).unwrap();
        button.close();
        assert!(fake.muted("a"));
        button.hold(ON);
        assert_eq!(button.held(), None);
        button.close();
        assert!(fake.muted("a"));
    }

    #[test]
    fn says_when_the_service_does_not_answer() {
        let button = Button::default();
        button.hold(ON);
        button.hold(None);
        assert_eq!(button.problem(), None);
        lock(&button.state).due = Instant::now().checked_sub(PATIENCE * 2);
        assert_eq!(
            button.problem().unwrap(),
            "The microphone may still be on: the sound service does not answer"
        );
    }
}
