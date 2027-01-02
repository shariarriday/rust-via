//! What a hotkey can do beyond pressing other keys. This says what is meant;
//! `platform` and `commands` carry it out.

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};

use crate::text::Change;

/// The kinds of action, as the settings file names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Acts as another key (`value` is its name).
    Remap,
    /// Plays a macro (`value` is its text).
    Macro,
    /// Plays a computer macro (`value` is its name).
    Play,
    /// Runs a command line.
    Run,
    /// Brings a program's window to the front, or starts it.
    Open,
    /// Changes how loud the computer is: `30`, `+5`, `-5`, or `mute` and which way. With
    /// `app` before it, the app in front.
    Volume,
    /// Plays sound through another device: its name, or `next`.
    Output,
    /// Has the app in front use another keyboard layout: its name, or `next`.
    Language,
    /// Makes the display with the window in front brighter or darker: `40`, `+10` or `-10`.
    Brightness,
    /// Moves the window in front (`value` is a place in `PLACES`), or with `on-top` keeps it
    /// above all others.
    Window,
    /// `lock`, `sleep` or `screen-off`.
    System,
    /// Changes the selected text (`value` is a `Change`).
    Text,
    /// Turns a feature of this app on or off (`value` is a `Switch`, and which way: see `Turn`).
    Toggle,
    /// Stays with a profile until pressed again (`value` is a `Wish`).
    Profile,
    /// Shows a lighting scene until pressed again: a `Wish`, or `next`.
    Scene,
    /// Shows the hotkeys on the screen while the key is held.
    Overlay,
    /// Turns the microphone on or mutes it while the key is held: `push` or `mute`.
    Talk,
    /// Keeps the key from every app.
    Nothing,
}

impl Action {
    /// The action the settings file calls so.
    pub fn named(name: &str) -> Result<Self> {
        Ok(serde_json::from_value(name.into())?)
    }
}

/// What actions can refer to by name. Whoever parses one has to know them, so none
/// can be left unchecked.
#[derive(Debug, Default)]
pub struct Names<'a> {
    pub profiles: Vec<&'a str>,
    pub scenes: Vec<&'a str>,
}

/// Something to do that is not about keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Run(String),
    Open(String),
    /// The same for a key. With the app in front already, it goes on to its next window.
    OpenNext(String),
    Volume(Volume),
    /// The same for the app in front.
    AppVolume(Volume),
    Brightness(Brightness),
    Output(String),
    Language(String),
    Window(Move),
    /// Keeps the window in front above all others.
    OnTop(Turn),
    System(Power),
    Text(Change),
    Toggle(Switch, Turn),
    Profile(Wish),
    Scene(Wish),
    /// Shows the hotkeys, or hides them again.
    Overlay(bool),
}

impl Act {
    /// The act an action and its value stand for; `None` for those about keys.
    pub fn parse(action: Action, value: &str, names: &Names) -> Result<Option<Self>> {
        let value = value.trim();
        Ok(Some(match action {
            Action::Remap
            | Action::Macro
            | Action::Play
            | Action::Overlay
            | Action::Talk
            | Action::Nothing => return Ok(None),
            Action::Run => {
                ensure!(!value.is_empty(), "the command is empty");
                Self::Run(value.into())
            }
            Action::Open => {
                ensure!(!value.is_empty(), "choose the program to open");
                Self::Open(value.into())
            }
            Action::Volume => {
                let app = value.strip_prefix("app ");
                let volume = Volume::parse(app.unwrap_or(value).trim_start())
                    .ok_or_else(|| anyhow!("the volume can be 0 to 100, +5, -5 or mute"))?;
                match app {
                    Some(_) => Self::AppVolume(volume),
                    None => Self::Volume(volume),
                }
            }
            Action::Brightness => Self::Brightness(
                Brightness::parse(value)
                    .ok_or_else(|| anyhow!("the brightness can be 1 to 100, +10 or -10"))?,
            ),
            Action::Output => {
                ensure!(!value.is_empty(), "choose where sound should play");
                Self::Output(value.into())
            }
            Action::Language => {
                ensure!(!value.is_empty(), "choose a keyboard layout");
                Self::Language(value.into())
            }
            Action::System => Self::System(
                Power::parse(value)
                    .ok_or_else(|| anyhow!("the computer can lock, sleep or screen-off"))?,
            ),
            Action::Window => match Turn::split(value) {
                ("on-top", turn) => Self::OnTop(turn),
                _ => Self::Window(
                    Move::parse(value)
                        .ok_or_else(|| anyhow!("cannot move a window to \"{value}\""))?,
                ),
            },
            Action::Text => Self::Text(
                Change::parse(value).ok_or_else(|| anyhow!("cannot change text to \"{value}\""))?,
            ),
            Action::Toggle => {
                let (what, turn) = Turn::split(value);
                let what = Switch::parse(what)
                    .ok_or_else(|| anyhow!("cannot turn \"{value}\" on or off"))?;
                Self::Toggle(what, turn)
            }
            Action::Profile => Self::Profile(
                Wish::parse(value, &names.profiles)
                    .ok_or_else(|| anyhow!("there is no profile called \"{value}\""))?,
            ),
            // No scene can be called that.
            Action::Scene if value == "next" => Self::Scene(Wish::Next),
            Action::Scene => Self::Scene(
                Wish::parse(value, &names.scenes)
                    .ok_or_else(|| anyhow!("there is no lighting scene called \"{value}\""))?,
            ),
        }))
    }

    /// What it is when a key is pressed for it, and so somebody looks.
    pub fn by_key(self) -> Self {
        match self {
            Self::Open(app) => Self::OpenNext(app),
            act => act,
        }
    }

    /// Whether it goes on while its key is held.
    pub fn goes_on(&self) -> bool {
        matches!(
            self,
            Self::Volume(Volume::By(_)) | Self::AppVolume(Volume::By(_))
        )
    }

    /// Whether doing it again undoes it, so it needs somebody who sees how it is now.
    pub fn flips(&self) -> bool {
        matches!(
            self,
            Self::Toggle(_, Turn::Flip)
                | Self::Volume(Volume::Mute(Turn::Flip))
                | Self::AppVolume(Volume::Mute(Turn::Flip))
                | Self::Window(Move::Maximize(Turn::Flip))
                | Self::OnTop(Turn::Flip)
                | Self::Profile(Wish::One(_, Turn::Flip))
                | Self::Scene(Wish::One(_, Turn::Flip))
        )
    }

    /// Whether it presses keys: those that copy and paste.
    pub fn types(&self) -> bool {
        matches!(self, Self::Text(_))
    }

    /// Whether another app may come to the front because of it.
    pub fn switches_apps(&self) -> bool {
        matches!(
            self,
            Self::Run(_) | Self::Open(_) | Self::OpenNext(_) | Self::Window(_) | Self::System(_)
        )
    }
}

/// Which way to turn something: `rgb on`, `rgb off`, or `rgb` alone for the other way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Flip,
    On,
    Off,
}

impl Turn {
    /// Tells what to turn from the way to turn it.
    fn split(text: &str) -> (&str, Self) {
        match text.rsplit_once(' ') {
            Some((what, "on")) => (what, Self::On),
            Some((what, "off")) => (what, Self::Off),
            _ => (text, Self::Flip),
        }
    }

    /// The same for its opposite: muting is turning sound off.
    pub fn other_way(self) -> Self {
        match self {
            Self::Flip => Self::Flip,
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }

    /// Whether it is on afterwards.
    pub fn after(self, on: bool) -> bool {
        match self {
            Self::Flip => !on,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// Which scene to show, or which profile to stay with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    /// The one after the current one.
    Next,
    /// `none`.
    Nothing,
    One(String, Turn),
}

impl Wish {
    fn parse(text: &str, names: &[&str]) -> Option<Self> {
        let one = |name: &str, turn| {
            let known = names.contains(&name);
            known.then(|| Self::One(name.to_owned(), turn))
        };
        let (name, turn) = Turn::split(text);
        // Something may be called "none" or "Lights off": its name goes first.
        one(text, Turn::Flip)
            .or_else(|| (text == "none").then_some(Self::Nothing))
            .or_else(|| one(name, turn))
    }

    /// The one in use afterwards.
    pub fn after(&self, current: Option<&str>, names: &[&str]) -> Option<String> {
        let current_is = |name: &str| current == Some(name);
        let next = match self {
            Self::Nothing => None,
            // With only one there is, the next one is none.
            Self::Next => pick(names, "next", current).filter(|name| !current_is(name)),
            Self::One(name, Turn::Off) => current.filter(|now| now != name),
            Self::One(name, turn) => turn.after(current_is(name)).then_some(name.as_str()),
        };
        next.map(str::to_owned)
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
    Mute(Turn),
}

impl Volume {
    fn parse(text: &str) -> Option<Self> {
        if let ("mute", turn) = Turn::split(text) {
            return Some(Self::Mute(turn));
        }
        Some(match level(text)? {
            (number, true) => Self::By(number),
            (number, false) => Self::To(number as u8),
        })
    }
}

/// A number up to 100, such as `30` or `-5%`, and whether it is to be added.
fn level(text: &str) -> Option<(i8, bool)> {
    let text = text.trim_end_matches('%').trim_end();
    let number = text.parse().ok().filter(|n| (-100..=100).contains(n))?;
    Some((number, text.starts_with(['+', '-'])))
}

/// How bright to make a display, in percent. Never 0: some are black then, and nobody sees how
/// to undo it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brightness {
    To(u8),
    By(i8),
}

impl Brightness {
    fn parse(text: &str) -> Option<Self> {
        match level(text)? {
            (number, true) => Some(Self::By(number)),
            (0, false) => None,
            (number, false) => Some(Self::To(number as u8)),
        }
    }

    /// What becomes of it.
    pub fn after(self, now: u8) -> u8 {
        let next = match self {
            Self::To(percent) => i16::from(percent),
            Self::By(percent) => i16::from(now) + i16::from(percent),
        };
        next.clamp(1, 100) as u8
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

/// Part of a display, in sixths of it: left, top, width and height.
pub type Part = [i32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    To(Part),
    /// The middle of the display, at the window's own size.
    Middle,
    /// A half at this side, and when asked again a third, two thirds and the half once more.
    Cycle(Side),
    /// Fills the display, or goes back to how it was.
    Maximize(Turn),
    Minimize,
    NextDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// How much of a display's width a window takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    Half,
    Third,
    TwoThirds,
}

impl Share {
    pub const COUNT: usize = 3;

    /// The one that comes after it in `Move::Cycle`.
    pub fn next(self) -> Self {
        match self {
            Self::Half => Self::Third,
            Self::Third => Self::TwoThirds,
            Self::TwoThirds => Self::Half,
        }
    }
}

impl Side {
    pub fn part(self, share: Share) -> Part {
        let width = match share {
            Share::Half => 3,
            Share::Third => 2,
            Share::TwoThirds => 4,
        };
        match self {
            Self::Left => [0, 0, width, 6],
            Self::Right => [6 - width, 0, width, 6],
        }
    }
}

/// Where a window can go, as the settings file names it.
const PLACES: [(&str, Move); 21] = [
    ("left", Move::To([0, 0, 3, 6])),
    ("right", Move::To([3, 0, 3, 6])),
    ("top", Move::To([0, 0, 6, 3])),
    ("bottom", Move::To([0, 3, 6, 3])),
    ("top-left", Move::To([0, 0, 3, 3])),
    ("top-right", Move::To([3, 0, 3, 3])),
    ("bottom-left", Move::To([0, 3, 3, 3])),
    ("bottom-right", Move::To([3, 3, 3, 3])),
    ("left-third", Move::To([0, 0, 2, 6])),
    ("middle-third", Move::To([2, 0, 2, 6])),
    ("right-third", Move::To([4, 0, 2, 6])),
    ("left-two-thirds", Move::To([0, 0, 4, 6])),
    ("right-two-thirds", Move::To([2, 0, 4, 6])),
    ("left-cycle", Move::Cycle(Side::Left)),
    ("right-cycle", Move::Cycle(Side::Right)),
    ("middle", Move::Middle),
    ("maximize", Move::Maximize(Turn::Flip)),
    ("maximize on", Move::Maximize(Turn::On)),
    ("maximize off", Move::Maximize(Turn::Off)),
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
        assert_eq!(Volume::parse("mute"), Some(Volume::Mute(Turn::Flip)));
        assert_eq!(Volume::parse("mute on"), Some(Volume::Mute(Turn::On)));
        for wrong in ["", "loud", "101", "-101", "+", "1.5", "loud on"] {
            assert_eq!(Volume::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn sets_the_volume_of_everything_or_of_the_app_in_front() {
        let parse = |value| Act::parse(Action::Volume, value, &Names::default());
        let is = |value, act| assert_eq!(parse(value).unwrap(), Some(act), "{value}");
        is("40", Act::Volume(Volume::To(40)));
        is("app 40", Act::AppVolume(Volume::To(40)));
        is("app -5%", Act::AppVolume(Volume::By(-5)));
        is("app mute", Act::AppVolume(Volume::Mute(Turn::Flip)));
        assert!(parse("app mute").unwrap().unwrap().flips());
        for wrong in ["app", "app ", "app loud", "apps 40", "40 app"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn makes_a_display_brighter_but_never_black() {
        let parse = |value| Act::parse(Action::Brightness, value, &Names::default());
        let is = |value, act| assert_eq!(parse(value).unwrap(), Some(Act::Brightness(act)));
        is("40", Brightness::To(40));
        is("+10", Brightness::By(10));
        is("-10 %", Brightness::By(-10));
        for wrong in ["", "0", "0%", "101", "mute", "app 40", "bright"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
        assert_eq!(Brightness::By(10).after(95), 100);
        assert_eq!(Brightness::By(-10).after(10), 1);
        assert_eq!(Brightness::To(40).after(0), 40);
        assert!(!Act::Brightness(Brightness::By(10)).goes_on());
    }

    #[test]
    fn explains_values_it_cannot_use() {
        let names = Names::default();
        let parse = |action, value| Act::parse(action, value, &names);
        let error = |action, value| parse(action, value).unwrap_err().to_string();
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
        assert_eq!(
            error(Action::Text, "bold"),
            "cannot change text to \"bold\""
        );
        assert_eq!(error(Action::Output, ""), "choose where sound should play");
        assert_eq!(error(Action::Language, " "), "choose a keyboard layout");
        assert_eq!(
            error(Action::Scene, "Calm on"),
            "there is no lighting scene called \"Calm on\""
        );
        assert_eq!(parse(Action::Remap, "ESC").unwrap(), None);
    }

    #[test]
    fn keeps_a_window_on_top_or_moves_it() {
        let parse = |value| Act::parse(Action::Window, value, &Names::default());
        let is = |value, act| assert_eq!(parse(value).unwrap(), Some(act), "{value}");
        is("on-top", Act::OnTop(Turn::Flip));
        is("on-top on", Act::OnTop(Turn::On));
        is("on-top off", Act::OnTop(Turn::Off));
        is("top", Act::Window(Move::To([0, 0, 6, 3])));
        is("right-two-thirds", Act::Window(Move::To([2, 0, 4, 6])));
        is("left-cycle", Act::Window(Move::Cycle(Side::Left)));
        is("middle", Act::Window(Move::Middle));
        is("maximize off", Act::Window(Move::Maximize(Turn::Off)));
        assert!(parse("on").is_err() && parse("left on").is_err());
        // Another app comes to the front with some, but not with this.
        let switches = |value| parse(value).unwrap().unwrap().switches_apps();
        assert!(switches("minimize") && !switches("on-top"));
    }

    #[test]
    fn says_which_way_to_turn_something() {
        let names = Names {
            profiles: vec!["Games", "none"],
            scenes: vec!["Lights", "Lights off", "Red"],
        };
        let parse = |action, value| Act::parse(action, value, &names).unwrap().unwrap();
        let toggle = |value| parse(Action::Toggle, value);
        assert_eq!(toggle("rgb"), Act::Toggle(Switch::Rgb, Turn::Flip));
        assert_eq!(toggle("rgb on"), Act::Toggle(Switch::Rgb, Turn::On));
        let timer = Switch::Plugin("timer".into());
        assert_eq!(toggle("plugin:timer off"), Act::Toggle(timer, Turn::Off));

        let one = |name: &str, turn| Wish::One(name.into(), turn);
        for (value, wish) in [
            ("Red", one("Red", Turn::Flip)),
            ("Red on", one("Red", Turn::On)),
            // A scene with such a name is meant by it, as before there were ways to turn.
            ("Lights off", one("Lights off", Turn::Flip)),
            ("Lights off off", one("Lights off", Turn::Off)),
            ("Lights on", one("Lights", Turn::On)),
            ("none", Wish::Nothing),
            ("next", Wish::Next),
        ] {
            assert_eq!(parse(Action::Scene, value), Act::Scene(wish), "{value}");
        }
        let none = parse(Action::Profile, "none");
        assert_eq!(none, Act::Profile(one("none", Turn::Flip)));

        for (action, value, flips) in [
            (Action::Toggle, "rgb", true),
            (Action::Toggle, "rgb off", false),
            (Action::Scene, "Red", true),
            (Action::Scene, "Red on", false),
            (Action::Scene, "none", false),
            (Action::Scene, "next", false),
            (Action::Profile, "Games", true),
            (Action::Volume, "mute", true),
            (Action::Volume, "mute off", false),
            (Action::Window, "maximize", true),
            (Action::Window, "on-top", true),
            (Action::Window, "on-top off", false),
            (Action::Window, "maximize on", false),
            (Action::Window, "left", false),
        ] {
            assert_eq!(parse(action, value).flips(), flips, "{value}");
        }
    }

    #[test]
    fn shows_ends_or_moves_on() {
        let names = ["a", "b"];
        let after = |wish: &Wish, current| wish.after(current, &names);
        let one = |turn| Wish::One("a".into(), turn);
        let some = |name: &str| Some(name.to_owned());
        for (turn, from_nothing, from_itself, from_another) in [
            (Turn::Flip, some("a"), None, some("a")),
            (Turn::On, some("a"), some("a"), some("a")),
            (Turn::Off, None, None, some("b")),
        ] {
            assert_eq!(after(&one(turn), None), from_nothing, "{turn:?}");
            assert_eq!(after(&one(turn), Some("a")), from_itself, "{turn:?}");
            assert_eq!(after(&one(turn), Some("b")), from_another, "{turn:?}");
        }
        assert_eq!(after(&Wish::Nothing, Some("a")), None);
        assert_eq!(after(&Wish::Next, Some("a")), some("b"));
        assert_eq!(Wish::Next.after(Some("a"), &["a"]), None, "the only one");
    }
}
