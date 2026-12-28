//! Restore points: dated copies of the whole setup, to go back to after a mistake.
//!
//! Each is a backup file as the UI writes it, named after when and why it was made, such
//! as `1798371000000-daily.json`. The UI only ever sees the number, so nothing it asks
//! for can be outside the folder.

use std::cmp::Reverse;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{lock, store};

/// How many copies are kept.
const KEEP: usize = 20;

/// Why a copy was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    Daily,
    KeymapReset,
    FactoryReset,
    Restore,
}

impl Cause {
    const ALL: [Self; 4] = [
        Self::Daily,
        Self::KeymapReset,
        Self::FactoryReset,
        Self::Restore,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::KeymapReset => "keymap-reset",
            Self::FactoryReset => "factory-reset",
            Self::Restore => "restore",
        }
    }
}

/// A copy, for the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Point {
    /// When it was made, in milliseconds since 1970. Tells copies apart, too.
    id: u64,
    cause: Cause,
    /// The keyboard in it; `None` when it holds only what is on this computer.
    keyboard: Option<String>,
}

/// A copy, as its file name tells it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    id: u64,
    cause: Cause,
}

impl Entry {
    fn file_name(self) -> String {
        format!("{}-{}.json", self.id, self.cause.word())
    }

    /// `None` for any name that is not exactly one of ours.
    fn parse(name: &str) -> Option<Self> {
        let (id, cause) = name.strip_suffix(".json")?.split_once('-')?;
        let entry = Self {
            id: id.parse().ok()?,
            cause: Cause::ALL.into_iter().find(|known| known.word() == cause)?,
        };
        (entry.file_name() == name).then_some(entry)
    }
}

pub struct History {
    dir: PathBuf,
    /// Held while a copy is added, so two cannot get the same place.
    adding: Mutex<()>,
}

impl History {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            adding: Mutex::default(),
        }
    }

    /// Keeps a copy, unless the last one holds everything in it already. The oldest ones
    /// go, but not those to `spare`, which are about to be restored, or may be.
    pub fn keep(&self, cause: Cause, setup: &Value, spare: &[u64]) -> Result<()> {
        ensure!(setup.is_object(), "this is not a copy of a setup");
        let _adding = lock(&self.adding);
        let entries = self.entries()?;
        let last = entries.first().copied();
        if last.is_some_and(|last| self.load(last).is_ok_and(|last| holds(&last, setup))) {
            return Ok(());
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let entry = Entry {
            // After the last one even when the clock was set back, so the order stays right.
            id: last.map_or(now, |last| now.max(last.id.saturating_add(1))),
            cause,
        };
        store::save(&self.path(entry), setup)?;
        let old = entries.into_iter().skip(KEEP - 1);
        for old in old.filter(|old| !spare.contains(&old.id)) {
            // One that cannot be removed now is tried again with the next copy.
            let _ = fs::remove_file(self.path(old));
        }
        Ok(())
    }

    /// The copies, the latest first. Files that cannot be read are left out.
    pub fn list(&self) -> Result<Vec<Point>> {
        let point = |entry: Entry| {
            let setup = self.load(entry).ok()?;
            // Only a copy with a keyboard in it has layers.
            let keyboard = setup.get("layers").and(setup["name"].as_str());
            Some(Point {
                id: entry.id,
                cause: entry.cause,
                keyboard: keyboard.map(str::to_owned),
            })
        };
        Ok(self.entries()?.into_iter().filter_map(point).collect())
    }

    /// What a copy holds.
    pub fn read(&self, id: u64) -> Result<Value> {
        let entry = self.entries()?.into_iter().find(|entry| entry.id == id);
        self.load(entry.context("this restore point is no longer there")?)
    }

    /// The copies in the folder, the latest first. Anything else in it is left alone.
    fn entries(&self) -> Result<Vec<Entry>> {
        let files = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            files => files.with_context(|| format!("could not read {}", self.dir.display()))?,
        };
        let mut found: Vec<Entry> = files
            .flatten()
            // Not a link, which could lead out of the folder.
            .filter(|file| file.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|file| Entry::parse(file.file_name().to_str()?))
            .collect();
        found.sort_by_key(|entry| Reverse(entry.id));
        Ok(found)
    }

    fn load(&self, entry: Entry) -> Result<Value> {
        let setup: Option<Value> = store::load(&self.path(entry))?;
        setup.context("this restore point is no longer there")
    }

    fn path(&self, entry: Entry) -> PathBuf {
        self.dir.join(entry.file_name())
    }
}

/// Whether `last` holds all of `setup`. A copy made without the keyboard adds nothing to
/// one made with it when this computer's part is the same.
fn holds(last: &Value, setup: &Value) -> bool {
    let mut parts = setup.as_object().into_iter().flatten();
    parts.all(|(name, part)| last.get(name) == Some(part))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A history in a folder of its own, removed afterwards.
    struct Temporary(History);

    impl Temporary {
        fn new(name: &str) -> Self {
            let dir = format!("rust-via-history-{name}-{}", std::process::id());
            Self(History::new(std::env::temp_dir().join(dir)))
        }

        fn ids(&self) -> Vec<u64> {
            self.0.list().unwrap().iter().map(|p| p.id).collect()
        }
    }

    impl std::ops::Deref for Temporary {
        type Target = History;

        fn deref(&self) -> &History {
            &self.0
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0.dir);
        }
    }

    #[test]
    fn keeps_copies_and_gives_them_back() {
        let history = Temporary::new("keeps");
        assert_eq!(history.list().unwrap(), []);
        let setup = json!({ "name": "NUT65", "layers": [["KC_A"]], "desktop": { "a": 1 } });
        history.keep(Cause::Daily, &setup, &[]).unwrap();
        history
            .keep(Cause::FactoryReset, &json!({ "desktop": { "a": 2 } }), &[])
            .unwrap();
        let points = history.list().unwrap();
        assert_eq!(points[0].cause, Cause::FactoryReset);
        assert_eq!(points[0].keyboard, None);
        assert_eq!(points[1].cause, Cause::Daily);
        assert_eq!(points[1].keyboard.as_deref(), Some("NUT65"));
        assert_eq!(history.read(points[1].id).unwrap(), setup);
        assert!(history.keep(Cause::Daily, &json!("no setup"), &[]).is_err());
    }

    #[test]
    fn skips_a_copy_that_adds_nothing_to_the_last() {
        let history = Temporary::new("skips");
        let full = json!({ "layers": [["KC_A"]], "desktop": { "a": 1 } });
        for setup in [&full, &full, &json!({ "desktop": { "a": 1 } })] {
            history.keep(Cause::Daily, setup, &[]).unwrap();
        }
        assert_eq!(history.ids().len(), 1);
        let changed = json!({ "layers": [["KC_B"]], "desktop": { "a": 1 } });
        history.keep(Cause::Daily, &changed, &[]).unwrap();
        // Only the last one counts: going back and forth is a change each time.
        history.keep(Cause::Daily, &full, &[]).unwrap();
        assert_eq!(history.ids().len(), 3);
    }

    #[test]
    fn drops_the_oldest_and_leaves_other_files_alone() {
        let history = Temporary::new("drops");
        fs::create_dir_all(&history.dir).unwrap();
        let others = [
            "notes.txt",
            "12-daily.json.bak",
            "+12-daily.json",
            "12-x.json",
        ];
        for name in others {
            fs::write(history.dir.join(name), "{}").unwrap();
        }
        for n in 0..KEEP + 3 {
            history
                .keep(Cause::Restore, &json!({ "n": n }), &[])
                .unwrap();
        }
        let ids = history.ids();
        assert_eq!(ids.len(), KEEP);
        assert!(ids.is_sorted_by(|a, b| a > b), "the latest first: {ids:?}");
        assert_eq!(history.read(ids[0]).unwrap(), json!({ "n": KEEP + 2 }));
        assert_eq!(history.read(ids[KEEP - 1]).unwrap(), json!({ "n": 3 }));
        assert!(others.iter().all(|name| history.dir.join(name).exists()));
    }

    #[test]
    fn spares_the_copy_that_is_about_to_be_restored() {
        let history = Temporary::new("spares");
        for n in 0..KEEP {
            history.keep(Cause::Daily, &json!({ "n": n }), &[]).unwrap();
        }
        let oldest = history.ids()[KEEP - 1];
        // However many come after it, and whatever else is spared.
        for n in 0..KEEP + 3 {
            let spare = [oldest, 7];
            history
                .keep(Cause::Restore, &json!({ "later": n }), &spare)
                .unwrap();
        }
        assert_eq!(history.read(oldest).unwrap(), json!({ "n": 0 }));
        assert_eq!(history.ids().len(), KEEP + 1);
        // It goes with the next one.
        history
            .keep(Cause::Daily, &json!({ "n": "later" }), &[])
            .unwrap();
        assert_eq!(history.ids().len(), KEEP);
        assert!(history.read(oldest).is_err());
    }

    #[test]
    fn stays_in_order_when_the_clock_is_set_back() {
        let history = Temporary::new("clock");
        let ahead = Entry {
            id: 9_000_000_000_000,
            cause: Cause::Daily,
        };
        store::save(&history.path(ahead), &json!({ "n": 1 })).unwrap();
        history
            .keep(Cause::Restore, &json!({ "n": 2 }), &[])
            .unwrap();
        assert_eq!(history.ids(), [ahead.id + 1, ahead.id]);
    }

    #[test]
    fn knows_only_names_it_would_give() {
        assert_eq!(
            Entry::parse("12-keymap-reset.json"),
            Some(Entry {
                id: 12,
                cause: Cause::KeymapReset
            })
        );
        for name in [
            "../12-daily.json",
            "012-daily.json",
            "12-daily",
            "daily.json",
        ] {
            assert_eq!(Entry::parse(name), None, "{name}");
        }
        for cause in Cause::ALL {
            assert_eq!(json!(cause), cause.word(), "the UI uses the same words");
        }
    }

    #[test]
    fn leaves_out_files_it_cannot_read() {
        let history = Temporary::new("broken");
        history.keep(Cause::Daily, &json!({ "n": 1 }), &[]).unwrap();
        fs::write(history.dir.join("5-daily.json"), "{").unwrap();
        assert_eq!(history.ids().len(), 1);
        assert!(history.read(5).is_err());
        assert!(history.read(6).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_link_out_of_the_folder() {
        let history = Temporary::new("link");
        history.keep(Cause::Daily, &json!({ "n": 1 }), &[]).unwrap();
        let outside = history.dir.with_extension("json");
        fs::write(&outside, r#"{ "secret": 1 }"#).unwrap();
        std::os::unix::fs::symlink(&outside, history.dir.join("7-daily.json")).unwrap();
        assert!(history.read(7).is_err());
        assert_eq!(history.ids().len(), 1);
        fs::remove_file(outside).unwrap();
    }
}
