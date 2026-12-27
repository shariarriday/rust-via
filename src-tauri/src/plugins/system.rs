//! System monitor: the lights show how warm or busy the computer is.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Context, Effect, Settings, Tick};
use crate::color::{self, Rgb};
use crate::lighting::{Frame, Meter, Paint};
use crate::platform::{self, Chip, Sensors, Vitals};

/// Temperatures change slowly, and reading them takes work.
const LOOK: Duration = Duration::from_secs(2);
/// The least a filling bar shows, so a cool computer does not look switched off.
const LEAST: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Measure {
    Temperature,
    Load,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chips {
    /// The processor on the left half, the graphics card on the right.
    Both,
    Cpu,
    Gpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// The whole bar changes its colour.
    Color,
    /// The bar also fills up.
    Fill,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemSettings {
    pub measure: Measure,
    pub chips: Chips,
    pub style: Style,
    /// Degrees Celsius that show the cool and the hot colour.
    pub cool: u8,
    pub hot: u8,
    pub cool_color: String,
    pub hot_color: String,
    /// Colour the keys like the warmer chip.
    pub keys: bool,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            measure: Measure::Temperature,
            chips: Chips::Both,
            style: Style::Color,
            cool: 40,
            hot: 85,
            cool_color: "#0090ff".into(),
            hot_color: "#ff1800".into(),
            keys: true,
        }
    }
}

impl Settings for SystemSettings {
    fn check(&self) -> Result<()> {
        ensure!(
            self.hot <= 120,
            "the hot temperature must be at most 120 °C"
        );
        ensure!(
            self.cool < self.hot,
            "the cool temperature must be below the hot one"
        );
        for text in [&self.cool_color, &self.hot_color] {
            ensure!(
                color::parse_hex(text).is_some(),
                "choose a colour such as #0090ff"
            );
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct System {
    sensors: Option<Sensors>,
    vitals: Vitals,
    /// How hot the processor and the graphics card are shown, 0-1.
    shown: [Option<f32>; 2],
}

impl Effect for System {
    type Settings = SystemSettings;
    const ID: &'static str = "system";
    const NAME: &'static str = "System monitor";
    const DESCRIPTION: &'static str = "The lights change colour with the temperature or load of your processor and graphics card.";

    fn tick(&mut self, settings: &SystemSettings, _: &Context) -> Result<Tick> {
        self.vitals = self.sensors.get_or_insert_with(Sensors::new).read();
        Ok(Tick {
            problem: missing(&self.vitals, settings),
            ..Tick::new(self.draw(settings), LOOK)
        })
    }

    fn readings(&self) -> Value {
        serde_json::to_value(self.vitals).unwrap_or_default()
    }
}

impl System {
    fn draw(&mut self, settings: &SystemSettings) -> Paint {
        let heat = [&self.vitals.cpu, &self.vitals.gpu].map(|chip| heat(chip, settings));
        for (shown, heat) in self.shown.iter_mut().zip(heat) {
            // Half way each time: processors jump by several degrees.
            *shown = heat.map(|heat| shown.map_or(heat, |old| (old + heat) / 2.0));
        }
        let chips = match settings.chips {
            Chips::Both => &self.shown[..],
            Chips::Cpu => &self.shown[..1],
            Chips::Gpu => &self.shown[1..],
        };
        let shown: Vec<f32> = chips.iter().flatten().copied().collect();
        let [cool, hot] = [&settings.cool_color, &settings.hot_color]
            .map(|text| color::parse_hex(text).unwrap_or_default());
        let shade = |heat: f32| -> Rgb { color::between(cool, hot, heat) };
        let meter = |&heat: &f32| Meter {
            fill: Some(match settings.style {
                Style::Color => 100,
                Style::Fill => (heat.max(LEAST) * 100.0).round() as u8,
            }),
            color: shade(heat),
        };
        let hottest = shown.iter().copied().reduce(f32::max);
        Paint {
            strip: hottest.map(|_| Frame::Meters(shown.iter().map(meter).collect())),
            keys: hottest.filter(|_| settings.keys).map(shade),
        }
    }
}

/// 0 when cool or idle, 1 when hot or busy.
fn heat(chip: &Chip, settings: &SystemSettings) -> Option<f32> {
    let heat = match settings.measure {
        Measure::Load => chip.load? / 100.0,
        Measure::Temperature => {
            let [cool, hot] = [settings.cool, settings.hot].map(f32::from);
            (chip.temperature? - cool) / (hot - cool)
        }
    };
    Some(heat.clamp(0.0, 1.0))
}

/// What to do about temperatures the computer does not tell.
fn missing(vitals: &Vitals, settings: &SystemSettings) -> Option<String> {
    if settings.measure != Measure::Temperature {
        return None;
    }
    let no_cpu = settings.chips != Chips::Gpu && vitals.cpu.temperature.is_none();
    let no_gpu = settings.chips != Chips::Cpu && vitals.gpu.temperature.is_none();
    let problems = [
        no_cpu.then_some(platform::CPU_TEMPERATURE_HELP),
        no_gpu.then_some("No graphics card tells its temperature."),
    ];
    let problems: Vec<&str> = problems.into_iter().flatten().collect();
    (!problems.is_empty()).then(|| problems.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: Rgb = [0, 0, 255];
    const GREEN: Rgb = [0, 255, 0];
    const RED: Rgb = [255, 0, 0];

    fn plain() -> SystemSettings {
        SystemSettings {
            cool: 40,
            hot: 80,
            cool_color: "#0000ff".into(),
            hot_color: "#ff0000".into(),
            ..Default::default()
        }
    }

    fn system(cpu: Option<f32>, gpu: Option<f32>) -> System {
        let chip = |temperature| Chip {
            temperature,
            load: Some(50.0),
        };
        System {
            vitals: Vitals {
                cpu: chip(cpu),
                gpu: chip(gpu),
            },
            ..Default::default()
        }
    }

    fn meters(paint: &Paint) -> Vec<(u8, Rgb)> {
        let Some(Frame::Meters(meters)) = &paint.strip else {
            panic!("not meters: {paint:?}");
        };
        meters.iter().map(|m| (m.fill.unwrap(), m.color)).collect()
    }

    #[test]
    fn shows_heat_as_colour() {
        let paint = system(Some(30.0), Some(60.0)).draw(&plain());
        assert_eq!(meters(&paint), [(100, BLUE), (100, GREEN)]);
        assert_eq!(paint.keys, Some(GREEN), "the keys follow the warmer chip");
        let hot = system(Some(95.0), None).draw(&plain());
        assert_eq!(meters(&hot), [(100, RED)], "one chip gets the whole bar");
    }

    #[test]
    fn fills_the_bar_with_load() {
        let settings = SystemSettings {
            measure: Measure::Load,
            chips: Chips::Gpu,
            style: Style::Fill,
            keys: false,
            ..plain()
        };
        let paint = system(None, None).draw(&settings);
        assert_eq!(meters(&paint), [(50, GREEN)]);
        assert_eq!(paint.keys, None);
        let cool = SystemSettings {
            measure: Measure::Temperature,
            ..settings
        };
        assert_eq!(meters(&system(None, Some(20.0)).draw(&cool)), [(5, BLUE)]);
    }

    #[test]
    fn eases_and_lets_go_without_readings() {
        let mut system = system(Some(40.0), None);
        system.draw(&plain());
        system.vitals.cpu.temperature = Some(80.0);
        assert_eq!(meters(&system.draw(&plain())), [(100, GREEN)]);
        system.vitals.cpu.temperature = None;
        assert_eq!(system.draw(&plain()), Paint::default());
    }

    #[test]
    fn says_which_temperature_is_missing() {
        let vitals = system(None, Some(50.0)).vitals;
        let problem = |chips| missing(&vitals, &SystemSettings { chips, ..plain() });
        assert_eq!(
            problem(Chips::Both).as_deref(),
            Some(platform::CPU_TEMPERATURE_HELP)
        );
        assert_eq!(problem(Chips::Gpu), None);
        let load = SystemSettings {
            measure: Measure::Load,
            ..plain()
        };
        assert_eq!(missing(&vitals, &load), None);
    }

    #[test]
    fn checks_settings() {
        assert!(plain().check().is_ok());
        let wrong = |change: fn(&mut SystemSettings)| {
            let mut settings = plain();
            change(&mut settings);
            settings.check().is_err()
        };
        assert!(wrong(|s| s.cool = 80));
        assert!(wrong(|s| s.hot = 121));
        assert!(wrong(|s| s.hot_color = "red".into()));
    }
}
