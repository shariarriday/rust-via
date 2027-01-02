//! Shows what the keys of a layer do, while the key of that layer is held.
//!
//! A keyboard does not say which layer is on. This asks it which switches are
//! down and works the layer out as the firmware does. Only the number of the
//! layer leaves this file: which keys are down is looked at and forgotten, and
//! never kept, logged or sent anywhere.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::device::keymap::{self, Matrix};
use crate::device::{Connection, Model, Via};
use crate::overlay::Layer;
use crate::{lock, store};

/// Often enough that nobody waits for the layer to go away again.
const LOOK: Duration = Duration::from_millis(40);
/// How often to see whether there is something to look at.
const IDLE: Duration = Duration::from_millis(500);
/// Other programs, such as VIA itself, may move keys meanwhile.
const REREAD: Duration = Duration::from_secs(60);
/// How often a keyboard may fail to answer in a row before it gets a rest.
const TRIES: u8 = 3;
/// It may sleep for a while, or belong to a computer that did.
const REST: Duration = Duration::from_secs(5);
/// QMK keeps the layers that are on in the bits of a `u32`.
const MAX_LAYERS: usize = 32;
/// The key of a lower layer shows through.
const TRANSPARENT: u16 = 0x0001;
/// Since this VIA protocol, keycodes are those of QMK 0.19.
const NEW_KEYCODES: u16 = 12;

/// Whether and how one model of keyboard shows its layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(flatten)]
    pub model: Model,
    /// The size of its switch matrix, which only its VIA definition tells.
    pub rows: u8,
    pub cols: u8,
    pub enabled: bool,
    /// Milliseconds to hold a layer key before its layer shows.
    pub delay: u16,
    /// The layer that is typed on while no layer key is held.
    pub base: u8,
}

impl Settings {
    fn check(&self) -> Result<()> {
        ensure!(
            (1..=64).contains(&self.rows) && (1..=32).contains(&self.cols),
            "the size of this keyboard's switch matrix cannot be right"
        );
        ensure!(self.delay <= 2000, "the wait must be 0 to 2000 ms");
        ensure!(
            usize::from(self.base) < MAX_LAYERS,
            "the base layer must be 0 to {}",
            MAX_LAYERS - 1
        );
        Ok(())
    }

    fn matrix(&self) -> Matrix {
        Matrix {
            rows: self.rows.into(),
            cols: self.cols.into(),
        }
    }
}

/// For the UI: the settings of the connected keyboard, and why it shows nothing.
#[derive(Debug, Default, Serialize)]
pub struct Status {
    pub settings: Option<Settings>,
    pub problem: Option<String>,
}

pub struct Layers {
    path: PathBuf,
    saved: Mutex<Vec<Settings>>,
    /// Wakes whoever waits for it to be turned on.
    configured: Condvar,
    /// The settings or the keymap changed: read everything again.
    changed: AtomicBool,
    problem: Mutex<Option<(Model, String)>>,
}

impl Layers {
    /// Starts looking at `keyboard`, except while this app is `resting` because its
    /// own window is in front. `show` puts a layer on the screen, or takes it off.
    pub fn start(
        path: PathBuf,
        keyboard: Arc<Connection>,
        resting: impl Fn() -> bool + Send + 'static,
        show: impl Fn(Option<Layer>) -> Result<()> + Send + 'static,
    ) -> Arc<Self> {
        let this = Arc::new(Self::load(path));
        let watcher = this.clone();
        thread::spawn(move || watcher.watch(&keyboard, resting, show));
        this
    }

    fn load(path: PathBuf) -> Self {
        let (mut saved, _) = store::load_or_default::<Vec<Settings>>(&path);
        saved.retain(|settings| settings.check().is_ok());
        Self {
            path,
            saved: Mutex::new(saved),
            configured: Condvar::new(),
            changed: AtomicBool::default(),
            problem: Mutex::default(),
        }
    }

    pub fn status(&self, model: Option<Model>) -> Status {
        let problem = lock(&self.problem).clone();
        Status {
            settings: model.and_then(|model| self.settings(model)),
            problem: problem
                .filter(|(of, _)| Some(*of) == model)
                .map(|(_, reason)| reason),
        }
    }

    /// Checks and saves the settings of one model.
    pub fn configure(&self, settings: Settings) -> Result<()> {
        settings.check()?;
        let mut saved = lock(&self.saved);
        let mut next = saved.clone();
        next.retain(|other| other.model != settings.model);
        next.push(settings);
        store::save(&self.path, &next)?;
        *saved = next;
        self.keymap_changed();
        self.configured.notify_all();
        Ok(())
    }

    /// Call after the keymap was changed.
    pub fn keymap_changed(&self) {
        self.changed.store(true, Ordering::Release);
    }

    fn settings(&self, model: Model) -> Option<Settings> {
        let saved = lock(&self.saved);
        saved
            .iter()
            .find(|settings| settings.model == model)
            .cloned()
    }

    /// What to look at: nothing while it is off, and while this app's own window is in
    /// front.
    fn active(&self, model: Option<Model>, resting: bool) -> Option<Settings> {
        let settings = self.settings(model?)?;
        (settings.enabled && !resting).then_some(settings)
    }

    fn watch(
        &self,
        keyboard: &Connection,
        resting: impl Fn() -> bool,
        show: impl Fn(Option<Layer>) -> Result<()>,
    ) {
        let mut watcher = Watcher::default();
        let mut shown = None;
        loop {
            // What is on the screen has to go first.
            if shown.is_none() {
                self.wait_until_on();
            }
            if self.changed.swap(false, Ordering::Acquire) {
                watcher = Watcher::default();
                *lock(&self.problem) = None;
            }
            let model = keyboard.info().map(|info| info.model());
            let settings = self.active(model, resting());
            let held = settings
                .as_ref()
                .and_then(|settings| self.look(&mut watcher, keyboard, settings));
            let next = watcher.settle(held, &settings, Instant::now());
            if next != shown {
                shown.clone_from(&next);
                if let Err(error) = show(next) {
                    eprintln!("could not show the layer: {error:#}");
                }
            }
            let looking = settings.is_some() && !watcher.rests();
            thread::sleep(if looking { LOOK } else { IDLE });
        }
    }

    /// There is nothing to look for while it is off for every keyboard. Turning it off is
    /// a change, too, which takes back what went wrong.
    fn wait_until_on(&self) {
        let is_off = |saved: &mut Vec<Settings>| {
            !self.changed.load(Ordering::Acquire) && !saved.iter().any(|one| one.enabled)
        };
        drop(self.configured.wait_while(lock(&self.saved), is_off));
    }

    fn look(
        &self,
        watcher: &mut Watcher,
        keyboard: &Connection,
        settings: &Settings,
    ) -> Option<Layer> {
        let looked = keyboard
            .with(|via, info, opened| match info.model() == settings.model {
                true => watcher.look(via, opened, settings, Instant::now()),
                // Another one took its place just now.
                false => Ok(None),
            })
            .map(Option::flatten);
        match looked {
            // The reason stays.
            Ok(_) if watcher.rests() => None,
            Ok(held) => {
                *lock(&self.problem) = None;
                held
            }
            Err(error) => {
                if watcher.rests() {
                    *lock(&self.problem) = Some((settings.model, format!("{error:#}")));
                }
                None
            }
        }
    }
}

/// What is known about the connected keyboard.
#[derive(Default)]
struct Watcher {
    /// When it was connected, which tells connections apart.
    opened: Option<Instant>,
    keys: Option<Keys>,
    /// How often in a row it did not answer, and when that was last.
    failures: u8,
    failed: Option<Instant>,
    /// Since when some layer is held.
    since: Option<Instant>,
}

struct Keys {
    read_at: Instant,
    /// The VIA protocol, which decides what keycodes mean.
    version: u16,
    layers: Vec<Vec<u16>>,
}

impl Watcher {
    /// Which layer is held at this moment. A keyboard that keeps failing is asked less.
    fn look(
        &mut self,
        via: &dyn Via,
        opened: Instant,
        settings: &Settings,
        now: Instant,
    ) -> Result<Option<Layer>> {
        if self.opened != Some(opened) {
            *self = Self {
                opened: Some(opened),
                ..Self::default()
            };
        }
        let recent = |at| now.saturating_duration_since(at) < REST;
        if self.rests() && self.failed.is_some_and(recent) {
            return Ok(None);
        }
        let held = self.held(via, settings, now);
        (self.failures, self.failed) = match held {
            Ok(_) => (0, None),
            Err(_) => (self.failures.saturating_add(1), Some(now)),
        };
        held
    }

    fn rests(&self) -> bool {
        self.failures >= TRIES
    }

    fn held(&mut self, via: &dyn Via, settings: &Settings, now: Instant) -> Result<Option<Layer>> {
        let fresh = |keys: &Keys| now.saturating_duration_since(keys.read_at) < REREAD;
        if !self.keys.as_ref().is_some_and(fresh) {
            self.keys = Some(Keys::read(via, settings, now)?);
        }
        let keys = self.keys.as_ref().expect("read above");
        let down = keymap::keys_down(via, keys.version, settings.matrix())?
            .context("This keyboard's firmware does not tell which keys are down.")?;
        Ok(held_layer(&down, &keys.layers, keys.version, settings.base))
    }

    /// The layer to show. It has to be held for a while first, so that typing with
    /// it does not flash; going from one layer to another needs no new wait.
    fn settle(
        &mut self,
        held: Option<Layer>,
        settings: &Option<Settings>,
        now: Instant,
    ) -> Option<Layer> {
        let (Some(layer), Some(settings)) = (held, settings) else {
            self.since = None;
            return None;
        };
        let since = *self.since.get_or_insert(now);
        let delay = Duration::from_millis(settings.delay.into());
        (now.saturating_duration_since(since) >= delay).then_some(layer)
    }
}

impl Keys {
    fn read(via: &dyn Via, settings: &Settings, now: Instant) -> Result<Self> {
        let count = keymap::layer_count(via)?.min(MAX_LAYERS);
        ensure!(
            usize::from(settings.base) < count,
            "This keyboard has no layer {}. Choose another base layer.",
            settings.base
        );
        let Matrix { rows, cols } = settings.matrix();
        let codes = keymap::keycodes(via, count * rows * cols)?;
        Ok(Self {
            read_at: now,
            version: keymap::protocol_version(via)?,
            layers: codes.chunks(rows * cols).map(<[u16]>::to_vec).collect(),
        })
    }
}

/// The layer that is on because its key is held, given the places of the keys that
/// are down and the keycodes of each layer; `None` while it is the `base` layer.
/// Layers that were toggled cannot be known, nor which key was pressed first.
fn held_layer(down: &[usize], layers: &[Vec<u16>], version: u16, base: u8) -> Option<Layer> {
    // The topmost layer that is on and has something there decides, as in QMK.
    let code = |on: u32, place: usize| {
        let mut above = (0..layers.len()).rev().filter(|layer| on >> layer & 1 == 1);
        let codes = above.find_map(|layer| {
            let code = *layers[layer].get(place)?;
            (code != TRANSPARENT).then_some(code)
        });
        codes.or_else(|| layers.first()?.get(place).copied())
    };
    let leads_to = |on: u32, place: usize| {
        let layer = momentary(code(on, place)?, version)?;
        (usize::from(layer) < layers.len()).then_some(layer)
    };
    let mut on = 1u32 << base;
    let mut keys = down.to_vec();
    // One key may be on the layer that another one turns on. Each counts once, so
    // a key keeps its layer on even when that layer has something else there.
    while let Some((at, layer)) = (0..keys.len()).find_map(|at| Some((at, leads_to(on, keys[at])?)))
    {
        on |= 1 << layer;
        keys.remove(at);
    }
    // The firmware ends at the first layer, whether it is on or not.
    let mut on = (0..layers.len() as u8)
        .rev()
        .filter(|layer| *layer == 0 || on >> layer & 1 == 1);
    let layer = on.next().filter(|top| *top != base)?;
    Some(Layer {
        layer,
        below: on.collect(),
    })
}

/// The layer that a keycode turns on while its key is held: `LT`, `LM`, `MO` and
/// `TT`, in both generations of keycodes. See src/lib/keycodes/scheme.ts.
fn momentary(code: u16, version: u16) -> Option<u8> {
    let layer = match (version >= NEW_KEYCODES, code) {
        (_, 0x4000..=0x4FFF) => code >> 8 & 0x0F,
        (true, 0x5000..=0x51FF) => code >> 5 & 0x0F,
        (true, 0x5220..=0x523F | 0x52C0..=0x52DF) => code & 0x1F,
        (false, 0x5900..=0x59FF) => code >> 4 & 0x0F,
        (false, 0x5100..=0x51FF | 0x5800..=0x58FF) => code & 0xFF,
        _ => return None,
    };
    Some(layer as u8)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::device::fake::{FakeKeyboard, FakeKeys};
    use crate::device::keymap::{GET_KEYBOARD_VALUE, GET_KEYMAP};

    const COLS: usize = 5;
    const MODEL: Model = Model {
        vendor_id: 0x342D,
        product_id: 0xE51A,
    };

    fn settings() -> Settings {
        Settings {
            model: MODEL,
            rows: 1,
            cols: COLS as u8,
            enabled: true,
            delay: 250,
            base: 0,
        }
    }

    fn shown(layer: u8, below: &[u8]) -> Layer {
        Layer {
            layer,
            below: below.to_vec(),
        }
    }

    /// One row of keys on five layers, like a NUT65: Windows and Mac with an Fn layer
    /// each, and one more behind both of those.
    fn layers() -> Vec<Vec<u16>> {
        const NONE: u16 = TRANSPARENT;
        vec![
            vec![0x04, 0x05, 0x4229, 0x5221, 0x06],
            vec![NONE, 0x5224, 0x3A, NONE, NONE],
            vec![0x04, 0x05, 0x06, 0x5223, 0x07],
            vec![NONE, 0x5224, 0x3A, 0x3B, NONE],
            vec![NONE; COLS],
        ]
    }

    #[test]
    fn finds_the_layer_whose_key_is_held() {
        let held = |down: &[usize], base| {
            held_layer(down, &layers(), 12, base).map(|held| (held.layer, held.below))
        };
        assert_eq!(held(&[], 0), None);
        assert_eq!(held(&[0, 1, 4], 0), None, "ordinary keys");
        assert_eq!(held(&[3], 0), Some((1, vec![0])));
        assert_eq!(held(&[0, 3], 0), Some((1, vec![0])), "with another key");
        // A key on the first layer that is held leads to one more, in any order.
        assert_eq!(held(&[1, 3], 0), Some((4, vec![1, 0])));
        // The same keys on the Mac layers, where the layer has a key in that place.
        assert_eq!(held(&[3], 2), Some((3, vec![2, 0])));
        assert_eq!(held(&[1, 3], 2), Some((4, vec![3, 2, 0])));
        assert_eq!(held(&[2], 0), Some((2, vec![0])), "layer-tap");
        // A layer below the one typed on changes nothing.
        assert_eq!(held_layer(&[0], &[vec![4], vec![0x5220]], 12, 1), None);
        // Nor does one that this keyboard does not have, or a place it does not have.
        assert_eq!(held_layer(&[0, 9], &[vec![0x5229]], 12, 0), None);
    }

    #[test]
    fn falls_through_to_what_lies_below() {
        // An empty Mac layer uses the first one, as the firmware does.
        let layers = [vec![0x5223], vec![4], vec![TRANSPARENT], vec![TRANSPARENT]];
        assert_eq!(held_layer(&[0], &layers, 12, 2), Some(shown(3, &[2, 0])));
    }

    #[test]
    fn reads_both_generations_of_keycodes() {
        let new = |code| momentary(code, 12);
        assert_eq!(new(0x4329), Some(3), "LT(3,KC_ESC)");
        assert_eq!(new(0x5042), Some(2), "LM(2,MOD_LSFT)");
        assert_eq!(new(0x5221), Some(1), "MO(1)");
        assert_eq!(new(0x52C4), Some(4), "TT(4)");
        let old = |code| momentary(code, 11);
        assert_eq!(old(0x4329), Some(3), "LT(3,KC_ESC)");
        assert_eq!(old(0x5922), Some(2), "LM(2,MOD_LSFT)");
        assert_eq!(old(0x5101), Some(1), "MO(1)");
        assert_eq!(old(0x5804), Some(4), "TT(4)");
        // Those that stay on after the key is let go: TO, DF, TG and OSL.
        for code in [0x5201, 0x5241, 0x5261, 0x5281, 0x04, 0x0129, 0x2204] {
            assert_eq!(new(code), None, "{code:#06x}");
        }
        for code in [0x5011, 0x5201, 0x5301, 0x5401, 0x04, 0x0129, 0x6204] {
            assert_eq!(old(code), None, "{code:#06x}");
        }
    }

    fn keyboard() -> FakeKeyboard {
        FakeKeyboard::with_keys(FakeKeys {
            version: 12,
            cols: COLS,
            keymap: layers(),
            down: vec![3],
            ..FakeKeys::default()
        })
    }

    #[test]
    fn reads_the_keymap_only_when_it_may_have_changed() {
        let (keyboard, opened) = (keyboard(), Instant::now());
        let mut watcher = Watcher::default();
        let mut look = |opened, after: u64| {
            let now = opened + Duration::from_secs(after);
            watcher.look(&keyboard, opened, &settings(), now).unwrap()
        };
        for after in 0..10 {
            assert_eq!(look(opened, after), Some(shown(1, &[0])));
        }
        let once = keyboard.asked(GET_KEYMAP);
        assert_eq!(once, 2, "50 bytes");
        assert_eq!(keyboard.asked(GET_KEYBOARD_VALUE), 10);
        look(opened, 61);
        assert_eq!(keyboard.asked(GET_KEYMAP), 2 * once, "old");
        look(opened + Duration::from_secs(1), 61);
        assert_eq!(keyboard.asked(GET_KEYMAP), 3 * once, "connected again");
    }

    #[test]
    fn asks_less_when_it_gets_no_answer() {
        let (keyboard, opened) = (keyboard(), Instant::now());
        keyboard.keys.borrow_mut().secret = true;
        let mut watcher = Watcher::default();
        let mut look = |opened, now| watcher.look(&keyboard, opened, &settings(), now);
        for _ in 0..TRIES {
            let error = look(opened, opened).unwrap_err().to_string();
            assert!(error.contains("does not tell which keys are down"));
        }
        assert_eq!(look(opened, opened).unwrap(), None);
        assert_eq!(keyboard.asked(GET_KEYBOARD_VALUE), usize::from(TRIES));
        // Once more, then it rests again.
        let later = opened + REST;
        assert!(look(opened, later).is_err());
        assert_eq!(look(opened, later + LOOK).unwrap(), None);
        // Plugged in again, perhaps with other firmware.
        assert!(look(later, later).is_err());
        // It was only asleep.
        keyboard.keys.borrow_mut().secret = false;
        let awake = look(later, later + LOOK).unwrap();
        assert_eq!(awake, Some(shown(1, &[0])));
    }

    #[test]
    fn says_when_the_base_layer_does_not_exist() {
        let settings = Settings {
            base: 5,
            ..settings()
        };
        let now = Instant::now();
        let looked = Watcher::default().look(&keyboard(), now, &settings, now);
        let error = looked.unwrap_err().to_string();
        assert_eq!(
            error,
            "This keyboard has no layer 5. Choose another base layer."
        );
    }

    #[test]
    fn shows_a_layer_once_its_key_is_held_for_a_while() {
        let (start, settings) = (Instant::now(), Some(settings()));
        let mut watcher = Watcher::default();
        let mut settle = |held: Option<u8>, ms| {
            let now = start + Duration::from_millis(ms);
            let held = held.map(|layer| shown(layer, &[0]));
            let settled = watcher.settle(held, &settings, now);
            settled.map(|settled| settled.layer)
        };
        assert_eq!(settle(Some(1), 0), None);
        assert_eq!(settle(Some(1), 240), None);
        assert_eq!(settle(None, 245), None, "let go in time");
        assert_eq!(settle(Some(1), 300), None);
        assert_eq!(settle(Some(1), 560), Some(1));
        assert_eq!(settle(Some(4), 600), Some(4), "at once");
        assert_eq!(settle(None, 640), None);
        let held = Some(shown(1, &[0]));
        assert_eq!(watcher.settle(held, &None, start), None, "turned off");
    }

    #[test]
    fn keeps_settings_for_each_keyboard() {
        let name = format!("rust-via-layers-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let layers = Layers::load(path.clone());
        assert_eq!(layers.settings(MODEL), None, "off to begin with");
        let other = Settings {
            model: Model {
                product_id: 1,
                ..MODEL
            },
            base: 2,
            ..settings()
        };
        for settings in [settings(), other.clone(), settings()] {
            layers.configure(settings).unwrap();
        }
        let refused = |change: fn(&mut Settings)| {
            let mut wrong = settings();
            change(&mut wrong);
            layers.configure(wrong).unwrap_err().to_string()
        };
        assert_eq!(refused(|s| s.delay = 2001), "the wait must be 0 to 2000 ms");
        assert_eq!(refused(|s| s.base = 32), "the base layer must be 0 to 31");
        assert!(refused(|s| s.cols = 0).contains("switch matrix"));

        let again = Layers::load(path.clone());
        assert_eq!(*lock(&again.saved), [other.clone(), settings()]);
        assert_eq!(again.status(Some(other.model)).settings, Some(other));
        assert!(again.status(None).settings.is_none());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"vendorId\": 13357"), "{text}");

        // One that was changed by hand and makes no sense is as good as none.
        std::fs::write(&path, text.replace("\"cols\": 5", "\"cols\": 200")).unwrap();
        assert!(lock(&Layers::load(path.clone()).saved).is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn looks_only_while_it_is_on_and_another_window_is_in_front() {
        let layers = Layers::load(PathBuf::new());
        assert_eq!(layers.active(Some(MODEL), false), None, "never turned on");
        lock(&layers.saved).push(settings());
        assert_eq!(layers.active(Some(MODEL), false), Some(settings()));
        assert_eq!(layers.active(Some(MODEL), true), None);
        assert_eq!(layers.active(None, false), None, "no keyboard");
        lock(&layers.saved)[0].enabled = false;
        assert_eq!(layers.active(Some(MODEL), false), None);
    }

    #[test]
    fn sleeps_while_it_is_off() {
        let name = format!("rust-via-layers-asleep-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let looks = Arc::new(AtomicUsize::new(0));
        let looked = looks.clone();
        let resting = move || {
            looked.fetch_add(1, Ordering::Relaxed);
            true
        };
        let layers = Layers::start(path.clone(), Arc::default(), resting, |_| Ok(()));
        let count = || looks.load(Ordering::Relaxed);
        let moment = Duration::from_millis(100);
        for round in 0..2 {
            // Turning it off is looked at once more.
            thread::sleep(IDLE + moment);
            let before = count();
            thread::sleep(IDLE + moment);
            assert_eq!(count(), before, "round {round}");
            layers.configure(settings()).unwrap();
            let begun = Instant::now();
            while count() == before {
                assert!(begun.elapsed() < Duration::from_secs(5), "it never looks");
                thread::sleep(Duration::from_millis(5));
            }
            let off = Settings {
                enabled: false,
                ..settings()
            };
            layers.configure(off).unwrap();
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tells_a_problem_only_about_its_own_keyboard() {
        let layers = Layers::load(PathBuf::new());
        *lock(&layers.problem) = Some((MODEL, "no".into()));
        assert_eq!(layers.status(Some(MODEL)).problem, Some("no".into()));
        let other = Model {
            product_id: 1,
            ..MODEL
        };
        assert_eq!(layers.status(Some(other)).problem, None);
    }
}
