//! From samples of a display to the colours of lights. Pure logic.

use super::{ColorMode, Following, ScreenSettings};
use crate::color::{self, Rgb, hsv};
use crate::device::{MAX_COLORS, qmk_hue};
use crate::profiles::Setting;

/// Samples taken across a display, two for each colour of a light bar, and down each half of it.
pub const COLUMNS: usize = MAX_COLORS * 2;
pub const HALF: usize = 6;
/// Rows blended into the edge; enough to be steady, few enough to be local.
const ROWS: usize = 2;
/// Darker than this, a whole row counts as a film's black border.
const BORDER: f32 = 0.04;
/// Below this brightness the screen's colour is too dark to tell.
const DARK: f32 = 0.04;

type Unit = [f32; 3];

/// The colours along the bottom of the display, one for each of a light bar, skipping a film's
/// black border. `samples` may be of its lower half only.
pub fn edge(samples: &[Rgb], saturation: u16) -> Vec<Unit> {
    let pair = |pair: &[Rgb]| mean(pair.iter().map(|&c| color::to_unit(c)));
    // From the lowest row up to the middle of the display.
    let rows: Vec<Vec<Unit>> = samples
        .rchunks(COLUMNS)
        .take(HALF)
        .map(|row| row.chunks(COLUMNS / MAX_COLORS).map(pair).collect())
        .collect();
    let lit = |row: &Vec<Unit>| row.iter().flatten().any(|&part| part > BORDER);
    // On a black screen there is nothing to skip to.
    let first = rows.iter().position(lit).unwrap_or(0);
    let near: Vec<_> = rows.into_iter().skip(first).take(ROWS).collect();
    (0..MAX_COLORS)
        .map(|column| mean(near.iter().map(|row| row[column])))
        .map(|colour| color::saturate(colour, saturation))
        .collect()
}

fn mean(colors: impl Iterator<Item = Unit>) -> Unit {
    let (mut sum, mut count) = ([0.0; 3], 0.0_f32);
    for color in colors {
        (0..3).for_each(|i| sum[i] += color[i]);
        count += 1.0;
    }
    sum.map(|part| part / count.max(1.0))
}

/// The one colour for the keys, easing towards each new one.
#[derive(Debug, Default)]
pub struct Matcher {
    color: Option<Unit>,
}

impl Matcher {
    /// Takes in new samples of the display, and returns its colour, once one is known.
    pub fn update(&mut self, samples: &[Rgb], how: &Following) -> Option<Unit> {
        if let Some(target) = target(samples, how) {
            self.color = Some(match self.color {
                Some(color) => color::ease(color, target, how.smoothing),
                None => target,
            });
        }
        self.color.map(|color| match how.mode {
            ColorMode::Edge => color,
            _ => color::saturate(color, how.saturation),
        })
    }
}

/// The colour to move towards, if the display shows one.
fn target(samples: &[Rgb], how: &Following) -> Option<Unit> {
    let color = match how.mode {
        // Each part of the edge gets its saturation by itself, as on the light bar.
        ColorMode::Edge => mean(edge(samples, how.saturation).into_iter()),
        ColorMode::Average => weighed(samples, |_| 1.0),
        ColorMode::Vivid => weighed(samples, |rgb| {
            let (_, s, v) = hsv(rgb);
            // A little weight for everything, so a grey screen still averages out.
            (s * v).powi(2) + 0.001
        }),
    };
    // A dark screen has no colour worth showing: keep the last one, unless
    // brightness follows the screen and should go dark too.
    (how.follow_brightness || hsv(color).2 >= DARK).then_some(color)
}

fn weighed(samples: &[Rgb], weight: impl Fn(Unit) -> f32) -> Unit {
    let mut sum = [0.0; 3];
    let mut total = 0.0;
    for rgb in samples.iter().map(|&sample| color::to_unit(sample)) {
        let w = weight(rgb);
        (0..3).for_each(|i| sum[i] += rgb[i] * w);
        total += w;
    }
    sum.map(|c| c / total)
}

/// The settings that show `color` on this keyboard: QMK colours are hue and saturation, 0-255
/// each.
pub fn show(color: Unit, bright: bool, on: &ScreenSettings) -> Vec<Setting> {
    let (hue, saturation, value) = hsv(color::to_led(color));
    let mut wanted: Vec<Setting> = on.solid.iter().cloned().collect();
    wanted.push(Setting {
        command: on.color.clone(),
        value: vec![qmk_hue(hue), color::byte(saturation)],
    });
    if bright {
        wanted.push(Setting {
            command: on.brightness.clone(),
            value: vec![color::byte(value)],
        });
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [255, 0, 0];
    const GREEN: Rgb = [0, 255, 0];
    const BLUE: Rgb = [0, 0, 255];
    const BLACK: Rgb = [0; 3];

    fn plain(change: impl FnOnce(&mut Following)) -> Following {
        let mut how = Following {
            smoothing: 0,
            saturation: 100,
            ..Following::default()
        };
        change(&mut how);
        how
    }

    /// The hue and saturation that are sent.
    fn color(matcher: &mut Matcher, samples: &[Rgb], how: &Following) -> Vec<u8> {
        let color = matcher.update(samples, how).unwrap();
        let settings = show(color, false, &ScreenSettings::default());
        settings[1].value.clone()
    }

    /// A display whose upper half is white, given the rows of the lower one.
    fn display(lower: [Rgb; 6]) -> Vec<Rgb> {
        let rows = [[255; 3]; 6].into_iter().chain(lower);
        rows.flat_map(|c| [c; COLUMNS]).collect()
    }

    fn bar(samples: &[Rgb]) -> Vec<Rgb> {
        let edge = edge(samples, 100).into_iter();
        edge.map(color::from_unit).collect()
    }

    #[test]
    fn follows_the_bottom_edge_from_left_to_right() {
        let mut samples = display([BLUE, BLUE, BLUE, BLUE, RED, RED]);
        // The right half of the two lowest rows.
        for row in 10..12 {
            samples[row * COLUMNS + 8..][..8].fill(GREEN);
        }
        assert_eq!(bar(&samples)[..4], [RED; 4]);
        assert_eq!(bar(&samples)[4..], [GREEN; 4]);
        let lower = &samples[HALF * COLUMNS..];
        assert_eq!(bar(lower), bar(&samples), "all it takes");
        let edge = plain(|how| how.mode = ColorMode::Edge);
        let keys = Matcher::default().update(&samples, &edge).unwrap();
        assert_eq!(color::from_unit(keys), [128, 128, 0]);
    }

    #[test]
    fn looks_past_the_black_border_of_a_film() {
        let film = display([BLUE, BLUE, BLUE, RED, BLACK, BLACK]);
        assert_eq!(bar(&film), [[128, 0, 128]; MAX_COLORS]);
        assert_eq!(bar(&display([BLACK; 6])), [BLACK; MAX_COLORS]);
    }

    #[test]
    fn averages_the_screen() {
        let average = plain(|how| how.mode = ColorMode::Average);
        // Purple: hue 300 degrees, full saturation.
        let purple = color(&mut Matcher::default(), &[RED, BLUE], &average);
        assert_eq!(purple, [213, 255]);
    }

    #[test]
    fn vivid_mode_favours_colourful_areas() {
        let mut samples = vec![[128, 128, 128]; 20];
        samples.push([0, 200, 0]);
        let vivid = color(&mut Matcher::default(), &samples, &plain(|_| {}));
        let average = plain(|how| how.mode = ColorMode::Average);
        let average = color(&mut Matcher::default(), &samples, &average);
        assert_eq!(vivid[0], 85, "green");
        assert!(vivid[1] > 200);
        assert!(average[1] < 50, "nearly grey");
    }

    #[test]
    fn eases_towards_new_colours() {
        let calm = plain(|how| how.smoothing = 50);
        let mut matcher = Matcher::default();
        matcher.update(&[[0, 0, 200]], &calm);
        // Halfway between blue and red.
        assert_eq!(color(&mut matcher, &[[200, 0, 0]], &calm), [213, 255]);
    }

    #[test]
    fn keeps_the_colour_through_dark_scenes() {
        let mut matcher = Matcher::default();
        let steady = plain(|_| {});
        assert_eq!(matcher.update(&[BLACK], &steady), None, "no colour yet");
        matcher.update(&[BLUE], &steady);
        assert_eq!(color(&mut matcher, &[[2; 3]], &steady), [170, 255]);

        let bright = plain(|how| how.follow_brightness = true);
        let dark = matcher.update(&[BLACK], &bright).unwrap();
        let settings = show(dark, true, &ScreenSettings::default());
        assert_eq!(settings[2], Setting::new([3, 1], [0]));
    }

    #[test]
    fn boosts_saturation_and_sets_a_solid_effect() {
        let boosted = plain(|how| how.saturation = 200);
        let color = Matcher::default().update(&[[200, 100, 100]], &boosted);
        let settings = show(color.unwrap(), false, &ScreenSettings::default());
        let expected = [Setting::new([3, 2], [1]), Setting::new([3, 4], [0, 255])];
        assert_eq!(settings, expected);
    }
}
