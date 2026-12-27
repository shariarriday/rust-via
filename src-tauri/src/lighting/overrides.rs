//! Sets lighting values on the keyboard and puts back what was there before.
//!
//! Values are set without saving, so nothing is written to the keyboard's memory. But
//! a keyboard with a battery keeps showing them while its cable is out, or after the
//! app has crashed. So its own values are noted in a file before they are replaced.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use hidapi::HidError;
use serde::{Deserialize, Serialize};

use super::notes::Notes;
use crate::device::{Backlight, GET_VALUE, Model, SET_VALUE, UNHANDLED, Via};
use crate::profiles::Setting;

/// How long a value must stay the same until it is noted. Plugins change colours many
/// times a second, and the file must not be written that often.
pub const STEADY: Duration = Duration::from_secs(30);

/// How long to leave a value alone that could not be put back.
const RETRY: Duration = Duration::from_secs(5);

/// A setting that is overridden now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Original {
    /// The keyboard's own value.
    pub own: Vec<u8>,
    /// What the keyboard tells instead; `None` until that has been the same for a while.
    pub shown: Option<Vec<u8>>,
}

/// By VIA command.
pub type Originals = BTreeMap<Vec<u8>, Original>;

pub struct Overrides {
    model: Model,
    backlight: Option<Backlight>,
    originals: Originals,
    /// The value last set for each of them, and when, so unchanged values are not sent again.
    current: BTreeMap<Vec<u8>, (Vec<u8>, Instant)>,
    /// Those that could not be put back, when, and why.
    stuck: BTreeMap<Vec<u8>, (Instant, String)>,
}

impl Overrides {
    /// Goes on where the app left off when it last saw this model of keyboard, decided
    /// value by value:
    ///
    /// - The keyboard tells just what showed in place of its own value: it still does.
    /// - It tells anything else: that is newer, and the user's.
    /// - What showed last is not known, because it kept changing. Then its own value counts,
    ///   unless the others tell that the keyboard has started afresh: better an older
    ///   lighting of the user's than one that never was theirs.
    pub fn resume(
        via: &dyn Via,
        model: Model,
        backlight: Option<Backlight>,
        notes: &Notes,
    ) -> Result<Self> {
        let noted = notes.of(model);
        let (mut still, mut back) = (Vec::new(), false);
        for (command, original) in &noted {
            still.push(match get(via, command, original.own.len()) {
                Err(error) if error.is::<HidError>() => return Err(error),
                Err(_) => None,
                Ok(None) => Some(false),
                Ok(Some(told)) => match &original.shown {
                    // The same as its own value, which tells nothing.
                    Some(shown) if told == *shown && told == original.own => None,
                    Some(shown) => {
                        back |= told == original.own;
                        Some(told == *shown)
                    }
                    None => None,
                },
            });
        }
        let others = !back || still.contains(&Some(true));
        let kept = noted
            .into_iter()
            .zip(still)
            .filter(|(_, still)| still.unwrap_or(others));
        Ok(Self {
            model,
            backlight,
            originals: kept.map(|(noted, _)| noted).collect(),
            current: BTreeMap::new(),
            stuck: BTreeMap::new(),
        })
    }

    pub fn originals(&self) -> &Originals {
        &self.originals
    }

    /// Makes `wanted` the overrides in effect, restoring settings no longer overridden.
    pub fn apply(
        &mut self,
        via: &dyn Via,
        wanted: &[Setting],
        notes: &mut Notes,
        now: Instant,
    ) -> Result<()> {
        let stays = |command: &[u8]| wanted.iter().any(|s| s.command == command);
        self.restore(via, stays, now)?;

        let noted = notes.of(self.model);
        let (mut fresh, mut missing) = (Originals::new(), None);
        for Setting { command, value } in wanted {
            if self.originals.contains_key(command) {
                continue;
            }
            match get(via, command, value.len())? {
                Some(own) => _ = fresh.insert(command.clone(), Original { own, shown: None }),
                None => missing = missing.or(Some(command)),
            }
        }
        let mut news = fresh
            .iter()
            .any(|(c, original)| noted.get(c) != Some(original));
        self.originals.extend(fresh);

        let mut changed = Vec::new();
        for setting in wanted {
            let sent = self.current.get(&setting.command);
            let Some(original) = self.originals.get_mut(&setting.command) else {
                continue;
            };
            if sent.is_none_or(|(value, _)| *value != setting.value) {
                news |= original.shown.take().is_some();
                changed.push(setting);
            }
        }
        // Before anything is replaced, in case the app does not live to put it back.
        if news {
            notes.write(self.model, &self.originals, now);
        }
        changed.sort_by_key(|setting| self.turn(setting));
        for Setting { command, value } in changed {
            // Without an answer there is no telling what the keyboard shows.
            self.current.remove(command);
            if self.needs_light(command) && self.is_dark(via)? {
                // It is set once the lights are on.
                continue;
            }
            set(via, command, value)?;
            self.current.insert(command.clone(), (value.clone(), now));
        }
        // Also what had to wait for the lights.
        let stuck = self.restore(via, stays, now)?;
        self.settle(via, now);
        notes.follow(self.model, &self.originals, now);
        match stuck.or(missing.map(|command| unsupported(command))) {
            Some(problem) => bail!(problem),
            None => Ok(()),
        }
    }

    /// When to set a value among others: an effect first if it turns the lights on, and last
    /// if it turns them off.
    fn turn(&self, setting: &Setting) -> u8 {
        match self.backlight {
            Some(light) if light.effect == *setting.command => match setting.value[..] {
                [Backlight::OFF] => 2,
                _ => 0,
            },
            _ => 1,
        }
    }

    fn needs_light(&self, command: &[u8]) -> bool {
        let light = self.backlight;
        light.is_some_and(|light| light.needs_light(command).is_some())
    }

    /// Whether the lights are off, as far as the app has set the effect.
    fn kept_dark(&self) -> Option<bool> {
        let (effect, _) = self.current.get(&self.backlight?.effect[..])?;
        Some(*effect == [Backlight::OFF])
    }

    fn is_dark(&self, via: &dyn Via) -> Result<bool> {
        match (self.kept_dark(), self.backlight) {
            (Some(dark), _) => Ok(dark),
            (None, Some(light)) => is_off(via, light),
            (None, None) => Ok(false),
        }
    }

    /// Asks what the keyboard tells about values that have been the same for a while. That
    /// can differ from what was set, because firmware rounds.
    fn settle(&mut self, via: &dyn Via, now: Instant) {
        for (command, original) in &mut self.originals {
            let since = self.current.get(command).map(|(_, since)| *since);
            if original.shown.is_none() && since.is_some_and(|since| now - since >= STEADY) {
                original.shown = get(via, command, original.own.len()).ok().flatten();
            }
        }
    }

    /// Tries at once what could not be put back a moment ago.
    pub fn hurry(&mut self) {
        self.stuck.clear();
    }

    /// Puts back the keyboard's own values, except of those that stay overridden. Each is
    /// forgotten only once the keyboard has it again, or no longer has such a setting. One
    /// that cannot be put back does not hold up the others; returns why it cannot.
    pub fn restore(
        &mut self,
        via: &dyn Via,
        stays: impl Fn(&[u8]) -> bool,
        now: Instant,
    ) -> Result<Option<String>> {
        self.stuck.retain(|_, (at, _)| now - *at < RETRY);
        let effect = self.backlight.map(|light| light.effect.to_vec());
        let stays_dark = self.kept_dark() == Some(true) && effect.as_deref().is_some_and(&stays);
        let leaves = |command: &[u8]| {
            let waits = stays_dark && self.needs_light(command);
            !stays(command) && !waits && !self.stuck.contains_key(command)
        };
        let mut leaving: Vec<_> = (self.originals.iter())
            .filter(|(command, _)| leaves(command) && Some(*command) != effect.as_ref())
            .map(|(command, original)| (original.shown.is_some(), command.clone()))
            .collect();
        // Those that tell about the others go last, in case this is cut short: see `resume`.
        // The effect tells most, and may turn the lights off.
        leaving.sort();
        let effect = effect.filter(|effect| leaves(effect));
        for command in leaving
            .into_iter()
            .map(|(_, command)| command)
            .chain(effect)
        {
            match self.put_back(via, &command) {
                Err(error) if error.is::<HidError>() => return Err(error),
                Err(error) => _ = self.stuck.insert(command, (now, format!("{error:#}"))),
                Ok(()) => _ = self.originals.remove(&command),
            }
        }
        Ok(self.stuck.values().next().map(|(_, reason)| reason.clone()))
    }

    /// Sets a value so that the keyboard tells again what it told before.
    fn put_back(&mut self, via: &dyn Via, command: &[u8]) -> Result<()> {
        let Some(original) = self.originals.get(command) else {
            return Ok(());
        };
        let own = original.own.clone();
        self.current.remove(command);
        if get(via, command, own.len())?.is_none_or(|told| told == own) {
            return Ok(());
        }
        let Some(light) = self.backlight else {
            return set(via, command, &own);
        };
        if self.needs_light(command) && is_off(via, light)? {
            self.light_up(via, light)?;
        }
        set(via, command, &own)?;
        if light.brightness == *command {
            // QMK rounds it down both when it is set and when it is told. Without a little
            // more, the keys would get darker each time.
            for more in 1..=2 {
                if get(via, command, 1)?.is_none_or(|told| told >= own) {
                    break;
                }
                set(via, command, &[own[0].saturating_add(more)])?;
            }
        }
        Ok(())
    }

    /// Turns the lights on for a moment, because QMK takes no brightness and colour while they
    /// are off. The effect counts as overridden from here on, so it is put back as well.
    fn light_up(&mut self, via: &dyn Via, light: Backlight) -> Result<()> {
        let effect = light.effect.to_vec();
        self.current.remove(&effect);
        let original = self.originals.entry(effect).or_insert(Original {
            own: vec![Backlight::OFF],
            shown: None,
        });
        // The keyboard no longer tells that: see `resume`.
        original.shown = None;
        let lit = match original.own[..] {
            [Backlight::OFF] => light.solid,
            _ => original.own[0],
        };
        set(via, &light.effect, &[lit])
    }

    /// Takes on the user's edit of a setting that is overridden, given as its command and
    /// new value: the keyboard shows it once the override ends. False if it is not overridden.
    pub fn edit(&mut self, via: &dyn Via, setting: &[u8]) -> Result<bool> {
        let mut originals = self.originals.iter_mut();
        let found = originals.find_map(|(command, original)| {
            let value = setting.strip_prefix(&command[..])?;
            Some((value.get(..original.own.len())?, original))
        });
        if let Some((value, original)) = found {
            original.own = value.to_vec();
            return Ok(true);
        }
        let Some((command, own)) = self.ignored_in_the_dark(setting) else {
            return Ok(false);
        };
        let dark = self.is_dark(via)?;
        if dark {
            self.originals
                .insert(command, Original { own, shown: None });
        }
        Ok(dark)
    }

    /// The command and value of an edit that the keyboard ignores if the app has turned its
    /// lights off.
    fn ignored_in_the_dark(&self, setting: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let light = self.backlight?;
        let (command, value) = setting.split_at_checked(light.effect.len())?;
        let value = value.get(..light.needs_light(command)?)?;
        let overridden = self.originals.contains_key(&light.effect[..]);
        overridden.then(|| (command.to_vec(), value.to_vec()))
    }

    /// The keyboard's own value of a setting, whether it is overridden or not.
    pub fn own(&self, via: &dyn Via, command: &[u8], len: usize) -> Result<Vec<u8>> {
        match self.originals.get(command) {
            Some(original) => Ok(original.own.clone()),
            None => get(via, command, len)?.with_context(|| unsupported(command)),
        }
    }
}

/// What the keyboard tells about a setting; `None` when it does not have it.
fn get(via: &dyn Via, command: &[u8], len: usize) -> Result<Option<Vec<u8>>> {
    let reply = via.request(&[&[GET_VALUE], command].concat())?;
    let start = 1 + command.len();
    let value = reply
        .get(start..start + len)
        .context("the value is too long")?;
    Ok((reply[0] != UNHANDLED).then(|| value.to_vec()))
}

fn set(via: &dyn Via, command: &[u8], value: &[u8]) -> Result<()> {
    let reply = via.request(&[&[SET_VALUE], command, value].concat())?;
    if reply[0] == UNHANDLED {
        bail!(unsupported(command));
    }
    Ok(())
}

/// Whether the keyboard tells that its lights are off.
fn is_off(via: &dyn Via, light: Backlight) -> Result<bool> {
    Ok(get(via, &light.effect, 1)?.is_some_and(|effect| effect == [Backlight::OFF]))
}

fn unsupported(command: &[u8]) -> String {
    format!("the keyboard does not support setting {command:?}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::FakeKeyboard;

    const MODEL: Model = Model {
        vendor_id: 0x342D,
        product_id: 0xE51A,
    };
    const LIGHT: Option<Backlight> = Some(Backlight::RGB_MATRIX);
    const BRIGHTNESS: [u8; 2] = [3, 1];
    const EFFECT: [u8; 2] = [3, 2];
    const COLOR: [u8; 2] = [3, 4];
    const OWN: [&[u8]; 3] = [&[200], &[13], &[9, 9]];
    const MOMENT: Duration = Duration::from_millis(33);

    /// The app and a keyboard, over time.
    struct Bench {
        keyboard: FakeKeyboard,
        file: std::path::PathBuf,
        notes: Notes,
        overrides: Overrides,
        now: Instant,
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let file = format!("rust-via-own-{name}-{}.json", std::process::id());
            let file = std::env::temp_dir().join(file);
            let _ = std::fs::remove_file(&file);
            let [brightness, effect, color] = OWN;
            let keyboard = FakeKeyboard::with(&[
                (&BRIGHTNESS, brightness),
                (&EFFECT, effect),
                (&COLOR, color),
            ]);
            let notes = Notes::load(file.clone());
            Self {
                overrides: Overrides::resume(&keyboard, MODEL, LIGHT, &notes).unwrap(),
                keyboard,
                file,
                notes,
                now: Instant::now(),
            }
        }

        fn apply(&mut self, wanted: &[Setting]) -> Result<()> {
            self.now += MOMENT;
            self.overrides
                .apply(&self.keyboard, wanted, &mut self.notes, self.now)
        }

        /// The same for so long that it is noted.
        fn stay(&mut self, wanted: &[Setting]) {
            self.apply(wanted).unwrap();
            self.now += STEADY;
            self.apply(wanted).unwrap();
        }

        /// The app starts again after a crash. The keyboard has kept its power.
        fn restart(&mut self) {
            self.notes = Notes::load(self.file.clone());
            self.overrides = Overrides::resume(&self.keyboard, MODEL, LIGHT, &self.notes).unwrap();
        }

        fn edit(&mut self, setting: &[u8]) -> bool {
            self.overrides.edit(&self.keyboard, setting).unwrap()
        }

        /// Changes a value past the app, as the keyboard's own keys do.
        fn press(&self, id: [u8; 2], value: &[u8]) {
            let mut values = self.keyboard.values.borrow_mut();
            values.insert(id.to_vec(), value.to_vec());
        }

        /// The keyboard starts again with what is saved on it.
        fn lose_power(&self) {
            self.press(BRIGHTNESS, OWN[0]);
            self.press(EFFECT, OWN[1]);
            self.press(COLOR, OWN[2]);
        }

        /// What the keyboard shows once nothing is wanted any longer.
        fn own(&mut self) -> [Vec<u8>; 3] {
            self.apply(&[]).unwrap();
            assert!(self.overrides.originals().is_empty());
            [BRIGHTNESS, EFFECT, COLOR].map(|id| self.keyboard.value(id))
        }

        /// Whether the file was written since the last look.
        fn wrote(&self) -> bool {
            std::fs::remove_file(&self.file).is_ok()
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    fn off() -> Vec<Setting> {
        vec![Setting::new(EFFECT, [0])]
    }

    /// One colour for all keys, as plugins and the screen's colour set it.
    fn plain(color: u8) -> Vec<Setting> {
        vec![
            Setting::new(EFFECT, [1]),
            Setting::new(COLOR, [color, 255]),
            Setting::new(BRIGHTNESS, [255 - color]),
        ]
    }

    /// A profile that holds all of the lighting, with the effect "All Off".
    fn all_off() -> Vec<Setting> {
        vec![
            Setting::new(BRIGHTNESS, [90]),
            Setting::new(EFFECT, [0]),
            Setting::new(COLOR, [1, 1]),
        ]
    }

    /// A plugin that has changed the colour many times a second for a minute.
    fn play(bench: &mut Bench) {
        for i in 0..2000 {
            bench.apply(&plain((i % 100) as u8)).unwrap();
        }
    }

    #[test]
    fn overrides_and_restores_settings() {
        let mut bench = Bench::new("restore");
        let [brightness, effect] = [BRIGHTNESS, EFFECT];
        let value = |bench: &Bench, id| bench.keyboard.value(id)[0];
        bench
            .apply(&[Setting::new(brightness, [255]), Setting::new(effect, [1])])
            .unwrap();
        assert_eq!(value(&bench, brightness), 255);
        assert_eq!(value(&bench, effect), 1);

        // Switching to a profile that overrides less puts the rest back.
        bench.apply(&[Setting::new(effect, [3])]).unwrap();
        assert_eq!(value(&bench, brightness), 200);
        assert_eq!(value(&bench, effect), 3);
        assert_eq!(bench.own(), OWN);

        bench.keyboard.sets.borrow_mut().clear();
        bench.apply(&[]).unwrap();
        assert!(bench.keyboard.sets.borrow().is_empty());
    }

    #[test]
    fn sends_only_changed_values() {
        let mut bench = Bench::new("changed");
        let wanted = |level| [Setting::new(BRIGHTNESS, [level]), Setting::new(EFFECT, [1])];
        bench.apply(&wanted(9)).unwrap();
        bench.keyboard.sets.borrow_mut().clear();
        bench.apply(&wanted(10)).unwrap();
        assert_eq!(*bench.keyboard.sets.borrow(), [[SET_VALUE, 3, 1, 10]]);
    }

    #[test]
    fn reports_unsupported_settings_and_sets_the_others() {
        let mut bench = Bench::new("unsupported");
        let wanted = [Setting::new([9, 1], [1]), Setting::new(EFFECT, [1])];
        let error = bench.apply(&wanted).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the keyboard does not support setting [9, 1]"
        );
        assert_eq!(bench.keyboard.value(EFFECT), [1]);
        assert_eq!(bench.own(), OWN);
    }

    #[test]
    fn remembers_the_users_lighting_after_a_crash() {
        // At once, and after a while.
        for steady in [false, true] {
            for wanted in [off(), plain(50)] {
                let mut bench = Bench::new("crash");
                match steady {
                    true => bench.stay(&wanted),
                    false => bench.apply(&wanted).unwrap(),
                }
                bench.restart();
                assert_eq!(bench.own(), OWN, "{wanted:?}, steady: {steady}");
                assert_eq!(bench.notes.of(MODEL), Originals::new());
            }
        }
    }

    #[test]
    fn remembers_it_without_knowing_the_last_colour() {
        let mut bench = Bench::new("moving");
        play(&mut bench);
        assert_eq!(bench.notes.of(MODEL)[&COLOR[..]].shown, None);
        assert_eq!(
            bench.notes.of(MODEL)[&EFFECT[..]].shown,
            Some(vec![1]),
            "the effect stays the same, and tells"
        );
        bench.restart();
        assert_eq!(bench.own(), OWN);
    }

    #[test]
    fn takes_what_the_user_changed_meanwhile_for_their_own() {
        let mut bench = Bench::new("meanwhile");
        bench.stay(&off());
        bench.press(EFFECT, &[7]);
        bench.restart();
        assert_eq!(bench.own()[1], [7]);

        // With a plugin's colour, which nobody knows and which is not the user's.
        let mut bench = Bench::new("effect");
        play(&mut bench);
        bench.press(EFFECT, &[7]);
        bench.restart();
        assert_eq!(bench.own(), [OWN[0], &[7], OWN[2]]);
    }

    #[test]
    fn goes_value_by_value_when_all_are_known() {
        let mut bench = Bench::new("each");
        bench.stay(&plain(50));
        bench.press(BRIGHTNESS, &[77]);
        bench.restart();
        assert_eq!(bench.own(), [&[77][..], OWN[1], OWN[2]]);
    }

    #[test]
    fn believes_the_keyboard_after_a_power_cycle() {
        for moving in [false, true] {
            let mut bench = Bench::new("power");
            match moving {
                true => play(&mut bench),
                false => bench.stay(&off()),
            }
            bench.lose_power();
            bench.restart();
            assert!(bench.overrides.originals().is_empty());
            assert_eq!(bench.own(), OWN);
        }
    }

    #[test]
    fn writes_the_file_before_the_keyboard_and_seldom() {
        let mut bench = Bench::new("seldom");
        *bench.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE]);
        assert!(bench.apply(&plain(1)).is_err());
        assert_eq!(bench.notes.of(MODEL).len(), 3, "noted before it is set");
        assert!(bench.wrote());
        *bench.keyboard.silent.borrow_mut() = None;

        // How often it is written during five minutes of pictures.
        let mut writes = |picture: fn(u8) -> Vec<Setting>| {
            let mut writes = 0;
            for i in 0..9000 {
                bench.apply(&picture((i % 100) as u8)).unwrap();
                writes += usize::from(bench.wrote());
            }
            writes
        };
        let moving = writes(plain);
        assert!(moving <= 2, "{moving}");
        // A plugin that lets go of the keys and takes them again all the time.
        let blinking = writes(|i| if i % 2 == 0 { plain(i) } else { Vec::new() });
        assert!(blinking <= 24, "{blinking}");
    }

    #[test]
    fn forgets_a_value_only_once_it_is_back() {
        let mut bench = Bench::new("silent");
        bench.apply(&plain(50)).unwrap();
        *bench.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE, 3, 2]);
        assert!(bench.apply(&[]).is_err());
        assert!(!bench.overrides.originals().is_empty());
        bench.restart();
        *bench.keyboard.silent.borrow_mut() = None;
        assert_eq!(bench.own(), OWN);
    }

    #[test]
    fn a_restore_cut_short_goes_on_after_a_restart() {
        // Whichever of the three is reached last.
        for id in [1, 2, 4] {
            let mut bench = Bench::new("short");
            play(&mut bench);
            *bench.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE, 3, id]);
            assert!(bench.apply(&[]).is_err());
            bench.restart();
            *bench.keyboard.silent.borrow_mut() = None;
            assert_eq!(bench.own(), OWN, "without {id}");
        }
    }

    #[test]
    fn does_not_darken_a_keyboard_that_rounds_brightness() {
        let mut bench = Bench::new("rounds");
        bench.keyboard.rounds.set(true);
        for level in 0..=160 {
            bench.press(BRIGHTNESS, &[level]);
            for _ in 0..3 {
                bench.apply(&plain(3)).unwrap();
                assert_eq!(bench.own()[0], [level]);
            }
        }
        // Nor does it take the app's own value, told a little different, for the user's.
        for set in [60, 100, 159, 200] {
            bench.stay(&[Setting::new(BRIGHTNESS, [set])]);
            bench.restart();
            assert_eq!(bench.own()[0], [160], "{set}");
        }
    }

    #[test]
    fn keeps_edits_of_overridden_settings_for_later() {
        let mut bench = Bench::new("edits");
        assert!(!bench.edit(&[3, 1, 40]));
        bench.apply(&plain(50)).unwrap();
        let mut padded = [0; 31];
        padded[..4].copy_from_slice(&[3, 4, 70, 71]);
        assert!(bench.edit(&padded));
        assert!(!bench.edit(&[3, 3, 1]), "not overridden");
        assert_eq!(bench.keyboard.value(COLOR), [50, 255]);
        assert_eq!(bench.own()[2], [70, 71]);
    }

    #[test]
    fn puts_everything_back_after_the_lights_were_off() {
        // Whatever comes in between, and also when the user's own effect is "All Off".
        for own in [13, 0] {
            for between in [
                vec![],
                off(),
                plain(50),
                vec![Setting::new(BRIGHTNESS, [7])],
            ] {
                let mut bench = Bench::new("dark");
                bench.press(EFFECT, &[own]);
                for wanted in [plain(3), all_off(), between.clone(), all_off()] {
                    bench.apply(&wanted).unwrap();
                }
                bench.apply(&between).unwrap();
                assert_eq!(bench.own(), [OWN[0], &[own], OWN[2]], "{own}, {between:?}");
            }
        }
    }

    #[test]
    fn shows_all_of_a_profile_when_the_lights_go_on() {
        let mut bench = Bench::new("on");
        bench.apply(&off()).unwrap();
        // It cannot take the brightness yet, and is not asked to again and again.
        bench.apply(&all_off()).unwrap();
        bench.keyboard.sets.borrow_mut().clear();
        bench.apply(&all_off()).unwrap();
        assert!(bench.keyboard.sets.borrow().is_empty());

        bench
            .apply(&[Setting::new(BRIGHTNESS, [90]), Setting::new(EFFECT, [5])])
            .unwrap();
        assert_eq!(bench.keyboard.value(BRIGHTNESS), [90]);
        assert_eq!(bench.keyboard.value(COLOR), OWN[2]);
        bench.apply(&[Setting::new(EFFECT, [5])]).unwrap();
        assert_eq!(bench.keyboard.value(BRIGHTNESS), OWN[0]);
    }

    #[test]
    fn stays_dark_while_values_wait_for_the_lights() {
        let mut bench = Bench::new("waits");
        bench.apply(&all_off()).unwrap();
        bench.keyboard.sets.borrow_mut().clear();
        bench.apply(&off()).unwrap();
        assert!(bench.keyboard.sets.borrow().is_empty());
        assert_eq!(bench.own(), OWN);
    }

    #[test]
    fn puts_everything_back_when_the_user_has_turned_the_lights_off() {
        let mut bench = Bench::new("toggled");
        bench.apply(&plain(50)).unwrap();
        // With a key on the keyboard.
        bench.press(EFFECT, &[0]);
        assert_eq!(bench.own(), OWN);

        bench.stay(&[Setting::new(BRIGHTNESS, [90])]);
        bench.press(EFFECT, &[0]);
        assert_eq!(bench.own(), [OWN[0], &[0], OWN[2]]);
    }

    #[test]
    fn a_restore_out_of_the_dark_can_be_cut_short() {
        for own in [13, 0] {
            for id in [1, 2, 4] {
                let mut bench = Bench::new("dark-short");
                bench.press(EFFECT, &[own]);
                bench.apply(&plain(3)).unwrap();
                bench.stay(&all_off());
                *bench.keyboard.silent.borrow_mut() = Some(vec![SET_VALUE, 3, id]);
                let _ = bench.apply(&[]);
                // The cable comes out, and in again.
                let (originals, now) = (bench.overrides.originals(), bench.now);
                bench.notes.catch_up(MODEL, originals, now);
                bench.restart();
                *bench.keyboard.silent.borrow_mut() = None;
                assert_eq!(bench.own(), [OWN[0], &[own], OWN[2]], "{own}, without {id}");
            }
        }
    }

    #[test]
    fn keeps_edits_that_the_keyboard_would_ignore_in_the_dark() {
        let mut bench = Bench::new("dark-edit");
        bench.apply(&off()).unwrap();
        assert!(bench.edit(&[3, 1, 40]));
        assert!(
            !bench.edit(&[3, 3, 9]),
            "speed is taken in the dark as well"
        );
        bench.keyboard.sets.borrow_mut().clear();
        bench.apply(&off()).unwrap();
        assert!(bench.keyboard.sets.borrow().is_empty(), "no flash");
        assert_eq!(bench.own(), [&[40], OWN[1], OWN[2]]);
    }

    #[test]
    fn one_value_does_not_hold_up_the_others() {
        let bar = || Setting::new([76, 66], [1]);
        let mut bench = Bench::new("stuck");
        let value = vec![9];
        bench
            .keyboard
            .values
            .borrow_mut()
            .insert(bar().command, value);
        bench
            .apply(&[bar(), Setting::new(BRIGHTNESS, [90])])
            .unwrap();
        // Other firmware, which does not answer that.
        *bench.keyboard.silent.borrow_mut() = Some(vec![GET_VALUE, 76]);
        let error = bench.apply(&off()).unwrap_err().to_string();
        assert!(error.contains("did not answer"), "{error}");
        assert_eq!(bench.keyboard.value(EFFECT), [0]);
        assert_eq!(bench.keyboard.value(BRIGHTNESS), OWN[0]);

        // It is not asked for every picture, which would take too long, but the reason stays.
        let asked = bench.keyboard.asked(GET_VALUE);
        assert!(bench.apply(&off()).is_err());
        assert_eq!(bench.keyboard.asked(GET_VALUE), asked);

        // Or which no longer has it.
        *bench.keyboard.silent.borrow_mut() = None;
        bench.keyboard.values.borrow_mut().remove(&bar().command);
        bench.now += RETRY;
        assert_eq!(bench.own(), OWN);
    }

    #[test]
    fn keeps_models_apart() {
        let mut bench = Bench::new("models");
        bench.apply(&off()).unwrap();
        let other = Model {
            product_id: 1,
            ..MODEL
        };
        bench.overrides = Overrides::resume(&bench.keyboard, other, LIGHT, &bench.notes).unwrap();
        assert!(bench.overrides.originals().is_empty());
        bench.press(EFFECT, &[5]);
        bench.apply(&off()).unwrap();
        assert_eq!(bench.notes.of(MODEL)[&EFFECT[..]].own, [13]);
        assert_eq!(bench.notes.of(other)[&EFFECT[..]].own, [5]);
    }
}
