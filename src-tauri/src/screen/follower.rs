//! Has the keys follow a display while the profile in use matches the screen's colour. It works
//! on a thread of its own, at its own pace, and never asks the engine: `Background` says what is
//! wanted, and nothing else waits for the screen.

use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::colour::show;
use super::{Displays, Following, Matcher, ScreenSettings};
use crate::lighting::Look;
use crate::lock;
use crate::profiles::{Setting, overlay};

/// How long to wait before trying to read the screen again after it failed.
const RETRY: Duration = Duration::from_secs(5);

type Show = dyn Fn(Look, bool) + Send + Sync;
type Light = dyn Fn() -> Following + Send + Sync;

/// What the profile in use wants.
#[derive(Debug, Clone, Default, PartialEq)]
struct Wish {
    look: Look,
    /// To show the screen's colour over that.
    screen: Option<ScreenSettings>,
}

pub struct Follower {
    wish: Mutex<Wish>,
    changed: Condvar,
    show: Box<Show>,
    /// How the screen light follows the screen, once that is known.
    light: OnceLock<Box<Light>>,
    problem: Mutex<Option<String>>,
}

/// What the thread remembers while it follows.
#[derive(Default)]
struct Course {
    matcher: Matcher,
    failed: Option<Instant>,
}

impl Follower {
    /// `show` gets what the keys are to look like, and whether this app's window is in front.
    pub fn start(
        displays: Displays,
        show: impl Fn(Look, bool) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let this = Arc::new(Self {
            wish: Mutex::default(),
            changed: Condvar::new(),
            show: Box::new(show),
            light: OnceLock::new(),
            problem: Mutex::default(),
        });
        let worker = this.clone();
        thread::spawn(move || worker.work(&displays));
        this
    }

    /// Follows the screen as the screen light does, unless profiles have a way of their own.
    pub fn follow_as(&self, light: impl Fn() -> Following + Send + Sync + 'static) {
        let _ = self.light.set(Box::new(light));
    }

    /// Shows what the profile in use wants. With `screen` it does so at the next update, which
    /// comes at once, so that nothing else shows in between.
    pub fn show(&self, look: Look, resting: bool, screen: Option<ScreenSettings>) {
        let mut wish = lock(&self.wish);
        if screen.is_none() {
            // Under the lock, or the thread could still show an older one after this.
            (self.show)(look.clone(), resting);
        }
        let wanted = Wish { look, screen };
        if *wish != wanted {
            *wish = wanted;
            self.changed.notify_all();
        }
    }

    /// Why it cannot follow the screen, if it is to.
    pub fn problem(&self) -> Option<String> {
        let follows = lock(&self.wish).screen.is_some();
        lock(&self.problem).clone().filter(|_| follows)
    }

    fn work(&self, displays: &Displays) {
        let mut course = Course::default();
        loop {
            let screen = {
                let mut wish = lock(&self.wish);
                if wish.screen.is_none() {
                    course = Course::default();
                    let idle = |wish: &mut Wish| wish.screen.is_none();
                    let woken = self.changed.wait_while(wish, idle);
                    wish = woken.unwrap_or_else(PoisonError::into_inner);
                    *lock(&self.problem) = None;
                }
                wish.screen.clone().unwrap_or_default()
            };
            let light = || self.light.get().map(|light| light());
            let how = screen.own_way().cloned().or_else(light);
            let how = how.unwrap_or_default();
            let settings = self.settings(&mut course, displays, &how, &screen);

            let wish = lock(&self.wish);
            if wish.screen.is_none() {
                continue;
            }
            let mut look = wish.look.clone();
            overlay(&mut look.settings, settings);
            (self.show)(look, false);
            let pause = match course.failed {
                Some(at) => RETRY.saturating_sub(at.elapsed()),
                None => how.pause(),
            };
            // Sooner when something else is wanted.
            let shown = wish.clone();
            let _ = self
                .changed
                .wait_timeout_while(wish, pause, |wish| *wish == shown);
        }
    }

    /// The settings that show the screen's colour now; none until there is one.
    fn settings(
        &self,
        course: &mut Course,
        displays: &Displays,
        how: &Following,
        screen: &ScreenSettings,
    ) -> Vec<Setting> {
        if course.failed.is_some_and(|at| at.elapsed() < RETRY) {
            return Vec::new();
        }
        let samples = displays.look(how.display, how.part(), how.pause() / 2);
        course.failed = samples.is_err().then(Instant::now);
        let problem = samples.as_ref().err();
        *lock(&self.problem) = problem.map(|error| format!("Screen light: {error:#}"));
        let color = samples
            .ok()
            .and_then(|samples| course.matcher.update(&samples, how));
        color.map_or_else(Vec::new, |color| show(color, how.follow_brightness, screen))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::mpsc::{self, Receiver};

    use anyhow::{Result, ensure};

    use super::super::displays::tests::fake;
    use super::*;
    use crate::color::Rgb;

    const PATIENCE: Duration = Duration::from_secs(5);

    fn follower(
        show: impl Fn(usize) -> Result<Rgb> + Clone + Send + 'static,
    ) -> (Arc<Follower>, Receiver<(Look, bool)>) {
        let (tell, told) = mpsc::channel();
        let show_look = move |look, resting| tell.send((look, resting)).unwrap_or_default();
        (Follower::start(fake(show).0, show_look), told)
    }

    fn look(effect: u8) -> Look {
        Look {
            settings: vec![Setting::new([3, 2], [effect])],
            ..Look::default()
        }
    }

    /// The hue shown, if it is the screen's colour.
    fn hue(look: &Look) -> Option<u8> {
        let mut settings = look.settings.iter();
        Some(settings.find(|s| s.command == [3, 4])?.value[0])
    }

    #[test]
    fn follows_the_screen_only_while_asked_to() {
        // What the screen shows can change: blue first, then red.
        let red = Arc::new(AtomicU8::new(0));
        let now = red.clone();
        let (follower, told) = follower(move |_| match now.load(Ordering::Relaxed) {
            0 => Ok([0, 0, 255]),
            _ => Ok([255, 0, 0]),
        });
        let next = || told.recv_timeout(PATIENCE).unwrap();
        follower.show(look(7), true, None);
        assert_eq!(
            next(),
            (look(7), true),
            "at once, without a look at the screen"
        );

        follower.show(look(7), false, Some(ScreenSettings::default()));
        let (first, resting) = next();
        assert_eq!(
            (hue(&first), resting),
            (Some(170), false),
            "blue from the start"
        );
        assert_eq!(first.settings[0], Setting::new([3, 2], [1]), "a solid one");
        red.store(1, Ordering::Relaxed);
        while hue(&next().0) != Some(0) {}

        // Nothing comes after the last word.
        follower.show(look(9), false, None);
        let rest: Vec<_> = told.try_iter().collect();
        assert_eq!(rest.last(), Some(&(look(9), false)));
        thread::sleep(Following::default().pause() * 3);
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn follows_as_the_screen_light_does_unless_profiles_have_their_own_way() {
        let (follower, told) = follower(|display| Ok([[255, 0, 0], [0, 0, 255]][display]));
        let on = |display| Following {
            display,
            rate: 30,
            ..Following::default()
        };
        let next = || told.recv_timeout(PATIENCE).unwrap().0;
        follower.follow_as(move || on(1));
        follower.show(look(7), false, Some(ScreenSettings::default()));
        assert_eq!(hue(&next()), Some(170));
        let own = ScreenSettings {
            own: Some(Following {
                smoothing: 0,
                ..on(0)
            }),
            ..ScreenSettings::default()
        };
        follower.show(look(7), false, Some(own.clone()));
        while hue(&next()) != Some(0) {}
        let shared = ScreenSettings {
            shared: true,
            ..own
        };
        follower.show(look(7), false, Some(shared));
        while hue(&next()) != Some(170) {}
    }

    #[test]
    fn shows_the_other_lighting_while_the_screen_cannot_be_read() {
        let (follower, told) = follower(|_| {
            ensure!(false, "no picture");
            Ok([0; 3])
        });
        let next = || told.recv_timeout(PATIENCE).unwrap();
        follower.show(look(7), false, Some(ScreenSettings::default()));
        assert_eq!(next(), (look(7), false));
        let problem = "Screen light: no picture";
        assert_eq!(follower.problem().as_deref(), Some(problem));
        // Another app comes to the front long before the next try.
        follower.show(look(9), false, Some(ScreenSettings::default()));
        assert_eq!(next(), (look(9), false));
        follower.show(look(9), false, None);
        assert_eq!(follower.problem(), None);
    }
}
