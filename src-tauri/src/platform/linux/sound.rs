//! The computer's volume and microphone, through `pactl`, which PulseAudio and
//! PipeWire both offer.

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use anyhow::{Context, Result, bail, ensure};

use crate::actions::{Turn, Volume};
use crate::platform::{Loudness, Microphone, SoundOutput, background_command};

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
        Volume::To(percent) => format!("{percent}%"),
        Volume::By(percent) => format!("{percent:+}%"),
    };
    pactl(&["set-sink-volume", OUTPUT, &level])?;
    // Louder has to be heard.
    if volume != Volume::To(0) {
        pactl(&["set-sink-mute", OUTPUT, "0"])?;
    }
    Ok(())
}

/// How loud the computer is now.
pub fn loudness() -> Result<Loudness> {
    Ok(Loudness {
        percent: percent(&pactl(&["get-sink-volume", OUTPUT])?).unwrap_or(0),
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

/// The first one, in `Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: …`.
fn percent(answer: &str) -> Option<u8> {
    let (before, _) = answer.split_once('%')?;
    let number: u32 = before.rsplit([' ', '/']).next()?.parse().ok()?;
    // Louder than 100 is possible.
    Some(number.min(100) as u8)
}

/// The devices that can play sound.
pub fn sound_outputs() -> Result<Vec<SoundOutput>> {
    let current = pactl(&["get-default-sink"])?;
    Ok(outputs(&pactl(&["list", "sinks"])?, current.trim()))
}

pub fn use_sound_output(output: &SoundOutput) -> Result<()> {
    pactl(&["set-default-sink", &output.id]).map(drop)
}

/// Each device in the list begins with its name, and its description follows.
fn outputs(sinks: &str, current: &str) -> Vec<SoundOutput> {
    let after = |label| {
        sinks
            .lines()
            .filter_map(move |line| line.trim().strip_prefix(label))
    };
    let described = after("Name: ").zip(after("Description: "));
    let output = |(id, name): (&str, &str)| SoundOutput {
        id: id.into(),
        name: name.into(),
        current: id == current,
    };
    described.map(output).collect()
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
        assert_eq!(percent("Volume: mono: 98304 / 150% / 10.57 dB"), Some(100));
        assert_eq!(percent("no such sink"), None);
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
