//! Focus timer: the light bar drains while you work, then while you rest, and
//! starts again. It runs for as long as the plugin is on, so a hotkey that turns
//! the plugin on starts it.

use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Context, Effect, Settings, Tick, flash, number_row, shaded};
use crate::color;
use crate::lighting::{Frame, Marks, Meter, Paint};

/// Flashes when it is time to rest, and to work again.
const FLASHES: u8 = 4;
/// Often enough to flash.
const LOOK: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimerSettings {
    /// Minutes to work, and to rest; 0 leaves the rest out.
    pub work: u8,
    pub rest: u8,
    pub work_color: String,
    pub rest_color: String,
    /// Dim the keys as time goes by.
    pub keys: bool,
    /// Show it on the number row, where the firmware can light single keys.
    pub row: bool,
}

impl Default for TimerSettings {
    fn default() -> Self {
        Self {
            work: 25,
            rest: 5,
            work_color: "#ff5a00".into(),
            rest_color: "#00c8ff".into(),
            keys: false,
            row: false,
        }
    }
}

impl Settings for TimerSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            (1..=180).contains(&self.work),
            "work must be 1 to 180 minutes"
        );
        ensure!(self.rest <= 60, "the rest must be 0 to 60 minutes");
        color::check([&self.work_color, &self.rest_color])
    }
}

/// Where the timer is.
#[derive(Debug, PartialEq)]
struct Phase {
    resting: bool,
    /// Since it began, and until it ends.
    gone: Duration,
    left: Duration,
}

fn phase(elapsed: Duration, settings: &TimerSettings) -> Phase {
    let minutes = |n: u8| Duration::from_secs(60 * u64::from(n));
    let (work, rest) = (minutes(settings.work), minutes(settings.rest));
    let round = (work + rest).as_millis().max(1);
    let at = Duration::from_millis((elapsed.as_millis() % round) as u64);
    let resting = at >= work;
    let (gone, whole) = if resting {
        (at - work, rest)
    } else {
        (at, work)
    };
    Phase {
        resting,
        gone,
        left: whole - gone,
    }
}

#[derive(Default)]
pub struct Timer {
    started: Option<Instant>,
    now: Value,
}

impl Effect for Timer {
    type Settings = TimerSettings;
    const ID: &'static str = "timer";
    const NAME: &'static str = "Focus timer";
    const DESCRIPTION: &'static str =
        "The light bar drains while you work, then while you rest. Turning it on starts it.";

    fn tick(&mut self, settings: &TimerSettings, _: &Context) -> Result<Tick> {
        let started = *self.started.get_or_insert_with(Instant::now);
        let phase = phase(started.elapsed(), settings);
        self.now = json!({ "resting": phase.resting, "left": phase.left.as_secs() });
        Ok(Tick::new(draw(&phase, settings), LOOK))
    }

    fn readings(&self) -> Value {
        self.now.clone()
    }
}

fn draw(phase: &Phase, settings: &TimerSettings) -> Paint {
    let color = match phase.resting {
        true => &settings.rest_color,
        false => &settings.work_color,
    };
    let color = color::parse_hex(color).unwrap_or_default();
    let left = phase.left.as_secs_f32() / (phase.left + phase.gone).as_secs_f32();
    let meter = |fill: f32| Meter {
        fill: Some(fill.ceil() as u8),
        color,
    };
    let lit = flash(phase.gone, FLASHES);
    let meters = vec![meter(match lit {
        Some(false) => 0.0,
        _ => left * 100.0,
    })];
    let keys = match lit {
        Some(true) => Some(color),
        Some(false) => Some([0; 3]),
        None => Some(shaded(color, left)),
    };
    Paint {
        marks: match settings.row {
            true => number_row(&meters),
            false => Marks::default(),
        },
        strip: Some(Frame::Meters(meters)),
        keys: keys.filter(|_| settings.keys),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes: f32, settings: &TimerSettings) -> Phase {
        phase(Duration::from_secs_f32(minutes * 60.0), settings)
    }

    #[test]
    fn works_rests_and_starts_again() {
        let settings = TimerSettings::default();
        let minutes = |phase: &Phase| (phase.resting, phase.left.as_secs() / 60);
        assert_eq!(minutes(&at(0.0, &settings)), (false, 25));
        assert_eq!(minutes(&at(20.0, &settings)), (false, 5));
        assert_eq!(minutes(&at(25.0, &settings)), (true, 5));
        assert_eq!(minutes(&at(30.0, &settings)), (false, 25));
        let restless = TimerSettings {
            rest: 0,
            ..TimerSettings::default()
        };
        assert_eq!(minutes(&at(25.0, &restless)), (false, 25));
    }

    #[test]
    fn drains_the_bar_and_flashes_when_it_turns() {
        let settings = TimerSettings {
            work_color: "#ff0000".into(),
            keys: true,
            row: true,
            ..TimerSettings::default()
        };
        let paint = draw(&at(12.5, &settings), &settings);
        let half = Meter {
            fill: Some(50),
            color: [255, 0, 0],
        };
        assert_eq!(paint.strip, Some(Frame::Meters(vec![half])));
        assert_eq!(paint.marks.len(), 10);
        let flashing = |ms: u64| {
            let phase = phase(Duration::from_millis(ms), &settings);
            draw(&phase, &settings).keys.unwrap()
        };
        assert_eq!(flashing(100), [255, 0, 0]);
        assert_eq!(flashing(400), [0, 0, 0]);
    }

    #[test]
    fn checks_its_settings() {
        let mut settings = TimerSettings::default();
        settings.check().unwrap();
        settings.work = 0;
        assert!(settings.check().is_err());
        settings = TimerSettings {
            rest_color: "blue".into(),
            ..TimerSettings::default()
        };
        assert!(settings.check().unwrap_err().to_string().contains("blue"));
    }
}
