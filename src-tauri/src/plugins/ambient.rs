//! Ambient light: the light bar continues the bottom edge of the screen.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Context, Effect, Settings, Tick};
use crate::color::{self, Rgb};
use crate::device::MAX_COLORS;
use crate::lighting::{Frame, Paint};
use crate::platform::{self, Capture};

/// Samples across and down the lower half of the screen.
const GRID: (i32, i32) = (MAX_COLORS as i32, 6);
/// Rows blended into the light; enough to be steady, few enough to be local.
const ROWS: usize = 2;
/// Darker than this, a whole row counts as a film's black border.
const BORDER: f32 = 0.04;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AmbientSettings {
    /// The display to follow, by its place in the list: the primary one is 0.
    pub display: usize,
    /// Updates per second.
    pub rate: u8,
    /// Percent of the old colour each update keeps: higher is calmer.
    pub smoothing: u8,
    /// Percent of the screen's saturation.
    pub saturation: u16,
    /// Also give the keys the screen's average colour.
    pub keys: bool,
}

impl Default for AmbientSettings {
    fn default() -> Self {
        Self {
            display: 0,
            rate: 20,
            smoothing: 60,
            saturation: 130,
            keys: false,
        }
    }
}

impl Settings for AmbientSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            (1..=30).contains(&self.rate),
            "updates per second must be 1 to 30"
        );
        ensure!(self.smoothing <= 95, "smoothing must be 0 to 95%");
        ensure!(self.saturation <= 300, "saturation must be 0 to 300%");
        Ok(())
    }
}

#[derive(Default)]
pub struct Ambient {
    /// The display being sampled, and how.
    capture: Option<(usize, Capture)>,
    shown: Vec<[f32; 3]>,
}

impl Effect for Ambient {
    type Settings = AmbientSettings;
    const ID: &'static str = "ambient";
    const NAME: &'static str = "Ambient screen light";
    const DESCRIPTION: &'static str =
        "The light bar shows the colours along the bottom of your screen.";
    const RESTS_IN_THE_DARK: bool = true;

    fn tick(&mut self, settings: &AmbientSettings, _: &Context) -> Result<Tick> {
        if self
            .capture
            .as_ref()
            .is_none_or(|(display, _)| *display != settings.display)
        {
            let lower = platform::area(settings.display)?.lower_half();
            self.capture = Some((settings.display, Capture::new(lower, GRID)?));
        }
        let (_, capture) = self.capture.as_mut().expect("opened above");
        let samples = match capture.sample() {
            Ok(samples) => samples,
            Err(error) => {
                // The display may have changed: start over next time.
                self.capture = None;
                return Err(error);
            }
        };
        let paint = self.blend(&samples, settings);
        Ok(Tick::new(
            paint,
            Duration::from_secs(1) / u32::from(settings.rate),
        ))
    }
}

impl Ambient {
    /// Eases towards the colours of the screen's lowest rows.
    fn blend(&mut self, samples: &[Rgb], settings: &AmbientSettings) -> Paint {
        let target = edge(samples).map(|c| color::saturate(c, settings.saturation));
        let target: Vec<_> = target.collect();
        if self.shown.len() != target.len() {
            self.shown = target;
        } else {
            for (shown, target) in self.shown.iter_mut().zip(target) {
                *shown = color::ease(*shown, target, settings.smoothing);
            }
        }
        let average = mean(self.shown.iter().copied());
        Paint {
            strip: Some(Frame::Colors(
                self.shown.iter().map(|&c| color::from_unit(c)).collect(),
            )),
            keys: settings.keys.then(|| color::from_unit(average)),
            ..Paint::default()
        }
    }
}

/// The colour of each column near the bottom, skipping a film's black border.
fn edge(samples: &[Rgb]) -> impl Iterator<Item = [f32; 3]> {
    let columns = GRID.0 as usize;
    let rows: Vec<Vec<[f32; 3]>> = samples
        .chunks(columns)
        .rev()
        .map(|row| row.iter().map(|&c| color::to_unit(c)).collect())
        .collect();
    let lit = |row: &Vec<[f32; 3]>| row.iter().flatten().any(|&part| part > BORDER);
    // On a black screen there is nothing to skip to.
    let first = rows.iter().position(lit).unwrap_or(0);
    let near: Vec<_> = rows.into_iter().skip(first).take(ROWS).collect();
    (0..columns).map(move |column| mean(near.iter().map(|row| row[column])))
}

fn mean(colors: impl Iterator<Item = [f32; 3]>) -> [f32; 3] {
    let (mut sum, mut count) = ([0.0; 3], 0.0_f32);
    for color in colors {
        (0..3).for_each(|i| sum[i] += color[i]);
        count += 1.0;
    }
    sum.map(|part| part / count.max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [255, 0, 0];
    const BLUE: Rgb = [0, 0, 255];
    const BLACK: Rgb = [0, 0, 0];

    fn screen(rows: [Rgb; 6]) -> Vec<Rgb> {
        rows.iter().flat_map(|&c| [c; MAX_COLORS]).collect()
    }

    fn plain(smoothing: u8) -> AmbientSettings {
        AmbientSettings {
            smoothing,
            saturation: 100,
            keys: true,
            ..Default::default()
        }
    }

    fn colors(paint: &Paint) -> Vec<Rgb> {
        match &paint.strip {
            Some(Frame::Colors(colors)) => colors.clone(),
            other => panic!("not colours: {other:?}"),
        }
    }

    #[test]
    fn follows_the_bottom_edge_from_left_to_right() {
        let mut samples = screen([BLUE, BLUE, BLUE, BLUE, RED, RED]);
        // The right half of the two lowest rows.
        for row in 4..6 {
            samples[row * MAX_COLORS + 4..][..4].fill([0, 255, 0]);
        }
        let paint = Ambient::default().blend(&samples, &plain(0));
        assert_eq!(colors(&paint)[..4], [RED; 4]);
        assert_eq!(colors(&paint)[4..], [[0, 255, 0]; 4]);
        assert_eq!(paint.keys, Some([128, 128, 0]));
    }

    #[test]
    fn looks_past_the_black_border_of_a_film() {
        let film = screen([BLUE, BLUE, BLUE, RED, BLACK, BLACK]);
        let paint = Ambient::default().blend(&film, &plain(0));
        assert_eq!(colors(&paint), [[128, 0, 128]; MAX_COLORS]);
        let night = Ambient::default().blend(&screen([BLACK; 6]), &plain(0));
        assert_eq!(colors(&night), [BLACK; MAX_COLORS]);
    }

    #[test]
    fn eases_from_one_scene_to_the_next() {
        let mut ambient = Ambient::default();
        ambient.blend(&screen([RED; 6]), &plain(50));
        let paint = ambient.blend(&screen([BLUE; 6]), &plain(50));
        assert_eq!(colors(&paint), [[128, 0, 128]; MAX_COLORS]);
    }
}
