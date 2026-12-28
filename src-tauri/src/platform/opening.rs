//! Opens what a key or a macro names: an app the computer lists, a program or a link.

use std::io::{self, ErrorKind};
use std::path::Path;

use anyhow::{Context, Error, Result};

use super::apps::{App, Program};

/// What that takes.
pub trait Computer {
    /// The app that is listed under this name.
    fn named(&self, name: &str) -> Option<App>;
    /// Reads the list again, for an app that is new, has moved or is only known by its program.
    fn look_again(&self, wanted: &str) -> Option<App>;
    /// Brings a program's window to the front. `false` when it has none.
    fn bring(&self, program: &Program) -> Result<bool>;
    /// Starts a program by its name or path, or opens a link.
    fn start(&self, wanted: &str) -> Result<()>;
    fn launch(&self, app: &App) -> Result<()>;
}

/// Brings an app or a program to the front, or starts it. Also opens links.
pub fn open(wanted: &str, on: &impl Computer) -> Result<()> {
    find_and_open(wanted, on).with_context(|| format!("could not open \"{wanted}\""))
}

/// There is nothing of that name or in that place. Any other failure is no reason to look
/// for something else: the user may have refused to let it start.
pub fn missing(why: &'static str) -> Error {
    io::Error::new(ErrorKind::NotFound, why).into()
}

fn is_missing(error: &Error) -> bool {
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|error| error.kind() == ErrorKind::NotFound)
}

fn find_and_open(wanted: &str, on: &impl Computer) -> Result<()> {
    if wanted.contains("://") {
        return on.start(wanted);
    }
    // A path tells all there is to know.
    let is_path = Path::new(wanted).is_absolute();
    if !is_path && let Some(app) = on.named(wanted) {
        return open_app(&app, on);
    }
    if on.bring(&Program::named(wanted))? {
        return Ok(());
    }
    match on.start(wanted) {
        Err(error) if is_missing(&error) => match on.look_again(wanted) {
            Some(app) => open_app(&app, on),
            None => Err(error),
        },
        done => done,
    }
}

fn open_app(app: &App, on: &impl Computer) -> Result<()> {
    if let Some(program) = app.own()
        && on.bring(&program)?
    {
        return Ok(());
    }
    match on.launch(app) {
        // An update may have moved its shortcut. One that is where it was leads nowhere.
        Err(error) if is_missing(&error) => match on.look_again(&app.name) {
            Some(now) if now.name == app.name && now.start != app.start => on.launch(&now),
            _ => Err(error),
        },
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use anyhow::anyhow;

    use super::*;
    use crate::platform::apps::Place;

    /// Lists apps as (name, path of the program), and starts what is in `works`.
    #[derive(Default)]
    struct Fake {
        listed: Vec<App>,
        /// What it lists when it looks again.
        later: Vec<App>,
        windows: Vec<&'static str>,
        works: Vec<&'static str>,
        /// The user says no to these.
        refused: Vec<&'static str>,
        done: RefCell<Vec<String>>,
    }

    impl Fake {
        fn note(&self, what: &str, which: &str) {
            self.done.borrow_mut().push(format!("{what} {which}"));
        }

        fn try_to(&self, what: &str, which: &str) -> Result<()> {
            self.note(what, which);
            if self.refused.contains(&which) {
                return Err(anyhow!("it was refused"));
            }
            let works = self.works.contains(&which);
            works.then_some(()).ok_or_else(|| missing("it is gone"))
        }

        fn does(&self, wanted: &str, expected: &[&str]) -> Result<()> {
            let opened = open(wanted, self);
            assert_eq!(self.done.take(), expected, "{wanted}");
            opened
        }
    }

    impl Computer for Fake {
        fn named(&self, name: &str) -> Option<App> {
            let is = |app: &&App| app.name.eq_ignore_ascii_case(name);
            self.listed.iter().find(is).cloned()
        }

        fn look_again(&self, wanted: &str) -> Option<App> {
            self.note("look for", wanted);
            let program = Some(wanted);
            let is = |app: &&App| app.name == wanted || app.program.as_deref() == program;
            self.later.iter().find(is).cloned()
        }

        fn bring(&self, program: &Program) -> Result<bool> {
            let found = self.windows.iter().find(|window| program.is(window));
            found.inspect(|window| self.note("show", window));
            Ok(found.is_some())
        }

        fn start(&self, wanted: &str) -> Result<()> {
            self.try_to("start", wanted)
        }

        fn launch(&self, app: &App) -> Result<()> {
            let Place::File(file) = &app.place else {
                panic!("no app here is started otherwise");
            };
            self.try_to("launch", &file.to_string_lossy())
        }
    }

    fn app(name: &str, path: &str) -> App {
        App {
            name: name.into(),
            program: path.rsplit('/').next().map(str::to_owned),
            place: Place::File(path.into()),
            start: start(path),
            ..App::default()
        }
    }

    #[cfg(windows)]
    fn start(path: &str) -> crate::platform::Start {
        path.into()
    }

    #[cfg(not(windows))]
    fn start(path: &str) -> crate::platform::Start {
        crate::platform::Start::of(path)
    }

    #[test]
    fn brings_an_app_to_the_front_or_starts_it() -> Result<()> {
        let mut on = Fake {
            listed: vec![app("Word", "/a/winword.exe")],
            works: vec!["/a/winword.exe", "vim", "https://example.com"],
            ..Fake::default()
        };
        on.does("word", &["launch /a/winword.exe"])?;
        on.does("vim", &["start vim"])?;
        on.does("https://example.com", &["start https://example.com"])?;
        on.windows = vec!["/a/winword.exe", "/usr/bin/vim"];
        on.does("Word", &["show /a/winword.exe"])?;
        on.does("vim", &["show /usr/bin/vim"])
    }

    #[test]
    fn does_not_show_another_app_with_the_same_program() -> Result<()> {
        let shared = |name, path| App {
            is_shared: true,
            ..app(name, path)
        };
        let on = Fake {
            listed: vec![
                shared("Firefox", "/a/firefox"),
                shared("Firefox Nightly", "/b/firefox"),
            ],
            windows: vec!["/a/firefox"],
            works: vec!["/b/firefox"],
            ..Fake::default()
        };
        on.does("Firefox Nightly", &["launch /b/firefox"])?;
        on.does("Firefox", &["show /a/firefox"])
    }

    #[test]
    fn looks_for_a_new_app_only_when_there_is_nothing_of_that_name() -> Result<()> {
        let on = Fake {
            later: vec![app("Calculator", "/a/calc.exe"), app("Editor", "/regedit")],
            works: vec!["/a/calc.exe"],
            refused: vec!["regedit"],
            ..Fake::default()
        };
        let found = ["start calc.exe", "look for calc.exe", "launch /a/calc.exe"];
        on.does("calc.exe", &found)?;
        let error = on.does("nope", &["start nope", "look for nope"]);
        let error = format!("{:#}", error.unwrap_err());
        assert_eq!(error, "could not open \"nope\": it is gone");
        // It would ask the user the same thing again.
        let error = on.does("regedit", &["start regedit"]).unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            "could not open \"regedit\": it was refused"
        );
        Ok(())
    }

    #[test]
    fn finds_an_app_that_was_moved() -> Result<()> {
        let mut on = Fake {
            listed: vec![app("Zoom", "/old/zoom")],
            later: vec![app("Zoom", "/new/zoom")],
            works: vec!["/new/zoom"],
            ..Fake::default()
        };
        let found = ["launch /old/zoom", "look for Zoom", "launch /new/zoom"];
        on.does("zoom", &found)?;
        // Nothing has changed, and the other one has the name as its program only.
        for later in [app("Zoom", "/old/zoom"), app("Zoom Rooms", "/b/Zoom")] {
            on.later = vec![later];
            let tried = ["launch /old/zoom", "look for Zoom"];
            assert!(on.does("zoom", &tried).is_err());
        }
        on.refused = vec!["/old/zoom"];
        assert!(on.does("zoom", &["launch /old/zoom"]).is_err());
        Ok(())
    }
}
