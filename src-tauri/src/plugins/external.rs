//! Plugins that are programs of their own, in any language.
//!
//! Each lives in a folder with a `plugin.json` that says how to start it. It
//! reads one JSON object per line from its standard input, and prints one per
//! line for each picture it wants to show. See `spec/plugins.md`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, SystemTime};
use std::{fs, thread};

use anyhow::{Context as _, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use super::fields::Field;
use super::{Context, Manifest, Plugin, Tick};
use crate::color::{self, Rgb};
use crate::device::MAX_COLORS;
use crate::keys::Key;
use crate::lighting::{Frame, Marks, Meter, Paint};
use crate::platform;

/// How often to look for something new to show.
const POLL: Duration = Duration::from_millis(33);
/// Longer lines than this are not pictures.
const MAX_LINE: u64 = 64 * 1024;

/// `plugin.json`.
#[derive(Debug, Clone, Deserialize)]
struct Description {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    /// The program, looked for in the plugin's folder first, and its arguments.
    command: Vec<String>,
    /// The settings to start with.
    #[serde(default)]
    settings: Value,
    /// What the settings are, to show a form for them.
    #[serde(default)]
    fields: Vec<Field>,
}

/// One line a plugin prints. Whatever it leaves out stays free for others.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Picture {
    colors: Option<Vec<String>>,
    meters: Option<Vec<MeterLine>>,
    keys: Option<String>,
    /// Colours of single keys, by their names such as `F1`.
    marks: BTreeMap<String, String>,
    /// Shown to the user in the plugin's card.
    problem: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MeterLine {
    /// Percent; left out for "busy".
    fill: Option<u8>,
    color: String,
}

impl Picture {
    fn paint(self) -> Result<Paint> {
        let color = |text: &String| -> Result<Rgb> {
            color::parse_hex(text).with_context(|| format!("\"{text}\" is not a colour"))
        };
        let strip = match (self.colors, self.meters) {
            (Some(_), Some(_)) => bail!("send either colors or meters"),
            (Some(colors), None) => {
                ensure!(
                    (1..=MAX_COLORS).contains(&colors.len()),
                    "send 1 to {MAX_COLORS} colors"
                );
                Some(Frame::Colors(
                    colors.iter().map(color).collect::<Result<_>>()?,
                ))
            }
            (None, Some(meters)) => {
                ensure!((1..=2).contains(&meters.len()), "send 1 or 2 meters");
                let meters = meters.iter().map(|meter| {
                    ensure!(
                        meter.fill.is_none_or(|fill| fill <= 100),
                        "fill must be 0 to 100"
                    );
                    Ok(Meter {
                        fill: meter.fill,
                        color: color(&meter.color)?,
                    })
                });
                Some(Frame::Meters(meters.collect::<Result<_>>()?))
            }
            (None, None) => None,
        };
        let marks = self.marks.iter().map(|(name, text)| {
            let key = Key::parse(name).with_context(|| format!("there is no key \"{name}\""))?;
            Ok((key, color(text)?))
        });
        Ok(Paint {
            strip,
            keys: self.keys.as_ref().map(color).transpose()?,
            marks: marks.collect::<Result<Marks>>()?,
            ..Paint::default()
        })
    }
}

/// Where a plugin is, and when its description changed last.
#[derive(Debug, Clone, PartialEq)]
pub struct Stamp {
    pub folder: PathBuf,
    changed: SystemTime,
}

/// Every folder in `folder` that describes a plugin.
pub fn stamps(folder: &Path) -> Vec<Stamp> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let stamp = |folder: PathBuf| {
        let about = fs::metadata(folder.join("plugin.json")).ok()?;
        let changed = about.modified().ok()?;
        Some(Stamp { folder, changed })
    };
    let mut stamps: Vec<Stamp> = entries.filter_map(|entry| stamp(entry.path())).collect();
    stamps.sort_by(|a, b| a.folder.cmp(&b.folder));
    stamps
}

pub fn load(folder: &Path) -> Result<Box<dyn Plugin>> {
    Ok(Box::new(External::load(folder)?))
}

struct External {
    about: Description,
    folder: PathBuf,
    settings: Value,
    running: Option<Running>,
    paint: Paint,
    problem: Option<String>,
}

/// The program while the plugin is on. Ends with it.
struct Running {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    /// What it was told last, to tell it only about changes.
    told: Option<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl External {
    fn load(folder: &Path) -> Result<Self> {
        let text = fs::read_to_string(folder.join("plugin.json"))?;
        let about: Description = serde_json::from_str(&text).context("plugin.json is not valid")?;
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        ensure!(
            !about.id.is_empty() && about.id.chars().all(plain),
            "the id may only have a-z, 0-9 and -"
        );
        ensure!(!about.command.is_empty(), "the command is missing");
        for field in &about.fields {
            field.check(&about.settings).context("settings")?;
        }
        Ok(Self {
            settings: about.settings.clone(),
            about,
            folder: folder.to_owned(),
            running: None,
            paint: Paint::default(),
            problem: None,
        })
    }

    fn program(&self) -> PathBuf {
        let own = self.folder.join(&self.about.command[0]);
        if own.is_file() {
            own
        } else {
            PathBuf::from(&self.about.command[0])
        }
    }

    fn start(&self) -> Result<Running> {
        let mut child = platform::background_command(self.program())
            .args(&self.about.command[1..])
            .current_dir(&self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("could not start {}", self.program().display()))?;
        let input = child.stdin.take().expect("piped stdin");
        let mut output = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (send, lines) = mpsc::channel();
        thread::spawn(move || {
            loop {
                let mut line = String::new();
                match output.by_ref().take(MAX_LINE).read_line(&mut line) {
                    Ok(1..) if send.send(line).is_ok() => {}
                    _ => return,
                }
            }
        });
        Ok(Running {
            child,
            input,
            lines,
            told: None,
        })
    }
}

impl Plugin for External {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: self.about.id.clone(),
            name: self.about.name.clone(),
            description: self.about.description.clone(),
            program: Some(self.program().display().to_string()),
            fields: self.about.fields.clone(),
        }
    }

    fn settings(&self) -> Value {
        self.settings.clone()
    }

    fn configure(&mut self, settings: Value) -> Result<()> {
        let mut next = self.about.settings.clone();
        match (next.as_object_mut(), settings) {
            // Settings that are new in the plugin start as it says.
            (Some(next), Value::Object(edited)) => next.extend(edited),
            (_, edited) => next = edited,
        }
        for field in &self.about.fields {
            field.check(&next)?;
        }
        self.settings = next;
        Ok(())
    }

    fn tick(&mut self, context: &Context) -> Result<Tick> {
        if self.running.is_none() {
            self.rest();
            self.running = Some(self.start()?);
        }
        let running = self.running.as_mut().expect("started above");

        let news = json!({
            "app": context.app,
            "colors": MAX_COLORS,
            "settings": self.settings,
        })
        .to_string();
        if running.told.as_ref() != Some(&news) {
            // A program that takes no input is fine.
            let _ = writeln!(running.input, "{news}").and_then(|()| running.input.flush());
            running.told = Some(news);
        }

        let mut latest = None;
        let ended = loop {
            match running.lines.try_recv() {
                Ok(line) => latest = Some(line),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        if let Some(line) = latest {
            let mut picture: Picture =
                serde_json::from_str(&line).context("the plugin printed something else")?;
            self.problem = picture.problem.take();
            self.paint = picture.paint()?;
        }
        if ended {
            self.running = None;
            bail!("the plugin's program ended");
        }
        Ok(Tick {
            problem: self.problem.clone(),
            ..Tick::new(self.paint.clone(), POLL)
        })
    }

    fn rest(&mut self) {
        (self.running, self.paint, self.problem) = (None, Paint::default(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(line: &str) -> Result<Paint> {
        serde_json::from_str::<Picture>(line)?.paint()
    }

    #[test]
    fn reads_pictures_and_refuses_anything_else() {
        assert_eq!(picture("{}").unwrap(), Paint::default());
        let paint = picture(r##"{"colors":["#ff0000","#0000ff"],"keys":"#00ff00"}"##).unwrap();
        assert_eq!(
            paint.strip,
            Some(Frame::Colors(vec![[255, 0, 0], [0, 0, 255]]))
        );
        assert_eq!(paint.keys, Some([0, 255, 0]));
        let marked = picture(r##"{"marks":{"F1":"#ff0000","KC_A":"#00ff00"}}"##).unwrap();
        let key = |name| Key::parse(name).unwrap();
        assert_eq!(
            marked.marks,
            Marks::from([(key("A"), [0, 255, 0]), (key("F1"), [255, 0, 0])])
        );
        let busy = picture(r##"{"meters":[{"color":"#ffffff"}]}"##).unwrap();
        assert_eq!(
            busy.strip,
            Some(Frame::Meters(vec![Meter {
                fill: None,
                color: [255; 3]
            }]))
        );
        for wrong in [
            "hello",
            r#"{"colours":[]}"#,
            r#"{"colors":[]}"#,
            r#"{"keys":"red"}"#,
            r##"{"marks":{"F99":"#ff0000"}}"##,
            r##"{"meters":[{"fill":101,"color":"#ffffff"}]}"##,
            r##"{"meters":[{"color":"#ffffff"}],"colors":["#ffffff"]}"##,
        ] {
            assert!(picture(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_example_can_be_used() {
        // Part of the test program, which may run on another computer than it was built on.
        let about = include_str!("../../../examples/plugins/clock/plugin.json");
        let folder = std::env::temp_dir().join(format!("rust-via-example-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.json"), about).unwrap();
        let clock = load(&folder).unwrap().manifest();
        fs::remove_dir_all(folder).unwrap();
        assert_eq!((clock.id.as_str(), clock.fields.len()), ("clock", 2));
    }

    #[test]
    fn checks_settings_against_the_fields_it_describes() {
        let dir = std::env::temp_dir().join(format!("rust-via-fields-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let describe = |settings: Value| {
            let about = json!({
                "id": "x", "name": "X", "command": ["x"], "settings": settings,
                "fields": [{ "key": "tint", "label": "Tint", "type": "color" }],
            });
            fs::write(dir.join("plugin.json"), about.to_string()).unwrap();
            load(&dir)
        };
        let error = describe(json!({})).err().unwrap();
        assert!(format!("{error:#}").starts_with("settings: \"Tint\" must be a colour"));

        let mut plugin = describe(json!({ "tint": "#ff0000", "new": 1 })).unwrap();
        assert_eq!(plugin.manifest().fields[0].key, "tint");
        assert!(plugin.configure(json!({ "tint": "red" })).is_err());
        plugin.configure(json!({ "tint": "#00ff00" })).unwrap();
        let expected = json!({ "tint": "#00ff00", "new": 1 });
        assert_eq!(
            plugin.settings(),
            expected,
            "keeps what is new in the plugin"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_program_and_shows_what_it_prints() {
        let dir = std::env::temp_dir().join(format!("rust-via-external-{}", std::process::id()));
        let write = |name: &str, text: &str| {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("plugin.json"), text).unwrap();
        };
        // Answers the first line it gets, if that has its setting, and ends on the next.
        let script = r##"read a; case "$a" in *blue*) echo '{"keys":"#0000ff"}';; esac; read b"##;
        let echo = json!({
            "id": "echo",
            "name": "Echo",
            "command": ["sh", "-c", script],
            "settings": { "mood": "blue" },
        });
        write("echo", &echo.to_string());
        write("broken", r#"{"id":"Not OK","name":"x","command":["x"]}"#);

        let found = stamps(&dir);
        assert_eq!(found.len(), 2);
        assert!(load(&found[0].folder).is_err());
        let mut plugin = load(&found[1].folder).unwrap();
        assert_eq!(plugin.manifest().program.as_deref(), Some("sh"));
        let mut context = Context::default();
        let mut tick = |context: &Context| {
            thread::sleep(Duration::from_millis(20));
            plugin.tick(context)
        };
        let shown = (0..100).find_map(|_| tick(&context).unwrap().paint.keys);
        assert_eq!(shown, Some([0, 0, 255]));

        context.app = Some("Code.exe".into());
        let end = (0..100).find_map(|_| tick(&context).err());
        assert!(end.unwrap().to_string().contains("ended"));
        fs::remove_dir_all(dir).unwrap();
    }
}
