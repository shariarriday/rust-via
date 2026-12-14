//! Per-app profiles at work: follows the app in front, applies its lighting,
//! and carries out what bound keys do.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::device::Connection;
use crate::engine::{Engine, Step};
use crate::lighting::Lighting;
use crate::lock;
use crate::platform::{self, Foreground, Output};
use crate::profiles::{self, Config, app_id};

const POLL: Duration = Duration::from_millis(250);
const RECENT_APPS: usize = 12;

/// What the profiles are doing now, for the UI.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub paused: bool,
    /// The app in front (this app's own window does not count).
    pub app: Option<String>,
    pub profile: Option<String>,
    /// Apps seen in front lately, newest first: candidates for a new profile.
    pub recent_apps: Vec<String>,
    /// Why the profile's lighting could not be applied.
    pub problem: Option<String>,
}

pub struct Background {
    app: AppHandle,
    path: PathBuf,
    config: Mutex<Config>,
    engine: Arc<Mutex<Engine>>,
    lighting: Mutex<Lighting>,
    status: Mutex<Status>,
}

impl Background {
    pub fn start(app: &AppHandle, keyboard: Arc<Connection>) -> Result<Arc<Self>> {
        let path = app.path().app_config_dir()?.join("profiles.json");
        let config = match profiles::load(&path) {
            Ok(Some(config)) => config,
            Ok(None) => {
                // First launch: the app is meant to keep running, so start it at login.
                let _ = app.autolaunch().enable();
                fresh(&path)?
            }
            Err(error) => {
                eprintln!("{error:#}; it is kept as profiles.json.broken");
                std::fs::rename(&path, path.with_extension("json.broken"))?;
                fresh(&path)?
            }
        };
        let this = Arc::new(Self {
            app: app.clone(),
            path,
            config: Mutex::new(config.clone()),
            engine: Arc::default(),
            lighting: Mutex::default(),
            status: Mutex::new(Status {
                paused: config.paused,
                ..Status::default()
            }),
        });
        lock(&this.engine).set_profiles(config.compile()?);

        let (steps, todo) = mpsc::channel();
        let output = platform::watch_keys(this.engine.clone(), keyboard.clone(), steps);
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
    pub fn save(&self, mut config: Config) -> Result<()> {
        config.paused = lock(&self.config).paused;
        self.use_config(config)
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.use_config(Config {
            paused,
            ..self.config()
        })
    }

    /// Puts the keyboard's own lighting back, such as when the app quits.
    pub fn restore_lighting(&self, keyboard: &Connection) {
        let _ = lock(&self.lighting).apply(keyboard, &[]);
    }

    fn use_config(&self, config: Config) -> Result<()> {
        let compiled = config.compile()?;
        profiles::save(&self.path, &config)?;
        lock(&self.engine).set_profiles(compiled);
        self.update_status(|status| status.paused = config.paused);
        *lock(&self.config) = config;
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
        let (mut front, mut plugged, mut applied) = (None, None, None);
        loop {
            let now = foreground.app();
            let ours = now.as_deref().map(app_id).is_some_and(|id| Some(id) == own);
            if !ours && now != front {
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
            let (profile, wanted) = {
                let engine = lock(&self.engine);
                (engine.profile_name().map(str::to_owned), engine.lighting())
            };
            let problem = (applied.as_ref() != Some(&wanted)).then(|| {
                let result = match plugged {
                    Some(_) => lock(&self.lighting).apply(keyboard, &wanted),
                    None => Ok(()),
                };
                applied = Some(wanted);
                result
                    .err()
                    .map(|error| format!("Profile lighting: {error}"))
            });
            self.update_status(|status| {
                status.profile = profile;
                if let Some(problem) = problem {
                    status.problem = problem;
                }
            });
            thread::sleep(POLL);
        }
    }
}

fn fresh(path: &std::path::Path) -> Result<Config> {
    let config = Config::default();
    profiles::save(path, &config)?;
    Ok(config)
}

/// Carries out the steps of bound keys, in order.
fn carry_out(todo: Receiver<Vec<Step>>, mut output: Output) {
    for steps in todo {
        for step in steps {
            match step {
                Step::Key(key, press) => output.key(key, press),
                Step::Text(text) => output.text(&text),
                Step::Wait(time) => thread::sleep(time),
                Step::Run(command) => {
                    if let Err(error) = platform::run(&command) {
                        eprintln!("could not run \"{command}\": {error}");
                    }
                }
            }
        }
    }
}
