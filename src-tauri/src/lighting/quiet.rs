//! Lights that go out while nobody looks at them, and dimmer ones at night.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::Lights;
use crate::platform::{self, Away, Presence};

const LOOK: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Quiet {
    /// Lights out while the computer is locked or its screen is off.
    pub locked: bool,
    /// Lights out after this many minutes without a key or the mouse; 0 is never.
    pub idle: u16,
    /// Dimmer lights at night, from one time to another such as `22:30`.
    pub night: bool,
    pub from: String,
    pub to: String,
    /// Percent of the usual brightness at night.
    pub brightness: u8,
}

impl Default for Quiet {
    fn default() -> Self {
        Self {
            locked: false,
            idle: 0,
            night: false,
            from: "22:00".into(),
            to: "07:00".into(),
            brightness: 30,
        }
    }
}

impl Quiet {
    pub fn check(&self) -> Result<()> {
        ensure!(self.brightness <= 100, "the brightness must be 0 to 100%");
        for text in [&self.from, &self.to] {
            minutes(text).with_context(|| format!("\"{text}\" is not a time such as 22:30"))?;
        }
        Ok(())
    }

    fn lights_out(&self, away: Away) -> bool {
        let idle = Duration::from_secs(60 * u64::from(self.idle));
        let nobody = away.idle.is_some_and(|since| since >= idle);
        (self.locked && (away.locked || away.screen_off)) || (self.idle > 0 && nobody)
    }

    /// The brightness at a time of day, in minutes since midnight; `None` for the usual.
    fn dimmed(&self, now: u16) -> Option<u8> {
        let (from, to) = (minutes(&self.from)?, minutes(&self.to)?);
        let night = match from <= to {
            true => (from..to).contains(&now),
            false => now >= from || now < to,
        };
        (self.night && night).then_some(self.brightness)
    }
}

/// Minutes since midnight.
fn minutes(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Keeps `lights` in step with the user and the clock.
pub fn follow(lights: Arc<Lights>) {
    thread::spawn(move || {
        let mut presence = None;
        loop {
            let quiet = lights.quiet();
            let away = match quiet.locked || quiet.idle > 0 {
                true => presence.get_or_insert_with(Presence::new).read(),
                false => Away::default(),
            };
            let dimmed = quiet.dimmed(platform::minute_of_day());
            lights.set_quiet(quiet.lights_out(away), dimmed);
            thread::sleep(LOOK);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_dark_when_nobody_looks() {
        let quiet = Quiet {
            locked: true,
            idle: 5,
            ..Quiet::default()
        };
        let away = |locked, screen_off, minutes: u64| Away {
            locked,
            screen_off,
            idle: Some(Duration::from_secs(minutes * 60)),
        };
        assert!(!quiet.lights_out(away(false, false, 4)));
        assert!(quiet.lights_out(away(false, false, 5)));
        assert!(quiet.lights_out(away(true, false, 0)));
        assert!(quiet.lights_out(away(false, true, 0)));
        assert!(!Quiet::default().lights_out(away(true, true, 999)));
    }

    #[test]
    fn dims_at_night_past_midnight() {
        let night = |from: &str, to: &str| Quiet {
            night: true,
            from: from.into(),
            to: to.into(),
            ..Quiet::default()
        };
        let late = night("22:30", "07:00");
        for (now, dimmed) in [
            (1349, false),
            (1350, true),
            (0, true),
            (419, true),
            (420, false),
        ] {
            assert_eq!(late.dimmed(now).is_some(), dimmed, "{now}");
        }
        let nap = night("13:00", "14:00");
        assert_eq!((nap.dimmed(780), nap.dimmed(840)), (Some(30), None));
        assert_eq!(Quiet::default().dimmed(0), None, "off");
    }

    #[test]
    fn checks_the_times() {
        let mut quiet = Quiet::default();
        quiet.check().unwrap();
        quiet.to = "24:00".into();
        let error = quiet.check().unwrap_err().to_string();
        assert_eq!(error, "\"24:00\" is not a time such as 22:30");
        quiet = Quiet {
            brightness: 101,
            ..Quiet::default()
        };
        assert!(quiet.check().is_err());
    }
}
