//! Makes one keyboard look like a scene, sending only what changed.

use std::time::{Duration, Instant};

use anyhow::Result;
use hidapi::HidError;

use super::overrides::Overrides;
use super::{Frame, Meter, Scene, StripState};
use crate::device::{Backlight, DeviceInfo, Strip, Via, driver_for};
use crate::profiles::Setting;

/// Firmware lets go of a drawing after six seconds without news.
const RENEW: Duration = Duration::from_secs(2);
/// How long to leave a light bar alone after it refused something.
const RETRY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Painter {
    keyboard: Option<Attached>,
}

/// What is known about the connected keyboard, and what it shows.
struct Attached {
    opened: Instant,
    backlight: Option<Backlight>,
    overrides: Overrides,
    /// Settings the keyboard refused, and why: not tried again until they change.
    refused: Option<(Vec<Setting>, String)>,
    strip: Option<Box<dyn Strip>>,
    drawn: Option<(Frame, Instant)>,
    failed: Option<Instant>,
}

impl Painter {
    /// Shows `scene`. Fails only when the connection is gone.
    pub fn paint(
        &mut self,
        via: &dyn Via,
        info: &DeviceInfo,
        opened: Instant,
        scene: &Scene,
        now: Instant,
    ) -> Result<(StripState, Option<String>)> {
        // A new connection starts afresh: the keyboard shows its own lighting again.
        if self.keyboard.as_ref().is_none_or(|k| k.opened != opened) {
            self.keyboard = None;
            let driver = driver_for(info);
            self.keyboard = Some(Attached {
                opened,
                backlight: driver.backlight(via)?,
                overrides: Overrides::default(),
                refused: None,
                strip: driver.strip(via)?,
                drawn: None,
                failed: None,
            });
        }
        let keyboard = self.keyboard.as_mut().expect("attached above");
        let problem = keyboard.apply(via, scene)?;
        Ok((keyboard.draw(via, scene, now)?, problem))
    }
}

impl Attached {
    /// Sets the keys' lighting. Returns why, when the keyboard refuses.
    fn apply(&mut self, via: &dyn Via, scene: &Scene) -> Result<Option<String>> {
        if self.backlight.is_none() && (scene.off || scene.keys.is_some()) {
            return Ok(Some(
                "This keyboard's lighting cannot be changed over VIA.".into(),
            ));
        }
        let settings = scene.settings(self.backlight);
        if self.refused.as_ref().is_none_or(|(s, _)| *s != settings) {
            self.refused = match self.overrides.apply(via, &settings) {
                Err(error) if error.is::<HidError>() => return Err(error),
                Err(error) => Some((settings, format!("Lighting: {error}"))),
                Ok(()) => None,
            };
        }
        Ok(self.refused.as_ref().map(|(_, reason)| reason.clone()))
    }

    /// Draws on the light bar, or hands it back.
    fn draw(&mut self, via: &dyn Via, scene: &Scene, now: Instant) -> Result<StripState> {
        let Some(strip) = &self.strip else {
            return Ok(StripState::Unsupported);
        };
        if self.failed.is_some_and(|at| now - at < RETRY) {
            return Ok(StripState::Error);
        }
        let dark = Frame::Meters(vec![Meter {
            fill: Some(0),
            ..Meter::default()
        }]);
        let wanted = match &scene.strip {
            _ if scene.off => Some(&dark),
            Some((_, frame)) if !strip.supports(frame) => return Ok(StripState::Unsupported),
            frame => frame.as_ref().map(|(_, frame)| frame),
        };
        let result = match (wanted, &self.drawn) {
            (Some(frame), Some((drawn, at))) if frame == drawn && now - *at < RENEW => Ok(()),
            (Some(frame), _) => strip.show(via, frame),
            (None, Some(_)) => strip.clear(via),
            (None, None) => Ok(()),
        };
        match result {
            Err(error) if error.is::<HidError>() => return Err(error),
            Err(_) => {
                (self.failed, self.drawn) = (Some(now), None);
                return Ok(StripState::Error);
            }
            Ok(()) => self.failed = None,
        }
        self.drawn = match (wanted, self.drawn.take()) {
            // Not sent again, so its time stands.
            (Some(frame), Some((drawn, at))) if *frame == drawn && now - at < RENEW => {
                Some((drawn, at))
            }
            (frame, _) => frame.map(|frame| (frame.clone(), now)),
        };
        Ok(match scene.strip {
            Some(_) => StripState::Showing,
            None => StripState::Ready,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::FakeKeyboard;

    const METERS: &[u8] = &[76, 80];
    const COLORS: &[u8] = &[76, 83];

    fn nut65() -> DeviceInfo {
        DeviceInfo {
            path: String::new(),
            vendor_id: 0x342D,
            product_id: 0xE51A,
            name: "NUT65".into(),
        }
    }

    fn extended() -> FakeKeyboard {
        FakeKeyboard::with(&[
            (&[3, 1], &[200]),
            (&[3, 2], &[13]),
            (&[3, 4], &[170, 255]),
            (METERS, &[b'R', b'V', 1, 80]),
            (COLORS, &[b'R', b'V', 1, 8]),
        ])
    }

    fn bar(color: [u8; 3]) -> Scene {
        Scene {
            strip: Some(("music".into(), Frame::Colors(vec![color]))),
            ..Scene::default()
        }
    }

    #[test]
    fn draws_changes_at_once_and_renews_the_rest() {
        let (keyboard, mut painter, start) = (extended(), Painter::default(), Instant::now());
        let mut paint = |scene: &Scene, seconds: u64| {
            let now = start + Duration::from_secs(seconds);
            let state = painter.paint(&keyboard, &nut65(), start, scene, now);
            (state.unwrap().0, keyboard.sets.borrow_mut().split_off(0))
        };
        assert_eq!(paint(&Scene::default(), 0), (StripState::Ready, vec![]));
        assert_eq!(paint(&bar([255, 0, 0]), 0).1.len(), 1);
        assert_eq!(paint(&bar([255, 0, 0]), 1).1.len(), 0, "still showing");
        assert_eq!(paint(&bar([255, 0, 0]), 2).1.len(), 1, "about to expire");
        assert_eq!(paint(&bar([255, 0, 0]), 3).1.len(), 0);
        assert_eq!(paint(&bar([0, 0, 255]), 3).1.len(), 1);

        let (state, sent) = paint(&Scene::default(), 4);
        assert_eq!(state, StripState::Ready);
        assert_eq!(sent, [[7, 76, 80, 82, 86, 1, 0]]);
        assert!(paint(&Scene::default(), 5).1.is_empty());
    }

    #[test]
    fn turns_everything_off_and_back() {
        let (keyboard, mut painter, now) = (extended(), Painter::default(), Instant::now());
        let off = Scene {
            off: true,
            ..Scene::default()
        };
        painter.paint(&keyboard, &nut65(), now, &off, now).unwrap();
        assert_eq!(keyboard.value([3, 2]), [0]);
        assert_eq!(keyboard.value([76, 80]), [82, 86, 1, 1, 0, 0, 0, 0]);
        painter
            .paint(&keyboard, &nut65(), now, &Scene::default(), now)
            .unwrap();
        assert_eq!(keyboard.value([3, 2]), [13]);
        assert_eq!(keyboard.value([76, 80]), [82, 86, 1, 0]);
    }

    #[test]
    fn leaves_stock_firmware_alone() {
        let keyboard = FakeKeyboard::with(&[(&[3, 2], &[13])]);
        let now = Instant::now();
        let (state, problem) = Painter::default()
            .paint(&keyboard, &nut65(), now, &bar([1; 3]), now)
            .unwrap();
        assert_eq!((state, problem), (StripState::Unsupported, None));
        assert!(keyboard.sets.borrow().is_empty());
    }

    #[test]
    fn explains_lighting_it_cannot_change() {
        let now = Instant::now();
        let unknown = DeviceInfo {
            vendor_id: 1,
            ..nut65()
        };
        let mut painter = Painter::default();
        let mut problem = |scene: &Scene| {
            painter
                .paint(&FakeKeyboard::default(), &unknown, now, scene, now)
                .unwrap()
                .1
        };
        let off = Scene {
            off: true,
            ..Scene::default()
        };
        assert!(problem(&off).unwrap().contains("cannot be changed"));
        let profile = Scene {
            profile: vec![Setting::new([9, 1], [1])],
            ..Scene::default()
        };
        let reason = "Lighting: the keyboard does not support setting [9, 1]";
        assert_eq!(problem(&profile).unwrap(), reason);
        assert_eq!(problem(&profile).unwrap(), reason, "kept without retrying");
        assert_eq!(problem(&Scene::default()), None);
    }
}
