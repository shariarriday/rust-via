//! The Weikav NUT65 and its light bar: 80 LEDs along the front edge.
//!
//! Stock firmware keeps the bar to itself. The extension in `firmware/nut65`
//! lets this app draw on it for a few seconds at a time, so the bar returns to
//! normal by itself if the app stops. See `spec/via-protocol.md`.

use anyhow::Result;

use super::driver::{Backlight, Driver, Strip, confirmed, probe};
use super::{DeviceInfo, SET_VALUE, Via};
use crate::color;
use crate::lighting::Frame;

const CHANNEL: u8 = 0x4C;
/// One or two progress meters.
const METERS: u8 = 0x50;
/// Colours spread along the bar.
const COLORS: u8 = 0x53;
/// Marks this app's reports: "RV", version 1.
const SIGNATURE: [u8; 3] = [b'R', b'V', 1];
/// A meter's fill that draws a moving light instead.
const BUSY: u8 = 101;
/// As many colours as fit in one report.
pub const MAX_COLORS: usize = 8;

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
