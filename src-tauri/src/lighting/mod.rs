//! What the keyboard's lights show, and who decides it.
//!
//! Profiles, plugins and "RGB off" each say what they want. `Lights` keeps the
//! latest wish of each, and one painter thread shows the result, so they never
//! compete for the keyboard. None of it is saved on the keyboard: it is put back as
//! it was when nobody wants anything. The user's own edits go through here too, so that
//! only they are ever saved.

mod notes;
mod overrides;
mod painter;
mod quiet;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::color::{self, Rgb};
use crate::device::{Backlight, Connection, Model, NO_KEYBOARD, Report, SAVE_VALUES, SET_VALUE};
use crate::keys::Key;
use crate::profiles::{Setting, overlay};
use crate::{lock, store};
use painter::Painter;
pub use quiet::Quiet;

/// How often to look again without a change: keeps drawings from expiring and
/// notices a new keyboard.
const HEARTBEAT: Duration = Duration::from_millis(500);
/// How long a plugin that is tried out goes first.
const TRIAL: Duration = Duration::from_secs(5);
/// Where the keyboard's own lighting is noted, beside the settings.
const NOTES_FILE: &str = "own-lighting.json";

/// Something to draw on a light bar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Frame {
    /// Progress meters side by side.
    Meters(Vec<Meter>),
    /// Colours from left to right, blended into each other.
    Colors(Vec<Rgb>),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Meter {
    /// Percent, or `None` for a light that moves while something is busy.
    pub fill: Option<u8>,
    pub color: Rgb,
}

impl Frame {
    /// With `percent` of its brightness.
    fn dimmed(mut self, percent: u8) -> Self {
        let dim = |color: &mut Rgb| *color = color::dimmed(*color, percent);
        match &mut self {
            Self::Meters(meters) => meters.iter_mut().for_each(|meter| dim(&mut meter.color)),
            Self::Colors(colors) => colors.iter_mut().for_each(dim),
        }
        self
    }
}

/// Colours of single keys, for keyboards that can light them one by one.
pub type Marks = BTreeMap<Key, Rgb>;

/// What a plugin wants to show. Whatever it leaves out stays free for others.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paint {
    pub strip: Option<Frame>,
    /// One colour for all the keys.
    pub keys: Option<Rgb>,
    /// The keys keep the brightness they have, whatever that of their colour is.
    pub steady: bool,
    pub marks: Marks,
}

impl Paint {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether it needs a light bar to show at all.
    pub fn only_on_strip(&self) -> bool {
        self.strip.is_some() && self.keys.is_none() && self.marks.is_empty()
    }
}

/// What the profile in use wants the keys to look like.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub settings: Vec<Setting>,
    pub marks: Marks,
    /// Keeps the keys without a mark dark.
    pub only_marks: bool,
}

/// Whether the keyboard has a light bar this app can draw on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StripState {
    /// No keyboard is connected.
    #[default]
    Idle,
    /// The keyboard, or its firmware, has none.
    Unsupported,
    Ready,
    Showing,
    Error,
}

/// What the lights show now, for the UI.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub off: bool,
    pub strip: StripState,
    /// The plugin drawing on the light bar, and what it draws.
    pub owner: Option<String>,
    pub frame: Option<Frame>,
    /// The colour a plugin gives the keys.
    pub keys: Option<Rgb>,
    /// The plugin that has the keys, or gets them once this app's window is not in front.
    pub keys_owner: Option<String>,
    /// The same for single keys.
    pub marks_owner: Option<String>,
    /// Whether single keys can be lit.
    pub single_keys: bool,
    /// Whether the keys show the lighting saved on the keyboard. Only then is what the
    /// keyboard tells about its lighting the user's own choice.
    pub own: bool,
    pub problem: Option<String>,
}

/// Everybody's wishes.
#[derive(Debug, Clone, Default)]
struct Wanted {
    /// Turned off by the user.
    off: bool,
    /// Nobody is there to see the lights.
    unseen: bool,
    /// Percent of the usual brightness at night.
    dimmed: Option<u8>,
    /// This app's window is in front: the keys show the keyboard's own lighting,
    /// so it can be edited.
    resting: bool,
    profile: Look,
    /// By rank: the first one with something to show wins.
    plugins: Vec<(String, Paint)>,
    /// The plugin being tried out, and until when: it goes first, also on the keys while
    /// this app is in front.
    trial: Option<(String, Instant)>,
    stopped: bool,
}

/// The wishes settled into one picture.
#[derive(Debug, Clone, Default, PartialEq)]
struct Scene {
    off: bool,
    dimmed: Option<u8>,
    profile: Vec<Setting>,
    keys: Option<Rgb>,
    /// `keys` leaves the brightness alone.
    steady: bool,
    marks: Marks,
    only_marks: bool,
    strip: Option<(String, Frame)>,
}

impl Wanted {
    /// The plugins, by who goes first now, and whether each is being tried out.
    fn in_order(&self) -> Vec<(&String, &Paint, bool)> {
        let trial = self.trial.as_ref();
        let trial = trial.filter(|(_, until)| Instant::now() < *until);
        let tried = |id: &String| trial.is_some_and(|(trial, _)| trial == id);
        let plugins = self.plugins.iter();
        let mut plugins: Vec<_> = plugins.map(|(id, paint)| (id, paint, tried(id))).collect();
        plugins.sort_by_key(|(_, _, tried)| !tried);
        plugins
    }

    /// The first plugin that paints this, whichever window is in front.
    fn owner(&self, paints: impl Fn(&Paint) -> bool) -> Option<String> {
        if self.stopped || self.off || self.unseen {
            return None;
        }
        let mut plugins = self.in_order().into_iter();
        let first = plugins.find(|(_, paint, _)| paints(paint));
        first.map(|(id, ..)| id.clone())
    }

    fn scene(&self) -> Scene {
        if self.stopped {
            return Scene::default();
        }
        if self.off || self.unseen {
            return Scene {
                off: true,
                ..Scene::default()
            };
        }
        let plugins = self.in_order();
        let strip = (plugins.iter()).find_map(|(id, paint, _)| Some((id, paint.strip.clone()?)));
        let dim = |frame: Frame| match self.dimmed {
            Some(percent) => frame.dimmed(percent),
            None => frame,
        };
        let mut scene = Scene {
            strip: strip.map(|(id, frame)| ((*id).clone(), dim(frame))),
            ..Scene::default()
        };
        if !self.resting {
            scene.profile = self.profile.settings.clone();
            scene.only_marks = self.profile.only_marks;
            scene.marks = self.profile.marks.clone();
        }
        let on_keys = (plugins.iter()).filter(|(_, _, tried)| !self.resting || *tried);
        let on_keys: Vec<&Paint> = on_keys.map(|(_, paint, _)| *paint).collect();
        if let Some(paint) = on_keys.iter().find(|paint| paint.keys.is_some()) {
            (scene.keys, scene.steady) = (paint.keys, paint.steady);
        }
        if let Some(paint) = on_keys.iter().find(|paint| !paint.marks.is_empty()) {
            // A plugin's marks go over the profile's.
            scene.marks.extend(&paint.marks);
        }
        scene.dimmed = (self.dimmed).filter(|_| !self.resting || scene.keys.is_some());
        scene
    }
}

impl Scene {
    /// Whether it leaves the keyboard's lighting settings as they are.
    fn is_own(&self) -> bool {
        !self.off && self.profile.is_empty() && self.keys.is_none() && self.dimmed.is_none()
    }

    /// The settings that make the keys look like this.
    fn settings(&self, backlight: Option<Backlight>) -> Vec<Setting> {
        let Some(backlight) = backlight else {
            return self.profile.clone();
        };
        if self.off {
            return backlight.off();
        }
        let mut settings = self.profile.clone();
        if let Some(color) = self.keys {
            let mut shown = backlight.show(color);
            shown.retain(|setting| !self.steady || setting.command != backlight.brightness);
            overlay(&mut settings, shown);
        }
        settings
    }
}

/// Kept across restarts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    off: bool,
    quiet: Quiet,
}

pub struct Lights {
    path: PathBuf,
    saved: Mutex<Saved>,
    wanted: Mutex<Wanted>,
    changed: Condvar,
    painter: Mutex<Painter>,
    status: Mutex<Status>,
}

impl Lights {
    /// Starts showing what is wanted.
    pub fn start(path: PathBuf, keyboard: Arc<Connection>) -> Arc<Self> {
        let this = Arc::new(Self::new(path));
        let worker = this.clone();
        thread::spawn(move || worker.work(&keyboard));
        quiet::follow(this.clone());
        this
    }

    /// Nothing is painted yet.
    fn new(path: PathBuf) -> Self {
        let (saved, _) = store::load_or_default::<Saved>(&path);
        Self {
            painter: Mutex::new(Painter::new(path.with_file_name(NOTES_FILE))),
            wanted: Mutex::new(Wanted {
                off: saved.off,
                ..Wanted::default()
            }),
            changed: Condvar::new(),
            status: Mutex::new(Status {
                off: saved.off,
                ..Status::default()
            }),
            saved: Mutex::new(saved),
            path,
        }
    }

    pub fn status(&self) -> Status {
        let mut status = lock(&self.status).clone();
        let wanted = lock(&self.wanted);
        // Anything else that is wanted may be on its way to the keyboard already.
        status.own &= wanted.scene().is_own();
        status.keys_owner = wanted.owner(|paint| paint.keys.is_some());
        status.marks_owner = wanted.owner(|paint| !paint.marks.is_empty());
        status
    }

    pub fn is_off(&self) -> bool {
        lock(&self.wanted).off
    }

    /// Whether what profiles and plugins want can be seen: not while every light is off or
    /// no keyboard is connected.
    pub fn visible(&self) -> bool {
        let connected = lock(&self.status).strip != StripState::Idle;
        let wanted = lock(&self.wanted);
        connected && !wanted.off && !wanted.unseen
    }

    /// Turns every light off, or back to what it would show.
    pub fn set_off(&self, off: bool) -> Result<()> {
        self.save(|saved| saved.off = off)?;
        self.change(|wanted| wanted.off = off);
        lock(&self.status).off = off;
        Ok(())
    }

    /// When the lights go out or dim by themselves.
    pub fn quiet(&self) -> Quiet {
        lock(&self.saved).quiet.clone()
    }

    pub fn configure_quiet(&self, quiet: Quiet) -> Result<()> {
        quiet.check()?;
        self.save(|saved| saved.quiet = quiet)
    }

    fn set_quiet(&self, unseen: bool, dimmed: Option<u8>) {
        self.change(|wanted| (wanted.unseen, wanted.dimmed) = (unseen, dimmed));
    }

    fn save(&self, change: impl FnOnce(&mut Saved)) -> Result<()> {
        let mut saved = lock(&self.saved);
        let mut next = saved.clone();
        change(&mut next);
        store::save(&self.path, &next)?;
        *saved = next;
        Ok(())
    }

    /// What the profile in use wants, and whether this app's window is in front.
    pub fn set_profile(&self, profile: Look, resting: bool) {
        self.change(|wanted| (wanted.profile, wanted.resting) = (profile, resting));
    }

    pub fn set_paint(&self, plugin: &str, paint: Paint) {
        self.change(|wanted| {
            if let Some((_, current)) = wanted.plugins.iter_mut().find(|(id, _)| id == plugin) {
                *current = paint;
            }
        });
    }

    /// Lets a plugin go first for a moment, also on the keys while this app is in front.
    /// Returns whether it has anything to show now.
    pub fn try_out(&self, plugin: &str) -> bool {
        self.change(|wanted| wanted.trial = Some((plugin.into(), Instant::now() + TRIAL)));
        let wanted = lock(&self.wanted);
        let mut plugins = wanted.plugins.iter();
        plugins.any(|(id, paint)| id == plugin && !paint.is_empty())
    }

    /// Sends the user's own VIA command to the keyboard it is meant for. One that sets or saves
    /// lighting never mixes with what profiles and plugins show at that moment.
    pub fn request(
        &self,
        keyboard: &Connection,
        (path, model): (&str, Model),
        command: &[u8],
    ) -> Result<Report> {
        if !matches!(command.first(), Some(&(SET_VALUE | SAVE_VALUES))) {
            let reply = keyboard.with(|via, info, _| {
                info.expect(path, model)?;
                via.request(command)
            });
            return reply?.context(NO_KEYBOARD);
        }
        let mut painter = lock(&self.painter);
        let reply = keyboard.with(|via, info, opened| {
            info.expect(path, model)?;
            painter.edit(via, info, opened, command, Instant::now())
        });
        drop(painter);
        if command[0] == SAVE_VALUES {
            // Not at the next heartbeat only: saving has put the user's own lighting back.
            self.paint(keyboard);
        }
        reply?.context(NO_KEYBOARD)
    }

    /// Sets which plugins there are, by id, the most important first.
    pub fn rank(&self, ids: &[String]) {
        self.change(|wanted| {
            let mut known = BTreeMap::from_iter(wanted.plugins.drain(..));
            wanted.plugins = ids
                .iter()
                .map(|id| (id.clone(), known.remove(id).unwrap_or_default()))
                .collect();
        });
    }

    /// Puts the keyboard's own lighting back for good, when the app quits.
    pub fn stop(&self, keyboard: &Connection) {
        self.change(|wanted| wanted.stopped = true);
        lock(&self.painter).hurry();
        self.paint(keyboard);
        let mut painter = lock(&self.painter);
        let connected = keyboard.with(|via, _, _| {
            painter.finish(Some(via), Instant::now());
            Ok(())
        });
        if !matches!(connected, Ok(Some(()))) {
            painter.finish(None, Instant::now());
        }
    }

    fn change(&self, change: impl FnOnce(&mut Wanted)) {
        change(&mut lock(&self.wanted));
        self.changed.notify_all();
    }

    fn work(&self, keyboard: &Connection) {
        let mut shown = Scene::default();
        loop {
            {
                let wanted = lock(&self.wanted);
                if wanted.stopped {
                    return;
                }
                // Sleep through changes that make no difference.
                let _ = self
                    .changed
                    .wait_timeout_while(wanted, HEARTBEAT, |w| !w.stopped && w.scene() == shown);
            }
            shown = self.paint(keyboard);
        }
    }

    fn paint(&self, keyboard: &Connection) -> Scene {
        let mut painter = lock(&self.painter);
        // Read under the painter's lock, so the last word always wins.
        let (scene, off) = {
            let wanted = lock(&self.wanted);
            (wanted.scene(), wanted.off)
        };
        if !scene.is_own() {
            // From the first change on, not only once all are made.
            lock(&self.status).own = false;
        }
        let painted = keyboard
            .with(|via, info, opened| painter.paint(via, info, opened, &scene, Instant::now()))
            .ok()
            .flatten();
        let own = scene.is_own() && painted.as_ref().is_some_and(|painted| painted.own);
        let painted = painted.unwrap_or_default();
        let (owner, frame) = scene.strip.clone().unzip();
        *lock(&self.status) = Status {
            off,
            strip: painted.strip,
            owner,
            frame,
            keys: scene.keys,
            // As plugins change: `status` finds them.
            keys_owner: None,
            marks_owner: None,
            single_keys: painted.single_keys,
            own,
            problem: painted.problem,
        };
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(color: Rgb) -> Option<Frame> {
        Some(Frame::Colors(vec![color]))
    }

    fn wanted() -> Wanted {
        let paint = |strip, keys| Paint {
            strip,
            keys,
            ..Paint::default()
        };
        Wanted {
            profile: Look {
                settings: vec![Setting::new([3, 1], [9]), Setting::new([3, 3], [7])],
                ..Look::default()
            },
            plugins: vec![
                ("usage".into(), Paint::default()),
                ("music".into(), paint(colors([1; 3]), None)),
                ("ambient".into(), paint(colors([2; 3]), Some([255, 0, 0]))),
            ],
            ..Wanted::default()
        }
    }

    #[test]
    fn the_first_plugin_with_something_to_show_wins() {
        let scene = wanted().scene();
        assert_eq!(
            scene.strip,
            Some(("music".into(), Frame::Colors(vec![[1; 3]])))
        );
        // The keys were left free, so a lower plugin may colour them.
        assert_eq!(scene.keys, Some([255, 0, 0]));
        let settings = scene.settings(Some(Backlight::RGB_MATRIX));
        assert_eq!(
            settings,
            [
                Setting::new([3, 3], [7]),
                Setting::new([3, 2], [1]),
                Setting::new([3, 4], [0, 255]),
                Setting::new([3, 1], [255]),
            ]
        );
    }

    #[test]
    fn a_plugin_can_leave_the_brightness_alone() {
        let mut wanted = wanted();
        wanted.plugins[2].1.steady = true;
        let scene = wanted.scene();
        let expected = [
            Setting::new([3, 1], [9]),
            Setting::new([3, 3], [7]),
            Setting::new([3, 2], [1]),
            Setting::new([3, 4], [0, 255]),
        ];
        assert_eq!(scene.settings(Some(Backlight::RGB_MATRIX)), expected);
        // Only that of the one that has the keys counts.
        wanted.plugins[1].1.keys = Some([255, 0, 0]);
        assert!(!wanted.scene().steady);
    }

    #[test]
    fn tells_who_gets_the_keys_whatever_window_is_in_front() {
        let key = Key::parse("A").unwrap();
        let mut wanted = Wanted {
            resting: true,
            ..wanted()
        };
        let keys = |wanted: &Wanted| wanted.owner(|paint| paint.keys.is_some());
        assert_eq!(wanted.scene().keys, None);
        assert_eq!(keys(&wanted).as_deref(), Some("ambient"));
        wanted.plugins[0].1.keys = Some([1; 3]);
        assert_eq!(keys(&wanted).as_deref(), Some("usage"));
        wanted.trial = Some(("ambient".into(), Instant::now() + TRIAL));
        assert_eq!(keys(&wanted).as_deref(), Some("ambient"));
        assert_eq!(wanted.owner(|paint| !paint.marks.is_empty()), None);
        wanted.plugins[1].1.marks = Marks::from([(key, [1; 3])]);
        let marks = wanted.owner(|paint| !paint.marks.is_empty());
        assert_eq!(marks.as_deref(), Some("music"));
        wanted.off = true;
        assert_eq!(keys(&wanted), None);
    }

    #[test]
    fn resting_frees_the_keys_but_not_the_bar() {
        let scene = Wanted {
            resting: true,
            ..wanted()
        }
        .scene();
        assert!(scene.settings(Some(Backlight::RGB_MATRIX)).is_empty());
        assert!(scene.strip.is_some());
    }

    #[test]
    fn knows_when_the_keyboard_shows_its_own_lighting() {
        let own = |wanted: Wanted| wanted.scene().is_own();
        assert!(own(Wanted::default()));
        assert!(!own(wanted()), "a profile and a plugin show");
        let resting = || Wanted {
            resting: true,
            ..wanted()
        };
        assert!(own(resting()), "only the light bar is drawn on");
        assert!(!own(Wanted {
            off: true,
            ..resting()
        }));
        assert!(!own(Wanted {
            unseen: true,
            ..resting()
        }));
        assert!(!own(Wanted {
            dimmed: Some(50),
            ..Wanted::default()
        }));
        // Not known without a keyboard.
        let lights = Lights::start(PathBuf::new(), Arc::default());
        assert!(!lights.status().own);
        lights.stop(&Connection::default());
    }

    #[test]
    fn off_beats_everything_until_the_app_quits() {
        let mut wanted = Wanted {
            off: true,
            resting: true,
            ..wanted()
        };
        let scene = wanted.scene();
        assert!(scene.off && scene.strip.is_none());
        assert_eq!(
            scene.settings(Some(Backlight::RGB_MATRIX)),
            [Setting::new([3, 2], [0])]
        );
        wanted.stopped = true;
        assert_eq!(wanted.scene(), Scene::default());
    }

    #[test]
    fn goes_dark_while_nobody_is_there_and_dims_at_night() {
        let mut wanted = Wanted {
            unseen: true,
            ..wanted()
        };
        assert!(wanted.scene().off);
        (wanted.unseen, wanted.dimmed) = (false, Some(50));
        wanted.plugins[1].1.strip = colors([200, 100, 1]);
        let scene = wanted.scene();
        assert_eq!(scene.strip.unwrap().1, Frame::Colors(vec![[100, 50, 1]]));
        assert_eq!(scene.dimmed, Some(50));
        wanted.resting = true;
        assert_eq!(wanted.scene().dimmed, None, "the keys are being edited");
    }

    #[test]
    fn a_plugin_marks_keys_over_the_profile() {
        let [a, b] = ["A", "B"].map(|name| Key::parse(name).unwrap());
        let mut wanted = wanted();
        wanted.profile.marks = Marks::from([(a, [1; 3]), (b, [1; 3])]);
        wanted.profile.only_marks = true;
        wanted.plugins[2].1.marks = Marks::from([(b, [2; 3])]);
        let scene = wanted.scene();
        assert_eq!(scene.marks, Marks::from([(a, [1; 3]), (b, [2; 3])]));
        assert!(scene.only_marks);
        wanted.resting = true;
        assert!(wanted.scene().marks.is_empty());
    }

    #[test]
    fn a_plugin_tried_out_goes_first_and_reaches_the_keys_for_a_moment() {
        let key = Key::parse("A").unwrap();
        let mut wanted = Wanted {
            resting: true,
            dimmed: Some(50),
            ..wanted()
        };
        let usual = wanted.scene();
        wanted.plugins[2].1.marks = Marks::from([(key, [2; 3])]);
        wanted.trial = Some(("ambient".into(), Instant::now() + TRIAL));
        let scene = wanted.scene();
        assert_eq!(scene.strip.unwrap().0, "ambient");
        assert_eq!(scene.keys, Some([255, 0, 0]));
        assert_eq!(scene.marks.len(), 1);
        assert_eq!(scene.dimmed, Some(50), "as at any other time");
        assert!(scene.profile.is_empty(), "only the plugin shows");

        // Only its own keys: another plugin keeps waiting until the window is left.
        wanted.trial = Some(("music".into(), Instant::now() + TRIAL));
        assert_eq!(wanted.scene().keys, None);
        assert!(wanted.scene().is_own());

        wanted.trial = Some(("ambient".into(), Instant::now()));
        assert_eq!(wanted.scene(), usual, "over");
        wanted.trial = Some(("ambient".into(), Instant::now() + TRIAL));
        wanted.off = true;
        assert!(wanted.scene().keys.is_none(), "off stays off");
    }

    #[test]
    fn knows_when_nothing_can_be_seen() {
        let path = std::env::temp_dir().join("rust-via-unseen/lights.json");
        // Without the painter, which would notice that no keyboard is there.
        let lights = Lights::new(path);
        assert!(!lights.visible(), "no keyboard");
        lock(&lights.status).strip = StripState::Unsupported;
        assert!(lights.visible());
        for (off, unseen) in [(true, false), (false, true)] {
            lights.change(|wanted| (wanted.off, wanted.unseen) = (off, unseen));
            assert!(!lights.visible());
        }
    }

    #[test]
    fn the_order_of_plugins_can_change() {
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let path = std::env::temp_dir().join("rust-via-no-lights.json");
        let lights = Lights::start(path, Arc::default());
        lights.rank(&ids(&["usage", "music"]));
        for (plugin, color) in [("usage", [1; 3]), ("music", [2; 3])] {
            let paint = Paint {
                strip: colors(color),
                ..Paint::default()
            };
            lights.set_paint(plugin, paint);
        }
        let owner = || lock(&lights.wanted).scene().strip.unwrap().0;
        assert_eq!(owner(), "usage");
        lights.rank(&ids(&["music", "usage"]));
        assert_eq!(owner(), "music");
        lights.rank(&ids(&["new", "usage"]));
        assert_eq!(owner(), "usage", "music is gone, and new shows nothing yet");
        lights.stop(&Connection::default());
    }

    #[test]
    fn remembers_off() {
        let dir = std::env::temp_dir().join(format!("rust-via-lights-{}", std::process::id()));
        let start = || Lights::start(dir.join("lights.json"), Arc::default());
        let lights = start();
        assert!(!lights.is_off());
        lights.set_off(true).unwrap();
        assert!(lights.status().off);
        let quiet = Quiet {
            idle: 9,
            ..Quiet::default()
        };
        lights.configure_quiet(quiet.clone()).unwrap();
        lights.stop(&Connection::default());
        let again = start();
        assert!(again.is_off());
        assert_eq!(again.quiet(), quiet);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
