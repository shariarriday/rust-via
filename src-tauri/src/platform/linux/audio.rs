//! Records the sound output with `parec`, which PulseAudio and PipeWire both offer.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use anyhow::{Context, Result};

const RATE: u32 = 48_000;

/// Ends the recording when dropped.
pub struct Recording(Child);

impl Recording {
    /// Sends samples until the output is gone. Returns how many come per second.
    pub fn start(heard: Sender<Vec<f32>>) -> Result<(u32, Self)> {
        let mut recorder = Command::new("parec")
            .args(["--device=@DEFAULT_MONITOR@", "--format=float32le"])
            .args(["--channels=1", &format!("--rate={RATE}")])
            .args(["--latency-msec=20", "--raw"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot hear the sound output; install parec (pulseaudio-utils)")?;
        let mut sound = recorder.stdout.take().expect("piped stdout");
        thread::spawn(move || {
            // 20 ms at a time.
            let mut part = [0; RATE as usize / 50 * 4];
            while sound.read_exact(&mut part).is_ok() && heard.send(samples(&part)).is_ok() {}
        });
        Ok((RATE, Self(recorder)))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn samples(bytes: &[u8]) -> Vec<f32> {
    let samples = bytes.as_chunks::<4>().0;
    samples.iter().copied().map(f32::from_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_samples() {
        let bytes = [0.5_f32, -1.0].map(f32::to_le_bytes).concat();
        assert_eq!(samples(&bytes), [0.5, -1.0]);
    }
}
