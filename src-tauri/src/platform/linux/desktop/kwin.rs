//! KDE Plasma. Its window manager runs small scripts, which can see and move
//! windows and answer over the message bus.

use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use zbus::blocking::{Connection, connection};

use super::{Desktop, program, program_of};
use crate::actions::{Move, Turn};
use crate::lock;
use crate::platform::Title;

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
const usable = (w) => workspace.clientArea(KWin.MaximizeArea, w);
const move = (w, x, y, width, height) => { w.frameGeometry = { x, y, width, height }; };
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
            app: name((part(), pid)),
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

/// The program of a window, by its process or else its class.
fn name((class, pid): (String, i32)) -> Option<String> {
    let known = u32::try_from(pid).ok().filter(|&pid| pid > 0);
    let by_class = Some(program(&class).to_owned()).filter(|class| !class.is_empty());
    known.and_then(program_of).or(by_class)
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

    fn forget_titles(&mut self) {
        // While the old script goes on, it is tried again.
        if self.titled
            && let Ok(without) = Self::listen(false)
        {
            *self = without;
        }
    }

    fn raise(&mut self, app: &str) -> Result<bool> {
        // Scripts cannot see a process's program, so ask for every window's.
        let list =
            "windows().forEach((w) => answer(String(w.resourceClass), w.pid)); answer('', -1);";
        let script = Script::run(list)?;
        let mut found = None;
        loop {
            let (class, pid) = script.answer()?;
            if pid == -1 {
                break;
            }
            // The last one is on top.
            if name((class, pid)).is_some_and(|name| crate::profiles::app_id(&name) == app) {
                found = Some(pid);
            }
        }
        let Some(pid) = found else { return Ok(false) };
        let raise = format!(
            "const w = windows().filter((w) => w.pid === {pid}).pop();
            if (w) {{ w.minimized = false; workspace.activeWindow = w; workspace.activeClient = w; }}
            answer('', 0);"
        );
        Script::run(&raise)?.answer()?;
        Ok(true)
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
            Move::To([x, y, width, height]) => format!(
                "const a = usable(w), [h, v] = [a.width / 2, a.height / 2];
                w.setMaximize(false, false);
                move(w, a.x + {x} * h, a.y + {y} * v, {width} * h, {height} * v);"
            ),
            Move::NextDisplay => "workspace.slotWindowToNextScreen();".into(),
        };
        let script =
            format!("const w = front(); if (w) {{ {script} }} answer(w ? 'done' : '', 0);");
        let (done, _) = Script::run(&script)?.answer()?;
        ensure!(!done.is_empty(), "no window is in front");
        Ok(())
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
}
