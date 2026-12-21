//! Screen-matched lighting: turns samples of the screen into the keyboard's colour.
//!
//! The platform code samples a small grid of the screen; this module picks a
//! colour from it, eases towards it, and says which VIA settings show it.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::profiles::Setting;

/// A colour, red, green and blue.
pub type Rgb = [u8; 3];

/// How the keyboard follows the screen. Part of the settings file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenSettings {
    /// The display to follow, by its place in the list: the primary one is 0.
    pub display: usize,
    pub mode: ColorMode,
    /// Updates per second.
    pub rate: u8,
    /// How much of the previous colour each update keeps, in percent: higher is calmer.
    pub smoothing: u8,
    /// The keyboard's saturation as a percentage of the screen's.
    pub saturation: u16,
    /// Also follow how bright the screen is.
    pub follow_brightness: bool,
    /// The keyboard's colour setting, `[channel, id]`, holding hue and saturation.
    pub color: Vec<u8>,
    /// The keyboard's brightness setting, `[channel, id]`.
    pub brightness: Vec<u8>,
    /// The effect that shows one solid colour, if the keyboard needs one set.
    pub solid: Option<Setting>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// The screen's average colour.
    Average,
    /// The screen's most colourful areas count most, so grey and black matter less.
    Vivid,
}

impl Default for ScreenSettings {
    /// Suits QMK's RGB matrix, the NUT65's lighting.
    fn default() -> Self {
        Self {
            display: 0,
            mode: ColorMode::Vivid,
            rate: 10,
            smoothing: 60,
            saturation: 150,
            follow_brightness: false,
            color: vec![3, 4],
            brightness: vec![3, 1],
            solid: Some(Setting {
                command: vec![3, 2],
                value: vec![1],
            }),
        }
    }
}

pub const MAX_RATE: u8 = 30;
const MAX_SMOOTHING: u8 = 95;
const MAX_SATURATION: u16 = 300;
/// Below this brightness the screen's colour is too dark to tell.
const DARK: f32 = 0.04;

impl ScreenSettings {
    pub fn check(&self) -> Result<()> {
        if !(1..=MAX_RATE).contains(&self.rate) {
            bail!("updates per second must be 1 to {MAX_RATE}");
        }
        if self.smoothing > MAX_SMOOTHING {
            bail!("smoothing must be 0 to {MAX_SMOOTHING}%");
        }
        if self.saturation > MAX_SATURATION {
            bail!("saturation must be 0 to {MAX_SATURATION}%");
        }
        let solid_ok = self
            .solid
            .as_ref()
            .is_none_or(|s| s.command.len() == 2 && !s.value.is_empty());
        if self.color.len() != 2 || self.brightness.len() != 2 || !solid_ok {
            bail!("the colour, brightness and effect settings need a [channel, id] command");
        }
        Ok(())
    }
}

/// Follows the screen's colour, easing towards each new one.
#[derive(Debug, Default)]
pub struct Matcher {
    color: Option<[f32; 3]>,
}

impl Matcher {
    /// Takes in new samples of the screen, and returns the settings that show
    /// its colour; none until a colour is known.
    pub fn update(&mut self, samples: &[Rgb], settings: &ScreenSettings) -> Vec<Setting> {
        if let Some(target) = target(samples, settings) {
            let keep = f32::from(settings.smoothing.min(MAX_SMOOTHING)) / 100.0;
            let eased = match self.color {
                Some(color) => [0, 1, 2].map(|i| color[i] * keep + target[i] * (1.0 - keep)),
                None => target,
            };
            self.color = Some(eased);
        }
        self.color
            .map(|color| show(color, settings))
            .unwrap_or_default()
    }
}

/// The colour to move towards, if the screen shows one.
fn target(samples: &[Rgb], settings: &ScreenSettings) -> Option<[f32; 3]> {
    let weight = |rgb: [f32; 3]| match settings.mode {
        ColorMode::Average => 1.0,
        ColorMode::Vivid => {
            let (_, s, v) = hsv(rgb);
            // A little weight for everything, so a grey screen still averages out.
            (s * v).powi(2) + 0.001
        }
    };
    let mut sum = [0.0; 3];
    let mut total = 0.0;
    for rgb in samples.iter().map(|s| s.map(|c| f32::from(c) / 255.0)) {
        let w = weight(rgb);
        (0..3).for_each(|i| sum[i] += rgb[i] * w);
        total += w;
    }
    if total == 0.0 {
        return None;
    }
    let color = sum.map(|c| c / total);
    // A dark screen has no colour worth showing: keep the last one, unless
    // brightness follows the screen and should go dark too.
    (settings.follow_brightness || hsv(color).2 >= DARK).then_some(color)
}

/// The settings that show `color`: QMK colours are hue and saturation, 0-255 each.
fn show(color: [f32; 3], settings: &ScreenSettings) -> Vec<Setting> {
    let (h, s, v) = hsv(color);
    let s = (s * f32::from(settings.saturation) / 100.0).min(1.0);
    let hue = ((h / 360.0 * 256.0) as u32 % 256) as u8;
    let byte = |x: f32| (x * 255.0).round() as u8;
    let mut wanted: Vec<Setting> = settings.solid.iter().cloned().collect();
    wanted.push(Setting {
        command: settings.color.clone(),
        value: vec![hue, byte(s)],
    });
    if settings.follow_brightness {
        wanted.push(Setting {
            command: settings.brightness.clone(),
            value: vec![byte(v)],
        });
    }
    wanted
}

/// Hue in degrees, saturation and value from 0 to 1.
fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    let hue = if range == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / range).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / range + 2.0)
    } else {
        60.0 * ((r - g) / range + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { range / max };
    (hue, saturation, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(change: impl FnOnce(&mut ScreenSettings)) -> ScreenSettings {
        let mut settings = ScreenSettings {
            smoothing: 0,
            saturation: 100,
            solid: None,
            ..ScreenSettings::default()
        };
        change(&mut settings);
        settings
    }

    /// The colour value sent: hue and saturation.
    fn color(wanted: &[Setting]) -> Vec<u8> {
        wanted
            .iter()
            .find(|s| s.command == [3, 4])
            .unwrap()
            .value
            .clone()
    }

    #[test]
    fn averages_the_screen() {
        let average = settings(|s| s.mode = ColorMode::Average);
        let wanted = Matcher::default().update(&[[255, 0, 0], [0, 0, 255]], &average);
        // Purple: hue 300 degrees, full saturation.
        assert_eq!(color(&wanted), [213, 255]);
    }

    #[test]
    fn vivid_mode_favours_colourful_areas() {
        let mut samples = vec![[128, 128, 128]; 20];
        samples.push([0, 200, 0]);
        let vivid = Matcher::default().update(&samples, &settings(|_| {}));
        let average =
            Matcher::default().update(&samples, &settings(|s| s.mode = ColorMode::Average));
        assert_eq!(color(&vivid)[0], 85, "green");
        assert!(color(&vivid)[1] > 200);
        assert!(color(&average)[1] < 30, "nearly grey");
    }

    #[test]
    fn eases_towards_new_colours() {
        let calm = settings(|s| s.smoothing = 50);
        let mut matcher = Matcher::default();
        matcher.update(&[[0, 0, 200]], &calm);
        let wanted = matcher.update(&[[200, 0, 0]], &calm);
        // Halfway between blue and red.
        assert_eq!(color(&wanted), [213, 255]);
    }

    #[test]
    fn keeps_the_colour_through_dark_scenes() {
        let mut matcher = Matcher::default();
        let plain = settings(|_| {});
        assert!(
            matcher.update(&[[0, 0, 0]], &plain).is_empty(),
            "no colour yet"
        );
        matcher.update(&[[0, 0, 255]], &plain);
        assert_eq!(color(&matcher.update(&[[2, 2, 2]], &plain)), [170, 255]);

        let follow = settings(|s| s.follow_brightness = true);
        let wanted = matcher.update(&[[0, 0, 0]], &follow);
        assert_eq!(
            wanted.iter().find(|s| s.command == [3, 1]).unwrap().value,
            [0]
        );
    }

    #[test]
    fn boosts_saturation_and_sets_a_solid_effect() {
        let boosted = ScreenSettings {
            smoothing: 0,
            saturation: 200,
            ..ScreenSettings::default()
        };
        let wanted = Matcher::default().update(&[[200, 100, 100]], &boosted);
        assert_eq!(wanted[0], boosted.solid.clone().unwrap());
        assert_eq!(color(&wanted), [0, 255]);
    }

    #[test]
    fn checks_settings() {
        let error =
            |change: fn(&mut ScreenSettings)| settings(change).check().unwrap_err().to_string();
        assert_eq!(error(|s| s.rate = 0), "updates per second must be 1 to 30");
        assert_eq!(error(|s| s.smoothing = 99), "smoothing must be 0 to 95%");
        assert_eq!(
            error(|s| s.saturation = 400),
            "saturation must be 0 to 300%"
        );
        assert!(error(|s| s.color = vec![3]).contains("[channel, id]"));
        assert!(ScreenSettings::default().check().is_ok());
    }
}
