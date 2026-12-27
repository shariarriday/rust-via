//! Records the sound output: WASAPI lets a program listen to what an output plays.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, Stream};

use crate::lock;

/// Ends the recording when dropped.
pub struct Recording {
    /// The recording thread waits for this to close.
    _stop: Sender<()>,
}

impl Recording {
    /// Sends samples until the output is gone. Returns how many come per second.
    pub fn start(heard: Sender<Vec<f32>>) -> Result<(u32, Self)> {
        let (ready, started) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        // A stream has to stay on the thread that opened it.
        thread::spawn(move || match open(heard) {
            Ok((rate, stream)) => {
                let _ = ready.send(Ok(rate));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        });
        let rate = started
            .recv()
            .map_err(|_| anyhow!("the sound recorder stopped"))??;
        Ok((rate, Self { _stop: stop }))
    }
}

fn open(heard: Sender<Vec<f32>>) -> Result<(u32, Stream)> {
    let output = cpal::default_host()
        .default_output_device()
        .context("there is no sound output")?;
    let config = output
        .default_output_config()
        .context("cannot read the sound output's format")?
        .config();
    let channels = usize::from(config.channels.max(1));
    // Emptied when the output fails, which tells the other end.
    let heard = Arc::new(Mutex::new(Some(heard)));
    let failed = heard.clone();
    // Recording from an output means listening to what it plays.
    let stream = output
        .build_input_stream(
            config,
            move |sound: &[f32], _| {
                if let Some(heard) = &*lock(&heard) {
                    let _ = heard.send(mix(sound, channels));
                }
            },
            move |error| {
                // The stream carries on after these.
                let harmless = [
                    ErrorKind::Xrun,
                    ErrorKind::RealtimeDenied,
                    ErrorKind::DeviceChanged,
                ];
                if !harmless.contains(&error.kind()) {
                    *lock(&failed) = None;
                }
            },
            None,
        )
        .context("cannot listen to the sound output")?;
    stream.play().context("cannot listen to the sound output")?;
    Ok((config.sample_rate, stream))
}

/// One channel from several.
fn mix(sound: &[f32], channels: usize) -> Vec<f32> {
    sound
        .chunks(channels)
        .map(|sample| sample.iter().sum::<f32>() / channels as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_channels_down_to_one() {
        assert_eq!(mix(&[0.5, -0.5, 1.0, 0.5], 2), [0.0, 0.75]);
    }
}
