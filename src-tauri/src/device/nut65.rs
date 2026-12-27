//! The Weikav NUT65 and its light bar: 80 LEDs along the front edge.
//!
//! Stock firmware keeps the bar and single keys to itself. The extension in
//! `firmware/nut65` lets this app light them for a few seconds at a time, so they
//! return to normal by themselves if the app stops. See `spec/via-protocol.md`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use super::driver::{Backlight, Driver, KeyLights, Strip, confirmed, probe};
use super::{DeviceInfo, SET_VALUE, UNHANDLED, Via};
use crate::color::{self, Rgb};
use crate::keys::Key;
use crate::lighting::{Frame, Marks};

const CHANNEL: u8 = 0x4C;
/// One or two progress meters.
const METERS: u8 = 0x50;
/// Colours spread along the bar.
const COLORS: u8 = 0x53;
/// One colour for some of the keys.
const KEYS: u8 = 0x4B;
/// Marks this app's reports: "RV", version 1.
const SIGNATURE: [u8; 3] = [b'R', b'V', 1];
/// A meter's fill that draws a moving light instead.
const BUSY: u8 = 101;
/// As many colours as fit in one report.
pub const MAX_COLORS: usize = 8;

/// VIA's command for reading the keymap.
const GET_KEYMAP: u8 = 0x12;
/// Rows times columns of the switch matrix.
const POSITIONS: usize = 6 * 15;
/// The user may move keys while the app runs.
const REREAD: Duration = Duration::from_secs(30);

pub struct Nut65;

impl Driver for Nut65 {
    fn supports(&self, info: &DeviceInfo) -> bool {
        (info.vendor_id, info.product_id) == (0x342D, 0xE51A)
    }

    fn backlight(&self, _: &dyn Via) -> Result<Option<Backlight>> {
        Ok(Some(Backlight::RGB_MATRIX))
    }

    fn strip(&self, via: &dyn Via) -> Result<Option<Box<dyn Strip>>> {
        let answers = |id| -> Result<bool> {
            let reply = probe(via, [CHANNEL, id])?;
            Ok(reply.is_some_and(|r| r[3..6] == SIGNATURE))
        };
        let bar = Bar {
            meters: answers(METERS)?,
            colors: answers(COLORS)?,
        };
        Ok((bar.meters || bar.colors).then(|| Box::new(bar) as Box<dyn Strip>))
    }

    fn key_lights(&self, via: &dyn Via) -> Result<Option<Box<dyn KeyLights>>> {
        let reply = probe(via, [CHANNEL, KEYS])?;
        let ours = reply.is_some_and(|r| r[3..6] == SIGNATURE);
        Ok(ours.then(|| Box::new(Keys::default()) as Box<dyn KeyLights>))
    }
}

/// The keys, one by one. They are addressed by their place in the switch matrix.
#[derive(Default)]
struct Keys {
    /// Which key is where, on the lowest layer, and when that was read.
    keymap: Option<(Vec<Option<Key>>, Instant)>,
}

/// A bit for each place in the matrix.
type Places = [u8; POSITIONS.div_ceil(8)];

impl KeyLights for Keys {
    fn show(&mut self, via: &dyn Via, marks: &Marks, only: bool) -> Result<()> {
        if self
            .keymap
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() > REREAD)
        {
            self.keymap = Some((read_keymap(via)?, Instant::now()));
        }
        let (keymap, _) = self.keymap.as_ref().expect("read above");
        let mut groups: BTreeMap<Rgb, Places> = BTreeMap::new();
        let mut others = Places::default();
        for (place, key) in keymap.iter().enumerate() {
            let places = match key.and_then(|key| marks.get(&key)) {
                Some(&color) => groups.entry(color).or_default(),
                None => &mut others,
            };
            places[place / 8] |= 1 << (place % 8);
        }
        for (color, places) in groups {
            let color = color::from_unit(color::to_led(color::to_unit(color)));
            confirmed(via, &key_report(true, color, &places))?;
        }
        // Last, so no key flickers on its way from one colour to another.
        confirmed(via, &key_report(only, [0; 3], &others))
    }

    fn clear(&mut self, via: &dyn Via) -> Result<()> {
        confirmed(
            via,
            &key_report(false, [0; 3], &[0xFF; POSITIONS.div_ceil(8)]),
        )
    }
}

/// Lights the keys in some places, or hands them back to the keyboard.
fn key_report(lit: bool, color: Rgb, places: &Places) -> Vec<u8> {
    report(KEYS, lit.into(), &[&color[..], places].concat())
}

fn read_keymap(via: &dyn Via) -> Result<Vec<Option<Key>>> {
    /// As many bytes as fit in one report, two for each key.
    const PART: usize = 28;
    let mut codes = Vec::new();
    while codes.len() < POSITIONS * 2 {
        let [_, _, high, low] = (codes.len() as u32).to_be_bytes();
        let size = PART.min(POSITIONS * 2 - codes.len());
        let reply = via.request(&[GET_KEYMAP, high, low, size as u8])?;
        ensure!(
            reply[0] != UNHANDLED,
            "the keyboard did not tell its keymap"
        );
        codes.extend_from_slice(&reply[4..4 + size]);
    }
    let codes = codes.as_chunks::<2>().0.iter();
    Ok(codes
        .map(|&code| key_of(u16::from_be_bytes(code)))
        .collect())
}

/// The key a keycode types, also when it does something else while held.
fn key_of(code: u16) -> Option<Key> {
    match code {
        0x0004..=0x00FF | 0x2000..=0x4FFF => Some(Key(code as u8)).filter(|key| key.0 >= 4),
        _ => None,
    }
}

/// The light bar, and what the keyboard's firmware can draw on it.
struct Bar {
    meters: bool,
    colors: bool,
}

impl Strip for Bar {
    fn supports(&self, frame: &Frame) -> bool {
        match frame {
            Frame::Meters(meters) => self.meters && (1..=2).contains(&meters.len()),
            Frame::Colors(colors) => self.colors && (1..=MAX_COLORS).contains(&colors.len()),
        }
    }

    fn show(&self, via: &dyn Via, frame: &Frame) -> Result<()> {
        let led = |rgb| color::from_unit(color::to_led(color::to_unit(rgb)));
        let (id, count, data): (u8, usize, Vec<u8>) = match frame {
            Frame::Meters(meters) => {
                let part = meters.iter().flat_map(|meter| {
                    let [r, g, b] = led(meter.color);
                    [meter.fill.unwrap_or(BUSY), r, g, b]
                });
                (METERS, meters.len(), part.collect())
            }
            Frame::Colors(colors) => (
                COLORS,
                colors.len(),
                colors.iter().flat_map(|&rgb| led(rgb)).collect(),
            ),
        };
        confirmed(via, &report(id, count as u8, &data))
    }

    fn clear(&self, via: &dyn Via) -> Result<()> {
        // Either report ends whatever is drawn when it carries nothing.
        confirmed(
            via,
            &report(if self.meters { METERS } else { COLORS }, 0, &[]),
        )
    }
}

fn report(id: u8, count: u8, data: &[u8]) -> Vec<u8> {
    [&[SET_VALUE, CHANNEL, id], &SIGNATURE[..], &[count], data].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::REPORT_SIZE;
    use crate::device::fake::FakeKeyboard;
    use crate::lighting::Meter;

    fn bar(values: &[(&[u8], &[u8])]) -> Option<Box<dyn Strip>> {
        Nut65.strip(&FakeKeyboard::with(values)).unwrap()
    }

    #[test]
    fn recognises_what_the_firmware_can_draw() {
        let colors = Frame::Colors(vec![[1, 2, 3]; MAX_COLORS]);
        let meters = Frame::Meters(vec![Meter::default()]);
        assert!(bar(&[]).is_none(), "stock firmware");
        assert!(bar(&[(&[CHANNEL, METERS], &[0; 4])]).is_none());

        let older = bar(&[(&[CHANNEL, METERS], &[b'R', b'V', 1, 80])]).unwrap();
        assert!(older.supports(&meters) && !older.supports(&colors));
        let current = bar(&[
            (&[CHANNEL, METERS], &[b'R', b'V', 1, 80]),
            (&[CHANNEL, COLORS], &[b'R', b'V', 1, 8]),
        ])
        .unwrap();
        assert!(current.supports(&meters) && current.supports(&colors));
        assert!(!current.supports(&Frame::Colors(vec![[0; 3]; MAX_COLORS + 1])));
    }

    /// A keyboard with A, B and "Esc, or a layer while held" as its first keys.
    fn with_keymap() -> FakeKeyboard {
        let keyboard = FakeKeyboard::with(&[(&[CHANNEL, KEYS], &[b'R', b'V', 1, 6, 15])]);
        for offset in (0..POSITIONS * 2).step_by(28) {
            let mut part = vec![28; 29];
            part[1..].fill(0);
            if offset == 0 {
                part[1..7].copy_from_slice(&[0, 0x04, 0, 0x05, 0x41, 0x29]);
            }
            let id = (offset as u16).to_be_bytes().to_vec();
            keyboard.values.borrow_mut().insert(id, part);
        }
        keyboard
    }

    #[test]
    fn lights_single_keys_where_the_keymap_has_them() {
        let keyboard = with_keymap();
        let mut lights = Nut65.key_lights(&keyboard).unwrap().unwrap();
        let key = |name| Key::parse(name).unwrap();
        let marks = Marks::from([(key("A"), [255, 0, 0]), (key("ESC"), [255, 0, 0])]);
        lights.show(&keyboard, &marks, false).unwrap();
        {
            let sets = keyboard.sets.borrow();
            assert_eq!(sets.len(), 2, "one colour, and the others");
            assert_eq!(
                sets[0][..12],
                [7, 76, 75, 82, 86, 1, 1, 255, 0, 0, 0b101, 0]
            );
            assert_eq!(
                sets[1][..12],
                [7, 76, 75, 82, 86, 1, 0, 0, 0, 0, 0b1111_1010, 255]
            );
            assert!(sets.iter().all(|set| set.len() == 22));
        }
        lights.show(&keyboard, &marks, true).unwrap();
        assert_eq!(
            keyboard.sets.borrow()[3][6..10],
            [1, 0, 0, 0],
            "dark, not let go"
        );
        lights.clear(&keyboard).unwrap();
        assert_eq!(
            keyboard.sets.borrow()[4][6..],
            [&[0; 4][..], &[255; 12]].concat()
        );
        assert!(
            Nut65
                .key_lights(&FakeKeyboard::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn fits_every_frame_in_one_report() {
        let keyboard = FakeKeyboard::with(&[(&[CHANNEL, METERS], &[]), (&[CHANNEL, COLORS], &[])]);
        let bar = Bar {
            meters: true,
            colors: true,
        };
        let busy = Meter {
            fill: None,
            color: [255, 0, 0],
        };
        let half = Meter {
            fill: Some(50),
            color: [0, 255, 0],
        };
        bar.show(&keyboard, &Frame::Meters(vec![busy, half]))
            .unwrap();
        bar.show(&keyboard, &Frame::Colors(vec![[255; 3]; MAX_COLORS]))
            .unwrap();
        bar.clear(&keyboard).unwrap();

        let sets = keyboard.sets.borrow();
        assert_eq!(
            sets[0],
            [7, 76, 80, 82, 86, 1, 2, 101, 255, 0, 0, 50, 0, 255, 0]
        );
        assert_eq!(sets[1][..7], [7, 76, 83, 82, 86, 1, 8]);
        assert!(sets[1].len() <= REPORT_SIZE);
        assert_eq!(sets[2], [7, 76, 80, 82, 86, 1, 0]);
    }
}
