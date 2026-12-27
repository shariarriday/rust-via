//! Local bridge for Claude Code's status line and both tools' task hooks.
//! Only percentages and times cross the file boundary.

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn dir() -> Result<PathBuf> {
    Ok(std::env::home_dir()
        .context("No home directory for usage data")?
        .join(".rust-via"))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub used: u8,
    pub reset: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Limits {
    pub primary: Option<Window>,
    pub secondary: Option<Window>,
    pub at: u64,
}

fn window(value: &Value, percent: &str, reset: &str) -> Option<Window> {
    let used = value[percent].as_f64()?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    Some(Window {
        used: used.round() as u8,
        reset: value[reset].as_u64(),
    })
}

impl Limits {
    pub fn codex(result: &Value, at: u64) -> Self {
        let data = result["rateLimitsByLimitId"]
            .get("codex")
            .unwrap_or(&result["rateLimits"]);
        Self {
            primary: window(&data["primary"], "usedPercent", "resetsAt"),
            secondary: window(&data["secondary"], "usedPercent", "resetsAt"),
            at,
        }
    }

    fn claude(input: &Value, at: u64) -> Self {
        let data = &input["rate_limits"];
        Self {
            primary: window(&data["five_hour"], "used_percentage", "resets_at"),
            secondary: window(&data["seven_day"], "used_percentage", "resets_at"),
            at,
        }
    }

    pub fn fresh(mut self, time: u64) -> Self {
        if self.at > time || time - self.at >= 900 {
            return Self::default();
        }
        for reading in [&mut self.primary, &mut self.secondary] {
            *reading = reading.filter(|w| w.used <= 100 && w.reset.is_none_or(|end| end > time));
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Task {
    pub at: u64,
    pub progress: Option<u8>,
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let file = fs::File::open(path).ok()?;
    serde_json::from_reader(file.take(4096)).ok()
}

pub fn claude(dir: &Path, time: u64) -> Limits {
    read::<Limits>(&dir.join("claude.json"))
        .unwrap_or_default()
        .fresh(time)
}

pub fn task(dir: &Path, provider: &str, time: u64) -> Option<Task> {
    let task: Task = read(&dir.join(format!("{provider}-task.json")))?;
    (task.at <= time && time - task.at < 3600 && task.progress.is_none_or(|n| n <= 100))
        .then_some(task)
}

fn write(dir: &Path, name: &str, data: &impl Serialize) -> Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(data)?)?;
    fs::rename(temp, path)?;
    Ok(())
}

pub fn bridge(provider: &str, action: &str) -> Result<()> {
    let dir = dir()?;
    if provider == "claude" && action == "status" {
        let input: Value = serde_json::from_reader(io::stdin().lock().take(1024 * 1024))?;
        let limits = Limits::claude(&input, now());
        write(&dir, "claude.json", &limits)?;
        let usage = |w: Option<Window>| w.map_or_else(|| "—".into(), |w| format!("{}%", w.used));
        println!(
            "Claude · 5h {} · 7d {}",
            usage(limits.primary),
            usage(limits.secondary)
        );
        return Ok(());
    }
    ensure!(
        matches!(provider, "claude" | "codex"),
        "Expected claude or codex"
    );
    let name = format!("{provider}-task.json");
    let progress = match action {
        "busy" => None,
        "done" => return write(&dir, &name, &Value::Null),
        _ => match action.parse::<u8>() {
            Ok(n @ 0..=100) => Some(n),
            _ => bail!("Expected busy, done or a percentage from 0 to 100"),
        },
    };
    write(
        &dir,
        &name,
        &Task {
            at: now(),
            progress,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stores_only_claude_percentages_and_expiries() {
        let input = json!({"session_id":"private","rate_limits":{
            "five_hour":{"used_percentage":23.7,"resets_at":123},
            "seven_day":{"used_percentage":99.3,"resets_at":5000}
        }});
        let limits = Limits::claude(&input, 100);
        let dir = std::env::temp_dir().join(format!("rust-via-usage-{}", std::process::id()));
        write(&dir, "claude.json", &limits).unwrap();
        assert!(
            !fs::read_to_string(dir.join("claude.json"))
                .unwrap()
                .contains("private")
        );
        assert_eq!(claude(&dir, 102).primary.unwrap().used, 24);
        assert!(claude(&dir, 123).primary.is_none());
        assert_eq!(claude(&dir, 123).secondary.unwrap().used, 99);
        assert!(claude(&dir, 1000).secondary.is_none());
        write(
            &dir,
            "codex-task.json",
            &Task {
                at: 100,
                progress: Some(42),
            },
        )
        .unwrap();
        assert_eq!(task(&dir, "codex", 110).unwrap().progress, Some(42));
        assert!(task(&dir, "codex", 3700).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_codex_bucket_and_rejects_invalid_values() {
        let limits = Limits::codex(
            &json!({"rateLimitsByLimitId":{"codex":{
            "primary":{"usedPercent":101},"secondary":{"usedPercent":0,"resetsAt":400}
        }},"rateLimits":{"primary":{"usedPercent":3}}}),
            100,
        );
        assert!(limits.primary.is_none());
        assert_eq!(limits.secondary.unwrap().used, 0);
        assert!(Limits::claude(&Value::Null, 100).primary.is_none());
    }
}
