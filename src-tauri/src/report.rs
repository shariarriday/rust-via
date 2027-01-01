//! A problem report: plain text about the app, the computer and what is wrong, for the
//! user to pass on. It leaves out whatever they wrote or named themselves, such as apps,
//! commands and texts, and where their folders are.

use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::background::Background;
use crate::check::{Checks, Line, State};
use crate::device::{Connection, DeviceInfo};
use crate::label::Labels;
use crate::layers::Layers;
use crate::lighting::Lights;
use crate::platform::about;
use crate::plugins::{Brief, Host};
use crate::typing::TypingStats;

#[derive(Default)]
struct Facts {
    version: String,
    system: String,
    desktop: Option<String>,
    /// The one in use, or else one that cannot be.
    keyboard: Option<DeviceInfo>,
    /// How many there are of what the user sets up.
    counts: Vec<(&'static str, usize)>,
    /// Which parts are on.
    on: Vec<String>,
    /// What was found out about each part, as the app shows it, with what may be private.
    checked: Vec<Line>,
    /// Those the app shows elsewhere. The same goes for them.
    problems: Vec<String>,
}

/// The report as things are now, with what the check has found so far. It waits for nothing
/// that may hang.
pub fn write(app: &AppHandle) -> String {
    // The settings folder first, as it may be inside the other.
    let folders = [app.path().app_config_dir().ok(), std::env::home_dir()];
    let folders = folders.into_iter().flatten();
    let folders: Vec<String> = folders.map(|path| path.display().to_string()).collect();
    look(app).text(&folders)
}

fn look(app: &AppHandle) -> Facts {
    let connection = app.state::<Arc<Connection>>();
    let (used, refusal) = (connection.info(), connection.refusal());
    let layers = app.state::<Arc<Layers>>();
    let layers = layers.status(used.as_ref().map(DeviceInfo::model));
    let background = app.state::<Arc<Background>>();
    let (config, status) = (background.config(), background.status());
    let host = app.state::<Arc<Host>>();
    let folder = host.folder();
    let typing = app.state::<Arc<TypingStats>>().counts();

    let parts = [
        ("profiles", !config.paused),
        ("lights", !app.state::<Arc<Lights>>().is_off()),
        (
            "start at login",
            app.autolaunch().is_enabled().unwrap_or(false),
        ),
        ("labels on the screen", app.state::<Arc<Labels>>().is_on()),
        (
            "layers on the screen",
            layers.settings.is_some_and(|settings| settings.enabled),
        ),
        ("typing statistics", typing.enabled),
        ("ignoring double presses", typing.fix),
    ];
    let parts = parts.into_iter().filter(|(_, on)| *on);
    let mut on: Vec<String> = parts.map(|(name, _)| name.to_owned()).collect();

    let mut problems = status.problems;
    let refused = refusal.as_ref().map(|refusal| refusal.reason.clone());
    problems.extend(
        [status.notice, refused, layers.problem, folder.notice]
            .into_iter()
            .flatten(),
    );
    if !folder.problems.is_empty() {
        problems.push("An added plugin cannot be used".into());
    }
    for (name, problem) in live_lights(host.briefs()) {
        problems.extend(problem);
        on.push(name);
    }
    Facts {
        version: app.package_info().version.to_string(),
        system: about::system(),
        desktop: about::desktop(),
        keyboard: used.or(refusal.and_then(|refusal| refusal.keyboard)),
        counts: vec![
            ("profiles", config.profiles.len()),
            (
                "hotkeys",
                config.profiles.iter().map(|p| p.bindings.len()).sum(),
            ),
            ("computer macros", config.macros.len()),
            ("automations", config.rules.len()),
            ("text shortcuts", config.snippets.len()),
        ],
        on,
        checked: app.state::<Arc<Checks>>().lines(),
        problems,
    }
}

impl Facts {
    fn text(&self, folders: &[String]) -> String {
        let mut lines = vec![
            format!("rust-via {}", self.version),
            format!("System: {}", self.system),
        ];
        lines.extend(self.desktop.iter().map(|name| format!("Desktop: {name}")));
        let keyboard = self.keyboard.as_ref().map_or("none".into(), |info| {
            let (vendor, product) = (info.vendor_id, info.product_id);
            format!("{} (0x{vendor:04X}:0x{product:04X})", info.name)
        });
        lines.push(format!("Keyboard: {keyboard}"));
        let counts = self.counts.iter().map(|(what, n)| format!("{what} {n}"));
        lines.push(format!("Set up: {}", counts.collect::<Vec<_>>().join(", ")));
        lines.push(format!("On: {}", self.on.join(", ")));
        lines.push("Checked:".into());
        lines.extend(self.checked.iter().map(|Line { name, found }| {
            let state = match found.state {
                State::Works => "works",
                State::Fails => "does not work",
                State::Unchecked => "not checked",
                State::Unused => "not used",
                State::Checking => "still being checked",
            };
            let text = public(&found.text, folders);
            format!("- {name}: {state}. {text}").trim_end().to_owned()
        }));
        let told = |problem: &String| {
            let mut checked = self.checked.iter();
            checked.any(|line| line.found.text.contains(problem))
        };
        let problems = self.problems.iter().filter(|problem| !told(problem));
        let mut problems = problems.map(|problem| format!("- {}", public(problem, folders)));
        match problems.next() {
            None => lines.push("Other problems: none".into()),
            Some(first) => lines.extend(["Other problems:".into(), first]),
        }
        lines.extend(problems);
        lines.join("\n")
    }
}

/// A message without what may be private: the way to the user's folders, and whatever
/// they wrote or named. Messages have that in quotes, and those about a damaged file
/// have what is wrong in it in backticks.
fn public(message: &str, folders: &[String]) -> String {
    let folders = folders.iter().filter(|folder| folder.len() > 1);
    let text = folders.fold(message.to_owned(), |text, folder| text.replace(folder, "~"));
    // Windows names a device by a path that can hold its serial number.
    let word = |word| {
        if str::contains(word, r"\\") {
            "…"
        } else {
            word
        }
    };
    let text = text.split(' ').map(word).collect::<Vec<_>>().join(" ");
    // An automation is quoted apart from why it failed, unless its name reads like that.
    let mut parts: Vec<&str> = text.split(FAILED).collect();
    if !text.starts_with("The automation \"") || parts.len() != 2 {
        parts = vec![&text];
    }
    let parts = parts.iter().enumerate().map(|(i, part)| {
        // The quote that ends the name is part of what divides them.
        let part = if i + 1 < parts.len() {
            format!("{part}\"")
        } else {
            part.to_string()
        };
        without(without(part, '"'), '`')
    });
    parts.collect::<Vec<_>>().join(&FAILED[1..])
}

const FAILED: &str = "\" failed: ";

/// A quoted command can hold quotes itself, so all from the first to the last goes.
fn without(text: String, quote: char) -> String {
    let Some((before, quoted)) = text.split_once(quote) else {
        return text;
    };
    let after = quoted.rsplit_once(quote).map_or("", |(_, after)| after);
    format!("{before}{quote}…{quote}{after}")
}

/// What to call each live light that is on, and its problem.
fn live_lights(all: Vec<Brief>) -> Vec<(String, Option<String>)> {
    let on = all.into_iter().filter(|plugin| plugin.enabled);
    let told = |Brief {
                    manifest, problem, ..
                }| match manifest.program {
        // Those the user added can be called anything, and say anything.
        Some(_) => (
            "an added plugin".into(),
            problem.map(|_| "An added plugin failed".into()),
        ),
        None => {
            let name = format!("live light {}", manifest.id);
            let problem = problem.map(|problem| format!("Live light {}: {problem}", manifest.id));
            (name, problem)
        }
    };
    on.map(told).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Found;

    fn folders() -> Vec<String> {
        let home = r"C:\Users\Jane Doe";
        vec![
            format!(r"{home}\AppData\Roaming\io.github.rustvia"),
            home.into(),
        ]
    }

    fn line(name: &'static str, state: State, text: &str) -> Line {
        let (text, help) = (text.into(), None);
        let found = Found { state, text, help };
        Line { name, found }
    }

    #[test]
    fn tells_what_helps() {
        let facts = Facts {
            version: "1.2.3".into(),
            system: "Fedora Linux 43 (x86_64)".into(),
            desktop: Some("GNOME, Wayland".into()),
            keyboard: Some(DeviceInfo {
                path: "/dev/hidraw3".into(),
                vendor_id: 0x342d,
                product_id: 0xe51a,
                name: "NUT65".into(),
                serial: Some("8713".into()),
            }),
            counts: vec![("profiles", 2), ("hotkeys", 7)],
            on: vec!["profiles".into(), "live light timer".into()],
            checked: vec![
                line("App in front", State::Works, "It was \"Jane's app\"."),
                line(
                    "Settings folder",
                    State::Fails,
                    r"C:\Users\Jane Doe\x: full.",
                ),
                line("Clipboard", State::Checking, ""),
            ],
            problems: vec![
                r"C:\Users\Jane Doe\x: full".into(),
                "Lighting: the keyboard did not answer".into(),
            ],
        };
        assert_eq!(
            facts.text(&folders()),
            "rust-via 1.2.3\n\
             System: Fedora Linux 43 (x86_64)\n\
             Desktop: GNOME, Wayland\n\
             Keyboard: NUT65 (0x342D:0xE51A)\n\
             Set up: profiles 2, hotkeys 7\n\
             On: profiles, live light timer\n\
             Checked:\n\
             - App in front: works. It was \"…\".\n\
             - Settings folder: does not work. ~\\x: full.\n\
             - Clipboard: still being checked.\n\
             Other problems:\n\
             - Lighting: the keyboard did not answer"
        );
        let nothing = Facts::default().text(&[]);
        assert!(nothing.contains("Keyboard: none\n"));
        assert!(nothing.ends_with("Other problems: none"));
    }

    #[test]
    fn names_live_lights_as_the_app_does_but_not_what_the_user_added() {
        let brief = |id: &str, program: Option<&str>, problem: Option<&str>| Brief {
            manifest: crate::plugins::Manifest {
                id: id.into(),
                program: program.map(str::to_owned),
                ..Default::default()
            },
            enabled: id != "off",
            problem: problem.map(str::to_owned),
            at_work: true,
        };
        let told = live_lights(vec![
            brief("timer", None, None),
            brief("off", None, Some("no sound")),
            brief("music", None, Some("no sound")),
            brief("jane", Some("jane.py"), Some("Jane is not at home")),
        ]);
        let text = |text: &str| Some(text.to_owned());
        let expected = [
            ("live light timer".into(), None),
            (
                "live light music".into(),
                text("Live light music: no sound"),
            ),
            ("an added plugin".into(), text("An added plugin failed")),
        ];
        assert_eq!(told, expected);
    }

    #[test]
    fn leaves_out_what_is_private() {
        for (message, expected) in [
            (
                r#"The last hotkey failed: could not run "say "to Jane" now": not found"#,
                r#"The last hotkey failed: could not run "…": not found"#,
            ),
            (
                r#"The automation "when zoom comes to the front" failed: "calc" ended with error 1"#,
                r#"The automation "…" failed: "…" ended with error 1"#,
            ),
            (
                r"Profiles cannot be saved: C:\Users\Jane Doe\AppData\Roaming\io.github.rustvia\profiles.json: Access is denied.",
                r"Profiles cannot be saved: ~\profiles.json: Access is denied.",
            ),
            (
                r"could not read C:\Users\Jane Doe\notes.txt",
                r"could not read ~\notes.txt",
            ),
            (
                r"could not open \\?\HID#VID_342D&PID_E51A#SN123#{4d1e55b2} (0x5)",
                "could not open … (0x5)",
            ),
            (
                r#"The profile "sync failed: Jane Doe" failed: "calc" is not a key"#,
                r#"The profile "…" is not a key"#,
            ),
            (
                r#"The automation "when a" failed: Jane" comes to the front" failed: "calc" ended"#,
                r#"The automation "…" ended"#,
            ),
            (
                r#"The last hotkey failed: could not run "sync" failed: Jane": not found"#,
                r#"The last hotkey failed: could not run "…": not found"#,
            ),
            (
                "unknown variant `mail jane@example.com`, expected `open` or `remap` at line 3",
                "unknown variant `…` at line 3",
            ),
            (
                r#""chrome" with "jane doe" in the title is in both "Jane" and "Mail""#,
                r#""…""#,
            ),
            // Cut off, so nobody knows where it ends.
            (r#"unknown key "nope"#, r#"unknown key "…""#),
        ] {
            assert_eq!(public(message, &folders()), expected);
        }
    }
}
