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
//! \{  \\           a literal "{" or "\"
//! ```

use std::time::Duration;

use anyhow::{Result, anyhow, bail};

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

pub fn parse(text: &str) -> Result<Vec<Step>> {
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
                let end = rest
                    .find('}')
                    .ok_or_else(|| anyhow!("a \"{{\" is not closed (write \\{{ to type one)"))?;
                if !literal.is_empty() {
                    steps.push(Step::Text(std::mem::take(&mut literal)));
                }
                steps.extend(token(&rest[..end])?);
                rest = &rest[end + 1..];
            }
            _ => literal.push(c),
        }
    }
    if !literal.is_empty() {
        steps.push(Step::Text(literal));
    }
    Ok(steps)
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

    fn k(name: &str) -> Key {
        Key::parse(name).unwrap()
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
    fn explains_mistakes() {
        let error = |text| parse(text).unwrap_err().to_string();
        assert_eq!(error("{KC_NOPE}"), "unknown key \"KC_NOPE\"");
        assert_eq!(error("{}"), "a key name is missing inside {}");
        assert_eq!(error("{+}"), "a key name is missing inside {}");
        assert!(error("{ENT").contains("not closed"));
        assert!(error("{0}").contains("1 to 60000 ms"));
    }
}
