//! The keys of the last word, to type it again in another layout. They are as private as
//! what they write. So they stay in memory, for one word, and only while a hotkey needs them.
//! Nothing here can be printed or saved.

use std::time::{Duration, Instant};
use std::{fmt, mem};

use crate::keys::{Key, Mods};

/// Nobody types longer words.
const LONGEST: usize = 64;
/// After this long, the user may have clicked somewhere else: not every system tells.
const PAUSE: Duration = Duration::from_secs(3);

/// A key that was pressed. It has no `Debug`, so that it gets into no message.
#[derive(Clone, Copy, PartialEq)]
pub struct Stroke {
    pub key: Key,
    pub shift: bool,
    /// Caps Lock was the other way then than it was at the end of the word.
    pub flipped: bool,
}

#[derive(Clone, PartialEq)]
pub struct Word {
    /// Backspace is among them: what it takes away depends on the layout.
    pub keys: Vec<Stroke>,
    /// The layout it was typed in, as far as is known.
    pub layout: Option<u64>,
}

/// Follows what is typed. A word begins after anything that does not write.
#[derive(Default)]
pub struct LastWord {
    /// Whether a hotkey needs it. Otherwise nothing is kept.
    needed: bool,
    /// `flipped` is how Caps Lock was, counted from anywhere.
    keys: Vec<Stroke>,
    caps: bool,
    /// When it began, and when it was last changed.
    began: Option<Instant>,
    changed: Option<Instant>,
    layout: Option<u64>,
    /// The layout in use, and when somebody last looked.
    seen: Option<u64>,
    looked: Option<Instant>,
    /// Another layout is in use by now, so the next key begins a new word.
    ended: bool,
    /// Nobody knows any more what the word looks like. The next one counts again.
    lost: bool,
    /// The last key was a modifier other than Shift, pressed by itself.
    alone: bool,
}

/// Without what was typed.
impl fmt::Debug for LastWord {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "LastWord")
    }
}

impl LastWord {
    pub fn need(&mut self, needed: bool) {
        self.needed = needed;
        if !needed {
            self.forget();
        }
    }

    pub fn is_needed(&self) -> bool {
        self.needed
    }

    /// Notes a key that goes to the app in front.
    pub fn press(&mut self, key: Key, mods: Mods, now: Instant) {
        if !self.needed {
            return;
        }
        let nothing_held = mods == Mods::default();
        if let Some(modifier) = key.modifier() {
            self.alone = nothing_held && modifier != Mods::SHIFT;
            return;
        }
        let was_alone = mem::take(&mut self.alone);
        // Most systems switch layouts with Win+Space, or with two modifiers.
        if key == Key::SPACE && mods == Mods::WIN {
            return;
        }
        if key == Key::CAPS {
            self.caps = !self.caps;
            return;
        }
        self.forget_old(now);
        let shift = mods == Mods::SHIFT;
        let corrects = key == Key::BACKSPACE && nothing_held;
        let writes = key.writes() && (shift || nothing_held);
        if !corrects && (!writes || self.ended) {
            self.forget();
        }
        if !corrects && !writes {
            return;
        }
        self.changed = Some(now);
        // It may have been Compose, which makes one letter of the next keys.
        if was_alone && (shift || nothing_held) || self.keys.len() == LONGEST {
            self.lose();
        }
        // Without a word, Backspace takes away something else.
        if self.lost || corrects && self.keys.is_empty() {
            return;
        }
        if self.keys.is_empty() {
            (self.began, self.layout) = (Some(now), self.seen);
        }
        let flipped = self.caps;
        self.keys.push(Stroke {
            key,
            shift,
            flipped,
        });
        let is_back = |stroke: &&Stroke| stroke.key == Key::BACKSPACE;
        if self.keys.iter().filter(is_back).count() * 2 >= self.keys.len() {
            self.keys = Vec::new();
        }
    }

    /// Something else happened: the cursor may be elsewhere, or behind something else.
    pub fn forget(&mut self) {
        self.keys = Vec::new();
        (self.ended, self.lost, self.alone) = (false, false, false);
    }

    /// The word is not what its keys write. As nobody knows how long it is, it is not
    /// followed until the next one begins.
    fn lose(&mut self) {
        self.keys = Vec::new();
        self.lost = true;
    }

    /// Another program typed something, maybe to replace the word.
    #[cfg(any(windows, test))]
    pub fn meet_others(&mut self) {
        if !self.keys.is_empty() {
            self.lose();
        }
    }

    /// The modifiers that are held belong to a hotkey.
    pub fn leave_modifiers(&mut self) {
        self.alone = false;
    }

    fn forget_old(&mut self, now: Instant) {
        let last = self.changed;
        if last.is_some_and(|at| now.saturating_duration_since(at) > PAUSE) {
            self.forget();
        }
    }

    /// Notes the layout in use. Somebody looks only now and then: a word that began since the
    /// last time was most likely typed in the new one.
    pub fn look(&mut self, layout: Option<u64>, now: Instant) {
        self.forget_old(now);
        let last = self.looked.replace(now);
        if self.seen == layout {
            return;
        }
        self.seen = layout;
        if self.began > last {
            self.layout = layout;
        } else {
            self.ended = !self.keys.is_empty();
        }
    }

    /// The word before the cursor, if there is one.
    pub fn get(&self, now: Instant) -> Option<Word> {
        let last = self.keys.last()?;
        let age = now.saturating_duration_since(self.changed?);
        let keys = self.keys.iter().map(|stroke| Stroke {
            flipped: stroke.flipped != last.flipped,
            ..*stroke
        });
        (age <= PAUSE).then(|| Word {
            keys: keys.collect(),
            layout: self.layout,
        })
    }

    /// It was typed again with some of its keys, by their places among the first `of`, and
    /// is there in this layout now.
    pub fn retyped(&mut self, kept: &[usize], of: usize, layout: u64, now: Instant) {
        if let Some(later) = self.keys.get(of..) {
            let kept = kept.iter().map(|&at| self.keys[at]);
            self.keys = kept.chain(later.iter().copied()).collect();
        }
        (self.layout, self.seen) = (Some(layout), Some(layout));
        self.changed = Some(now);
        self.ended = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Follows keys, with a clock that only moves when told.
    struct Desk {
        last: LastWord,
        now: Instant,
    }

    impl Desk {
        fn new() -> Self {
            let mut last = LastWord::default();
            last.need(true);
            let now = Instant::now();
            last.look(Some(1), now);
            Self { last, now }
        }

        fn wait(&mut self, ms: u64) -> &mut Self {
            self.now += Duration::from_millis(ms);
            self
        }

        /// Presses such as `G H Shift+B 500 LEFT`: keys, and milliseconds in between.
        fn press(&mut self, keys: &str) -> &mut Self {
            for word in keys.split(' ') {
                // Of digits, only 0 to 9 are keys.
                if let Some(ms) = word.parse().ok().filter(|ms| *ms > 9) {
                    self.wait(ms);
                    continue;
                }
                let (mods, name) = word.rsplit_once('+').unwrap_or(("", word));
                let mods = mods.split('+').filter_map(Mods::parse);
                let mods = mods.fold(Mods::default(), Mods::with);
                let key = Key::parse(name).unwrap();
                self.last.press(key, mods, self.now);
            }
            self
        }

        fn look(&mut self, layout: u64) -> &mut Self {
            self.last.look(Some(layout), self.now);
            self
        }

        /// The word, with capitals for Shift, `^` for the other way of Caps Lock, and layout.
        fn word(&self) -> String {
            let Some(word) = self.last.get(self.now) else {
                return "none".into();
            };
            let key = |stroke: &Stroke| {
                let name = stroke.key.name();
                let name = if stroke.shift {
                    name.to_owned()
                } else {
                    name.to_lowercase()
                };
                if stroke.flipped {
                    format!("^{name}")
                } else {
                    name
                }
            };
            let keys: String = word.keys.iter().map(key).collect();
            format!("{keys} {}", word.layout.unwrap_or_default())
        }
    }

    #[test]
    fn a_word_is_what_was_typed_since_anything_else() {
        for (keys, word) in [
            ("G H B", "ghb 1"),
            ("Shift+G LSFT H 1", "Gh1 1"),
            // Punctuation is a letter in other layouts.
            ("A COMM SCLN GRV", "acommsclngrv 1"),
            ("A SPC B C", "bc 1"),
            ("A B SPC", "none"),
            ("A ENT", "none"),
            ("A TAB B", "b 1"),
            ("A B LEFT", "none"),
            ("A B LEFT C", "c 1"),
            ("A B HOME", "none"),
            ("A F5", "none"),
            ("A VOLU", "none"),
            // The keypad writes the same in every layout, or moves the cursor.
            ("A P1", "none"),
            ("A Ctrl+V", "none"),
            ("A Ctrl+BSPC", "none"),
            ("A Shift+LEFT", "none"),
            // AltGr is not followed, as it is Alt in many layouts.
            ("A Alt+L B", "b 1"),
            ("A Win+R", "none"),
        ] {
            assert_eq!(Desk::new().press(keys).word(), word, "{keys}");
        }
    }

    #[test]
    fn follows_corrections() {
        for (keys, word) in [
            ("G H N BSPC B", "ghnbspcb 1"),
            ("A BSPC", "none"),
            ("A B BSPC BSPC C", "c 1"),
            ("A BSPC BSPC BSPC B", "b 1"),
            ("A SPC BSPC B", "b 1"),
        ] {
            assert_eq!(Desk::new().press(keys).word(), word, "{keys}");
        }
    }

    #[test]
    fn a_pause_ends_a_word_and_forgets_it() {
        let mut desk = Desk::new();
        assert_eq!(desk.press("A 2900 B 2900").word(), "ab 1");
        assert_eq!(desk.wait(200).word(), "none");
        assert!(!desk.last.keys.is_empty(), "nobody looked yet");
        desk.look(1);
        assert!(desk.last.keys.is_empty(), "not only out of date");
        assert_eq!(desk.press("A B 3100 C").word(), "c 1");
        // Correcting it takes time, too.
        assert_eq!(desk.press("D 2900 BSPC 2900 E").word(), "cdbspce 1");
    }

    #[test]
    fn keeps_only_one_word_of_a_sane_length() {
        let mut desk = Desk::new();
        desk.press(&["A"; LONGEST].join(" "));
        assert_eq!(desk.last.keys.len(), LONGEST);
        // The rest of it alone would be half a word.
        assert_eq!(desk.press("B C").word(), "none");
        assert_eq!(desk.press("SPC B").word(), "b 1");
    }

    #[test]
    fn leaves_a_word_alone_that_its_keys_do_not_write() {
        for (keys, word) in [
            // Right Alt or another one may be Compose: here it makes one letter of two keys.
            ("C A F RALT QUOT E", "none"),
            ("RCTL QUOT E T", "none"),
            ("C RALT QUOT E BSPC S", "none"),
            ("C RALT QUOT E SPC B", "b 1"),
            ("C RALT QUOT E 3100 B", "b 1"),
            // Not until something is typed: it may have changed the layout, or be for a hotkey.
            ("A B RCTL", "ab 1"),
            ("A LSFT B", "ab 1"),
            ("A LALT Alt+LSFT B", "ab 1"),
            ("A LGUI Win+SPC B", "ab 1"),
            ("RALT Alt+L B", "b 1"),
        ] {
            assert_eq!(Desk::new().press(keys).word(), word, "{keys}");
        }

        let mut desk = Desk::new();
        desk.press("T I E").last.meet_others();
        assert_eq!(desk.press("N G").word(), "none", "it was rewritten");
        assert_eq!(desk.press("SPC N G").word(), "ng 1");
        desk.press("SPC").last.meet_others();
        assert_eq!(desk.press("N G").word(), "ng 1", "that was before the word");
        desk.press("RCTL").last.leave_modifiers();
        assert_eq!(desk.press("A").word(), "nga 1");
    }

    #[test]
    fn keeps_nothing_unless_a_hotkey_needs_it() {
        let mut desk = Desk::new();
        desk.press("A B").last.need(false);
        assert!(desk.last.keys.is_empty());
        desk.press("A B");
        assert!(desk.last.keys.is_empty());
        desk.last.need(true);
        assert_eq!(desk.word(), "none");
    }

    #[test]
    fn tells_nobody_what_was_typed() {
        let mut desk = Desk::new();
        desk.press("P A S S W 0 R D");
        assert_eq!(format!("{:?}", desk.last), "LastWord");
    }

    #[test]
    fn remembers_capitals_by_caps_lock() {
        for (keys, word) in [
            ("CAPS G H", "gh 1"),
            // On for the first letter only, or for the last.
            ("CAPS G CAPS H B", "^ghb 1"),
            ("G H CAPS B", "^g^hb 1"),
            ("CAPS G CAPS H CAPS B", "g^hb 1"),
            // It is a switch for the layout for some.
            ("G H CAPS", "gh 1"),
        ] {
            assert_eq!(Desk::new().press(keys).word(), word, "{keys}");
        }
    }

    #[test]
    fn knows_the_layout_it_was_typed_in() {
        let mut desk = Desk::new();
        // The user switches because of what they see.
        desk.wait(250).look(1).press("G H 100").wait(250).look(1);
        desk.press("B LALT LSFT 100").look(2);
        assert_eq!(desk.word(), "ghb 1");
        assert_eq!(desk.press("Win+SPC").word(), "ghb 1");
        // What follows is written in another layout, and so another word.
        assert_eq!(desk.press("C D").word(), "cd 2");

        // Switched and typed at once, before anybody looked.
        let mut desk = Desk::new();
        desk.press("A SPC 250")
            .look(1)
            .press("100 Win+SPC 50 B C 50");
        assert_eq!(desk.look(2).word(), "bc 2");
        assert_eq!(desk.press("D").word(), "bcd 2");
    }

    #[test]
    fn goes_on_after_it_was_typed_again() {
        let mut desk = Desk::new();
        desk.press("G H 250").look(1).wait(2000);
        desk.last.retyped(&[0, 1], 2, 2, desk.now);
        assert_eq!(desk.word(), "gh 2");
        // There is as much time again to go back.
        desk.wait(2000).look(2);
        assert_eq!(desk.press("B").word(), "ghb 2");
        // Somebody looked just before, and hears of it late.
        desk.last.retyped(&[0, 2], 3, 1, desk.now);
        desk.look(2).look(1);
        assert_eq!(desk.word(), "gb 1", "only what was still there");
        // The user typed on meanwhile, or it is forgotten by now.
        desk.last.retyped(&[0], 1, 1, desk.now);
        assert_eq!(desk.word(), "gb 1");
        desk.press("SPC");
        desk.last.retyped(&[0, 1], 2, 1, desk.now);
        assert_eq!(desk.word(), "none");
    }
}
