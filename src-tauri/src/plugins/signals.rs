//! Signals: any script or program flashes the lights with `rust-via --signal red`,
//! such as a build that is done or an assistant that waits for an answer.
//!
//! The running app finds the last signal in a file, so sending one takes no time.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Context, Effect, Settings, Tick, flash, this_program};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Paint};
use crate::store;

const FILE: &str = "signal.json";
/// Quick enough to feel like an answer.
const LOOK: Duration = Duration::from_millis(200);
/// While the lights flash.
const FLASHING: Duration = Duration::from_millis(50);
/// Older ones were sent while the app was not running.
const FRESH: Duration = Duration::from_secs(5);
/// Nobody means one that stays to last longer.
const LONGEST: Duration = Duration::from_secs(12 * 60 * 60);

const NAMES: [(&str, &str); 9] = [
    ("red", "#ff0000"),
    ("orange", "#ff6a00"),
    ("yellow", "#ffd000"),
    ("green", "#00ff40"),
    ("cyan", "#00e0ff"),
    ("blue", "#0040ff"),
    ("purple", "#9000ff"),
    ("pink", "#ff30a0"),
    ("white", "#ffffff"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SignalSettings {
    /// How often a signal flashes.
    pub flashes: u8,
    /// Flash the keys too.
    pub keys: bool,
}

impl Default for SignalSettings {
    fn default() -> Self {
        Self {
            flashes: 3,
            keys: true,
        }
    }
}

impl Settings for SignalSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            (1..=20).contains(&self.flashes),
            "a signal can flash 1 to 20 times"
        );
        Ok(())
    }
}

/// The last signal, as the file holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Signal {
    /// `None` ends one that stays.
    color: Option<String>,
    /// Keep the light on after flashing, until the next signal.
    stay: bool,
    /// When it was sent, in milliseconds.
    at: u64,
}

/// Sends a signal: a colour, optionally followed by `stay`, or `off`.
pub fn send(args: &[String]) -> Result<()> {
    store::post(&store::mailbox()?, FILE, &parse(args, now())?)
}

fn parse(args: &[String], at: u64) -> Result<Signal> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (color, stay) = match words[..] {
        ["off"] => {
            return Ok(Signal {
                color: None,
                stay: false,
                at,
            });
        }
        [color] => (color, false),
        [color, "stay"] => (color, true),
        _ => bail!("use: rust-via --signal <colour> [stay], or rust-via --signal off"),
    };
    let known = NAMES.iter().find(|(name, _)| *name == color);
    let color = known.map_or(color, |(_, hex)| hex);
    let names: Vec<&str> = NAMES.iter().map(|(name, _)| *name).collect();
    color::parse_hex(color)
        .with_context(|| format!("use #rrggbb or one of {}", names.join(", ")))?;
    Ok(Signal {
        color: Some(color.into()),
        stay,
        at,
    })
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.unwrap_or_default().as_millis() as u64
}

#[derive(Default)]
pub struct Signals {
    /// The last one looked at.
    seen: Option<Signal>,
    /// What is shown, since when, and whether it stays.
    shown: Option<(Rgb, Instant, bool)>,
}

impl Effect for Signals {
    type Settings = SignalSettings;
    const ID: &'static str = "signals";
    const NAME: &'static str = "Signals";
    const DESCRIPTION: &'static str =
        "Any script flashes the lights with one command: a build is done, a question waits.";

    fn tick(&mut self, settings: &SignalSettings, _: &Context) -> Result<Tick> {
        self.look(&store::mailbox()?.join(FILE), now());
        let paint = self.draw(settings);
        let next = if paint == Paint::default() {
            LOOK
        } else {
            FLASHING
        };
        Ok(Tick::new(paint, next))
    }

    fn readings(&self) -> Value {
        json!({ "executable": this_program() })
    }
}

impl Signals {
    fn look(&mut self, path: &Path, now: u64) {
        // One that cannot be read is being written: there is a next time.
        let Ok(Some(signal)) = store::load::<Signal>(path) else {
            return;
        };
        if self.seen.as_ref() == Some(&signal) {
            return;
        }
        let age = Duration::from_millis(now.saturating_sub(signal.at));
        let color = signal.color.as_deref().and_then(color::parse_hex);
        self.shown = color
            .filter(|_| age < if signal.stay { LONGEST } else { FRESH })
            .map(|color| (color, Instant::now(), signal.stay));
        self.seen = Some(signal);
    }

    fn draw(&mut self, settings: &SignalSettings) -> Paint {
        let Some((color, since, stay)) = self.shown else {
            return Paint::default();
        };
        let lit = match flash(since.elapsed(), settings.flashes) {
            Some(lit) => lit,
            None if stay && since.elapsed() < LONGEST => true,
            None => {
                self.shown = None;
                return Paint::default();
            }
        };
        // Dark in between, or it would not stand out from what else is shown.
        let color = if lit { color } else { [0; 3] };
        Paint {
            strip: Some(Frame::Colors(vec![color])),
            keys: settings.keys.then_some(color),
            ..Paint::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(words: &str) -> Result<Signal> {
        let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
        parse(&words, 1000)
    }

    #[test]
    fn understands_the_command_line() {
        let red = Signal {
            color: Some("#ff0000".into()),
            stay: false,
            at: 1000,
        };
        assert_eq!(signal("red").unwrap(), red);
        assert_eq!(signal("#ff0000").unwrap(), red);
        assert!(signal("red stay").unwrap().stay);
        assert_eq!(signal("off").unwrap().color, None);
        assert!(signal("").unwrap_err().to_string().starts_with("use: "));
        let error = signal("reddish").unwrap_err().to_string();
        assert!(error.contains("#rrggbb or one of red, orange"));
    }

    #[test]
    fn flashes_once_per_signal_and_stays_until_told() {
        let dir = std::env::temp_dir().join(format!("rust-via-signal-{}", std::process::id()));
        let path = dir.join(FILE);
        let settings = SignalSettings::default();
        let mut signals = Signals::default();
        let mut after = |words: &str, now: u64, elapsed: u64| {
            store::save(&path, &signal(words).unwrap()).unwrap();
            signals.look(&path, now);
            if let Some((_, since, _)) = &mut signals.shown {
                *since = Instant::now() - Duration::from_millis(elapsed);
            }
            signals.draw(&settings).keys
        };
        assert_eq!(after("red", 1000, 0), Some([255, 0, 0]));
        assert_eq!(after("red", 1000, 400), Some([0, 0, 0]), "dark in between");
        assert_eq!(after("red", 1000, 10_000), None);
        assert_eq!(after("red", 1000, 0), None, "the same one");
        assert_eq!(after("blue stay", 1000, 10_000), Some([0, 64, 255]));
        assert_eq!(after("off", 1000, 0), None);
        assert_eq!(after("red", 60_000, 0), None, "sent while not running");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
