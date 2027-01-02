//! The apps in the desktop's menu: `.desktop` files, read by the rules of freedesktop.org.
//! Flatpak and Snap put theirs there, too.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Context, Result};

use super::desktop;
use crate::platform::apps::{App, Place, file_name, files};
use crate::platform::{background_command, spawn};

/// A command line, and the folder to run it in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Start {
    words: Vec<String>,
    folder: Option<PathBuf>,
}

#[cfg(test)]
impl Start {
    pub fn of(program: &str) -> Self {
        Self {
            words: vec![program.into()],
            folder: None,
        }
    }
}

pub fn listed_apps() -> Result<Vec<App>> {
    Ok(listed_in(&folders(), &Here::new()))
}

fn listed_in(folders: &[PathBuf], here: &Here) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for folder in folders {
        for file in files(folder) {
            // The first with a name counts, so that a user can change or hide what all have.
            let below = file.strip_prefix(folder).unwrap_or(&file);
            let id = below.to_string_lossy().replace('/', "-");
            if let Some(id) = id.strip_suffix(".desktop")
                && seen.insert(id.to_owned())
                && let Ok(text) = fs::read(&file)
            {
                apps.extend(here.read(id, &String::from_utf8_lossy(&text)));
            }
        }
    }
    apps
}

pub fn launch(app: &App, _by_key: bool) -> Result<()> {
    let Start { words, folder } = &app.start;
    let (program, arguments) = words.split_first().context("it tells no program")?;
    let mut command = background_command(program);
    command.args(arguments);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    spawn(command).with_context(|| format!("\"{program}\" does not start"))
}

/// Where menus look, the user's own first.
fn folders() -> Vec<PathBuf> {
    let list = |name, usual: &str| {
        let set = env::var(name).ok().filter(|set| !set.is_empty());
        set.unwrap_or_else(|| usual.into())
    };
    let home = list("HOME", "/");
    let own = list("XDG_DATA_HOME", &format!("{home}/.local/share"));
    let all = list("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
    // Not every session has these in its list.
    let others = [
        format!("{home}/.local/share/flatpak/exports/share"),
        "/var/lib/flatpak/exports/share".into(),
        "/var/lib/snapd/desktop".into(),
    ];
    let folders = [own.as_str()].into_iter().chain(all.split(':'));
    let folders = folders.chain(others.iter().map(String::as_str));
    folders
        .map(|dir| Path::new(dir).join("applications"))
        .collect()
}

/// What of a file depends on the computer it is on.
struct Here {
    /// What to look for in brackets, as in `Name[de]`, the closest first.
    languages: Vec<String>,
    /// Such as `KDE`.
    desktops: Vec<String>,
    /// The desktop tells windows by the id of their app, and not by their program.
    by_id: bool,
    is_program: fn(&str) -> bool,
}

impl Here {
    fn new() -> Self {
        let set = |name| env::var(name).ok().filter(|set| !set.is_empty());
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set);
        let desktops = set("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self {
            languages: languages(&locale.unwrap_or_default()),
            desktops: desktops.split(':').map(str::to_owned).collect(),
            by_id: desktop::knows_ids(),
            is_program: |name| find(name).is_some(),
        }
    }

    /// The app in a file, unless menus do not show it here, it runs in a terminal and so has
    /// no window of its own, or it is not really installed.
    fn read(&self, id: &str, text: &str) -> Option<App> {
        let entry = Entry::read(text);
        let is = |key| entry.get(key) == Some("true");
        let names_this_desktop = |key| {
            let mut named = entry.get(key)?.split(';');
            Some(named.any(|name| self.desktops.iter().any(|own| own == name)))
        };
        if entry.get("Type") != Some("Application")
            || ["Hidden", "NoDisplay", "Terminal"].into_iter().any(is)
            || names_this_desktop("OnlyShowIn") == Some(false)
            || names_this_desktop("NotShowIn") == Some(true)
            || entry
                .get("TryExec")
                .is_some_and(|name| !(self.is_program)(&unescaped(name)))
        {
            return None;
        }
        let words = words(&unescaped(entry.get("Exec")?));
        if !(self.is_program)(words.first()?) {
            return None;
        }
        let translated = |language| entry.get(&format!("Name[{language}]"));
        let name = self.languages.iter().find_map(translated);
        let command = command(&words);
        let known = match self.by_id {
            true => {
                let class = entry
                    .get("StartupWMClass")
                    .filter(|class| !class.is_empty());
                let id = class.unwrap_or(id);
                Some((desktop::program(id).to_owned(), Place::Behind(id.into())))
            }
            false => program(command),
        };
        let (program, place) = known.unzip();
        let folder = entry.get("Path").map(|path| PathBuf::from(unescaped(path)));
        Some(App {
            name: unescaped(name.or(entry.get("Name"))?),
            program,
            place: place.unwrap_or_default(),
            has_arguments: command.len() > 1,
            start: Start {
                folder: folder.filter(|folder| folder.is_dir()),
                words,
            },
            ..App::default()
        })
    }
}

/// The part of a file that is about the app itself.
struct Entry<'a>(Vec<(&'a str, &'a str)>);

impl<'a> Entry<'a> {
    fn read(text: &'a str) -> Self {
        let lines = text.lines().map(str::trim);
        let lines = lines.skip_while(|line| *line != "[Desktop Entry]").skip(1);
        let lines = lines.take_while(|line| !line.starts_with('['));
        let pairs = lines.filter_map(|line| line.split_once('='));
        Self(
            pairs
                .map(|(key, value)| (key.trim(), value.trim()))
                .collect(),
        )
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        self.0
            .iter()
            .find(|(own, _)| *own == key)
            .map(|(_, value)| *value)
    }
}

/// The languages of a locale such as `de_AT.UTF-8@euro`, the closest first.
fn languages(locale: &str) -> Vec<String> {
    let (rest, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let place = rest.split('.').next().unwrap_or_default();
    let language = place.split('_').next().unwrap_or_default();
    let with = |place: &str| format!("{place}@{modifier}");
    let mut all = vec![with(place), place.into(), with(language), language.into()];
    all.dedup();
    all
}

/// A value with its escaped characters put right.
fn unescaped(value: &str) -> String {
    let mut text = String::new();
    let mut rest = value.chars();
    while let Some(c) = rest.next() {
        match (c, rest.clone().next()) {
            ('\\', Some(code @ ('s' | 'n' | 't' | 'r' | '\\'))) => {
                rest.next();
                text.push(match code {
                    's' => ' ',
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    _ => '\\',
                });
            }
            _ => text.push(c),
        }
    }
    text
}

/// The words of a command line, without the codes that stand for files to open.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut rest = line.chars();
    while let Some(c) = rest.next() {
        match (quote, c) {
            (Some(end), _) if c == end => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None | Some('"'), '\\') => word.get_or_insert_default().extend(rest.next()),
            (None, ' ' | '\t' | '\n') => words.extend(word.take()),
            (_, '%') => {
                if rest.next() == Some('%') {
                    word.get_or_insert_default().push('%');
                }
            }
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// A command line without `env` before it, which only sets something.
fn command(words: &[String]) -> &[String] {
    let sets = |word: &String| file_name(word) == "env" || word.contains('=');
    let begins = words.iter().position(|word| !sets(word));
    &words[begins.unwrap_or(words.len())..]
}

/// The program whose windows a command line leads to, and where it is, as far as one can tell.
fn program(command: &[String]) -> Option<(String, Place)> {
    /// These run something else, and their name says nothing about it.
    const RUNNERS: [&str; 7] = [
        "sh", "bash", "python", "python3", "java", "wine", "xdg-open",
    ];
    let (first, arguments) = command.split_first()?;
    let name = file_name(first);
    if name == "flatpak" {
        let inside = arguments
            .iter()
            .find_map(|word| word.strip_prefix("--command="));
        let id = arguments.iter().skip(1).find(|word| !word.starts_with('-'));
        let name = inside
            .map(file_name)
            .or(id.map(|id| desktop::program(id)))?;
        // Where it is there means nothing outside of it.
        let id = id.cloned().unwrap_or_default();
        return Some((name.to_owned(), Place::Behind(id)));
    }
    let found = find(first).unwrap_or_else(|| first.into());
    let (name, place) = match real_file(&found) {
        Some(file) if is_script(&found) => (name_of(&file), Place::File(file)),
        // A link may lead to what runs others, as those of Snap do.
        Some(file) if name_of(&file) == name => (name.to_owned(), Place::File(file)),
        _ => (
            name.to_owned(),
            Place::Behind(found.to_string_lossy().into_owned()),
        ),
    };
    (!RUNNERS.contains(&name.as_str())).then_some((name, place))
}

/// The file that runs in the end; `None` for a script, which could start anything. Those of
/// Chrome and its relatives lie beside the program, in a folder that has its name:
/// `/opt/google/chrome/google-chrome` runs `chrome`.
fn real_file(file: &Path) -> Option<PathBuf> {
    let file = file.canonicalize().ok()?;
    if !is_script(&file) {
        return Some(file);
    }
    let folder = file.parent()?;
    let beside = folder.join(folder.file_name()?);
    beside.is_file().then_some(beside)
}

fn is_script(file: &Path) -> bool {
    let mut begins = [0; 2];
    let read = fs::File::open(file).and_then(|mut file| file.read_exact(&mut begins));
    read.is_ok() && begins == *b"#!"
}

fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Finds a program by its path or, as a shell does, by its name.
fn find(program: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH").unwrap_or_default();
    // An absolute path stays what it is.
    let mut places = env::split_paths(&paths).map(|folder| folder.join(program));
    places.find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn here(locale: &str, desktop: &str, by_id: bool) -> Here {
        Here {
            languages: languages(locale),
            desktops: vec![desktop.into()],
            by_id,
            is_program: |name| !name.contains("missing"),
        }
    }

    fn read(text: &str) -> Option<App> {
        here("", "KDE", false).read("org.example.App", text)
    }

    fn file(lines: &str) -> String {
        format!(
            "# Note\n[Desktop Entry]\nType=Application\n{lines}\n[Desktop Action new]\nName=New\nExec=other"
        )
    }

    #[test]
    fn reads_an_app() {
        let app = read(&file("Name=Text\\sEditor\nExec = gedit --new %U\nIcon=x")).unwrap();
        assert_eq!(app.name, "Text Editor");
        assert_eq!(app.program.as_deref(), Some("gedit"));
        assert_eq!(app.start.words, ["gedit", "--new"]);
        assert!(app.has_arguments);
        assert_eq!(app.start.folder, None);

        let plain = read(&file("Name=A\nExec=a %f\nPath=/")).unwrap();
        assert!(!plain.has_arguments, "files to open are none");
        assert_eq!(plain.start.folder.as_deref(), Some(Path::new("/")));
    }

    #[test]
    fn leaves_out_what_menus_do() {
        assert!(read(&file("Name=A\nExec=a\nOnlyShowIn=GNOME;KDE;")).is_some());
        assert!(read(&file("Name=A\nExec=a\nNotShowIn=GNOME;")).is_some());
        assert!(read(&file("Name=A\nExec=a\nTryExec=there")).is_some());
        for hidden in [
            "NoDisplay=true",
            "Hidden=true",
            "Terminal=true",
            "OnlyShowIn=GNOME;",
            "NotShowIn=KDE;",
            "TryExec=missing",
        ] {
            assert_eq!(
                read(&file(&format!("Name=A\nExec=a\n{hidden}"))),
                None,
                "{hidden}"
            );
        }
        assert_eq!(read(&file("Name=A")), None, "nothing to start");
        assert_eq!(read(&file("Name=A\nExec=missing")), None);
        assert_eq!(read("[Desktop Entry]\nType=Link\nName=A\nExec=a"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn lets_the_user_change_and_hide_apps() {
        let dir = env::temp_dir().join(format!("rust-via-menus-{}", std::process::id()));
        let [own, all] = ["own", "all"].map(|name| dir.join(name));
        for (folder, name, lines) in [
            (&own, "a.desktop", "Name=Mine\nExec=a"),
            (&own, "kde-b.desktop", "Name=B\nExec=b\nHidden=true"),
            (&all, "a.desktop", "Name=A\nExec=a"),
            (&all, "kde/b.desktop", "Name=B\nExec=b"),
            (&all, "c.desktop", "Name=C\nExec=c"),
            (&all, "notes.txt", "Name=D\nExec=d"),
        ] {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file(lines)).unwrap();
        }
        let missing = dir.join("missing");
        let apps = listed_in(&[missing, own, all], &here("", "", false));
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["Mine", "C"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn has_the_name_in_the_users_language() {
        let text = file(
            "Name[de]=Dateien\nName=Files\nName[de_AT]=Ablage\nName[sr@latin]=Datoteke\nExec=a",
        );
        let name = |locale| here(locale, "", false).read("a", &text).unwrap().name;
        assert_eq!(name("de_AT.UTF-8"), "Ablage");
        assert_eq!(name("de_CH.UTF-8@euro"), "Dateien");
        assert_eq!(name("sr_RS@latin"), "Datoteke");
        assert_eq!(name("sr_RS"), "Files");
        assert_eq!(name("C"), "Files");
        assert_eq!(name(""), "Files");
    }

    #[test]
    fn splits_command_lines() {
        let split = |line: &str| words(&unescaped(line));
        assert_eq!(
            split(r#"a "b c" --url=%u d%%"#),
            ["a", "b c", "--url=", "d%"]
        );
        assert_eq!(
            split(r#""/opt/My App/run" "\\$x" ''"#),
            ["/opt/My App/run", "$x", ""]
        );
        assert_eq!(
            split(r"wine C:\\\\Games\\\\a.exe"),
            ["wine", r"C:\Games\a.exe"]
        );
        assert_eq!(split("sh -c 'a \"b\"'"), ["sh", "-c", "a \"b\""]);
        assert!(split(" %F ").is_empty());
    }

    #[test]
    fn knows_the_program_of_a_command() {
        let is = |line: &str, expected: Option<&str>| {
            let found = program(command(&words(line))).map(|(name, _)| name);
            assert_eq!(found.as_deref(), expected, "{line}");
        };
        is("/usr/bin/nautilus --new-window", Some("nautilus"));
        is("env A=b /snap/bin/spotify %U", Some("spotify"));
        is(
            "/usr/bin/flatpak run --branch=stable --command=firefox org.mozilla.firefox @@u %u @@",
            Some("firefox"),
        );
        is(
            "flatpak run --arch=x86_64 com.valvesoftware.Steam",
            Some("Steam"),
        );
        is("sh -c 'a b'", None);
        is("env A=b", None);
    }

    #[test]
    fn names_apps_as_the_desktop_does() {
        let program = |by_id, lines: &str| {
            let app = here("", "", by_id).read("org.gnome.Nautilus", &file(lines));
            app.unwrap().program.unwrap()
        };
        assert_eq!(program(false, "Name=A\nExec=nautilus"), "nautilus");
        assert_eq!(program(true, "Name=A\nExec=nautilus"), "Nautilus");
        let writer = "Name=A\nExec=libreoffice --writer\nStartupWMClass=libreoffice-writer";
        assert_eq!(program(true, writer), "libreoffice-writer");
    }

    #[test]
    fn finds_the_program_behind_a_script() {
        let dir = env::temp_dir().join(format!("rust-via-apps-{}", std::process::id()));
        let chrome = dir.join("chrome");
        fs::create_dir_all(&chrome).unwrap();
        fs::write(chrome.join("google-chrome"), "#!/bin/bash\n").unwrap();
        let link = dir.join("google-chrome-stable");
        symlink(chrome.join("google-chrome"), &link).unwrap();
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let is = |path: &Path, name: &str, place| {
            assert_eq!(program(&[text(path)]), Some((name.to_owned(), place)));
        };
        // With nothing beside it, it could start anything.
        is(&link, "google-chrome-stable", Place::Behind(text(&link)));
        let real = chrome.join("chrome");
        fs::write(&real, "\u{7f}ELF").unwrap();
        is(&link, "chrome", Place::File(real.clone()));
        is(&real, "chrome", Place::File(real.clone()));
        // Only its own name tells what this one runs.
        let snap = dir.join("spotify");
        symlink(&real, &snap).unwrap();
        is(&snap, "spotify", Place::Behind(text(&snap)));
        fs::remove_file(snap).unwrap();

        // In the order of their ids, and with those in folders.
        let found = files(&dir);
        assert_eq!(found.len(), 3);
        assert!(found[0].ends_with("chrome/chrome") && found[2] == link);
        fs::remove_dir_all(dir).unwrap();
    }
}
