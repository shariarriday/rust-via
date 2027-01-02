//! What displays show, for everybody who follows one. A single thread opens, reads and closes
//! them, so that each is read once, however many want to know.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};

use super::colour::{COLUMNS, HALF};
use crate::color::Rgb;
use crate::platform::{self, Capture};

/// A display nobody looked at for this long is closed. Longer than the longest pause between two
/// updates.
const KEEP: Duration = Duration::from_secs(2);
/// How long to wait for a display that does not answer.
const PATIENCE: Duration = Duration::from_secs(5);

type Reader = Box<dyn FnMut() -> Result<Vec<Rgb>>>;

/// Reading less takes less time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Whole,
    Lower,
}

/// A display, by its place in the list, and what of it matters.
type Place = (usize, Part);

struct Ask {
    place: Place,
    fresh: Duration,
    answer: Sender<Result<Vec<Rgb>>>,
}

#[derive(Debug, Clone, Default)]
pub struct Displays(Arc<OnceLock<Sender<Ask>>>);

impl Displays {
    /// Ones that are black, so that no test reads the screen of whoever runs it.
    #[cfg(test)]
    pub fn for_tests() -> Self {
        let black = || Ok(vec![[0; 3]; COLUMNS * HALF * 2]);
        let ask = start(move |_| Ok(Box::new(black)));
        Self(Arc::new(OnceLock::from(ask)))
    }

    /// Colours spread over a display, row by row: what it shows now, or what somebody else saw
    /// less than `fresh` ago. There can be more of it than was asked for, above.
    pub fn look(&self, display: usize, part: Part, fresh: Duration) -> Result<Vec<Rgb>> {
        let (answer, answered) = mpsc::channel();
        let ask = Ask {
            place: (display, part),
            fresh,
            answer,
        };
        // Whether it arrives shows below.
        let _ = self.0.get_or_init(|| start(open)).send(ask);
        let answer = answered.recv_timeout(PATIENCE);
        answer.context("the screen does not answer")?
    }
}

fn open((display, part): Place) -> Result<Reader> {
    let area = platform::area(display)?;
    let (area, rows) = match part {
        Part::Whole => (area, HALF * 2),
        Part::Lower => (area.lower_half(), HALF),
    };
    let mut capture = Capture::new(area, (COLUMNS as i32, rows as i32))?;
    Ok(Box::new(move || capture.sample()))
}

fn start(open: impl Fn(Place) -> Result<Reader> + Send + 'static) -> Sender<Ask> {
    let (ask, asked) = mpsc::channel();
    thread::spawn(move || serve(&asked, open));
    ask
}

/// A display that is open.
struct Eye {
    read: Reader,
    seen: Option<(Vec<Rgb>, Instant)>,
    asked: Instant,
}

fn serve(asked: &Receiver<Ask>, open: impl Fn(Place) -> Result<Reader>) {
    let mut eyes: HashMap<Place, Eye> = HashMap::new();
    loop {
        let ask = match eyes.is_empty() {
            true => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            false => asked.recv_timeout(KEEP),
        };
        match ask {
            Ok(ask) => {
                let _ = ask
                    .answer
                    .send(look(&mut eyes, &open, ask.place, ask.fresh));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        eyes.retain(|_, eye| eye.asked.elapsed() < KEEP);
    }
}

/// One that fails is closed, as displays may have changed: the next look opens it anew.
fn look(
    eyes: &mut HashMap<Place, Eye>,
    open: impl Fn(Place) -> Result<Reader>,
    (display, part): Place,
    fresh: Duration,
) -> Result<Vec<Rgb>> {
    let whole = (display, Part::Whole);
    // Whoever reads all of it reads this part, too.
    let place = match eyes.contains_key(&whole) {
        true => whole,
        false => (display, part),
    };
    let mut eye = match eyes.remove(&place) {
        Some(eye) => eye,
        None => Eye {
            read: open(place)?,
            seen: None,
            asked: Instant::now(),
        },
    };
    let (samples, at) = match eye.seen.take() {
        Some((samples, at)) if at.elapsed() < fresh => (samples, at),
        _ => ((eye.read)()?, Instant::now()),
    };
    eye.seen = Some((samples.clone(), at));
    eye.asked = Instant::now();
    eyes.insert(place, eye);
    Ok(samples)
}

#[cfg(test)]
pub mod tests {
    use anyhow::{bail, ensure};

    use super::*;

    /// What reading and opening did, in order.
    type Log = mpsc::Receiver<&'static str>;

    const DAY: Duration = Duration::from_secs(86_400);

    /// Displays that `show` a colour, or fail.
    pub fn fake(show: impl Fn(usize) -> Result<Rgb> + Clone + Send + 'static) -> (Displays, Log) {
        let (log, logged) = mpsc::channel();
        let ask = start(move |(display, part)| {
            let rows = match part {
                Part::Whole => HALF * 2,
                Part::Lower => HALF,
            };
            let _ = log.send("open");
            let (show, log) = (show.clone(), log.clone());
            Ok(Box::new(move || {
                let _ = log.send("read");
                Ok(vec![show(display)?; COLUMNS * rows])
            }))
        });
        (Displays(Arc::new(OnceLock::from(ask))), logged)
    }

    #[test]
    fn reads_a_display_once_for_everybody() {
        let (displays, log) = fake(|display| Ok([display as u8; 3]));
        let look = |display, fresh| {
            let samples = displays.look(display, Part::Whole, fresh);
            samples.unwrap()[0]
        };
        assert_eq!(look(0, DAY), [0; 3]);
        let other = displays.clone();
        let seen = thread::spawn(move || other.look(0, Part::Whole, DAY).unwrap()[0]);
        assert_eq!(seen.join().unwrap(), [0; 3]);
        assert_eq!(Vec::from_iter(log.try_iter()), ["open", "read"]);

        // Too old for this one, but the display is still open.
        look(0, Duration::ZERO);
        assert_eq!(Vec::from_iter(log.try_iter()), ["read"]);
        assert_eq!(look(1, DAY), [1; 3]);
        assert_eq!(Vec::from_iter(log.try_iter()), ["open", "read"]);
    }

    #[test]
    fn reads_no_more_than_somebody_needs() {
        let (displays, log) = fake(|_| Ok([0; 3]));
        let rows = |part| displays.look(0, part, DAY).unwrap().len() / COLUMNS;
        assert_eq!(rows(Part::Lower), HALF);
        assert_eq!(rows(Part::Whole), HALF * 2);
        log.try_iter().for_each(drop);
        // Now that all of it is read, once is enough.
        assert_eq!(rows(Part::Lower), HALF * 2);
        assert!(log.try_recv().is_err());
    }

    #[test]
    fn opens_a_display_anew_after_it_failed() {
        let (displays, log) = fake(|display| {
            ensure!(display == 0, "display {} is not connected", display + 1);
            bail!("no picture")
        });
        let error = |display| {
            let look = displays.look(display, Part::Whole, Duration::ZERO);
            let error = look.unwrap_err();
            error.to_string()
        };
        assert_eq!([error(0), error(0)], ["no picture", "no picture"]);
        assert_eq!(error(1), "display 2 is not connected");
        let opened = log.try_iter().filter(|what| *what == "open").count();
        assert_eq!(opened, 3);
    }
}
