//! Automations: "when this happens, do that", without a key. Pure logic: it is told
//! what the world looks like and when, and returns what to do about changes.

use std::fmt;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::actions::{Act, Action, Move, Power};
use crate::engine::Step;
use crate::platform::{self, Clock};
use crate::profiles::app_id;
use crate::worker::{Asker, Task};

/// An app counts as in front after this long: switching shows others for a moment.
const APP_STAYS: Duration = Duration::from_millis(400);
/// The same for the keyboard, which may be gone for a moment when the computer wakes up.
const KEYBOARD_STAYS: Duration = Duration::from_secs(3);
/// Programs try out the microphone when they start, which is no call yet.
const CALL_BEGINS: Duration = Duration::from_secs(2);
/// One that drops for a few seconds, or changes the microphone, is the same call.
const CALL_ENDS: Duration = Duration::from_secs(10);
/// For this long after an automation that opens or moves something, other apps come to
/// the front because of it, not because of the user: programs can take their time.
const ECHO: Duration = Duration::from_secs(10);
/// Nobody looked for this long: the computer was asleep.
const ASLEEP: Duration = Duration::from_secs(5);
/// For this long after waking up, the computer may still lock itself, and find its
/// keyboard again.
const WAKES: Duration = Duration::from_secs(10);
/// Minutes the clock may be set back, for winter time, without them counting twice.
const SET_BACK: i64 = 120;

/// What to do when something happens, such as
/// `{ "trigger": { "on": "appFront", "app": "zoom" }, "action": "volume", "value": "40" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub trigger: Trigger,
    pub action: Action,
    pub value: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "camelCase")]
pub enum Trigger {
    /// A time of day, such as `09:00`, on these days of the week.
    Time {
        at: String,
        #[serde(default = "every_day")]
        days: Vec<Day>,
    },
    /// The app comes to the front.
    AppFront {
        app: String,
    },
    /// Another app takes its place.
    AppLeft {
        app: String,
    },
    Locked,
    Unlocked,
    /// The keyboard.
    Plugged,
    Unplugged,
    /// A program begins to listen to the microphone, or none does any more.
    CallBegan,
    CallEnded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Day {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

const WEEK: [Day; 7] = [
    Day::Mon,
    Day::Tue,
    Day::Wed,
    Day::Thu,
    Day::Fri,
    Day::Sat,
    Day::Sun,
];

fn every_day() -> Vec<Day> {
    WEEK.to_vec()
}

/// What sets it off, to tell automations apart in messages.
impl fmt::Display for Trigger {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Time { at, .. } => write!(f, "at {at}"),
            Self::AppFront { app } => write!(f, "when {app} comes to the front"),
            Self::AppLeft { app } => write!(f, "when {app} leaves the front"),
            Self::Locked => write!(f, "when the computer is locked"),
            Self::Unlocked => write!(f, "when the computer is unlocked"),
            Self::Plugged => write!(f, "when the keyboard is plugged in"),
            Self::Unplugged => write!(f, "when the keyboard is unplugged"),
            Self::CallBegan => write!(f, "when a call begins"),
            Self::CallEnded => write!(f, "when a call ends"),
        }
    }
}

/// What just happened.
#[derive(Debug, Clone, PartialEq)]
enum Event {
    /// A minute of the day began.
    Minute(u16, Day),
    /// An app, by its `app_id`.
    Front(String),
    Left(String),
    Locked(bool),
    Plugged(bool),
    Call(bool),
}

impl Trigger {
    fn check(&self) -> Result<()> {
        match self {
            Self::Time { at, days } => {
                platform::minutes(at).with_context(|| format!("\"{at}\" is not a time"))?;
                ensure!(!days.is_empty(), "choose at least one day");
            }
            Self::AppFront { app } | Self::AppLeft { app } => {
                ensure!(!app_id(app).is_empty(), "choose the app");
            }
            _ => {}
        }
        Ok(())
    }

    fn is(&self, event: &Event) -> bool {
        match (self, event) {
            (Self::Time { at, days }, Event::Minute(now, day)) => {
                platform::minutes(at) == Some(*now) && days.contains(day)
            }
            (Self::AppFront { app }, Event::Front(now)) => app_id(app) == *now,
            (Self::AppLeft { app }, Event::Left(before)) => app_id(app) == *before,
            (Self::Locked, Event::Locked(locked)) => *locked,
            (Self::Unlocked, Event::Locked(locked)) => !locked,
            (Self::Plugged, Event::Plugged(there)) => *there,
            (Self::Unplugged, Event::Plugged(there)) => !there,
            (Self::CallBegan, Event::Call(on)) => *on,
            (Self::CallEnded, Event::Call(on)) => !on,
            _ => false,
        }
    }

    /// Whether it happens again when the user comes back to the computer.
    fn greets(&self) -> bool {
        matches!(self, Self::AppFront { .. } | Self::Unlocked | Self::Plugged)
    }

    fn follows_apps(&self) -> bool {
        matches!(self, Self::AppFront { .. } | Self::AppLeft { .. })
    }
}

/// The automations in use, checked.
#[derive(Debug, Default)]
pub struct Rules(Vec<(Trigger, Vec<Step>)>);

/// What the rules want to know. Looking costs something, so nothing else is read.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Needs {
    pub app: bool,
    pub locked: bool,
    pub keyboard: bool,
    pub microphone: bool,
    pub clock: bool,
}

impl Rules {
    /// `steps` says what an action and its value do.
    pub fn compile(
        rules: &[Rule],
        steps: impl Fn(Action, &str) -> Result<Vec<Step>>,
    ) -> Result<Self> {
        let mut ready = Vec::new();
        for rule in rules {
            let checked = || {
                rule.trigger.check()?;
                let steps = steps(rule.action, &rule.value)?;
                check(&rule.trigger, &steps)?;
                Ok::<_, anyhow::Error>(steps)
            };
            // Checked even when off, so turning it on cannot fail.
            let steps = checked().with_context(|| format!("automation \"{}\"", rule.trigger))?;
            if rule.enabled {
                ready.push((rule.trigger.clone(), steps));
            }
        }
        Ok(Self(ready))
    }

    pub fn needs(&self) -> Needs {
        let any = |wanted: fn(&Trigger) -> bool| self.0.iter().any(|(trigger, _)| wanted(trigger));
        Needs {
            app: any(Trigger::follows_apps),
            locked: any(|t| matches!(t, Trigger::Locked | Trigger::Unlocked)),
            keyboard: any(|t| matches!(t, Trigger::Plugged | Trigger::Unplugged)),
            microphone: any(|t| matches!(t, Trigger::CallBegan | Trigger::CallEnded)),
            clock: any(|t| matches!(t, Trigger::Time { .. })),
        }
    }

    /// Whether any of them types, for which Linux needs a virtual keyboard.
    #[cfg(any(target_os = "linux", test))]
    pub fn press_keys(&self) -> bool {
        self.0
            .iter()
            .any(|(_, steps)| steps.iter().any(Step::types))
    }
}

/// Refuses what goes wrong without somebody who sees what happens.
fn check(trigger: &Trigger, steps: &[Step]) -> Result<()> {
    for step in steps {
        let Step::Act(act) = step else { continue };
        ensure!(
            !matches!(act, Act::Text(_)),
            "only a hotkey can change the selected text: nobody selects any for an automation"
        );
        ensure!(
            !act.flips(),
            "say which way to turn it, on or off: nobody looks how it is then"
        );
        ensure!(
            !matches!(act, Act::Language(name) if name == "next"),
            "choose a keyboard layout: nobody looks which one would be the next"
        );
        ensure!(
            !matches!(act, Act::Window(Move::Cycle(_))),
            "choose one place for the window: nobody looks which one would be the next"
        );
        let leaves = matches!(act, Act::System(Power::Lock | Power::Sleep));
        ensure!(
            !(leaves && trigger.greets()),
            "this would lock the computer or send it to sleep each time you come back to it"
        );
    }
    Ok(())
}

/// What the world looks like now. `None` is what no rule needs.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    /// The app in front, if there is one, by its `app_id`.
    pub app: Option<Option<String>>,
    pub locked: Option<bool>,
    /// Whether there is a keyboard.
    pub keyboard: Option<bool>,
    /// Whether a program listens to the microphone.
    pub listening: Option<bool>,
    pub clock: Option<Clock>,
    /// When an automation last did something that may bring another app to the front.
    pub switched: Option<Instant>,
}

/// Something that counts as changed once it has stayed so for a while.
#[derive(Debug)]
struct Steady<T> {
    now: Option<T>,
    /// What it seems to be, and since when.
    seen: Option<(T, Instant)>,
}

impl<T> Default for Steady<T> {
    fn default() -> Self {
        Self {
            now: None,
            seen: None,
        }
    }
}

impl<T: Clone + PartialEq> Steady<T> {
    /// Returns what it was, what it is, and since when, if that changed. What is seen
    /// first is no change, also after a time when nobody asked.
    fn look(&mut self, seen: Option<T>, at: Instant, stays: Duration) -> Option<(T, T, Instant)> {
        let Some(seen) = seen else {
            *self = Self::default();
            return None;
        };
        let since = match &self.seen {
            Some((same, since)) if *same == seen => *since,
            _ => at,
        };
        self.seen = Some((seen.clone(), since));
        if self.now.as_ref() == Some(&seen) || at.saturating_duration_since(since) < stays {
            return None;
        }
        let before = self.now.replace(seen.clone())?;
        Some((before, seen, since))
    }
}

/// An automation that may have brought another app to the front. It does nothing more
/// until the user has been somewhere else: nobody could stay in an app that opens another
/// one each time, and if that closes by itself, it would never end.
#[derive(Debug)]
struct Spent {
    trigger: Trigger,
    /// The app that was in front, and those that came because of the automation.
    apps: Vec<String>,
}

impl Spent {
    /// Whether it still is, with this app in front. `echo` tells that an automation brought
    /// that there. The first one always counts as such, however long it took to come.
    fn stays(&mut self, app: &str, echo: bool) -> bool {
        let known = self.apps.iter().any(|known| known == app);
        let brought = !known && (echo || self.apps.len() < 2);
        if brought {
            self.apps.push(app.to_owned());
        }
        known || brought
    }
}

/// Remembers how things were, to notice changes.
#[derive(Debug, Default)]
pub struct Watcher {
    app: Steady<Option<String>>,
    locked: Steady<bool>,
    keyboard: Steady<bool>,
    call: Steady<bool>,
    /// The latest minute seen, counted since 1970.
    minute: Option<i64>,
    /// The time of the last look.
    looked: Option<SystemTime>,
    /// When the computer last woke up.
    woke: Option<Instant>,
    /// When an automation last may have brought another app to the front.
    switched: Option<Instant>,
    /// Whether the app in front came because of that.
    echo: bool,
    spent: Vec<Spent>,
}

impl Watcher {
    /// What to do now, given what has changed since the last call. `time` goes on while
    /// the computer sleeps, which `at` does not everywhere.
    pub fn due(&mut self, rules: &Rules, seen: Seen, at: Instant, time: SystemTime) -> Vec<Task> {
        self.notice_sleep(at, time);
        self.switched = self.switched.max(seen.switched);
        let events = self.events(seen, at);
        let due: Vec<(&Trigger, Task)> = events
            .iter()
            .flat_map(|event| rules.0.iter().filter(|(trigger, _)| trigger.is(event)))
            .map(|(trigger, steps)| {
                let steps = steps.clone();
                let asker = Asker::Rule(trigger.to_string());
                (trigger, Task { steps, asker })
            })
            // Whatever only changes the lights or the sound cannot go round in circles.
            .filter(|(trigger, task)| !(task.switches_apps() && self.holds_back(trigger)))
            .collect();
        for (trigger, _) in due.iter().filter(|(_, task)| task.switches_apps()) {
            self.switched = Some(at);
            if trigger.follows_apps() {
                self.spent.push(Spent {
                    trigger: (*trigger).clone(),
                    apps: self.app.now.clone().flatten().into_iter().collect(),
                });
            }
        }
        due.into_iter().map(|(_, task)| task).collect()
    }

    /// Whether an automation that may switch apps has to leave out this one.
    fn holds_back(&self, trigger: &Trigger) -> bool {
        let is_spent = self.spent.iter().any(|spent| spent.trigger == *trigger);
        trigger.follows_apps() && (self.echo || is_spent)
    }

    /// Begins anew after the computer slept: what changed meanwhile was nobody's doing. Only
    /// a call that ended has ended, or what goes with it would never stop.
    fn notice_sleep(&mut self, at: Instant, time: SystemTime) {
        let last = self.looked.replace(time);
        let gap = last.and_then(|last| time.duration_since(last).ok());
        if gap.is_some_and(|gap| gap > ASLEEP) {
            (self.app, self.locked, self.keyboard) = Default::default();
            self.minute = None;
            self.woke = Some(at);
        }
    }

    fn events(&mut self, seen: Seen, at: Instant) -> Vec<Event> {
        let waking = self.woke.is_some_and(|woke| at < woke + WAKES);
        let mut events = Vec::new();
        events.extend(self.minute(seen.clock));
        if let Some((_, locked, _)) = self.locked.look(seen.locked, at, Duration::ZERO)
            && !(locked && waking)
        {
            events.push(Event::Locked(locked));
        }
        let keyboard = seen.keyboard.filter(|_| !waking);
        if let Some((_, there, _)) = self.keyboard.look(keyboard, at, KEYBOARD_STAYS) {
            events.push(Event::Plugged(there));
        }
        let stays = match self.call.now {
            Some(true) => CALL_ENDS,
            _ => CALL_BEGINS,
        };
        if let Some((_, on, _)) = self.call.look(seen.listening, at, stays) {
            events.push(Event::Call(on));
        }
        if seen.app.is_none() {
            // The user may be anywhere by the time somebody looks again.
            self.spent.clear();
        }
        if let Some((before, now, since)) = self.app.look(seen.app, at, APP_STAYS) {
            self.echo = self
                .switched
                .is_some_and(|switched| since < switched + ECHO);
            if let Some(app) = &now {
                self.spent.retain_mut(|spent| spent.stays(app, self.echo));
            }
            events.extend(before.map(Event::Left));
            events.extend(now.map(Event::Front));
        }
        events
    }

    /// The minute that has just begun. Those that went by unseen, while the computer
    /// slept, are left out.
    fn minute(&mut self, clock: Option<Clock>) -> Option<Event> {
        let Some(clock) = clock else {
            self.minute = None;
            return None;
        };
        let (day, minute) = (days_since_1970(clock), clock.minute_of_day());
        let now = day * 24 * 60 + i64::from(minute);
        let last = self.minute;
        if last.is_some_and(|last| (now..=now + SET_BACK).contains(&last)) {
            return None;
        }
        self.minute = Some(now);
        last.filter(|&last| last < now)
            .map(|_| Event::Minute(minute, weekday(day)))
    }
}

/// Days from 1 January 1970, by the calendar in use since 1582.
fn days_since_1970(date: Clock) -> i64 {
    let (year, month) = (i64::from(date.year), i64::from(date.month));
    // Years that begin in March end with the leap day.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leap_days = year / 4 - year / 100 + year / 400;
    // Months from March on take turns with 31 and 30 days, but for July and August.
    let before_month = (153 * month + 2) / 5;
    const FIRST: i64 = 719_469;
    year * 365 + leap_days + before_month + i64::from(date.day) - FIRST
}

fn weekday(day: i64) -> Day {
    // 1970 began on a Thursday.
    WEEK[(day + 3).rem_euclid(7) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Names, Volume};
    use crate::macros;

    fn clock(text: &str) -> Clock {
        let numbers: Vec<u16> = text
            .split(['-', ' ', ':'])
            .map(|part| part.parse().unwrap())
            .collect();
        let [year, month, day, hour, minute] = numbers[..] else {
            panic!("{text}");
        };
        let [month, day, hour, minute] = [month, day, hour, minute].map(|n| n as u8);
        Clock {
            year,
            month,
            day,
            hour,
            minute,
        }
    }

    fn rule(trigger: Trigger, text: &str) -> Rule {
        Rule {
            trigger,
            action: Action::Macro,
            value: text.into(),
            enabled: true,
        }
    }

    fn front(app: &str, text: &str) -> Rule {
        rule(Trigger::AppFront { app: app.into() }, text)
    }

    fn time(at: &str, days: &[Day], text: &str) -> Rule {
        let trigger = Trigger::Time {
            at: at.into(),
            days: days.to_vec(),
        };
        rule(trigger, text)
    }

    fn compile(rules: &[Rule]) -> Result<Rules> {
        Rules::compile(rules, |_, text| macros::parse(text, &Names::default()))
    }

    /// Some rules, and a clock that only moves when told.
    struct Desk {
        rules: Rules,
        watcher: Watcher,
        seen: Seen,
        at: Instant,
        time: SystemTime,
    }

    impl Desk {
        fn new(rules: &[Rule]) -> Self {
            Self {
                rules: compile(rules).unwrap(),
                watcher: Watcher::default(),
                seen: Seen::default(),
                at: Instant::now(),
                time: SystemTime::now(),
            }
        }

        /// As on Linux, where only one of the clocks goes on.
        fn sleep(&mut self) {
            self.time += Duration::from_secs(3600);
        }

        /// What the rules type when things are so for some milliseconds.
        fn after(&mut self, ms: u64, change: impl FnOnce(&mut Seen)) -> String {
            change(&mut self.seen);
            let mut typed = String::new();
            for passed in 0..=ms / 100 {
                let step = Duration::from_millis(if passed == 0 { 0 } else { 100 });
                (self.at, self.time) = (self.at + step, self.time + step);
                let seen = self.seen.clone();
                let due = self.watcher.due(&self.rules, seen, self.at, self.time);
                for step in due.into_iter().flat_map(|task| task.steps) {
                    match step {
                        Step::Text(text) => typed.push_str(&text),
                        Step::Act(Act::Open(app)) => typed.push_str(&format!("open {app} ")),
                        Step::Act(Act::Volume(Volume::To(percent))) => {
                            typed.push_str(&format!("{percent}% "));
                        }
                        other => panic!("{other:?}"),
                    }
                }
            }
            typed
        }

        fn app(&mut self, name: &str, ms: u64) -> String {
            let app = Some(name).filter(|name| !name.is_empty());
            self.after(ms, |seen| seen.app = Some(app.map(app_id)))
        }

        fn clock(&mut self, text: &str) -> String {
            self.after(100, |seen| seen.clock = Some(clock(text)))
        }
    }

    #[test]
    fn knows_the_day_of_the_week() {
        for (date, day) in [
            ("1970-1-1", Day::Thu),
            ("2000-2-29", Day::Tue),
            ("2000-3-1", Day::Wed),
            ("2024-12-31", Day::Tue),
            ("2025-1-1", Day::Wed),
            ("2026-12-27", Day::Sun),
            ("2026-12-28", Day::Mon),
            ("2100-3-1", Day::Mon),
        ] {
            let days = days_since_1970(clock(&format!("{date} 0:0")));
            assert_eq!(weekday(days), day, "{date}");
        }
        assert_eq!(days_since_1970(clock("1970-1-1 0:0")), 0);
        // No day is left out or counted twice, whatever the month and the year.
        let mut last = days_since_1970(clock("1999-12-31 0:0"));
        for year in 2000..=2004 {
            for month in 1..=12 {
                let days = match month {
                    2 => 28 + i32::from(year % 4 == 0),
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                for day in 1..=days {
                    let now = days_since_1970(clock(&format!("{year}-{month}-{day} 0:0")));
                    assert_eq!(now, last + 1, "{year}-{month}-{day}");
                    last = now;
                }
            }
        }
    }

    #[test]
    fn acts_at_a_time_on_the_chosen_days() {
        let mut desk = Desk::new(&[
            time("09:00", &[Day::Mon, Day::Tue], "work "),
            time("09:00", &WEEK, "tea "),
        ]);
        assert_eq!(desk.clock("2026-12-27 8:59"), "");
        assert_eq!(desk.clock("2026-12-27 9:00"), "tea ", "a Sunday");
        assert_eq!(desk.clock("2026-12-27 9:00"), "", "once");
        assert_eq!(desk.clock("2026-12-27 9:01"), "");
        assert_eq!(desk.clock("2026-12-28 8:59"), "");
        assert_eq!(desk.clock("2026-12-28 9:00"), "work tea ", "in order");
    }

    #[test]
    fn leaves_out_times_that_were_missed() {
        let mut desk = Desk::new(&[time("09:00", &WEEK, "tea ")]);
        assert_eq!(desk.clock("2026-12-28 9:00"), "", "started just then");
        assert_eq!(desk.clock("2026-12-29 8:00"), "");
        assert_eq!(desk.clock("2026-12-29 9:30"), "", "slept meanwhile");
        // Set right by the time server just after it began.
        assert_eq!(desk.clock("2026-12-30 9:00"), "tea ");
        assert_eq!(desk.clock("2026-12-30 8:59"), "");
        assert_eq!(desk.clock("2026-12-30 9:00"), "");
        // Set back by much more, it is another time.
        assert_eq!(desk.clock("2026-12-29 8:59"), "");
        assert_eq!(desk.clock("2026-12-29 9:00"), "tea ");
    }

    #[test]
    fn acts_when_apps_come_and_go() {
        let left = Trigger::AppLeft { app: "zoom".into() };
        let mut desk = Desk::new(&[
            front("Zoom.exe", "{do volume 40}"),
            rule(left, "{do volume 10}"),
        ]);
        assert_eq!(desk.app("zoom", 1000), "", "it was there at the start");
        assert_eq!(desk.app("code", 500), "10% ");
        assert_eq!(desk.app("ZOOM.EXE", 300), "", "not yet");
        assert_eq!(desk.app("ZOOM.EXE", 300), "40% ");
        assert_eq!(desk.app("", 200), "");
        assert_eq!(desk.app("ZOOM.EXE", 1000), "", "only for a moment");
        assert_eq!(desk.app("", 1000), "10% ", "nothing in its place");
    }

    #[test]
    fn lets_the_user_go_back_to_an_app_that_opened_another() {
        let mut desk = Desk::new(&[front("zoom", "{do open notes}")]);
        desk.app("mail", 1000);
        assert_eq!(desk.app("zoom", 2000), "open notes ");
        assert_eq!(desk.app("notes", 60_000), "");
        assert_eq!(
            desk.app("zoom", 60_000),
            "",
            "or notes would cover it for ever"
        );
        // So it does when notes close by themselves, and nothing takes their place at first.
        assert_eq!(desk.app("notes", 60_000), "");
        assert_eq!(desk.app("", 1000), "");
        assert_eq!(desk.app("zoom", 60_000), "");

        assert_eq!(desk.app("mail", 1000), "");
        assert_eq!(desk.app("zoom", 2000), "open notes ", "a new visit");
        // What comes along with the program is not the user's doing either.
        assert_eq!(desk.app("splash", 2000), "");
        assert_eq!(desk.app("notes", 60_000), "");
        assert_eq!(desk.app("zoom", 1000), "");
    }

    #[test]
    fn automations_do_not_set_each_other_off() {
        // However long the programs take.
        for ms in [500, 5000, 20_000] {
            let mut desk = Desk::new(&[front("a", "{do open b}"), front("b", "{do open a}")]);
            desk.app("x", 1000);
            assert_eq!(desk.app("a", ms), "open b ");
            let rounds: String = ["b", "a"]
                .repeat(5)
                .iter()
                .map(|to| desk.app(to, ms))
                .collect();
            // At most the second one's first turn, when it cannot be told from the user.
            assert!(["", "open a "].contains(&rounds.as_str()), "{ms}: {rounds}");
        }

        // One that does more after a while is followed until then.
        let mut desk = Desk::new(&[front("b", "{do open a}"), front("c", "{do open a}")]);
        desk.app("x", 60_000);
        let now = desk.at;
        desk.after(100, |seen| seen.switched = Some(now));
        assert_eq!(desk.app("b", 1000), "", "in the seconds after it");
        assert_eq!(desk.app("x", 10_000), "");
        assert_eq!(desk.app("b", 1000), "open a ");
    }

    #[test]
    fn holds_back_no_more_than_it_has_to() {
        let mut desk = Desk::new(&[
            front("zoom", "{do open notes}"),
            front("zoom", "{do volume 40}"),
            front("notes", "{do volume 10}"),
            time("09:00", &WEEK, "{do open mail}"),
        ]);
        desk.app("x", 1000);
        desk.clock("2026-12-28 8:59");
        assert_eq!(desk.app("zoom", 500), "open notes 40% ");
        // The sound cannot bring anything to the front.
        assert_eq!(desk.app("notes", 500), "10% ");
        assert_eq!(desk.app("zoom", 500), "40% ");
        // Neither does a time come round again.
        assert_eq!(desk.clock("2026-12-28 9:00"), "open mail ");
    }

    #[test]
    fn acts_when_the_computer_is_locked_and_the_keyboard_unplugged() {
        let mut desk = Desk::new(&[
            rule(Trigger::Locked, "locked "),
            rule(Trigger::Unlocked, "unlocked "),
            rule(Trigger::Plugged, "plugged "),
            rule(Trigger::Unplugged, "unplugged "),
        ]);
        let mut now = |locked, keyboard, ms| {
            desk.after(ms, |seen| {
                (seen.locked, seen.keyboard) = (Some(locked), Some(keyboard));
            })
        };
        assert_eq!(now(false, false, 1000), "", "the keyboard takes a moment");
        assert_eq!(now(false, true, 5000), "", "at the start");
        assert_eq!(now(true, true, 1000), "locked ");
        assert_eq!(now(true, false, 2000), "", "as after waking up");
        assert_eq!(now(false, true, 5000), "unlocked ");
        assert_eq!(now(false, false, 5000), "unplugged ");
        assert_eq!(now(false, true, 5000), "plugged ");
    }

    #[test]
    fn acts_when_a_call_begins_and_ends() {
        let mut desk = Desk::new(&[
            rule(Trigger::CallBegan, "hello "),
            rule(Trigger::CallEnded, "bye "),
        ]);
        let mut now = |on, ms| desk.after(ms, |seen| seen.listening = Some(on));
        assert_eq!(now(false, 3000), "");
        assert_eq!(now(true, 1000), "", "only trying the microphone");
        assert_eq!(now(false, 3000), "");
        assert_eq!(now(true, 3000), "hello ");
        assert_eq!(now(false, 9000), "", "it dropped for a moment");
        assert_eq!(now(true, 60_000), "");
        assert_eq!(now(false, 11_000), "bye ");
        assert_eq!(now(true, 3000), "hello ", "the next one");

        // Asleep in the middle of it, it has ended after waking up, or goes on.
        desk.sleep();
        let mut now = |on, ms| desk.after(ms, |seen| seen.listening = Some(on));
        assert_eq!(now(false, 20_000), "bye ");
        assert_eq!(now(true, 3000), "hello ");
        desk.sleep();
        let mut now = |on, ms| desk.after(ms, |seen| seen.listening = Some(on));
        assert_eq!(now(true, 20_000), "");

        // One that goes on when the app starts has no beginning, but an end.
        let mut desk = Desk::new(&[
            rule(Trigger::CallBegan, "hello "),
            rule(Trigger::CallEnded, "bye "),
        ]);
        let mut now = |on, ms| desk.after(ms, |seen| seen.listening = Some(on));
        assert_eq!(now(true, 20_000), "");
        assert_eq!(now(false, 11_000), "bye ");
    }

    #[test]
    fn begins_anew_after_a_time_without_looking() {
        let mut desk = Desk::new(&[
            rule(Trigger::Locked, "locked "),
            time("09:00", &WEEK, "tea "),
            front("zoom", "hi "),
        ]);
        let now = |desk: &mut Desk, app: &str, locked, at: &str| {
            desk.after(1000, |seen| {
                seen.app = Some(Some(app.to_owned()));
                (seen.locked, seen.clock) = (Some(locked), Some(clock(at)));
            })
        };
        assert_eq!(now(&mut desk, "code", false, "2026-12-28 8:58"), "");
        // Paused: nothing is read then.
        desk.after(1000, |seen| *seen = Seen::default());
        assert_eq!(now(&mut desk, "zoom", true, "2026-12-28 9:00"), "");
        assert_eq!(now(&mut desk, "zoom", false, "2026-12-28 9:01"), "");
        assert_eq!(now(&mut desk, "zoom", true, "2026-12-28 9:02"), "locked ");
    }

    #[test]
    fn leaves_out_what_changed_while_the_computer_slept() {
        let mut desk = Desk::new(&[
            rule(Trigger::Locked, "locked "),
            rule(Trigger::Unlocked, "unlocked "),
            rule(Trigger::Plugged, "plugged "),
            rule(Trigger::Unplugged, "unplugged "),
            time("09:00", &WEEK, "tea "),
            front("zoom", "hi "),
        ]);
        let now = |desk: &mut Desk, locked, keyboard, ms| {
            desk.after(ms, |seen| {
                (seen.locked, seen.keyboard) = (Some(locked), Some(keyboard));
            })
        };
        desk.app("mail", 1000);
        desk.clock("2026-12-28 8:59");
        assert_eq!(now(&mut desk, false, true, 5000), "");
        desk.sleep();
        assert_eq!(desk.clock("2026-12-28 9:00"), "");
        assert_eq!(desk.app("zoom", 500), "");
        // Some of it happens only then.
        assert_eq!(
            now(&mut desk, true, false, 5000),
            "",
            "or it would sleep again"
        );
        assert_eq!(
            now(&mut desk, false, false, 1000),
            "unlocked ",
            "by the user"
        );
        assert_eq!(now(&mut desk, false, true, 10_000), "");

        assert_eq!(now(&mut desk, true, false, 5000), "locked unplugged ");
        desk.sleep();
        assert_eq!(now(&mut desk, false, true, 20_000), "");
    }

    #[test]
    fn reads_only_what_the_rules_need() {
        let needs = |rules: &[Rule]| compile(rules).unwrap().needs();
        assert_eq!(needs(&[]), Needs::default());
        let app = Needs {
            app: true,
            ..Needs::default()
        };
        assert_eq!(needs(&[front("a", "")]), app);
        let mut off = rule(Trigger::Locked, "");
        off.enabled = false;
        assert_eq!(needs(&[off]), Needs::default());
        let all = needs(&[
            front("a", ""),
            time("09:00", &WEEK, ""),
            rule(Trigger::Unlocked, ""),
            rule(Trigger::Plugged, ""),
            rule(Trigger::CallEnded, ""),
        ]);
        assert!(all.app && all.clock && all.locked && all.keyboard && all.microphone);

        assert!(compile(&[front("a", "hi")]).unwrap().press_keys());
        let acts = compile(&[front("a", "{do volume 40}{50}")]).unwrap();
        assert!(!acts.press_keys());
    }

    #[test]
    fn explains_automations_that_cannot_work() {
        let error = |rule: Rule| format!("{:#}", compile(&[rule]).unwrap_err());
        assert_eq!(
            error(time("25:00", &WEEK, "")),
            "automation \"at 25:00\": \"25:00\" is not a time"
        );
        assert!(error(time("09:00", &[], "")).ends_with("choose at least one day"));
        assert!(error(front(" .exe", "")).ends_with("choose the app"));
        // It could be either way by then.
        let flip = error(rule(Trigger::Locked, "{do toggle rgb}"));
        assert!(flip.starts_with("automation \"when the computer is locked\": say which way"));
        assert!(compile(&[rule(Trigger::Locked, "{do toggle rgb off}")]).is_ok());

        let code = |text: &str| rule(Trigger::AppFront { app: "code".into() }, text);
        assert!(error(code("{do language next}")).contains("nobody looks which one"));
        assert!(compile(&[code("{do language English (US)}")]).is_ok());
        assert!(error(code("{do window left-cycle}")).contains("choose one place"));
        assert!(compile(&[code("{do window left-third}")]).is_ok());
        assert!(error(code("{do text retype}")).contains("only a hotkey"));

        // Nobody could use the computer any more.
        for greeting in [
            Trigger::Unlocked,
            Trigger::Plugged,
            Trigger::AppFront { app: "a".into() },
        ] {
            assert!(error(rule(greeting.clone(), "{do system lock}")).contains("come back"));
            assert!(error(rule(greeting.clone(), "{50}{do system sleep}")).contains("come back"));
            assert!(compile(&[rule(greeting, "{do system screen-off}")]).is_ok());
        }
        assert!(compile(&[time("23:00", &WEEK, "{do system sleep}")]).is_ok());
        assert!(compile(&[rule(Trigger::Unplugged, "{do system lock}")]).is_ok());

        let mut off = rule(Trigger::Locked, "{NOPE}");
        off.enabled = false;
        assert!(error(off).contains("unknown key"), "checked all the same");
    }

    #[test]
    fn reads_what_the_settings_file_says() {
        let text = r#"[
            { "trigger": { "on": "time", "at": "09:00", "days": ["mon", "sun"] },
              "action": "open", "value": "outlook" },
            { "trigger": { "on": "time", "at": "7:05" }, "action": "run", "value": "a" },
            { "trigger": { "on": "appFront", "app": "zoom" },
              "action": "window", "value": "left", "enabled": false },
            { "trigger": { "on": "unlocked" }, "action": "run", "value": "b" },
            { "trigger": { "on": "callBegan" }, "action": "toggle", "value": "awake on" }
        ]"#;
        let rules: Vec<Rule> = serde_json::from_str(text).unwrap();
        let days = vec![Day::Mon, Day::Sun];
        let at = "09:00".into();
        assert_eq!(rules[0].trigger, Trigger::Time { at, days });
        assert!(rules[0].enabled);
        let at = "7:05".into();
        let days = every_day();
        assert_eq!(rules[1].trigger, Trigger::Time { at, days });
        assert!(!rules[2].enabled);
        assert_eq!(rules[3].trigger, Trigger::Unlocked);
        assert_eq!(rules[4].trigger, Trigger::CallBegan);
        let again = serde_json::to_string(&rules).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Rule>>(&again).unwrap(), rules);
    }
}
