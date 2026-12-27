//! Which limits to show, and the meters that show them.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::sources::{Limits, Task};
use crate::color;
use crate::lighting::{Frame, Meter};
use crate::plugins::Settings;
use crate::profiles::app_id;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Claude,
    Codex,
    /// Whichever is in use.
    Auto,
    /// Claude on the left half, Codex on the right.
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Primary,
    Secondary,
    Task,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageSettings {
    pub mode: Mode,
    pub metric: Metric,
    /// Show what is left instead of what is used.
    pub remaining: bool,
    pub warning: u8,
    pub critical: u8,
    pub colors: [String; 3],
}

impl Default for UsageSettings {
    fn default() -> Self {
        Self {
            mode: Mode::Split,
            metric: Metric::Primary,
            remaining: false,
            warning: 70,
            critical: 90,
            colors: ["#28d889".into(), "#ffb429".into(), "#ff4057".into()],
        }
    }
}

impl Settings for UsageSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            self.warning > 0 && self.warning < self.critical && self.critical <= 100,
            "choose increasing warning and critical thresholds from 1 to 100"
        );
        ensure!(
            self.colors.iter().all(|c| color::parse_hex(c).is_some()),
            "choose colours such as #28d889"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub claude: Limits,
    pub codex: Limits,
    pub claude_task: Option<Task>,
    pub codex_task: Option<Task>,
    /// The one in use, for `Mode::Auto`.
    pub active: Option<Mode>,
}

impl Readings {
    pub fn select(&mut self, app: Option<&str>) {
        self.active = match app.map(app_id).as_deref() {
            Some("claude" | "claude-code") => Some(Mode::Claude),
            Some("codex" | "codex-desktop") => Some(Mode::Codex),
            // A terminal or editor can host either CLI. Prefer a live turn.
            _ => match (self.claude_task, self.codex_task) {
                (Some(a), Some(b)) if a.at > b.at => Some(Mode::Claude),
                (_, Some(_)) => Some(Mode::Codex),
                (Some(_), _) => Some(Mode::Claude),
                _ => None,
            },
        };
    }

    pub fn frame(&self, settings: &UsageSettings) -> Option<Frame> {
        let meters = match settings.mode {
            Mode::Split => {
                let sides = [Mode::Claude, Mode::Codex].map(|tool| self.meter(settings, tool));
                if sides == [None, None] {
                    return None;
                }
                let empty = Meter {
                    fill: Some(0),
                    ..Meter::default()
                };
                sides.map(|side| side.unwrap_or(empty.clone())).to_vec()
            }
            Mode::Auto => vec![self.meter(settings, self.active?)?],
            tool => vec![self.meter(settings, tool)?],
        };
        Some(Frame::Meters(meters))
    }

    fn meter(&self, settings: &UsageSettings, tool: Mode) -> Option<Meter> {
        let (limits, task) = match tool {
            Mode::Claude => (&self.claude, self.claude_task),
            _ => (&self.codex, self.codex_task),
        };
        let limit = match settings.metric {
            Metric::Primary => limits.primary,
            Metric::Secondary => limits.secondary,
            Metric::Task => {
                return Some(Meter {
                    fill: task?.progress,
                    color: color::parse_hex(&settings.colors[0])?,
                });
            }
        };
        let used = limit?.used;
        let level = usize::from(used >= settings.warning) + usize::from(used >= settings.critical);
        Some(Meter {
            fill: Some(if settings.remaining { 100 - used } else { used }),
            color: color::parse_hex(&settings.colors[level])?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::sources::Window;
    use super::*;

    fn used(used: u8) -> Option<Window> {
        Some(Window { used, reset: None })
    }

    fn meters(data: &Readings, settings: &UsageSettings) -> Vec<(Option<u8>, color::Rgb)> {
        match data.frame(settings) {
            Some(Frame::Meters(meters)) => meters.iter().map(|m| (m.fill, m.color)).collect(),
            _ => vec![],
        }
    }

    #[test]
    fn split_keeps_its_sides_and_warns_on_consumption_even_when_showing_remaining() {
        let mut settings = UsageSettings {
            remaining: true,
            ..Default::default()
        };
        let mut data = Readings::default();
        assert_eq!(data.frame(&settings), None);
        data.codex.primary = used(90);
        assert_eq!(
            meters(&data, &settings),
            [(Some(0), [0, 0, 0]), (Some(10), [255, 64, 87])]
        );
        data.claude.primary = used(70);
        settings.colors[1] = "#123abc".into();
        assert_eq!(meters(&data, &settings)[0], (Some(30), [18, 58, 188]));
        settings.metric = Metric::Secondary;
        assert_eq!(data.frame(&settings), None);
    }

    #[test]
    fn checks_thresholds_and_colours() {
        let check = |change: fn(&mut UsageSettings)| {
            let mut settings = UsageSettings::default();
            change(&mut settings);
            settings.check().is_ok()
        };
        assert!(check(|_| {}));
        assert!(!check(|s| s.warning = 90));
        assert!(!check(|s| s.critical = 101));
        assert!(!check(|s| s.colors[0] = "#broken".into()));
    }

    #[test]
    fn auto_uses_the_foreground_or_a_recent_task() {
        let mut data = Readings::default();
        let settings = UsageSettings {
            mode: Mode::Auto,
            metric: Metric::Task,
            ..Default::default()
        };
        data.select(Some("Code.exe"));
        assert_eq!(data.frame(&settings), None);
        data.claude_task = Some(Task {
            at: 1,
            progress: None,
        });
        data.codex_task = Some(Task {
            at: 2,
            progress: Some(23),
        });
        data.select(Some("CLAUDE.exe"));
        assert_eq!(meters(&data, &settings)[0].0, None, "busy");
        data.select(Some("codex"));
        assert_eq!(meters(&data, &settings)[0].0, Some(23));
        data.select(Some("terminal"));
        assert_eq!(data.active, Some(Mode::Codex));
    }
}
