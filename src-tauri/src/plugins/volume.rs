//! Volume: the lights show how loud the computer is, for a moment, whenever that
//! changes.

use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::fields::Field;
use super::{Context, Effect, Settings, Tick, number_row, shaded};
use crate::color;
use crate::lighting::{Frame, Marks, Meter, Paint};
use crate::platform::{Loudness, VolumeWatcher};

const LOOK: Duration = Duration::from_millis(100);
const SHOWN: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VolumeSettings {
    pub color: String,
    pub muted_color: String,
    pub keys: bool,
    pub row: bool,
}

impl Default for VolumeSettings {
    fn default() -> Self {
        Self {
            color: "#30ff90".into(),
            muted_color: "#ff2020".into(),
            keys: true,
            row: false,
        }
    }
}

impl Settings for VolumeSettings {
    fn check(&self) -> Result<()> {
        color::check([&self.color, &self.muted_color])
    }
}

#[derive(Default)]
pub struct Volume {
    watcher: Option<VolumeWatcher>,
    last: Option<Loudness>,
    changed: Option<Instant>,
}

impl Effect for Volume {
    type Settings = VolumeSettings;
    const ID: &'static str = "volume";
    const NAME: &'static str = "Volume";
    const DESCRIPTION: &'static str =
        "The lights show the volume for a moment, whenever it changes.";

    fn fields() -> Vec<Field> {
        vec![
            Field::color("color", "Volume colour"),
            Field::color("mutedColor", "Muted colour"),
            Field::switch("keys", "Light the keys too: brighter when louder"),
            Field::switch(
                "row",
                "Show it on the keys 1 to 0 (needs the firmware extension)",
            ),
        ]
    }

    fn tick(&mut self, settings: &VolumeSettings, _: &Context) -> Result<Tick> {
        let watcher = match &mut self.watcher {
            Some(watcher) => watcher,
            none => none.insert(VolumeWatcher::open()?),
        };
        let now = watcher.read()?;
        self.note(now, Instant::now());
        let shown = self.changed.filter(|at| at.elapsed() < SHOWN);
        let paint = shown.map(|_| draw(now, settings));
        Ok(Tick::new(paint.unwrap_or_default(), LOOK))
    }
}

impl Volume {
    fn note(&mut self, now: Loudness, at: Instant) {
        // How loud it is to begin with is no news.
        if self.last.replace(now).is_some_and(|last| last != now) {
            self.changed = Some(at);
        }
    }
}

fn draw(now: Loudness, settings: &VolumeSettings) -> Paint {
    let color = if now.muted {
        &settings.muted_color
    } else {
        &settings.color
    };
    let color = color::parse_hex(color).unwrap_or_default();
    let percent = now.percent.min(100) as u8;
    let meters = vec![Meter {
        fill: Some(percent),
        color,
    }];
    Paint {
        marks: match settings.row {
            true => number_row(&meters),
            false => Marks::default(),
        },
        keys: settings
            .keys
            .then(|| shaded(color, f32::from(percent) / 100.0)),
        strip: Some(Frame::Meters(meters)),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_changes_only() {
        let loud = |percent, muted| Loudness { percent, muted };
        let (mut volume, now) = (Volume::default(), Instant::now());
        volume.note(loud(30, false), now);
        assert_eq!(volume.changed, None, "nothing changed yet");
        volume.note(loud(30, false), now);
        assert_eq!(volume.changed, None);
        volume.note(loud(30, true), now);
        assert_eq!(volume.changed, Some(now));

        let mut settings = VolumeSettings::default();
        // There is no more than full.
        for percent in [100, 150, 300] {
            let keys = draw(loud(percent, false), &settings).keys;
            assert_eq!(keys, Some([0x30, 255, 0x90]), "{percent}");
        }
        assert_eq!(
            draw(loud(100, true), &settings).keys,
            Some([255, 0x20, 0x20])
        );
        assert!(draw(loud(50, false), &settings).marks.is_empty());
        settings.row = true;
        assert_eq!(draw(loud(50, false), &settings).marks.len(), 10);
    }
}
