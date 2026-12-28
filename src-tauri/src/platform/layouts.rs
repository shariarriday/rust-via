//! Keyboard layouts: those the user has set up, the one in use, and what their keys write.

use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result};

use super::{layouts, use_layout};
use crate::actions;
use crate::keys::{self, Key};

/// How long an app or a desktop may take to change to another layout, and how often to
/// look whether it has.
const SWITCHES: Duration = Duration::from_millis(400);
const LOOK: Duration = Duration::from_millis(10);

/// A layout the user has set up.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// What the system knows it by.
    pub id: u64,
    pub name: String,
}

/// All of them, in the order of the system.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layouts {
    pub all: Vec<Layout>,
    /// The place of the one in use, if the system tells.
    pub now: Option<usize>,
}

impl Layouts {
    pub fn names(&self) -> Vec<&str> {
        self.all.iter().map(|layout| layout.name.as_str()).collect()
    }

    /// The name of the one in use.
    pub fn current(&self) -> Option<&str> {
        self.now.map(|now| self.all[now].name.as_str())
    }

    /// Whether two are the same one, listed twice.
    pub fn are_same(&self, one: usize, other: usize) -> bool {
        self.all[one].name == self.all[other].name
    }

    /// The layout with this name, or the `next` one.
    fn find(&self, wanted: &str) -> Result<&Layout> {
        let name = actions::pick(&self.names(), wanted, self.current());
        let found = self.all.iter().find(|layout| Some(&*layout.name) == name);
        found.with_context(|| format!("\"{wanted}\" is not one of your keyboard layouts"))
    }
}

/// Has the app in front use the layout with this name, or the `next` one.
pub(super) fn switch_layout(wanted: &str) -> Result<()> {
    use_layout(layouts()?.find(wanted)?)
}

/// Waits for a layout to come into use. `false` when it does not.
pub(super) fn comes(wanted: &Layout, now: impl Fn() -> Option<u64>) -> bool {
    (0..SWITCHES.as_millis() / LOOK.as_millis()).any(|_| {
        let is_there = now() == Some(wanted.id);
        if !is_there {
            thread::sleep(LOOK);
        }
        is_there
    })
}

/// Whether the keys of a Windows language usually go to an input method, which puts
/// characters together from them: Chinese, Japanese, Korean, Vietnamese, Ethiopian ones, and
/// those of India and its neighbours. The lower ten bits of a language say which it is.
#[cfg(any(windows, test))]
pub(super) fn has_input_method(language: u32) -> bool {
    matches!(
        language & 0x3FF,
        0x04 | 0x11 | 0x12 | 0x2A | 0x39 | 0x45..=0x4F | 0x57 | 0x5B | 0x5E | 0x61 | 0x73
    )
}

/// What a key writes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Letter {
    pub text: String,
    /// An accent, which goes on the letter that is typed next.
    pub is_accent: bool,
}

/// What the keys write in a layout: by themselves, and with Shift. Those that write nothing
/// are left out.
pub type Writing = BTreeMap<Key, [Letter; 2]>;

/// Asks what each key writes.
pub(super) fn writing_by(writes: impl Fn(Key, bool) -> Option<Letter>) -> Writing {
    let written = |key, shift| {
        let mut letter = writes(key, shift).unwrap_or_default();
        letter.text = letter.text.replace(char::is_control, "");
        letter
    };
    keys::writing()
        .map(|key| (key, [false, true].map(|shift| written(key, shift))))
        .filter(|(_, [plain, _])| !plain.text.is_empty())
        .collect()
}

/// The same for the UI, by QMK keycode. A key that puts an accent on the next letter has
/// that accent.
pub type Legends = BTreeMap<u8, [String; 2]>;

pub(super) fn legends_of(writing: Writing) -> Legends {
    let texts = |letters: [Letter; 2]| letters.map(|letter| letter.text);
    let keys = writing.into_iter();
    keys.map(|(key, letters)| (key.0, texts(letters))).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn finds_a_layout_or_the_next_one() {
        let all = ["English (US)", "German", "Russian"];
        let all = all.iter().enumerate().map(|(at, name)| Layout {
            id: at as u64,
            name: name.to_string(),
        });
        let mut layouts = Layouts {
            all: all.collect(),
            now: Some(2),
        };
        let find = |layouts: &Layouts, name| layouts.find(name).map(|layout| layout.id);
        assert_eq!(find(&layouts, "German").unwrap(), 1);
        assert_eq!(find(&layouts, "next").unwrap(), 0);
        let error = find(&layouts, "Greek").unwrap_err().to_string();
        assert_eq!(error, "\"Greek\" is not one of your keyboard layouts");
        assert_eq!(layouts.current(), Some("Russian"));
        layouts.now = None;
        assert_eq!(find(&layouts, "next").unwrap(), 0, "when nobody can tell");
    }

    #[test]
    fn knows_languages_with_an_input_method() {
        // Japanese, Traditional Chinese, Vietnamese, Hindi and Bangla.
        assert!([0x0411, 0x0404, 0x042A, 0x0439, 0x0845].map(has_input_method) == [true; 5]);
        // English (US and UK), German, Russian, Greek and Thai.
        let others = [0x0409, 0x0809, 0x0407, 0x0419, 0x0408, 0x041E];
        assert!(others.map(has_input_method) == [false; 6]);
    }

    #[test]
    fn sees_whether_a_layout_came_into_use() {
        let layout = |id| Layout {
            id,
            name: String::new(),
        };
        let looks = Cell::new(0);
        let slow = || {
            looks.set(looks.get() + 1);
            Some(looks.get() / 3)
        };
        assert!(comes(&layout(1), slow));
        assert_eq!(looks.get(), 3, "and waits no longer");
        assert!(!comes(&layout(1), || Some(0)));
        assert!(!comes(&layout(0), || None));
    }
}
