//! Types something again as if another keyboard layout had been in use: the last word, or
//! what is selected. `ghbdtn` becomes `привет`, and `привет` becomes `ghbdtn`.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{Context as _, Result, ensure};

use crate::engine::{Engine, Press};
use crate::keys::Key;
use crate::last_word::{Stroke, Word};
use crate::lock;
use crate::platform::{self, Layout, Layouts, Letter, Writing};

/// The keyboard layouts of a computer.
pub trait System {
    fn layouts(&self) -> Result<Layouts>;
    /// What the keys write in one, as far as anybody can tell.
    fn writing(&self, layout: &Layout) -> Option<Writing>;
    /// Whether an input method puts characters together from that.
    fn composes(&self, layout: &Layout) -> bool;
    /// Has the app in front use one, and fails when it does not.
    fn switch(&self, to: &Layout) -> Result<()>;
}

/// This computer.
pub struct Computer;

impl System for Computer {
    fn layouts(&self) -> Result<Layouts> {
        platform::layouts()
    }

    fn writing(&self, layout: &Layout) -> Option<Writing> {
        platform::writing(layout)
    }

    fn composes(&self, layout: &Layout) -> bool {
        platform::composes(layout)
    }

    fn switch(&self, to: &Layout) -> Result<()> {
        platform::use_layout(to)
    }
}

/// A key and whether Shift is held.
type Tap = (Key, bool);

/// Accents that take a key of their own, the letters each goes on in every layout that has it,
/// and both together. For other letters it depends on the layout, and nobody tells.
const ACCENTS: [(&str, &str, &str); 6] = [
    ("´΄'", "aeiouαεηιουω", "áéíóúάέήίόύώ"),
    ("`", "aeiou", "àèìòù"),
    ("^", "aeiou", "âêîôû"),
    ("¨\"", "aeiouιυ", "äëïöüϊϋ"),
    ("~", "ano", "ãñõ"),
    ("ˇ", "cdenrstz", "čďěňřšťž"),
];

fn put_on(accent: &str, letter: char) -> Option<char> {
    let known = |(accents, ..): &&(&str, _, _)| accents.contains(accent);
    let (_, letters, both) = ACCENTS.iter().find(known)?;
    let small = letter.to_lowercase().next()?;
    let at = letters.chars().position(|c| c == small)?;
    let both = both.chars().nth(at)?;
    match small == letter {
        true => Some(both),
        false => both.to_uppercase().next(),
    }
}

fn letter_of(writing: &Writing, (key, shift): Tap) -> Option<&Letter> {
    let letter = &writing.get(&key)?[usize::from(shift)];
    (!letter.text.is_empty()).then_some(letter)
}

/// What some keys wrote.
struct Written {
    text: String,
    /// Their places.
    keys: Range<usize>,
}

/// What keys write one after the other, and whether that is certain: each system does
/// something else with an accent that does not go on the next letter.
fn write(taps: &[Tap], writing: &Writing) -> (Vec<Written>, bool) {
    let (mut all, mut certain) = (Vec::<Written>::new(), true);
    let mut accent: Option<&str> = None;
    for (at, &tap) in taps.iter().enumerate() {
        if tap.0 == Key::BACKSPACE {
            // It takes one character, and what becomes of half a letter depends.
            let gone = all.pop();
            certain &= accent.is_none() && gone.is_none_or(|it| it.text.chars().count() == 1);
            continue;
        }
        let Some(letter) = letter_of(writing, tap) else {
            certain = false;
            continue;
        };
        let waiting = accent.take();
        let mut add = |text: String, keys| all.push(Written { text, keys });
        let both = waiting.filter(|_| !letter.is_accent).and_then(|accent| {
            let mut letters = letter.text.chars();
            letters.next().and_then(|first| put_on(accent, first))
        });
        match (both, waiting) {
            (Some(both), _) => add(both.into(), at - 1..at + 1),
            (None, Some(accent)) => {
                certain = false;
                add(format!("{accent}{}", letter.text), at - 1..at + 1);
            }
            (None, None) if letter.is_accent => accent = Some(&letter.text),
            (None, None) => add(letter.text.clone(), at..at + 1),
        }
    }
    if let Some(accent) = accent {
        certain = false;
        let keys = taps.len() - 1..taps.len();
        all.push(Written {
            text: accent.into(),
            keys,
        });
    }
    (all, certain)
}

/// Whether Caps Lock does to a key what Shift does.
fn has_capital(writing: &Writing, key: Key) -> bool {
    writing.get(&key).is_some_and(|[plain, shifted]| {
        plain.text != shifted.text && plain.text.to_uppercase() == shifted.text
    })
}

/// What to do with a word.
struct Plan {
    /// How often to press Backspace.
    erase: usize,
    /// The places of the keys that were not taken away again.
    kept: Vec<usize>,
    /// What to press for them.
    taps: Vec<Tap>,
}

fn plan(
    word: &Word,
    from: (&Layout, Option<Writing>),
    to: &Layout,
    writes: Option<Writing>,
) -> Result<Plan> {
    let tap = |stroke: &Stroke, writing: &Writing| {
        let flips = stroke.flipped && has_capital(writing, stroke.key);
        (stroke.key, stroke.shift != flips)
    };
    let (from, writing) = from;
    let unknown = || format!("nobody can tell what the keys write in \"{}\"", from.name);
    let writing = writing.with_context(unknown)?;
    let taps: Vec<Tap> = word.keys.iter().map(|key| tap(key, &writing)).collect();
    let (text, certain) = write(&taps, &writing);
    ensure!(
        certain,
        "an accent makes it uncertain how long the word is; select it, and try again"
    );
    let kept: Vec<usize> = text
        .iter()
        .flat_map(|written| written.keys.clone())
        .collect();
    // Without one it is a layout that puts characters together itself, which the keys are for
    // all the same.
    let new = writes.as_ref().unwrap_or(&writing);
    let taps: Vec<Tap> = kept.iter().map(|&at| tap(&word.keys[at], new)).collect();
    ensure!(
        taps.iter().all(|tap| letter_of(new, *tap).is_some()),
        "some of the keys write nothing in \"{}\"",
        to.name
    );
    let erase = text.iter().map(|written| written.text.chars().count());
    Ok(Plan {
        erase: erase.sum(),
        kept,
        taps,
    })
}

/// The layout after this one. Some desktops list one twice.
fn next(now: usize, layouts: &Layouts) -> Result<usize> {
    let count = layouts.all.len();
    (1..count)
        .map(|steps| (now + steps) % count)
        .find(|&at| !layouts.are_same(at, now))
        .context(
            "there is only one keyboard layout; add another one in the settings of the computer",
        )
}

const UNKNOWN: &str = "this computer does not tell which keyboard layout is in use";

/// Takes away the last word and types it again: in the layout in use, when that is another
/// one by now, or in the next. `false` when there is no word.
pub fn last_word(
    system: &impl System,
    engine: &Mutex<Engine>,
    mut press: impl FnMut(Key, Press),
) -> Result<bool> {
    let word = || lock(engine).last_word(Instant::now());
    let Some(before) = word() else {
        return Ok(false);
    };
    let layouts = system.layouts()?;
    let now = layouts.now.context(UNKNOWN)?;
    let typed = |layout: &Layout| Some(layout.id) == before.layout;
    let from = layouts.all.iter().position(typed).unwrap_or(now);
    let after = next(now, &layouts)?;
    let to = if layouts.are_same(from, now) {
        after
    } else {
        now
    };
    let (from, to) = (&layouts.all[from], &layouts.all[to]);
    // Whatever can go wrong comes first, so that the word is still there then.
    ensure!(
        !system.composes(from),
        "an input method puts your letters together, so nobody can tell how long the word is"
    );
    let writing = (from, system.writing(from));
    let Plan { erase, kept, taps } = plan(&before, writing, to, system.writing(to))?;
    if kept.is_empty() {
        return Ok(false);
    }
    system.switch(to)?;
    if word().is_none_or(|word| word != before) {
        // The user went on meanwhile, and something else would be erased.
        return Ok(true);
    }
    let mut tap = |key| [Press::Down, Press::Up].map(|how| press(key, how));
    for _ in 0..erase {
        tap(Key::BACKSPACE);
    }
    for (key, shift) in taps {
        if shift {
            press(Key::LSHIFT, Press::Down);
        }
        press(key, Press::Down);
        press(key, Press::Up);
        if shift {
            press(Key::LSHIFT, Press::Up);
        }
    }
    lock(engine).retyped(&kept, before.keys.len(), to.id, Instant::now());
    Ok(true)
}

/// The keys that write each character, if any do.
fn keys_of(writing: &Writing) -> HashMap<char, Vec<Tap>> {
    let mut keys = HashMap::new();
    let all = || {
        let keys = writing.keys();
        let taps = keys.flat_map(|&key| [(key, false), (key, true)]);
        taps.filter_map(|tap| Some((tap, letter_of(writing, tap)?)))
    };
    let only = |text: &str| {
        let mut all = text.chars();
        all.next().filter(|_| all.next().is_none())
    };
    for (tap, letter) in all().filter(|(_, letter)| !letter.is_accent) {
        if let Some(c) = only(&letter.text) {
            keys.entry(c).or_insert_with(|| vec![tap]);
        }
    }
    for (accent, mark) in all().filter(|(_, letter)| letter.is_accent) {
        for (tap, letter) in all().filter(|(_, letter)| !letter.is_accent) {
            let both = only(&letter.text).and_then(|c| put_on(&mark.text, c));
            if let Some(c) = both {
                keys.entry(c).or_insert_with(|| vec![accent, tap]);
            }
        }
    }
    keys
}

/// Writes text with the same keys in another layout. What no key writes stays.
fn translate(text: &str, keys: &HashMap<char, Vec<Tap>>, to: &Writing) -> String {
    let written = |taps: &[Tap]| -> String {
        let all = write(taps, to).0;
        all.into_iter().map(|written| written.text).collect()
    };
    let mut again = String::with_capacity(text.len());
    let mut taps = Vec::new();
    for c in text.chars() {
        match keys.get(&c) {
            Some(keys) => taps.extend(keys),
            None => {
                again += &written(&taps);
                again.push(c);
                taps.clear();
            }
        }
    }
    again + &written(&taps)
}

/// What selected text would be in the other layout, which the app in front uses then. As
/// nobody knows how it was typed, that counts as its layout which has keys for most of it.
/// `None` for a whole line: that is what editors copy when nothing is selected.
pub fn selected(system: &impl System, text: &str) -> Result<Option<String>> {
    if text.ends_with('\n') {
        return Ok(None);
    }
    let layouts = system.layouts()?;
    let now = layouts.now.context(UNKNOWN)?;
    let after = next(now, &layouts)?;
    // Many have keys for the same letters: then it is the one in use.
    let others = (0..layouts.all.len()).filter(|at| *at != now);
    let mut best: Option<(usize, usize, HashMap<char, Vec<Tap>>)> = None;
    // Where one is not known, such as on Wayland, none is.
    let unknown = |at: usize| {
        let name = &layouts.all[at].name;
        format!("nobody can tell what the keys write in \"{name}\"")
    };
    for at in [now].into_iter().chain(others) {
        let Some(writing) = system.writing(&layouts.all[at]) else {
            continue;
        };
        let keys = keys_of(&writing);
        let known = text.chars().filter(|c| keys.contains_key(c)).count();
        if best.as_ref().is_none_or(|(most, ..)| known > *most) {
            best = Some((known, at, keys));
        }
    }
    let (known, from, keys) = best.with_context(|| unknown(now))?;
    ensure!(
        known > 0,
        "none of your keyboard layouts has keys for the selected text"
    );
    let to = if layouts.are_same(from, now) {
        after
    } else {
        now
    };
    let writing = system
        .writing(&layouts.all[to])
        .with_context(|| unknown(to))?;
    system.switch(&layouts.all[to])?;
    Ok(Some(translate(text, &keys, &writing)))
}

#[cfg(test)]
mod tests;
