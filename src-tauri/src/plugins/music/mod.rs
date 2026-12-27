//! Music light: the light bar moves with what the computer plays.

mod analysis;

use std::time::Duration;

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::{Context, Effect, Settings, Tick};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Meter, Paint};
use crate::platform::Audio;
use analysis::{Analyser, BANDS, Levels};

/// Time between pictures.
const BEAT: Duration = Duration::from_millis(33);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Bass on the left to treble on the right.
    Spectrum,
    /// The whole bar beats with the bass.
    Pulse,
    /// The bar fills up with loudness.
    Level,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MusicSettings {
    pub style: Style,
    /// Rainbow colours instead of `color`.
    pub rainbow: bool,
    pub color: String,
    /// Percent: higher reacts to quieter parts.
    pub sensitivity: u16,
    /// Percent of the old level each picture keeps while falling.
    pub smoothing: u8,
    /// Also light the keys with the beat.
    pub keys: bool,
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            style: Style::Spectrum,
            rainbow: true,
            color: "#7c4dff".into(),
            sensitivity: 100,
            smoothing: 70,
            keys: false,
        }
    }
}

impl Settings for MusicSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            color::parse_hex(&self.color).is_some(),
            "choose a colour such as #7c4dff"
        );
        ensure!(
            (25..=400).contains(&self.sensitivity),
            "sensitivity must be 25 to 400%"
        );
        ensure!(self.smoothing <= 95, "smoothing must be 0 to 95%");
        Ok(())
    }
}

#[derive(Default)]
pub struct Music {
    audio: Option<Audio>,
    analyser: Analyser,
}

impl Effect for Music {
    type Settings = MusicSettings;
    const ID: &'static str = "music";
    const NAME: &'static str = "Music light";
    const DESCRIPTION: &'static str = "The light bar moves with the sound your computer plays.";
    const RESTS_IN_THE_DARK: bool = true;

    fn tick(&mut self, settings: &MusicSettings, _: &Context) -> Result<Tick> {
        let audio = match &mut self.audio {
            Some(audio) => audio,
            None => self.audio.insert(Audio::open()?),
        };
        let Some(samples) = audio.read() else {
            self.audio = None;
            bail!("the sound output went away");
        };
        let levels = self.analyser.hear(&samples, audio.rate, settings.smoothing);
        let paint = levels.map(|levels| draw(&levels, settings));
        Ok(Tick::new(paint.unwrap_or_default(), BEAT))
    }
}

fn draw(levels: &Levels, settings: &MusicSettings) -> Paint {
    let sensitivity = f32::from(settings.sensitivity) / 100.0;
    let fixed = color::parse_hex(&settings.color).unwrap_or_default();
    let shade = |place: f32| match settings.rainbow {
        // Stops short of a full turn, so both ends differ.
        true => color::from_hue(place * 300.0),
        false => fixed,
    };
    let lit = |color: Rgb, level: f32| {
        let level = (level * sensitivity).min(1.0);
        color::from_unit(color::to_unit(color).map(|part| part * level))
    };
    let beat = lit(shade(levels.tone), levels.bass);
    let strip = match settings.style {
        Style::Spectrum => Frame::Colors(
            (0..BANDS)
                .map(|i| lit(shade(i as f32 / (BANDS - 1) as f32), levels.bands[i]))
                .collect(),
        ),
        Style::Pulse => Frame::Colors(vec![beat]),
        Style::Level => {
            let loud = (levels.loudness * sensitivity).min(1.0);
            Frame::Meters(vec![Meter {
                fill: Some((loud * 100.0).round() as u8),
                color: shade(1.0 - loud),
            }])
        }
    };
    Paint {
        strip: Some(strip),
        keys: settings.keys.then_some(beat),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels() -> Levels {
        let mut bands = [0.0; BANDS];
        bands[0] = 1.0;
        bands[BANDS - 1] = 0.5;
        Levels {
            bands,
            bass: 1.0,
            loudness: 0.5,
            tone: 0.0,
        }
    }

    #[test]
    fn draws_bass_left_and_treble_right() {
        let Some(Frame::Colors(bar)) = draw(&levels(), &MusicSettings::default()).strip else {
            panic!("not colours");
        };
        assert_eq!(bar[0], [255, 0, 0]);
        assert_eq!(bar[1..BANDS - 1], [[0; 3]; BANDS - 2]);
        assert_eq!(bar[BANDS - 1], [128, 0, 128]);
    }

    #[test]
    fn beats_and_fills_in_the_chosen_colour() {
        let mut settings = MusicSettings {
            style: Style::Pulse,
            rainbow: false,
            color: "#0000ff".into(),
            keys: true,
            ..Default::default()
        };
        let paint = draw(&levels(), &settings);
        assert_eq!(paint.strip, Some(Frame::Colors(vec![[0, 0, 255]])));
        assert_eq!(paint.keys, Some([0, 0, 255]));

        settings.style = Style::Level;
        settings.sensitivity = 400;
        let full = Meter {
            fill: Some(100),
            color: [0, 0, 255],
        };
        assert_eq!(
            draw(&levels(), &settings).strip,
            Some(Frame::Meters(vec![full]))
        );
    }

    #[test]
    fn checks_settings() {
        let check = |change: fn(&mut MusicSettings)| {
            let mut settings = MusicSettings::default();
            change(&mut settings);
            settings.check().is_ok()
        };
        assert!(check(|_| {}));
        assert!(!check(|s| s.color = "blue".into()));
        assert!(!check(|s| s.sensitivity = 0));
        assert!(!check(|s| s.smoothing = 100));
    }
}
