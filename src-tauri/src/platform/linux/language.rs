//! The language the computer types in, what its keys write, and Caps Lock.

use std::fs;

use x11rb::connection::Connection as _;
use x11rb::protocol::xkb::{ConnectionExt as _, ID, KeySymMap, MapPart, VMod};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;
use xkeysym::Keysym;
use zbus::blocking::Connection;

use super::on_wayland;
use crate::platform::{Language, Legends, legends_by};

/// Tells which language is in use: Plasma does on the message bus, and X11 itself.
pub struct Languages {
    plasma: Option<Connection>,
    x11: Option<(RustConnection, Window)>,
}

impl Languages {
    pub fn new() -> Self {
        Self {
            plasma: Connection::session().ok(),
            x11: connect(),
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

/// X11 with its part about keyboards. Wayland's stand-in for it does not follow the layout.
fn connect() -> Option<(RustConnection, Window)> {
    if on_wayland() {
        return None;
    }
    let (connection, root) = super::screen::x11::connect().ok()?;
    connection.xkb_use_extension(1, 0).ok()?.reply().ok()?;
    Some((connection, root))
}

/// What the keys write with the layout in use. Wayland tells that only the window that has
/// the keys, so there it is not known.
pub fn legends() -> Option<Legends> {
    let (connection, _) = connect()?;
    let keyboard = ID::USE_CORE_KBD.into();
    let group = connection.xkb_get_state(keyboard).ok()?.reply().ok()?.group;
    let (first, last) = (
        connection.setup().min_keycode,
        connection.setup().max_keycode,
    );
    // Only what each key writes: of everything else none.
    let none = VMod::default();
    let asked = connection.xkb_get_map(
        keyboard,
        MapPart::KEY_SYMS,
        MapPart::default(),
        0,
        0,
        first,
        last - first + 1,
        0,
        0,
        0,
        0,
        none,
        0,
        0,
        0,
        0,
        0,
        0,
    );
    let map = asked.ok()?.reply().ok()?;
    let (first, keys) = (usize::from(map.first_key_sym), map.map.syms_rtrn?);
    let group = usize::from(u8::from(group));
    Some(legends_by(|key, shift| {
        /// X11 counts keys from here.
        const FIRST: usize = 8;
        let at = (usize::from(key.evdev()) + FIRST).checked_sub(first)?;
        write(keys.get(at)?, group, shift)
    }))
}

/// What a key writes, given what it does for each layout and with each combination of Shift
/// and AltGr: first by itself, then with Shift.
fn write(key: &KeySymMap, group: usize, shift: bool) -> Option<String> {
    // A key that is the same in every layout has one.
    let groups = usize::from(key.group_info & 0x0F).max(1);
    let width = usize::from(key.width);
    let level = usize::from(shift).min(width.saturating_sub(1));
    let &symbol = key.syms.get(group % groups * width + level)?;
    let accent = symbol.checked_sub(0xFE50);
    let accent = accent.and_then(|at| ACCENTS.get(at as usize));
    let text = accent.map(|accent| accent.to_string());
    text.or_else(|| Keysym::new(symbol).key_char().map(String::from))
}

/// Of the keys that put an accent on the next letter, in X11's order from `dead_grave` on.
/// The last ones have none that stands by itself.
const ACCENTS: [&str; 19] = [
    "`",
    "´",
    "^",
    "~",
    "¯",
    "˘",
    "˙",
    "¨",
    "˚",
    "˝",
    "ˇ",
    "¸",
    "˛",
    "ͺ",
    "゛",
    "゜",
    "◌\u{323}",
    "◌\u{309}",
    "◌\u{31b}",
];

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

    #[test]
    fn tells_what_a_key_writes() {
        let key = |group_info, width, syms: &[u32]| KeySymMap {
            kt_index: [0; 4],
            group_info,
            width,
            syms: syms.to_vec(),
        };
        // The key left of 1 in US, German and Czech, with AltGr as well in German.
        let caret = [0x60, 0x7E, 0, 0, 0xFE52, 0xB0, 0x2032, 0x2033];
        let caret = key(2, 4, &caret);
        let both = |key: &KeySymMap, group| [false, true].map(|shift| write(key, group, shift));
        let texts = |a: &str, b: &str| [a, b].map(|text| Some(text.to_owned()));
        assert_eq!(both(&caret, 0), texts("`", "~"));
        assert_eq!(both(&caret, 1), texts("^", "°"));
        // Letters outside Latin 1 have numbers of their own, or those of Unicode.
        assert_eq!(both(&key(1, 2, &[0x1EC, 0x1CC]), 3), texts("ě", "Ě"));
        assert_eq!(both(&key(1, 2, &[0x6C6, 0x6E6]), 0), texts("ф", "Ф"));
        assert_eq!(both(&key(1, 2, &[0x1001E9E, 0x20AC]), 0), texts("ẞ", "€"));
        assert_eq!(both(&key(1, 1, &[0x20]), 0), texts(" ", " "));
        assert_eq!(both(&key(0, 0, &[]), 0), [None, None]);
        assert_eq!(write(&key(1, 1, &[0xFFE1]), 0, false), None, "Shift itself");
    }
}
