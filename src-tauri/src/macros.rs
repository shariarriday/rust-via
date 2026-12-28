//! Macros played by the app, written in the same text syntax as the keyboard's own:
//!
//! ```text
//! Hello world      types the text
//! {KC_ENT}         taps a key
//! {KC_LCTL,KC_C}   chord: presses the keys in order, releases them in reverse
//! {+KC_LSFT}       holds a key down; {-KC_LSFT} releases it
//! {250}            waits 250 ms
//! {date} {time}    types them; also {year}, {month} and {day}
//! {clipboard}      types the text in the clipboard
//! {do volume 40}   does what a hotkey can: an action and its value, where \} is a "}"
//! \{  \\           a literal "{" or "\"
//! ```

use std::time::Duration;

use anyhow::{Result, anyhow, bail};

use crate::actions::{Act, Action, Names};
use crate::engine::{Press, Step};
use crate::keys::Key;

const MAX_DELAY_MS: u64 = 60_000;

/// Text that is only known when the macro plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Such as `2026-12-27`.
    Date,
    /// Such as `22:30`.
    Time,
    Year,
    Month,
    Day,
    Clipboard,
}

const FILLS: [(&str, Fill); 6] = [
    ("date", Fill::Date),
    ("time", Fill::Time),
    ("year", Fill::Year),
    ("month", Fill::Month),
    ("day", Fill::Day),
    ("clipboard", Fill::Clipboard),
];

/// Reads macro text. `names` are what its actions can refer to.
pub fn parse(text: &str, names: &Names) -> Result<Vec<Step>> {
    let mut steps = Vec::new();
    let mut literal = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' if rest.starts_with(['{', '\\']) => {
                literal.push(rest.as_bytes()[0] as char);
                rest = &rest[1..];
            }
            '{' => {
                if !literal.is_empty() {
                    steps.push(Step::Text(std::mem::take(&mut literal)));
                }
                let open = || anyhow!("a \"{{\" is not closed (write \\{{ to type one)");
                rest = if rest.starts_with("do ") || rest.starts_with("do}") {
                    let (asked, after) = value(rest).ok_or_else(open)?;
                    steps.push(Step::Act(act(&asked, names)?));
                    after
                } else {
                    let (body, after) = rest.split_once('}').ok_or_else(open)?;
                    steps.extend(token(body)?);
                    after
                };
            }
            _ => literal.push(c),
        }
    }
    if !literal.is_empty() {
        steps.push(Step::Text(literal));
    }
    Ok(steps)
}

/// Reads up to the closing brace. Values may have braces of their own, as `\}`; any
/// other `\` is itself, since paths are full of them.
fn value(text: &str) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut rest = text;
    loop {
        let c = rest.chars().next()?;
        let after = &rest[c.len_utf8()..];
        rest = match (c, after.strip_prefix('}')) {
            ('}', _) => return Some((value, after)),
            ('\\', Some(after)) => {
                value.push('}');
                after
            }
            _ => {
                value.push(c);
                after
            }
        };
    }
}

/// What `do volume 40` asks for. The backup check in the UI reads this too
/// (`src/lib/macros/routine.ts`): it must find every action this accepts.
fn act(asked: &str, names: &Names) -> Result<Act> {
    let asked = asked["do".len()..].trim_start_matches(' ');
    let (name, value) = asked.split_once(' ').unwrap_or((asked, ""));
    if name.is_empty() {
        bail!("say what to do, such as {{do volume 40}}");
    }
    let action =
        Action::named(name).map_err(|_| anyhow!("\"{name}\" is not something a macro can do"))?;
    Act::parse(action, value, names)?.ok_or_else(|| match action {
        Action::Macro | Action::Play => anyhow!("a macro cannot play another one"),
        _ => anyhow!("\"{name}\" only works for a key, not in a macro"),
    })
}

fn token(body: &str) -> Result<Vec<Step>> {
    let body = body.trim();
    if let Ok(ms) = body.parse::<u64>() {
        if !(1..=MAX_DELAY_MS).contains(&ms) {
            bail!("waits must be 1 to {MAX_DELAY_MS} ms");
        }
        return Ok(vec![Step::Wait(Duration::from_millis(ms))]);
    }
    if let Some((_, fill)) = FILLS.iter().find(|(name, _)| *name == body) {
        return Ok(vec![Step::Fill(*fill)]);
    }
    if let Some(name) = body.strip_prefix('+') {
        return Ok(vec![Step::Key(key(name)?, Press::Down)]);
    }
    if let Some(name) = body.strip_prefix('-') {
        return Ok(vec![Step::Key(key(name)?, Press::Up)]);
    }
    let keys = body.split(',').map(key).collect::<Result<Vec<_>>>()?;
    let downs = keys.iter().map(|&k| Step::Key(k, Press::Down));
    let ups = keys.iter().rev().map(|&k| Step::Key(k, Press::Up));
    Ok(downs.chain(ups).collect())
}

fn key(name: &str) -> Result<Key> {
    let name = name.trim();
    if name.is_empty() {
        bail!("a key name is missing inside {{}}");
    }
    Key::parse(name).ok_or_else(|| anyhow!("unknown key \"{name}\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Move, Turn, Wish};

    fn k(name: &str) -> Key {
        Key::parse(name).unwrap()
    }

    fn parse(text: &str) -> Result<Vec<Step>> {
        let names = Names {
            profiles: vec!["My games"],
            scenes: vec!["Red"],
        };
        super::parse(text, &names)
    }

    #[test]
    fn parses_text_keys_chords_and_waits() {
        assert_eq!(
            parse("Hi{KC_ENT}{LCTL, c}{50}\\{x\\\\").unwrap(),
            vec![
                Step::Text("Hi".into()),
                Step::Key(k("ENT"), Press::Down),
                Step::Key(k("ENT"), Press::Up),
                Step::Key(k("LCTL"), Press::Down),
                Step::Key(k("C"), Press::Down),
                Step::Key(k("C"), Press::Up),
                Step::Key(k("LCTL"), Press::Up),
                Step::Wait(Duration::from_millis(50)),
                Step::Text("{x\\".into()),
            ]
        );
    }

    #[test]
    fn holds_and_releases_keys() {
        assert_eq!(
            parse("{+LSFT}a{-LSFT}").unwrap(),
            vec![
                Step::Key(k("LSFT"), Press::Down),
                Step::Text("a".into()),
                Step::Key(k("LSFT"), Press::Up),
            ]
        );
        assert!(parse("").unwrap().is_empty());
        assert_eq!(parse("a\\b").unwrap(), vec![Step::Text("a\\b".into())]);
    }

    #[test]
    fn leaves_room_for_what_is_only_known_later() {
        assert_eq!(
            parse("{date} {clipboard}").unwrap(),
            vec![
                Step::Fill(Fill::Date),
                Step::Text(" ".into()),
                Step::Fill(Fill::Clipboard),
            ]
        );
    }

    #[test]
    fn does_what_hotkeys_can() {
        let red = Wish::One("Red".into(), Turn::On);
        assert_eq!(
            parse("Hi{do open zoom}{800}{do window left}{do scene Red on}{do profile none}!")
                .unwrap(),
            vec![
                Step::Text("Hi".into()),
                Step::Act(Act::Open("zoom".into())),
                Step::Wait(Duration::from_millis(800)),
                Step::Act(Act::Window(Move::To([0, 0, 1, 2]))),
                Step::Act(Act::Scene(red)),
                Step::Act(Act::Profile(Wish::Nothing)),
                Step::Text("!".into()),
            ]
        );
    }

    #[test]
    fn takes_braces_and_backslashes_in_values() {
        let run = |text: &str| match parse(text).unwrap().as_slice() {
            [Step::Act(Act::Run(command))] => command.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(run("{do run echo {a\\}}"), "echo {a}");
        assert_eq!(run(r"{do run C:\Apps\a b.exe}"), r"C:\Apps\a b.exe");
        assert_eq!(run(r"{do run \\server\share\ }"), r"\\server\share\");
        assert_eq!(run(r"{do  run a\\}b}"), r"a\}b");
        assert!(
            parse(r"{do run C:\}")
                .unwrap_err()
                .to_string()
                .contains("not closed")
        );
    }

    #[test]
    fn explains_mistakes() {
        let error = |text| parse(text).unwrap_err().to_string();
        assert_eq!(error("{KC_NOPE}"), "unknown key \"KC_NOPE\"");
        assert_eq!(error("{}"), "a key name is missing inside {}");
        assert_eq!(error("{+}"), "a key name is missing inside {}");
        assert!(error("{ENT").contains("not closed"));
        assert!(error("{0}").contains("1 to 60000 ms"));
        assert_eq!(error("{do}"), "say what to do, such as {do volume 40}");
        assert_eq!(error("{do }"), "say what to do, such as {do volume 40}");
        assert_eq!(
            error("{do dance}"),
            "\"dance\" is not something a macro can do"
        );
        for playing in ["{do play Greeting}", "{do macro Hi}"] {
            assert_eq!(error(playing), "a macro cannot play another one");
        }
        for holding in ["{do remap ESC}", "{do overlay}", "{do nothing}"] {
            assert!(error(holding).contains("only works for a key"));
        }
        assert_eq!(error("{do run }"), "the command is empty");
        assert_eq!(
            error("{do scene Blue}"),
            "there is no lighting scene called \"Blue\""
        );
        assert_eq!(
            error("{do profile Games}"),
            "there is no profile called \"Games\""
        );
    }
}
