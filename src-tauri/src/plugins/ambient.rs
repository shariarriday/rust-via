//! The screen light: the light bar continues the bottom edge of the screen, and the keys can
//! follow the screen, too. Its settings are also for profiles that match the screen's colour,
//! which works while this plugin is off: see `screen`.

use anyhow::Result;

use super::{Context, Effect, Settings, Tick};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Paint};
use crate::screen::{Matcher, Part, ScreenLight, edge};

impl Settings for ScreenLight {
    fn check(&self) -> Result<()> {
        self.how.check()
    }
}

#[derive(Default)]
pub struct Ambient {
    bar: Vec<[f32; 3]>,
    keys: Matcher,
}

impl Effect for Ambient {
    type Settings = ScreenLight;
    const ID: &'static str = "ambient";
    const NAME: &'static str = "Screen light";
    const DESCRIPTION: &'static str =
        "The light bar shows the colours along the bottom of your screen.";
    const RESTS_IN_THE_DARK: bool = true;

    fn tick(&mut self, settings: &ScreenLight, context: &Context) -> Result<Tick> {
        let ScreenLight { how, keys } = settings;
        let part = match keys {
            true => how.part(),
            false => Part::Lower,
        };
        let samples = context.displays.look(how.display, part, how.pause() / 2)?;
        Ok(Tick::new(self.draw(&samples, settings), how.pause()))
    }
}

impl Ambient {
    fn draw(&mut self, samples: &[Rgb], ScreenLight { how, keys }: &ScreenLight) -> Paint {
        let target = edge(samples, how.saturation);
        if self.bar.len() != target.len() {
            self.bar = target;
        } else {
            for (shown, target) in self.bar.iter_mut().zip(target) {
                *shown = color::ease(*shown, target, how.smoothing);
            }
        }
        let color = match keys {
            true => self.keys.update(samples, how),
            false => None,
        };
        let steady = color.is_some() && !how.follow_brightness;
        let bar = self.bar.iter().map(|&c| color::from_unit(c));
        Paint {
            strip: Some(Frame::Colors(bar.collect())),
            keys: color.map(|color| match steady {
                true => color::from_unit(color::full(color)),
                false => color::from_unit(color),
            }),
            steady,
            ..Paint::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::MAX_COLORS;
    use crate::screen::{ColorMode, Following};

    const RED: Rgb = [255, 0, 0];
    const BLUE: Rgb = [0, 0, 255];

    fn light(change: impl FnOnce(&mut Following)) -> ScreenLight {
        let mut how = Following {
            smoothing: 0,
            saturation: 100,
            ..Following::default()
        };
        change(&mut how);
        ScreenLight { how, keys: true }
    }

    fn all(color: Rgb) -> Vec<Rgb> {
        vec![color; 16 * 12]
    }

    #[test]
    fn eases_from_one_scene_to_the_next() {
        let half = light(|how| how.smoothing = 50);
        let mut ambient = Ambient::default();
        ambient.draw(&all(RED), &half);
        let paint = ambient.draw(&all(BLUE), &half);
        let purple = vec![[128, 0, 128]; MAX_COLORS];
        assert_eq!(paint.strip, Some(Frame::Colors(purple)));
    }

    #[test]
    fn lights_the_keys_as_brightly_as_the_screen_only_if_asked_to() {
        let dim = [0, 100, 0];
        let keys = |settings: &ScreenLight| {
            let paint = Ambient::default().draw(&all(dim), settings);
            (paint.keys, paint.steady)
        };
        assert_eq!(keys(&light(|_| {})), (Some([0, 255, 0]), true));
        // As it was before there was a choice.
        let as_before = light(|how| {
            (how.mode, how.follow_brightness) = (ColorMode::Edge, true);
        });
        assert_eq!(keys(&as_before), (Some(dim), false));
        let bar_only = ScreenLight {
            keys: false,
            ..as_before
        };
        assert_eq!(keys(&bar_only), (None, false));
    }

    #[test]
    fn leaves_the_keys_to_others_until_there_is_a_colour() {
        let paint = Ambient::default().draw(&all([0; 3]), &light(|_| {}));
        assert_eq!((paint.keys, paint.steady), (None, false));
        assert!(paint.strip.is_some());
    }
}
