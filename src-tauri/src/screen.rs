//! The screen light: lights follow the colours of a display. One set of settings, those of the
//! `ambient` plugin, says how, for the light bar, for the keys and for profiles that match the
//! screen's colour.

mod colour;
mod displays;
mod follower;

use std::time::Duration;

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Deserializer, Serialize};

use crate::profiles::Setting;
pub use colour::{Matcher, edge};
pub use displays::{Displays, Part};
pub use follower::Follower;

/// How lights follow a display.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Following {
    /// The display to follow, by its place in the list: the primary one is 0.
    pub display: usize,
    pub mode: ColorMode,
    /// Updates per second.
    pub rate: u8,
    /// How much of the previous colour each update keeps, in percent: higher is calmer.
    pub smoothing: u8,
    /// Percent of the screen's saturation.
    pub saturation: u16,
    /// The keys also get as bright as the screen.
    pub follow_brightness: bool,
}

/// Which colour the keys get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// The screen's average colour.
    Average,
    /// The screen's most colourful areas count most, so grey and black matter less.
    Vivid,
    /// The average along the bottom of the screen, as on the light bar.
    Edge,
}

impl Default for Following {
    fn default() -> Self {
        Self {
            display: 0,
            mode: ColorMode::Vivid,
            rate: 20,
            smoothing: 60,
            saturation: 130,
            follow_brightness: false,
        }
    }
}

pub const MAX_RATE: u8 = 30;
const MAX_SMOOTHING: u8 = 95;
const MAX_SATURATION: u16 = 300;

impl Following {
    /// What profiles began with while they had settings of their own.
    fn of_old_profiles() -> Self {
        Self {
            rate: 10,
            saturation: 150,
            ..Self::default()
        }
    }

    pub fn check(&self) -> Result<()> {
        ensure!(
            (1..=MAX_RATE).contains(&self.rate),
            "updates per second must be 1 to {MAX_RATE}"
        );
        ensure!(
            self.smoothing <= MAX_SMOOTHING,
            "smoothing must be 0 to {MAX_SMOOTHING}%"
        );
        ensure!(
            self.saturation <= MAX_SATURATION,
            "saturation must be 0 to {MAX_SATURATION}%"
        );
        Ok(())
    }

    /// What of the display the colour of the keys comes from.
    pub fn part(&self) -> Part {
        match self.mode {
            ColorMode::Edge => Part::Lower,
            ColorMode::Average | ColorMode::Vivid => Part::Whole,
        }
    }

    /// The time between two updates.
    pub fn pause(&self) -> Duration {
        Duration::from_secs(1) / u32::from(self.rate.max(1))
    }
}

/// What a settings file says about it. Older ones do not have everything.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Told {
    display: Option<usize>,
    mode: Option<ColorMode>,
    rate: Option<u8>,
    smoothing: Option<u8>,
    saturation: Option<u16>,
    follow_brightness: Option<bool>,
    keys: Option<bool>,
}

impl Told {
    fn over(self, usual: Following) -> Following {
        Following {
            display: self.display.unwrap_or(usual.display),
            mode: self.mode.unwrap_or(usual.mode),
            rate: self.rate.unwrap_or(usual.rate),
            smoothing: self.smoothing.unwrap_or(usual.smoothing),
            saturation: self.saturation.unwrap_or(usual.saturation),
            follow_brightness: self.follow_brightness.unwrap_or(usual.follow_brightness),
        }
    }
}

/// The settings of the `ambient` plugin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Told")]
pub struct ScreenLight {
    #[serde(flatten)]
    pub how: Following,
    /// It lights the keys, too, whatever profile is in use.
    pub keys: bool,
}

impl From<Told> for ScreenLight {
    fn from(told: Told) -> Self {
        let keys = told.keys.unwrap_or_default();
        let mut usual = Following::default();
        if keys {
            // All it could do with the keys before there was a choice.
            (usual.mode, usual.follow_brightness) = (ColorMode::Edge, true);
        }
        let how = told.over(usual);
        Self { how, keys }
    }
}

/// How profiles show the screen's colour. Part of the profiles file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenSettings {
    /// The keyboard's colour setting, `[channel, id]`, holding hue and saturation.
    pub color: Vec<u8>,
    /// The keyboard's brightness setting, `[channel, id]`.
    pub brightness: Vec<u8>,
    /// The effect that shows one solid colour, if the keyboard needs one set.
    pub solid: Option<Setting>,
    /// Their own way of following the screen, from before the screen light was for them, too:
    /// see `own_way`.
    #[serde(
        flatten,
        deserialize_with = "own",
        skip_serializing_if = "Option::is_none"
    )]
    pub own: Option<Following>,
    /// They follow it as the screen light does, and `own` is only there for an older version of
    /// the app, should the user go back to one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
}

fn own<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Following>, D::Error> {
    let told = Told::deserialize(from)?;
    Ok((told != Told::default()).then(|| told.over(Following::of_old_profiles())))
}

impl Default for ScreenSettings {
    /// Suits QMK's RGB matrix, the NUT65's lighting.
    fn default() -> Self {
        Self {
            color: vec![3, 4],
            brightness: vec![3, 1],
            solid: Some(Setting::new([3, 2], [1])),
            own: None,
            shared: false,
        }
    }
}

impl ScreenSettings {
    /// How profiles follow the screen if not as the screen light does.
    pub fn own_way(&self) -> Option<&Following> {
        self.own.as_ref().filter(|_| !self.shared)
    }

    pub fn check(&self) -> Result<()> {
        self.own.iter().try_for_each(Following::check)?;
        let solid_ok = self
            .solid
            .as_ref()
            .is_none_or(|s| s.command.len() == 2 && !s.value.is_empty());
        if self.color.len() != 2 || self.brightness.len() != 2 || !solid_ok {
            bail!("the colour, brightness and effect settings need a [channel, id] command");
        }
        Ok(())
    }
}

/// Makes one of the profiles' `own` settings and those of the screen light, where nobody sees a
/// difference. `used` says whether a profile matches the screen, and `untouched` whether the
/// light has certainly never been on: one that was has the settings the user saw. Returns the
/// settings for both, or `None` when each has to keep its own.
pub fn unite(
    own: &Following,
    used: bool,
    light: &ScreenLight,
    untouched: bool,
) -> Option<ScreenLight> {
    let never_set_up = !used && *own == Following::of_old_profiles();
    if never_set_up || *own == light.how {
        return Some(light.clone());
    }
    let free = untouched && *light == ScreenLight::default();
    free.then(|| ScreenLight {
        how: own.clone(),
        ..light.clone()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, from_value, json, to_value};

    use super::*;

    /// As every version before wrote them.
    fn old_profiles() -> Value {
        json!({
            "display": 0, "mode": "vivid", "rate": 10, "smoothing": 60, "saturation": 150,
            "followBrightness": false, "color": [3, 4], "brightness": [3, 1],
            "solid": { "command": [3, 2], "value": [1] },
        })
    }

    fn old_ambient(change: Value) -> ScreenLight {
        let mut old = json!({
            "display": 0, "rate": 20, "smoothing": 60, "saturation": 130, "keys": false,
        });
        for (key, value) in change.as_object().unwrap() {
            old[key] = value.clone();
        }
        from_value(old).unwrap()
    }

    fn profiles(settings: Value) -> ScreenSettings {
        from_value(settings).unwrap()
    }

    #[test]
    fn old_settings_of_profiles_stay_their_own() {
        let old = profiles(old_profiles());
        assert_eq!(old.own, Some(Following::of_old_profiles()));
        assert_eq!(to_value(&old).unwrap(), old_profiles(), "and are kept");
        // Written by hand, or by a version that had less.
        let own = profiles(json!({ "rate": 5 })).own.unwrap();
        assert_eq!((own.rate, own.saturation), (5, 150));

        let new = ScreenSettings::default();
        assert_eq!(profiles(json!({})), new);
        let kept = to_value(&new).unwrap();
        let names: Vec<&String> = kept.as_object().unwrap().keys().collect();
        assert_eq!(names, ["brightness", "color", "solid"]);
        assert_eq!(profiles(kept), new);
    }

    #[test]
    fn keeps_the_old_settings_of_profiles_for_an_older_version() {
        let shared = ScreenSettings {
            shared: true,
            ..profiles(old_profiles())
        };
        assert_eq!(shared.own_way(), None);
        let mut kept = to_value(&shared).unwrap();
        assert_eq!(profiles(kept.clone()), shared);
        // That is all an older version looks at, and all it writes.
        assert_eq!(
            kept.as_object_mut().unwrap().remove("shared"),
            Some(true.into())
        );
        assert_eq!(kept, old_profiles());
        assert!(profiles(kept).own_way().is_some());
    }

    #[test]
    fn old_settings_of_the_plugin_mean_the_same() {
        assert_eq!(old_ambient(json!({})), ScreenLight::default());
        // The keys had the colour of the edge, and its brightness.
        let keys = old_ambient(json!({ "keys": true, "display": 1 }));
        let how = Following {
            display: 1,
            mode: ColorMode::Edge,
            follow_brightness: true,
            ..Following::default()
        };
        assert_eq!(keys, ScreenLight { how, keys: true });
        assert_eq!(
            from_value::<ScreenLight>(to_value(&keys).unwrap()).unwrap(),
            keys
        );

        let chosen = old_ambient(json!({ "keys": true, "mode": "vivid" }));
        assert_eq!(chosen.how.mode, ColorMode::Vivid);
        assert!(from_value::<ScreenLight>(json!({ "rate": "fast" })).is_err());
    }

    #[test]
    fn nobody_sees_a_difference_when_two_become_one() {
        let begun = Following::of_old_profiles();
        let mine = Following {
            display: 1,
            rate: 30,
            ..begun.clone()
        };
        let light = ScreenLight::default();
        let taken = |own: &Following| {
            let how = own.clone();
            Some(ScreenLight { how, keys: false })
        };
        // Only profiles follow the screen: the light takes on what they had.
        assert_eq!(unite(&begun, true, &light, true), taken(&begun));
        assert_eq!(unite(&mine, true, &light, true), taken(&mine));
        // Set up, and not in use at the moment.
        assert_eq!(unite(&mine, false, &light, true), taken(&mine));

        // Only the light does: profiles never had anything to keep.
        let keys = old_ambient(json!({ "keys": true }));
        assert_eq!(unite(&begun, false, &keys, false), Some(keys.clone()));
        assert_eq!(unite(&begun, false, &light, true), Some(light.clone()));

        // Both do, or did, or may have: each keeps its own.
        assert_eq!(unite(&begun, true, &light, false), None);
        assert_eq!(unite(&mine, true, &keys, false), None);
        assert_eq!(unite(&mine, false, &keys, false), None);
        let set_up = old_ambient(json!({ "saturation": 90 }));
        assert_eq!(unite(&begun, true, &set_up, true), None);

        // Both do the same.
        let same = ScreenLight {
            how: mine.clone(),
            keys: true,
        };
        assert_eq!(unite(&mine, true, &same, false), Some(same.clone()));
    }

    #[test]
    fn checks_settings() {
        let error = |change: fn(&mut Following)| {
            let mut how = Following::default();
            change(&mut how);
            how.check().unwrap_err().to_string()
        };
        assert_eq!(error(|s| s.rate = 0), "updates per second must be 1 to 30");
        assert_eq!(error(|s| s.smoothing = 99), "smoothing must be 0 to 95%");
        let saturation = "saturation must be 0 to 300%";
        assert_eq!(error(|s| s.saturation = 400), saturation);
        assert!(Following::default().check().is_ok());

        assert!(ScreenSettings::default().check().is_ok());
        let error = |settings| profiles(settings).check().unwrap_err().to_string();
        assert!(error(json!({ "color": [3] })).contains("[channel, id]"));
        assert_eq!(error(json!({ "saturation": 400 })), saturation);
    }
}
