//! Turns sound into levels for lights: a spectrum in a few bands, each measured
//! against its own recent peak, so quiet and loud music both fill the bar.

use std::collections::VecDeque;
use std::f32::consts::PI;

use crate::device::MAX_COLORS;

/// One band for each colour the light bar can take.
pub const BANDS: usize = MAX_COLORS;
/// Samples looked at together: about 40 ms, enough to tell bass notes apart.
const WINDOW: usize = 2048;
/// The spectrum's range in Hz. There is little music outside it.
const RANGE: (f32, f32) = (40.0, 12_000.0);
/// Quieter than this is silence, on a scale where 1 is the loudest possible.
const SILENCE: f32 = 0.0005;
/// How long a pause in the music may last before the lights are given up.
const PAUSE_SECONDS: f32 = 3.0;
/// How long a peak is remembered: it halves in this time.
const PEAK_SECONDS: f32 = 8.0;

/// What the music does now. All values are 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Levels {
    pub bands: [f32; BANDS],
    /// The strength of the beat.
    pub bass: f32,
    pub loudness: f32,
    /// Where most of the sound is: 0 is bass, 1 is treble.
    pub tone: f32,
}

#[derive(Debug, Default)]
pub struct Analyser {
    recent: VecDeque<f32>,
    levels: [f32; BANDS],
    peaks: [f32; BANDS],
    loudest: f32,
    quiet_for: f32,
    heard: bool,
}

impl Analyser {
    /// Takes in new samples. `None` while there is no music.
    pub fn hear(&mut self, samples: &[f32], rate: u32, smoothing: u8) -> Option<Levels> {
        let rate = rate.max(1) as f32;
        // Nothing at all arrives while nothing plays; one read comes about 33 ms after another.
        let seconds = match samples.len() {
            0 => 0.033,
            count => count as f32 / rate,
        };
        let loudness =
            (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
        if loudness < SILENCE {
            self.quiet_for += seconds;
        } else {
            (self.quiet_for, self.heard) = (0.0, true);
        }
        if !self.heard || self.quiet_for > PAUSE_SECONDS {
            *self = Self::default();
            return None;
        }

        // While paused, what was playing must not keep sounding.
        match samples {
            [] => self.recent.clear(),
            new => self.recent.extend(new),
        }
        let extra = self.recent.len().saturating_sub(WINDOW);
        self.recent.drain(..extra);

        let decay = 0.5_f32.powf(seconds / PEAK_SECONDS);
        let relative = |level: f32, peak: &mut f32| {
            *peak = level.max(*peak * decay).max(SILENCE);
            level / *peak
        };
        let now = spectrum(&self.recent, rate);
        let keep = f32::from(smoothing) / 100.0;
        for band in 0..BANDS {
            let level = relative(now[band], &mut self.peaks[band]);
            // Jumps up with the beat, then falls gently.
            self.levels[band] = level.max(self.levels[band] * keep);
        }
        let total: f32 = self.levels.iter().sum();
        let places = self.levels.iter().enumerate();
        let tone = places.map(|(i, level)| i as f32 * level).sum::<f32>()
            / (total.max(f32::EPSILON) * (BANDS - 1) as f32);
        Some(Levels {
            bands: self.levels,
            bass: self.levels[0].max(self.levels[1]),
            loudness: relative(loudness, &mut self.loudest),
            tone,
        })
    }
}

/// How strong the sound is in each band, from bass to treble.
fn spectrum(samples: &VecDeque<f32>, rate: f32) -> [f32; BANDS] {
    if samples.len() < WINDOW {
        return [0.0; BANDS];
    }
    // Fading the edges keeps one note from spilling into every band.
    let mut real: Vec<f32> = samples
        .iter()
        .enumerate()
        .map(|(i, s)| s * (0.5 - 0.5 * (2.0 * PI * i as f32 / WINDOW as f32).cos()))
        .collect();
    let mut imaginary = vec![0.0; WINDOW];
    fourier(&mut real, &mut imaginary);

    let (low, high) = RANGE;
    let edge = |i: usize| low * (high / low).powf(i as f32 / BANDS as f32);
    let bin =
        |hertz: f32| ((hertz * WINDOW as f32 / rate).ceil() as usize).clamp(1, WINDOW / 2 - 1);
    std::array::from_fn(|band| {
        let from = bin(edge(band));
        let to = bin(edge(band + 1)).max(from + 1);
        let power: f32 = (from..to)
            .map(|i| real[i] * real[i] + imaginary[i] * imaginary[i])
            .sum();
        power.sqrt() * 4.0 / WINDOW as f32
    })
}

/// The fast Fourier transform, in place. The length must be a power of two.
fn fourier(real: &mut [f32], imaginary: &mut [f32]) {
    let n = real.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            real.swap(i, j);
            imaginary.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let half = size / 2;
        for k in 0..half {
            let (sin, cos) = (-2.0 * PI * k as f32 / size as f32).sin_cos();
            for a in (k..n).step_by(size) {
                let b = a + half;
                let re = real[b] * cos - imaginary[b] * sin;
                let im = real[b] * sin + imaginary[b] * cos;
                (real[b], imaginary[b]) = (real[a] - re, imaginary[a] - im);
                (real[a], imaginary[a]) = (real[a] + re, imaginary[a] + im);
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(hertz: f32, volume: f32) -> Vec<f32> {
        (0..WINDOW)
            .map(|i| volume * (2.0 * PI * hertz * i as f32 / RATE as f32).sin())
            .collect()
    }

    fn strongest(bands: [f32; BANDS]) -> usize {
        (0..BANDS)
            .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
            .unwrap()
    }

    #[test]
    fn puts_notes_in_their_bands() {
        let band = |hertz| strongest(spectrum(&tone(hertz, 0.5).into(), RATE as f32));
        assert_eq!(band(60.0), 0);
        assert_eq!(band(1000.0), 4);
        assert_eq!(band(10_000.0), BANDS - 1);
    }

    #[test]
    fn fills_the_bar_for_quiet_and_loud_music_alike() {
        for volume in [0.01, 0.9] {
            let levels = Analyser::default()
                .hear(&tone(60.0, volume), RATE, 0)
                .unwrap();
            assert_eq!((levels.bass, levels.loudness), (1.0, 1.0));
            assert!(levels.tone < 0.6);
        }
    }

    #[test]
    fn jumps_up_and_falls_gently() {
        let mut analyser = Analyser::default();
        analyser.hear(&tone(60.0, 0.9), RATE, 50);
        let quieter = analyser.hear(&tone(60.0, 0.09), RATE, 50).unwrap();
        assert!((quieter.bass - 0.5).abs() < 0.01, "{}", quieter.bass);
        assert!(quieter.loudness < 0.15);
        let louder = analyser.hear(&tone(60.0, 0.9), RATE, 50).unwrap();
        assert!(louder.bass > 0.95);
    }

    #[test]
    fn gives_up_the_lights_when_the_music_stops() {
        let mut analyser = Analyser::default();
        assert_eq!(analyser.hear(&[], RATE, 0), None, "nothing yet");
        analyser.hear(&tone(60.0, 0.9), RATE, 0).unwrap();
        // Outputs send either nothing or zeros while nothing plays.
        let short = analyser.hear(&[], RATE, 0).unwrap();
        assert_eq!(short.bands, [0.0; BANDS]);
        let second = vec![0.0; RATE as usize];
        assert!(analyser.hear(&second, RATE, 0).is_some());
        assert!(analyser.hear(&second, RATE, 0).is_some());
        assert_eq!(analyser.hear(&second, RATE, 0), None);
    }
}
