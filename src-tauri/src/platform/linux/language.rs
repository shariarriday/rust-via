//! The language the computer types in, and Caps Lock.

use std::fs;

use x11rb::connection::Connection as _;
use x11rb::protocol::xkb::{ConnectionExt as _, ID};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;
use zbus::blocking::Connection;

use super::on_wayland;
use crate::platform::Language;

/// Tells which language is in use: Plasma does on the message bus, and X11 itself.
pub struct Languages {
    plasma: Option<Connection>,
    x11: Option<(RustConnection, Window)>,
}

impl Languages {
    pub fn new() -> Self {
        let x11 = || {
            let (connection, root) = super::screen::x11::connect().ok()?;
            connection.xkb_use_extension(1, 0).ok()?.reply().ok()?;
            Some((connection, root))
        };
        Self {
            plasma: Connection::session().ok(),
            x11: if on_wayland() { None } else { x11() },
        }
    }

    pub fn current(&mut self) -> Option<Language> {
        self.on_plasma().or_else(|| self.on_x11())
    }

    fn on_plasma(&self) -> Option<Language> {
        let ask = |question| {
            let service = Some("org.kde.keyboard");
            let interface = Some("org.kde.KeyboardLayouts");
            let bus = self.plasma.as_ref()?;
            bus.call_method(service, "/Layouts", interface, question, &())
                .ok()
        };
        let now: u32 = ask("getLayout")?.body().deserialize().ok()?;
        let all: Vec<(String, String, String)> =
            ask("getLayoutsList")?.body().deserialize().ok()?;
        let (code, _, name) = all.into_iter().nth(now as usize)?;
        Some(Language { code, name })
    }

    fn on_x11(&self) -> Option<Language> {
        let (connection, root) = self.x11.as_ref()?;
        let now = connection.xkb_get_state(ID::USE_CORE_KBD.into()).ok()?;
        let now = now.reply().ok()?.group;
        let rules = connection.intern_atom(false, b"_XKB_RULES_NAMES").ok()?;
        let rules = rules.reply().ok()?.atom;
        let names = connection
            .get_property(false, *root, rules, AtomEnum::STRING, 0, 1024)
            .ok()?;
        connection.flush().ok()?;
        let code = layout(&names.reply().ok()?.value, usize::from(u8::from(now)))?;
        Some(Language {
            name: code.to_uppercase(),
            code,
        })
    }
}

/// The layout in use, from texts that each end with a zero: rules, model, layouts
/// such as `us,de`, variants and options.
fn layout(rules: &[u8], group: usize) -> Option<String> {
    let layouts = rules.split(|&byte| byte == 0).nth(2)?;
    let layouts = std::str::from_utf8(layouts).ok()?;
    let layout = layouts.split(',').nth(group)?;
    (!layout.is_empty()).then(|| layout.to_owned())
}

/// The light for it is on, on any keyboard.
pub fn caps_lock() -> bool {
    let lights = fs::read_dir("/sys/class/leds")
        .into_iter()
        .flatten()
        .flatten();
    let caps = lights.filter(|light| light.file_name().to_string_lossy().ends_with("::capslock"));
    caps.filter_map(|light| fs::read_to_string(light.path().join("brightness")).ok())
        .any(|brightness| brightness.trim() != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_layout_in_use() {
        let rules = b"evdev\0pc105\0us,de\0,nodeadkeys\0grp:alt_shift_toggle\0";
        assert_eq!(layout(rules, 0).unwrap(), "us");
        assert_eq!(layout(rules, 1).unwrap(), "de");
        assert_eq!(layout(rules, 2), None);
        assert_eq!(layout(b"", 0), None);
    }
}
