//! Per-app profiles at work: follows the app in front, asks for its lighting,
//! and carries out what bound keys do.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt;

use crate::actions::{Act, Action, pick};
use crate::color::Rgb;
use crate::device::Connection;
use crate::engine::{Engine, Step};
use crate::lighting::{Lights, Look, Marks};
use crate::platform::{self, Capture, Foreground, Output, Problem};
use crate::profiles::{Compiled, Config, Setting, app_id, overlay};
use crate::screen::{GRID, Matcher, ScreenSettings};
use crate::{lock, store};

const POLL: Duration = Duration::from_millis(250);
/// How long to wait before trying to read the screen again after it failed.
const SCREEN_RETRY: Duration = Duration::from_secs(5);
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
    /// The lighting scene shown.
    pub scene: Option<String>,
    /// The keyboard's colour is following the screen.
    pub screen: bool,
    /// Apps seen in front lately, newest first: candidates for a new profile.
    pub recent_apps: Vec<String>,
    /// What keeps profiles from working fully.
    pub problems: Vec<String>,
}

pub struct Background {
    app: AppHandle,
    path: PathBuf,
    config: Mutex<Config>,
    engine: Arc<Mutex<Engine>>,
    lights: Arc<Lights>,
    status: Mutex<Status>,
    /// The settings file could not be used when the app started.
    file_problem: Mutex<Option<String>>,
    keys_problem: Problem,
    /// Why the last hotkey that did more than press keys failed.
    act_problem: Problem,
    /// Carries out steps in order, one after the other.
    worker: Mutex<Sender<Vec<Step>>>,
}

impl Background {
    /// Starts the profiles in `path`. `act` does what hotkeys ask of the app itself.
    pub fn start(
        app: &AppHandle,
        path: PathBuf,
        keyboard: Arc<Connection>,
        lights: Arc<Lights>,
        act: impl Fn(Act) -> Result<()> + Send + 'static,
    ) -> Result<Arc<Self>> {
        let (config, compiled, file_problem) = load(app, &path)?;
        let (later, todo) = mpsc::channel();
        let this = Arc::new(Self {
            app: app.clone(),
            path,
            status: Mutex::new(Status {
                paused: config.paused,
                ..Status::default()
            }),
            config: Mutex::new(config),
            engine: Arc::default(),
            lights,
            file_problem: Mutex::new(file_problem),
            keys_problem: Problem::default(),
            act_problem: Problem::default(),
            worker: Mutex::new(later.clone()),
        });
        lock(&this.engine).set_profiles(compiled);

        let output = platform::watch_keys(
            this.engine.clone(),
            keyboard.clone(),
            later,
            this.keys_problem.clone(),
        );
        let problem = this.act_problem.clone();
        thread::spawn(move || carry_out(todo, output, act, &problem));
        let watcher = this.clone();
        thread::spawn(move || watcher.watch(&keyboard));
        Ok(this)
    }

    /// Decides about every key, and so sees them all.
    pub fn engine(&self) -> Arc<Mutex<Engine>> {
        self.engine.clone()
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    /// Checks and saves edited profiles. Pausing is left as it is: see `set_paused`.
    pub fn save(&self, edited: Config) -> Result<()> {
        self.update(|config| {
            *config = Config {
                paused: config.paused,
                ..edited
            };
        })
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.update(|config| config.paused = paused)
    }

    /// Stays with a profile, whatever app is in front; `None` follows apps again.
    pub fn stay_with(&self, profile: Option<String>) {
        lock(&self.engine).pin(profile);
    }

    /// Stays with a profile, or follows apps again when it already does.
    pub fn switch_to(&self, profile: String) {
        let mut engine = lock(&self.engine);
        let next = (engine.pinned() != Some(&profile)).then_some(profile);
        engine.pin(next);
    }

    /// Shows a lighting scene by its name or the `next` one, or ends it when it is
    /// shown already.
    pub fn show_scene(&self, wanted: &str) {
        let mut engine = lock(&self.engine);
        let current = engine.scene().map(str::to_owned);
        let next = pick(&engine.scene_names(), wanted, current.as_deref()).map(str::to_owned);
        engine.show_scene(next.filter(|next| Some(next) != current.as_ref()));
    }

    /// Does what a script asks for, as a hotkey would: an action and its value.
    pub fn act_for_script(&self, words: &[String]) {
        let steps = parse_action(words)
            .and_then(|(action, value)| lock(&self.config).steps(action, &value));
        match steps {
            Ok(steps) => _ = lock(&self.worker).send(steps),
            Err(error) => {
                *lock(&self.act_problem) = Some(format!("A script asked in vain: {error:#}"))
            }
        }
    }

    /// Changes, checks and saves the profiles, one change at a time.
    fn update(&self, change: impl FnOnce(&mut Config)) -> Result<()> {
        let mut config = lock(&self.config);
        let mut next = config.clone();
        change(&mut next);
        let compiled = next.compile()?;
        store::save(&self.path, &next)?;
        lock(&self.engine).set_profiles(compiled);
        *lock(&self.file_problem) = None;
        self.update_status(|status| status.paused = next.paused);
        *config = next;
        Ok(())
    }

    /// Changes the status, telling the UI when it really changed.
    fn update_status(&self, change: impl FnOnce(&mut Status)) {
        let mut status = lock(&self.status);
        let before = status.clone();
        change(&mut status);
        if *status != before {
            let _ = self.app.emit("profiles-status", &*status);
        }
    }

    /// Follows the app in front and the screen, asking for lighting as they change.
    fn watch(&self, keyboard: &Connection) {
        let mut foreground = Foreground::new();
        let own = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(app_id(&exe.file_name()?.to_string_lossy())));
        let mut front = None;
        let mut screen = Screen::default();
        loop {
            let now = foreground.app();
            let resting = now.as_deref().map(app_id).is_some_and(|id| Some(id) == own);
            if !resting && now != front {
                front = now;
                self.follow(front.clone());
            }

            let (profile, pinned, scene, mut wanted, marks, following) = {
                let mut engine = lock(&self.engine);
                engine.set_resting(resting);
                (
                    engine.profile_name().map(str::to_owned),
                    engine.pinned().is_some(),
                    engine.scene().map(str::to_owned),
                    engine.lighting(),
                    engine.hotkey_light(),
                    engine.screen(),
                )
            };
            // Nobody sees the colour without a keyboard, or while the lights are off.
            let following =
                following.filter(|_| keyboard.info().is_some() && !self.lights.is_off());
            if let Some(settings) = &following {
                overlay(&mut wanted, screen.colour(settings));
            } else {
                screen = Screen::default();
            }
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
            self.lights.set_profile(look, resting);

            let needed = lock(&self.engine).follows_apps();
            let problems = [
                foreground.problem().filter(|_| needed),
                lock(&self.file_problem).clone(),
                lock(&self.keys_problem).clone(),
                lock(&self.act_problem).clone(),
                self.lights.status().problem,
                screen.problem.clone(),
            ];
            self.update_status(|status| {
                status.resting = resting;
                (status.profile, status.pinned) = (profile, pinned);
                status.scene = scene;
                status.screen = following.is_some() && screen.problem.is_none();
                status.problems = problems.into_iter().flatten().collect();
            });
            // Faster while following the screen, so its colour keeps up.
            let pause = match &following {
                Some(settings) if screen.problem.is_none() => {
                    Duration::from_secs(1) / u32::from(settings.rate.max(1))
                }
                _ => POLL,
            };
            thread::sleep(pause);
        }
    }

    /// Another app came to the front.
    fn follow(&self, app: Option<String>) {
        lock(&self.engine).set_app(app.clone());
        self.update_status(|status| {
            if let Some(name) = &app {
                status.recent_apps.retain(|seen| seen != name);
                status.recent_apps.insert(0, name.clone());
                status.recent_apps.truncate(RECENT_APPS);
            }
            status.app = app;
        });
    }
}

/// An action and its value, as words on a command line.
pub fn parse_action(words: &[String]) -> Result<(Action, String)> {
    let name = words.first().map_or("", String::as_str);
    let action = serde_json::from_value(name.into())
        .with_context(|| "use: rust-via --do <action> [value], such as --do volume +5")?;
    Ok((action, words[1..].join(" ")))
}

/// Follows the screen's colour while a profile asks for it.
#[derive(Default)]
struct Screen {
    /// The display being sampled, and how.
    capture: Option<(usize, Capture)>,
    matcher: Matcher,
    problem: Option<String>,
    failed_at: Option<Instant>,
}

impl Screen {
    /// The settings that show the screen's colour now.
    fn colour(&mut self, settings: &ScreenSettings) -> Vec<Setting> {
        if self.failed_at.is_some_and(|at| at.elapsed() < SCREEN_RETRY) {
            return Vec::new();
        }
        match self.sample(settings.display) {
            Ok(samples) => {
                (self.problem, self.failed_at) = (None, None);
                self.matcher.update(&samples, settings)
            }
            Err(error) => {
                self.capture = None;
                self.problem = Some(format!("Screen colour: {error:#}"));
                self.failed_at = Some(Instant::now());
                Vec::new()
            }
        }
    }

    fn sample(&mut self, display: usize) -> Result<Vec<Rgb>> {
        if self
            .capture
            .as_ref()
            .is_none_or(|(shown, _)| *shown != display)
        {
            let capture = Capture::new(platform::area(display)?, GRID)?;
            self.capture = Some((display, capture));
        }
        let (_, capture) = self.capture.as_mut().expect("opened above");
        capture.sample()
    }
}

/// Reads the profiles. A file that cannot be used is set aside rather than lost,
/// and the app starts with fresh profiles and says why.
fn load(app: &AppHandle, path: &Path) -> Result<(Config, Compiled, Option<String>)> {
    let problem = match store::load::<Config>(path)
        .and_then(|config| Ok((config.clone(), config.map(|c| c.compile()).transpose()?)))
    {
        Ok((Some(config), Some(compiled))) => return Ok((config, compiled, None)),
        Ok(_) => {
            // First launch: the app is meant to keep running, so start it at login.
            if !cfg!(debug_assertions) {
                let _ = app.autolaunch().enable();
            }
            None
        }
        Err(error) => {
            std::fs::rename(path, path.with_extension("json.broken"))?;
            Some(format!(
                "{error:#}. It was kept as profiles.json.broken; new profiles were started."
            ))
        }
    };
    let config = Config::default();
    store::save(path, &config)?;
    Ok((config.clone(), config.compile()?, problem))
}

/// Carries out, in order, the steps of bound keys that take time.
fn carry_out(
    todo: Receiver<Vec<Step>>,
    mut output: Output,
    for_app: impl Fn(Act) -> Result<()>,
    problem: &Problem,
) {
    for step in todo.into_iter().flatten() {
        let done = match step {
            Step::Act(act) => platform::act(act).and_then(|rest| rest.map_or(Ok(()), &for_app)),
            Step::Fill(fill) => platform::filled(fill).map(|text| output.text(&text)),
            step => {
                platform::perform(&mut output, step);
                continue;
            }
        };
        *lock(problem) = done
            .err()
            .map(|error| format!("The last hotkey failed: {error:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
