//! Microphone: the lights turn red while a program listens.

use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Context, Effect, Settings, Tick};
use crate::color;
use crate::lighting::{Frame, Paint};
use crate::platform;

const LOOK: Duration = Duration::from_secs(1);
/// While it is in use, so muting shows soon.
const LOOK_IN_USE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MicrophoneSettings {
    pub color: String,
    /// Also show when a program listens while the microphone is muted.
    pub muted: bool,
    pub muted_color: String,
    pub keys: bool,
}

impl Default for MicrophoneSettings {
    fn default() -> Self {
        Self {
            color: "#ff0000".into(),
            muted: true,
            muted_color: "#ff9000".into(),
            keys: true,
        }
    }
}

impl Settings for MicrophoneSettings {
    fn check(&self) -> Result<()> {
        color::check([&self.color, &self.muted_color])
    }
}

#[derive(Default)]
pub struct Microphone {
    now: platform::Microphone,
}

impl Effect for Microphone {
    type Settings = MicrophoneSettings;
    const ID: &'static str = "microphone";
    const NAME: &'static str = "Microphone";
    const DESCRIPTION: &'static str =
        "The lights turn red while a program listens to your microphone.";

    fn tick(&mut self, settings: &MicrophoneSettings, _: &Context) -> Result<Tick> {
        self.now = platform::microphone()?;
        let next = if self.now.used { LOOK_IN_USE } else { LOOK };
        Ok(Tick::new(draw(self.now, settings), next))
    }

    fn readings(&self) -> Value {
        serde_json::to_value(self.now).unwrap_or_default()
    }
}

fn draw(now: platform::Microphone, settings: &MicrophoneSettings) -> Paint {
    let color = match (now.used, now.muted) {
        (true, false) => &settings.color,
        (true, true) if settings.muted => &settings.muted_color,
        _ => return Paint::default(),
    };
    let color = color::parse_hex(color).unwrap_or_default();
    Paint {
        strip: Some(Frame::Colors(vec![color])),
        keys: settings.keys.then_some(color),
        ..Paint::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_whether_anybody_hears_you() {
        let mut settings = MicrophoneSettings::default();
        let shown = |used, muted, settings: &MicrophoneSettings| {
            draw(platform::Microphone { used, muted }, settings).keys
        };
        assert_eq!(shown(false, false, &settings), None);
        assert_eq!(shown(true, false, &settings), Some([255, 0, 0]));
        assert_eq!(shown(true, true, &settings), Some([255, 144, 0]));
        settings.muted = false;
        assert_eq!(shown(true, true, &settings), None);
    }
}
