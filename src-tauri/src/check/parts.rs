//! The parts to look at. Each asks for the facts, and hands them to a function that says
//! what they mean.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Error, Result, anyhow};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use super::uses::Uses;
use super::{Found, Help, Part, State};
use crate::background::{Background, Sight};
use crate::commands::settings_path;
use crate::device::{Connection, DeviceInfo, Refusal, driver_for, keymap, probe};
use crate::engine::Engine;
use crate::lighting::{self, Lights, StripState};
use crate::platform::{
    self, ANY_KEYBOARD, Dropped, Layouts, Loudness, Microphone, NO_KEYBOARD, Sensors, Shine, Vitals,
};
use crate::plugins::{Brief, Host};
use crate::{lock, plugins};

const RESUME: &str = "Turn off Pause in the Profiles tab or in the tray.";

/// Every part, in the order of the list.
pub fn all(app: &AppHandle) -> Vec<Part> {
    let part = |name, look: fn(&AppHandle, Instant) -> Found| {
        let app = app.clone();
        let look = Box::new(move |begun| look(&app, begun));
        Part { name, look }
    };
    vec![
        part("Keyboard", |app, _| {
            let connection = app.state::<Arc<Connection>>();
            let version = connection.with(|via, _, _| keymap::protocol_version(via));
            keyboard(connection.info(), connection.refusal(), version)
        }),
        part("Key presses", |app, begun| keys(&Keys::look(app, begun))),
        part("Typing for you", |app, _| {
            // On Linux the keyboard is also taken over to hold back second presses.
            let fixes = !ANY_KEYBOARD && lock(&engine(app)).typing.fixes();
            typing(platform::typed(), uses(app).keys || fixes, ANY_KEYBOARD)
        }),
        part("App in front", |app, _| {
            let background = app.state::<Arc<Background>>();
            front(&background.sight(), background.status().app, uses(app).apps)
        }),
        part("Titles of windows", |app, _| {
            let sight = app.state::<Arc<Background>>().sight();
            titles(sight.titles, uses(app).titles)
        }),
        part("Keyboard layout", |app, _| {
            layout(platform::layouts(), uses(app).layouts)
        }),
        part("Sound volume", |app, _| {
            let none = platform::sound_outputs().is_ok_and(|all| all.is_empty());
            let now = match none {
                true => Ok(None),
                false => platform::loudness().map(Some),
            };
            sound(now, uses(app).sound)
        }),
        part("Microphone", |app, _| {
            let all = platform::usual_microphones();
            let now = all.and_then(|all| match all.is_empty() {
                true => Ok(None),
                false => platform::microphone().map(Some),
            });
            microphone(now, uses(app).microphone)
        }),
        part("Screen brightness", |app, _| {
            brightness(platform::read_brightness(), uses(app).brightness)
        }),
        part("Clipboard", |app, _| {
            clipboard(platform::clipboard_in_reach(), uses(app).clipboard)
        }),
        part("Lights", |app, _| {
            let connection = app.state::<Arc<Connection>>();
            let answers = connection.with(|via, info, _| {
                let backlight = driver_for(info).backlight(via)?;
                let asked = backlight.map(|light| probe(via, light.effect));
                Ok(asked.transpose()?.flatten().is_some())
            });
            lights(&app.state::<Arc<Lights>>().status(), answers)
        }),
        part("Light bar", |app, _| {
            bar(&app.state::<Arc<Lights>>().status())
        }),
        part("Temperatures", |app, _| {
            // It is content with whatever its settings do without.
            let misses = |plugin: &Brief| plugin.manifest.id == "system" && plugin.fails();
            let needed = app.state::<Arc<Host>>().briefs().iter().any(misses);
            temperatures(&Sensors::new().read(), needed)
        }),
        part("Live lights", |app, _| {
            let host = app.state::<Arc<Host>>();
            let paused = app.state::<Arc<Background>>().config().paused;
            plugins(&host.briefs(), host.folder().problems.len(), paused)
        }),
        part("Settings folder", |app, _| {
            // Not a name that anything else has there.
            folder(settings_path(app, "check.tmp").and_then(|path| try_writing(&path)))
        }),
        part("Start at login", |app, _| {
            let on = app.autolaunch().is_enabled();
            login(on.map_err(|error| anyhow!("{error}")))
        }),
    ]
}

fn engine(app: &AppHandle) -> Arc<Mutex<Engine>> {
    app.state::<Arc<Background>>().engine()
}

fn uses(app: &AppHandle) -> Uses {
    let host = app.state::<Arc<Host>>();
    let config = app.state::<Arc<Background>>().config();
    Uses::of(&config, |id| host.is_on(id))
}

/// An error as a sentence of its own.
fn sentence(error: &Error) -> String {
    let text = format!("{error:#}");
    let mut rest = text.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    let end = if text.ends_with(['.', '!', '?']) {
        ""
    } else {
        "."
    };
    first.chain(rest).collect::<String>() + end
}

fn keyboard(
    used: Option<DeviceInfo>,
    refusal: Option<Refusal>,
    version: Result<Option<u16>>,
) -> Found {
    let name = used.map(|info| info.name);
    match (name, version, refusal) {
        (Some(name), Ok(Some(version)), _) => {
            Found::works(format!("{name} answers, with VIA protocol {version}."))
        }
        (_, _, Some(refusal)) => {
            let text = match &refusal.keyboard {
                Some(info) => format!("{} is plugged in, but cannot be opened.", info.name),
                None => "Keyboards cannot be looked for.".into(),
            };
            Found::fails(text).with(Some(Help::Access(refusal)))
        }
        (Some(name), Err(error), _) => Found::fails(format!(
            "{name} does not answer. {} Unplug it and plug it back in.",
            sentence(&error)
        )),
        _ => Found::fails(
            "No VIA keyboard is found. Use its USB cable: VIA does not work over Bluetooth or \
             2.4 GHz.",
        ),
    }
}

/// What tells whether key presses reach the app.
#[derive(Default)]
struct Keys {
    /// Something changes what keys do, unless paused: hotkeys, or holding back second presses.
    changed: bool,
    /// Presses are counted, even while paused.
    counted: bool,
    paused: bool,
    /// Why they do not arrive.
    problem: Option<String>,
    keyboard: Option<DeviceInfo>,
    any_keyboard: bool,
    watched: bool,
    /// One went down since the user asked.
    came: bool,
    /// How often Windows seems to have stopped telling about them.
    dropped: Option<Dropped>,
}

impl Keys {
    fn look(app: &AppHandle, begun: Instant) -> Self {
        let background = app.state::<Arc<Background>>();
        let keyboard = app.state::<Arc<Connection>>().info();
        let (watched, came, fixes, counted) = {
            let engine = engine(app);
            let engine = lock(&engine);
            let typing = &engine.typing;
            let came = typing.has_come_since(begun);
            let watched = platform::watches_keys(&engine);
            (watched, came, typing.fixes(), typing.is_on())
        };
        let model = keyboard.as_ref().map(DeviceInfo::model);
        let reach = || {
            let model = model.filter(|_| !watched)?;
            let model = (model.vendor_id, model.product_id);
            platform::can_watch_keys(model).err()
        };
        Self {
            changed: uses(app).keys || fixes,
            counted,
            paused: background.config().paused,
            problem: background
                .keys_problem()
                .or_else(|| reach().map(|error| sentence(&error))),
            keyboard,
            any_keyboard: ANY_KEYBOARD,
            watched,
            came,
            dropped: platform::dropped(),
        }
    }
}

/// What to add when Windows seems to have stopped telling about keys; nothing otherwise.
fn about_drops(dropped: Option<Dropped>) -> String {
    let Some(Dropped { times, last }) = dropped else {
        return String::new();
    };
    let times = match times {
        1 => "once".into(),
        times => format!("{times} times"),
    };
    format!(
        " Since the app started, Windows seems to have stopped telling it about keys {times}, the \
         last time {}, as it may when an answer comes too late. The app has asked anew since.",
        ago(last.elapsed())
    )
}

fn ago(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    let (count, unit) = match minutes {
        0 => return "less than a minute ago".into(),
        1..60 => (minutes, "minute"),
        _ => (minutes / 60, "hour"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

fn keys(facts: &Keys) -> Found {
    let drops = about_drops(facts.dropped);
    let from = match &facts.keyboard {
        Some(info) if !facts.any_keyboard => format!(" on the {}", info.name),
        _ => String::new(),
    };
    let needed = facts.changed || facts.counted;
    if facts.paused && facts.changed {
        Found::fails(format!(
            "Everything is paused, so keys do only what they do without the app. {RESUME}"
        ))
    } else if let Some(problem) = &facts.problem {
        let rule = facts.keyboard.clone().filter(|_| !facts.any_keyboard);
        let next = if facts.any_keyboard {
            " Start the app again."
        } else {
            ""
        };
        Found::missing(needed, format!("{problem}{next}")).with(rule.map(Help::Rule))
    } else if facts.came {
        Found::works(format!("A key press{from} has arrived.{drops}"))
    } else if !facts.any_keyboard && facts.keyboard.is_none() {
        Found::missing(needed, NO_KEYBOARD)
    } else if !facts.watched {
        Found::unused("There are no hotkeys yet, so nobody watches the keys.")
    } else {
        Found::unchecked(format!(
            "Press any key{from} now. If this line stays as it is, key presses do not reach the \
             app: quit it and start it again.{drops}"
        ))
    }
}

/// `taken` tells whether the system took what the app pressed last. Where not `any_keyboard`
/// is watched, all that is typed on the VIA keyboard goes through the app.
fn typing(taken: Option<bool>, needed: bool, any_keyboard: bool) -> Found {
    match taken {
        Some(true) if any_keyboard => Found::works(
            "The system took the last keys that the app pressed. Programs that run as \
             administrator do not get them.",
        ),
        Some(true) => Found::works("The system took the last keys that the app passed on."),
        Some(false) => Found::fails(
            "The system did not take the last keys that the app pressed. Another program may \
             keep it from typing.",
        ),
        None if !needed => Found::unused("There are no hotkeys yet that could type."),
        None if any_keyboard => Found::unchecked(
            "Use a hotkey that types something, such as under Try them here in the Hotkeys tab.",
        ),
        None => Found::unchecked("Press any key on the keyboard: the app passes it on."),
    }
}

fn front(sight: &Sight, last: Option<String>, needed: bool) -> Found {
    if let Some(problem) = &sight.problem {
        return Found::missing(needed, format!("{problem}."));
    }
    match (sight.app, last) {
        (true, Some(app)) => Found::works(format!("Before this window it was \"{app}\".")),
        (true, None) => Found::works("The system tells which one it is."),
        (false, _) => Found::missing(
            needed,
            "This desktop does not tell which app is in front, so only the default profile \
             applies.",
        ),
    }
}

fn titles(told: Option<bool>, needed: bool) -> Found {
    match told {
        _ if !needed => Found::unused("No profile asks for words in a title."),
        Some(true) => Found::works("Titles can be compared with the words in your profiles."),
        Some(false) => Found::fails(
            "This desktop does not tell the titles of windows. Profiles that ask for words in \
             the title are not used.",
        ),
        None => Found::unchecked(
            "Bring a window to the front that a profile with words in the title is for, and come \
             back.",
        ),
    }
}

fn layout(found: Result<Layouts>, needed: bool) -> Found {
    match found.as_ref().map(Layouts::current) {
        Ok(Some(name)) => Found::works(format!("\"{name}\" is in use.")),
        Ok(None) => Found::missing(needed, "The system does not tell which one is in use."),
        Err(error) => Found::missing(needed, sentence(error)),
    }
}

fn sound(found: Result<Option<Loudness>>, needed: bool) -> Found {
    match found {
        Ok(Some(Loudness { muted: true, .. })) => Found::works("The sound is muted."),
        Ok(Some(Loudness { percent, .. })) => Found::works(format!("The volume is {percent}%.")),
        Ok(None) => Found::missing(needed, "There is no sound device."),
        Err(error) => Found::missing(needed, sentence(&error)),
    }
}

fn microphone(found: Result<Option<Microphone>>, needed: bool) -> Found {
    match found {
        Ok(Some(Microphone { used, muted })) => {
            let muted = if muted { "muted" } else { "on" };
            let used = if used { "a" } else { "no" };
            Found::works(format!("It is {muted}, and {used} program listens."))
        }
        Ok(None) => Found::missing(needed, "There is none."),
        Err(error) => Found::missing(needed, sentence(&error)),
    }
}

/// About the display that this app's own window is on.
fn brightness(found: Result<Shine>, needed: bool) -> Found {
    match found {
        Ok(Shine { display, percent }) => Found::works(match display {
            Some(name) => format!("\"{name}\" says that it is {percent}%."),
            None => format!("The display says that it is {percent}%."),
        }),
        Err(error) => Found::missing(needed, sentence(&error)),
    }
}

fn clipboard(found: Result<()>, needed: bool) -> Found {
    match found {
        Ok(()) => Found::works("It can be opened. Nobody looked at what is in it."),
        Err(error) => Found::missing(needed, sentence(&error)),
    }
}

/// `answers` tells whether the keyboard says how it is lit; `None` without a keyboard.
fn lights(status: &lighting::Status, answers: Result<Option<bool>>) -> Found {
    match answers {
        _ if status.off => {
            Found::unused("RGB off is on, so everything stays dark until you turn it off.")
        }
        Ok(None) => Found::unused("There is no keyboard to light."),
        Ok(Some(false)) => Found::unused("This keyboard's lighting cannot be set over VIA."),
        Err(error) => Found::fails(sentence(&error)),
        Ok(Some(true)) => match &status.problem {
            Some(problem) => Found::fails(sentence(&anyhow!("{problem}"))),
            None => Found::works("The keyboard answers when asked about its lighting."),
        },
    }
}

fn bar(status: &lighting::Status) -> Found {
    let keys = match status.single_keys {
        true => ", and light single keys",
        false => "",
    };
    match status.strip {
        StripState::Idle => Found::unused("There is no keyboard to ask."),
        StripState::Unsupported => Found::unused(
            "The keyboard has none that the app can draw on. For the NUT65 that takes other \
             firmware.",
        ),
        StripState::Ready | StripState::Showing => {
            Found::works(format!("The firmware lets the app draw on it{keys}."))
        }
        StripState::Error => Found::fails("The keyboard did not take what the app drew on it."),
    }
}

fn temperatures(vitals: &Vitals, needed: bool) -> Found {
    let chips = [
        ("Processor", vitals.cpu.temperature),
        ("Graphics card", vitals.gpu.temperature),
    ];
    let known = chips.into_iter().filter_map(|(name, degrees)| {
        let degrees = degrees?;
        Some(format!("{name}: {degrees:.0} °C."))
    });
    let help = platform::CPU_TEMPERATURE_HELP.to_owned();
    let help = vitals.cpu.temperature.is_none().then_some(help);
    let state = match (&help, needed) {
        (None, _) => State::Works,
        (_, true) => State::Fails,
        (_, false) => State::Unused,
    };
    let text: Vec<String> = known.chain(help).collect();
    Found::new(state, text.join(" "))
}

/// `broken` is how many plugins the user added that cannot be used at all. Those that rest
/// have forgotten their problems.
fn plugins(all: &[Brief], broken: usize, paused: bool) -> Found {
    let on = all.iter().filter(|plugin| plugin.enabled);
    let resting = on.clone().filter(|plugin| !plugin.at_work);
    let resting: Vec<String> = resting.map(name_of).collect();
    let mut problems: Vec<String> = on.clone().filter_map(complaint).collect();
    if broken > 0 {
        problems.push("An added plugin cannot be used. The Live lights tab says why.".into());
    }
    match (problems.is_empty(), on.count()) {
        (false, _) => Found::fails(problems.join(" ")),
        (true, 0) => Found::unused("None is on."),
        _ if paused => Found::unchecked(format!("They rest while everything is paused. {RESUME}")),
        _ if !resting.is_empty() => Found::unchecked(format!(
            "Not known yet: {}. Many rest while the lights are out, so turn them on to find out.",
            resting.join(", ")
        )),
        (true, 1) => Found::works("One is on, and has no problem."),
        (true, n) => Found::works(format!("{n} are on, and none has a problem.")),
    }
}

/// Those the user added can be called anything.
fn name_of(plugin: &Brief) -> String {
    let plugins::Manifest { name, program, .. } = &plugin.manifest;
    match program {
        Some(_) => format!("\"{name}\""),
        None => name.clone(),
    }
}

/// What a plugin says is wrong. Those the user added can say anything, so all of it is in
/// quotes.
fn complaint(plugin: &Brief) -> Option<String> {
    let plugins::Manifest { name, program, .. } = &plugin.manifest;
    let problem = plugin.problem.as_ref()?;
    let text = sentence(&anyhow!("{problem}"));
    Some(match program {
        Some(_) => format!("\"{name}: {text}\""),
        None => format!("{name}: {text}"),
    })
}

fn try_writing(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
    }
    let written = fs::write(path, "Whether settings can be saved");
    let removed = fs::remove_file(path);
    written
        .and(removed)
        .with_context(|| path.display().to_string())
}

fn folder(found: Result<()>) -> Found {
    match found {
        Ok(()) => Found::works("Settings can be saved."),
        Err(error) => Found::fails(format!("Settings cannot be saved: {error:#}.")),
    }
}

fn login(found: Result<bool>) -> Found {
    match found {
        Ok(true) => Found::works("The app starts by itself when you log in."),
        Ok(false) => Found::unused(
            "The app does not start by itself, so there are no hotkeys until you start it.",
        ),
        Err(error) => Found::fails(sentence(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Chip, Layout};

    fn nut65() -> DeviceInfo {
        DeviceInfo {
            path: "/dev/hidraw3".into(),
            vendor_id: 0x342d,
            product_id: 0xe51a,
            name: "NUT65".into(),
            serial: Some("8713".into()),
        }
    }

    fn state(found: &Found) -> State {
        found.state
    }

    #[test]
    fn makes_a_sentence_of_an_error() {
        let error = anyhow!("no such file").context("cannot read it");
        assert_eq!(sentence(&error), "Cannot read it: no such file.");
        assert_eq!(sentence(&anyhow!("Is it on?")), "Is it on?");
        assert_eq!(sentence(&anyhow!("")), ".");
    }

    #[test]
    fn looks_for_the_keyboard() {
        let found = keyboard(Some(nut65()), None, Ok(Some(12)));
        assert_eq!(found, Found::works("NUT65 answers, with VIA protocol 12."));
        let silent = || Err(anyhow!("the keyboard did not answer command 0x01"));
        let found = keyboard(Some(nut65()), None, silent());
        assert_eq!(state(&found), State::Fails);
        assert!(found.text.contains("Unplug it"), "{}", found.text);

        let refusal: Refusal = Refusal::for_tests(Some(nut65()), "Permission denied");
        let found = keyboard(None, Some(refusal.clone()), Ok(None));
        assert_eq!(found.text, "NUT65 is plugged in, but cannot be opened.");
        assert_eq!(found.help, Some(Help::Access(refusal)));
        assert_eq!(state(&keyboard(None, None, Ok(None))), State::Fails);
    }

    #[test]
    fn a_key_press_has_to_come_before_it_says_that_they_arrive() {
        let windows = || Keys {
            changed: true,
            any_keyboard: true,
            watched: true,
            ..Keys::default()
        };
        let linux = || Keys {
            changed: true,
            keyboard: Some(nut65()),
            watched: true,
            ..Keys::default()
        };
        for facts in [windows(), linux()] {
            let on_it = !facts.any_keyboard;
            let open = keys(&facts);
            assert_eq!(state(&open), State::Unchecked);
            assert_eq!(open.text.contains("any key on the NUT65 now"), on_it);
            let came = true;
            assert_eq!(state(&keys(&Keys { came, ..facts })), State::Works);
        }
        let paused = keys(&Keys {
            paused: true,
            came: true,
            ..windows()
        });
        assert_eq!(state(&paused), State::Fails);
        assert!(paused.text.contains("Turn off Pause"));
        // Counting goes on.
        let (changed, counted) = (false, true);
        let counting = Keys {
            changed,
            counted,
            paused: true,
            came: true,
            ..linux()
        };
        assert_eq!(state(&keys(&counting)), State::Works);
    }

    #[test]
    fn says_what_to_do_when_keys_do_not_arrive() {
        let problem = || Some("Key bindings are off: refused".to_owned());
        let refused = |changed, any_keyboard| {
            keys(&Keys {
                changed,
                any_keyboard,
                problem: problem(),
                keyboard: Some(nut65()),
                ..Keys::default()
            })
        };
        let rule = Some(Help::Rule(nut65()));
        let linux = refused(true, false);
        assert_eq!((state(&linux), &linux.help), (State::Fails, &rule));
        let windows = refused(true, true);
        assert!(windows.text.ends_with("Start the app again.") && windows.help.is_none());
        // Without hotkeys it only matters later.
        let later = refused(false, false);
        assert_eq!((state(&later), &later.help), (State::Unused, &rule));
        // The typing statistics need them, too.
        let counting = keys(&Keys {
            counted: true,
            problem: problem(),
            keyboard: Some(nut65()),
            ..Keys::default()
        });
        assert_eq!((state(&counting), counting.help), (State::Fails, rule));

        for (changed, counted) in [(true, false), (false, true), (false, false)] {
            let without = keys(&Keys {
                changed,
                counted,
                ..Keys::default()
            });
            let expected = match changed || counted {
                true => State::Fails,
                false => State::Unused,
            };
            assert_eq!(state(&without), expected, "no keyboard");
        }
        let idle = Keys {
            keyboard: Some(nut65()),
            ..Keys::default()
        };
        assert_eq!(state(&keys(&idle)), State::Unused);
    }

    #[test]
    fn says_when_windows_seems_to_have_stopped_telling_about_keys() {
        let hours = |hours: u64| Duration::from_secs(hours * 3600);
        for (time, text) in [
            (Duration::from_secs(59), "less than a minute ago"),
            (Duration::from_secs(60), "1 minute ago"),
            (Duration::from_secs(3599), "59 minutes ago"),
            (hours(1), "1 hour ago"),
            (hours(50), "50 hours ago"),
        ] {
            assert_eq!(ago(time), text);
        }
        let after = |times, came| {
            keys(&Keys {
                changed: true,
                any_keyboard: true,
                watched: true,
                came,
                dropped: Some(Dropped {
                    times,
                    last: Instant::now(),
                }),
                ..Keys::default()
            })
        };
        let again = after(1, true);
        assert_eq!(state(&again), State::Works);
        let told = "about keys once, the last time less than a minute ago,";
        assert!(again.text.contains(told), "{}", again.text);
        let waits = after(3, false);
        assert_eq!(state(&waits), State::Unchecked);
        assert!(waits.text.contains("about keys 3 times,"), "{}", waits.text);
    }

    #[test]
    fn typing_works_only_once_something_was_typed() {
        for any_keyboard in [true, false] {
            let typing = |taken, needed| state(&typing(taken, needed, any_keyboard));
            assert_eq!(typing(None, true), State::Unchecked);
            assert_eq!(typing(None, false), State::Unused);
            assert_eq!(typing(Some(true), true), State::Works);
            assert_eq!(typing(Some(false), true), State::Fails);
        }
    }

    #[test]
    fn says_what_the_desktop_tells_of_windows() {
        let sight = |app, problem: Option<&str>| Sight {
            app,
            problem: problem.map(str::to_owned),
            titles: None,
        };
        let code = || Some("Code.exe".to_owned());
        let found = front(&sight(true, None), code(), true);
        assert_eq!(
            found,
            Found::works("Before this window it was \"Code.exe\".")
        );
        assert_eq!(state(&front(&sight(true, None), None, true)), State::Works);
        for problem in [None, Some("Only the default profile applies: no")] {
            assert_eq!(
                state(&front(&sight(false, problem), None, true)),
                State::Fails
            );
            assert_eq!(
                state(&front(&sight(false, problem), None, false)),
                State::Unused
            );
        }

        assert_eq!(state(&titles(Some(false), false)), State::Unused);
        assert_eq!(state(&titles(None, true)), State::Unchecked);
        assert_eq!(state(&titles(Some(true), true)), State::Works);
        assert_eq!(state(&titles(Some(false), true)), State::Fails);
    }

    #[test]
    fn what_nobody_uses_is_said_quietly() {
        let no = || anyhow!("cannot reach it");
        for (needed, expected) in [(true, State::Fails), (false, State::Unused)] {
            for found in [
                layout(Err(no()), needed),
                layout(Ok(Layouts::default()), needed),
                sound(Err(no()), needed),
                sound(Ok(None), needed),
                microphone(Err(no()), needed),
                microphone(Ok(None), needed),
                brightness(Err(no()), needed),
                clipboard(Err(no()), needed),
            ] {
                assert_eq!(state(&found), expected, "{}", found.text);
                assert!(!found.text.is_empty());
            }
        }
    }

    #[test]
    fn says_what_it_found() {
        let names = |now| Layouts {
            all: vec![Layout {
                id: 1,
                name: "Russian".into(),
            }],
            now,
        };
        let text = |found: Found| {
            assert_eq!(found.state, State::Works);
            found.text
        };
        assert_eq!(
            text(layout(Ok(names(Some(0))), false)),
            "\"Russian\" is in use."
        );
        let at = |percent, muted| sound(Ok(Some(Loudness { percent, muted })), true);
        assert_eq!(text(at(40, false)), "The volume is 40%.");
        assert_eq!(text(at(40, true)), "The sound is muted.");
        let heard = |used, muted| microphone(Ok(Some(Microphone { used, muted })), true);
        assert_eq!(
            text(heard(false, true)),
            "It is muted, and no program listens."
        );
        assert_eq!(text(heard(true, false)), "It is on, and a program listens.");
        let bright = |display: Option<&str>| {
            let (display, percent) = (display.map(str::to_owned), 40);
            brightness(Ok(Shine { display, percent }), false)
        };
        assert_eq!(text(bright(None)), "The display says that it is 40%.");
        // In quotes, so that a problem report leaves the name out.
        assert_eq!(text(bright(Some("LG"))), "\"LG\" says that it is 40%.");
        text(clipboard(Ok(()), false));
        text(folder(Ok(())));
        text(login(Ok(true)));
        assert_eq!(state(&login(Ok(false))), State::Unused);
    }

    #[test]
    fn looks_at_the_lights() {
        let status = |off, problem: Option<&str>| lighting::Status {
            off,
            problem: problem.map(str::to_owned),
            ..lighting::Status::default()
        };
        let look = |status: lighting::Status, answers| state(&lights(&status, answers));
        assert_eq!(look(status(false, None), Ok(Some(true))), State::Works);
        assert_eq!(look(status(false, None), Ok(Some(false))), State::Unused);
        assert_eq!(look(status(false, None), Ok(None)), State::Unused);
        assert_eq!(look(status(true, None), Ok(Some(true))), State::Unused);
        assert_eq!(
            look(status(false, Some("no")), Ok(Some(true))),
            State::Fails
        );
        assert_eq!(look(status(false, None), Err(anyhow!("no"))), State::Fails);

        let strip = |strip| {
            state(&bar(&lighting::Status {
                strip,
                ..lighting::Status::default()
            }))
        };
        assert_eq!(strip(StripState::Unsupported), State::Unused);
        assert_eq!(strip(StripState::Ready), State::Works);
        assert_eq!(strip(StripState::Error), State::Fails);
    }

    #[test]
    fn tells_temperatures_and_how_to_get_the_missing_ones() {
        let chip = |temperature| Chip {
            temperature,
            load: None,
        };
        let vitals = |cpu, gpu| Vitals {
            cpu: chip(cpu),
            gpu: chip(gpu),
        };
        let both = temperatures(&vitals(Some(51.6), Some(44.0)), false);
        assert_eq!(
            both,
            Found::works("Processor: 52 °C. Graphics card: 44 °C.")
        );
        assert_eq!(
            state(&temperatures(&vitals(Some(50.0), None), true)),
            State::Works
        );
        let one = vitals(None, Some(44.0));
        let found = temperatures(&one, true);
        assert_eq!(state(&found), State::Fails);
        assert!(found.text.starts_with("Graphics card: 44 °C. "));
        assert!(found.text.ends_with(platform::CPU_TEMPERATURE_HELP));
        assert_eq!(state(&temperatures(&one, false)), State::Unused);
    }

    #[test]
    fn names_plugins_with_a_problem() {
        let plugin = |name: &str, program: Option<&str>, problem: Option<&str>| Brief {
            manifest: plugins::Manifest {
                name: name.into(),
                program: program.map(str::to_owned),
                ..plugins::Manifest::default()
            },
            enabled: true,
            problem: problem.map(str::to_owned),
            at_work: true,
        };
        let plugins = |all: &[Brief], broken| super::plugins(all, broken, false);
        let off = Brief {
            enabled: false,
            ..plugin("Music", None, Some("no sound"))
        };
        assert_eq!(state(&plugins(&[off], 0)), State::Unused);
        let fine = || plugin("Timer", None, None);
        assert_eq!(
            plugins(&[fine()], 0),
            Found::works("One is on, and has no problem.")
        );
        let found = plugins(
            &[
                fine(),
                plugin("Music", None, Some("no sound")),
                plugin("Mine", Some("mine.py"), Some("Jane is not at home")),
            ],
            0,
        );
        assert_eq!(state(&found), State::Fails);
        assert_eq!(
            found.text,
            "Music: No sound. \"Mine: Jane is not at home.\""
        );
        assert_eq!(state(&plugins(&[fine()], 1)), State::Fails);
    }

    #[test]
    fn plugins_that_rest_are_not_said_to_work() {
        let plugin = |name: &str, program: Option<&str>, at_work| Brief {
            manifest: plugins::Manifest {
                name: name.into(),
                program: program.map(str::to_owned),
                ..plugins::Manifest::default()
            },
            enabled: true,
            problem: None,
            at_work,
        };
        let all = [
            plugin("Timer", None, true),
            plugin("Music", None, false),
            plugin("Mine", Some("mine.py"), false),
        ];
        let dark = super::plugins(&all, 0, false);
        assert_eq!(state(&dark), State::Unchecked);
        assert!(dark.text.starts_with("Not known yet: Music, \"Mine\". "));
        let paused = super::plugins(&all, 0, true);
        assert_eq!(state(&paused), State::Unchecked);
        assert!(paused.text.ends_with(RESUME));
        // Why its settings are not in use is known all the same.
        let refused = Brief {
            problem: Some("no such mode".into()),
            ..plugin("Music", None, false)
        };
        assert_eq!(state(&super::plugins(&[refused], 0, true)), State::Fails);
    }

    #[test]
    fn tries_the_settings_folder_and_leaves_nothing_there() {
        let dir = std::env::temp_dir().join(format!("rust-via-check-{}", std::process::id()));
        let path = dir.join("check.tmp");
        try_writing(&path).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        // Something is in the way that is no file.
        fs::create_dir(&path).unwrap();
        let found = folder(try_writing(&path));
        assert_eq!(state(&found), State::Fails);
        assert!(found.text.contains("check.tmp"), "{}", found.text);
        fs::remove_dir_all(dir).unwrap();
    }
}
