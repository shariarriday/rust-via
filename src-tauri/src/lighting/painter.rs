//! Makes one keyboard look like a scene, sending only what changed.

use std::time::{Duration, Instant};

use anyhow::Result;
use hidapi::HidError;

use super::overrides::Overrides;
use super::{Frame, Marks, Meter, Scene, StripState};
use crate::device::{Backlight, DeviceInfo, KeyLights, Strip, Via, driver_for};
use crate::profiles::{Setting, overlay};

/// Firmware lets go of a drawing after six seconds without news.
const RENEW: Duration = Duration::from_secs(2);
/// How long to leave a light bar alone after it refused something.
const RETRY: Duration = Duration::from_secs(5);

/// How painting went.
#[derive(Debug, Default, PartialEq)]
pub struct Painted {
    pub strip: StripState,
    /// Whether single keys can be lit.
    pub single_keys: bool,
    pub problem: Option<String>,
}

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
    key_lights: Option<Box<dyn KeyLights>>,
    marked: Option<(Marks, bool, Instant)>,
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
    ) -> Result<Painted> {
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
                key_lights: driver.key_lights(via)?,
                marked: None,
            });
        }
        let keyboard = self.keyboard.as_mut().expect("attached above");
        let problem = keyboard.apply(via, scene)?;
        let marking = keyboard.mark(via, scene, now)?;
        Ok(Painted {
            strip: keyboard.draw(via, scene, now)?,
            single_keys: keyboard.key_lights.is_some(),
            problem: problem.or(marking),
        })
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
        let settings = match self.settings(via, scene) {
            Err(error) if error.is::<HidError>() => return Err(error),
            Err(error) => return Ok(Some(format!("Lighting: {error}"))),
            Ok(settings) => settings,
        };
        if self.refused.as_ref().is_none_or(|(s, _)| *s != settings) {
            self.refused = match self.overrides.apply(via, &settings) {
                Err(error) if error.is::<HidError>() => return Err(error),
                Err(error) => Some((settings, format!("Lighting: {error}"))),
                Ok(()) => None,
            };
        }
        Ok(self.refused.as_ref().map(|(_, reason)| reason.clone()))
    }

    /// The settings that show the scene, as bright as it is meant to be now.
    fn settings(&self, via: &dyn Via, scene: &Scene) -> Result<Vec<Setting>> {
        let mut settings = scene.settings(self.backlight);
        if let (Some(percent), Some(backlight)) = (scene.dimmed, self.backlight) {
            let command = backlight.brightness;
            let usual = match settings.iter().find(|s| s.command == command) {
                Some(setting) => setting.value.clone(),
                None => self.overrides.own(via, &command, 1)?,
            };
            let value = u16::from(usual[0]) * u16::from(percent) / 100;
            overlay(&mut settings, vec![Setting::new(command, [value as u8])]);
        }
        Ok(settings)
    }

    /// Lights single keys, or lets go of them. Returns why, when the keyboard refuses.
    fn mark(&mut self, via: &dyn Via, scene: &Scene, now: Instant) -> Result<Option<String>> {
        let Some(lights) = &mut self.key_lights else {
            return Ok(None);
        };
        let wanted = !scene.marks.is_empty() || scene.only_marks;
        let result = match &self.marked {
            None if !wanted => return Ok(None),
            Some((marks, only, at))
                if (marks, *only) == (&scene.marks, scene.only_marks) && now - *at < RENEW =>
            {
                return Ok(None);
            }
            _ if wanted => lights.show(via, &scene.marks, scene.only_marks),
            _ => lights.clear(via),
        };
        self.marked = wanted.then(|| (scene.marks.clone(), scene.only_marks, now));
        match result {
            Err(error) if error.is::<HidError>() => Err(error),
            Err(error) => Ok(Some(format!("Single keys: {error}"))),
            Ok(()) => Ok(None),
        }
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
            (
                state.unwrap().strip,
                keyboard.sets.borrow_mut().split_off(0),
            )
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
    fn dims_the_keyboards_own_brightness_and_puts_it_back() {
        let (keyboard, mut painter, now) = (extended(), Painter::default(), Instant::now());
        let mut brightness = |scene: &Scene| {
            painter.paint(&keyboard, &nut65(), now, scene, now).unwrap();
            keyboard.value([3, 1])
        };
        let night = Scene {
            dimmed: Some(30),
            ..Scene::default()
        };
        assert_eq!(brightness(&night), [60]);
        assert_eq!(brightness(&night), [60], "not dimmed twice");
        let profile = Scene {
            profile: vec![Setting::new([3, 1], [100])],
            ..night
        };
        assert_eq!(brightness(&profile), [30]);
        assert_eq!(brightness(&Scene::default()), [200]);
    }

    #[test]
    fn leaves_stock_firmware_alone() {
        let keyboard = FakeKeyboard::with(&[(&[3, 2], &[13])]);
        let now = Instant::now();
        let painted = Painter::default()
            .paint(&keyboard, &nut65(), now, &bar([1; 3]), now)
            .unwrap();
        let nothing = Painted {
            strip: StripState::Unsupported,
            ..Painted::default()
        };
        assert_eq!(painted, nothing);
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
                .problem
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
