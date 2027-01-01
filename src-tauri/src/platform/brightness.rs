//! How bright a display is. Monitors answer slowly, and may keep every value they are sent in
//! memory that wears. So a thread of its own sends them a few a second at most, and the last
//! one always.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Error, Result};

use super::{display_in_front, panel_of};
use crate::actions::Brightness;
use crate::lock;

/// From one value that a display is sent to its next, also when it did not take the one before:
/// it may have noted it all the same.
const PAUSE: Duration = Duration::from_millis(300);
/// How long to wait for a display to tell how bright it was.
const PATIENCE: Duration = Duration::from_secs(3);

/// A display whose brightness can be set, in percent.
pub trait Panel {
    /// What to call it, where there are several.
    fn name(&self) -> Option<&str>;
    fn read(&self) -> Result<u8>;
    fn set(&self, percent: u8) -> Result<()>;
}

/// How bright which display is.
#[derive(Debug, Clone, PartialEq)]
pub struct Shine {
    pub display: Option<String>,
    pub percent: u8,
}

/// Hears why a wish failed.
type Late = Box<dyn FnOnce(&Error) + Send>;

struct Wish {
    change: Brightness,
    late: Late,
}

/// Started by the first wish, so that no display hears anything before.
static DIMMER: LazyLock<Dimmer> = LazyLock::new(|| Dimmer::start(display_in_front, panel_of));

/// Changes the brightness of the display that the window in front is on.
pub fn change_brightness(change: Brightness, late: impl FnOnce(&Error) + Send + 'static) {
    DIMMER.change(change, Box::new(late));
}

/// What the last change comes to; `None` when it failed.
pub fn brightness_now() -> Option<Shine> {
    DIMMER.now()
}

/// Asks the display that the window in front is on.
pub fn read_brightness() -> Result<Shine> {
    let panel = panel_of(&display_in_front())?;
    Ok(shine(&panel, panel.read()?))
}

fn shine(panel: &impl Panel, percent: u8) -> Shine {
    let display = panel.name().map(str::to_owned);
    Shine { display, percent }
}

struct Dimmer {
    wishes: Sender<Wish>,
    news: Arc<News>,
}

#[derive(Default)]
struct News {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// Wishes of which nobody knows yet what they come to.
    open: usize,
    now: Option<Shine>,
}

impl News {
    /// Notes what one more wish comes to.
    fn tell(&self, now: Option<Shine>) {
        let mut state = lock(&self.state);
        state.open -= 1;
        state.now = now;
        self.changed.notify_all();
    }

    /// That did not become of it. What a later wish comes to still holds.
    fn take_back(&self, wrong: &Shine) {
        lock(&self.state).now.take_if(|now| now == wrong);
    }
}

impl Dimmer {
    /// `look` tells which display a wish is about, and `open` reaches that.
    fn start<D: PartialEq, P: Panel>(
        look: impl Fn() -> D + Send + 'static,
        open: impl Fn(&D) -> Result<P> + Send + 'static,
    ) -> Self {
        let (wishes, asked) = mpsc::channel();
        let news = Arc::<News>::default();
        let told = news.clone();
        thread::spawn(move || {
            let mut busy: Vec<Busy<D, P>> = Vec::new();
            loop {
                let wish = match busy.iter().map(|display| display.next).min() {
                    Some(next) => {
                        asked.recv_timeout(next.saturating_duration_since(Instant::now()))
                    }
                    None => asked.recv().map_err(RecvTimeoutError::from),
                };
                match wish {
                    Ok(wish) => attend(wish, look(), &mut busy, &told, &open),
                    Err(RecvTimeoutError::Timeout) => {
                        busy.retain_mut(|it| it.next > Instant::now() || it.send(&told));
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self { wishes, news }
    }

    fn change(&self, change: Brightness, late: Late) {
        lock(&self.news.state).open += 1;
        let _ = self.wishes.send(Wish { change, late });
    }

    fn now(&self) -> Option<Shine> {
        let state = lock(&self.news.state);
        let is_open = |state: &mut State| state.open > 0;
        let waited = self
            .news
            .changed
            .wait_timeout_while(state, PATIENCE, is_open);
        let (state, late) = waited.unwrap_or_else(|poisoned| poisoned.into_inner());
        state.now.clone().filter(|_| !late.timed_out())
    }
}

/// Notes a wish about a display. One that is busy is not asked how bright it is: what it tells
/// right after a change may be out of date.
fn attend<D: PartialEq, P: Panel>(
    Wish { change, late }: Wish,
    display: D,
    busy: &mut Vec<Busy<D, P>>,
    news: &News,
    open: impl Fn(&D) -> Result<P>,
) {
    if let Some(known) = busy.iter_mut().find(|known| known.display == display) {
        known.wanted = change.after(known.wanted);
        known.late = Some(late);
        return news.tell(Some(known.shine()));
    }
    match open(&display).and_then(|panel| Ok((panel.read()?, panel))) {
        Ok((now, panel)) => {
            let new = Busy {
                display,
                panel,
                wanted: change.after(now),
                has: Some(now),
                late: Some(late),
                next: Instant::now(),
            };
            news.tell(Some(new.shine()));
            busy.push(new);
        }
        // It was sent nothing, so there is no need for a pause.
        Err(error) => {
            news.tell(None);
            late(&error);
        }
    }
}

/// A display that is to be sent something, or was not long ago.
struct Busy<D, P> {
    display: D,
    panel: P,
    /// What all wishes come to.
    wanted: u8,
    /// What it has, unless that is unclear since it failed.
    has: Option<u8>,
    /// Hears about a failure of the last wish, until that is carried out.
    late: Option<Late>,
    /// When it may be sent the next value.
    next: Instant,
}

impl<D, P: Panel> Busy<D, P> {
    fn shine(&self) -> Shine {
        shine(&self.panel, self.wanted)
    }

    /// Sends what is wanted. `false` when there is nothing to send, so that it is not busy.
    fn send(&mut self, news: &News) -> bool {
        let is_new = self.has != Some(self.wanted);
        let Some(late) = self.late.take().filter(|_| is_new) else {
            return false;
        };
        let sent = self.panel.set(self.wanted);
        self.next = Instant::now() + PAUSE;
        self.has = sent.is_ok().then_some(self.wanted);
        if let Err(error) = sent {
            news.take_back(&self.shine());
            late(&error);
        }
        true
    }
}

/// How far a value is from the lowest to the highest one, in percent.
pub(super) fn percent_of(value: u32, [lowest, highest]: [u32; 2]) -> u8 {
    let whole = u64::from(highest.saturating_sub(lowest).max(1));
    let part = u64::from(value.saturating_sub(lowest));
    ((part * 100 + whole / 2) / whole).min(100) as u8
}

/// The value for a percentage. Never the lowest one, which turns some displays off.
pub(super) fn value_of(percent: u8, [lowest, highest]: [u32; 2]) -> u32 {
    let whole = u64::from(highest.saturating_sub(lowest));
    let part = (whole * u64::from(percent) + 50) / 100;
    lowest + part.max(1).min(whole) as u32
}

/// What WMI calls a monitor that Windows has under a path such as
/// `\\?\DISPLAY#LGD0555#4&2a5d9b7&0&UID265988#{e6f07b5f-…}`. WMI puts a number after it.
#[cfg(any(windows, test))]
pub(super) fn is_monitor(path: &str, wmi: &str) -> bool {
    let place = path.trim_start_matches(r"\\?\").rsplit_once('#');
    let place = place.map(|(place, _)| place.replace('#', r"\"));
    let name = wmi.rsplit_once('_').map(|(name, _)| name);
    place.is_some_and(|place| name.is_some_and(|name| name.eq_ignore_ascii_case(&place)))
}

#[cfg(test)]
mod tests {
    use std::iter;
    use std::sync::mpsc::Receiver;

    use anyhow::ensure;

    use super::*;

    /// A display that notes what it is sent, and when.
    struct Fake {
        number: usize,
        percent: Arc<Mutex<u8>>,
        sent: Sender<Sent>,
        takes: bool,
    }

    #[derive(Debug)]
    struct Sent {
        display: usize,
        percent: u8,
        at: Instant,
    }

    impl Panel for Fake {
        fn name(&self) -> Option<&str> {
            Some("Fake")
        }

        fn read(&self) -> Result<u8> {
            let percent = *lock(&self.percent);
            ensure!(percent > 0, "it does not answer");
            Ok(percent)
        }

        fn set(&self, percent: u8) -> Result<()> {
            let (display, at) = (self.number, Instant::now());
            self.sent.send(Sent {
                display,
                percent,
                at,
            })?;
            ensure!(self.takes, "it did not take that");
            *lock(&self.percent) = percent;
            Ok(())
        }
    }

    /// Displays, of which the window in front is on the first one.
    struct Desk {
        dimmer: Dimmer,
        front: Arc<Mutex<usize>>,
        seen: Receiver<Sent>,
    }

    struct Dimmed {
        now: Option<u8>,
        failed: Receiver<String>,
    }

    const LONG: Duration = Duration::from_secs(10);

    impl Desk {
        /// With displays that are this bright.
        fn new(displays: &[u8], takes: bool) -> Self {
            let displays: Vec<_> = displays
                .iter()
                .map(|&it| Arc::new(Mutex::new(it)))
                .collect();
            let front = Arc::<Mutex<usize>>::default();
            let (sent, seen) = mpsc::channel();
            let shown = front.clone();
            let open = move |&number: &usize| {
                Ok(Fake {
                    number,
                    percent: displays[number].clone(),
                    sent: sent.clone(),
                    takes,
                })
            };
            let dimmer = Dimmer::start(move || *lock(&shown), open);
            Self {
                dimmer,
                front,
                seen,
            }
        }

        fn change(&self, change: Brightness) -> Dimmed {
            let (tell, failed) = mpsc::channel();
            let late = move |error: &Error| _ = tell.send(error.to_string());
            self.dimmer.change(change, Box::new(late));
            let now = self.dimmer.now().map(|now| now.percent);
            Dimmed { now, failed }
        }

        /// What the displays are sent until nothing comes any more. Never too fast for one.
        fn sent(&self) -> Vec<Sent> {
            let first = self.seen.recv_timeout(LONG).ok();
            let more = iter::from_fn(|| self.seen.recv_timeout(PAUSE * 3).ok());
            let all: Vec<_> = first.into_iter().chain(more).collect();
            for (i, one) in all.iter().enumerate() {
                let next = all[i + 1..].iter().find(|it| it.display == one.display);
                assert!(next.is_none_or(|next| next.at - one.at >= PAUSE), "{all:?}");
            }
            all
        }
    }

    #[test]
    fn sends_a_few_values_a_second_and_the_last_one_always() {
        let desk = Desk::new(&[40], true);
        for step in 1..=9 {
            let dimmed = desk.change(Brightness::By(5));
            assert_eq!(dimmed.now, Some(40 + 5 * step), "known at once");
        }
        let sent = desk.sent();
        assert!(sent.len() < 9, "{sent:?}");
        assert_eq!(sent.last().unwrap().percent, 85);
    }

    #[test]
    fn sends_nothing_that_changes_nothing() {
        let desk = Desk::new(&[100], true);
        assert_eq!(desk.change(Brightness::By(10)).now, Some(100));
        assert_eq!(desk.change(Brightness::To(100)).now, Some(100));
        assert!(desk.seen.recv_timeout(PAUSE * 2).is_err());
    }

    #[test]
    fn says_why_a_display_cannot_be_changed() {
        let desk = Desk::new(&[0], true);
        let silent = desk.change(Brightness::To(40));
        assert_eq!(silent.now, None);
        let why = silent.failed.recv_timeout(LONG).unwrap();
        assert_eq!(why, "it does not answer");
        // It is asked anew the next time.
        let again = desk.change(Brightness::To(40));
        assert!(again.failed.recv_timeout(LONG).is_ok());

        let desk = Desk::new(&[40], false);
        let stubborn = desk.change(Brightness::To(50));
        let why = stubborn.failed.recv_timeout(LONG).unwrap();
        assert_eq!(why, "it did not take that");
        assert_eq!(desk.dimmer.now(), None, "so nobody says that it is 50%");
        // The same once more is no news for a display that has it, but this one has not.
        let again = desk.change(Brightness::To(50));
        assert!(again.failed.recv_timeout(LONG).is_ok());
    }

    #[test]
    fn spares_a_display_that_fails_as_well() {
        let desk = Desk::new(&[40], false);
        let all: Vec<_> = (0..10).map(|_| desk.change(Brightness::By(5))).collect();
        let sent = desk.sent();
        assert!(sent.len() < 10, "{sent:?}");
        assert_eq!(sent.last().unwrap().percent, 90, "it may take that one");
        assert!(all.last().unwrap().failed.try_recv().is_ok());
    }

    #[test]
    fn gives_each_display_what_was_meant_for_it() {
        let desk = Desk::new(&[40, 80], true);
        let change = |display, by| {
            *lock(&desk.front) = display;
            desk.change(Brightness::By(by)).now
        };
        assert_eq!(change(0, 10), Some(50));
        assert_eq!(change(0, 10), Some(60));
        assert_eq!(change(1, -10), Some(70), "not that of the first one");
        assert_eq!(change(0, 10), Some(70));
        assert_eq!(change(1, -10), Some(60));
        let sent = desk.sent();
        let last = |display| sent.iter().rfind(|it| it.display == display);
        assert_eq!(last(0).unwrap().percent, 70, "{sent:?}");
        assert_eq!(last(1).unwrap().percent, 60, "{sent:?}");
    }

    #[test]
    #[ignore = "changes the brightness of the display for a moment; run it by hand with --ignored"]
    fn dims_the_display_in_front_and_puts_it_back() {
        let before = read_brightness().unwrap();
        let settled = |change| {
            change_brightness(change, |error| panic!("{error:#}"));
            let now = brightness_now().unwrap();
            thread::sleep(PAUSE * 3);
            assert_eq!(read_brightness().unwrap(), now);
            now
        };
        let dimmed = settled(Brightness::By(-20));
        assert!(dimmed.percent < before.percent, "{dimmed:?}");
        assert_eq!(settled(Brightness::To(before.percent)), before);
    }

    #[test]
    fn turns_percentages_into_what_a_display_understands() {
        for (range, value, percent) in [
            ([0, 100], 40, 40),
            ([0, 96_000], 48_000, 50),
            ([20, 220], 120, 50),
            ([0, 15], 15, 100),
        ] {
            assert_eq!(percent_of(value, range), percent, "{range:?}");
            assert_eq!(value_of(percent, range), value, "{range:?}");
        }
        assert_eq!(value_of(1, [0, 15]), 1, "never off");
        assert_eq!(percent_of(500, [0, 100]), 100);
        // A display that tells nonsense.
        assert_eq!((percent_of(7, [7, 7]), value_of(50, [7, 7])), (0, 7));
    }

    #[test]
    fn finds_the_monitor_wmi_tells_about() {
        let path =
            r"\\?\DISPLAY#LGD0555#4&2a5d9b7&0&UID265988#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert!(is_monitor(path, r"DISPLAY\LGD0555\4&2a5d9b7&0&UID265988_0"));
        assert!(is_monitor(path, r"display\lgd0555\4&2A5D9B7&0&uid265988_0"));
        assert!(!is_monitor(path, r"DISPLAY\LGD0555\4&2a5d9b7&0&UID4_0"));
        assert!(!is_monitor("", "") && !is_monitor(path, ""));
    }
}
