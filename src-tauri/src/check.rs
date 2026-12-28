//! Whether everything works here: one line for each part of the app or the computer that
//! hotkeys, plugins and lights rely on, and what to do where one does not work.
//!
//! Looking does nothing anybody would notice. What only a real key press can tell counts as
//! not checked until there was one, and is then found by itself. Each part is looked at on a
//! thread of its own, so one that hangs holds up no other.

use std::mem;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::device::{DeviceInfo, Refusal};
use crate::lock;

mod parts;
mod uses;
pub use parts::all;

/// After so long a part that has not answered counts as stuck.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Works,
    Fails,
    /// The user has to do something to find out.
    Unchecked,
    /// Nothing needs it, whether or not it would work.
    Unused,
    /// Nobody knows yet.
    Checking,
}

/// Longer help, which the UI has.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Help {
    /// About a keyboard that cannot be opened.
    Access(Refusal),
    /// The udev rule for a keyboard.
    Rule(DeviceInfo),
}

/// How a part does. Whatever the user typed or named has to be in quotes, as in every
/// message: the problem report leaves that out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub state: State,
    pub text: String,
    pub help: Option<Help>,
}

impl Found {
    fn new(state: State, text: impl Into<String>) -> Self {
        let (text, help) = (text.into(), None);
        Self { state, text, help }
    }

    fn works(text: impl Into<String>) -> Self {
        Self::new(State::Works, text)
    }

    fn fails(text: impl Into<String>) -> Self {
        Self::new(State::Fails, text)
    }

    fn unchecked(text: impl Into<String>) -> Self {
        Self::new(State::Unchecked, text)
    }

    fn unused(text: impl Into<String>) -> Self {
        Self::new(State::Unused, text)
    }

    /// It does not work, which only matters when something needs it.
    fn missing(needed: bool, text: impl Into<String>) -> Self {
        match needed {
            true => Self::fails(text),
            false => Self::unused(text),
        }
    }

    fn with(self, help: Option<Help>) -> Self {
        Self { help, ..self }
    }
}

/// How a part does, by its name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub name: &'static str,
    #[serde(flatten)]
    pub found: Found,
}

/// Something to look at. It is told when the user asked.
pub struct Part {
    name: &'static str,
    look: Box<dyn Fn(Instant) -> Found + Send + Sync>,
}

pub struct Checks {
    parts: Vec<Part>,
    round: Mutex<Round>,
}

struct Round {
    begun: Instant,
    /// One for each part.
    slots: Vec<Slot>,
}

#[derive(Default)]
struct Slot {
    found: Option<Found>,
    /// A thread looks at it. While it hangs, no other one is sent after it.
    busy: bool,
}

impl Checks {
    pub fn new(parts: Vec<Part>) -> Arc<Self> {
        let slots = parts.iter().map(|_| Slot::default()).collect();
        let begun = Instant::now();
        Arc::new(Self {
            parts,
            round: Mutex::new(Round { begun, slots }),
        })
    }

    /// Looks at everything anew. `lines` tells what is known so far.
    pub fn start(self: &Arc<Self>) {
        let mut round = lock(&self.round);
        round.begun = Instant::now();
        for i in 0..self.parts.len() {
            round.slots[i].found = None;
            self.look(&mut round, i);
        }
    }

    /// What is known now. What could not be checked yet is looked at once more.
    pub fn lines(self: &Arc<Self>) -> Vec<Line> {
        let mut round = lock(&self.round);
        for i in 0..self.parts.len() {
            let found = round.slots[i].found.as_ref();
            if found.is_some_and(|found| found.state == State::Unchecked) {
                self.look(&mut round, i);
            }
        }
        let late = round.begun.elapsed() > PATIENCE;
        let nothing = |busy: bool| match (busy, late) {
            (false, _) => Found::unchecked("Nobody has looked yet."),
            (true, false) => Found::new(State::Checking, ""),
            (true, true) => Found::fails("It does not answer. Starting the app again may help."),
        };
        let slots = self.parts.iter().zip(&round.slots);
        slots
            .map(|(part, Slot { found, busy })| Line {
                name: part.name,
                found: found.clone().unwrap_or_else(|| nothing(*busy)),
            })
            .collect()
    }

    fn look(self: &Arc<Self>, round: &mut Round, i: usize) {
        if mem::replace(&mut round.slots[i].busy, true) {
            return;
        }
        let (this, begun) = (self.clone(), round.begun);
        thread::spawn(move || {
            let found = Some((this.parts[i].look)(begun));
            let busy = false;
            lock(&this.round).slots[i] = Slot { found, busy };
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc;

    use super::*;

    fn part(name: &'static str, look: impl Fn(Instant) -> Found + Send + Sync + 'static) -> Part {
        let look = Box::new(look);
        Part { name, look }
    }

    fn states(checks: &Arc<Checks>) -> Vec<State> {
        let lines = checks.lines().into_iter();
        lines.map(|line| line.found.state).collect()
    }

    /// Waits until that is so.
    fn becomes(checks: &Arc<Checks>, expected: &[State]) {
        let until = Instant::now() + Duration::from_secs(10);
        while states(checks) != expected {
            assert!(Instant::now() < until, "{:?}", states(checks));
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn one_that_hangs_holds_up_no_other() {
        let (let_go, held) = mpsc::channel::<()>();
        let (held, looks) = (Mutex::new(held), Arc::new(AtomicUsize::new(0)));
        let counted = looks.clone();
        let checks = Checks::new(vec![
            part("Stuck", move |_| {
                counted.fetch_add(1, Ordering::Relaxed);
                let _ = lock(&held).recv();
                Found::works("at last")
            }),
            part("Quick", |_| Found::works("at once")),
        ]);
        assert_eq!(states(&checks), [State::Unchecked; 2]);
        checks.start();
        becomes(&checks, &[State::Checking, State::Works]);
        lock(&checks.round).begun -= PATIENCE;
        assert_eq!(states(&checks), [State::Fails, State::Works]);

        // Asking again sends no second thread after the first.
        checks.start();
        becomes(&checks, &[State::Checking, State::Works]);
        assert_eq!(looks.load(Ordering::Relaxed), 1);
        let_go.send(()).unwrap();
        becomes(&checks, &[State::Works; 2]);
    }

    #[test]
    fn finds_by_itself_what_could_not_be_checked() {
        let came = Arc::new(AtomicBool::new(false));
        let comes = came.clone();
        let checks = Checks::new(vec![part("Keys", move |_| {
            match comes.load(Ordering::Relaxed) {
                true => Found::works("one came"),
                false => Found::unchecked("press one"),
            }
        })]);
        checks.start();
        becomes(&checks, &[State::Unchecked]);
        came.store(true, Ordering::Relaxed);
        becomes(&checks, &[State::Works]);
        // It counts until the user asks again.
        came.store(false, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(states(&checks), [State::Works]);
        checks.start();
        becomes(&checks, &[State::Unchecked]);
    }

    #[test]
    fn tells_the_ui_in_plain_data() {
        let keyboard = DeviceInfo {
            path: "/dev/hidraw3".into(),
            vendor_id: 1,
            product_id: 2,
            name: "NUT65".into(),
            serial: None,
        };
        let found = Found::fails("No").with(Some(Help::Rule(keyboard)));
        let line = Line {
            name: "Keys",
            found,
        };
        assert_eq!(
            serde_json::json!(line),
            serde_json::json!({
                "name": "Keys",
                "state": "fails",
                "text": "No",
                "help": { "rule": {
                    "path": "/dev/hidraw3", "vendorId": 1, "productId": 2, "name": "NUT65",
                    "serial": null
                } },
            })
        );
    }
}
