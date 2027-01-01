//! How bright a display is: through KDE Plasma, which also reaches monitors on a cable, or else
//! through the session manager, which only knows the one a laptop has.

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use zbus::blocking::{Connection, Proxy, connection};

use super::desktop::{Output, is_built_in, output_in_front};
use crate::platform::brightness::{Panel, percent_of, value_of};

const KDE: &str = "org.kde.ScreenBrightness";
const KDE_PATH: &str = "/org/kde/ScreenBrightness";
const KDE_DISPLAY: &str = "org.kde.ScreenBrightness.Display";
const PATIENCE: Duration = Duration::from_secs(2);

const NOT_IN_KDE: &str = "KDE cannot set the brightness of this display; the monitor's own menu \
                          may have a setting called DDC/CI for that";
const ALIKE: &str = "KDE does not tell apart which of several displays this window is on, for \
                     example because two are of the same model. Use the brightness in KDE's \
                     system tray for those";
const NOT_BUILT_IN: &str = "only KDE Plasma, from 6.2 on, can set the brightness of a monitor on \
                            a cable. Elsewhere, use the monitor's own buttons";

/// A display; `None` where the desktop does not tell which one it is.
pub type Place = Option<Output>;

/// A display whose brightness can be set.
pub struct Light {
    way: Way,
    /// The highest value. The lowest is 0.
    highest: u32,
    name: Option<String>,
}

enum Way {
    Kde(Proxy<'static>),
    Session { bus: Connection, panel: String },
}

/// The display that the window in front is on.
pub fn display_in_front() -> Place {
    output_in_front()
}

pub fn panel_of(output: &Place) -> Result<Light> {
    let connected = connected(Path::new("/sys/class/drm"));
    let named = |name: String| (connected.len() > 1).then_some(name);
    if let Ok((bus, displays)) = kde_displays() {
        let cables = connected.iter().filter(|it| !is_built_in(it)).count();
        let display = choose(&displays, output.as_ref(), cables)?;
        let display = Proxy::new(&bus, KDE, display.path.clone(), KDE_DISPLAY)?;
        let highest: i32 = display.get_property("MaxBrightness")?;
        return Ok(Light {
            name: named(display.get_property("Label")?),
            highest: highest.try_into()?,
            way: Way::Kde(display),
        });
    }
    let is_elsewhere = output.as_ref().is_some_and(|it| !it.is_built_in());
    let panel = backlight(Path::new(BACKLIGHTS)).filter(|_| !is_elsewhere);
    let panel = panel.context(NOT_BUILT_IN)?;
    Ok(Light {
        highest: number(&panel, "max_brightness")?,
        way: Way::Session {
            bus: connection::Builder::system()?
                .method_timeout(PATIENCE)
                .build()?,
            panel,
        },
        name: named("Built-in display".into()),
    })
}

impl Panel for Light {
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    fn read(&self) -> Result<u8> {
        let now = match &self.way {
            Way::Kde(display) => display.get_property::<i32>("Brightness")?.try_into()?,
            Way::Session { panel, .. } => number(panel, "brightness")?,
        };
        Ok(percent_of(now, [0, self.highest]))
    }

    fn set(&self, percent: u8) -> Result<()> {
        let value = value_of(percent, [0, self.highest]);
        match &self.way {
            Way::Kde(display) => {
                // The app has a label of its own for that.
                const NO_INDICATOR: u32 = 1;
                let value = i32::try_from(value)?;
                display.call_method("SetBrightness", &(value, NO_INDICATOR))?;
            }
            Way::Session { bus, panel } => {
                bus.call_method(
                    Some("org.freedesktop.login1"),
                    "/org/freedesktop/login1/session/auto",
                    Some("org.freedesktop.login1.Session"),
                    "SetBrightness",
                    &("backlight", panel, value),
                )
                .context("the session manager did not set the brightness")?;
            }
        }
        Ok(())
    }
}

/// A display that KDE can make brighter or darker.
struct Listed {
    path: String,
    label: String,
    built_in: bool,
}

/// Fails before Plasma 6.2 and on other desktops.
fn kde_displays() -> Result<(Connection, Vec<Listed>)> {
    let bus = connection::Builder::session()?
        .method_timeout(PATIENCE)
        .build()?;
    let service = Proxy::new(&bus, KDE, KDE_PATH, KDE)?;
    let names: Vec<String> = service.get_property("DisplaysDBusNames")?;
    let listed = |name: String| {
        let path = format!("{KDE_PATH}/{name}");
        let display = Proxy::new(&bus, KDE, path.clone(), KDE_DISPLAY)?;
        Ok(Listed {
            path,
            label: display.get_property("Label")?,
            built_in: display.get_property("IsInternal")?,
        })
    };
    let all = names.into_iter().map(listed).collect::<Result<_>>()?;
    Ok((bus, all))
}

/// The one that is this output. KDE names them differently here, so it has to be the only one
/// of its model. Where the model does not tell, it has to be the only one that it could be, and
/// none of the displays that are connected with `cables` may be missing.
fn choose<'a>(all: &'a [Listed], output: Option<&Output>, cables: usize) -> Result<&'a Listed> {
    let could_be =
        |display: &&Listed| output.is_none_or(|output| output.is_built_in() == display.built_in);
    let could: Vec<_> = all.iter().filter(could_be).collect();
    let model = output.map_or("", |output| output.model.trim());
    let is_named = |display: &&&Listed| !model.is_empty() && display.label.contains(model);
    let named: Vec<_> = could.iter().filter(is_named).collect();
    let all_there = all.iter().filter(|it| !it.built_in).count() >= cables;
    match (&named[..], &could[..]) {
        ([one], _) => Ok(one),
        ([], [one]) if one.built_in || all_there => Ok(one),
        ([], [] | [_]) => bail!(NOT_IN_KDE),
        _ => bail!(ALIKE),
    }
}

const BACKLIGHTS: &str = "/sys/class/backlight";

/// The light behind a laptop's display. Some have several names for one, of which the
/// firmware's is the best, and the graphics card's the last to try.
fn backlight(all: &Path) -> Option<String> {
    let rank = |name: &String| {
        let kind = fs::read_to_string(all.join(name).join("type")).unwrap_or_default();
        ["firmware", "platform", "raw"]
            .iter()
            .position(|known| *known == kind.trim())
            .unwrap_or(usize::MAX)
    };
    let names = fs::read_dir(all).ok()?.flatten();
    let names = names.map(|entry| entry.file_name().to_string_lossy().into_owned());
    names.min_by_key(|name| (rank(name), name.clone()))
}

fn number(panel: &str, what: &str) -> Result<u32> {
    let text = fs::read_to_string(Path::new(BACKLIGHTS).join(panel).join(what));
    let text = text.context("the display is gone")?;
    let number = text.trim().parse();
    number.context("the display does not tell how bright it is")
}

/// Where displays are connected, such as `DP-1`. The folders have the graphics card before it,
/// as in `card1-DP-1`.
fn connected(all: &Path) -> Vec<String> {
    let connector = |output: fs::DirEntry| {
        let status = fs::read_to_string(output.path().join("status")).ok()?;
        let name = output.file_name().into_string().ok()?;
        let (_, connector) = name.split_once('-')?;
        (status.trim() == "connected").then(|| connector.to_owned())
    };
    let outputs = fs::read_dir(all).into_iter().flatten().flatten();
    outputs.filter_map(connector).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(connector: &str, model: &str) -> Output {
        Output {
            connector: connector.into(),
            model: model.into(),
        }
    }

    fn listed(label: &str, built_in: bool) -> Listed {
        Listed {
            path: String::new(),
            label: label.into(),
            built_in,
        }
    }

    #[test]
    fn finds_the_display_with_the_window() {
        let all = [
            listed("Built-in Screen", true),
            listed("Dell Inc. DELL U2720Q", false),
            listed("LG HDR 4K", false),
        ];
        // All that are connected are in the list.
        let find = |all: &[Listed], connector, model| {
            let cables = all.iter().filter(|it| !it.built_in).count();
            let found = choose(all, Some(&output(connector, model)), cables);
            found.map_or_else(|error| error.to_string(), |it| it.label.clone())
        };
        assert_eq!(find(&all, "eDP-1", "0x07E6"), "Built-in Screen");
        assert_eq!(find(&all, "DP-2", "LG HDR 4K"), "LG HDR 4K");
        assert_eq!(find(&all, "DP-1", "DELL U2720Q"), "Dell Inc. DELL U2720Q");
        assert_eq!(find(&all[..2], "DP-1", ""), "Dell Inc. DELL U2720Q");
        assert_eq!(find(&all[1..], "eDP-1", ""), NOT_IN_KDE);
        // Rather none than another.
        assert_eq!(find(&all, "HDMI-A-1", "Other"), ALIKE);
        assert_eq!(find(&all, "HDMI-A-1", ""), ALIKE);
        // Where nobody tells which one it is.
        assert!(choose(&all, None, 2).is_err());
        assert!(choose(&all[..1], None, 0).is_ok());
    }

    #[test]
    fn never_takes_one_display_for_another() {
        let twins = [
            listed("Dell Inc. DELL U2720Q", false),
            listed("Dell Inc. DELL U2720Q", false),
            listed("LG HDR 4K", false),
        ];
        let find = |all, model, cables| choose(all, Some(&output("DP-1", model)), cables);
        let error = find(&twins, "DELL U2720Q", 3).err().unwrap();
        assert_eq!(error.to_string(), ALIKE);
        assert!(find(&twins, "LG HDR 4K", 3).is_ok());

        // A monitor that does not let KDE set its brightness is not in the list.
        let error = find(&twins[2..], "DELL U2720Q", 2).err().unwrap();
        assert_eq!(error.to_string(), NOT_IN_KDE);
        assert!(find(&twins[2..], "LG HDR 4K", 2).is_ok());
        assert!(find(&twins[2..], "", 1).is_ok());
        // Nor may the twin that is in the list stand for the one that is not.
        assert!(find(&twins[1..2], "", 2).is_err());
    }

    #[test]
    fn finds_the_light_of_a_laptop() {
        let folder = std::env::temp_dir().join(format!("rust-via-light-{}", std::process::id()));
        assert_eq!(backlight(&folder), None, "none at all");
        for (name, kind) in [
            ("amdgpu_bl1", "raw"),
            ("nvidia_0", "raw"),
            ("wmi", "platform"),
        ] {
            fs::create_dir_all(folder.join(name)).unwrap();
            fs::write(folder.join(name).join("type"), format!("{kind}\n")).unwrap();
        }
        assert_eq!(backlight(&folder).as_deref(), Some("wmi"));
        fs::remove_dir_all(folder.join("wmi")).unwrap();
        assert_eq!(backlight(&folder).as_deref(), Some("amdgpu_bl1"));

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn knows_what_is_connected() {
        let folder = std::env::temp_dir().join(format!("rust-via-drm-{}", std::process::id()));
        assert!(connected(&folder).is_empty());
        for (name, status) in [("card1-eDP-1", "connected"), ("card1-DP-2", "disconnected")] {
            fs::create_dir_all(folder.join(name)).unwrap();
            fs::write(folder.join(name).join("status"), format!("{status}\n")).unwrap();
        }
        fs::create_dir(folder.join("card1")).unwrap();
        assert_eq!(connected(&folder), ["eDP-1"]);
        assert!(is_built_in("eDP-1") && !is_built_in("DP-2"));
        fs::remove_dir_all(&folder).unwrap();
    }
}
