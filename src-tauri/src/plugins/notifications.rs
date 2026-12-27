//! Notifications: the lights flash when a program wants attention, in a colour of
//! its own, and stay on until its window comes to the front. Only which program it
//! is gets looked at, never what it says.

use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Context, Effect, Settings, Tick, flash};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Paint};
use crate::platform::Alerts;
use crate::profiles::app_id;

const LOOK: Duration = Duration::from_millis(200);
/// While the lights flash.
const FLASHING: Duration = Duration::from_millis(50);
/// Programs keep asking while their button blinks: that is one notification.
const SAME: Duration = Duration::from_secs(10);
/// Nobody comes back to one this old.
const LONGEST: Duration = Duration::from_secs(12 * 60 * 60);
const RECENT: usize = 8;
/// As many colours as the light bar blends.
const MOST: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppColor {
    /// The program, such as `Discord.exe`.
    pub app: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub apps: Vec<AppColor>,
    /// Also show programs that are not in the list, in this colour.
    pub others: bool,
    pub color: String,
    pub flashes: u8,
    /// Keep the light on until the program comes to the front.
    pub stay: bool,
    pub keys: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            apps: Vec::new(),
            others: true,
            color: "#7c4dff".into(),
            flashes: 3,
            stay: true,
            keys: true,
        }
    }
}

impl Settings for NotificationSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            (1..=20).contains(&self.flashes),
            "a notification can flash 1 to 20 times"
        );
        ensure!(
            self.apps.iter().all(|a| !a.app.trim().is_empty()),
            "a program in the list has no name"
        );
        color::check(self.apps.iter().map(|a| &a.color).chain([&self.color]))
    }
}

impl NotificationSettings {
    /// The colour a program flashes in, if it does.
    fn color_of(&self, app: &str) -> Option<Rgb> {
        let own = self.apps.iter().find(|a| same(&a.app, app));
        let color = own.map(|a| &a.color);
        color::parse_hex(color.or(self.others.then_some(&self.color))?)
    }
}

/// Desktops call the same program `Discord`, `discord.exe` or `com.discordapp.Discord`.
fn same(a: &str, b: &str) -> bool {
    let plain = |name: &str| -> String {
        let id = app_id(name);
        id.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

#[derive(Debug)]
struct Waiting {
    app: String,
    /// When it began to flash, and when it last asked.
    since: Instant,
    asked: Instant,
}

#[derive(Default)]
pub struct Notifications {
    alerts: Option<Alerts>,
    /// The newest last.
    waiting: Vec<Waiting>,
    /// Programs that wanted attention lately, the newest first.
    recent: Vec<String>,
}

impl Effect for Notifications {
    type Settings = NotificationSettings;
    const ID: &'static str = "notifications";
    const NAME: &'static str = "Notifications";
    const DESCRIPTION: &'static str =
        "The lights flash when a program wants your attention, until you look at it.";

    fn tick(&mut self, settings: &NotificationSettings, context: &Context) -> Result<Tick> {
        let alerts = match &mut self.alerts {
            Some(alerts) => alerts,
            none => none.insert(Alerts::open()?),
        };
        let (new, now) = (alerts.take(), Instant::now());
        for app in new {
            self.ask(app, now);
        }
        self.look_at(context.app.as_deref());
        Ok(self.draw(settings, now))
    }

    fn readings(&self) -> Value {
        let waiting: Vec<&str> = self.waiting.iter().map(|w| w.app.as_str()).collect();
        json!({ "recent": self.recent, "waiting": waiting })
    }
}

impl Notifications {
    fn ask(&mut self, app: String, now: Instant) {
        self.recent.retain(|seen| *seen != app);
        self.recent.insert(0, app.clone());
        self.recent.truncate(RECENT);
        let known = self.waiting.iter().position(|w| w.app == app);
        let mut waiting = match known {
            Some(at) => self.waiting.remove(at),
            None => Waiting {
                app,
                since: now,
                asked: now,
            },
        };
        if now.saturating_duration_since(waiting.asked) > SAME {
            waiting.since = now;
        }
        waiting.asked = now;
        self.waiting.push(waiting);
    }

    /// The user looks at a program: it need not ask any longer.
    fn look_at(&mut self, app: Option<&str>) {
        if let Some(app) = app {
            self.waiting.retain(|w| !same(&w.app, app));
        }
    }

    fn draw(&mut self, settings: &NotificationSettings, now: Instant) -> Tick {
        let age = |w: &Waiting| now.saturating_duration_since(w.since);
        let flashing = |w: &Waiting| flash(age(w), settings.flashes);
        self.waiting.retain(|w| {
            let on = flashing(w).is_some() || (settings.stay && age(w) < LONGEST);
            on && settings.color_of(&w.app).is_some()
        });
        let newest = self.waiting.iter().rev();
        let colors: Vec<Rgb> = newest.filter_map(|w| settings.color_of(&w.app)).collect();
        let Some(&first) = colors.first() else {
            return Tick::new(Paint::default(), LOOK);
        };
        let lit = self.waiting.last().and_then(flashing);
        let shown = match lit {
            Some(true) => vec![first],
            // Dark in between, or it would not stand out from what else is shown.
            Some(false) => vec![[0; 3]],
            None => colors.into_iter().take(MOST).collect(),
        };
        let paint = Paint {
            keys: settings.keys.then_some(shown[0]),
            strip: Some(Frame::Colors(shown)),
            ..Paint::default()
        };
        Tick::new(paint, if lit.is_some() { FLASHING } else { LOOK })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> NotificationSettings {
        NotificationSettings {
            apps: vec![AppColor {
                app: "Discord.exe".into(),
                color: "#0000ff".into(),
            }],
            others: false,
            ..NotificationSettings::default()
        }
    }

    #[test]
    fn flashes_and_stays_until_the_program_is_in_front() {
        let (mut plugin, mut settings) = (Notifications::default(), settings());
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        plugin.ask("Discord.exe".into(), start);
        plugin.ask("Other.exe".into(), start);
        assert_eq!(plugin.recent, ["Other.exe", "Discord.exe"]);
        let keys =
            |plugin: &mut Notifications, settings: &_, ms| plugin.draw(settings, at(ms)).paint.keys;
        assert_eq!(keys(&mut plugin, &settings, 0), Some([0, 0, 255]));
        assert_eq!(plugin.waiting.len(), 1, "others are left alone");
        assert_eq!(keys(&mut plugin, &settings, 400), Some([0; 3]));
        assert_eq!(keys(&mut plugin, &settings, 5000), Some([0, 0, 255]));
        // Its button blinks on: no new flashing.
        plugin.ask("Discord.exe".into(), at(6000));
        assert_eq!(keys(&mut plugin, &settings, 6400), Some([0, 0, 255]));
        plugin.ask("Discord.exe".into(), at(60_000));
        assert_eq!(keys(&mut plugin, &settings, 60_400), Some([0; 3]), "again");

        plugin.look_at(Some("Code.exe"));
        assert_eq!(plugin.waiting.len(), 1);
        plugin.look_at(Some("discord"));
        assert_eq!(keys(&mut plugin, &settings, 60_500), None);

        settings.stay = false;
        plugin.ask("Discord.exe".into(), at(100_000));
        assert_eq!(keys(&mut plugin, &settings, 102_000), None);
    }

    #[test]
    fn shows_everyone_who_waits_on_the_bar() {
        let (mut plugin, mut settings) = (Notifications::default(), settings());
        (settings.others, settings.color) = (true, "#ff0000".into());
        let start = Instant::now();
        plugin.ask("Discord.exe".into(), start);
        plugin.ask("Mail".into(), start);
        let paint = plugin.draw(&settings, start + Duration::from_secs(9)).paint;
        let both = Frame::Colors(vec![[255, 0, 0], [0, 0, 255]]);
        assert_eq!(paint.strip, Some(both));
    }

    #[test]
    fn knows_a_program_by_its_other_names() {
        assert!(same("Discord.exe", "discord"));
        assert!(same("org.telegram.desktop", "Telegram"));
        assert!(!same("Code.exe", "Discord.exe"));
        assert!(!same("", "Discord.exe"));
    }
}
