//! Makes one keyboard look like a scene, sending only what changed.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use hidapi::HidError;

use super::notes::Notes;
use super::overrides::Overrides;
use super::{Frame, Marks, Meter, Scene, StripState};
use crate::device::{
    Backlight, DeviceInfo, KeyLights, Model, Report, SAVE_VALUES, SET_VALUE, Strip, UNHANDLED, Via,
    driver_for, pad,
};
use crate::profiles::{Setting, overlay};

/// Firmware lets go of a drawing after six seconds without news.
const RENEW: Duration = Duration::from_secs(2);
/// How long to leave a keyboard alone after it refused something or did not answer.
const RETRY: Duration = Duration::from_secs(5);

/// How painting went.
#[derive(Debug, Default, PartialEq)]
pub struct Painted {
    pub strip: StripState,
    /// Whether single keys can be lit.
    pub single_keys: bool,
    /// Whether nothing overrides the lighting the user chose.
    pub own: bool,
    pub problem: Option<String>,
}

pub struct Painter {
    notes: Notes,
    keyboard: Option<Attached>,
}

/// What is known about the connected keyboard, and what it shows.
struct Attached {
    opened: Instant,
    model: Model,
    backlight: Option<Backlight>,
    overrides: Overrides,
    refused: Option<Refused>,
    /// Channels with edits of the user's that are not saved on the keyboard yet.
    unsaved: BTreeSet<u8>,
    strip: Option<Box<dyn Strip>>,
    drawn: Option<(Frame, Instant)>,
    failed: Option<Instant>,
    key_lights: Option<Box<dyn KeyLights>>,
    marked: Option<(Marks, bool, Instant)>,
}

/// Settings the keyboard would not take, and why. They are tried again now and then.
struct Refused {
    settings: Vec<Setting>,
    reason: String,
    at: Instant,
}

impl Painter {
    /// `notes` is the file that remembers the keyboard's own lighting.
    pub fn new(notes: PathBuf) -> Self {
        Self {
            notes: Notes::load(notes),
            keyboard: None,
        }
    }

    /// Shows `scene`. Fails only when the connection is gone.
    pub fn paint(
        &mut self,
        via: &dyn Via,
        info: &DeviceInfo,
        opened: Instant,
        scene: &Scene,
        now: Instant,
    ) -> Result<Painted> {
        let keyboard = Attached::to(&mut self.keyboard, &mut self.notes, via, info, opened, now)?;
        let problem = keyboard.apply(via, scene, &mut self.notes, now)?;
        let marking = keyboard.mark(via, scene, now)?;
        Ok(Painted {
            strip: keyboard.draw(via, scene, now)?,
            single_keys: keyboard.key_lights.is_some(),
            own: keyboard.overrides.originals().is_empty(),
            problem: problem.or(marking).or(self.notes.problem()),
        })
    }

    /// Carries out a command of the user's that sets or saves lighting. It only ever
    /// touches their own: what overrides it now is not changed, and never saved.
    pub fn edit(
        &mut self,
        via: &dyn Via,
        info: &DeviceInfo,
        opened: Instant,
        command: &[u8],
        now: Instant,
    ) -> Result<Report> {
        let keyboard = Attached::to(&mut self.keyboard, &mut self.notes, via, info, opened, now)?;
        let channel = command.get(1).copied().unwrap_or_default();
        if command[0] == SAVE_VALUES {
            return keyboard.save(via, channel, command, now);
        }
        let reply = match keyboard.overrides.edit(via, &command[1..])? {
            true => pad(command)?,
            false => {
                // Or an old note could count for more than the edit after a crash.
                let originals = keyboard.overrides.originals();
                self.notes.catch_up(info.model(), originals, now);
                via.request(command)?
            }
        };
        if command[0] == SET_VALUE && reply[0] != UNHANDLED {
            keyboard.unsaved.insert(channel);
        }
        Ok(reply)
    }

    /// Tries at once what the keyboard refused a moment ago.
    pub fn hurry(&mut self) {
        if let Some(keyboard) = &mut self.keyboard {
            keyboard.hurry();
        }
    }

    /// Before the app ends: saves edits that are not yet, and notes what could not be put back.
    pub fn finish(&mut self, via: Option<&dyn Via>, now: Instant) {
        let Some(keyboard) = &mut self.keyboard else {
            return;
        };
        if let Some(via) = via {
            for channel in keyboard.unsaved.clone() {
                let _ = keyboard.save(via, channel, &[SAVE_VALUES, channel], now);
            }
        }
        let originals = keyboard.overrides.originals();
        self.notes.catch_up(keyboard.model, originals, now);
    }
}

impl Attached {
    /// The keyboard on this connection, got to know first when it is a new one.
    fn to<'a>(
        known: &'a mut Option<Self>,
        notes: &mut Notes,
        via: &dyn Via,
        info: &DeviceInfo,
        opened: Instant,
        now: Instant,
    ) -> Result<&'a mut Self> {
        if known.as_ref().is_none_or(|known| known.opened != opened) {
            if let Some(before) = known.take() {
                notes.catch_up(before.model, before.overrides.originals(), now);
            }
            let driver = driver_for(info);
            let backlight = driver.backlight(via)?;
            *known = Some(Self {
                opened,
                model: info.model(),
                backlight,
                overrides: Overrides::resume(via, info.model(), backlight, notes)?,
                refused: None,
                unsaved: BTreeSet::new(),
                strip: driver.strip(via)?,
                drawn: None,
                failed: None,
                key_lights: driver.key_lights(via)?,
                marked: None,
            });
        }
        Ok(known.as_mut().expect("attached above"))
    }

    /// Forgets that something did not work a moment ago.
    fn hurry(&mut self) {
        self.refused = None;
        self.overrides.hurry();
    }

    /// Saves a channel. QMK saves all of it, so all of it is the user's own for that
    /// moment. What overrode it is back with the next painting.
    fn save(&mut self, via: &dyn Via, channel: u8, command: &[u8], now: Instant) -> Result<Report> {
        self.hurry();
        // Before VIA had channels, everything was saved at once.
        let elsewhere = |setting: &[u8]| setting.len() > 1 && setting[0] != channel;
        if let Some(problem) = self.overrides.restore(via, elsewhere, now)? {
            bail!("your own lighting could not be put back first: {problem}");
        }
        let reply = via.request(command)?;
        self.unsaved.remove(&channel);
        Ok(reply)
    }

    /// Sets the keys' lighting. Returns why, when the keyboard refuses.
    fn apply(
        &mut self,
        via: &dyn Via,
        scene: &Scene,
        notes: &mut Notes,
        now: Instant,
    ) -> Result<Option<String>> {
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
        let waiting = |refused: &Refused| refused.settings == settings && now - refused.at < RETRY;
        if !self.refused.as_ref().is_some_and(waiting) {
            self.refused = match self.overrides.apply(via, &settings, notes, now) {
                Err(error) if error.is::<HidError>() => return Err(error),
                Err(error) => Some(Refused {
                    settings,
                    reason: format!("Lighting: {error}"),
                    at: now,
                }),
                Ok(()) => None,
            };
        }
        Ok(self.refused.as_ref().map(|refused| refused.reason.clone()))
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

    /// A painter whose notes end up nowhere else than in a folder of this test.
    struct Bench {
        painter: Painter,
        folder: PathBuf,
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let name = format!("rust-via-painter-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            Self {
                painter: Painter::new(folder.join("own.json")),
                folder,
            }
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn nut65() -> DeviceInfo {
        DeviceInfo {
            path: String::new(),
            vendor_id: 0x342D,
            product_id: 0xE51A,
            name: "NUT65".into(),
            serial: None,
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
        let (keyboard, mut bench, start) = (extended(), Bench::new("draws"), Instant::now());
        let mut paint = |scene: &Scene, seconds: u64| {
            let now = start + Duration::from_secs(seconds);
            let state = bench.painter.paint(&keyboard, &nut65(), start, scene, now);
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
        let (keyboard, mut bench, now) = (extended(), Bench::new("off"), Instant::now());
        let painter = &mut bench.painter;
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
        let (keyboard, mut bench, now) = (extended(), Bench::new("dims"), Instant::now());
        let painter = &mut bench.painter;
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
        let painted = Bench::new("stock")
            .painter
            .paint(&keyboard, &nut65(), now, &bar([1; 3]), now)
            .unwrap();
        let nothing = Painted {
            strip: StripState::Unsupported,
            own: true,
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
        let mut bench = Bench::new("explains");
        let mut problem = |scene: &Scene| {
            bench
                .painter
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

    /// A profile that changes brightness, effect and colour.
    fn profile() -> Scene {
        Scene {
            profile: vec![
                Setting::new([3, 1], [90]),
                Setting::new([3, 2], [1]),
                Setting::new([3, 4], [0, 0]),
            ],
            ..Scene::default()
        }
    }

    /// The painter and a keyboard while things happen in some order.
    struct Story {
        bench: Bench,
        keyboard: FakeKeyboard,
        opened: Instant,
        now: Instant,
    }

    impl Story {
        fn new(name: &str) -> Self {
            let now = Instant::now();
            Self {
                bench: Bench::new(name),
                keyboard: extended(),
                opened: now,
                now,
            }
        }

        fn show(&mut self, scene: &Scene) -> Painted {
            let Self {
                bench,
                keyboard,
                opened,
                now,
            } = self;
            let painted = bench
                .painter
                .paint(keyboard, &nut65(), *opened, scene, *now);
            painted.unwrap()
        }

        /// What the UI sends, in full reports.
        fn send(&mut self, command: &[u8]) -> Result<Report> {
            let Self {
                bench,
                keyboard,
                opened,
                now,
            } = self;
            let command = pad(command).unwrap();
            bench
                .painter
                .edit(keyboard, &nut65(), *opened, &command, *now)
        }

        /// The cable is put back in.
        fn reconnect(&mut self) {
            self.now += Duration::from_secs(3);
            self.opened = self.now;
        }

        fn look(&self) -> [Vec<u8>; 3] {
            [[3, 1], [3, 2], [3, 4]].map(|id| self.keyboard.value(id))
        }

        /// Every state of the keys that was saved on the keyboard.
        fn saved(&self) -> Vec<[Vec<u8>; 3]> {
            let saved = self.keyboard.saved.borrow();
            let ids: [&[u8]; 3] = [&[3, 1], &[3, 2], &[3, 4]];
            saved
                .iter()
                .map(|all| ids.map(|id| all[id].clone()))
                .collect()
        }
    }

    const SET_BRIGHTNESS: [u8; 4] = [SET_VALUE, 3, 1, 50];
    const SAVE_KEYS: [u8; 2] = [SAVE_VALUES, 3];
    const EDITED: [&[u8]; 3] = [&[50], &[13], &[170, 255]];
    const PROFILE: [&[u8]; 3] = [&[90], &[1], &[0, 0]];

    #[test]
    fn saves_only_the_users_own_lighting_in_any_order() {
        // Alt+Tab before the save, before the last edit, and before both.
        let edit = |story: &mut Story| _ = story.send(&SET_BRIGHTNESS).unwrap();
        let save = |story: &mut Story| _ = story.send(&SAVE_KEYS).unwrap();
        let leave = |story: &mut Story| _ = story.show(&profile());
        type Step<'a> = &'a dyn Fn(&mut Story);
        let orders: [&[Step]; 4] = [
            &[&edit, &save, &leave],
            &[&edit, &leave, &save],
            &[&leave, &edit, &save],
            &[&edit, &leave, &edit, &leave, &save],
        ];
        for (i, order) in orders.into_iter().enumerate() {
            let mut story = Story::new(&format!("order-{i}"));
            story.show(&Scene::default());
            order.iter().for_each(|step| step(&mut story));
            assert_eq!(story.saved(), [EDITED], "order {i}");
            // The profile shows as if nothing had happened, and leaves the edit behind.
            assert!(!story.show(&profile()).own);
            assert_eq!(story.look(), PROFILE, "order {i}");
            assert!(story.show(&Scene::default()).own);
            assert_eq!(story.look(), EDITED, "order {i}");
        }
    }

    #[test]
    fn saves_the_users_own_lighting_while_the_lights_are_off() {
        let off = Scene {
            off: true,
            ..Scene::default()
        };
        let mut all_off = profile();
        all_off.profile[1].value = vec![0];
        for (i, scene) in [off, all_off].iter().enumerate() {
            let mut story = Story::new(&format!("dark-{i}"));
            story.show(scene);
            story.send(&SET_BRIGHTNESS).unwrap();
            assert!(!story.show(scene).own);
            story.send(&SAVE_KEYS).unwrap();
            assert_eq!(story.saved(), [EDITED], "{i}");
            story.show(scene);
            assert_eq!(story.keyboard.value([3, 2]), [0], "{i}");
            assert!(story.show(&Scene::default()).own);
            assert_eq!(story.look(), EDITED, "{i}");
        }
    }

    #[test]
    fn shows_a_profile_again_at_once_after_saving() {
        let mut story = Story::new("refused");
        let mut scene = profile();
        scene.profile.push(Setting::new([9, 9], [1]));
        let reason = story.show(&scene).problem.unwrap();
        assert!(reason.contains("does not support"), "{reason}");
        story.send(&SAVE_KEYS).unwrap();
        story.show(&scene);
        assert_eq!(story.look(), PROFILE);
    }

    #[test]
    fn saves_nothing_while_the_users_lighting_cannot_be_put_back() {
        let mut story = Story::new("unsaved");
        story.send(&SET_BRIGHTNESS).unwrap();
        story.show(&profile());
        *story.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE, 3, 4]);
        assert!(story.send(&SAVE_KEYS).is_err());
        assert!(story.saved().is_empty());

        // The edit is not lost: it is saved when the app ends, at the latest.
        *story.keyboard.silent.borrow_mut() = None;
        story.show(&Scene::default());
        let (painter, now) = (&mut story.bench.painter, story.now);
        painter.finish(Some(&story.keyboard), now);
        assert_eq!(story.saved(), [EDITED]);
        story.bench.painter.finish(Some(&story.keyboard), now);
        assert_eq!(story.saved().len(), 1, "once");
    }

    #[test]
    fn saving_another_channel_leaves_the_keys_alone() {
        let mut story = Story::new("bar");
        story.show(&profile());
        story.keyboard.sets.borrow_mut().clear();
        story.send(&[SAVE_VALUES, 76]).unwrap();
        assert!(story.keyboard.sets.borrow().is_empty());
        assert_eq!(story.look(), PROFILE);
        assert!(!story.keyboard.saved.borrow()[0].contains_key(&vec![3, 1]));

        // A profile can also change the bar's own settings. Those are not saved either.
        let own = [82, 86, 1, 3, 4, 0];
        story
            .keyboard
            .values
            .borrow_mut()
            .insert(vec![76, 66], own.into());
        let bar = Scene {
            profile: vec![Setting::new([76, 66], [82, 86, 1, 12, 0, 0])],
            ..Scene::default()
        };
        story.show(&bar);
        story.send(&[SAVE_VALUES, 76]).unwrap();
        assert_eq!(story.keyboard.saved.borrow()[1][&vec![76, 66]], own);
    }

    #[test]
    fn a_reconnect_keeps_the_users_own_lighting() {
        let off = Scene {
            off: true,
            ..Scene::default()
        };
        let plugin = Scene {
            keys: Some([1, 200, 3]),
            ..Scene::default()
        };
        for (i, scene) in [off, profile(), plugin].iter().enumerate() {
            let mut story = Story::new(&format!("cable-{i}"));
            let own = story.look();
            assert!(story.show(&Scene::default()).own);
            story.show(scene);
            story.reconnect();
            assert!(!story.show(scene).own);
            story.reconnect();
            assert!(story.show(&Scene::default()).own);
            assert_eq!(story.look(), own);
        }
    }

    #[test]
    fn a_cable_pulled_while_painting_loses_nothing() {
        let mut story = Story::new("pulled");
        let own = story.look();
        story.show(&profile());
        story.keyboard.gone.set(true);
        let (painter, now) = (&mut story.bench.painter, story.now);
        let gone = painter.paint(&story.keyboard, &nut65(), now, &Scene::default(), now);
        assert!(gone.unwrap_err().is::<HidError>());
        story.reconnect();
        let (painter, now) = (&mut story.bench.painter, story.now);
        let gone = painter.paint(&story.keyboard, &nut65(), now, &Scene::default(), now);
        assert!(gone.is_err(), "and again while connecting");
        story.keyboard.gone.set(false);
        story.reconnect();
        assert!(story.show(&Scene::default()).own);
        assert_eq!(story.look(), own);
    }

    #[test]
    fn tries_again_to_put_the_users_lighting_back() {
        let mut story = Story::new("again");
        let own = story.look();
        story.show(&profile());
        *story.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE]);
        let painted = story.show(&Scene::default());
        assert!(!painted.own && painted.problem.is_some());
        *story.keyboard.silent.borrow_mut() = None;
        story.now += RETRY / 2;
        assert!(!story.show(&Scene::default()).own, "gives it a rest first");
        story.now += RETRY / 2;
        let painted = story.show(&Scene::default());
        assert!(painted.own && painted.problem.is_none());
        assert_eq!(story.look(), own);
    }

    #[test]
    fn the_app_ending_does_not_wait_to_try_again() {
        let mut story = Story::new("ending");
        let own = story.look();
        story.show(&profile());
        *story.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE]);
        story.show(&Scene::default());
        *story.keyboard.silent.borrow_mut() = None;
        story.bench.painter.hurry();
        story.show(&Scene::default());
        assert_eq!(story.look(), own);
        story.bench.painter.finish(None, story.now);
        let notes = std::fs::read_to_string(story.bench.folder.join("own.json")).unwrap();
        assert_eq!(notes, "[]");
    }
}
