//! Usage monitoring is independent of saved profile lighting.
mod codex;
mod model;
mod output;
mod sources;

use crate::{background::Background, device::Connection, lock, profiles};
use anyhow::Result;
use serde::Serialize;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

pub use model::Settings;
use model::{Metric, Mode, Readings};
use sources::Limits;
pub use sources::bridge;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    settings: Settings,
    readings: Readings,
    output: output::State,
    paused: bool,
    resting: bool,
    problem: Option<String>,
    executable: String,
}

pub struct Monitor {
    status: Mutex<Status>,
    output: Mutex<Option<output::Output>>,
    path: PathBuf,
}

impl Monitor {
    pub fn start(
        path: PathBuf,
        keyboard: Arc<Connection>,
        background: Arc<Background>,
    ) -> Result<Arc<Self>> {
        let mut status = Status {
            executable: std::env::current_exe()?.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let settings = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok());
        if let Some(settings) = settings.filter(|s| s.validate().is_ok()) {
            status.settings = settings;
        } else if path.exists() {
            status.problem = Some("Could not load usage.json. Monitoring is off.".into());
        }
        let this = Arc::new(Self {
            status: Mutex::new(status),
            output: Mutex::new(Some(output::Output::default())),
            path,
        });
        let watcher = this.clone();
        let dir = sources::dir()?;
        thread::spawn(move || watcher.watch(&keyboard, &background, dir));
        Ok(this)
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    pub fn save(&self, settings: Settings) -> Result<()> {
        settings.validate()?;
        let mut status = lock(&self.status);
        profiles::save(&self.path, &settings)?;
        status.settings = settings;
        status.problem = None;
        Ok(())
    }

    pub fn stop(&self, keyboard: &Connection) {
        if let Some(mut output) = lock(&self.output).take() {
            output.update(keyboard, false, None);
        }
    }

    fn watch(&self, keyboard: &Connection, background: &Background, dir: PathBuf) {
        let mut codex = Poll::default();
        loop {
            let settings = self.status().settings;
            let front = background.status();
            let enabled = settings.mode != Mode::Off && !front.paused;
            let mut data = Readings::default();
            let time = sources::now();
            if enabled {
                if settings.metric != Metric::Task && settings.mode != Mode::Codex {
                    data.claude = sources::claude(&dir, time);
                }
                if settings.metric == Metric::Task || settings.mode == Mode::Auto {
                    data.claude_task = sources::task(&dir, "claude", time);
                    data.codex_task = sources::task(&dir, "codex", time);
                }
                data.select(front.app.as_deref());
            }
            if enabled && settings.needs_codex() {
                codex.tick();
                data.codex = codex.limits.clone().fresh(time);
            } else {
                codex = Poll::default();
            }
            let wanted = if enabled && !front.resting {
                data.frame(&settings)
            } else {
                None
            };
            let state = {
                let mut out = lock(&self.output);
                let Some(output) = out.as_mut() else { return };
                output.update(keyboard, enabled, wanted)
            };
            {
                let mut status = lock(&self.status);
                if status.settings == settings {
                    status.readings = data;
                    status.output = state;
                    status.paused = front.paused;
                    status.resting = front.resting;
                    if settings.mode != Mode::Off {
                        status.problem = codex.problem.clone();
                    }
                }
            }
            thread::sleep(Duration::from_millis(500));
        }
    }
}

// A slow or missing CLI must never stall the overlay heartbeat or foreground watcher.
#[derive(Default)]
struct Poll {
    started: Option<Instant>,
    pending: Option<mpsc::Receiver<Result<Limits>>>,
    limits: Limits,
    problem: Option<String>,
}

impl Poll {
    fn tick(&mut self) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(Ok(limits)) => {
                    self.limits = limits;
                    self.problem = None;
                }
                Ok(Err(error)) => {
                    self.problem = Some(error.to_string());
                    self.limits = Limits::default();
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => self.problem = Some("Codex usage reader stopped.".into()),
            }
            self.pending = None;
        }
        if self
            .started
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(120))
        {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            self.started = Some(Instant::now());
            thread::spawn(move || {
                let _ = tx.send(codex::fetch());
            });
        }
    }
}
