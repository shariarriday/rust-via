//! The apps this computer lists for the user to start, by the names they know. Settings hold
//! such a name, and what starts it or tells its windows is looked up when it is needed: that
//! differs from one computer to the next, and may name the user.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Result;
use serde::Serialize;

use super::{Start, can_raise, listed_apps};
use crate::lock;
use crate::profiles::app_id;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct App {
    /// Such as `Word`. No two have the same.
    pub name: String,
    /// The file name of its program, such as `WINWORD.EXE`, by which its windows are known.
    /// `None` where that is not clear.
    pub program: Option<String>,
    /// Whether its key can go through its windows here.
    pub switches: bool,
    #[serde(skip)]
    pub place: Place,
    /// Another app in the list has a program of that name in another place.
    #[serde(skip)]
    pub is_shared: bool,
    /// Its program is started with arguments, and may be something else without them.
    #[serde(skip)]
    pub has_arguments: bool,
    #[serde(skip)]
    pub start: Start,
}

/// Where an app's program is.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// The very file that its windows belong to.
    File(PathBuf),
    /// Not known, only what starts it, such as a script.
    Behind(String),
}

impl Default for Place {
    fn default() -> Self {
        Self::Behind(String::new())
    }
}

impl App {
    /// Whose windows are its own; `None` while they could be another app's.
    pub fn own(&self) -> Option<Program> {
        let program = Program::named(self.program.as_deref()?);
        let file = match (&self.place, self.is_shared) {
            (_, false) => None,
            (Place::File(file), true) => Some(file.clone()),
            (Place::Behind(_), true) => return None,
        };
        Some(Program { file, ..program })
    }
}

/// A program, to tell its windows by.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// Its file name, as `app_id` writes it.
    pub id: String,
    /// Where it is, when others have the same file name.
    file: Option<PathBuf>,
}

impl Program {
    /// Any with the file name in this name or path.
    pub fn named(name: &str) -> Self {
        Self {
            id: app_id(file_name(name)),
            file: None,
        }
    }

    /// Whether it is this one that a window belongs to, by the path of that or, where the
    /// system tells no more, by its name.
    pub fn is(&self, other: &str) -> bool {
        let is_there = |file: &PathBuf| is_same(file, Path::new(other));
        app_id(file_name(other)) == self.id && self.file.as_ref().is_none_or(is_there)
    }
}

/// Also when a link leads to it, as to the version of a program that is in use.
fn is_same(one: &Path, other: &Path) -> bool {
    let real = |file: &Path| file.canonicalize().unwrap_or_else(|_| file.into());
    let (one, other) = (real(one), real(other));
    one == other || (cfg!(windows) && one.as_os_str().eq_ignore_ascii_case(&other))
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// As they were read last. Reading them takes a moment.
static LAST: Mutex<Option<Vec<App>>> = Mutex::new(None);

/// Reads which apps there are.
pub fn installed_apps() -> Result<Vec<App>> {
    let mut all = tidy(listed_apps()?);
    let can_raise = can_raise();
    for app in &mut all {
        app.switches = can_raise && app.own().is_some();
    }
    *lock(&LAST) = Some(all.clone());
    Ok(all)
}

/// The app that the user knows by this name. Reads them when nobody has yet, so that a name
/// means the same before and after.
pub fn named(name: &str) -> Option<App> {
    if lock(&LAST).is_none() {
        let all = installed_apps().unwrap_or_default();
        lock(&LAST).get_or_insert(all);
    }
    by_name(lock(&LAST).as_deref()?, name).cloned()
}

/// Reads them again, for one that may be new, or is only known by its program.
pub fn look_again(wanted: &str) -> Option<App> {
    let all = installed_apps().ok()?;
    let program = app_id(wanted);
    let has_program = |app: &&App| id(app).as_ref() == Some(&program);
    let found = by_name(&all, wanted).or_else(|| all.iter().find(has_program));
    found.cloned()
}

fn by_name<'a>(all: &'a [App], name: &str) -> Option<&'a App> {
    let name = name.trim().to_lowercase();
    all.iter().find(|app| app.name.to_lowercase() == name)
}

/// Its program, as `app_id` writes it.
fn id(app: &App) -> Option<String> {
    app.program.as_deref().map(app_id)
}

/// Puts them in order, each once and with a name of its own.
fn tidy(mut all: Vec<App>) -> Vec<App> {
    all.sort_by_key(|app| (app.name.to_lowercase(), app.has_arguments));
    // Such as in the menu of the user and in that of everybody.
    let mut seen = Vec::new();
    all.retain(|app| {
        let one = (app.name.to_lowercase(), id(app));
        let is_new = !seen.contains(&one);
        seen.push(one);
        is_new
    });
    let programs: Vec<(String, Place)> = all
        .iter()
        .filter_map(|app| Some((id(app)?, app.place.clone())))
        .collect();
    let mut names: Vec<String> = Vec::new();
    all.retain_mut(|app| {
        let name = app.name.to_lowercase();
        // Whoever writes the name of a program means that one.
        let is_anothers =
            id(app).as_ref() != Some(&name) && programs.iter().any(|(id, _)| *id == name);
        if is_anothers || names.contains(&name) {
            let Some(program) = &app.program else {
                return false;
            };
            app.name = format!("{} ({program})", app.name);
        }
        names.push(app.name.to_lowercase());
        true
    });
    for app in &mut all {
        let own = id(app);
        let same = programs.iter().filter(|(id, _)| Some(id) == own.as_ref());
        app.is_shared = same.clone().any(|(_, place)| *place != app.place);
        // A game that Steam starts, or a page that Chrome shows, is not told by that program.
        if app.has_arguments && same.count() > 1 {
            app.program = None;
        }
    }
    all
}

/// The files in a folder and those below it, in the same order each time.
pub fn files(folder: &Path) -> Vec<PathBuf> {
    /// Links could lead in circles.
    const DEEPEST: u32 = 6;
    fn look(folder: &Path, deeper: u32, found: &mut Vec<PathBuf>) {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            match path.is_dir() {
                true if deeper > 0 => look(&path, deeper - 1, found),
                true => {}
                false => found.push(path),
            }
        }
    }
    let mut found = Vec::new();
    look(folder, DEEPEST, &mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, path: &str, arguments: bool) -> App {
        App {
            name: name.into(),
            program: (!path.is_empty()).then(|| file_name(path).into()),
            place: Place::File(path.into()),
            has_arguments: arguments,
            ..App::default()
        }
    }

    fn is(all: Vec<App>, expected: &[(&str, &str)]) {
        let all = tidy(all);
        let listed = |app: &App| (app.name.clone(), app.program.clone().unwrap_or_default());
        let all: Vec<_> = all.iter().map(listed).collect();
        let expected: Vec<_> = expected
            .iter()
            .map(|&(name, program)| (name.to_owned(), program.to_owned()))
            .collect();
        assert_eq!(all, expected);
    }

    #[test]
    fn lists_each_app_once_by_a_name_of_its_own() {
        let all = vec![
            app("Word", "WINWORD.EXE", false),
            app("Outlook", "OUTLOOK.EXE", false),
            app("word", "winword.exe", false),
            app("Outlook", "olk.exe", false),
            app("Control Panel", "", false),
            app("Control Panel", "", true),
        ];
        let expected = [
            ("Control Panel", ""),
            ("Outlook", "OUTLOOK.EXE"),
            ("Outlook (olk.exe)", "olk.exe"),
            ("Word", "WINWORD.EXE"),
        ];
        is(all, &expected);
    }

    #[test]
    fn leaves_the_name_of_a_program_to_that_program() {
        let all = tidy(vec![
            app("Outlook", "olk.exe", false),
            app("Outlook (classic)", "OUTLOOK.EXE", false),
            // A page that a browser shows.
            app("Discord", "", true),
            app("Discord PTB", "Discord.exe", false),
            app("Firefox", "/a/firefox.exe", false),
            app("Firefox Nightly", "/b/firefox.exe", false),
        ]);
        let found = |name| by_name(&all, name).map(|app| app.name.as_str());
        // They mean the programs, whatever the list says.
        assert_eq!(found("outlook"), None);
        assert_eq!(found("discord"), None);
        assert_eq!(found("Outlook (olk.exe)"), Some("Outlook (olk.exe)"));
        assert_eq!(found("firefox"), Some("Firefox"));
    }

    #[test]
    fn does_not_take_one_app_for_another_with_the_same_program() {
        let all = vec![
            app("Steam", "steam.exe", false),
            app("Half-Life", "steam.exe", true),
            app("Studio 2019", "/2019/devenv.exe", false),
            app("Studio 2022", "/2022/devenv.exe", false),
            app("Slack", "slack.exe", true),
            app("Kate", "/bin/kate", true),
            app("Notes", "/bin/kate", true),
        ];
        let expected = [
            ("Half-Life", ""),
            ("Kate", ""),
            ("Notes", ""),
            ("Slack", "slack.exe"),
            ("Steam", "steam.exe"),
            ("Studio 2019", "devenv.exe"),
            ("Studio 2022", "devenv.exe"),
        ];
        is(all, &expected);
    }

    #[test]
    fn tells_the_windows_of_apps_with_the_same_program_by_where_that_is() {
        let script = App {
            place: Place::Behind("/usr/bin/firefox".into()),
            ..app("Firefox ESR", "firefox", false)
        };
        let all = tidy(vec![
            app("Firefox", "/opt/firefox/firefox", false),
            app("Firefox Nightly", "/opt/nightly/firefox", false),
            script,
            app("Steam", "/usr/bin/steam", false),
            app("Half-Life", "/usr/bin/steam", true),
        ]);
        let own = |name: &str| by_name(&all, name).unwrap().own();
        let has = |name: &str, window: &str| own(name).unwrap().is(window);
        assert!(has("Firefox", "/opt/firefox/firefox"));
        assert!(!has("Firefox", "/opt/nightly/firefox"));
        assert!(has("Firefox Nightly", "/opt/nightly/firefox"));
        assert!(!has("Firefox Nightly", "firefox"), "that could be any");
        assert_eq!(own("Firefox ESR"), None, "nor is it known where that is");
        // Nobody else has this one, so its name will do.
        assert!(has("Steam", "/home/me/.steam/steam"));
        assert_eq!(own("Half-Life"), None);
    }

    #[test]
    fn knows_a_program_by_its_name_or_path() {
        let code = Program::named(r"C:\Apps\Code.exe");
        assert!(code.is("code") && code.is(r"D:\Other\CODE.EXE") && code.is("/usr/bin/code"));
        assert!(!code.is("codec") && !code.is("/code/vim"));
    }

    #[test]
    fn finds_an_app_by_its_name() {
        let all = [app("Word", "WINWORD.EXE", false), app("Paint", "", false)];
        let found = |name| by_name(&all, name).map(|app| app.name.as_str());
        assert_eq!(found(" word "), Some("Word"));
        assert_eq!(found("winword"), None);
    }

    #[test]
    fn tells_the_ui_no_more_than_it_needs() {
        let word = serde_json::to_value(app("Word", "/a/WINWORD.EXE", false)).unwrap();
        let shown =
            serde_json::json!({ "name": "Word", "program": "WINWORD.EXE", "switches": false });
        assert_eq!(word, shown);
    }
}
