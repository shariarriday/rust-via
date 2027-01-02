//! Per-app profiles at work: follows the app in front, asks for its lighting,
//! and carries out what bound keys do.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Error, Result, bail};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt;

use crate::actions::{Act, Action, Wish};
use crate::device::Connection;
use crate::engine::{Engine, Step};
use crate::label::Told;
use crate::lighting::{Lights, Look, Marks};
use crate::listening::{Heard, Listening};
use crate::lock;
use crate::paste::{self, Lender, Writer};
use crate::platform::{self, ANY_KEYBOARD, Foreground, Languages, Presence, Problem, Title};
use crate::profiles::{Config, Matter, Parted, Place, Whole, app_id};
use crate::profiles_file::ProfilesFile;
use crate::rules::{Needs, Seen, Watcher};
use crate::screen::{Displays, Follower, Following};
use crate::talk;
use crate::titles::Titles;
use crate::trial::{self, LEASE, Trial};
use crate::worker::{Asker, Report, Task, Worker};

const POLL: Duration = Duration::from_millis(250);
/// The least time between two looks. Windows that fight for the front change many times a second.
const BREATH: Duration = Duration::from_millis(10);
/// How often to ask whether the computer is locked.
const LOCK_POLL: Duration = Duration::from_secs(1);
const RECENT_APPS: usize = 12;

/// What the profiles are doing now, for the UI.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub paused: bool,
    /// This app's window is in front, so profiles rest: keys pass unchanged
    /// and the keyboard shows its own lighting.
    pub resting: bool,
    /// The last app in front other than this one.
    pub app: Option<String>,
    pub profile: Option<String>,
    /// The user chose to stay with this profile, whatever app is in front.
    pub pinned: bool,
    /// Only the hotkeys of that profile work, and no text shortcuts.
    pub only_own_hotkeys: bool,
    /// The lighting scene shown.
    pub scene: Option<String>,
    /// The keyboard's colour is following the screen.
    pub screen: bool,
    /// Apps seen in front lately, newest first: candidates for a new profile.
    pub recent_apps: Vec<String>,
    /// What happened to the profiles, until the user has read it.
    pub notice: Option<String>,
    /// What keeps profiles from working fully.
    pub problems: Vec<String>,
}

impl Status {
    /// Takes over which profile and scene are in use.
    fn note_profile(&mut self, engine: &Engine) {
        self.profile = engine.profile_name().map(str::to_owned);
        self.pinned = engine.pinned().is_some();
        self.only_own_hotkeys = engine.only_own();
        self.scene = engine.scene().map(str::to_owned);
    }
}

/// What the desktop tells about the window in front, for the list of what works.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sight {
    /// It tells which app it is, even of this one.
    pub app: bool,
    /// Why it does not.
    pub problem: Option<String>,
    /// Whether it tells titles; `None` while nobody has asked.
    pub titles: Option<bool>,
}

/// What plugins look at, too, so that each is looked at once.
pub struct Shared {
    pub listening: Listening,
    pub displays: Displays,
}

pub struct Background {
    /// Hears about each change of the status.
    tell: Box<dyn Fn(&Status) + Send + Sync>,
    config: Mutex<Parted>,
    file: Mutex<ProfilesFile>,
    engine: Arc<Mutex<Engine>>,
    lights: Arc<Lights>,
    /// Shows on the lights what profiles want, and the screen's colour over that.
    follower: Arc<Follower>,
    status: Mutex<Status>,
    keys_problem: Problem,
    /// Carries out what takes time.
    worker: Worker,
    /// No text was selected the last time some was to be changed.
    found_no_text: Arc<AtomicBool>,
    clipboard: Lender,
    /// Changes only while the engine is locked, so that the two always agree.
    trial: Arc<Mutex<Trial>>,
    trial_asked: mpsc::Sender<()>,
    sight: Mutex<Sight>,
}

impl Background {
    /// Starts the profiles in `path`. `act` does what hotkeys ask of the app itself, and
    /// `tell` hears what became of what they do.
    pub fn start(
        app: &AppHandle,
        path: PathBuf,
        keyboard: Arc<Connection>,
        lights: Arc<Lights>,
        Shared {
            listening,
            displays,
        }: Shared,
        act: impl Fn(Act) -> Result<()> + Clone + Send + 'static,
        tell: impl Fn(Told) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let note = talk::Note(path.with_file_name("microphone.json"));
        let (file, loaded) = ProfilesFile::open(path);
        // First launch: the app is meant to keep running, so start it at login.
        if loaded.first && !cfg!(debug_assertions) {
            let _ = app.autolaunch().enable();
        }
        let engine = Arc::<Mutex<Engine>>::default();
        lock(&engine).set_profiles(loaded.compiled);
        let keys_problem = Problem::default();
        let (later, todo) = mpsc::channel();
        let output = platform::watch_keys(
            engine.clone(),
            keyboard.clone(),
            later.clone(),
            keys_problem.clone(),
        );
        let mut writer = Writer::new(output, engine.clone());
        let found_no_text = writer.found_none.clone();
        let clipboard = writer.clipboard.clone();
        let trial = writer.trial.clone();
        let typist = engine.clone();
        let perform = move |step: Step, report: Report| {
            let by_key = report.is_by_key();
            let late = move |error: &Error| report.failed(error);
            lock(&typist).hear_of(&step);
            match step {
                Step::Act(Act::Text(change)) => writer.change(change, late)?,
                Step::Act(wanted) => {
                    let rest = platform::act(wanted, by_key, late)?;
                    rest.map_or(Ok(()), &act)?;
                }
                Step::Text(text) => writer.write(&text, late)?,
                Step::Fill(fill) => writer.fill(fill, late)?,
                step => platform::perform(&mut writer.output, step),
            }
            Ok(())
        };

        let tell = Arc::new(tell);
        let (microphone, told) = (lock(&engine).microphone.clone(), tell.clone());
        // Its own thread, so that nothing comes between a key that is let go and the microphone.
        thread::spawn(move || {
            talk::follow(&microphone, talk::Computer, note, move |news| told(news));
        });

        let shown = lights.clone();
        let show = move |look, resting| shown.set_profile(look, resting);
        let (window, own) = (app.clone(), app.clone());
        let (trial_asked, asked) = mpsc::channel();
        let this = Arc::new(Self {
            tell: Box::new(move |status| _ = window.emit("profiles-status", status)),
            status: Mutex::new(Status {
                paused: loaded.config.works().paused,
                ..Status::default()
            }),
            config: Mutex::new(loaded.config),
            file: Mutex::new(file),
            engine,
            lights,
            follower: Follower::start(displays, show),
            keys_problem,
            worker: Worker::start(later, todo, perform, move |news| tell(news)),
            found_no_text,
            clipboard,
            trial,
            trial_asked,
            sight: Mutex::default(),
        });
        let watcher = this.clone();
        thread::spawn(move || {
            watcher.watch(&keyboard, listening, || crate::main_window_in_front(&own));
        });
        let tried = this.clone();
        thread::spawn(move || trial::watch(&asked, LEASE, || tried.end_overdue_trial()));
        this
    }

    /// Decides about every key, and so sees them all.
    pub fn engine(&self) -> Arc<Mutex<Engine>> {
        self.engine.clone()
    }

    /// Turns off what a key turned on, when the app quits.
    pub fn let_go_of_microphone(&self) {
        let microphone = lock(&self.engine).microphone.clone();
        microphone.close();
    }

    /// Has profiles follow the screen as the screen light does.
    pub fn follow_screen_as(&self, light: impl Fn() -> Following + Send + Sync + 'static) {
        self.follower.follow_as(light);
    }

    /// Has profiles follow the screen as the screen light does from now on.
    pub fn share_screen_light(&self) -> Result<()> {
        let mut all = self.whole();
        all.config.screen.shared = true;
        self.save(all).map(drop)
    }

    /// The last app in front other than this one. The engine knows first.
    pub fn app_in_front(&self) -> Result<String> {
        let app = paste::last_app(&self.engine, &self.trial).or_else(|| self.status().app);
        app.context("this computer does not tell which app is in front")
    }

    /// What the desktop told last about the window in front.
    pub fn sight(&self) -> Sight {
        lock(&self.sight).clone()
    }

    /// Why keys do not reach the app.
    pub fn keys_problem(&self) -> Option<String> {
        lock(&self.keys_problem).clone()
    }

    /// Lets hotkeys work in this app's own window for a moment longer, as they do in the app
    /// of a profile at work. Tells whether they work: not before that window is in front. Fails
    /// when no hotkey can; `keyboard` tells whether the VIA keyboard is there.
    pub fn try_hotkeys(&self, name: &str, keyboard: bool) -> Result<bool> {
        let (app, words) = {
            let config = lock(&self.config);
            let mut all = config.works().profiles.iter();
            let profile = all.find(|profile| profile.name == name);
            trial::front_of(profile.with_context(|| format!("\"{name}\" is not active yet"))?)
        };
        let status = self.status_now();
        if status.paused || !status.resting {
            return Ok(false);
        }
        if let Some(why) = trial::hindrance(self.keys_problem(), keyboard, ANY_KEYBOARD) {
            self.stop_trying();
            bail!(why);
        }
        {
            let mut engine = lock(&self.engine);
            if lock(&self.trial).ask(name, Instant::now()) {
                engine.set_app(app);
                engine.set_words(words);
                engine.set_resting(false);
            }
        }
        let _ = self.trial_asked.send(());
        Ok(true)
    }

    /// Has hotkeys rest in this app's own window again, at once.
    pub fn stop_trying(&self) {
        self.end_trial(Trial::is_on);
    }

    fn end_overdue_trial(&self) {
        self.end_trial(|trial| trial.is_over(Instant::now()));
    }

    fn end_trial(&self, ends: impl FnOnce(&Trial) -> bool) {
        let app = self.status().app;
        let mut engine = lock(&self.engine);
        let mut trial = lock(&self.trial);
        if ends(&trial) && trial.end() {
            engine.set_resting(true);
            // As before: `follow` sets it only when another app comes to the front.
            engine.set_app(app);
            engine.set_words(None);
        }
    }

    /// Everything as the user edits it, also what does not work.
    pub fn config(&self) -> Config {
        lock(&self.config).whole()
    }

    /// The same with what of it is not active.
    pub fn whole(&self) -> Whole {
        let config = lock(&self.config);
        Whole {
            inactive: config.inactive().to_vec(),
            config: config.whole(),
        }
    }

    pub fn works(&self) -> Config {
        lock(&self.config).works().clone()
    }

    /// What keeps each entry of edited profiles from working.
    pub fn matters(&self, edited: &Whole) -> Vec<Matter> {
        edited.matters(&lock(&self.config))
    }

    /// As of the last regular look.
    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    /// The same with what the keys do by now, which may be ahead of it: for whoever is asked
    /// because a key was pressed.
    pub fn status_now(&self) -> Status {
        let mut status = self.status();
        let engine = lock(&self.engine);
        let tries = lock(&self.trial).is_on();
        status.resting = engine.is_resting() || tries;
        // While they rest, the last app and its profile stay.
        if !engine.is_resting() {
            status.note_profile(&engine);
        }
        if !status.resting {
            status.app = engine.app_in_front().map(str::to_owned);
        }
        status
    }

    /// Saves edited profiles, and has all of them work that can. Pausing is left as it is: see
    /// `set_paused`. The UI saves often, so nothing happens when there is nothing new. Tells what
    /// is not active.
    pub fn save(&self, edited: impl Into<Whole>) -> Result<Vec<Place>> {
        let mut edited = edited.into();
        let mut config = lock(&self.config);
        edited.config.paused = config.works().paused;
        let as_before = edited.inactive.is_empty() || edited.inactive == config.inactive();
        let is_known = as_before && edited.config == config.whole();
        if !is_known || !lock(&self.file).is_up_to_date() {
            let next = edited.part(&config);
            let compiled = next.compile()?;
            lock(&self.file).save(&next)?;
            lock(&self.engine).set_profiles(compiled);
            *config = next;
        }
        Ok(config.inactive().to_vec())
    }

    /// The same for what is added at once, by somebody who is not about to finish it.
    pub fn save_finished(&self, edited: Whole) -> Result<Vec<Place>> {
        edited.config.check_added(&lock(&self.config))?;
        self.save(edited)
    }

    /// Pauses or resumes, and saves that. Only then: it has to work on a full disk, too.
    pub fn set_paused(&self, paused: bool) -> Result<()> {
        let mut config = lock(&self.config);
        let mut next = config.clone();
        next.pause(paused);
        let compiled = next.compile()?;
        lock(&self.engine).set_profiles(compiled);
        if paused {
            self.worker.stop_automations();
        }
        self.update_status(|status| status.paused = paused);
        *config = next;
        lock(&self.file).save(&config)
    }

    /// Stays with a profile, whatever app is in front; `None` follows apps again.
    pub fn stay_with(&self, profile: Option<String>) {
        lock(&self.engine).pin(profile);
    }

    /// Stays with a profile, or follows apps again.
    pub fn switch_to(&self, wish: &Wish) {
        let mut engine = lock(&self.engine);
        let next = wish.after(engine.pinned(), &[]);
        engine.pin(next);
    }

    /// Shows a lighting scene, or ends it.
    pub fn show_scene(&self, wish: &Wish) {
        let mut engine = lock(&self.engine);
        let next = wish.after(engine.scene(), &engine.scene_names());
        engine.show_scene(next);
    }

    /// The user knows by now what happened to the profiles.
    pub fn dismiss_notice(&self) {
        lock(&self.file).dismiss_notice();
        self.update_status(|status| status.notice = None);
    }

    /// Puts back what was in the clipboard before something was pasted, as the app quits.
    pub fn give_back_clipboard(&self) {
        self.clipboard.close();
    }

    pub fn found_no_text(&self) -> bool {
        self.found_no_text.load(Ordering::Relaxed)
    }

    /// Does what a script asks for, as a hotkey would: an action and its value.
    pub fn act_for_script(&self, words: &[String]) {
        let steps = parse_action(words)
            .and_then(|(action, value)| lock(&self.config).works().steps(action, &value));
        match steps {
            Ok(steps) => self.worker.send(Task {
                steps,
                asker: Asker::Script,
            }),
            Err(error) => self.worker.failed(&Asker::Script, &error),
        }
    }

    /// Changes the status, telling the UI when it really changed.
    fn update_status(&self, change: impl FnOnce(&mut Status)) {
        let mut status = lock(&self.status);
        let before = status.clone();
        change(&mut status);
        if *status != before {
            (self.tell)(&status);
        }
    }

    /// Follows the app in front, asking for lighting as it changes.
    /// Wayland does not always tell which app is in front, but the own window knows.
    fn watch(
        &self,
        keyboard: &Connection,
        listening: Listening,
        own_window_in_front: impl Fn() -> bool,
    ) {
        let mut foreground = Foreground::new();
        let own = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(app_id(&exe.file_name()?.to_string_lossy())));
        let is_own = |app: &str| Some(app_id(app)) == own;
        // The last one other than this one, and the words that the title of its window has.
        let (mut front, mut words) = (None, None);
        let mut used = None;
        let mut titles = Titles::default();
        let mut senses = Senses {
            listening,
            ..Senses::default()
        };
        let mut watcher = Watcher::default();
        let mut languages = None;
        loop {
            let now = foreground.app();
            let resting = match &now {
                Some(app) => is_own(app),
                None => own_window_in_front(),
            };
            let tells_app = now.is_some();
            if !resting {
                self.stop_trying();
                front = now;
                let title = || foreground.title();
                words = self.follow(front.as_deref(), &mut titles, title, Instant::now());
            } else {
                self.stay_with_last(front.as_deref(), words.clone());
            }

            if lock(&self.engine).follows_last_word() {
                let layout = languages.get_or_insert_with(Languages::new).layout();
                lock(&self.engine).look_at_layout(layout, Instant::now());
            } else {
                languages = None;
            }

            // Nobody sees the keys of a keyboard come up that is gone.
            let connected = keyboard.info();
            if used.is_some() && used != connected {
                lock(&self.engine).stop_talking();
            }
            used = connected;

            let needs = lock(&self.engine).rules().needs();
            let mut seen = senses.look(needs, front.as_deref(), keyboard);
            seen.switched = self.worker.switched();
            {
                // Held until all is sent: a pause that comes now stops these, too.
                let engine = lock(&self.engine);
                let due = watcher.due(engine.rules(), seen, Instant::now(), SystemTime::now());
                due.into_iter().for_each(|task| self.worker.send(task));
            }

            let (wanted, marks, screen) = {
                let mut engine = lock(&self.engine);
                engine.set_resting(resting && !lock(&self.trial).is_on());
                match resting {
                    // The lights rest, even while hotkeys are tried out.
                    true => Default::default(),
                    false => (engine.lighting(), engine.hotkey_light(), engine.screen()),
                }
            };
            // Nobody sees the colour without a keyboard, or while every light is out.
            let screen = screen.filter(|_| keyboard.info().is_some() && self.lights.visible());
            let following = screen.is_some();
            let look = match marks {
                Some((keys, color, only_marks)) => Look {
                    settings: wanted,
                    marks: Marks::from_iter(keys.into_iter().map(|key| (key, color))),
                    only_marks,
                },
                None => Look {
                    settings: wanted,
                    ..Look::default()
                },
            };
            self.follower.show(look, resting, screen);

            let (needed, titled) = {
                let engine = lock(&self.engine);
                (engine.follows_apps(), engine.follows_titles())
            };
            if !titled {
                foreground.forget_titles();
            }
            *lock(&self.sight) = Sight {
                app: tells_app,
                problem: foreground.problem(),
                titles: titles.told().filter(|_| titled),
            };
            let [asked, by_itself] = self.worker.problems();
            let microphone = lock(&self.engine).microphone.clone();
            let screen_problem = self.follower.problem();
            let follows_screen = following && screen_problem.is_none();
            let problems = [
                foreground.problem().filter(|_| needed),
                titles.problem().filter(|_| titled),
                lock(&self.file).problem.clone(),
                lock(&self.keys_problem).clone(),
                asked,
                by_itself,
                microphone.problem(),
                senses.deaf.clone(),
                self.lights.status().problem,
                screen_problem,
            ];
            self.update_status(|status| {
                status.resting = resting;
                status.note_profile(&lock(&self.engine));
                status.screen = follows_screen;
                // Read here, so a notice dismissed meanwhile does not come back.
                status.notice = lock(&self.file).notice.clone();
                status.problems = problems.into_iter().flatten().collect();
            });
            let next = Instant::now() + POLL;
            while is_told_before(next, |longest| foreground.wait(longest)) {
                let app = foreground.app();
                let is_own = app.as_deref().is_some_and(is_own);
                let title = || foreground.title();
                self.glance(app.as_deref(), is_own, &mut titles, title, Instant::now());
                thread::sleep(BREATH);
            }
        }
    }

    /// Another window came to the front, so its keys do what they do there from now on. All
    /// else waits for the next regular look: lights, automations and the list of recent apps
    /// would only flicker with windows that flash by, such as the one that Alt+Tab shows.
    fn glance(
        &self,
        app: Option<&str>,
        is_own: bool,
        titles: &mut Titles,
        title: impl FnOnce() -> Option<Title>,
        now: Instant,
    ) {
        if is_own {
            let mut engine = lock(&self.engine);
            engine.set_resting(!lock(&self.trial).is_on());
            return;
        }
        // Between two windows there is none for a moment. Where nobody can tell, the regular
        // look says so.
        if app.is_none() {
            return;
        }
        self.stop_trying();
        let words = titles.look(&self.engine, app, title, now);
        let mut engine = lock(&self.engine);
        engine.follow(app, words);
        engine.set_resting(false);
    }

    /// While this app's own window is in front, the profile of the last one stays in use. What
    /// flashed by on the way here is not that one.
    fn stay_with_last(&self, app: Option<&str>, words: Option<String>) {
        let mut engine = lock(&self.engine);
        // Then it is told of another one.
        if !lock(&self.trial).is_on() {
            engine.follow(app, words);
        }
    }

    /// Applies the profile of the window in front. `title` tells its title, and is only
    /// asked when that matters. Returns the words in it that count.
    fn follow(
        &self,
        app: Option<&str>,
        titles: &mut Titles,
        title: impl FnOnce() -> Option<Title>,
        now: Instant,
    ) -> Option<String> {
        let words = titles.look(&self.engine, app, title, now);
        // Both at once, so that no other profile shows in between.
        lock(&self.engine).follow(app, words.clone());
        self.update_status(|status| {
            if status.app.as_deref() == app {
                return;
            }
            status.app = app.map(str::to_owned);
            if let Some(name) = status.app.clone() {
                status.recent_apps.retain(|seen| *seen != name);
                status.recent_apps.insert(0, name);
                status.recent_apps.truncate(RECENT_APPS);
            }
        });
        words
    }
}

/// Waits until `wait` tells of something, which gets the time there is, but not beyond `next`.
/// Tells whether it did.
fn is_told_before(next: Instant, wait: impl FnOnce(Duration) -> bool) -> bool {
    let left = next.saturating_duration_since(Instant::now());
    !left.is_zero() && wait(left)
}

/// An action and its value, as words on a command line.
pub fn parse_action(words: &[String]) -> Result<(Action, String)> {
    let name = words.first().map_or("", String::as_str);
    let action = Action::named(name)
        .with_context(|| "use: rust-via --do <action> [value], such as --do volume +5")?;
    Ok((action, words[1..].join(" ")))
}

/// Looks at what automations need to know, and at nothing else.
#[derive(Default)]
struct Senses {
    presence: Option<Presence>,
    /// Whether the computer is locked, and when that was read. What was so before the
    /// computer slept is out of date, and not every clock tells.
    locked: Option<(bool, SystemTime)>,
    listening: Listening,
    /// Whether a program listens to the microphone, as far as is known.
    in_use: Option<bool>,
    /// Why nobody can tell.
    deaf: Option<String>,
}

impl Senses {
    fn look(&mut self, needs: Needs, front: Option<&str>, keyboard: &Connection) -> Seen {
        Seen {
            app: needs.app.then(|| front.map(app_id)),
            locked: needs.locked.then(|| self.is_locked()),
            keyboard: needs.keyboard.then(|| keyboard.info().is_some()),
            listening: match needs.microphone {
                true => self.is_in_use(self.listening.now()),
                false => {
                    (self.in_use, self.deaf) = Default::default();
                    None
                }
            },
            clock: needs.clock.then(platform::clock),
            switched: None,
        }
    }

    /// While the sound service does not answer, a call goes on. So it does right after the
    /// computer slept, when nobody has looked yet.
    fn is_in_use(&mut self, heard: Option<Heard>) -> Option<bool> {
        match heard {
            None => {}
            Some(Ok(now)) => (self.in_use, self.deaf) = (Some(now.used), None),
            Some(Err(error)) => {
                self.deaf = Some(format!("Automations do not notice calls: {error}"));
            }
        }
        self.in_use
    }

    fn is_locked(&mut self) -> bool {
        if let Some((locked, at)) = self.locked
            && at.elapsed().is_ok_and(|age| age < LOCK_POLL)
        {
            return locked;
        }
        let presence = self.presence.get_or_insert_with(Presence::new);
        let locked = presence.read().locked;
        self.locked = Some((locked, SystemTime::now()));
        locked
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::actions::Turn;
    use crate::commands::{screen_light, unite_screen_light};
    use crate::device::Bell;
    use crate::platform::Microphone;
    use crate::plugins::{self, Context, Host, SCREEN_LIGHT};
    use crate::screen::ScreenLight;

    /// What plugins get to know. The screen light sees no real screen.
    fn context() -> Context {
        Context {
            displays: Displays::for_tests(),
            ..Context::default()
        }
    }

    /// One with a folder of its own, and what it types.
    fn begin(
        name: &str,
        tell: impl Fn(&Status) + Send + Sync + 'static,
    ) -> (Background, PathBuf, mpsc::Receiver<String>) {
        let name = format!("rust-via-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir_all(&dir).unwrap();
        let (file, loaded) = ProfilesFile::open(dir.join("profiles.json"));
        let (later, todo) = mpsc::channel();
        let (types, typed) = mpsc::channel();
        let background = Background {
            tell: Box::new(tell),
            config: Mutex::new(loaded.config),
            file: Mutex::new(file),
            engine: Arc::default(),
            lights: Lights::start(dir.join("lights.json"), Arc::default()),
            follower: Follower::start(Displays::for_tests(), |_, _| {}),
            status: Mutex::default(),
            keys_problem: Problem::default(),
            worker: Worker::start(
                later,
                todo,
                move |step, _| {
                    if let Step::Text(text) = step {
                        types.send(text)?;
                    }
                    Ok(())
                },
                |_| {},
            ),
            found_no_text: Arc::default(),
            clipboard: Lender::default(),
            trial: Arc::default(),
            trial_asked: mpsc::channel().0,
            sight: Mutex::default(),
        };
        (background, dir, typed)
    }

    /// Adds a profile for the windows of Code that show notes, with a hotkey on F5.
    fn add_code(background: &Background) {
        let mut config = background.config();
        config.profiles.extend(
            serde_json::from_str::<Vec<crate::profiles::Profile>>(
                r#"[{ "name": "Code", "apps": ["Code.exe"], "titleWords": ["Notes"],
                      "bindings": [{ "trigger": "F5", "action": "remap", "value": "A" }] }]"#,
            )
            .unwrap(),
        );
        background.save(config).unwrap();
    }

    /// Presses F5. Tells whether it did what that hotkey does.
    fn f5_works(background: &Background) -> bool {
        let f5 = crate::keys::Key::parse("F5").unwrap();
        let mut engine = lock(&background.engine);
        let steps = engine.on_key(f5, true, Instant::now());
        engine.on_key(f5, false, Instant::now());
        steps.is_some()
    }

    #[test]
    fn the_next_key_belongs_to_the_app_that_came_to_the_front() {
        let (background, dir, _) = begin("front", |_| {});
        add_code(&background);
        let title = |text: &str| {
            let text = text.into();
            Some(Title { window: 1, text })
        };
        let now = Instant::now();
        let (bell, mut titles) = (Bell::default(), Titles::default());
        background.follow(Some("firefox"), &mut titles, || None, now);
        // The next regular look is far away.
        let next = now + Duration::from_secs(60);
        let mut switch = |app, text| {
            bell.ring();
            assert!(is_told_before(next, |longest| bell.wait(longest)));
            background.glance(Some(app), false, &mut titles, || title(text), now);
        };

        assert!(!f5_works(&background));
        switch("Code.exe", "Notes");
        assert!(f5_works(&background));
        assert_eq!(background.app_in_front().unwrap(), "Code.exe", "its volume");
        assert_eq!(background.status().app.as_deref(), Some("firefox"));
        // For the picture of its hotkeys.
        let Status { app, profile, .. } = background.status_now();
        assert_eq!([app.unwrap(), profile.unwrap()], ["Code.exe", "Code"]);
        background.stay_with(Some("Default".into()));
        let Status {
            profile, pinned, ..
        } = background.status_now();
        assert!(profile.unwrap() == "Default" && pinned);
        background.stay_with(None);
        switch("firefox", "Notes");
        assert!(!f5_works(&background));
        switch("Code.exe", "Letter");
        assert!(!f5_works(&background), "another window of it");
        assert!(Instant::now() < next);

        // News that never end do not keep the regular look from its turn.
        assert!(!is_told_before(now, |_| true));
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_window_that_flashes_by_leaves_no_trace() {
        let told = Arc::new(Mutex::new(0));
        let count = told.clone();
        let (background, dir, _) = begin("flash", move |_| *lock(&count) += 1);
        add_code(&background);
        let (now, mut titles) = (Instant::now(), Titles::default());
        let notes = || {
            let text = "Notes".into();
            Some(Title { window: 1, text })
        };
        let words = background.follow(Some("Code.exe"), &mut titles, notes, now);
        let profile = || lock(&background.engine).profile_name().map(str::to_owned);
        assert_eq!(profile().as_deref(), Some("Code"));
        let before = *lock(&told);

        // Alt+Tab to this app, whose own window comes after that of Alt+Tab.
        background.glance(Some("explorer.exe"), false, &mut titles, || None, now);
        assert_eq!(profile().as_deref(), Some("Default"));
        background.glance(None, false, &mut titles, || None, now);
        background.glance(Some("rust-via.exe"), true, &mut titles, || None, now);
        assert!(!f5_works(&background), "rests at once");
        background.stay_with_last(Some("Code.exe"), words.clone());
        assert_eq!(profile().as_deref(), Some("Code"));
        assert_eq!(background.app_in_front().unwrap(), "Code.exe");
        assert_eq!(background.status().recent_apps, ["Code.exe"]);
        assert_eq!(*lock(&told), before);

        // While hotkeys are tried out, they work in this window, and only there.
        assert!(background.try_hotkeys("Code", true).unwrap());
        let Status { app, resting, .. } = background.status_now();
        assert!(resting && app.unwrap() == "Code.exe");
        background.glance(Some("rust-via.exe"), true, &mut titles, || None, now);
        background.stay_with_last(Some("firefox"), None);
        assert!(f5_works(&background));
        background.glance(Some("firefox"), false, &mut titles, || None, now);
        assert!(!f5_works(&background) && !lock(&background.trial).is_on());
        // The page may not know yet.
        assert!(!background.try_hotkeys("Code", true).unwrap());

        // Nobody told of the way back.
        let words = background.follow(Some("Code.exe"), &mut titles, notes, now);
        assert!(words.is_some() && f5_works(&background));
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tries_hotkeys_out_in_its_own_window() {
        let (background, dir, _) = begin("trial", |_| {});
        add_code(&background);
        let now = Instant::now();
        background.follow(Some("firefox"), &mut Titles::default(), || None, now);
        let works = || f5_works(&background);
        let front = |own: bool| {
            lock(&background.engine).set_resting(own);
            background.update_status(|status| status.resting = own);
        };

        let try_out = |name| background.try_hotkeys(name, true).unwrap();

        // Another window is in front, whatever the page thinks.
        front(false);
        assert!(!try_out("Code") && !works());
        front(true);
        assert!(try_out("Code") && works());
        // Nobody asked again in time.
        background.end_overdue_trial();
        assert!(works(), "not over yet");
        lock(&background.trial).ask("Code", now - LEASE);
        background.end_overdue_trial();
        assert!(!works());

        assert!(try_out("Code") && works());
        assert!(try_out("Default") && !works());
        background.stop_trying();
        // As if nothing had been: the other app still is the last one.
        front(false);
        assert_eq!(lock(&background.engine).app_in_front(), Some("firefox"));

        front(true);
        let error = background.try_hotkeys("New", true).unwrap_err();
        assert_eq!(error.to_string(), "\"New\" is not active yet");
        // Nobody claims that they work when no key arrives.
        assert!(try_out("Code") && works());
        let refused = "Key bindings are off: refused";
        *lock(&background.keys_problem) = Some(refused.into());
        let error = background.try_hotkeys("Code", true).unwrap_err();
        assert_eq!(error.to_string(), refused);
        assert!(!works());
        *lock(&background.keys_problem) = None;
        background.set_paused(true).unwrap();
        assert!(!try_out("Code"));
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_titles_to_itself() {
        let told = Arc::new(Mutex::new(String::new()));
        let heard = told.clone();
        let (background, dir, _) = begin("titles", move |status| {
            lock(&heard).push_str(&format!("{status:?}{}", serde_json::json!(status)));
        });
        let mut config = background.config();
        config.profiles.extend(
            serde_json::from_str::<Vec<crate::profiles::Profile>>(
                r#"[{ "name": "Video", "apps": ["chrome"], "titleWords": ["YouTube"] }]"#,
            )
            .unwrap(),
        );
        background.save(config).unwrap();

        let mut titles = Titles::default();
        let start = Instant::now();
        for (seconds, text) in [
            (0, "Jane - YouTube"),
            (1, "Jane"),
            (9, "Jane"),
            (10, "Jane"),
        ] {
            let title = || {
                Some(Title {
                    window: 1,
                    text: text.into(),
                })
            };
            let now = start + Duration::from_secs(seconds);
            background.follow(Some("chrome"), &mut titles, title, now);
            let used = lock(&background.engine).profile_name().map(str::to_owned);
            let expected = if seconds < 9 { "Video" } else { "Default" };
            assert_eq!(used.as_deref(), Some(expected));
            background.update_status(|status| status.profile = used);
        }
        background.set_paused(true).unwrap();

        // The problem report, plugins and labels know no more than these.
        let mut all = format!("{}{:?}", lock(&told), background.status());
        all += &format!("{:?}{titles:?}", lock(&background.engine));
        all += &format!("{:?}", background.config());
        for file in fs::read_dir(&dir).unwrap() {
            all += &fs::read_to_string(file.unwrap().path()).unwrap();
        }
        assert!(all.contains("chrome") && all.contains("YouTube"), "{all}");
        assert!(!all.contains("Jane"), "{all}");
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_only_what_is_new() {
        let (background, dir, _) = begin("often", |_| {});
        let path = dir.join("profiles.json");
        let mut config = background.config();
        let binding = |trigger: &str| {
            let binding = r#"{ "trigger": "F1", "action": "remap", "value": "A" }"#;
            let mut binding: crate::profiles::Binding = serde_json::from_str(binding).unwrap();
            binding.trigger = trigger.into();
            binding
        };
        // The second one waits for the keys of the first, and the third means nothing.
        config.profiles[0].bindings = ["F1", "F1", "nope"].map(binding).into();
        background.save(config.clone()).unwrap();
        assert_eq!(background.config(), config);
        assert_eq!(background.works().profiles[0].bindings.len(), 1);
        assert_eq!(background.matters(&config.clone().into()).len(), 2);

        fs::remove_file(&path).unwrap();
        background.save(config.clone()).unwrap();
        assert!(!path.exists(), "nothing is new");
        let tmp = dir.join("profiles.json.tmp");
        fs::create_dir(&tmp).unwrap();
        assert!(background.set_paused(true).is_err());
        fs::remove_dir(&tmp).unwrap();
        background.save(config.clone()).unwrap();
        assert!(path.exists(), "that one is missing in the file");
        assert!(background.config().paused);
        drop(background);
        let (_, loaded) = ProfilesFile::open(path);
        let paused = true;
        assert_eq!(loaded.config.whole(), Config { paused, ..config });
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn goes_back_to_who_was_active() {
        let (background, dir, _) = begin("back", |_| {});
        let hotkeys = |values: &[&str]| {
            let mut config = background.config();
            let all = values.iter().map(|value| {
                let binding =
                    serde_json::json!({ "trigger": "F1", "action": "run", "value": value });
                serde_json::from_value(binding).unwrap()
            });
            config.profiles[0].bindings = all.collect();
            config
        };
        let works = || background.works().profiles[0].bindings[0].value.clone();
        background.save(hotkeys(&["a"])).unwrap();
        let inactive = background.save(hotkeys(&["b", "a"])).unwrap();
        let step = background.whole();
        assert_eq!((works().as_str(), &step.inactive), ("a", &inactive));
        assert_eq!(background.save(hotkeys(&["b"])).unwrap(), []);
        assert_eq!(background.save(step.clone()).unwrap(), inactive);
        assert_eq!(works(), "a");

        // The same entries, as in a backup, but the other one works there.
        let place = |at| Place::Bindings { profile: 0, at };
        let inactive = vec![place(1)];
        let backup = Whole { inactive, ..step };
        background.save(backup).unwrap();
        assert_eq!(works(), "b");
        drop(background);
        let (_, loaded) = ProfilesFile::open(dir.join("profiles.json"));
        assert_eq!(loaded.config.inactive(), [place(1)]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pauses_even_when_nothing_can_be_saved() {
        let (background, dir, typed) = begin("pause", |_| {});
        let mut config = background.config();
        config.rules = serde_json::from_str(
            r#"[{ "trigger": { "on": "locked" }, "action": "macro", "value": "a{5000}b" }]"#,
        )
        .unwrap();
        background.save(config.clone()).unwrap();
        let steps = config.steps(Action::Macro, "a{5000}b").unwrap();
        let asker = Asker::Rule("when the computer is locked".into());
        background.worker.send(Task { steps, asker });
        assert_eq!(typed.recv().unwrap(), "a");

        // As on a full disk.
        fs::create_dir(dir.join("profiles.json.tmp")).unwrap();
        assert!(background.set_paused(true).is_err());
        assert!(background.status().paused && background.config().paused);
        assert!(!lock(&background.engine).rules().needs().locked);
        assert!(lock(&background.file).problem.is_some());
        // Its worker goes too, and with it what types, once nothing is left to do.
        drop(background);
        assert!(typed.recv().is_err(), "stopped before the rest");

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn follows_the_screen_after_an_update_as_before() {
        let (background, dir, _) = begin("screen", |_| {});
        let mut config = background.config();
        // As older versions wrote them, and backups hold them.
        config.screen = serde_json::from_str(
            r#"{ "display": 1, "mode": "average", "rate": 5, "smoothing": 60,
                 "saturation": 150, "followBrightness": true, "color": [2, 4] }"#,
        )
        .unwrap();
        config.profiles[0].match_screen = true;
        background.save(config.clone()).unwrap();
        let own = config.screen.own.clone().unwrap();
        let host = Host::start(
            plugins::all(),
            dir.join("plugins"),
            dir.join("plugins.json"),
            background.lights.clone(),
            context,
        );
        let unite = |anyway| unite_screen_light(&background, &host, anyway).unwrap();

        // Only profiles did: the screen light has their settings now, and still is off.
        unite(false);
        let light = screen_light(&host);
        assert_eq!((&light.how, light.keys), (&own, false));
        assert!(!host.is_on(SCREEN_LIGHT));
        let (_, loaded) = ProfilesFile::open(dir.join("profiles.json"));
        for config in [background.config(), loaded.config.whole()] {
            assert_eq!(config.screen.own_way(), None);
            assert_eq!(config.screen.color, [2, 4]);
            assert_eq!(
                config.screen.own.as_ref(),
                Some(&own),
                "for an older version"
            );
            assert!(config.profiles[0].match_screen);
        }
        let first = host.turn(SCREEN_LIGHT, Turn::On).unwrap().first;
        assert!(first, "that was not the user's doing");

        // Both do, each in its own way, until the user says otherwise.
        config.screen.own = Some(Following { rate: 9, ..own });
        background.save(config.clone()).unwrap();
        unite(false);
        assert_eq!(background.config().screen, config.screen);
        unite(true);
        assert_eq!(background.config().screen.own_way(), None);
        assert_eq!(screen_light(&host), light);
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_screen_light_that_was_on_keeps_what_it_showed() {
        let (background, dir, _) = begin("was-on", |_| {});
        let mut config = background.config();
        let screen = r#"{ "display": 1, "rate": 5, "saturation": 150 }"#;
        config.screen = serde_json::from_str(screen).unwrap();
        config.profiles[0].match_screen = true;
        background.save(config).unwrap();
        let start = |saved: &str| {
            fs::write(dir.join("plugins.json"), saved).unwrap();
            Host::start(
                plugins::all(),
                dir.join("plugins"),
                dir.join("plugins.json"),
                background.lights.clone(),
                context,
            )
        };
        let apart = |host: &Host| {
            unite_screen_light(&background, host, false).unwrap();
            let light = screen_light(host);
            background.config().screen.own_way().is_some() && light == ScreenLight::default()
        };
        // Whether it was ever on is not known of one that an older version left like this.
        let host = start(r#"{ "ambient": { "enabled": false, "settings": null } }"#);
        assert!(apart(&host));
        // Nor does it get known by anything else that is saved.
        host.reorder(&["music".into()]).unwrap();
        host.enable(SCREEN_LIGHT, false, None).unwrap();
        let saved = fs::read_to_string(dir.join("plugins.json")).unwrap();
        assert!(apart(&start(&saved)));

        // On at its defaults, and off again before the next start.
        let host = start("{}");
        host.turn(SCREEN_LIGHT, Turn::On).unwrap();
        assert!(apart(&host));
        host.turn(SCREEN_LIGHT, Turn::Off).unwrap();
        let saved = fs::read_to_string(dir.join("plugins.json")).unwrap();
        assert!(apart(&start(&saved)));

        // In a list that was put in order, it is known that it never was on.
        let host = start("{}");
        host.reorder(&["music".into()]).unwrap();
        let saved = fs::read_to_string(dir.join("plugins.json")).unwrap();
        assert!(!apart(&start(&saved)));
        drop(background);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_call_goes_on_while_the_sound_service_does_not_answer() {
        let mut senses = Senses::default();
        let heard = |used| {
            let muted = false;
            Some(Ok(Microphone { used, muted }))
        };
        assert_eq!(senses.is_in_use(None), None);
        assert_eq!(senses.is_in_use(heard(true)), Some(true));
        assert_eq!(senses.is_in_use(Some(Err("no answer".into()))), Some(true));
        let problem = "Automations do not notice calls: no answer";
        assert_eq!(senses.deaf.as_deref(), Some(problem));
        assert_eq!(senses.is_in_use(None), Some(true), "right after sleep");
        assert_eq!(senses.is_in_use(heard(false)), Some(false));
        assert_eq!(senses.deaf, None);
        // Nobody wants to know any more.
        let seen = senses.look(Needs::default(), None, &Connection::default());
        assert_eq!((seen.listening, senses.in_use), (None, None));
    }

    #[test]
    fn understands_what_a_script_asks_for() {
        let parse = |text: &str| {
            let words: Vec<String> = text.split(' ').map(str::to_owned).collect();
            parse_action(&words).map_err(|error| format!("{error:#}"))
        };
        assert_eq!(parse("volume +5"), Ok((Action::Volume, "+5".into())));
        assert_eq!(
            parse("profile My games"),
            Ok((Action::Profile, "My games".into()))
        );
        let error = parse("dance").unwrap_err();
        assert!(error.starts_with("use: rust-via --do <action>"));
        assert!(error.contains("`volume`"), "lists what there is: {error}");
    }
}
