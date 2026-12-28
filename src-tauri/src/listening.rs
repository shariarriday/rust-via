//! Whether a program listens to the microphone, for whoever wants to know: the microphone
//! light and automations about calls. One thread looks for all of them, so nobody waits for
//! the sound service, and it looks only for as long as somebody asks.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::lock;
use crate::platform::{self, Microphone};

const LOOK: Duration = Duration::from_secs(1);
/// While it is in use, so muting shows soon.
const LOOK_IN_USE: Duration = Duration::from_millis(400);
/// Nobody asked for this long. A plugin that failed asks again only after five seconds.
const FORGOTTEN: Duration = Duration::from_secs(6);

/// How the microphone is, or why that cannot be told.
pub type Heard = Result<Microphone, String>;

#[derive(Debug, Default)]
struct Latest {
    heard: Option<Heard>,
    /// When somebody last wanted to know. `None` while no thread looks.
    asked: Option<Instant>,
}

#[derive(Debug, Clone, Default)]
pub struct Listening(Arc<Mutex<Latest>>);

impl Listening {
    /// What was heard last; `None` for a moment after nobody has asked for a while.
    pub fn now(&self) -> Option<Heard> {
        self.now_with(platform::microphone)
    }

    fn now_with(&self, look: impl Fn() -> Result<Microphone> + Send + 'static) -> Option<Heard> {
        let mut latest = lock(&self.0);
        if latest.asked.replace(Instant::now()).is_none() {
            let shared = self.clone();
            thread::spawn(move || {
                while let Some(pause) = shared.look(&look) {
                    thread::sleep(pause);
                }
            });
        }
        latest.heard.clone()
    }

    /// Looks once, and tells when to do so again: not when nobody wants to know any more.
    fn look(&self, look: impl Fn() -> Result<Microphone>) -> Option<Duration> {
        let heard = look().map_err(|error| format!("{error:#}"));
        let used = heard.as_ref().is_ok_and(|now| now.used);
        let mut latest = lock(&self.0);
        if latest.asked.is_none_or(|at| at.elapsed() > FORGOTTEN) {
            *latest = Latest::default();
            return None;
        }
        latest.heard = Some(heard);
        Some(if used { LOOK_IN_USE } else { LOOK })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use anyhow::bail;

    use super::*;

    const IN_USE: Microphone = Microphone {
        used: true,
        muted: false,
    };

    #[test]
    fn one_look_answers_everybody() {
        let listening = Listening::default();
        let (looked, looks) = channel();
        let ask = || {
            let looked = looked.clone();
            listening.now_with(move || {
                looked.send(())?;
                Ok(IN_USE)
            })
        };
        assert_eq!(ask(), None, "nobody has looked yet");
        looks.recv().unwrap();
        let heard = (0..100).find_map(|_| {
            thread::sleep(Duration::from_millis(5));
            ask()
        });
        assert_eq!(heard, Some(Ok(IN_USE)));
        assert!(looks.try_iter().count() <= 1, "however many ask");
    }

    #[test]
    fn stops_when_nobody_asks() {
        let listening = Listening::default();
        let ask = |ago| lock(&listening.0).asked = Instant::now().checked_sub(ago);
        ask(Duration::ZERO);
        assert_eq!(listening.look(|| Ok(IN_USE)), Some(LOOK_IN_USE));
        assert_eq!(listening.look(|| Ok(Microphone::default())), Some(LOOK));
        assert_eq!(listening.look(|| bail!("no pactl")), Some(LOOK));
        let heard = lock(&listening.0).heard.clone();
        assert_eq!(heard, Some(Err("no pactl".into())));

        ask(FORGOTTEN * 2);
        assert_eq!(listening.look(|| Ok(IN_USE)), None);
        // What was so then says nothing about later.
        let latest = lock(&listening.0);
        assert!(latest.heard.is_none() && latest.asked.is_none());
    }
}
