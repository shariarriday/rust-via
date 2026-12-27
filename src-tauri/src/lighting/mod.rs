//! What the keyboard's lights show, and who decides it.
//!
//! Profiles, plugins and "RGB off" each say what they want. `Lights` keeps the
//! latest wish of each, and one painter thread shows the result, so they never
//! compete for the keyboard. Nothing is saved on the keyboard: it is put back as
//! it was when nobody wants anything.

mod overrides;
mod painter;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::device::{Backlight, Connection};
use crate::profiles::{Setting, overlay};
use crate::{lock, store};
use painter::Painter;

/// How often to look again without a change: keeps drawings from expiring and
/// notices a new keyboard.
const HEARTBEAT: Duration = Duration::from_millis(500);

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

/// What a plugin wants to show. Whatever it leaves out stays free for others.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paint {
    pub strip: Option<Frame>,
    /// One colour for all the keys.
    pub keys: Option<Rgb>,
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
    pub problem: Option<String>,
}

/// Everybody's wishes.
#[derive(Debug, Clone, Default)]
struct Wanted {
    off: bool,
    /// This app's window is in front: the keys show the keyboard's own lighting,
    /// so it can be edited.
    resting: bool,
    profile: Vec<Setting>,
    /// By rank: the first one with something to show wins.
    plugins: Vec<(String, Paint)>,
    stopped: bool,
}

/// The wishes settled into one picture.
#[derive(Debug, Clone, Default, PartialEq)]
struct Scene {
    off: bool,
    profile: Vec<Setting>,
    keys: Option<Rgb>,
    strip: Option<(String, Frame)>,
}

impl Wanted {
    fn scene(&self) -> Scene {
        if self.stopped {
            return Scene::default();
        }
        if self.off {
            return Scene {
                off: true,
                ..Scene::default()
            };
        }
        let mut scene = Scene {
            strip: self
                .plugins
                .iter()
                .find_map(|(id, paint)| Some((id.clone(), paint.strip.clone()?))),
            ..Scene::default()
        };
        if !self.resting {
            scene.profile = self.profile.clone();
            scene.keys = self.plugins.iter().find_map(|(_, paint)| paint.keys);
        }
        scene
    }
}

impl Scene {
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
            overlay(&mut settings, backlight.show(color));
        }
        settings
    }
}

/// Remembers "RGB off" across restarts.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    off: bool,
}

pub struct Lights {
    path: PathBuf,
    wanted: Mutex<Wanted>,
    changed: Condvar,
    painter: Mutex<Painter>,
    status: Mutex<Status>,
}

impl Lights {
    /// Starts showing what is wanted. `plugins` lists their ids, most important first.
    pub fn start(path: PathBuf, keyboard: Arc<Connection>, plugins: Vec<String>) -> Arc<Self> {
        let (saved, _) = store::load_or_default::<Saved>(&path);
        let this = Arc::new(Self {
            path,
            wanted: Mutex::new(Wanted {
                off: saved.off,
                plugins: plugins
                    .into_iter()
                    .map(|id| (id, Paint::default()))
                    .collect(),
                ..Wanted::default()
            }),
            changed: Condvar::new(),
            painter: Mutex::default(),
            status: Mutex::new(Status {
                off: saved.off,
                ..Status::default()
            }),
        });
        let worker = this.clone();
        thread::spawn(move || worker.work(&keyboard));
        this
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    pub fn is_off(&self) -> bool {
        lock(&self.wanted).off
    }

    /// Turns every light off, or back to what it would show.
    pub fn set_off(&self, off: bool) -> Result<()> {
        store::save(&self.path, &Saved { off })?;
        self.change(|wanted| wanted.off = off);
        lock(&self.status).off = off;
        Ok(())
    }

    /// The settings of the profile in use, and whether this app's window is in front.
    pub fn set_profile(&self, profile: Vec<Setting>, resting: bool) {
        self.change(|wanted| (wanted.profile, wanted.resting) = (profile, resting));
    }

    pub fn set_paint(&self, plugin: &str, paint: Paint) {
        self.change(|wanted| {
            if let Some((_, current)) = wanted.plugins.iter_mut().find(|(id, _)| id == plugin) {
                *current = paint;
            }
        });
    }

    /// Sets which plugins go first, by id.
    pub fn rank(&self, ids: &[String]) {
        let place = |id: &String| ids.iter().position(|other| other == id);
        self.change(|wanted| {
            wanted
                .plugins
                .sort_by_key(|(id, _)| place(id).unwrap_or(usize::MAX));
        });
    }

    /// Puts the keyboard's own lighting back for good, when the app quits.
    pub fn stop(&self, keyboard: &Connection) {
        self.change(|wanted| wanted.stopped = true);
        self.paint(keyboard);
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
        let scene = lock(&self.wanted).scene();
        let painted = keyboard
            .with(|via, info, opened| painter.paint(via, info, opened, &scene, Instant::now()))
            .ok()
            .flatten();
        let (strip, problem) = painted.unwrap_or_default();
        let (owner, frame) = scene.strip.clone().unzip();
        *lock(&self.status) = Status {
            off: scene.off,
            strip,
            owner,
            frame,
            keys: scene.keys,
            problem,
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
        let paint = |strip, keys| Paint { strip, keys };
        Wanted {
            profile: vec![Setting::new([3, 1], [9]), Setting::new([3, 3], [7])],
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
    fn the_order_of_plugins_can_change() {
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let path = std::env::temp_dir().join("rust-via-no-lights.json");
        let lights = Lights::start(path, Arc::default(), ids(&["usage", "music"]));
        for (plugin, color) in [("usage", [1; 3]), ("music", [2; 3])] {
            let paint = Paint {
                strip: colors(color),
                keys: None,
            };
            lights.set_paint(plugin, paint);
        }
        let owner = || lock(&lights.wanted).scene().strip.unwrap().0;
        assert_eq!(owner(), "usage");
        lights.rank(&ids(&["music", "usage"]));
        assert_eq!(owner(), "music");
        lights.stop(&Connection::default());
    }

    #[test]
    fn remembers_off() {
        let dir = std::env::temp_dir().join(format!("rust-via-lights-{}", std::process::id()));
        let start = || {
            Lights::start(
                dir.join("lights.json"),
                Arc::default(),
                vec!["music".into()],
            )
        };
        let lights = start();
        assert!(!lights.is_off());
        lights.set_off(true).unwrap();
        assert!(lights.status().off);
        lights.stop(&Connection::default());
        assert!(start().is_off());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
