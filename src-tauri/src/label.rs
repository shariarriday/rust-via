//! A word on the screen about what a hotkey or a script did, where nothing else shows
//! it, and about what failed. It says what came of it, not what was asked for.

use std::fmt;
use std::iter;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::Serialize;

use crate::actions::Act;
use crate::platform::{Loudness, Placed, Shine};
use crate::{lock, store};

/// Long enough for a few words.
const GLANCE: Duration = Duration::from_millis(1500);
/// Why something failed is a whole sentence.
const READ: Duration = Duration::from_secs(5);

/// What became of something that was wanted.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Done(Act),
    /// Why not, in the words of the Profiles tab.
    Failed(String),
}

/// How things are after an act that shows nothing by itself.
#[derive(Debug, PartialEq)]
pub enum Now {
    Volume(Loudness),
    /// How loud one app is.
    App(String, Loudness),
    /// How bright a display is.
    Brightness(Shine),
    /// The device that plays sound.
    Output(String),
    /// The keyboard layout in use.
    Layout(String),
    Microphone {
        muted: bool,
    },
    Lights(bool),
    Awake(bool),
    /// That of the computer, where sending it to sleep does no more.
    ScreenOff,
    /// The window in front stays above the others.
    OnTop(bool),
    /// Which of several places a window has now.
    Placed(Placed),
    /// A plugin, by its name.
    Plugin(String, bool),
    Scene(Option<String>),
    /// The profile the user stays with.
    Profile(Option<String>),
    /// None was selected, so none was changed.
    NoText,
    /// Nor is there a word to type again.
    NoWord,
}

impl fmt::Display for Now {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let word = |on: &bool| if *on { "on" } else { "off" };
        match self {
            Self::Volume(now) if now.muted => write!(f, "Sound muted"),
            Self::Volume(now) => write!(f, "Volume {}%", now.percent),
            Self::App(app, now) if now.muted => write!(f, "{} muted", app_name(app)),
            Self::App(app, now) => write!(f, "{} {}%", app_name(app), now.percent),
            Self::Brightness(now) => match &now.display {
                Some(name) => write!(f, "{name}: brightness {}%", now.percent),
                None => write!(f, "Brightness {}%", now.percent),
            },
            Self::Output(name) => write!(f, "Sound: {name}"),
            Self::Layout(name) => write!(f, "Keyboard: {name}"),
            Self::Microphone { muted: true } => write!(f, "Microphone muted"),
            Self::Microphone { muted: false } => write!(f, "Microphone on"),
            Self::Lights(on) => write!(f, "Keyboard lights {}", word(on)),
            Self::Awake(true) => write!(f, "Staying awake"),
            Self::Awake(false) => write!(f, "May go to sleep again"),
            Self::ScreenOff => write!(f, "Screen off"),
            Self::OnTop(true) => write!(f, "Stays on top"),
            Self::OnTop(false) => write!(f, "No longer on top"),
            Self::Placed(now) => write!(f, "{now}"),
            Self::Plugin(name, on) => write!(f, "Live lights: {name} {}", word(on)),
            Self::Scene(Some(name)) => write!(f, "Scene: {name}"),
            Self::Scene(None) => write!(f, "No scene"),
            Self::Profile(Some(name)) => write!(f, "Profile: {name}"),
            Self::Profile(None) => write!(f, "Profile: follows the app in front"),
            Self::NoText => write!(f, "No text is selected"),
            Self::NoWord => write!(f, "No word was just typed, and no text is selected"),
        }
    }
}

/// A program as people call it: `firefox.exe` is Firefox.
pub fn app_name(program: &str) -> String {
    let program = program.trim();
    let bare = match program.to_ascii_lowercase().strip_suffix(".exe") {
        Some(name) => &program[..name.len()],
        None => program,
    };
    let mut letters = bare.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// What is on the screen for a moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Label {
    pub text: String,
    pub failed: bool,
}

/// For the UI.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub on: bool,
    /// The desktop may give the label's window the keys, which nobody wants.
    pub takes_focus: bool,
}

pub struct Labels {
    path: PathBuf,
    /// What the user chose, if anything.
    chosen: Mutex<Option<bool>>,
    takes_focus: bool,
    told: Sender<Told>,
}

impl Labels {
    /// `came_of` looks at how things are after an act, and `show` puts a label on the
    /// screen or takes it off. On unless the user said otherwise, or the desktop may give
    /// its window the focus.
    pub fn start(
        path: PathBuf,
        takes_focus: bool,
        came_of: impl Fn(&Act) -> Option<Now> + Send + 'static,
        show: impl Fn(Option<Label>) -> Result<()> + Send + 'static,
    ) -> Arc<Self> {
        let (told, news) = mpsc::channel();
        // Its own thread, so that no key waits for the screen.
        thread::spawn(move || follow(&news, came_of, show));
        Arc::new(Self {
            chosen: Mutex::new(store::load_or_default(&path).0),
            path,
            takes_focus,
            told,
        })
    }

    pub fn tell(&self, told: Told) {
        if self.is_on() {
            let _ = self.told.send(told);
        }
    }

    pub fn is_on(&self) -> bool {
        lock(&self.chosen).unwrap_or(!self.takes_focus)
    }

    pub fn status(&self) -> Status {
        Status {
            on: self.is_on(),
            takes_focus: self.takes_focus,
        }
    }

    pub fn turn(&self, on: bool) -> Result<()> {
        store::save(&self.path, &on)?;
        *lock(&self.chosen) = Some(on);
        Ok(())
    }
}

/// Shows one label at a time: a later one takes its place at once.
fn follow(
    news: &Receiver<Told>,
    came_of: impl Fn(&Act) -> Option<Now>,
    show: impl Fn(Option<Label>) -> Result<()>,
) {
    let mut until: Option<Instant> = None;
    loop {
        let next = match until {
            Some(until) => news.recv_timeout(until.saturating_duration_since(Instant::now())),
            None => news.recv().map_err(RecvTimeoutError::from),
        };
        let label = match next {
            Ok(first) => {
                let all: Vec<Told> = iter::once(first).chain(news.try_iter()).collect();
                let label = |told| label(told, &came_of);
                let Some(latest) = all.into_iter().rev().find_map(label) else {
                    continue;
                };
                Some(latest)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let time = label
            .as_ref()
            .map(|label| if label.failed { READ } else { GLANCE });
        if let Err(error) = show(label) {
            eprintln!("could not show what a hotkey did: {error:#}");
        }
        until = time.map(|time| Instant::now() + time);
    }
}

fn label(told: Told, came_of: impl Fn(&Act) -> Option<Now>) -> Option<Label> {
    let (text, failed) = match told {
        Told::Done(act) => (came_of(&act)?.to_string(), false),
        Told::Failed(why) => (why, true),
    };
    Some(Label { text, failed })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::actions::{Share, Side, Volume};

    /// Labels in a file of their own, and what they put on the screen.
    fn labels(name: &str, takes_focus: bool) -> (Arc<Labels>, Receiver<Option<Label>>) {
        let file = format!("rust-via-label-{name}-{}.json", std::process::id());
        let (screen, shown) = mpsc::channel();
        let labels = Labels::start(
            std::env::temp_dir().join(file),
            takes_focus,
            |act| match act {
                Act::Volume(Volume::To(percent)) => Some(Now::Volume(Loudness {
                    percent: u16::from(*percent),
                    muted: false,
                })),
                _ => None,
            },
            move |label| Ok(screen.send(label)?),
        );
        (labels, shown)
    }

    fn volume(percent: u8) -> Told {
        Told::Done(Act::Volume(Volume::To(percent)))
    }

    fn text(label: Option<Label>) -> String {
        label.expect("a label").text
    }

    #[test]
    fn says_how_things_are_now() {
        let loud = |muted| Now::Volume(Loudness { percent: 40, muted });
        let app = |name: &str, muted| Now::App(name.into(), Loudness { percent: 40, muted });
        let bright = |display: Option<&str>| {
            let (display, percent) = (display.map(str::to_owned), 40);
            Now::Brightness(Shine { display, percent })
        };
        let placed = |fits| {
            let (side, share) = (Side::Right, Share::TwoThirds);
            Now::Placed(Placed { side, share, fits })
        };
        for (now, words) in [
            (bright(None), "Brightness 40%"),
            (bright(Some("LG HDR 4K")), "LG HDR 4K: brightness 40%"),
            (loud(false), "Volume 40%"),
            (loud(true), "Sound muted"),
            (app("firefox.exe", false), "Firefox 40%"),
            (app("Zoom", true), "Zoom muted"),
            (Now::Output("Headset".into()), "Sound: Headset"),
            (Now::Layout("Russian".into()), "Keyboard: Russian"),
            (Now::Microphone { muted: true }, "Microphone muted"),
            (Now::Lights(false), "Keyboard lights off"),
            (Now::Awake(true), "Staying awake"),
            (Now::ScreenOff, "Screen off"),
            (Now::OnTop(true), "Stays on top"),
            (Now::OnTop(false), "No longer on top"),
            (placed(true), "Right two thirds"),
            (
                placed(false),
                "Right two thirds, as far as this window allows",
            ),
            (Now::Plugin("Volume".into(), true), "Live lights: Volume on"),
            (Now::Scene(Some("Film night".into())), "Scene: Film night"),
            (Now::Profile(Some("Work".into())), "Profile: Work"),
            (Now::NoText, "No text is selected"),
        ] {
            assert_eq!(now.to_string(), words);
        }
    }

    #[test]
    fn updates_one_label_and_takes_it_off() {
        let (labels, shown) = labels("series", false);
        let begun = Instant::now();
        for percent in [40, 45, 50] {
            labels.tell(volume(percent));
        }
        // Shows itself, and leaves the label alone.
        labels.tell(Told::Done(Act::Open("firefox".into())));
        let all: Vec<_> = shown.iter().take_while(Option::is_some).collect();
        assert_eq!(text(all.last().unwrap().clone()), "Volume 50%");
        assert!(all.len() <= 3, "none waits for the one before: {all:?}");
        assert!(begun.elapsed() >= GLANCE);

        labels.tell(Told::Failed("no".into()));
        let label = shown.recv().unwrap();
        assert!(label.unwrap().failed);
        // It does not wait until that has been read either.
        labels.tell(volume(10));
        assert_eq!(text(shown.recv().unwrap()), "Volume 10%");
    }

    #[test]
    fn shows_nothing_while_it_is_off() {
        let (labels, shown) = labels("off", false);
        labels.turn(false).unwrap();
        labels.tell(volume(40));
        labels.tell(Told::Failed("no".into()));
        labels.turn(true).unwrap();
        labels.tell(volume(50));
        assert_eq!(text(shown.recv().unwrap()), "Volume 50%");

        // Where its window may take the keys, only when the user wants it all the same.
        fs::remove_file(&labels.path).unwrap();
        let (labels, _) = self::labels("off", true);
        assert!(!labels.is_on() && labels.status().takes_focus);
        labels.turn(true).unwrap();
        let (labels, _) = self::labels("off", true);
        assert!(labels.is_on(), "remembered");
        fs::remove_file(&labels.path).unwrap();
    }
}
