//! Keyboard language: the lights show which one the computer types in, for people
//! who switch between several.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Context, Effect, Settings, Tick};
use crate::color;
use crate::lighting::{Frame, Paint};
use crate::platform::{Language as Spoken, Languages};

const LOOK: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colored {
    /// Its code, such as `en-US`.
    pub language: String,
    /// For the settings page, where another language may be in use.
    #[serde(default)]
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageSettings {
    /// Others leave the lights as they are.
    pub languages: Vec<Colored>,
    pub bar: bool,
    pub keys: bool,
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
            languages: Vec::new(),
            bar: true,
            keys: true,
        }
    }
}

impl Settings for LanguageSettings {
    fn check(&self) -> Result<()> {
        let codes: Vec<&str> = self.languages.iter().map(|l| l.language.as_str()).collect();
        for (i, code) in codes.iter().enumerate() {
            ensure!(!codes[..i].contains(code), "\"{code}\" has two colours");
        }
        color::check(self.languages.iter().map(|language| &language.color))
    }
}

#[derive(Default)]
pub struct Language {
    source: Option<Languages>,
    now: Option<Spoken>,
}

impl Effect for Language {
    type Settings = LanguageSettings;
    const ID: &'static str = "language";
    const NAME: &'static str = "Keyboard language";
    const DESCRIPTION: &'static str = "The lights have a colour for each language you type in.";

    fn tick(&mut self, settings: &LanguageSettings, _: &Context) -> Result<Tick> {
        self.now = self.source.get_or_insert_with(Languages::new).current();
        let paint = self.now.as_ref().map(|now| draw(&now.code, settings));
        let problem = "This desktop does not tell which language is in use.";
        Ok(Tick {
            problem: self.now.is_none().then(|| problem.into()),
            ..Tick::new(paint.unwrap_or_default(), LOOK)
        })
    }

    fn readings(&self) -> Value {
        json!({ "now": self.now })
    }
}

fn draw(code: &str, settings: &LanguageSettings) -> Paint {
    let chosen = settings.languages.iter().find(|l| l.language == code);
    let Some(color) = chosen.and_then(|l| color::parse_hex(&l.color)) else {
        return Paint::default();
    };
    Paint {
        strip: settings.bar.then(|| Frame::Colors(vec![color])),
        keys: settings.keys.then_some(color),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_the_languages_that_have_one() {
        let colored = |language: &str, color: &str| Colored {
            language: language.into(),
            name: String::new(),
            color: color.into(),
        };
        let mut settings = LanguageSettings {
            languages: vec![colored("bn-BD", "#00ff00"), colored("de-DE", "#ffd000")],
            ..LanguageSettings::default()
        };
        assert_eq!(draw("de-DE", &settings).keys, Some([255, 208, 0]));
        assert_eq!(draw("en-US", &settings), Paint::default());
        assert!(settings.check().is_ok());
        settings.languages[1].language = "bn-BD".into();
        let error = settings.check().unwrap_err().to_string();
        assert_eq!(error, "\"bn-BD\" has two colours");
        settings.languages[1] = colored("de-DE", "yellow");
        assert!(settings.check().is_err());
    }
}
