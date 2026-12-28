//! Keys by their QMK names (`KC_ENT`, or just `ENT`) and their codes on each
//! platform. A key is a physical position, as on the keyboard itself.

/// A key, identified by its QMK basic keycode (the USB HID usage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub u8);

/// Held modifiers, as a bit set. Left and right count the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Mods(pub u8);

impl Mods {
    pub const CTRL: Mods = Mods(1);
    pub const SHIFT: Mods = Mods(2);
    pub const ALT: Mods = Mods(4);
    pub const WIN: Mods = Mods(8);
    const NAMES: [(&str, Mods); 8] = [
        ("CTRL", Mods::CTRL),
        ("SHIFT", Mods::SHIFT),
        ("ALT", Mods::ALT),
        ("WIN", Mods::WIN),
        ("META", Mods::WIN),
        ("SUPER", Mods::WIN),
        ("GUI", Mods::WIN),
        ("CMD", Mods::WIN),
    ];

    pub fn parse(name: &str) -> Option<Mods> {
        let name = name.trim().to_ascii_uppercase();
        Self::NAMES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, m)| *m)
    }

    pub fn with(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
}

impl Key {
    pub const C: Key = Key(0x06);
    pub const V: Key = Key(0x19);
    pub const INSERT: Key = Key(0x49);
    pub const SPACE: Key = Key(0x2C);
    pub const CAPS: Key = Key(0x39);
    pub const LCTRL: Key = Key(0xE0);
    pub const LSHIFT: Key = Key(0xE1);
    #[cfg(target_os = "linux")]
    pub const RCTRL: Key = Key(0xE4);
    #[cfg(any(windows, test))]
    pub const ENTER: Key = Key(0x28);
    pub const BACKSPACE: Key = Key(0x2A);
    #[cfg(windows)]
    pub const TAB: Key = Key(0x2B);

    /// Parses `KC_ENT`, `ent` or `ENTER`.
    pub fn parse(name: &str) -> Option<Key> {
        let name = name.trim().to_ascii_uppercase();
        let name = name.strip_prefix("KC_").unwrap_or(&name);
        KEYS.iter()
            .find(|entry| entry.1.contains(&name))
            .map(|entry| Key(entry.0))
    }

    /// The modifier this key is, if any.
    pub fn modifier(self) -> Option<Mods> {
        (0xE0..=0xE7)
            .contains(&self.0)
            .then(|| Mods(1 << ((self.0 - 0xE0) % 4)))
    }

    /// Whether it turns something on and off, such as Caps Lock.
    pub fn is_lock(self) -> bool {
        matches!(self.0, 0x39 | 0x47 | 0x53)
    }

    /// Whether it is pressed in the middle of typing: what writes, and Tab, Enter,
    /// Backspace, Delete and the arrows.
    pub fn is_for_typing(self) -> bool {
        const ESC: u8 = 0x29;
        let writes = matches!(self.0, 0x04..=0x38 | 0x54..=0x64 | 0x67 | 0x85..=0x8B);
        writes && self.0 != ESC || matches!(self.0, 0x4C | 0x4F..=0x52)
    }

    /// Whether it writes something that depends on the layout. The keypad's do not count.
    pub fn writes(self) -> bool {
        matches!(self.0, 0x04..=0x27 | 0x2D..=0x38 | 0x64 | 0x87 | 0x89)
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn from_evdev(code: u16) -> Option<Key> {
        KEYS.iter().find(|e| e.2 == code).map(|e| Key(e.0))
    }

    #[cfg(any(windows, test))]
    /// From a Windows scan code; extended keys carry a 0xE0 prefix (0xE04B).
    pub fn from_scan_code(code: u16) -> Option<Key> {
        // The keyboard hook counts right Shift among them, although it has no prefix.
        let code = if code == 0xE036 { 0x36 } else { code };
        KEYS.iter().find(|e| e.3 == code).map(|e| Key(e.0))
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn evdev(self) -> u16 {
        self.entry().map_or(0, |e| e.2)
    }

    #[cfg(any(windows, test))]
    pub fn scan_code(self) -> u16 {
        self.entry().map_or(0, |e| e.3)
    }

    /// Its short name.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        self.entry().map_or("?", |entry| entry.1[0])
    }

    fn entry(self) -> Option<&'static Entry> {
        KEYS.iter().find(|e| e.0 == self.0)
    }
}

#[cfg(target_os = "linux")]
/// Every key the app knows.
pub fn all() -> impl Iterator<Item = Key> {
    KEYS.iter().map(|entry| Key(entry.0))
}

/// The keys that write something else in each layout.
pub fn writing() -> impl Iterator<Item = Key> {
    KEYS.iter()
        .map(|entry| Key(entry.0))
        .filter(|key| key.writes())
}

/// The character a key types on a US layout, if any; the opposite of `ascii`.
pub fn typed(key: Key, shift: bool) -> Option<char> {
    // In the order of the keycodes from A on; 0 for keys that type nothing.
    const PLAIN: &[u8] = b"abcdefghijklmnopqrstuvwxyz1234567890\0\0\0\0 -=[]\\0;'`,./";
    const SHIFTED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()\0\0\0\0 _+{}|\0:\"~<>?";
    let typed = if shift { SHIFTED } else { PLAIN };
    let place = usize::from(key.0.checked_sub(4)?);
    typed
        .get(place)
        .filter(|c| **c != 0)
        .map(|c| char::from(*c))
}

#[cfg(any(target_os = "linux", test))]
/// Keys pressed to type an ASCII character on a US layout, as QMK's send_string does.
pub fn ascii(c: char) -> Option<(Key, bool)> {
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    const PLAIN: &str = "`1234567890-=[]\\;',./";
    let (c, shift) = match SHIFTED.find(c) {
        Some(i) => (PLAIN.as_bytes()[i] as char, true),
        None if c.is_ascii_uppercase() => (c.to_ascii_lowercase(), true),
        None => (c, false),
    };
    let name = match c {
        ' ' => "SPC",
        '\n' => "ENT",
        '\t' => "TAB",
        '`' => "GRV",
        '-' => "MINS",
        '=' => "EQL",
        '[' => "LBRC",
        ']' => "RBRC",
        '\\' => "BSLS",
        ';' => "SCLN",
        '\'' => "QUOT",
        ',' => "COMM",
        '.' => "DOT",
        '/' => "SLSH",
        c if c.is_ascii_alphanumeric() => return Key::parse(&c.to_string()).map(|k| (k, shift)),
        _ => return None,
    };
    Key::parse(name).map(|key| (key, shift))
}

/// QMK keycode, names (canonical first), Linux evdev code, Windows scan code.
type Entry = (u8, &'static [&'static str], u16, u16);

#[rustfmt::skip]
const KEYS: &[Entry] = &[
    (0x04, &["A"], 30, 0x1E), (0x05, &["B"], 48, 0x30), (0x06, &["C"], 46, 0x2E),
    (0x07, &["D"], 32, 0x20), (0x08, &["E"], 18, 0x12), (0x09, &["F"], 33, 0x21),
    (0x0A, &["G"], 34, 0x22), (0x0B, &["H"], 35, 0x23), (0x0C, &["I"], 23, 0x17),
    (0x0D, &["J"], 36, 0x24), (0x0E, &["K"], 37, 0x25), (0x0F, &["L"], 38, 0x26),
    (0x10, &["M"], 50, 0x32), (0x11, &["N"], 49, 0x31), (0x12, &["O"], 24, 0x18),
    (0x13, &["P"], 25, 0x19), (0x14, &["Q"], 16, 0x10), (0x15, &["R"], 19, 0x13),
    (0x16, &["S"], 31, 0x1F), (0x17, &["T"], 20, 0x14), (0x18, &["U"], 22, 0x16),
    (0x19, &["V"], 47, 0x2F), (0x1A, &["W"], 17, 0x11), (0x1B, &["X"], 45, 0x2D),
    (0x1C, &["Y"], 21, 0x15), (0x1D, &["Z"], 44, 0x2C),
    (0x1E, &["1"], 2, 0x02), (0x1F, &["2"], 3, 0x03), (0x20, &["3"], 4, 0x04),
    (0x21, &["4"], 5, 0x05), (0x22, &["5"], 6, 0x06), (0x23, &["6"], 7, 0x07),
    (0x24, &["7"], 8, 0x08), (0x25, &["8"], 9, 0x09), (0x26, &["9"], 10, 0x0A),
    (0x27, &["0"], 11, 0x0B),
    (0x28, &["ENT", "ENTER"], 28, 0x1C),
    (0x29, &["ESC", "ESCAPE"], 1, 0x01),
    (0x2A, &["BSPC", "BACKSPACE"], 14, 0x0E),
    (0x2B, &["TAB"], 15, 0x0F),
    (0x2C, &["SPC", "SPACE"], 57, 0x39),
    (0x2D, &["MINS", "MINUS"], 12, 0x0C),
    (0x2E, &["EQL", "EQUAL"], 13, 0x0D),
    (0x2F, &["LBRC", "LEFT_BRACKET"], 26, 0x1A),
    (0x30, &["RBRC", "RIGHT_BRACKET"], 27, 0x1B),
    // The ISO key left of Enter sends the same code as backslash.
    (0x31, &["BSLS", "BACKSLASH", "NUHS", "NONUS_HASH"], 43, 0x2B),
    (0x33, &["SCLN", "SEMICOLON"], 39, 0x27),
    (0x34, &["QUOT", "QUOTE"], 40, 0x28),
    (0x35, &["GRV", "GRAVE"], 41, 0x29),
    (0x36, &["COMM", "COMMA"], 51, 0x33),
    (0x37, &["DOT"], 52, 0x34),
    (0x38, &["SLSH", "SLASH"], 53, 0x35),
    (0x39, &["CAPS", "CAPS_LOCK"], 58, 0x3A),
    (0x3A, &["F1"], 59, 0x3B), (0x3B, &["F2"], 60, 0x3C), (0x3C, &["F3"], 61, 0x3D),
    (0x3D, &["F4"], 62, 0x3E), (0x3E, &["F5"], 63, 0x3F), (0x3F, &["F6"], 64, 0x40),
    (0x40, &["F7"], 65, 0x41), (0x41, &["F8"], 66, 0x42), (0x42, &["F9"], 67, 0x43),
    (0x43, &["F10"], 68, 0x44), (0x44, &["F11"], 87, 0x57), (0x45, &["F12"], 88, 0x58),
    (0x46, &["PSCR", "PRINT_SCREEN"], 99, 0xE037),
    (0x47, &["SCRL", "SCROLL_LOCK"], 70, 0x46),
    (0x49, &["INS", "INSERT"], 110, 0xE052),
    (0x4A, &["HOME"], 102, 0xE047),
    (0x4B, &["PGUP", "PAGE_UP"], 104, 0xE049),
    (0x4C, &["DEL", "DELETE"], 111, 0xE053),
    (0x4D, &["END"], 107, 0xE04F),
    (0x4E, &["PGDN", "PAGE_DOWN"], 109, 0xE051),
    (0x4F, &["RGHT", "RIGHT"], 106, 0xE04D),
    (0x50, &["LEFT"], 105, 0xE04B),
    (0x51, &["DOWN"], 108, 0xE050),
    (0x52, &["UP"], 103, 0xE048),
    (0x53, &["NUM", "NUM_LOCK"], 69, 0xE045),
    (0x54, &["PSLS", "KP_SLASH"], 98, 0xE035),
    (0x55, &["PAST", "KP_ASTERISK"], 55, 0x37),
    (0x56, &["PMNS", "KP_MINUS"], 74, 0x4A),
    (0x57, &["PPLS", "KP_PLUS"], 78, 0x4E),
    (0x58, &["PENT", "KP_ENTER"], 96, 0xE01C),
    (0x59, &["P1", "KP_1"], 79, 0x4F), (0x5A, &["P2", "KP_2"], 80, 0x50),
    (0x5B, &["P3", "KP_3"], 81, 0x51), (0x5C, &["P4", "KP_4"], 75, 0x4B),
    (0x5D, &["P5", "KP_5"], 76, 0x4C), (0x5E, &["P6", "KP_6"], 77, 0x4D),
    (0x5F, &["P7", "KP_7"], 71, 0x47), (0x60, &["P8", "KP_8"], 72, 0x48),
    (0x61, &["P9", "KP_9"], 73, 0x49), (0x62, &["P0", "KP_0"], 82, 0x52),
    (0x63, &["PDOT", "KP_DOT"], 83, 0x53),
    (0x64, &["NUBS", "NONUS_BACKSLASH"], 86, 0x56),
    (0x65, &["APP", "APPLICATION"], 127, 0xE05D),
    (0x67, &["PEQL", "KP_EQUAL"], 117, 0x59),
    (0x68, &["F13"], 183, 0x64), (0x69, &["F14"], 184, 0x65), (0x6A, &["F15"], 185, 0x66),
    (0x6B, &["F16"], 186, 0x67), (0x6C, &["F17"], 187, 0x68), (0x6D, &["F18"], 188, 0x69),
    (0x6E, &["F19"], 189, 0x6A), (0x6F, &["F20"], 190, 0x6B), (0x70, &["F21"], 191, 0x6C),
    (0x71, &["F22"], 192, 0x6D), (0x72, &["F23"], 193, 0x6E), (0x73, &["F24"], 194, 0x76),
    (0x85, &["PCMM", "KP_COMMA"], 121, 0x7E),
    (0x87, &["INT1", "INTERNATIONAL_1"], 89, 0x73),
    (0x88, &["INT2", "INTERNATIONAL_2"], 93, 0x70),
    (0x89, &["INT3", "INTERNATIONAL_3"], 124, 0x7D),
    (0x8A, &["INT4", "INTERNATIONAL_4"], 92, 0x79),
    (0x8B, &["INT5", "INTERNATIONAL_5"], 94, 0x7B),
    (0xA8, &["MUTE", "AUDIO_MUTE"], 113, 0xE020),
    (0xA9, &["VOLU", "AUDIO_VOL_UP"], 115, 0xE030),
    (0xAA, &["VOLD", "AUDIO_VOL_DOWN"], 114, 0xE02E),
    (0xAB, &["MNXT", "MEDIA_NEXT_TRACK"], 163, 0xE019),
    (0xAC, &["MPRV", "MEDIA_PREV_TRACK"], 165, 0xE010),
    (0xAD, &["MSTP", "MEDIA_STOP"], 166, 0xE024),
    (0xAE, &["MPLY", "MEDIA_PLAY_PAUSE"], 164, 0xE022),
    (0xE0, &["LCTL", "LEFT_CTRL"], 29, 0x1D),
    (0xE1, &["LSFT", "LEFT_SHIFT"], 42, 0x2A),
    (0xE2, &["LALT", "LEFT_ALT"], 56, 0x38),
    (0xE3, &["LGUI", "LEFT_GUI", "LWIN", "LCMD"], 125, 0xE05B),
    (0xE4, &["RCTL", "RIGHT_CTRL"], 97, 0xE01D),
    (0xE5, &["RSFT", "RIGHT_SHIFT"], 54, 0x36),
    (0xE6, &["RALT", "RIGHT_ALT"], 100, 0xE038),
    (0xE7, &["RGUI", "RIGHT_GUI", "RWIN", "RCMD"], 126, 0xE05C),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_every_key_types() {
        for c in ' '..='~' {
            let (key, shift) = ascii(c).unwrap();
            assert_eq!(typed(key, shift), Some(c));
        }
        for name in ["ENT", "BSPC", "F1", "LEFT", "NUHS", "LSFT"] {
            let key = Key::parse(name).unwrap();
            assert_eq!(typed(key, false).filter(|c| *c != '\\'), None, "{name}");
        }
    }
    use std::collections::HashSet;

    #[test]
    fn every_code_and_name_is_unique() {
        let unique =
            |values: Vec<String>| values.len() == values.iter().collect::<HashSet<_>>().len();
        assert!(unique(KEYS.iter().map(|e| e.0.to_string()).collect()));
        assert!(unique(KEYS.iter().map(|e| e.2.to_string()).collect()));
        assert!(unique(KEYS.iter().map(|e| e.3.to_string()).collect()));
        assert!(unique(
            KEYS.iter()
                .flat_map(|e| e.1.iter().map(|n| n.to_string()))
                .collect()
        ));
    }

    #[test]
    fn parses_names_with_or_without_prefix() {
        assert_eq!(Key::parse("KC_ENT"), Some(Key(0x28)));
        assert_eq!(Key::parse(" enter "), Some(Key(0x28)));
        assert_eq!(Key::parse("kc_a"), Some(Key(0x04)));
        assert_eq!(Key::parse("NOPE"), None);
        let named = ["C", "V", "INS", "SPC", "CAPS", "LCTL", "LSFT"];
        let known = [
            Key::C,
            Key::V,
            Key::INSERT,
            Key::SPACE,
            Key::CAPS,
            Key::LCTRL,
            Key::LSHIFT,
        ];
        assert_eq!(named.map(|name| Key::parse(name).unwrap()), known);
    }

    #[test]
    fn converts_platform_codes_both_ways() {
        for &(qmk, _, evdev, scan) in KEYS {
            assert_eq!(Key::from_evdev(evdev), Some(Key(qmk)));
            assert_eq!(Key::from_scan_code(scan), Some(Key(qmk)));
            assert_eq!(Key::from_scan_code(0xE036), Key::parse("RSFT"));
            assert_eq!((Key(qmk).evdev(), Key(qmk).scan_code()), (evdev, scan));
        }
        assert_eq!(Key(0x01).evdev(), 0);
    }

    #[test]
    fn knows_modifiers() {
        assert_eq!(Key::parse("LCTL").unwrap().modifier(), Some(Mods::CTRL));
        assert_eq!(Key::parse("RSFT").unwrap().modifier(), Some(Mods::SHIFT));
        assert_eq!(Key::parse("RALT").unwrap().modifier(), Some(Mods::ALT));
        assert_eq!(Key::parse("LGUI").unwrap().modifier(), Some(Mods::WIN));
        assert_eq!(Key::parse("A").unwrap().modifier(), None);
        assert_eq!(Mods::parse("super"), Some(Mods::WIN));
        assert_eq!(Mods::CTRL.with(Mods::ALT), Mods(5));
    }

    #[test]
    fn tells_what_keys_are_for() {
        let all = |names: &str, is: fn(Key) -> bool| {
            let mut names = names.split(' ');
            names.all(|name| is(Key::parse(name).unwrap()))
        };
        assert!(all(
            "A 0 SPC TAB ENT BSPC SLSH P0 LEFT DEL INT1",
            Key::is_for_typing
        ));
        assert!(all("ESC CAPS F1 HOME F13 APP MUTE LCTL", |key| !key
            .is_for_typing()));
        assert!(all("CAPS NUM SCRL", Key::is_lock) && !all("A", Key::is_lock));
    }

    #[test]
    fn types_ascii_on_a_us_layout() {
        let key = |name| Key::parse(name).unwrap();
        assert_eq!(ascii('a'), Some((key("A"), false)));
        assert_eq!(ascii('A'), Some((key("A"), true)));
        assert_eq!(ascii('7'), Some((key("7"), false)));
        assert_eq!(ascii('&'), Some((key("7"), true)));
        assert_eq!(ascii('?'), Some((key("SLSH"), true)));
        assert_eq!(ascii('"'), Some((key("QUOT"), true)));
        assert_eq!(ascii('\n'), Some((Key::ENTER, false)));
        assert_eq!(ascii(' '), Some((key("SPC"), false)));
        assert_eq!(ascii('é'), None);
    }
}
