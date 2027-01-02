//! Runs the plugins, each on its own thread, and remembers their settings.
//! Plugins the user puts in a folder come and go while the app runs.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::external::{self, Stamp};
use super::{Context, EXTERNAL_PLACE, Manifest, Plugin};
use crate::actions::Turn;
use crate::lighting::{Lights, Paint, StripState};
use crate::{lock, store};

/// How often a plugin that rests checks whether that changed.
const IDLE: Duration = Duration::from_millis(500);
/// How long to wait before trying a plugin again after it failed.
const RETRY: Duration = Duration::from_secs(5);
/// How often to look for plugins the user added, changed or removed.
const LOOK: Duration = Duration::from_secs(2);

/// A plugin as the UI sees it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub enabled: bool,
    /// The user has had it on; `None` if an older version left that open.
    pub begun: Option<bool>,
    pub settings: Value,
    pub readings: Value,
    pub problem: Option<String>,
    /// It has something to show now, whether it gets the lights or not.
    pub showing: bool,
    /// What it showed last needs a light bar.
    pub only_on_strip: bool,
}

/// What came of turning a plugin on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Beginning {
    /// It has never been on before.
    pub first: bool,
    /// It lights the keys from now on, as this keyboard has no light bar to draw on.
    pub lights_keys: bool,
}

/// How a plugin does. Known even while it hangs.
#[derive(Debug, Clone)]
pub struct Brief {
    pub manifest: Manifest,
    pub enabled: bool,
    pub problem: Option<String>,
    /// It has done something since it was turned on or rested, and so would know of a problem.
    pub at_work: bool,
}

impl Brief {
    pub fn fails(&self) -> bool {
        self.enabled && self.problem.is_some()
    }
}

/// Where the user puts plugins of their own, and what is wrong with those that
/// cannot be used.
#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub path: PathBuf,
    pub problems: Vec<String>,
    /// Why the settings of all plugins had to start afresh.
    pub notice: Option<String>,
}

/// What the settings file holds for one plugin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    enabled: bool,
    /// Whether the user has had it on. Older versions did not note it, so it is `None` for one
    /// that is off and was never set up: it may have been on at its defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    begun: Option<bool>,
    settings: Value,
    /// Where the user put it in the list; `None` until the order is changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<usize>,
}

impl Saved {
    /// A plugin nobody has touched yet.
    fn untouched() -> Self {
        Self {
            begun: Some(false),
            ..Self::default()
        }
    }
}

/// How a plugin did last. Nothing is known of one that is off or rests.
#[derive(Default)]
struct News {
    at_work: bool,
    problem: Option<String>,
}

struct Slot {
    manifest: Manifest,
    plugin: Mutex<Box<dyn Plugin>>,
    news: Mutex<News>,
    showing: AtomicBool,
    only_on_strip: AtomicBool,
    /// Why its saved settings are not in use, until new ones are.
    refused: Mutex<Option<String>>,
    /// Ends the thread's wait, so a change shows at once.
    wake: Sender<()>,
    /// Its place until the user changes the order.
    usual: (usize, String),
    /// What it was loaded from; `None` for built-in ones.
    stamp: Option<Stamp>,
    /// The user removed it, or changed its description: it was loaded anew then.
    gone: AtomicBool,
}

impl Slot {
    /// What the user should know.
    fn problem(&self) -> Option<String> {
        let refused = lock(&self.refused).clone();
        refused.or_else(|| lock(&self.news).problem.clone())
    }
}

type Ask = dyn Fn() -> Context + Send + Sync;

pub struct Host {
    path: PathBuf,
    folder: PathBuf,
    slots: Mutex<Vec<Arc<Slot>>>,
    /// Plugins in the folder that cannot be used, and why.
    broken: Mutex<Vec<(Stamp, String)>>,
    notice: Option<String>,
    /// By plugin id. Keeps entries of plugins that are not installed right now.
    saved: Mutex<BTreeMap<String, Saved>>,
    lights: Arc<Lights>,
    context: Box<Ask>,
}

impl Host {
    /// Starts the built-in plugins, most important first, and those in `folder`.
    /// `context` is asked for what is going on before each tick.
    pub fn start(
        plugins: Vec<Box<dyn Plugin>>,
        folder: PathBuf,
        path: PathBuf,
        lights: Arc<Lights>,
        context: impl Fn() -> Context + Send + Sync + 'static,
    ) -> Arc<Self> {
        let (mut saved, problem) = store::load_or_default::<BTreeMap<String, Saved>>(&path);
        for saved in saved.values_mut() {
            // Only what has been on could be set up.
            if saved.enabled || !saved.settings.is_null() {
                saved.begun.get_or_insert(true);
            }
        }
        let host = Arc::new(Self {
            path,
            folder,
            slots: Mutex::default(),
            broken: Mutex::default(),
            notice: problem.map(|problem| {
                format!(
                    "Every live light is off, because their settings could not be read: {problem}"
                )
            }),
            saved: Mutex::new(saved),
            lights,
            context: Box::new(context),
        });
        for (place, plugin) in plugins.into_iter().enumerate() {
            host.add(plugin, (place, String::new()), None);
        }
        // So the user finds where to put one.
        let _ = std::fs::create_dir_all(&host.folder);
        host.look();
        host.lights.rank(&host.order());
        let watcher = host.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(LOOK);
                watcher.look();
            }
        });
        host
    }

    /// Takes in a plugin with its saved settings, and starts its thread.
    fn add(
        self: &Arc<Self>,
        mut plugin: Box<dyn Plugin>,
        usual: (usize, String),
        stamp: Option<Stamp>,
    ) {
        let manifest = plugin.manifest();
        let settings = lock(&self.saved)
            .get(&manifest.id)
            .map(|s| s.settings.clone());
        let refused = settings
            .filter(|settings| !settings.is_null())
            .and_then(|settings| plugin.configure(settings).err())
            .map(|error| format!("{error:#}. The default settings are in use."));
        let (wake, woken) = mpsc::channel();
        let slot = Arc::new(Slot {
            manifest,
            plugin: Mutex::new(plugin),
            news: Mutex::default(),
            showing: AtomicBool::default(),
            only_on_strip: AtomicBool::default(),
            refused: Mutex::new(refused),
            wake,
            usual,
            stamp,
            gone: AtomicBool::new(false),
        });
        lock(&self.slots).push(slot.clone());
        let host = self.clone();
        thread::spawn(move || host.run(&slot, &woken));
    }

    /// Takes in plugins that are new in the folder, and lets go of those that left.
    fn look(self: &Arc<Self>) {
        let found = external::stamps(&self.folder);
        let mut changed = false;
        lock(&self.slots).retain(|slot| {
            let stays = slot
                .stamp
                .as_ref()
                .is_none_or(|stamp| found.contains(stamp));
            if !stays {
                changed = true;
                slot.gone.store(true, Ordering::Relaxed);
                let _ = slot.wake.send(());
            }
            stays
        });
        lock(&self.broken).retain(|(stamp, _)| found.contains(stamp));
        for stamp in found {
            let known = |slot: &Arc<Slot>| slot.stamp.as_ref() == Some(&stamp);
            let broken = lock(&self.broken).iter().any(|(other, _)| *other == stamp);
            if broken || lock(&self.slots).iter().any(known) {
                continue;
            }
            match self.load(&stamp) {
                Ok(plugin) => {
                    let name = plugin.manifest().name;
                    self.add(plugin, (EXTERNAL_PLACE, name), Some(stamp));
                    changed = true;
                }
                Err(error) => {
                    let problem = format!("{}: {error:#}", stamp.folder.display());
                    lock(&self.broken).push((stamp, problem));
                }
            }
        }
        if changed {
            self.lights.rank(&self.order());
        }
    }

    fn load(&self, stamp: &Stamp) -> Result<Box<dyn Plugin>> {
        let plugin = external::load(&stamp.folder)?;
        let id = plugin.manifest().id;
        ensure!(
            self.slot(&id).is_err(),
            "its id \"{id}\" belongs to another plugin"
        );
        Ok(plugin)
    }

    pub fn folder(&self) -> Folder {
        let broken = lock(&self.broken);
        Folder {
            path: self.folder.clone(),
            problems: broken.iter().map(|(_, problem)| problem.clone()).collect(),
            notice: self.notice.clone(),
        }
    }

    /// Every plugin, the most important first.
    pub fn status(&self) -> Vec<Status> {
        self.ordered()
            .into_iter()
            .map(|slot| {
                let plugin = lock(&slot.plugin);
                Status {
                    manifest: slot.manifest.clone(),
                    enabled: self.is_on(&slot.manifest.id),
                    begun: self.begun(&slot.manifest.id),
                    settings: plugin.settings(),
                    readings: plugin.readings(),
                    problem: slot.problem(),
                    showing: slot.showing.load(Ordering::Relaxed),
                    only_on_strip: slot.only_on_strip.load(Ordering::Relaxed),
                }
            })
            .collect()
    }

    /// The same without asking the plugins themselves, one of which may hang.
    pub fn briefs(&self) -> Vec<Brief> {
        let slots = self.ordered().into_iter();
        let brief = |slot: Arc<Slot>| {
            let refused = lock(&slot.refused).clone();
            let news = lock(&slot.news);
            Brief {
                manifest: slot.manifest.clone(),
                enabled: self.is_on(&slot.manifest.id),
                problem: refused.or_else(|| news.problem.clone()),
                at_work: news.at_work,
            }
        };
        slots.map(brief).collect()
    }

    /// Checks, applies and saves edited settings.
    pub fn configure(&self, id: &str, settings: Value) -> Result<()> {
        let slot = self.slot(id)?;
        let settings = {
            let mut plugin = lock(&slot.plugin);
            plugin.configure(settings)?;
            plugin.settings()
        };
        *lock(&slot.refused) = None;
        self.save(&slot, |saved| saved.settings = settings)
    }

    pub fn settings(&self, id: &str) -> Result<Value> {
        let slot = self.slot(id)?;
        let settings = lock(&slot.plugin).settings();
        Ok(settings)
    }

    /// Puts a plugin back as it was, on or off, with the settings it has. `begun` says whether
    /// the user has had it on, where that is known: then they have chosen those settings.
    pub fn enable(&self, id: &str, enabled: bool, begun: Option<bool>) -> Result<()> {
        self.save(&*self.slot(id)?, |saved| {
            saved.enabled = enabled;
            if begun == Some(true) {
                saved.begun = begun;
            }
        })
    }

    /// Turns a plugin on or off for the user. One that is on for the first time ever shows
    /// something, even without a light bar to draw on.
    pub fn turn(&self, id: &str, turn: Turn) -> Result<Beginning> {
        let no_bar = self.lights.status().strip == StripState::Unsupported;
        self.turn_with(id, turn, no_bar)
    }

    fn turn_with(&self, id: &str, turn: Turn, no_bar: bool) -> Result<Beginning> {
        let slot = self.slot(id)?;
        let known = lock(&self.saved).get(id).cloned().unwrap_or_default();
        let enabled = turn.after(known.enabled);
        let first = enabled && !known.enabled && known.begun != Some(true);
        let lit = match first && no_bar {
            true => light_keys(&mut **lock(&slot.plugin))?,
            false => None,
        };
        let lights_keys = lit.is_some();
        self.save(&slot, |saved| {
            saved.enabled = enabled;
            if let Some(settings) = lit {
                saved.settings = settings;
            }
        })?;
        Ok(Beginning { first, lights_keys })
    }

    /// Changes which plugins go first when several want the same lights. Those
    /// left out keep their order, after the others.
    pub fn reorder(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            self.slot(id)?;
        }
        let mut order = ids.to_vec();
        order.extend(self.order().into_iter().filter(|id| !ids.contains(id)));
        {
            let mut saved = lock(&self.saved);
            let mut next = saved.clone();
            for (place, id) in order.iter().enumerate() {
                let entry = next.entry(id.clone()).or_insert_with(Saved::untouched);
                entry.place = Some(place);
            }
            store::save(&self.path, &next)?;
            *saved = next;
        }
        self.lights.rank(&order);
        Ok(())
    }

    fn order(&self) -> Vec<String> {
        let slots = self.ordered().into_iter();
        slots.map(|slot| slot.manifest.id.clone()).collect()
    }

    fn ordered(&self) -> Vec<Arc<Slot>> {
        let mut slots = lock(&self.slots).clone();
        slots.sort_by(|a, b| a.usual.cmp(&b.usual));
        let saved = lock(&self.saved);
        let mut slots: Vec<(usize, Arc<Slot>)> = slots.into_iter().enumerate().collect();
        // A plugin that is new since the order was changed keeps its usual place.
        slots.sort_by_key(|(usual, slot)| {
            let saved = saved.get(&slot.manifest.id);
            saved.and_then(|saved| saved.place).unwrap_or(*usual)
        });
        slots.into_iter().map(|(_, slot)| slot).collect()
    }

    fn slot(&self, id: &str) -> Result<Arc<Slot>> {
        let slots = lock(&self.slots);
        let slot = slots.iter().find(|slot| slot.manifest.id == id);
        slot.cloned()
            .ok_or_else(|| anyhow!("there is no plugin \"{id}\""))
    }

    pub fn is_on(&self, id: &str) -> bool {
        lock(&self.saved).get(id).is_some_and(|saved| saved.enabled)
    }

    /// Whether the user has had it on, if that is known.
    pub fn begun(&self, id: &str) -> Option<bool> {
        let saved = lock(&self.saved);
        saved.get(id).map_or(Some(false), |saved| saved.begun)
    }

    fn save(&self, slot: &Slot, change: impl FnOnce(&mut Saved)) -> Result<()> {
        let mut saved = lock(&self.saved);
        let mut next = saved.clone();
        let id = slot.manifest.id.clone();
        let entry = next.entry(id).or_insert_with(Saved::untouched);
        change(entry);
        if entry.enabled {
            entry.begun = Some(true);
        }
        store::save(&self.path, &next)?;
        *saved = next;
        let _ = slot.wake.send(());
        Ok(())
    }

    /// One plugin's thread, for as long as the plugin is there.
    fn run(&self, slot: &Slot, woken: &Receiver<()>) {
        let id = &slot.manifest.id;
        let rests_in_the_dark = lock(&slot.plugin).rests_in_the_dark();
        let mut resting = false;
        while !slot.gone.load(Ordering::Relaxed) {
            let on = self.is_on(id);
            let context = on.then(|| (self.context)());
            let awake = |now: &Context| !now.paused && !(now.dark && rests_in_the_dark);
            let next = if let Some(context) = context.filter(awake) {
                resting = false;
                let result = lock(&slot.plugin).tick(&context);
                let (paint, next, problem) = match result {
                    Ok(tick) => (tick.paint, tick.next, tick.problem),
                    Err(error) => (Paint::default(), RETRY, Some(format!("{error:#}"))),
                };
                let at_work = true;
                *lock(&slot.news) = News { at_work, problem };
                slot.showing.store(!paint.is_empty(), Ordering::Relaxed);
                if !paint.is_empty() {
                    (slot.only_on_strip).store(paint.only_on_strip(), Ordering::Relaxed);
                }
                self.lights.set_paint(id, paint);
                next
            } else {
                if !resting {
                    lock(&slot.plugin).rest();
                    *lock(&slot.news) = News::default();
                    slot.only_on_strip.store(false, Ordering::Relaxed);
                    slot.showing.store(false, Ordering::Relaxed);
                    self.lights.set_paint(id, Paint::default());
                    resting = true;
                }
                IDLE
            };
            // Whoever turns it on wakes it, so there is nothing to look for until then.
            let woke = match on {
                true => woken.recv_timeout(next).is_ok(),
                false => woken.recv().is_ok(),
            };
            if woke {
                // Several changes at once need one look only.
                while woken.try_recv().is_ok() {}
            }
        }
        // Also ends the program of an external plugin.
        lock(&slot.plugin).rest();
    }
}

/// Has a plugin light the keys if it can and does not. Returns its settings then.
fn light_keys(plugin: &mut dyn Plugin) -> Result<Option<Value>> {
    let mut settings = plugin.settings();
    match settings.get_mut("keys") {
        Some(keys) if *keys == Value::Bool(false) => *keys = true.into(),
        _ => return Ok(None),
    }
    plugin.configure(settings)?;
    Ok(Some(plugin.settings()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Connection;
    use crate::plugins::Tick;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    /// Counts its calls, and fails while its setting says so.
    #[derive(Default)]
    struct Probe {
        id: &'static str,
        fail: bool,
        /// Its setting to light the keys, if it has one.
        keys: Option<bool>,
        rests: Arc<AtomicUsize>,
        ticks: Arc<AtomicUsize>,
        rests_in_the_dark: bool,
    }

    impl Plugin for Probe {
        fn manifest(&self) -> Manifest {
            Manifest {
                id: self.id.into(),
                name: "Probe".into(),
                description: String::new(),
                ..Manifest::default()
            }
        }
        fn settings(&self) -> Value {
            match self.keys {
                Some(keys) => json!({ "fail": self.fail, "keys": keys }),
                None => json!({ "fail": self.fail }),
            }
        }
        fn configure(&mut self, settings: Value) -> Result<()> {
            self.keys = settings.get("keys").and_then(Value::as_bool);
            self.fail = settings["fail"]
                .as_bool()
                .ok_or_else(|| anyhow!("fail must be true or false"))?;
            Ok(())
        }
        fn tick(&mut self, _: &Context) -> Result<Tick> {
            self.ticks.fetch_add(1, Ordering::Relaxed);
            if self.fail {
                return Err(anyhow!("out of ink"));
            }
            let paint = Paint {
                keys: Some([1, 2, 3]),
                ..Paint::default()
            };
            Ok(Tick::new(paint, Duration::from_millis(5)))
        }
        fn rest(&mut self) {
            self.rests.fetch_add(1, Ordering::Relaxed);
        }
        fn rests_in_the_dark(&self) -> bool {
            self.rests_in_the_dark
        }
    }

    fn eventually(what: &str, check: impl Fn() -> bool) {
        let start = Instant::now();
        while !check() {
            assert!(start.elapsed() < Duration::from_secs(5), "never: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn says_why_saved_settings_are_not_in_use() {
        let dir = std::env::temp_dir().join(format!("rust-via-refused-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lights = Lights::start(dir.join("lights.json"), Arc::default());
        let start = |saved: &str| {
            std::fs::write(dir.join("plugins.json"), saved).unwrap();
            let probe = Probe {
                id: "probe",
                ..Probe::default()
            };
            Host::start(
                vec![Box::new(probe)],
                dir.join("plugins"),
                dir.join("plugins.json"),
                lights.clone(),
                Context::default,
            )
        };
        let host = start(r#"{ "probe": { "enabled": true, "settings": { "fail": 7 } } }"#);
        eventually("runs with the usual ones", || {
            lights.status().keys == Some([1, 2, 3])
        });
        let problem = || host.status()[0].problem.clone();
        let refused = "fail must be true or false. The default settings are in use.";
        assert_eq!(problem().as_deref(), Some(refused));
        host.configure("probe", json!({ "fail": false })).unwrap();
        assert_eq!(problem(), None);
        assert_eq!(host.folder().notice, None);

        let host = start("not json");
        assert!(!host.status()[0].enabled);
        let notice = host.folder().notice.unwrap();
        assert!(notice.starts_with("Every live light is off"), "{notice}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn runs_reports_and_remembers_plugins() {
        let dir = std::env::temp_dir().join(format!("rust-via-host-{}", std::process::id()));
        let lights = Lights::start(dir.join("lights.json"), Arc::default());
        let rests = Arc::new(AtomicUsize::new(0));
        let start = |fail| {
            let probe = Probe {
                id: "probe",
                fail,
                rests: rests.clone(),
                ..Probe::default()
            };
            Host::start(
                vec![Box::new(probe)],
                dir.join("plugins"),
                dir.join("plugins.json"),
                lights.clone(),
                Context::default,
            )
        };
        let host = start(false);
        let keys = || lights.status().keys;
        assert!(!host.status()[0].enabled, "off until asked for");

        host.enable("probe", true, None).unwrap();
        eventually("shows its colour", || keys() == Some([1, 2, 3]));
        eventually("says that it shows", || host.status()[0].showing);
        assert!(host.configure("probe", json!({})).is_err());
        host.configure("probe", json!({ "fail": true })).unwrap();
        eventually("shows its problem", || {
            host.status()[0].problem.as_deref() == Some("out of ink")
        });
        eventually("frees the lights", || keys().is_none());

        // Known even while the plugin is busy, or hangs.
        let slot = host.slot("probe").unwrap();
        let busy = lock(&slot.plugin);
        let (tell, told) = mpsc::channel();
        let asked = host.clone();
        thread::spawn(move || tell.send(asked.briefs()));
        let briefs = told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(briefs[0].fails() && briefs[0].at_work);
        drop(busy);

        let before = rests.load(Ordering::Relaxed);
        host.turn("probe", Turn::Flip).unwrap();
        eventually("rests", || rests.load(Ordering::Relaxed) > before);
        eventually("shows nothing", || !host.status()[0].showing);
        assert!(host.enable("nope", true, None).is_err());

        let again = start(false).status().remove(0);
        assert!(!again.enabled);
        assert_eq!(again.settings, json!({ "fail": true }));
        lights.stop(&Connection::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_plugin_that_is_off_sleeps_until_it_is_turned_on() {
        let dir = std::env::temp_dir().join(format!("rust-via-asleep-{}", std::process::id()));
        let probe = Probe {
            id: "probe",
            ..Probe::default()
        };
        let (ticks, rests) = (probe.ticks.clone(), probe.rests.clone());
        let looks = Arc::new(AtomicUsize::new(0));
        let looked = looks.clone();
        let host = Host::start(
            vec![Box::new(probe)],
            dir.join("plugins"),
            dir.join("plugins.json"),
            Lights::start(dir.join("lights.json"), Arc::default()),
            move || {
                looked.fetch_add(1, Ordering::Relaxed);
                Context::default()
            },
        );
        let count = |times: &AtomicUsize| times.load(Ordering::Relaxed);
        for round in 1..=2 {
            eventually("rests", || count(&rests) == round);
            let before = count(&looks);
            thread::sleep(IDLE + Duration::from_millis(100));
            assert_eq!(count(&looks), before, "round {round}");
            let worked = count(&ticks);
            host.enable("probe", true, None).unwrap();
            eventually("works", || count(&ticks) > worked);
            host.enable("probe", false, None).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lights_the_keys_the_first_time_ever_where_there_is_no_bar() {
        let dir = std::env::temp_dir().join(format!("rust-via-first-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let begin = || {
            let ids = [
                "new", "bar", "none", "old", "tried", "back", "no", "yes", "open",
            ];
            let plugins = ids.map(|id| {
                let keys = (id != "none").then_some(false);
                Box::new(Probe {
                    id,
                    keys,
                    ..Probe::default()
                }) as Box<dyn Plugin>
            });
            Host::start(
                plugins.into(),
                dir.join("plugins"),
                dir.join("plugins.json"),
                Lights::start(dir.join("lights.json"), Arc::default()),
                Context::default,
            )
        };
        // As older versions left them: one is on, and one was set up and turned off again.
        let before = r#"{
            "old": { "enabled": true, "settings": null },
            "tried": { "enabled": false, "settings": { "fail": false, "keys": false } },
            "new": { "enabled": false, "settings": null, "place": 0 }
        }"#;
        std::fs::write(dir.join("plugins.json"), before).unwrap();
        let host = begin();
        let on = |id: &str, no_bar| host.turn_with(id, Turn::On, no_bar).unwrap();
        let off = |id: &str| host.turn_with(id, Turn::Off, true).unwrap();
        let keys = |host: &Host, id: &str| host.settings(id).unwrap()["keys"].clone();
        let said = |first, lights_keys| Beginning { first, lights_keys };

        assert_eq!(on("new", true), said(true, true));
        assert_eq!(keys(&host, "new"), true);
        // The user chose otherwise, and that is all that counts from then on.
        host.configure("new", json!({ "fail": false, "keys": false }))
            .unwrap();
        off("new");
        assert_eq!(on("new", true), said(false, false));
        assert_eq!(keys(&host, "new"), false);

        assert_eq!(on("bar", false), said(true, false), "the bar shows it");
        off("bar");
        assert_eq!(on("bar", true), said(false, false));
        assert_eq!(
            on("none", true),
            said(true, false),
            "it has no such setting"
        );
        for id in ["old", "tried"] {
            off(id);
            assert_eq!(on(id, true), said(false, false), "{id}");
            assert_eq!(keys(&host, id), false);
        }
        // A backup puts back what it holds, and nothing else.
        host.enable("back", true, None).unwrap();
        assert_eq!(keys(&host, "back"), false);
        assert!(host.is_on("back"));
        // One that is off in it, and whose user had it on, and the keys not lit.
        for (id, begun) in [("no", Some(true)), ("yes", Some(false)), ("open", None)] {
            let settings = json!({ "fail": false, "keys": false });
            host.configure(id, settings).unwrap();
            host.enable(id, false, begun).unwrap();
            let told = host.status().into_iter().find(|s| s.manifest.id == id);
            assert_eq!(told.unwrap().begun, Some(begun == Some(true)), "{id}");
            let new = begun != Some(true);
            assert_eq!(on(id, true), said(new, new), "{id}");
            assert_eq!(keys(&host, id), new);
        }

        let again = begin();
        assert_eq!(keys(&again, "new"), false);
        let once_more = again.turn_with("new", Turn::Flip, true).unwrap();
        assert_eq!(once_more, said(false, false), "off");
        let once_more = again.turn_with("new", Turn::Flip, true).unwrap();
        assert_eq!(once_more, said(false, false), "and on");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_plugins_that_count_go_on_in_the_dark() {
        let dir = std::env::temp_dir().join(format!("rust-via-dark-{}", std::process::id()));
        let lights = Lights::start(dir.join("lights.json"), Arc::default());
        let [rests, counts] = [true, false].map(|rests_in_the_dark| Probe {
            id: if rests_in_the_dark { "rests" } else { "counts" },
            rests_in_the_dark,
            ..Probe::default()
        });
        let (ticks, let_go) = (rests.ticks.clone(), rests.rests.clone());
        let (counting, lost) = (counts.ticks.clone(), counts.rests.clone());
        let dark = Arc::new(AtomicBool::new(false));
        let now = dark.clone();
        let host = Host::start(
            vec![Box::new(rests), Box::new(counts)],
            dir.join("plugins"),
            dir.join("plugins.json"),
            lights.clone(),
            move || Context {
                dark: now.load(Ordering::Relaxed),
                ..Context::default()
            },
        );
        for id in ["rests", "counts"] {
            host.enable(id, true, None).unwrap();
        }
        let count = |ticks: &AtomicUsize| ticks.load(Ordering::Relaxed);
        eventually("both work", || count(&ticks) > 0 && count(&counting) > 0);
        let at_work = || host.briefs().iter().map(|b| b.at_work).collect::<Vec<_>>();
        eventually("say how they do", || at_work() == [true, true]);

        let before = count(&let_go);
        dark.store(true, Ordering::Relaxed);
        eventually("rests", || count(&let_go) > before);
        eventually("says nothing", || at_work() == [false, true]);
        let (still, lost_before) = (count(&ticks), count(&lost));
        let goal = count(&counting) + 5;
        eventually("goes on counting", || count(&counting) > goal);
        assert_eq!(count(&ticks), still);
        assert_eq!(count(&lost), lost_before, "keeps what it has counted");

        dark.store(false, Ordering::Relaxed);
        eventually("is back", || count(&ticks) > still);
        lights.stop(&Connection::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remembers_the_order_the_user_chose() {
        let dir = std::env::temp_dir().join(format!("rust-via-order-{}", std::process::id()));
        let start = || {
            let plugins = ["a", "b", "c"].map(|id| {
                Box::new(Probe {
                    id,
                    ..Probe::default()
                }) as Box<dyn Plugin>
            });
            let lights = Lights::start(dir.join("lights.json"), Arc::default());
            Host::start(
                plugins.into(),
                dir.join("plugins"),
                dir.join("plugins.json"),
                lights,
                Context::default,
            )
        };
        let host = start();
        assert_eq!(host.order(), ["a", "b", "c"]);
        host.enable("b", true, None).unwrap();
        host.reorder(&["c".into()]).unwrap();
        assert_eq!(host.order(), ["c", "a", "b"]);
        assert!(host.reorder(&["nope".into()]).is_err());

        let again = start();
        assert_eq!(again.order(), ["c", "a", "b"]);
        assert!(again.status()[2].enabled, "the order is all that changed");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plugins_in_the_folder_come_and_go() {
        let dir = std::env::temp_dir().join(format!("rust-via-live-{}", std::process::id()));
        let probe = |id| {
            Box::new(Probe {
                id,
                ..Probe::default()
            }) as Box<dyn Plugin>
        };
        let host = Host::start(
            vec![probe("a"), probe("b")],
            dir.join("plugins"),
            dir.join("plugins.json"),
            Lights::start(dir.join("lights.json"), Arc::default()),
            Context::default,
        );
        let put = |folder: &str, text: &str| {
            let folder = dir.join("plugins").join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("plugin.json"), text).unwrap();
            host.look();
        };
        put(
            "mine",
            r#"{ "id": "mine", "name": "Mine", "command": ["x"] }"#,
        );
        assert_eq!(host.order(), ["a", "b", "mine"]);
        host.reorder(&["mine".into()]).unwrap();

        put("copy", r#"{ "id": "a", "name": "Copy", "command": ["x"] }"#);
        assert_eq!(host.order().len(), 3);
        let problems = host.folder().problems;
        assert_eq!(problems.len(), 1);
        assert!(problems[0].ends_with("its id \"a\" belongs to another plugin"));

        // Changed while the app runs. Its clock may be too coarse to notice at once.
        std::thread::sleep(Duration::from_millis(30));
        put(
            "mine",
            r#"{ "id": "mine", "name": "Ours", "command": ["x"] }"#,
        );
        assert_eq!(
            host.status()[0].manifest.name,
            "Ours",
            "and it kept its place"
        );

        std::fs::remove_dir_all(dir.join("plugins")).unwrap();
        host.look();
        assert_eq!(host.order(), ["a", "b"]);
        assert!(host.folder().problems.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
