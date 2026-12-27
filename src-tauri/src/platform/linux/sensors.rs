//! How warm and busy the computer is, from the kernel's sensor files. NVIDIA's
//! driver has none, so its own tool is asked.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::platform::{Chip, Vitals};

pub const CPU_TEMPERATURE_HELP: &str =
    "No sensor tells the processor's temperature. The kernel module for it may be missing.";

/// Drivers of sensors, by the names they give.
const CPU: &[&str] = &[
    "coretemp",
    "k10temp",
    "zenpower",
    "cpu_thermal",
    "soc_thermal",
];
const GPU: &[&str] = &["amdgpu", "radeon", "nouveau", "i915", "xe"];

pub struct Sensors {
    /// Time the processor has spent since the start: working, and in all.
    spent: (u64, u64),
}

impl Sensors {
    pub fn new() -> Self {
        Self { spent: (0, 0) }
    }

    pub fn read(&mut self) -> Vitals {
        let hwmon = Path::new("/sys/class/hwmon");
        let nvidia = nvidia();
        Vitals {
            cpu: Chip {
                temperature: temperature(hwmon, CPU),
                load: self.cpu_load(&fs::read_to_string("/proc/stat").unwrap_or_default()),
            },
            gpu: Chip {
                temperature: higher(temperature(hwmon, GPU), nvidia.temperature),
                load: higher(gpu_load(Path::new("/sys/class/drm")), nvidia.load),
            },
        }
    }

    /// The load since the last call, from `/proc/stat`.
    fn cpu_load(&mut self, stat: &str) -> Option<f32> {
        let times = stat.lines().next()?.strip_prefix("cpu ")?;
        let times: Vec<u64> = times.split_whitespace().flat_map(str::parse).collect();
        // user, nice, system, idle, waiting for disks, interrupts (2), stolen; the
        // rest is counted in user already.
        let all: u64 = times.iter().take(8).sum();
        let working = all - times.get(3)? - times.get(4)?;
        let (before_working, before_all) = std::mem::replace(&mut self.spent, (working, all));
        let passed = all.checked_sub(before_all).filter(|&passed| passed > 0)?;
        Some(working.saturating_sub(before_working) as f32 * 100.0 / passed as f32)
    }
}

fn higher(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    a.into_iter().chain(b).reduce(f32::max)
}

fn folders(path: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

fn number(path: &Path) -> Option<f32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The first, main sensor of the warmest chip with one of these drivers.
fn temperature(hwmon: &Path, drivers: &[&str]) -> Option<f32> {
    folders(hwmon)
        .filter(|chip| {
            let name = fs::read_to_string(chip.join("name")).unwrap_or_default();
            drivers.contains(&name.trim())
        })
        .filter_map(|chip| number(&chip.join("temp1_input")))
        .reduce(f32::max)
        .map(|thousandths| thousandths / 1000.0)
}

fn gpu_load(drm: &Path) -> Option<f32> {
    folders(drm)
        .filter_map(|card| number(&card.join("device/gpu_busy_percent")))
        .reduce(f32::max)
}

fn nvidia() -> Chip {
    if !Path::new("/proc/driver/nvidia/version").exists() {
        return Chip::default();
    }
    let output = Command::new("nvidia-smi")
        .arg("--query-gpu=temperature.gpu,utilization.gpu")
        .arg("--format=csv,noheader,nounits")
        .output();
    output.map_or_else(
        |_| Chip::default(),
        |output| parse_nvidia(&String::from_utf8_lossy(&output.stdout)),
    )
}

/// One line for each card, such as `36, 4`; `[N/A]` for what it does not know.
fn parse_nvidia(text: &str) -> Chip {
    let column = |index| {
        let cells = text.lines().filter_map(|line| line.split(',').nth(index));
        cells.flat_map(|cell| cell.trim().parse()).reduce(f32::max)
    };
    Chip {
        temperature: column(0),
        load: column(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sensors_of_the_right_chips() {
        let root = std::env::temp_dir().join(format!("rust-via-sensors-{}", std::process::id()));
        let chip = |folder: &str, name: &str, temperature: &str| {
            let folder = root.join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("name"), format!("{name}\n")).unwrap();
            fs::write(folder.join("temp1_input"), temperature).unwrap();
        };
        chip("hwmon0", "nvme", "80000\n");
        chip("hwmon1", "k10temp", "61250\n");
        chip("hwmon2", "amdgpu", "47000\n");
        assert_eq!(temperature(&root, CPU), Some(61.25));
        assert_eq!(temperature(&root, GPU), Some(47.0));
        assert_eq!(temperature(&root.join("none"), GPU), None);

        fs::create_dir_all(root.join("card1/device")).unwrap();
        fs::write(root.join("card1/device/gpu_busy_percent"), "12\n").unwrap();
        assert_eq!(gpu_load(&root), Some(12.0));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn measures_load_between_two_looks() {
        let mut sensors = Sensors::new();
        assert_eq!(
            sensors.cpu_load("cpu  100 0 100 700 100 0 0 0 0 0\n"),
            Some(20.0)
        );
        assert_eq!(
            sensors.cpu_load("cpu  175 0 100 725 100 0 0 0 0 0\n"),
            Some(75.0)
        );
        assert_eq!(sensors.cpu_load("cpu  175 0 100 725 100 0 0 0 0 0\n"), None);
        assert_eq!(sensors.cpu_load(""), None);
    }

    #[test]
    fn reads_nvidias_answer() {
        let both = parse_nvidia("36, 4\n52, [N/A]\n");
        assert_eq!((both.temperature, both.load), (Some(52.0), Some(4.0)));
        assert_eq!(parse_nvidia("No devices were found"), Chip::default());
    }
}
