//! Colours, and the difference between how screens and LEDs show them.

use anyhow::{Result, ensure};

/// A colour as screens use it: red, green and blue.
pub type Rgb = [u8; 3];

/// Hue in degrees, saturation and value from 0 to 1.
pub fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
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

/// The pure colour of a hue in degrees.
pub fn from_hue(degrees: f32) -> Rgb {
    from_hsv(degrees, 1.0, 1.0)
}

fn from_hsv(hue: f32, saturation: f32, value: f32) -> Rgb {
    let channel = |offset: f32| {
        let distance = ((hue + offset).rem_euclid(360.0) - 180.0).abs();
        let pure = ((distance - 60.0) / 60.0).clamp(0.0, 1.0);
        byte(value * (1.0 - saturation * (1.0 - pure)))
    };
    [channel(0.0), channel(240.0), channel(120.0)]
}

/// The colour `part` of the way between two, through the hues that lie between
/// them: from blue to red it passes green and yellow, as on a heat map.
pub fn between(from: Rgb, to: Rgb, part: f32) -> Rgb {
    let [(mut h1, s1, v1), (mut h2, s2, v2)] = [from, to].map(|c| hsv(to_unit(c)));
    // Greys have no hue of their own.
    if s1 == 0.0 {
        h1 = h2;
    } else if s2 == 0.0 {
        h2 = h1;
    }
    let mix = |a: f32, b: f32| a + (b - a) * part;
    from_hsv(mix(h1, h2), mix(s1, s2), mix(v1, v2))
}

/// A colour with `percent` of its brightness; never quite black unless it was.
pub fn dimmed(color: Rgb, percent: u8) -> Rgb {
    color.map(|c| (u16::from(c) * u16::from(percent)).div_ceil(100) as u8)
}

/// Checks colours that settings hold as text.
pub fn check<'a>(colors: impl IntoIterator<Item = &'a String>) -> Result<()> {
    for text in colors {
        ensure!(
            parse_hex(text).is_some(),
            "\"{text}\" is not a colour such as #18d860"
        );
    }
    Ok(())
}

/// Parses `#rrggbb`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let digits = text
        .strip_prefix('#')
        .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub fn to_unit(color: Rgb) -> [f32; 3] {
    color.map(|c| f32::from(c) / 255.0)
}

pub fn from_unit(color: [f32; 3]) -> Rgb {
    color.map(byte)
}

pub fn byte(part: f32) -> u8 {
    (part.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Moves from `old` towards `new`, keeping `keep` percent of the old colour.
pub fn ease(old: [f32; 3], new: [f32; 3], keep: u8) -> [f32; 3] {
    let keep = f32::from(keep) / 100.0;
    [0, 1, 2].map(|i| old[i] * keep + new[i] * (1.0 - keep))
}

/// Makes a colour more or less colourful, keeping its hue and its brightest part.
pub fn saturate(color: [f32; 3], percent: u16) -> [f32; 3] {
    let max = color.into_iter().fold(0.0, f32::max);
    let min = color.into_iter().fold(max, f32::min);
    if max == min {
        return color;
    }
    // No further than pure: the weakest part cannot go below nothing.
    let factor = (f32::from(percent) / 100.0).min(max / (max - min));
    color.map(|c| (max - (max - c) * factor).max(0.0))
}

/// The colour at its brightest; black stays black.
pub fn full(color: [f32; 3]) -> [f32; 3] {
    let max = color.into_iter().fold(0.0, f32::max);
    if max == 0.0 {
        return color;
    }
    color.map(|c| c / max)
}

/// Screens show half of 255 as about a fifth of full light; an LED shows it as
/// half. Without this, orange on screen would look yellow on the keyboard.
pub fn to_led(color: [f32; 3]) -> [f32; 3] {
    color.map(|c| c.clamp(0.0, 1.0).powf(2.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_hues_both_ways() {
        assert_eq!(from_hue(0.0), [255, 0, 0]);
        assert_eq!(from_hue(120.0), [0, 255, 0]);
        assert_eq!(from_hue(240.0), [0, 0, 255]);
        assert_eq!(from_hue(60.0), [255, 255, 0]);
        assert_eq!(hsv(to_unit(from_hue(300.0))).0, 300.0);
    }

    #[test]
    fn passes_the_hues_between_two_colours() {
        let (blue, red) = ([0, 0, 255], [255, 0, 0]);
        assert_eq!(between(blue, red, 0.0), blue);
        assert_eq!(between(blue, red, 0.5), [0, 255, 0]);
        assert_eq!(between(blue, red, 1.0), red);
        assert_eq!(between([255; 3], red, 0.5), [255, 128, 128]);
        assert_eq!(between(red, [0; 3], 0.5), [128, 64, 64]);
    }

    #[test]
    fn parses_only_full_hex_colours() {
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0]));
        for wrong in ["ff8000", "#fff", "#gg0000", "#+f8000", ""] {
            assert_eq!(parse_hex(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn changes_saturation_without_changing_brightness() {
        let dull = [0.8, 0.6, 0.4];
        assert_eq!(saturate(dull, 100), dull);
        assert_eq!(saturate(dull, 0), [0.8; 3]);
        assert_eq!(from_unit(saturate(dull, 300)), from_unit([0.8, 0.4, 0.0]));
        assert_eq!(saturate([0.5; 3], 300), [0.5; 3]);
    }

    #[test]
    fn brightens_a_colour_fully() {
        assert_eq!(full([0.5, 0.25, 0.0]), [1.0, 0.5, 0.0]);
        assert_eq!(full([0.0; 3]), [0.0; 3]);
    }

    #[test]
    fn darkens_middle_tones_for_leds() {
        let [r, g, b] = from_unit(to_led(to_unit([255, 128, 0])));
        assert_eq!((r, b), (255, 0));
        assert!((50..60).contains(&g));
    }
}
