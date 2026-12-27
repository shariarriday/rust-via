//! Break reminder: the lights change colour once you have worked for long enough, and
//! go back once you have rested. Unlike the focus timer it follows what you do, not
//! the clock.

use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::fields::Field;
use super::{Context, Effect, Settings, Tick, shaded};
use crate::color;
use crate::lighting::{Frame, Meter, Paint};
use crate::platform::Presence;

const LOOK: Duration = Duration::from_secs(2);
/// Reading or thinking for so long still counts as work.
const PAUSE: Duration = Duration::from_secs(60);
/// The light grows this long, so it does not startle.
const GROWING: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakSettings {
    /// Minutes.
    pub work: u8,
    pub rest: u8,
    pub color: String,
    pub keys: bool,
}

impl Default for BreakSettings {
    fn default() -> Self {
        Self {
            work: 50,
            rest: 5,
            color: "#ff9000".into(),
            keys: true,
        }
    }
}

impl Settings for BreakSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            (10..=180).contains(&self.work),
            "work must be 10 to 180 minutes"
        );
        ensure!(
            (2..=60).contains(&self.rest),
            "the rest must be 2 to 60 minutes"
        );
        color::check([&self.color])
    }
}

fn minutes(minutes: u8) -> Duration {
    Duration::from_secs(60 * u64::from(minutes))
}

#[derive(Default)]
pub struct Breaks {
    presence: Option<Presence>,
    looked: Option<Instant>,
    /// Since the last rest.
    worked: Duration,
}

impl Effect for Breaks {
    type Settings = BreakSettings;
    const ID: &'static str = "breaks";
    const NAME: &'static str = "Break reminder";
    const DESCRIPTION: &'static str =
        "The lights change colour when you have worked for long, until you have rested.";

    fn fields() -> Vec<Field> {
        vec![
            Field::number("work", "Remind me after", [10.0, 180.0, 5.0], " min"),
            Field::number("rest", "A rest takes", [2.0, 60.0, 1.0], " min"),
            Field::color("color", "Colour"),
            Field::switch("keys", "Light the keys too"),
        ]
    }

    fn tick(&mut self, settings: &BreakSettings, _: &Context) -> Result<Tick> {
        let presence = self.presence.get_or_insert_with(Presence::new);
        let Some(idle) = presence.read().idle else {
            let problem = "This desktop does not tell whether somebody is there.";
            return Ok(Tick {
                problem: Some(problem.into()),
                ..Tick::new(Paint::default(), LOOK)
            });
        };
        let now = Instant::now();
        let passed = now - self.looked.replace(now).unwrap_or(now);
        self.note(idle, passed, settings);
        Ok(Tick::new(self.draw(idle, settings), LOOK))
    }
}

impl Breaks {
    fn note(&mut self, idle: Duration, passed: Duration, settings: &BreakSettings) {
        // After sleeping, much time passed without a look.
        if idle.max(passed) >= minutes(settings.rest) {
            self.worked = Duration::ZERO;
        } else if idle < PAUSE {
            self.worked += passed;
        }
    }

    fn draw(&self, idle: Duration, settings: &BreakSettings) -> Paint {
        let Some(over) = self.worked.checked_sub(minutes(settings.work)) else {
            return Paint::default();
        };
        let color = color::parse_hex(&settings.color).unwrap_or_default();
        let light = (over.as_secs_f32() / GROWING.as_secs_f32()).min(1.0);
        let color = shaded(color, light);
        // The bar shows how much of the rest is done.
        let rested = idle.as_secs_f32() / minutes(settings.rest).as_secs_f32();
        let strip = match idle >= PAUSE {
            true => Frame::Meters(vec![Meter {
                fill: Some((rested * 100.0) as u8),
                color,
            }]),
            false => Frame::Colors(vec![color]),
        };
        Paint {
            strip: Some(strip),
            keys: settings.keys.then_some(color),
            ..Paint::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    /// Works in steps of ten seconds.
    fn work(breaks: &mut Breaks, minutes: u32, settings: &BreakSettings) {
        for _ in 0..minutes * 6 {
            breaks.note(SECOND, SECOND * 10, settings);
        }
    }

    #[test]
    fn reminds_after_work_until_rested() {
        let settings = BreakSettings::default();
        let mut breaks = Breaks::default();
        work(&mut breaks, 49, &settings);
        assert_eq!(breaks.draw(SECOND, &settings), Paint::default());
        work(&mut breaks, 1, &settings);
        let first = breaks.draw(SECOND, &settings).keys.unwrap();
        work(&mut breaks, 10, &settings);
        let later = breaks.draw(SECOND, &settings);
        assert!(first[0] < 255, "begins softly");
        assert_eq!(later.keys, Some([255, 0x90, 0]));

        // Half of the rest.
        let idle = SECOND * 150;
        breaks.note(idle, SECOND * 2, &settings);
        let Some(Frame::Meters(meters)) = breaks.draw(idle, &settings).strip else {
            panic!("shows how much of the rest is done");
        };
        assert_eq!(meters[0].fill, Some(50));
        assert!(breaks.draw(SECOND, &settings).keys.is_some(), "too short");
        breaks.note(SECOND * 300, SECOND * 2, &settings);
        assert_eq!(breaks.draw(SECOND * 300, &settings), Paint::default());
    }

    #[test]
    fn counts_neither_pauses_nor_sleep_as_work() {
        let settings = BreakSettings::default();
        let mut breaks = Breaks::default();
        work(&mut breaks, 20, &settings);
        for _ in 0..60 {
            breaks.note(PAUSE * 2, SECOND * 2, &settings);
        }
        assert_eq!(breaks.worked, minutes(20));
        breaks.note(Duration::ZERO, SECOND * 3600, &settings);
        assert_eq!(breaks.worked, Duration::ZERO, "slept");
    }
}
