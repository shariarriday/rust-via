//! How loud one app is. The OS modules list what plays, each `Stream` with the names of its
//! program; here it is told which of them belong to an app.

use anyhow::{Result, ensure};

use super::{Loudness, Stream, streams};
use crate::actions::{Turn, Volume};
use crate::label;
use crate::profiles::app_id;

/// Browsers that other programs have inside, and that play their sound. They count as the
/// program that started them.
const ENGINES: [&str; 3] = ["msedgewebview2", "qtwebengineprocess", "webkitwebprocess"];

/// Sets, changes or mutes the volume of everything an app plays.
pub fn set_app_volume(app: &str, volume: Volume) -> Result<()> {
    let all = streams_of(app)?;
    let volume = match volume {
        // All the same way, also when only some of them are muted.
        Volume::Mute(turn) if turn.after(overall(&all).muted) => Volume::Mute(Turn::On),
        Volume::Mute(_) => Volume::Mute(Turn::Off),
        volume => volume,
    };
    for stream in &all {
        stream.set(stream.now.after(volume))?;
    }
    Ok(())
}

pub fn app_loudness(app: &str) -> Result<Loudness> {
    Ok(overall(&streams_of(app)?))
}

fn streams_of(app: &str) -> Result<Vec<Stream>> {
    let mut all = streams()?;
    all.retain(|stream| stream.programs.iter().any(|program| is_same(program, app)));
    ensure!(!all.is_empty(), silent(app));
    Ok(all)
}

/// In quotes, so that a problem report leaves the name out.
fn silent(app: &str) -> String {
    let app = label::app_name(app);
    format!("\"{app}\" plays nothing at the moment, so it has no volume to set")
}

/// Programs are called `google-chrome` in one place and `Google Chrome` in another.
fn is_same(program: &str, app: &str) -> bool {
    let bare = |name: &str| -> String {
        let name = app_id(name);
        name.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let app = bare(app);
    !app.is_empty() && bare(program) == app
}

/// As loud as the loudest that can be heard.
fn overall(streams: &[Stream]) -> Loudness {
    let muted = streams.iter().all(|stream| stream.now.muted);
    let heard = streams.iter().filter(|stream| stream.now.muted == muted);
    Loudness {
        percent: heard.map(|stream| stream.now.percent).max().unwrap_or(0),
        muted,
    }
}

/// The program a process belongs to. `look` tells the parent of a process, and its file name.
pub fn program_behind(process: u32, look: impl Fn(u32) -> Option<(u32, String)>) -> Option<String> {
    let (mut parent, mut name) = look(process)?;
    // Not for ever, should two processes be each other's parent.
    for _ in 0..8 {
        if !ENGINES.contains(&app_id(&name).as_str()) {
            break;
        }
        let Some(next) = look(parent) else { break };
        (parent, name) = next;
    }
    Some(name)
}

impl Loudness {
    /// What becomes of it. Nothing gets louder than 100%, but what the user has turned up
    /// beyond that elsewhere stays so, and gets quieter from there.
    pub(super) fn after(self, volume: Volume) -> Self {
        let now = i32::from(self.percent);
        let set = |percent: i32| Self {
            percent: percent.clamp(0, now.max(100)) as u16,
            // Louder has to be heard.
            muted: self.muted && volume == Volume::To(0),
        };
        match volume {
            Volume::To(percent) => set(percent.into()),
            Volume::By(percent) => set(now + i32::from(percent)),
            Volume::Mute(turn) => Self {
                muted: turn.after(self.muted),
                ..self
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn loud(percent: u16, muted: bool) -> Loudness {
        Loudness { percent, muted }
    }

    #[test]
    fn sets_and_changes_how_loud_something_is() {
        for (before, volume, after) in [
            (loud(50, false), Volume::To(30), loud(30, false)),
            (loud(50, true), Volume::To(30), loud(30, false)),
            (loud(50, true), Volume::To(0), loud(0, true)),
            (loud(98, false), Volume::By(5), loud(100, false)),
            (loud(3, true), Volume::By(-5), loud(0, false)),
            (loud(100, false), Volume::By(5), loud(100, false)),
            // Turned up on purpose, with the settings of the desktop.
            (loud(150, false), Volume::By(5), loud(150, false)),
            (loud(150, false), Volume::By(-5), loud(145, false)),
            (loud(103, false), Volume::By(-5), loud(98, false)),
            (loud(150, false), Volume::To(100), loud(100, false)),
            (loud(50, false), Volume::Mute(Turn::Flip), loud(50, true)),
            (loud(50, true), Volume::Mute(Turn::Off), loud(50, false)),
        ] {
            assert_eq!(before.after(volume), after, "{before:?} {volume:?}");
        }
    }

    #[test]
    fn says_when_an_app_plays_nothing() {
        let expected = "\"Firefox\" plays nothing at the moment, so it has no volume to set";
        assert_eq!(silent("firefox.exe"), expected);
    }

    #[test]
    fn knows_programs_by_their_different_names() {
        assert!(is_same("firefox", "Firefox.exe"));
        assert!(is_same("Google Chrome", "google-chrome"));
        assert!(!is_same("firefox", "firefox-nightly"));
        assert!(!is_same("", "") && !is_same("--", "??"));
    }

    #[test]
    fn finds_the_program_that_has_a_browser_inside() {
        let processes = |process| {
            let (parent, name) = match process {
                1 => (0, "explorer.exe"),
                2 => (1, "ms-teams.exe"),
                3 => (2, "msedgewebview2.exe"),
                4 => (3, "msedgewebview2.exe"),
                5 => (1, "chrome.exe"),
                6 => (99, "msedgewebview2.exe"),
                7 => (7, "msedgewebview2.exe"),
                _ => return None,
            };
            Some((parent, name.to_owned()))
        };
        let behind = |process| program_behind(process, processes);
        assert_eq!(behind(4).as_deref(), Some("ms-teams.exe"));
        // Whoever started a program of its own is somebody else.
        assert_eq!(behind(5).as_deref(), Some("chrome.exe"));
        assert_eq!(behind(6).as_deref(), Some("msedgewebview2.exe"));
        assert_eq!(behind(7).as_deref(), Some("msedgewebview2.exe"));
        assert_eq!(behind(8), None);
    }
}
