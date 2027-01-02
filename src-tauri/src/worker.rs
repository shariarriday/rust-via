//! Carries out what takes time or can fail, for the keys, scripts and automations that
//! ask for it, and remembers what did not work. Automations have a thread of their own:
//! some wait for a minute, and no key should wait for them.

use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::vec::IntoIter;

use anyhow::{Error, Result};

use crate::actions::Act;
use crate::engine::{Press, Step};
use crate::keys::Key;
use crate::label::Told;
use crate::lock;

/// Automations let others go first during a longer wait. A shorter one is for a program
/// or a window to come, and no other should come in between.
const LONG_WAIT: Duration = Duration::from_secs(5);

/// Who wants something done, to say whose wish failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Asker {
    Key,
    Script,
    /// An automation, by what sets it off.
    Rule(String),
}

impl fmt::Display for Asker {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Key => write!(f, "The last hotkey"),
            Self::Script => write!(f, "What a script asked for"),
            Self::Rule(name) => write!(f, "The automation \"{name}\""),
        }
    }
}

/// Steps that belong together.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub steps: Vec<Step>,
    pub asker: Asker,
}

impl Task {
    /// Whether another app may come to the front because of it.
    pub fn switches_apps(&self) -> bool {
        self.steps.iter().any(switches_apps)
    }
}

fn switches_apps(step: &Step) -> bool {
    match step {
        Step::Wait(_) => false,
        Step::Act(act) => act.switches_apps(),
        // Keys can do anything.
        _ => true,
    }
}

/// An automation under way, or waiting for its turn.
struct Run {
    steps: IntoIter<Step>,
    asker: Asker,
    /// How many pauses there had been when it was set off.
    pauses: usize,
    /// It goes on then.
    at: Instant,
    /// Keys it holds down.
    held: Vec<Key>,
}

/// The tasks to do, and how they went.
pub struct Worker {
    /// For keys and scripts.
    asked: Sender<Task>,
    rules: Sender<Run>,
    news: Arc<News>,
}

struct News {
    /// Hears at once what became of things.
    tell: Box<dyn Fn(Told) + Send + Sync>,
    /// Why the last key or script failed.
    asked: Mutex<Option<String>>,
    /// Why the last automation failed. Nobody was looking, so it is kept apart, and
    /// the next hotkey does not hide it.
    rules: Mutex<Option<String>>,
    /// When an automation last did something that may bring another app to the front.
    switched: Mutex<Option<Instant>>,
    /// How often automations were paused. Those from before the last time stop.
    pauses: Mutex<usize>,
    paused: Condvar,
}

impl News {
    fn new(tell: impl Fn(Told) + Send + Sync + 'static) -> Self {
        Self {
            tell: Box::new(tell),
            asked: Mutex::default(),
            rules: Mutex::default(),
            switched: Mutex::default(),
            pauses: Mutex::default(),
            paused: Condvar::default(),
        }
    }

    fn failure(&self, asker: &Asker) -> &Mutex<Option<String>> {
        match asker {
            Asker::Key | Asker::Script => &self.asked,
            Asker::Rule(_) => &self.rules,
        }
    }

    /// Only the first failure of a task is kept: the others may follow from it.
    fn failed(&self, asker: &Asker, error: &Error) {
        let mut failure = lock(self.failure(asker));
        if failure.is_none() {
            let text = format!("{asker} failed: {error:#}");
            *failure = Some(text.clone());
            (self.tell)(Told::Failed(text));
        }
    }

    /// Nobody looks when an automation does something. For the others, an earlier
    /// failure of the same task matters more.
    fn done(&self, asker: &Asker, act: Act) {
        if !matches!(asker, Asker::Rule(_)) && lock(&self.asked).is_none() {
            (self.tell)(Told::Done(act));
        }
    }

    fn stopped(&self, run: &Run) -> bool {
        *lock(&self.pauses) != run.pauses
    }

    /// Waits, but not beyond a pause.
    fn wait(&self, time: Duration, run: &Run) {
        let pauses = lock(&self.pauses);
        let goes_on = |pauses: &mut usize| *pauses == run.pauses;
        drop(self.paused.wait_timeout_while(pauses, time, goes_on));
    }
}

impl Worker {
    /// Starts to do what is in `todo`, whose other end is `asked`, and automations.
    /// `perform` does one step. It gets a way to report what fails only later, such as
    /// a program that ends with an error. `tell` hears what became of it all.
    pub fn start(
        asked: Sender<Task>,
        todo: Receiver<Task>,
        perform: impl FnMut(Step, Report) -> Result<()> + Clone + Send + 'static,
        tell: impl Fn(Told) + Send + Sync + 'static,
    ) -> Self {
        let news = Arc::new(News::new(tell));
        let hands = Hands {
            news: news.clone(),
            perform,
        };
        let (rules, due) = mpsc::channel();
        let more_hands = hands.clone();
        thread::spawn(move || more_hands.do_in_turn(&due));
        thread::spawn(move || hands.do_in_order(todo));
        Self { asked, rules, news }
    }

    pub fn send(&self, task: Task) {
        if !matches!(task.asker, Asker::Rule(_)) {
            let _ = self.asked.send(task);
            return;
        }
        let _ = self.rules.send(Run {
            steps: task.steps.into_iter(),
            asker: task.asker,
            pauses: *lock(&self.news.pauses),
            at: Instant::now(),
            held: Vec::new(),
        });
    }

    /// Has automations do nothing more, whether they are under way or waiting.
    pub fn stop_automations(&self) {
        *lock(&self.news.pauses) += 1;
        self.news.paused.notify_all();
    }

    /// Notes that something could not even be begun.
    pub fn failed(&self, asker: &Asker, error: &Error) {
        *lock(self.news.failure(asker)) = None;
        self.news.failed(asker, error);
    }

    pub fn problems(&self) -> [Option<String>; 2] {
        [&self.news.asked, &self.news.rules].map(|problem| lock(problem).clone())
    }

    /// When an automation last did something that may bring another app to the front.
    pub fn switched(&self) -> Option<Instant> {
        *lock(&self.news.switched)
    }
}

/// Does the steps on a thread of its own.
#[derive(Clone)]
struct Hands<F> {
    news: Arc<News>,
    perform: F,
}

impl<F: FnMut(Step, Report) -> Result<()>> Hands<F> {
    /// For keys and scripts: one after the other, as they were asked for.
    fn do_in_order(mut self, todo: Receiver<Task>) {
        for Task { steps, asker } in todo {
            self.forget_failure(&steps, &asker);
            for step in steps {
                self.perform(step, &asker);
            }
        }
    }

    /// For automations: one after the other too, but others go on during a long wait.
    fn do_in_turn(mut self, due: &Receiver<Run>) {
        let mut waiting: Vec<Run> = Vec::new();
        loop {
            let next = (0..waiting.len()).min_by_key(|&i| waiting[i].at);
            let left = next.map_or(Duration::MAX, |i| {
                waiting[i].at.saturating_duration_since(Instant::now())
            });
            match (due.recv_timeout(left), next) {
                (Ok(run), _) => {
                    self.forget_failure(run.steps.as_slice(), &run.asker);
                    waiting.push(run);
                }
                (Err(RecvTimeoutError::Timeout), Some(next)) => {
                    let run = waiting.remove(next);
                    waiting.extend(self.go_on(run));
                }
                _ => return,
            }
        }
    }

    /// Goes on until its end, or until a long wait, and then gives it back.
    fn go_on(&mut self, mut run: Run) -> Option<Run> {
        while !self.news.stopped(&run)
            && let Some(step) = run.steps.next()
        {
            match step {
                // Others would type with the keys it holds down.
                Step::Wait(time) if time > LONG_WAIT && run.held.is_empty() => {
                    run.at = Instant::now() + time;
                    return Some(run);
                }
                Step::Wait(time) => self.news.wait(time, &run),
                Step::Key(key, press) => {
                    run.held.retain(|&held| held != key);
                    if press != Press::Up {
                        run.held.push(key);
                    }
                    self.perform(step, &run.asker);
                }
                step => self.perform(step, &run.asker),
            }
        }
        if self.news.stopped(&run) {
            for key in run.held.into_iter().rev() {
                self.perform(Step::Key(key, Press::Up), &run.asker);
            }
        }
        None
    }

    /// The last failure counts until something else works. Keys and waits always do,
    /// which says nothing.
    fn forget_failure(&self, steps: &[Step], asker: &Asker) {
        let can_fail = |step: &Step| step.takes_time() && !matches!(step, Step::Wait(_));
        if steps.iter().any(can_fail) {
            *lock(self.news.failure(asker)) = None;
        }
    }

    fn perform(&mut self, step: Step, asker: &Asker) {
        let switches = matches!(asker, Asker::Rule(_)) && switches_apps(&step);
        let note = |news: &News| {
            if switches {
                *lock(&news.switched) = Some(Instant::now());
            }
        };
        // Twice, as it may take long.
        note(&self.news);
        let report = Report(self.news.clone(), asker.clone());
        let act = match &step {
            Step::Act(act) => Some(act.clone()),
            _ => None,
        };
        match ((self.perform)(step, report), act) {
            (Err(error), _) => self.news.failed(asker, &error),
            (Ok(()), Some(act)) => self.news.done(asker, act),
            _ => {}
        }
        note(&self.news);
    }
}

/// Tells, after the step is done, that it failed after all.
pub struct Report(Arc<News>, Asker);

impl Report {
    /// Whether somebody has pressed a key for it, and so is at the computer.
    pub fn is_by_key(&self) -> bool {
        self.1 == Asker::Key
    }

    pub fn failed(self, error: &Error) {
        self.0.failed(&self.1, error);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use anyhow::bail;

    use super::*;
    use crate::actions::Names;
    use crate::macros;

    /// A worker that can run everything but "bad", and learns about "late" only later.
    /// It tells which texts it typed, and which keys it let go of.
    struct Desk {
        worker: Worker,
        typed: Receiver<String>,
        late: Receiver<Report>,
        told: Receiver<Told>,
    }

    fn rule() -> Asker {
        Asker::Rule("at 09:00".into())
    }

    impl Desk {
        fn new() -> Self {
            let ((asked, todo), (tell, typed), (later, late)) = (channel(), channel(), channel());
            let (hear, told) = channel();
            let perform = move |step, report| {
                match step {
                    Step::Act(Act::Run(name)) if name == "bad" => bail!("bad is bad"),
                    Step::Act(Act::Run(name)) if name == "late" => later.send(report)?,
                    Step::Text(text) => tell.send(text)?,
                    Step::Key(key, Press::Up) => tell.send(format!("{key:?}"))?,
                    _ => {}
                }
                Ok(())
            };
            Self {
                worker: Worker::start(asked, todo, perform, move |news| _ = hear.send(news)),
                typed,
                late,
                told,
            }
        }

        fn send(&self, asker: Asker, text: &str) {
            let steps = macros::parse(text, &Names::default()).unwrap();
            self.worker.send(Task { steps, asker });
        }

        fn typed(&self) -> String {
            self.typed.recv_timeout(Duration::from_secs(10)).unwrap()
        }

        /// Runs programs in one task, and returns what is wrong then.
        fn run(&self, asker: Asker, programs: &[&str]) -> [Option<String>; 2] {
            let run = |name: &&str| format!("{{do run {name}}}");
            let text: String = programs.iter().map(run).collect();
            self.send(asker, &(text + "done"));
            self.typed();
            self.worker.problems()
        }

        /// What was told since the last time, with only the names of programs that ran.
        fn told(&self) -> Vec<String> {
            let text = |told| match told {
                Told::Done(Act::Run(name)) => name,
                Told::Done(act) => format!("{act:?}"),
                Told::Failed(why) => why,
            };
            self.told.try_iter().map(text).collect()
        }
    }

    #[test]
    fn only_keys_tell_of_somebody_at_the_computer() {
        let desk = Desk::new();
        // All the same macro.
        for (asker, is_by_key) in [(Asker::Key, true), (Asker::Script, false), (rule(), false)] {
            desk.run(asker, &["late"]);
            assert_eq!(desk.late.recv().unwrap().is_by_key(), is_by_key);
        }
    }

    #[test]
    fn tells_what_became_of_it() {
        let desk = Desk::new();
        desk.run(Asker::Key, &["one", "two"]);
        assert_eq!(desk.told(), ["one", "two"]);
        // What comes after a failure must not hide it.
        desk.run(Asker::Script, &["one", "bad", "two", "bad"]);
        assert_eq!(
            desk.told(),
            ["one", "What a script asked for failed: bad is bad"]
        );
        desk.run(Asker::Key, &["late"]);
        assert_eq!(desk.told(), ["late"]);
        desk.late.recv().unwrap().failed(&anyhow::anyhow!("gone"));
        assert_eq!(desk.told(), ["The last hotkey failed: gone"]);

        // Automations are heard of only when they fail.
        desk.run(rule(), &["one", "bad"]);
        assert_eq!(
            desk.told(),
            ["The automation \"at 09:00\" failed: bad is bad"]
        );
        desk.worker
            .failed(&Asker::Script, &anyhow::anyhow!("no such value"));
        assert_eq!(
            desk.told(),
            ["What a script asked for failed: no such value"]
        );
    }

    #[test]
    fn a_later_step_does_not_hide_a_failure() {
        let desk = Desk::new();
        let bad = Some("The last hotkey failed: bad is bad".to_owned());
        assert_eq!(desk.run(Asker::Key, &["bad", "good"])[0], bad);
        assert_eq!(desk.run(Asker::Key, &[])[0], bad, "only typing");
        assert_eq!(desk.run(Asker::Key, &["good"]), [None, None]);
        // There, some characters are pasted, which can fail. So it says something when it works.
        #[cfg(target_os = "linux")]
        {
            desk.run(Asker::Key, &["bad"]);
            desk.send(Asker::Key, "é");
            assert_eq!(desk.typed(), "é");
            assert_eq!(desk.worker.problems()[0], None);
        }
        let script = desk.run(Asker::Script, &["good", "bad"]);
        assert!(script[0].as_ref().unwrap().starts_with("What a script"));
    }

    #[test]
    fn a_hotkey_does_not_hide_the_failure_of_an_automation() {
        let desk = Desk::new();
        let failed = desk.run(rule(), &["bad"]);
        let text = "The automation \"at 09:00\" failed: bad is bad".to_owned();
        assert_eq!(failed, [None, Some(text)]);
        assert_eq!(desk.run(Asker::Key, &["good"]), failed);
        assert_eq!(desk.run(rule(), &["good"]), [None, None]);
    }

    #[test]
    fn hears_later_about_programs_that_failed() {
        let desk = Desk::new();
        assert_eq!(desk.run(Asker::Key, &["late", "good"])[0], None);
        let error = anyhow::anyhow!("no such program");
        desk.late.recv().unwrap().failed(&error);
        let problem = desk.worker.problems()[0].clone().unwrap();
        assert_eq!(problem, "The last hotkey failed: no such program");
    }

    #[test]
    fn nobody_waits_for_an_automation_that_waits() {
        let desk = Desk::new();
        desk.send(rule(), "a{60000}b");
        assert_eq!(desk.typed(), "a");
        // Another one has its turn, but not during a short wait.
        desk.send(rule(), "c{100}d");
        desk.send(rule(), "e{5000}f");
        assert_eq!([(); 3].map(|()| desk.typed()), ["c", "d", "e"]);
        desk.send(Asker::Key, "key");
        assert_eq!(desk.typed(), "key");
    }

    #[test]
    fn a_pause_stops_automations_and_lets_go_of_their_keys() {
        let desk = Desk::new();
        desk.send(rule(), "a{60000}b");
        desk.send(rule(), "{+KC_LCTL}{KC_C}{+KC_LSFT}c{60000}d");
        desk.send(rule(), "e");
        assert_eq!(desk.typed(), "a");
        assert_eq!(desk.typed(), format!("{:?}", Key::parse("C").unwrap()));
        assert_eq!(desk.typed(), "c");
        desk.worker.stop_automations();
        for held in ["LSFT", "LCTL"] {
            assert_eq!(desk.typed(), format!("{:?}", Key::parse(held).unwrap()));
        }
        // Whatever comes after the pause is done, and nothing from before it.
        desk.send(rule(), "f");
        assert_eq!(desk.typed(), "f");
        assert!(desk.typed.try_recv().is_err());
    }

    #[test]
    fn knows_when_automations_may_have_switched_apps() {
        let desk = Desk::new();
        desk.run(Asker::Key, &["good"]);
        assert_eq!(desk.worker.switched(), None);
        let before = Instant::now();
        desk.run(rule(), &["good"]);
        assert!(desk.worker.switched().unwrap() >= before);

        let task = |text: &str| Task {
            steps: macros::parse(text, &Names::default()).unwrap(),
            asker: rule(),
        };
        assert!(task("{50}{do open a}").switches_apps() && task("a").switches_apps());
        assert!(!task("{50}{do volume 40}").switches_apps());
    }
}
