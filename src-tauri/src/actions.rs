//! What a hotkey can do beyond pressing other keys. This says what is meant;
//! `platform` and `commands` carry it out.

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};

/// The kinds of action, as the settings file names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Acts as another key (`value` is its name).
    Remap,
    /// Plays a macro (`value` is its text).
    Macro,
    /// Plays a macro from the library (`value` is its name).
    Play,
    /// Runs a command line.
    Run,
    /// Brings a program's window to the front, or starts it.
    Open,
    /// Changes how loud the computer is: `30`, `+5`, `-5` or `mute`.
    Volume,
    /// Plays sound through another device: its name, or `next`.
    Output,
    /// Moves the window in front (`value` is a place in `PLACES`).
    Window,
    /// `lock`, `sleep` or `screen-off`.
    System,
    /// Turns a feature of this app on or off (`value` is a `Switch`).
    Toggle,
    /// Stays with a profile until pressed again (`value` is its name).
    Profile,
    /// Shows a lighting scene until pressed again: its name, or `next`.
    Scene,
    /// Shows the hotkeys on the screen while the key is held.
    Overlay,
}

/// Something to do that is not about keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Run(String),
    Open(String),
    Volume(Volume),
    Output(String),
    Window(Move),
    System(Power),
    Toggle(Switch),
    Profile(String),
    Scene(String),
    /// Shows the hotkeys, or hides them again.
    Overlay(bool),
}

impl Act {
    /// The act an action and its value stand for; `None` for those about keys.
    pub fn parse(action: Action, value: &str) -> Result<Option<Self>> {
        let value = value.trim();
        Ok(Some(match action {
            Action::Remap | Action::Macro | Action::Play | Action::Overlay => return Ok(None),
            Action::Run => {
                ensure!(!value.is_empty(), "the command is empty");
                Self::Run(value.into())
            }
            Action::Open => {
                ensure!(!value.is_empty(), "choose the program to open");
                Self::Open(value.into())
            }
            Action::Volume => Self::Volume(
                Volume::parse(value)
                    .ok_or_else(|| anyhow!("the volume can be 0 to 100, +5, -5 or mute"))?,
            ),
            Action::Output => {
                ensure!(!value.is_empty(), "choose where sound should play");
                Self::Output(value.into())
            }
            Action::System => Self::System(
                Power::parse(value)
                    .ok_or_else(|| anyhow!("the computer can lock, sleep or screen-off"))?,
            ),
            Action::Window => Self::Window(
                Move::parse(value).ok_or_else(|| anyhow!("cannot move a window to \"{value}\""))?,
            ),
            Action::Toggle => Self::Toggle(
                Switch::parse(value).ok_or_else(|| anyhow!("cannot turn \"{value}\" on or off"))?,
            ),
            Action::Profile => Self::Profile(value.into()),
            Action::Scene => Self::Scene(value.into()),
        }))
    }
}

/// A feature of this app, or of the computer, that a key can turn on and off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// All the keyboard's lights: `rgb`.
    Rgb,
    /// The computer's microphone: `microphone`.
    Microphone,
    /// Neither sleep nor turn the screen off by itself: `awake`.
    Awake,
    /// A plugin, by its id: `plugin:music`.
    Plugin(String),
}

impl Switch {
    fn parse(text: &str) -> Option<Self> {
        match text.split_once(':') {
            None if text == "rgb" => Some(Self::Rgb),
            None if text == "microphone" => Some(Self::Microphone),
            None if text == "awake" => Some(Self::Awake),
            Some(("plugin", id)) if !id.is_empty() => Some(Self::Plugin(id.to_owned())),
            _ => None,
        }
    }
}

/// In percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volume {
    To(u8),
    By(i8),
    /// Silent, or as before.
    Mute,
}

impl Volume {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim_end_matches('%').trim_end();
        if text == "mute" {
            return Some(Self::Mute);
        }
        let number: i8 = text.parse().ok().filter(|n| (-100..=100).contains(n))?;
        Some(match text.starts_with(['+', '-']) {
            true => Self::By(number),
            false => Self::To(number as u8),
        })
    }
}

/// What the computer itself can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    ScreenOff,
}

impl Power {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "lock" => Some(Self::Lock),
            "sleep" => Some(Self::Sleep),
            "screen-off" => Some(Self::ScreenOff),
            _ => None,
        }
    }
}

/// Finds a name in a list, or with `next` the one after the `current`.
pub fn pick<'a>(names: &[&'a str], wanted: &str, current: Option<&str>) -> Option<&'a str> {
    if wanted != "next" {
        return names.iter().find(|name| **name == wanted).copied();
    }
    let at = names.iter().position(|name| Some(*name) == current);
    names
        .get(at.map_or(0, |at| (at + 1) % names.len()))
        .copied()
}

/// Part of a display, in halves of it: left, top, width and height.
pub type Part = [i32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    To(Part),
    /// Fills the display, or goes back to how it was.
    Maximize,
    Minimize,
    NextDisplay,
}

/// Where a window can go, as the settings file names it.
const PLACES: [(&str, Move); 11] = [
    ("left", Move::To([0, 0, 1, 2])),
    ("right", Move::To([1, 0, 1, 2])),
    ("top", Move::To([0, 0, 2, 1])),
    ("bottom", Move::To([0, 1, 2, 1])),
    ("top-left", Move::To([0, 0, 1, 1])),
    ("top-right", Move::To([1, 0, 1, 1])),
    ("bottom-left", Move::To([0, 1, 1, 1])),
    ("bottom-right", Move::To([1, 1, 1, 1])),
    ("maximize", Move::Maximize),
    ("minimize", Move::Minimize),
    ("next-display", Move::NextDisplay),
];

impl Move {
    fn parse(text: &str) -> Option<Self> {
        let place = PLACES.iter().find(|(name, _)| *name == text)?;
        Some(place.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_features_on_and_off() {
        assert_eq!(Switch::parse("rgb"), Some(Switch::Rgb));
        assert_eq!(Switch::parse("microphone"), Some(Switch::Microphone));
        let music = Switch::Plugin("music".into());
        assert_eq!(Switch::parse("plugin:music"), Some(music));
        for wrong in ["", "plugin", "plugin:", "lights", "rgb:1"] {
            assert_eq!(Switch::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn picks_a_name_or_the_next_one() {
        let names = ["a", "b", "c"];
        assert_eq!(pick(&names, "b", None), Some("b"));
        assert_eq!(pick(&names, "d", Some("a")), None);
        assert_eq!(pick(&names, "next", Some("a")), Some("b"));
        assert_eq!(pick(&names, "next", Some("c")), Some("a"));
        assert_eq!(pick(&names, "next", None), Some("a"));
        assert_eq!(pick(&[], "next", None), None);
    }

    #[test]
    fn sets_or_changes_the_volume() {
        assert_eq!(Volume::parse("30"), Some(Volume::To(30)));
        assert_eq!(Volume::parse("30 %"), Some(Volume::To(30)));
        assert_eq!(Volume::parse("+5"), Some(Volume::By(5)));
        assert_eq!(Volume::parse("-5%"), Some(Volume::By(-5)));
        assert_eq!(Volume::parse("mute"), Some(Volume::Mute));
        for wrong in ["", "loud", "101", "-101", "+", "1.5"] {
            assert_eq!(Volume::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn explains_values_it_cannot_use() {
        let error = |action, value| Act::parse(action, value).unwrap_err().to_string();
        assert_eq!(error(Action::Run, " "), "the command is empty");
        assert_eq!(error(Action::Open, ""), "choose the program to open");
        assert_eq!(
            error(Action::Window, "up"),
            "cannot move a window to \"up\""
        );
        assert_eq!(
            error(Action::Toggle, "fans"),
            "cannot turn \"fans\" on or off"
        );
        assert!(error(Action::Volume, "loud").contains("+5"));
        assert!(error(Action::System, "explode").contains("lock, sleep"));
        assert_eq!(error(Action::Output, ""), "choose where sound should play");
        assert_eq!(Act::parse(Action::Remap, "ESC").unwrap(), None);
    }
}
