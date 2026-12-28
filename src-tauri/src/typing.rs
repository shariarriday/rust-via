//! Typing statistics: how often each key was pressed, and which keys fire twice
//! for one press, as worn switches do. Only counts are kept, never what was typed
//! or when, and only while the user wants them.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::engine::Engine;
use crate::keys::Key;
use crate::{lock, store};

/// Nobody presses a key again this soon after letting go of it.
const CHATTER: Duration = Duration::from_millis(25);
/// How long a key that presses a button may come before what the button does.
const JUST_BEFORE: Duration = Duration::from_secs(1);
/// Rare enough for a disk, and little is lost when the computer crashes.
const SAVE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Counts {
    pub enabled: bool,
    /// When counting began, in seconds since 1970.
    pub since: u64,
    /// Presses by the key's QMK keycode.
    pub presses: BTreeMap<u8, u64>,
    /// How many of them came too soon after the last.
    pub chatter: BTreeMap<u8, u64>,
    /// Keeps those second presses from the apps, whether or not they are counted.
    pub fix: bool,
}

/// Counts key presses while it is on. Part of the engine, which sees every key.
#[derive(Debug, Default)]
pub struct Typing {
    counts: Counts,
    let_go: HashMap<Key, Instant>,
    /// When any key last went down.
    last: Option<Instant>,
}

impl Typing {
    /// Whether a key went down since the user asked, or just before: Space or Enter may be
    /// what pressed the button. Tells that keys arrive at all.
    pub fn has_come_since(&self, asked: Instant) -> bool {
        self.last.is_some_and(|last| last + JUST_BEFORE >= asked)
    }

    pub fn is_on(&self) -> bool {
        self.counts.enabled
    }

    pub fn fixes(&self) -> bool {
        self.counts.fix
    }

    #[cfg(test)]
    pub fn start_counting(&mut self) {
        self.counts.enabled = true;
    }

    #[cfg(test)]
    pub fn pressed(&self, key: Key) -> u64 {
        self.counts.presses.get(&key.0).copied().unwrap_or_default()
    }

    /// Notes a key going down or up. Repeats of a held key are not presses. Says
    /// whether it is a second press that nobody made, and should go nowhere.
    pub fn note(&mut self, key: Key, down: bool, now: Instant) -> bool {
        if down {
            self.last = Some(now);
        }
        let Counts { enabled, fix, .. } = self.counts;
        if !enabled && !fix {
            return false;
        }
        if !down {
            self.let_go.insert(key, now);
            return false;
        }
        let before = self.let_go.get(&key);
        let twice = before.is_some_and(|&at| now.saturating_duration_since(at) < CHATTER);
        if enabled {
            *self.counts.presses.entry(key.0).or_default() += 1;
            if twice {
                *self.counts.chatter.entry(key.0).or_default() += 1;
            }
        }
        twice && fix
    }
}

/// Keeps the counts in a file, and changes them for the user.
pub struct TypingStats {
    path: PathBuf,
    engine: Arc<Mutex<Engine>>,
    saved: Mutex<Counts>,
}

impl TypingStats {
    pub fn start(path: PathBuf, engine: Arc<Mutex<Engine>>) -> Arc<Self> {
        let (counts, _) = store::load_or_default::<Counts>(&path);
        lock(&engine).typing.counts = counts.clone();
        let this = Arc::new(Self {
            path,
            engine,
            saved: Mutex::new(counts),
        });
        let saver = this.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(SAVE);
                if let Err(error) = saver.save() {
                    eprintln!("could not save the typing statistics: {error:#}");
                }
            }
        });
        this
    }

    pub fn counts(&self) -> Counts {
        lock(&self.engine).typing.counts.clone()
    }

    /// Starts or stops counting. What was counted stays.
    pub fn enable(&self, enabled: bool) -> Result<()> {
        {
            let typing = &mut lock(&self.engine).typing;
            typing.counts.enabled = enabled;
            typing.let_go.clear();
            if typing.counts.since == 0 {
                typing.counts.since = now();
            }
        }
        self.save()
    }

    /// Keeps second presses from the apps, or lets them through again.
    pub fn fix(&self, fix: bool) -> Result<()> {
        {
            let typing = &mut lock(&self.engine).typing;
            typing.counts.fix = fix;
            typing.let_go.clear();
        }
        self.save()
    }

    /// Forgets every count.
    pub fn clear(&self) -> Result<()> {
        {
            let counts = &mut lock(&self.engine).typing.counts;
            *counts = Counts {
                enabled: counts.enabled,
                fix: counts.fix,
                since: now(),
                ..Counts::default()
            };
        }
        self.save()
    }

    /// Writes the counts, if there are new ones.
    pub fn save(&self) -> Result<()> {
        let mut saved = lock(&self.saved);
        let counts = self.counts();
        if *saved != counts {
            store::save(&self.path, &counts)?;
            *saved = counts;
        }
        Ok(())
    }
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_presses_and_keys_that_fire_twice() {
        let mut engine = Engine::default();
        let (key, start) = (Key::parse("A").unwrap(), Instant::now());
        let press = |engine: &mut Engine, down, ms| {
            engine.on_key(key, down, start + Duration::from_millis(ms));
        };
        assert!(!engine.typing.has_come_since(start));
        press(&mut engine, true, 0);
        press(&mut engine, false, 50);
        assert_eq!(engine.typing.counts, Counts::default(), "off");
        let came = |ms| (engine.typing).has_come_since(start + Duration::from_millis(ms));
        assert!(came(0) && came(1000), "it may have pressed the button");
        assert!(!came(1001));

        engine.typing.counts.enabled = true;
        for (down, ms) in [
            (true, 100),
            // Held: the system repeats it.
            (true, 600),
            (true, 630),
            (false, 650),
            // A worn switch bounces.
            (true, 660),
            (false, 700),
            // As fast as anybody types.
            (true, 760),
        ] {
            press(&mut engine, down, ms);
        }
        let counts = &engine.typing.counts;
        assert_eq!(counts.presses, BTreeMap::from([(key.0, 3)]));
        assert_eq!(counts.chatter, BTreeMap::from([(key.0, 1)]));
    }

    #[test]
    fn keeps_second_presses_from_the_apps() {
        let mut engine = Engine::default();
        let (key, start) = (Key::parse("A").unwrap(), Instant::now());
        engine.typing.counts.fix = true;
        assert!(engine.wants_keys().is_some());
        let mut press = |down, ms| engine.on_key(key, down, start + Duration::from_millis(ms));
        assert_eq!((press(true, 0), press(false, 50)), (None, None));
        let nothing = Some(Vec::new());
        assert_eq!(press(true, 60), nothing);
        assert_eq!(press(true, 600), nothing, "repeats");
        assert_eq!(press(false, 640), nothing);
        assert_eq!((press(true, 700), press(false, 750)), (None, None));
        assert!(engine.typing.counts.presses.is_empty(), "not counted");
    }

    #[test]
    fn keeps_counts_until_the_user_forgets_them() {
        let path =
            std::env::temp_dir().join(format!("rust-via-typing-{}.json", std::process::id()));
        let start = || TypingStats::start(path.clone(), Arc::default());
        let stats = start();
        assert!(!stats.counts().enabled, "off until asked for");
        stats.enable(true).unwrap();
        stats.fix(true).unwrap();
        lock(&stats.engine).on_key(Key(4), true, Instant::now());
        stats.save().unwrap();

        let again = start();
        assert_eq!(again.counts().presses, BTreeMap::from([(4, 1)]));
        assert!(again.counts().since > 0);
        again.clear().unwrap();
        assert!(start().counts().presses.is_empty());
        assert!(start().counts().enabled && start().counts().fix);
        std::fs::remove_file(path).unwrap();
    }
}
