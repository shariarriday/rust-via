//! Text shortcuts: typing `;mail` puts something longer in its place. The last few
//! characters are remembered for that, in memory only, and only while there are any.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::actions::Names;
use crate::engine::{Press, Step};
use crate::keys::{self, Key, Mods};
use crate::macros;

const LONGEST: usize = 32;
/// After this long, a click may have put the cursor somewhere else.
const PAUSE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snippet {
    /// What the user types, such as `;mail`.
    pub typed: String,
    /// What takes its place, in the syntax of `macros`.
    pub text: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

impl Snippet {
    /// Whether it can be typed besides these.
    pub fn fits(&self, others: &[&Self]) -> Result<()> {
        let typed = |snippet: &Self| snippet.typed.to_ascii_lowercase();
        let both = |other: &&&Self| self.enabled && other.enabled;
        let mut rivals = others.iter().filter(both);
        rivals.try_for_each(|other| tell_apart(&typed(self), &typed(other)))
    }
}

/// The snippets in use, checked: what is typed and what takes its place.
#[derive(Debug, Default)]
pub struct Snippets(Vec<(String, Vec<Step>)>);

impl Snippets {
    /// `names` are what the actions in their text can refer to.
    pub fn compile(all: &[Snippet], names: &Names) -> Result<Self> {
        let mut ready: Vec<(String, Vec<Step>)> = Vec::new();
        for Snippet {
            typed,
            text,
            enabled,
        } in all
        {
            ensure!(
                (2..=LONGEST).contains(&typed.len())
                    && typed.chars().all(|c| c == ' ' || c.is_ascii_graphic())
                    && !typed.starts_with(' '),
                "text shortcut \"{typed}\": use 2 to {LONGEST} letters, digits or symbols"
            );
            // Checked even when off, so turning it on cannot fail.
            let steps =
                macros::parse(text, names).with_context(|| format!("text shortcut \"{typed}\""))?;
            if *enabled {
                ready.push((typed.to_ascii_lowercase(), steps));
            }
        }
        for (i, (typed, _)) in ready.iter().enumerate() {
            for (other, _) in ready.iter().skip(i + 1) {
                tell_apart(typed, other)?;
            }
        }
        Ok(Self(ready))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Refuses two of which only one could ever be typed. Both are in lower case.
fn tell_apart(typed: &str, other: &str) -> Result<()> {
    ensure!(typed != other, "there are two text shortcuts \"{typed}\"");
    let (short, long) = match typed.len() < other.len() {
        true => (typed, other),
        false => (other, typed),
    };
    ensure!(
        !long.contains(short),
        "text shortcut \"{long}\" cannot be typed, because \"{short}\" comes first"
    );
    Ok(())
}

/// The last characters typed, in lower case, as on a US keyboard.
#[derive(Debug, Default)]
pub struct Typed {
    text: String,
    at: Option<Instant>,
}

impl Typed {
    /// Notes a key that goes to the app in front. When it completes a snippet, it
    /// must not: the steps take away what was typed and put the text in its place.
    pub fn press(
        &mut self,
        key: Key,
        mods: Mods,
        now: Instant,
        snippets: &Snippets,
    ) -> Option<Vec<Step>> {
        if snippets.is_empty() || key.modifier().is_some() {
            return None;
        }
        let last = self.at.replace(now);
        if last.is_some_and(|at| now.saturating_duration_since(at) > PAUSE) {
            self.forget();
        }
        if key == Key::BACKSPACE && mods == Mods::default() {
            self.text.pop();
            return None;
        }
        let plain = mods == Mods::default() || mods == Mods::SHIFT;
        let typed = keys::typed(key, mods == Mods::SHIFT).filter(|_| plain);
        let Some(typed) = typed else {
            self.forget();
            return None;
        };
        self.text.push(typed.to_ascii_lowercase());
        if self.text.len() > LONGEST {
            self.text.remove(0);
        }
        let (short, steps) = snippets.0.iter().find(|(s, _)| self.text.ends_with(s))?;
        self.forget();
        let erase = [Press::Down, Press::Up].map(|press| Step::Key(Key::BACKSPACE, press));
        // The last character has not reached the app.
        let erase = std::iter::repeat_n(erase, short.len() - 1).flatten();
        Some(erase.chain(steps.iter().cloned()).collect())
    }

    /// The cursor may be somewhere else now.
    pub fn forget(&mut self) {
        self.text.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(typed: &str, text: &str) -> Snippet {
        Snippet {
            typed: typed.into(),
            text: text.into(),
            enabled: true,
        }
    }

    fn ready(all: &[(&str, &str)]) -> Snippets {
        let all: Vec<Snippet> = all.iter().map(|(a, b)| snippet(a, b)).collect();
        Snippets::compile(&all, &Names::default()).unwrap()
    }

    /// Types text as a US keyboard does. Returns what the last key did.
    fn type_text(typed: &mut Typed, text: &str, snippets: &Snippets) -> Option<Vec<Step>> {
        let press = |c| {
            let (key, shift) = keys::ascii(c).unwrap();
            let mods = if shift { Mods::SHIFT } else { Mods::default() };
            typed.press(key, mods, Instant::now(), snippets)
        };
        text.chars().map(press).last().unwrap()
    }

    #[test]
    fn puts_text_in_the_place_of_what_was_typed() {
        let snippets = ready(&[(";Hi", "Hello{KC_ENT}"), ("btw ", "by the way ")]);
        let mut typed = Typed::default();
        assert_eq!(type_text(&mut typed, "so ;h", &snippets), None);
        let steps = type_text(&mut typed, "i", &snippets).unwrap();
        let back = |press| Step::Key(Key::BACKSPACE, press);
        assert_eq!(
            steps[..4],
            [Press::Down, Press::Up, Press::Down, Press::Up].map(back)
        );
        assert_eq!(steps[4], Step::Text("Hello".into()));
        assert_eq!(steps.len(), 7);
        // It starts over.
        assert_eq!(type_text(&mut typed, "i", &snippets), None);
        assert!(type_text(&mut typed, ";HI", &snippets).is_some());
        assert!(type_text(&mut typed, "BTW ", &snippets).is_some());
    }

    #[test]
    fn follows_corrections_and_gives_up_when_the_cursor_moves() {
        let snippets = ready(&[(";mail", "me@example.com")]);
        let mut typed = Typed::default();
        let key = |name| Key::parse(name).unwrap();
        type_text(&mut typed, ";mal", &snippets);
        let now = Instant::now();
        typed.press(key("BSPC"), Mods::default(), now, &snippets);
        assert!(type_text(&mut typed, "il", &snippets).is_some());

        for (name, mods) in [("LEFT", Mods::default()), ("A", Mods::CTRL)] {
            type_text(&mut typed, ";mai", &snippets);
            typed.press(key(name), mods, now, &snippets);
            assert_eq!(type_text(&mut typed, "l", &snippets), None, "{name}");
        }
        // Shift by itself moves nothing.
        type_text(&mut typed, ";mai", &snippets);
        typed.press(key("LSFT"), Mods::default(), now, &snippets);
        assert!(type_text(&mut typed, "L", &snippets).is_some());

        type_text(&mut typed, ";mai", &snippets);
        let later = Instant::now() + PAUSE * 2;
        assert_eq!(
            typed.press(key("L"), Mods::default(), later, &snippets),
            None
        );
    }

    #[test]
    fn explains_shortcuts_that_cannot_work() {
        let error = |all: &[(&str, &str)]| {
            let all: Vec<Snippet> = all.iter().map(|(a, b)| snippet(a, b)).collect();
            let error = Snippets::compile(&all, &Names::default()).unwrap_err();
            format!("{error:#}")
        };
        assert!(error(&[("a", "b")]).contains("use 2 to 32"));
        assert!(error(&[("grüße", "b")]).contains("use 2 to 32"));
        assert!(error(&[(";a", "{NOPE}")]).starts_with("text shortcut \";a\""));
        assert_eq!(
            error(&[(";a", "{do scene Red}")]),
            "text shortcut \";a\": there is no lighting scene called \"Red\""
        );
        assert!(error(&[(";a", "1"), (";A", "2")]).contains("two text shortcuts"));
        assert_eq!(
            error(&[(";mails", "1"), (";mail", "2")]),
            "text shortcut \";mails\" cannot be typed, because \";mail\" comes first"
        );
        let mut off = snippet(";mail", "2");
        off.enabled = false;
        let both = [snippet(";mails", "1"), off];
        assert!(Snippets::compile(&both, &Names::default()).is_ok());
    }
}
