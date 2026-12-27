//! How much of the Claude and Codex limits is used, as meters on the light bar.

mod codex;
mod model;
mod sources;

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{Value, json};

use super::{Context, Effect, Tick};
use crate::lighting::Paint;
use model::{Metric, Mode, Readings, UsageSettings};
use sources::Limits;
pub use sources::bridge;

const POLL: Duration = Duration::from_millis(500);
/// How often to ask Codex, which starts a program each time.
const CODEX_POLL: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Usage {
    codex: Codex,
    readings: Readings,
}

impl Effect for Usage {
    type Settings = UsageSettings;
    const ID: &'static str = "usage";
    const NAME: &'static str = "Claude and Codex limits";
    const DESCRIPTION: &'static str =
        "The light bar fills up as you use your Claude and Codex limits.";

    fn tick(&mut self, settings: &UsageSettings, context: &Context) -> Result<Tick> {
        let (dir, time) = (sources::dir()?, sources::now());
        let tasks = settings.metric == Metric::Task;
        let mut readings = Readings::default();
        if !tasks && settings.mode != Mode::Codex {
            readings.claude = sources::claude(&dir, time);
        }
        if tasks || settings.mode == Mode::Auto {
            readings.claude_task = sources::task(&dir, "claude", time);
            readings.codex_task = sources::task(&dir, "codex", time);
        }
        if !tasks && settings.mode != Mode::Claude {
            self.codex.poll();
            readings.codex = self.codex.limits.clone().fresh(time);
        } else {
            self.codex = Codex::default();
        }
        readings.select(context.app.as_deref());
        let paint = Paint {
            strip: readings.frame(settings),
            keys: None,
        };
        self.readings = readings;
        Ok(Tick {
            problem: self.codex.problem.clone(),
            ..Tick::new(paint, POLL)
        })
    }

    fn readings(&self) -> Value {
        let mut value = serde_json::to_value(&self.readings).unwrap_or_default();
        // Claude Code's status line runs this program: the setup guide shows how.
        let program = std::env::current_exe().unwrap_or_default();
        value["executable"] = json!(program.to_string_lossy());
        value
    }
}

/// Codex's limits, asked for now and then on a thread of its own: a slow or
/// missing program must not hold up the light bar.
#[derive(Default)]
struct Codex {
    asked: Option<Instant>,
    answer: Option<Receiver<Result<Limits>>>,
    limits: Limits,
    problem: Option<String>,
}

impl Codex {
    fn poll(&mut self) {
        if let Some(answer) = &self.answer {
            (self.limits, self.problem) = match answer.try_recv() {
                Ok(Ok(limits)) => (limits, None),
                Ok(Err(error)) => (Limits::default(), Some(format!("{error:#}"))),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => (
                    Limits::default(),
                    Some("Codex usage reader stopped.".into()),
                ),
            };
            self.answer = None;
        }
        if self.asked.is_none_or(|at| at.elapsed() >= CODEX_POLL) {
            let (send, answer) = mpsc::channel();
            (self.answer, self.asked) = (Some(answer), Some(Instant::now()));
            thread::spawn(move || send.send(codex::fetch()));
        }
    }
}
