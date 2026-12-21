//! Per-app profiles at work: follows the app in front, applies its lighting,
//! and carries out what bound keys do.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::device::Connection;
use crate::engine::{Engine, Step};
use crate::lighting::Lighting;
use crate::lock;
use crate::platform::{self, Capture, Foreground, Output, Problem};
use crate::profiles::{self, Compiled, Config, Setting, app_id, overlay};
use crate::screen::{Matcher, Rgb, ScreenSettings};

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
    lighting: Mutex<Lighting>,
    status: Mutex<Status>,
    /// The settings file could not be used when the app started.
    file_problem: Mutex<Option<String>>,
    keys_problem: Problem,
}

impl Background {
    pub fn start(app: &AppHandle, keyboard: Arc<Connection>) -> Result<Arc<Self>> {
        let path = app.path().app_config_dir()?.join("profiles.json");
        let (config, compiled, file_problem) = load(app, &path)?;
        let this = Arc::new(Self {
            app: app.clone(),
            path,
            status: Mutex::new(Status {
                paused: config.paused,
                ..Status::default()
            }),
            config: Mutex::new(config),
            engine: Arc::default(),
            lighting: Mutex::default(),
            file_problem: Mutex::new(file_problem),
            keys_problem: Problem::default(),
        });
        lock(&this.engine).set_profiles(compiled);

        let (later, todo) = mpsc::channel();
        let output = platform::watch_keys(
            this.engine.clone(),
            keyboard.clone(),
            later,
            this.keys_problem.clone(),
        );
        thread::spawn(move || carry_out(todo, output));
        let watcher = this.clone();
        thread::spawn(move || watcher.watch(&keyboard));
        Ok(this)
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
            config.profiles = edited.profiles;
            config.screen = edited.screen;
        })
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.update(|config| config.paused = paused)
    }

    /// Puts the keyboard's own lighting back, such as when the app quits.
    pub fn restore_lighting(&self, keyboard: &Connection) {
        let _ = lock(&self.lighting).apply(keyboard, &[]);
    }

    /// Changes, checks and saves the profiles, one change at a time.
    fn update(&self, change: impl FnOnce(&mut Config)) -> Result<()> {
        let mut config = lock(&self.config);
        let mut next = config.clone();
        change(&mut next);
        let compiled = next.compile()?;
        profiles::save(&self.path, &next)?;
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

    /// Follows the app in front and the keyboard, applying lighting as they change.
    fn watch(&self, keyboard: &Connection) {
        let foreground = Foreground::new();
        let own = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(app_id(&exe.file_name()?.to_string_lossy())));
        let (mut front, mut plugged, mut applied, mut lighting_problem) = (None, None, None, None);
        let mut screen = Screen::default();
        loop {
            let now = foreground.app();
            let resting = now.as_deref().map(app_id).is_some_and(|id| Some(id) == own);
            if !resting && now != front {
                front = now;
                lock(&self.engine).set_app(front.clone());
                self.update_status(|status| {
                    if let Some(name) = &front {
                        status.recent_apps.retain(|seen| seen != name);
                        status.recent_apps.insert(0, name.clone());
                        status.recent_apps.truncate(RECENT_APPS);
                    }
                    status.app = front.clone();
                });
            }

            let info = keyboard.info();
            if info != plugged {
                lock(&self.lighting).forget();
                (plugged, applied) = (info, None);
            }
            let (profile, mut wanted, following) = {
                let mut engine = lock(&self.engine);
                engine.set_resting(resting);
                let following = engine.screen().filter(|_| plugged.is_some());
                (
                    engine.profile_name().map(str::to_owned),
                    engine.lighting(),
                    following,
                )
            };
            if let Some(settings) = &following {
                overlay(&mut wanted, screen.colour(settings));
            } else {
                screen = Screen::default();
            }
            if applied.as_ref() != Some(&wanted) {
                if plugged.is_some() {
                    let result = lock(&self.lighting).apply(keyboard, &wanted);
                    lighting_problem = result
                        .err()
                        .map(|error| format!("Profile lighting: {error}"));
                }
                applied = Some(wanted);
            }

            let problems = [
                lock(&self.file_problem).clone(),
                lock(&self.keys_problem).clone(),
                lighting_problem.clone(),
                screen.problem.clone(),
            ];
            self.update_status(|status| {
                status.resting = resting;
                status.profile = profile;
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
            self.capture = Some((display, platform::capture(display)?));
        }
        let (_, capture) = self.capture.as_mut().expect("opened above");
        capture.sample()
    }
}

/// Reads the profiles. A file that cannot be used is set aside rather than lost,
/// and the app starts with fresh profiles and says why.
fn load(app: &AppHandle, path: &Path) -> Result<(Config, Compiled, Option<String>)> {
    let problem = match profiles::load(path)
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
    profiles::save(path, &config)?;
    Ok((config.clone(), config.compile()?, problem))
}

/// Carries out, in order, the steps of bound keys that take time.
fn carry_out(todo: Receiver<Vec<Step>>, mut output: Output) {
    for step in todo.into_iter().flatten() {
        platform::perform(&mut output, step);
    }
}
