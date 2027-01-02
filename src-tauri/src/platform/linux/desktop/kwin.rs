//! KDE Plasma. Its window manager runs small scripts, which can see and move
//! windows and answer over the message bus.

use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use zbus::blocking::{Connection, connection};

use super::{Desktop, Output, file_of, program};
use crate::actions::{Move, Turn};
use crate::lock;
use crate::platform::apps::{Program, file_name};
use crate::platform::places::{self, Movable};
use crate::platform::round::{Go, Windows};
use crate::platform::{Area, NO_WINDOW, NOT_OWN_WINDOW, Title};

const KWIN: &str = "org.kde.KWin";
const PATH: &str = "/io/github/rustvia";
const PATIENCE: Duration = Duration::from_millis(500);

/// Tells which window is in front, now and whenever that changes: its class, how many
/// were in front until then and, if `TITLED`, its title. Plasma 5 has other names for the
/// same things.
const FOLLOW: &str = "
const titled = TITLED;
const heard = {};
let count = 0;
const tell = (w) =>
  answer(w ? [w.resourceClass, count, titled ? w.caption : ''].join('\\n') : '', w ? w.pid : 0);
const follow = (w) => {
  count += 1;
  tell(w);
  if (!titled || !w || heard[w.internalId]) return;
  heard[w.internalId] = true;
  w.captionChanged.connect(() => { if (w.active) tell(w); });
};
(workspace.windowActivated || workspace.clientActivated).connect(follow);
follow(front());
";

/// What every script starts with. `BUS` is this program's name on the bus.
const COMMON: &str = "
const answer = (text, number) =>
  callDBus('BUS', '/io/github/rustvia', 'io.github.rustvia.Windows', 'Answer', text, number);
const front = () => workspace.activeWindow || workspace.activeClient;
const windows = () => workspace.stackingOrder || workspace.clientList();
const number = (w) => String(w.internalId).replace(/[^0-9a-f]/gi, '').slice(0, 16);
const usable = (w) => workspace.clientArea(KWin.MaximizeArea, w);
const move = (w, x, y, width, height) => { w.frameGeometry = { x, y, width, height }; };
";

/// Tells every window that a user would switch between, the one on top last: its number,
/// whether it is in front, and its class. A dialogue in front stands for its window.
const LIST: &str = "
let top = front();
while (top && top.transientFor) top = top.transientFor;
windows()
  .filter((w) => !w.skipTaskbar && !w.transientFor)
  .forEach((w) => {
    const isTop = Boolean(top) && number(w) === number(top);
    answer([number(w), isTop, w.resourceClass].join('\\n'), w.pid);
  });
answer('', 0);
";

/// Keeps the window in front above the others, and tells whether it is then.
const ON_TOP: &str = "
let w = front();
while (w && w.transientFor) w = w.transientFor;
if (!w || w.desktopWindow || w.dock) answer('', 0);
else if (w.pid === OWN) answer('own', 0);
else {
  w.keepAbove = WANTED;
  answer(String(w.keepAbove), 0);
}
";

/// Tells where a window is, and the usable part of its display.
const WHERE: &str = "
const w = WINDOW;
const told = (a) => [a.x, a.y, a.width, a.height].map(Math.round).join(' ');
answer(w ? [number(w), told(usable(w)), told(w.frameGeometry)].join('\\n') : '', 0);
";

/// Receives what scripts answer: a text and a number.
struct Listener(Mutex<Sender<(String, i32)>>);

#[zbus::interface(name = "io.github.rustvia.Windows")]
impl Listener {
    fn answer(&self, text: String, number: i32) {
        let _ = lock(&self.0).send((text, number));
    }
}

/// A script in the window manager, for as long as it is kept.
struct Script {
    bus: Connection,
    name: String,
    answers: Receiver<(String, i32)>,
}

impl Script {
    fn run(text: &str) -> Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let (send, answers) = mpsc::channel();
        let bus = connection::Builder::session()?
            .serve_at(PATH, Listener(Mutex::new(send)))?
            .method_timeout(PATIENCE)
            .build()?;
        let own = bus.unique_name().context("no name on the bus")?;
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("rust-via-{}-{count}", std::process::id());
        let file = std::env::temp_dir().join(format!("{name}.js"));
        fs::write(&file, COMMON.replace("BUS", own) + text)?;
        let load = || -> Result<()> {
            let call = |path: &str, on: &str, what: &str| {
                bus.call_method(Some(KWIN), path, Some(on), what, &())
            };
            let id: i32 = bus
                .call_method(
                    Some(KWIN),
                    "/Scripting",
                    Some("org.kde.kwin.Scripting"),
                    "loadScript",
                    &(file.to_string_lossy(), &name),
                )?
                .body()
                .deserialize()?;
            ensure!(id >= 0, "KDE did not take the script");
            // Plasma 6, or else Plasma 5.
            let script = "org.kde.kwin.Script";
            call(&format!("/Scripting/Script{id}"), script, "run")
                .or_else(|_| call(&format!("/{id}"), script, "run"))?;
            Ok(())
        };
        let loaded = load();
        let _ = fs::remove_file(&file);
        loaded?;
        Ok(Self { bus, name, answers })
    }

    fn answer(&self) -> Result<(String, i32)> {
        let answer = self.answers.recv_timeout(PATIENCE);
        answer.context("KDE's window manager does not answer")
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = self.bus.call_method(
            Some(KWIN),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            "unloadScript",
            &(&self.name),
        );
    }
}

/// The window in front.
#[derive(Default)]
struct Front {
    app: Option<String>,
    /// How many were in front until then.
    count: u64,
    title: String,
}

impl Front {
    fn read((text, pid): (String, i32)) -> Self {
        let mut parts = text.splitn(3, '\n');
        let mut part = || parts.next().unwrap_or_default().to_owned();
        Self {
            app: name((part(), pid)).map(|name| file_name(&name).to_owned()),
            count: part().parse().unwrap_or_default(),
            title: part(),
        }
    }
}

pub struct KWin {
    follow: Script,
    /// Titles are private, so the script only tells them once they matter.
    titled: bool,
    front: Front,
}

impl KWin {
    pub fn connect() -> Result<Self> {
        Self::listen(false)
    }

    fn listen(titled: bool) -> Result<Self> {
        let follow = Script::run(&FOLLOW.replace("TITLED", &titled.to_string()))?;
        let front = Front::read(follow.answer()?);
        Ok(Self {
            follow,
            titled,
            front,
        })
    }
}

/// The program of a window: its whole path by the process, or else a name by the class.
fn name((class, pid): (String, i32)) -> Option<String> {
    let known = u32::try_from(pid).ok().filter(|&pid| pid > 0);
    let by_class = Some(program(&class).to_owned()).filter(|class| !class.is_empty());
    known.and_then(file_of).or(by_class)
}

/// What `LIST` tells about a window.
struct Listed {
    number: u64,
    in_front: bool,
    app: Option<String>,
}

impl Listed {
    /// `None` after the last one.
    fn read((text, pid): (String, i32)) -> Option<Self> {
        let mut parts = text.splitn(3, '\n');
        let number = u64::from_str_radix(parts.next()?, 16).ok()?;
        Some(Self {
            number,
            in_front: parts.next() == Some("true"),
            app: name((parts.next().unwrap_or_default().to_owned(), pid)),
        })
    }
}

/// Finds a window by its number.
fn find(window: u64) -> String {
    format!("windows().find((w) => number(w) === '{window:016x}')")
}

/// Does something to a window `w`, if it is still there.
fn change(window: u64, script: &str) -> Result<()> {
    let window = find(window);
    Script::run(&format!(
        "const w = {window}; if (w) {{ {script} }} answer('', 0);"
    ))?
    .answer()?;
    Ok(())
}

/// The number of a window, the usable part of its display, and where it is.
fn look(window: &str) -> Result<(u64, Area, Area)> {
    let script = WHERE.replace("WINDOW", window);
    let (told, _) = Script::run(&script)?.answer()?;
    read_place(&told).context(NO_WINDOW)
}

fn read_place(told: &str) -> Option<(u64, Area, Area)> {
    let mut lines = told.lines();
    let number = u64::from_str_radix(lines.next()?, 16).ok()?;
    let mut area = || {
        let numbers = lines.next()?.split(' ').map(|number| number.parse().ok());
        let numbers: Option<Vec<i32>> = numbers.collect();
        let &[x, y, width, height] = numbers?.as_slice() else {
            return None;
        };
        Some(Area {
            x,
            y,
            width,
            height,
        })
    };
    Some((number, area()?, area()?))
}

/// A window on its way to a place on its display.
struct Moving {
    window: u64,
    usable: Area,
}

impl Movable for Moving {
    /// On Wayland its program first has to draw it in the new size.
    const PATIENCE: Duration = Duration::from_secs(1);
    /// Places and sizes are the same at every scale.
    const RESCALES: bool = false;

    fn id(&self) -> u64 {
        self.window
    }

    fn area(&mut self) -> Result<Area> {
        Ok(look(&find(self.window))?.2)
    }

    /// Scripts are not told, so what fills the display counts as such.
    fn is_maximized(&self, at: Area) -> bool {
        at.width >= self.usable.width && at.height >= self.usable.height
    }

    fn maximize(&mut self, on: bool) -> Result<()> {
        change(self.window, &format!("w.setMaximize({on}, {on});"))
    }

    fn ask(&mut self, to: Area) -> Result<()> {
        let Area {
            x,
            y,
            width,
            height,
        } = to;
        change(
            self.window,
            &format!("w.setMaximize(false, false); move(w, {x}, {y}, {width}, {height});"),
        )
    }
}

impl Desktop for KWin {
    fn app(&mut self) -> Option<String> {
        if let Some(front) = self.follow.answers.try_iter().last() {
            self.front = Front::read(front);
        }
        self.front.app.clone()
    }

    fn title(&mut self) -> Option<Title> {
        if !self.titled {
            *self = Self::listen(true).ok()?;
        }
        Some(Title {
            window: self.front.count,
            text: self.front.title.clone(),
        })
    }

    /// The script tells by itself.
    fn wait(&mut self, longest: Duration) -> bool {
        match self.follow.answers.recv_timeout(longest) {
            Ok(front) => {
                self.front = Front::read(front);
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => {
                thread::sleep(longest);
                false
            }
        }
    }

    fn forget_titles(&mut self) {
        // While the old script goes on, it is tried again.
        if self.titled
            && let Ok(without) = Self::listen(false)
        {
            *self = without;
        }
    }

    fn windows(&mut self, app: &Program) -> Result<Windows> {
        let script = Script::run(LIST)?;
        let mut windows = Windows::default();
        // Scripts cannot see a process's program, so this asks about every window.
        while let Some(window) = Listed::read(script.answer()?) {
            if window.app.is_none_or(|name| !app.is(&name)) {
                continue;
            }
            // The last one is on top.
            windows.all.insert(0, window.number);
            if window.in_front {
                windows.front = Some(window.number);
            }
        }
        Ok(windows)
    }

    fn go(&mut self, to: Go) -> Result<()> {
        let (window, script) = match to {
            Go::Minimize(window) => (window, "w.minimized = true;"),
            Go::Show(window) => (
                window,
                "w.minimized = false; workspace.activeWindow = w; workspace.activeClient = w;",
            ),
        };
        change(window, script)
    }

    fn output(&mut self) -> Option<Output> {
        const SCRIPT: &str = "
            const output = front() ? front().output : null;
            const isAlone = () =>
              workspace.screens.filter((it) => it.model === output.model).length === 1;
            answer(output ? [output.name, isAlone() ? output.model : ''].join('\\n') : '', 0);
        ";
        let (told, _) = Script::run(SCRIPT).ok()?.answer().ok()?;
        let (connector, model) = told.split_once('\n')?;
        Some(Output {
            connector: connector.to_owned(),
            model: model.to_owned(),
        })
    }

    fn place(&mut self, to: Move) -> Result<()> {
        let script = match to {
            Move::Minimize => "w.minimized = true;".into(),
            Move::Maximize(turn) => {
                let full = match turn {
                    Turn::Flip => "!(g.width >= a.width && g.height >= a.height)",
                    Turn::On => "true",
                    Turn::Off => "false",
                };
                format!(
                    "const a = usable(w), g = w.frameGeometry, full = {full};
                    w.setMaximize(full, full);"
                )
            }
            Move::NextDisplay => "workspace.slotWindowToNextScreen();".into(),
            _ => {
                let (window, usable, _) = look("front()")?;
                return places::place(&mut Moving { window, usable }, &[usable], to);
            }
        };
        let script =
            format!("const w = front(); if (w) {{ {script} }} answer(w ? 'done' : '', 0);");
        let (done, _) = Script::run(&script)?.answer()?;
        ensure!(!done.is_empty(), NO_WINDOW);
        Ok(())
    }

    fn keep_on_top(&mut self, turn: Turn) -> Result<bool> {
        let on = match turn {
            Turn::Flip => "!w.keepAbove",
            Turn::On => "true",
            Turn::Off => "false",
        };
        let script = ON_TOP.replace("OWN", &std::process::id().to_string());
        let (now, _) = Script::run(&script.replace("WANTED", on))?.answer()?;
        match now.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            "own" => bail!(NOT_OWN_WINDOW),
            _ => bail!(NO_WINDOW),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_script_tells() {
        let front = Front::read(("org.kde.kate\n3\nnotes\nand more".into(), 0));
        assert_eq!(front.app.as_deref(), Some("kate"));
        assert_eq!((front.count, front.title.as_str()), (3, "notes\nand more"));
        let nothing = Front::read((String::new(), 0));
        assert_eq!((nothing.app, nothing.title.as_str()), (None, ""));
    }

    #[test]
    fn reads_the_list_of_windows() {
        let listed = Listed::read(("6b4e2c8e00a14f7d\ntrue\norg.kde.kate".into(), 0)).unwrap();
        assert_eq!(format!("{:016x}", listed.number), "6b4e2c8e00a14f7d");
        assert!(listed.in_front);
        assert_eq!(listed.app.as_deref(), Some("kate"));
        assert!(Listed::read((String::new(), 0)).is_none(), "the end");
    }

    #[test]
    fn reads_where_a_window_is() {
        let told = "6b4e2c8e00a14f7d\n-1920 30 1920 1050\n-1920 30 960 1050";
        let (number, usable, at) = read_place(told).unwrap();
        assert_eq!(
            find(number),
            "windows().find((w) => number(w) === '6b4e2c8e00a14f7d')"
        );
        assert_eq!((usable.x, usable.width, at.width), (-1920, 1920, 960));
        for wrong in [
            "",
            "6b\n1 2 3 4",
            "6b\n1 2 3 4\n1 2 3",
            "6b\n1 2 3 4\n1 2 3 NaN",
        ] {
            assert!(read_place(wrong).is_none(), "{wrong:?}");
        }
    }
}
