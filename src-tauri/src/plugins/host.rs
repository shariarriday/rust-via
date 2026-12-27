//! Runs the plugins, each on its own thread, and remembers their settings.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Context, Manifest, Plugin};
use crate::lighting::{Lights, Paint};
use crate::{lock, store};

/// How often a plugin that is off or paused checks whether that changed.
const IDLE: Duration = Duration::from_millis(500);
/// How long to wait before trying a plugin again after it failed.
const RETRY: Duration = Duration::from_secs(5);

/// A plugin as the UI sees it.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub enabled: bool,
    pub settings: Value,
    pub readings: Value,
    pub problem: Option<String>,
}

/// What the settings file holds for one plugin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    enabled: bool,
    settings: Value,
    /// Where the user put it in the list; `None` until the order is changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<usize>,
}

struct Slot {
    manifest: Manifest,
    plugin: Mutex<Box<dyn Plugin>>,
    problem: Mutex<Option<String>>,
    /// Ends the thread's wait, so a change shows at once.
    wake: Sender<()>,
}

pub struct Host {
    path: PathBuf,
    slots: Vec<Slot>,
    /// By plugin id. Keeps entries of plugins that are not installed right now.
    saved: Mutex<BTreeMap<String, Saved>>,
    lights: Arc<Lights>,
}

impl Host {
    /// Starts every plugin. `context` is asked for what is going on before each tick.
    pub fn start(
        plugins: Vec<Box<dyn Plugin>>,
        path: PathBuf,
        lights: Arc<Lights>,
        context: impl Fn() -> Context + Send + Sync + 'static,
    ) -> Arc<Self> {
        let (saved, file_problem) = store::load_or_default::<BTreeMap<String, Saved>>(&path);
        let mut wakes = Vec::new();
        let slots = plugins
            .into_iter()
            .map(|mut plugin| {
                let manifest = plugin.manifest();
                let mut problem = file_problem.clone();
                if let Some(saved) = saved.get(&manifest.id).filter(|s| !s.settings.is_null())
                    && let Err(error) = plugin.configure(saved.settings.clone())
                {
                    problem = Some(format!("{error:#}. The default settings are in use."));
                }
                let (wake, woken) = mpsc::channel();
                wakes.push(woken);
                Slot {
                    manifest,
                    plugin: Mutex::new(plugin),
                    problem: Mutex::new(problem),
                    wake,
                }
            })
            .collect();
        let host = Arc::new(Self {
            path,
            slots,
            saved: Mutex::new(saved),
            lights,
        });
        host.lights.rank(&host.order());
        let context = Arc::new(context);
        for (index, woken) in wakes.into_iter().enumerate() {
            let (host, context) = (host.clone(), context.clone());
            thread::spawn(move || host.run(index, &woken, &*context));
        }
        host
    }

    /// Every plugin, the most important first.
    pub fn status(&self) -> Vec<Status> {
        self.ordered()
            .into_iter()
            .map(|slot| {
                let plugin = lock(&slot.plugin);
                Status {
                    manifest: slot.manifest.clone(),
                    enabled: self.enabled(&slot.manifest.id),
                    settings: plugin.settings(),
                    readings: plugin.readings(),
                    problem: lock(&slot.problem).clone(),
                }
            })
            .collect()
    }

    /// Checks, applies and saves edited settings.
    pub fn configure(&self, id: &str, settings: Value) -> Result<()> {
        let slot = self.slot(id)?;
        let settings = {
            let mut plugin = lock(&slot.plugin);
            plugin.configure(settings)?;
            plugin.settings()
        };
        self.save(slot, |saved| saved.settings = settings)
    }

    pub fn enable(&self, id: &str, enabled: bool) -> Result<()> {
        self.save(self.slot(id)?, |saved| saved.enabled = enabled)
    }

    pub fn toggle(&self, id: &str) -> Result<()> {
        self.save(self.slot(id)?, |saved| saved.enabled = !saved.enabled)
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
                next.entry(id.clone()).or_default().place = Some(place);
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

    fn ordered(&self) -> Vec<&Slot> {
        let saved = lock(&self.saved);
        let mut slots: Vec<(usize, &Slot)> = self.slots.iter().enumerate().collect();
        // A plugin that is new since the order was changed keeps its usual place.
        slots.sort_by_key(|(usual, slot)| {
            let saved = saved.get(&slot.manifest.id);
            saved.and_then(|saved| saved.place).unwrap_or(*usual)
        });
        slots.into_iter().map(|(_, slot)| slot).collect()
    }

    fn slot(&self, id: &str) -> Result<&Slot> {
        self.slots
            .iter()
            .find(|slot| slot.manifest.id == id)
            .ok_or_else(|| anyhow!("there is no plugin \"{id}\""))
    }

    fn enabled(&self, id: &str) -> bool {
        lock(&self.saved).get(id).is_some_and(|saved| saved.enabled)
    }

    fn save(&self, slot: &Slot, change: impl FnOnce(&mut Saved)) -> Result<()> {
        let mut saved = lock(&self.saved);
        let mut next = saved.clone();
        change(next.entry(slot.manifest.id.clone()).or_default());
        store::save(&self.path, &next)?;
        *saved = next;
        let _ = slot.wake.send(());
        Ok(())
    }

    /// One plugin's thread.
    fn run(&self, index: usize, woken: &Receiver<()>, context: &dyn Fn() -> Context) {
        let slot = &self.slots[index];
        let id = &slot.manifest.id;
        let mut resting = false;
        loop {
            let context = context();
            let next = if self.enabled(id) && !context.paused {
                resting = false;
                let result = lock(&slot.plugin).tick(&context);
                let (paint, next, problem) = match result {
                    Ok(tick) => (tick.paint, tick.next, tick.problem),
                    Err(error) => (Paint::default(), RETRY, Some(format!("{error:#}"))),
                };
                *lock(&slot.problem) = problem;
                self.lights.set_paint(id, paint);
                next
            } else {
                if !resting {
                    lock(&slot.plugin).rest();
                    self.lights.set_paint(id, Paint::default());
                    resting = true;
                }
                IDLE
            };
            if woken.recv_timeout(next).is_ok() {
                // Several changes at once need one look only.
                while woken.try_recv().is_ok() {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Connection;
    use crate::plugins::Tick;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    /// Counts its calls, and fails while its setting says so.
    struct Probe {
        id: &'static str,
        fail: bool,
        rests: Arc<AtomicUsize>,
    }

    impl Plugin for Probe {
        fn manifest(&self) -> Manifest {
            Manifest {
                id: self.id.into(),
                name: "Probe".into(),
                description: String::new(),
                program: None,
            }
        }
        fn settings(&self) -> Value {
            json!({ "fail": self.fail })
        }
        fn configure(&mut self, settings: Value) -> Result<()> {
            self.fail = settings["fail"]
                .as_bool()
                .ok_or_else(|| anyhow!("fail must be true or false"))?;
            Ok(())
        }
        fn tick(&mut self, _: &Context) -> Result<Tick> {
            if self.fail {
                return Err(anyhow!("out of ink"));
            }
            let paint = Paint {
                keys: Some([1, 2, 3]),
                strip: None,
            };
            Ok(Tick::new(paint, Duration::from_millis(5)))
        }
        fn rest(&mut self) {
            self.rests.fetch_add(1, Ordering::Relaxed);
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
    fn runs_reports_and_remembers_plugins() {
        let dir = std::env::temp_dir().join(format!("rust-via-host-{}", std::process::id()));
        let lights = Lights::start(
            dir.join("lights.json"),
            Arc::default(),
            vec!["probe".into()],
        );
        let rests = Arc::new(AtomicUsize::new(0));
        let start = |fail| {
            let probe = Probe {
                id: "probe",
                fail,
                rests: rests.clone(),
            };
            Host::start(
                vec![Box::new(probe)],
                dir.join("plugins.json"),
                lights.clone(),
                Context::default,
            )
        };
        let host = start(false);
        let keys = || lights.status().keys;
        assert!(!host.status()[0].enabled, "off until asked for");

        host.enable("probe", true).unwrap();
        eventually("shows its colour", || keys() == Some([1, 2, 3]));

        assert!(host.configure("probe", json!({})).is_err());
        host.configure("probe", json!({ "fail": true })).unwrap();
        eventually("shows its problem", || {
            host.status()[0].problem.as_deref() == Some("out of ink")
        });
        eventually("frees the lights", || keys().is_none());

        let before = rests.load(Ordering::Relaxed);
        host.toggle("probe").unwrap();
        eventually("rests", || rests.load(Ordering::Relaxed) > before);
        assert!(host.enable("nope", true).is_err());

        let again = start(false).status().remove(0);
        assert!(!again.enabled);
        assert_eq!(again.settings, json!({ "fail": true }));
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
                    fail: false,
                    rests: Arc::default(),
                }) as Box<dyn Plugin>
            });
            let lights = Lights::start(dir.join("lights.json"), Arc::default(), vec![]);
            Host::start(
                plugins.into(),
                dir.join("plugins.json"),
                lights,
                Context::default,
            )
        };
        let host = start();
        assert_eq!(host.order(), ["a", "b", "c"]);
        host.enable("b", true).unwrap();
        host.reorder(&["c".into()]).unwrap();
        assert_eq!(host.order(), ["c", "a", "b"]);
        assert!(host.reorder(&["nope".into()]).is_err());

        let again = start();
        assert_eq!(again.order(), ["c", "a", "b"]);
        assert!(again.status()[2].enabled, "the order is all that changed");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
