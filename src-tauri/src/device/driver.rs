//! What a model of keyboard can do beyond plain VIA.
//!
//! `Driver` is the interface the rest of the core uses. Its default methods suit
//! any QMK keyboard, so a model overrides only what is different about it.

use anyhow::{Result, bail};
use hidapi::HidError;

use super::nut65::Nut65;
use super::{DeviceInfo, GET_VALUE, Report, UNHANDLED, Via};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Marks};
use crate::profiles::Setting;

/// Every driver, most specific first. Add new keyboards here.
static DRIVERS: &[&dyn Driver] = &[&Nut65, &Generic];

/// The driver for a keyboard. `Generic` takes any that no other driver claims.
pub fn driver_for(info: &DeviceInfo) -> &'static dyn Driver {
    *DRIVERS
        .iter()
        .find(|driver| driver.supports(info))
        .unwrap_or(&(&Generic as &dyn Driver))
}

pub trait Driver: Send + Sync {
    fn supports(&self, info: &DeviceInfo) -> bool;

    /// The lighting all keys share, or `None` when it cannot be set over VIA.
    fn backlight(&self, via: &dyn Via) -> Result<Option<Backlight>> {
        for candidate in [Backlight::RGB_MATRIX, Backlight::RGBLIGHT] {
            let [channel, id] = candidate.effect;
            if probe(via, [channel, id])?.is_some() {
                return Ok(Some(candidate));
            }
        }
        Ok(None)
    }

    /// Lights this app can colour apart from the keys, such as a light bar.
    fn strip(&self, _via: &dyn Via) -> Result<Option<Box<dyn Strip>>> {
        Ok(None)
    }

    /// Single keys this app can light.
    fn key_lights(&self, _via: &dyn Via) -> Result<Option<Box<dyn KeyLights>>> {
        Ok(None)
    }
}

/// Keys the firmware lets this app light one by one, for as long as it keeps asking.
pub trait KeyLights: Send {
    /// Lights these keys. The others stay as they are, or go dark with `only`.
    fn show(&mut self, via: &dyn Via, marks: &Marks, only: bool) -> Result<()>;
    fn clear(&mut self, via: &dyn Via) -> Result<()>;
}

/// A row of lights the firmware lets this app draw on. What is drawn is
/// temporary: nothing is stored on the keyboard.
pub trait Strip: Send {
    /// Whether this firmware can draw such a frame.
    fn supports(&self, frame: &Frame) -> bool;
    fn show(&self, via: &dyn Via, frame: &Frame) -> Result<()>;
    /// Hands the lights back to the keyboard.
    fn clear(&self, via: &dyn Via) -> Result<()>;
}

/// Any VIA keyboard without a driver of its own.
pub struct Generic;

impl Driver for Generic {
    fn supports(&self, _: &DeviceInfo) -> bool {
        true
    }
}

/// Where a keyboard keeps its lighting, as `[channel, id]` VIA values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backlight {
    pub brightness: [u8; 2],
    pub effect: [u8; 2],
    /// Hue and saturation, 0-255 each.
    pub color: [u8; 2],
    /// The effect that shows one colour.
    pub solid: u8,
}

impl Backlight {
    /// QMK's per-key lighting.
    pub const RGB_MATRIX: Self = Self::qmk(3);
    /// QMK's underglow.
    pub const RGBLIGHT: Self = Self::qmk(2);
    /// QMK turns lighting off when effect 0 is chosen.
    pub const OFF: u8 = 0;

    const fn qmk(channel: u8) -> Self {
        Self {
            brightness: [channel, 1],
            effect: [channel, 2],
            color: [channel, 4],
            solid: 1,
        }
    }

    /// The settings that show one colour, given as a screen would show it.
    pub fn show(&self, color: Rgb) -> Vec<Setting> {
        let (hue, saturation, value) = color::hsv(color::to_led(color::to_unit(color)));
        vec![
            Setting::new(self.effect, [self.solid]),
            Setting::new(self.color, [qmk_hue(hue), color::byte(saturation)]),
            Setting::new(self.brightness, [color::byte(value)]),
        ]
    }

    pub fn off(&self) -> Vec<Setting> {
        vec![Setting::new(self.effect, [Self::OFF])]
    }

    /// How many bytes a setting has that QMK confirms but ignores while its lighting is off.
    pub fn needs_light(&self, command: &[u8]) -> Option<usize> {
        [(self.brightness, 1), (self.color, 2)]
            .into_iter()
            .find_map(|(id, len)| (id == command).then_some(len))
    }
}

/// A hue in degrees as QMK counts it, 0-255.
pub fn qmk_hue(degrees: f32) -> u8 {
    ((degrees / 360.0 * 256.0) as u32 % 256) as u8
}

/// Reads a value to find out whether the keyboard has it. Some firmware refuses
/// values it does not know, and some does not answer at all.
pub fn probe(via: &dyn Via, [channel, id]: [u8; 2]) -> Result<Option<Report>> {
    match via.request(&[GET_VALUE, channel, id]) {
        Ok(reply) => Ok((reply[0] != UNHANDLED).then_some(reply)),
        Err(error) if error.is::<HidError>() => Err(error),
        Err(_) => Ok(None),
    }
}

/// Sends a command that the keyboard confirms by repeating it.
pub fn confirmed(via: &dyn Via, command: &[u8]) -> Result<()> {
    if !via.request(command)?.starts_with(command) {
        bail!("the keyboard did not accept the colours");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::FakeKeyboard;

    fn info(vendor_id: u16, product_id: u16) -> DeviceInfo {
        DeviceInfo {
            path: String::new(),
            vendor_id,
            product_id,
            name: String::new(),
            serial: None,
        }
    }

    #[test]
    fn finds_the_lighting_of_an_unknown_keyboard() {
        let driver = driver_for(&info(1, 2));
        let find = |keyboard: &FakeKeyboard| driver.backlight(keyboard).unwrap();

        let matrix = FakeKeyboard::with(&[(&[3, 2], &[5]), (&[2, 2], &[5])]);
        assert_eq!(find(&matrix), Some(Backlight::RGB_MATRIX));
        let underglow = FakeKeyboard::with(&[(&[2, 2], &[5])]);
        assert_eq!(find(&underglow), Some(Backlight::RGBLIGHT));
        assert_eq!(find(&FakeKeyboard::default()), None);
        assert!(driver.strip(&matrix).unwrap().is_none());
    }

    #[test]
    fn shows_a_colour_through_hue_saturation_and_brightness() {
        assert_eq!(
            Backlight::RGB_MATRIX.show([0, 0, 255]),
            [
                Setting::new([3, 2], [1]),
                Setting::new([3, 4], [170, 255]),
                Setting::new([3, 1], [255]),
            ]
        );
        assert_eq!(Backlight::RGBLIGHT.off(), [Setting::new([2, 2], [0])]);
    }
}
