//! Progress: the light bar fills up with a copy, a download, a song or a film.

use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Context, Effect, Settings, Tick, number_row, shaded};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Marks, Meter, Paint};
use crate::platform::{Progress as Item, Watcher};

/// Often enough for a bar that takes a minute to fill up, and little work.
const LOOK: Duration = Duration::from_secs(1);
/// As many as the light bar can show.
const MOST: usize = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProgressSettings {
    /// Follow tasks of programs, such as copies and downloads.
    pub tasks: bool,
    /// Follow the song or film that plays.
    pub media: bool,
    pub task_color: String,
    pub media_color: String,
    /// Brighten the keys as it goes on.
    pub keys: bool,
    /// Show it on the number row, where the firmware can light single keys.
    pub row: bool,
}

impl Default for ProgressSettings {
    fn default() -> Self {
        Self {
            tasks: true,
            media: true,
            task_color: "#18d860".into(),
            media_color: "#b040ff".into(),
            keys: false,
            row: false,
        }
    }
}

impl Settings for ProgressSettings {
    fn check(&self) -> Result<()> {
        color::check([&self.task_color, &self.media_color])
    }
}

/// What is under way, for the lights and the settings page.
#[derive(Debug, Clone, Default, Serialize)]
struct Activity {
    tasks: Vec<Item>,
    media: Option<Item>,
}

#[derive(Default)]
pub struct Progress {
    watcher: Option<Watcher>,
    activity: Activity,
}

impl Effect for Progress {
    type Settings = ProgressSettings;
    const ID: &'static str = "progress";
    const NAME: &'static str = "Progress";
    const DESCRIPTION: &'static str =
        "The light bar fills up with copies, downloads, and the song or film that plays.";

    fn tick(&mut self, settings: &ProgressSettings, _: &Context) -> Result<Tick> {
        let watcher = match &mut self.watcher {
            Some(watcher) => watcher,
            None => self.watcher.insert(Watcher::open()?),
        };
        self.activity = Activity {
            tasks: if settings.tasks {
                watcher.tasks()
            } else {
                Vec::new()
            },
            media: settings.media.then(|| watcher.media()).flatten(),
        };
        Ok(Tick::new(draw(&self.activity, settings), LOOK))
    }

    fn readings(&self) -> Value {
        serde_json::to_value(&self.activity).unwrap_or_default()
    }
}

/// Tasks from the left, then media. Two share the bar.
fn draw(activity: &Activity, settings: &ProgressSettings) -> Paint {
    let [task, media] = [&settings.task_color, &settings.media_color]
        .map(|text| color::parse_hex(text).unwrap_or_default());
    let tasks = activity.tasks.iter().map(|item| (item, task));
    let items = tasks.chain(activity.media.iter().map(|item| (item, media)));
    let items: Vec<(&Item, Rgb)> = items.take(MOST).collect();
    let Some(&(first, color)) = items.first() else {
        return Paint::default();
    };
    let meter = |&(item, color): &(&Item, Rgb)| Meter {
        fill: item.done.map(|done| (done * 100.0).round() as u8),
        color,
    };
    let meters: Vec<Meter> = items.iter().map(meter).collect();
    Paint {
        marks: match settings.row {
            true => number_row(&meters),
            false => Marks::default(),
        },
        strip: Some(Frame::Meters(meters)),
        keys: settings
            .keys
            .then(|| shaded(color, first.done.unwrap_or(0.5))),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: Rgb = [0, 255, 0];
    const BLUE: Rgb = [0, 0, 255];

    fn plain() -> ProgressSettings {
        ProgressSettings {
            task_color: "#00ff00".into(),
            media_color: "#0000ff".into(),
            keys: true,
            ..Default::default()
        }
    }

    fn item(done: Option<f32>) -> Item {
        Item {
            name: "x".into(),
            done,
        }
    }

    fn shown(tasks: &[Option<f32>], media: Option<f32>) -> (Vec<(Option<u8>, Rgb)>, Option<Rgb>) {
        let activity = Activity {
            tasks: tasks.iter().map(|&done| item(done)).collect(),
            media: media.map(|done| item(Some(done))),
        };
        let paint = draw(&activity, &plain());
        let Some(Frame::Meters(meters)) = paint.strip else {
            return (Vec::new(), paint.keys);
        };
        (
            meters.iter().map(|m| (m.fill, m.color)).collect(),
            paint.keys,
        )
    }

    #[test]
    fn fills_the_bar_with_a_task_or_a_song() {
        assert_eq!(shown(&[Some(0.374)], None).0, [(Some(37), GREEN)]);
        assert_eq!(shown(&[], Some(1.0)), (vec![(Some(100), BLUE)], Some(BLUE)));
        assert_eq!(shown(&[None], None).0, [(None, GREEN)], "busy");
        assert_eq!(shown(&[], None), (vec![], None));
    }

    #[test]
    fn shares_the_bar_between_two() {
        let both = [(Some(50), GREEN), (Some(25), BLUE)];
        assert_eq!(shown(&[Some(0.5)], Some(0.25)).0, both);
        let (three, _) = shown(&[Some(0.1), Some(0.2)], Some(0.25));
        assert_eq!(three, [(Some(10), GREEN), (Some(20), GREEN)]);
    }

    #[test]
    fn brightens_the_keys_as_it_goes_on() {
        let light = |done| shown(&[Some(done)], None).1.unwrap()[1];
        assert_eq!((light(0.0), light(1.0)), (38, 255));
        assert!(light(0.3) < light(0.6));
    }

    #[test]
    fn checks_settings() {
        assert!(plain().check().is_ok());
        let wrong = ProgressSettings {
            media_color: "blue".into(),
            ..plain()
        };
        assert!(wrong.check().is_err());
    }
}
