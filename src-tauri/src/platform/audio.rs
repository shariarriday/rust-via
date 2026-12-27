//! Hears the sound the computer plays. The OS modules record it on a thread or
//! in a program of their own; here it is collected until somebody asks for it.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use anyhow::Result;

use super::Recording;

/// The computer's sound output, mixed down to one channel.
pub struct Audio {
    /// Samples per second.
    pub rate: u32,
    samples: Receiver<Vec<f32>>,
    /// Records for as long as it is kept.
    _recording: Recording,
}

impl Audio {
    pub fn open() -> Result<Self> {
        let (send, samples) = mpsc::channel();
        let (rate, recording) = Recording::start(send)?;
        Ok(Self {
            rate,
            samples,
            _recording: recording,
        })
    }

    /// What was played since the last call; empty while nothing plays. `None`
    /// once the output is gone, such as unplugged headphones.
    pub fn read(&mut self) -> Option<Vec<f32>> {
        collect(&self.samples)
    }
}

fn collect(samples: &Receiver<Vec<f32>>) -> Option<Vec<f32>> {
    let mut heard = Vec::new();
    loop {
        match samples.try_recv() {
            Ok(part) => heard.extend(part),
            Err(TryRecvError::Empty) => return Some(heard),
            Err(TryRecvError::Disconnected) => return (!heard.is_empty()).then_some(heard),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_sound_until_the_output_is_gone() {
        let (send, samples) = mpsc::channel();
        assert_eq!(collect(&samples), Some(vec![]));
        send.send(vec![0.1]).unwrap();
        send.send(vec![0.2, 0.3]).unwrap();
        assert_eq!(collect(&samples), Some(vec![0.1, 0.2, 0.3]));
        send.send(vec![0.4]).unwrap();
        drop(send);
        assert_eq!(collect(&samples), Some(vec![0.4]));
        assert_eq!(collect(&samples), None);
    }
}
