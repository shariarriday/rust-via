//! The computer's volume and microphone, through `pactl`, which PulseAudio and
//! PipeWire both offer.

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use anyhow::{Context, Result, bail, ensure};

use super::desktop;
use crate::actions::{Turn, Volume};
use crate::platform::{Loudness, Microphone, SoundOutput, background_command, program_behind};

/// How many seconds the sound server has to answer. Whoever waits must not hang with it.
const PATIENCE: &str = "3";

fn pactl(args: &[&str]) -> Result<String> {
    let answer = background_command("timeout")
        .args([PATIENCE, "pactl"])
        .args(args)
        // Its answers are translated otherwise.
        .env("LC_ALL", "C")
        .output()
        .context("cannot run timeout (coreutils)")?;
    match answer.status.code() {
        Some(124) => bail!("the sound server does not answer"),
        Some(127) => {
            bail!("cannot reach the sound settings; install pactl (pulseaudio-utils)")
        }
        _ => {}
    }
    let problem = String::from_utf8_lossy(&answer.stderr);
    ensure!(answer.status.success(), "pactl: {}", problem.trim());
    Ok(String::from_utf8_lossy(&answer.stdout).into_owned())
}

/// The device that plays sound now.
const OUTPUT: &str = "@DEFAULT_SINK@";

pub fn set_volume(volume: Volume) -> Result<()> {
    let level = match volume {
        Volume::Mute(turn) => {
            pactl(&["set-sink-mute", OUTPUT, muted(turn)])?;
            return Ok(());
        }
        Volume::To(percent) => Some(format!("{percent}%")),
        Volume::By(_) => {
            let now = loudness()?;
            step(now, now.after(volume))
        }
    };
    if let Some(level) = level {
        pactl(&["set-sink-volume", OUTPUT, &level])?;
    }
    // Louder has to be heard.
    if volume != Volume::To(0) {
        pactl(&["set-sink-mute", OUTPUT, "0"])?;
    }
    Ok(())
}

/// What `pactl` is told to change a volume, if that changes anything. It sets no limit of its
/// own. A step leaves left and right as different as they are, but it refuses one over 100.
fn step(from: Loudness, to: Loudness) -> Option<String> {
    match i32::from(to.percent) - i32::from(from.percent) {
        0 => None,
        by @ -100..=100 => Some(format!("{by:+}%")),
        _ => Some(format!("{}%", to.percent)),
    }
}

/// How loud the computer is now.
pub fn loudness() -> Result<Loudness> {
    let answer = pactl(&["get-sink-volume", OUTPUT])?;
    Ok(Loudness {
        percent: percent(&answer).context("the sound server does not tell how loud it is")?,
        muted: pactl(&["get-sink-mute", OUTPUT])?.trim().ends_with("yes"),
    })
}

/// Tells how loud the computer is. `pactl` says when anything changes, so it is
/// only asked then.
pub struct VolumeWatcher {
    news: Child,
    changed: Arc<AtomicBool>,
    last: Option<Loudness>,
}

impl VolumeWatcher {
    pub fn open() -> Result<Self> {
        let mut news = background_command("pactl")
            .arg("subscribe")
            .env("LC_ALL", "C")
            .stdout(Stdio::piped())
            .spawn()
            .context("cannot follow the volume; install pactl (pulseaudio-utils)")?;
        let changed = Arc::new(AtomicBool::new(true));
        let (lines, noted) = (news.stdout.take(), changed.clone());
        thread::spawn(move || {
            for line in lines
                .into_iter()
                .flat_map(|out| BufReader::new(out).lines())
            {
                // Such as: Event 'change' on sink #50
                if line.is_ok_and(|line| line.contains(" on sink #") || line.contains(" on server"))
                {
                    noted.store(true, Ordering::Relaxed);
                }
            }
        });
        Ok(Self {
            news,
            changed,
            last: None,
        })
    }

    pub fn read(&mut self) -> Result<Loudness> {
        ensure!(self.news.try_wait()?.is_none(), "the sound server is gone");
        if let (Some(last), false) = (self.last, self.changed.swap(false, Ordering::Relaxed)) {
            return Ok(last);
        }
        let now = loudness()?;
        self.last = Some(now);
        Ok(now)
    }
}

impl Drop for VolumeWatcher {
    fn drop(&mut self) {
        let _ = self.news.kill();
        let _ = self.news.wait();
    }
}

/// The loudest, in `Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: …`.
fn percent(answer: &str) -> Option<u16> {
    let numbers = answer.split('%').filter_map(|before| {
        let number = before.rsplit([' ', '/']).next()?;
        number.parse().ok()
    });
    numbers.max()
}

/// Something a program plays.
pub struct Stream {
    id: String,
    /// What its program is called, in more than one way.
    pub programs: Vec<String>,
    pub now: Loudness,
}

impl Stream {
    pub fn set(&self, to: Loudness) -> Result<()> {
        let muted = if to.muted { "1" } else { "0" };
        if let Some(step) = step(self.now, to) {
            pactl(&["set-sink-input-volume", &self.id, &step])?;
        }
        pactl(&["set-sink-input-mute", &self.id, muted]).map(drop)
    }
}

/// Everything that programs play now.
pub fn streams() -> Result<Vec<Stream>> {
    let mut found = read_streams(&pactl(&["list", "sink-inputs"])?);
    for (stream, process) in &mut found {
        // The number means nothing here when the program has a system of its own, as with Flatpak.
        stream.programs.extend(process.and_then(engine_owner));
    }
    Ok(found.into_iter().map(|(stream, _)| stream).collect())
}

/// The program behind a browser that another one has inside.
fn engine_owner(process: u32) -> Option<String> {
    let look = |process| {
        let status = std::fs::read_to_string(format!("/proc/{process}/status")).ok()?;
        let parent = status.lines().find_map(|line| line.strip_prefix("PPid:"))?;
        Some((parent.trim().parse().ok()?, desktop::program_of(process)?))
    };
    program_behind(process, look)
}

/// Each with the process that plays it, if that is known.
fn read_streams(list: &str) -> Vec<(Stream, Option<u32>)> {
    let read = |text: &str| {
        let after = |label: &str| {
            let lines = text.lines().map(str::trim);
            let mut found = lines.filter_map(|line| line.strip_prefix(label));
            found.next().map(str::trim)
        };
        let property = |name: &str| {
            let value = after(&format!("{name} = "))?;
            Some(value.trim_matches('"').to_owned())
        };
        let app_id = property("pipewire.access.portal.app_id");
        let programs = [
            property("application.process.binary"),
            property("application.name"),
            app_id.map(|id| desktop::program(&id).to_owned()),
        ];
        let stream = Stream {
            id: text.lines().next()?.trim().to_owned(),
            programs: programs.into_iter().flatten().collect(),
            now: Loudness {
                percent: percent(after("Volume:")?)?,
                muted: after("Mute:") == Some("yes"),
            },
        };
        let process = property("application.process.id").and_then(|id| id.parse().ok());
        Some((stream, process))
    };
    // Only at the beginning of a line: a song may be called anything.
    let list = format!("\n{list}");
    list.split("\nSink Input #")
        .skip(1)
        .filter_map(read)
        .collect()
}

/// The devices that can play sound.
pub fn sound_outputs() -> Result<Vec<SoundOutput>> {
    let current = pactl(&["get-default-sink"])?;
    Ok(outputs(&pactl(&["list", "sinks"])?, current.trim()))
}

pub fn use_sound_output(output: &SoundOutput) -> Result<()> {
    pactl(&["set-default-sink", &output.id]).map(drop)
}

/// What the sound server plays to when there is no device. Nobody hears it.
const STAND_IN: &str = "auto_null";

/// Each device in the list begins with its name, and its description follows.
fn outputs(sinks: &str, current: &str) -> Vec<SoundOutput> {
    let after = |label| {
        sinks
            .lines()
            .filter_map(move |line| line.trim().strip_prefix(label))
    };
    let described = after("Name: ").zip(after("Description: "));
    let described = described.filter(|(id, _)| *id != STAND_IN);
    let output = |(id, name): (&str, &str)| SoundOutput {
        id: id.into(),
        name: name.into(),
        current: id == current,
    };
    described.map(output).collect()
}

/// The microphone programs use, by its name, if there is any.
pub fn usual_microphones() -> Result<Vec<String>> {
    let name = pactl(&["get-default-source"])?.trim().to_owned();
    // Without a microphone it is the computer's own sound.
    let is_one = !name.is_empty() && !name.ends_with(".monitor");
    Ok(is_one.then_some(name).into_iter().collect())
}

pub fn is_muted(microphone: &str) -> Result<bool> {
    let answer = pactl(&["get-source-mute", microphone])?;
    Ok(answer.trim().ends_with("yes"))
}

/// Tells whether it is there.
pub fn mute_microphone(microphone: &str, muted: bool) -> Result<bool> {
    let how = if muted { "1" } else { "0" };
    match pactl(&["set-source-mute", microphone, how]) {
        Err(error) if error.to_string().contains("No such entity") => Ok(false),
        answer => answer.map(|_| true),
    }
}

/// Switched off, the microphone is muted.
pub fn turn_microphone(turn: Turn) -> Result<()> {
    let how = muted(turn.other_way());
    pactl(&["set-source-mute", "@DEFAULT_SOURCE@", how]).map(drop)
}

/// How pactl calls it.
fn muted(turn: Turn) -> &'static str {
    match turn {
        Turn::Flip => "toggle",
        Turn::On => "1",
        Turn::Off => "0",
    }
}

/// Whether a program records from any microphone, and whether the usual one is muted.
pub fn microphone() -> Result<Microphone> {
    let recorders = pactl(&["list", "short", "source-outputs"])?;
    let sources = pactl(&["list", "short", "sources"])?;
    // There may be no microphone at all.
    let muted = pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]).unwrap_or_default();
    Ok(Microphone {
        used: recording(&recorders, &sources),
        muted: muted.trim().ends_with("yes"),
    })
}

/// Whether anyone listens to more than the computer's own sound. Both lists have
/// a number first; a recorder's source is second, and so is a source's name.
fn recording(recorders: &str, sources: &str) -> bool {
    let column = |line: &str, n: usize| line.split('\t').nth(n).map(str::to_owned);
    let own_sound = |source: &str| {
        let mut known = sources
            .lines()
            .filter(|line| column(line, 0).as_deref() == Some(source));
        let name = known.next().and_then(|line| column(line, 1));
        name.is_some_and(|name| name.ends_with(".monitor"))
    };
    let mut heard = recorders.lines().filter_map(|line| column(line, 1));
    heard.any(|source| !own_sound(&source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_volume() {
        let answer =
            "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 0 / 0% / -inf dB";
        assert_eq!(percent(answer), Some(40));
        // The balance is on the right.
        let answer = "Volume: front-left: 26214 / 40% / -23.88 dB,   front-right: 65536 / 100% / 0.00 dB\n\
                      \x20       balance 0.60";
        assert_eq!(percent(answer), Some(100));
        assert_eq!(percent("Volume: mono: 98304 / 150% / 10.57 dB"), Some(150));
        assert_eq!(percent("no such sink"), None);
    }

    #[test]
    fn stops_at_as_loud_as_it_gets() {
        let change = |percent, volume| {
            let now = Loudness {
                percent,
                muted: false,
            };
            step(now, now.after(volume))
        };
        let told = |percent, by| change(percent, Volume::By(by));
        assert_eq!(told(40, 5).as_deref(), Some("+5%"));
        assert_eq!(told(98, 5).as_deref(), Some("+2%"));
        assert_eq!(told(100, 5), None);
        assert_eq!(told(150, 5), None, "turned up on purpose");
        assert_eq!(told(150, -5).as_deref(), Some("-5%"));
        assert_eq!(told(3, -5).as_deref(), Some("-3%"));
        assert_eq!(change(150, Volume::To(40)).as_deref(), Some("40%"));
    }

    #[test]
    #[ignore = "changes the volume, and needs `pacat` to play; run it by hand with --ignored"]
    fn never_gets_louder_than_all_there_is() {
        let app = || crate::platform::app_loudness("pacat").map(|now| now.percent);
        let all = || loudness().map(|now| now.percent);
        let change = |volume| {
            set_volume(volume).unwrap();
            crate::platform::set_app_volume("pacat", volume).unwrap();
            [all().unwrap(), app().unwrap()]
        };
        assert_eq!(change(Volume::To(90)), [90; 2]);
        let louder = [(); 5].map(|()| change(Volume::By(5)));
        assert_eq!(louder, [[95; 2], [100; 2], [100; 2], [100; 2], [100; 2]]);
        pactl(&["set-sink-volume", OUTPUT, "150%"]).unwrap();
        streams().unwrap()[0]
            .set(Loudness {
                percent: 150,
                muted: false,
            })
            .unwrap();
        assert_eq!(change(Volume::By(5)), [150; 2]);
        assert_eq!(change(Volume::By(-5)), [145; 2]);
        assert_eq!(change(Volume::To(40)), [40; 2]);
    }

    #[test]
    fn lists_what_plays_sound() {
        let sinks = "Sink #50\n\tState: IDLE\n\tName: alsa_output.pci\n\tDescription: Speakers\n\
                     \tProperties:\n\t\tdevice.description = \"x\"\n\n\
                     Sink #61\n\tName: bluez.headset\n\tDescription: My headset\n";
        let found = outputs(sinks, "bluez.headset");
        let names: Vec<_> = found.iter().map(|o| (o.name.as_str(), o.current)).collect();
        assert_eq!(names, [("Speakers", false), ("My headset", true)]);
        assert_eq!(found[1].id, "bluez.headset");

        let nothing = "Sink #1\n\tName: auto_null\n\tDescription: Dummy Output\n";
        assert!(outputs(nothing, "auto_null").is_empty());
    }

    #[test]
    fn reads_what_programs_play() {
        let list = "Sink Input #123\n\tDriver: PipeWire\n\tCorked: no\n\tMute: no\n\
                    \tVolume: front-left: 45875 /  70% / -9.29 dB,   front-right: 45875 /  70% / -9.29 dB\n\
                    \t        balance 0.00\n\tProperties:\n\
                    \t\tapplication.name = \"Firefox\"\n\
                    \t\tmedia.name = \"Sink Input #9\"\n\
                    \t\tapplication.process.id = \"3031\"\n\
                    \t\tapplication.process.binary = \"firefox-bin\"\n\n\
                    Sink Input #130\n\tMute: yes\n\tVolume: mono: 65536 / 100% / 0.00 dB\n\
                    \tProperties:\n\t\tapplication.name = \"spotify\"\n\
                    \t\tpipewire.access.portal.app_id = \"com.spotify.Client\"\n\n\
                    Sink Input #131\n\tMute: no\n\tVolume: (none)\n";
        let found = read_streams(list);
        let [(firefox, Some(3031)), (spotify, None)] = &found[..] else {
            panic!("{} found", found.len());
        };
        assert_eq!(firefox.programs, ["firefox-bin", "Firefox"]);
        assert_eq!((firefox.id.as_str(), firefox.now.percent), ("123", 70));
        assert_eq!(spotify.programs, ["spotify", "Client"]);
        assert_eq!((spotify.id.as_str(), spotify.now.muted), ("130", true));
        assert!(read_streams("").is_empty());
    }

    #[test]
    fn finds_out_who_plays() {
        let own = engine_owner(std::process::id()).unwrap();
        assert!(own.starts_with("rust_via"), "{own}");
        assert_eq!(engine_owner(u32::MAX), None);
    }

    #[test]
    fn tells_a_microphone_from_the_computers_own_sound() {
        let sources = "50\talsa_output.pci.monitor\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n\
                       51\talsa_input.usb-mic\tPipeWire\ts16le 1ch 48000Hz\tRUNNING\n";
        let music = "71\t50\t70\tPipeWire\tfloat32le 1ch 48000Hz\n";
        let call = "72\t51\t69\tPipeWire\tfloat32le 1ch 48000Hz\n";
        assert!(!recording("", sources));
        assert!(!recording(music, sources));
        assert!(recording(&format!("{music}{call}"), sources));
    }
}
