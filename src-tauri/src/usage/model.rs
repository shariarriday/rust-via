use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::sources::{Limits, Task};
use crate::profiles::app_id;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Off,
    Claude,
    Codex,
    Auto,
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
pub struct Settings {
    pub mode: Mode,
    pub metric: Metric,
    pub remaining: bool,
    pub warning: u8,
    pub critical: u8,
    pub colors: [String; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            metric: Metric::Primary,
            remaining: false,
            warning: 70,
            critical: 90,
            colors: ["#28d889".into(), "#ffb429".into(), "#ff4057".into()],
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.warning > 0 && self.warning < self.critical && self.critical <= 100,
            "Choose increasing warning and critical thresholds from 1 to 100."
        );
        for color in &self.colors {
            ensure!(
                color.len() == 7
                    && color.starts_with('#')
                    && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit),
                "Choose a valid RGB colour."
            );
        }
        Ok(())
    }

    pub fn needs_codex(&self) -> bool {
        self.metric != Metric::Task && matches!(self.mode, Mode::Auto | Mode::Split | Mode::Codex)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub claude: Limits,
    pub codex: Limits,
    pub claude_task: Option<Task>,
    pub codex_task: Option<Task>,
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

    fn part(&self, settings: &Settings, source: Mode) -> Option<[u8; 4]> {
        let (limits, task) = match source {
            Mode::Claude => (&self.claude, self.claude_task),
            Mode::Codex => (&self.codex, self.codex_task),
            _ => return None,
        };
        let (fill, level) = if settings.metric == Metric::Task {
            (task?.progress.unwrap_or(101), 0)
        } else {
            let used = if settings.metric == Metric::Primary {
                limits.primary
            } else {
                limits.secondary
            }?
            .used;
            let level =
                usize::from(used >= settings.warning) + usize::from(used >= settings.critical);
            (if settings.remaining { 100 - used } else { used }, level)
        };
        let rgb = u32::from_str_radix(&settings.colors[level][1..], 16)
            .ok()?
            .to_be_bytes();
        Some([fill, rgb[1], rgb[2], rgb[3]])
    }

    pub fn frame(&self, settings: &Settings) -> Option<Vec<u8>> {
        let mode = if settings.mode == Mode::Auto {
            self.active?
        } else {
            settings.mode
        };
        let mut frame = vec![7, 0x4c, 0x50, b'R', b'V', 1];
        if mode == Mode::Split {
            let left = self.part(settings, Mode::Claude);
            let right = self.part(settings, Mode::Codex);
            if left.is_none() && right.is_none() {
                return None;
            }
            frame.push(2);
            frame.extend(left.unwrap_or_default());
            frame.extend(right.unwrap_or_default());
        } else {
            frame.push(1);
            frame.extend(self.part(settings, mode)?);
        }
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::super::sources::Window;
    use super::*;

    #[test]
    fn split_keeps_its_sides_and_warns_on_consumption_even_when_showing_remaining() {
        let mut settings = Settings {
            mode: Mode::Split,
            remaining: true,
            ..Default::default()
        };
        let mut data = Readings::default();
        assert_eq!(data.frame(&settings), None);
        data.codex.primary = Some(Window {
            used: 90,
            reset: None,
        });
        assert_eq!(
            data.frame(&settings).unwrap(),
            [7, 76, 80, 82, 86, 1, 2, 0, 0, 0, 0, 10, 255, 64, 87]
        );
        data.claude.primary = Some(Window {
            used: 70,
            reset: None,
        });
        settings.colors[1] = "#123abc".into();
        assert_eq!(data.frame(&settings).unwrap()[7..11], [30, 18, 58, 188]);
        settings.metric = Metric::Secondary;
        assert!(data.frame(&settings).is_none());
        settings.warning = 90;
        assert!(settings.validate().is_err());
        settings.warning = 80;
        settings.colors[0] = "#broken".into();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn auto_uses_the_foreground_or_a_recent_task() {
        let mut data = Readings::default();
        let settings = Settings {
            mode: Mode::Auto,
            metric: Metric::Task,
            ..Default::default()
        };
        data.select(Some("Code.exe"));
        assert!(data.frame(&settings).is_none());
        data.claude_task = Some(Task {
            at: 1,
            progress: None,
        });
        data.codex_task = Some(Task {
            at: 2,
            progress: Some(23),
        });
        data.select(Some("CLAUDE.exe"));
        assert_eq!(data.frame(&settings).unwrap()[7], 101);
        data.select(Some("codex"));
        assert_eq!(data.frame(&settings).unwrap()[7], 23);
        data.select(Some("terminal"));
        assert_eq!(data.active, Some(Mode::Codex));
        assert!(data.frame(&Settings::default()).is_none());
    }
}
