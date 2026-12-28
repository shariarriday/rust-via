//! The layouts the computer can type in, what their keys write, and Caps Lock.

use std::time::Duration;
use std::{fs, iter};

use anyhow::{Context as _, Result, ensure};
use serde::Serialize;
use x11rb::connection::Connection as _;
use x11rb::protocol::xkb::{ConnectionExt as _, Group, ID, KeySymMap, MapPart, VMod};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ModMask, Window};
use x11rb::rust_connection::RustConnection;
use xkeysym::Keysym;
use zbus::Message;
use zbus::blocking::{Connection, connection};
use zbus::zvariant::DynamicType;

use super::on_wayland;
use crate::platform::background_command;
use crate::platform::layouts::{comes, legends_of, writing_by};
use crate::platform::{Language, Layout, Layouts, Legends, Letter, Writing};

/// Tells which language is in use: Plasma does on the message bus, and X11 itself.
pub struct Languages {
    plasma: Option<Connection>,
    x11: Option<(RustConnection, Window)>,
    /// What X11's layouts are called.
    names: String,
}

/// How long Plasma may take to answer. Whoever watches the app in front waits as well.
const PATIENCE: Duration = Duration::from_millis(500);

fn session() -> zbus::Result<Connection> {
    connection::Builder::session()?
        .method_timeout(PATIENCE)
        .build()
}

/// Every layout there is, and the place of the one in use.
type All = (Vec<Language>, usize);

impl Languages {
    pub fn new() -> Self {
        let names = "/usr/share/X11/xkb/rules/evdev.lst";
        Self {
            plasma: session().ok(),
            x11: connect(),
            names: fs::read_to_string(names).unwrap_or_default(),
        }
    }

    pub fn current(&mut self) -> Option<Language> {
        let (all, now) = self.all()?;
        all.into_iter().nth(now)
    }

    /// The layout in use, as its `Layout::id`.
    pub fn layout(&mut self) -> Option<u64> {
        self.place()
    }

    fn place(&self) -> Option<u64> {
        self.all().map(|(_, now)| now as u64)
    }

    fn all(&self) -> Option<All> {
        self.on_plasma().or_else(|| self.on_x11())
    }

    fn ask_plasma(&self, what: &str, with: &(impl Serialize + DynamicType)) -> Option<Message> {
        let service = Some("org.kde.keyboard");
        let interface = Some("org.kde.KeyboardLayouts");
        let bus = self.plasma.as_ref()?;
        bus.call_method(service, "/Layouts", interface, what, with)
            .ok()
    }

    /// `None` as well when Plasma leaves the layouts to X11.
    fn on_plasma(&self) -> Option<All> {
        let now = self.ask_plasma("getLayout", &())?;
        let now: u32 = now.body().deserialize().ok()?;
        let all = self.ask_plasma("getLayoutsList", &())?;
        let all: Vec<(String, String, String)> = all.body().deserialize().ok()?;
        let all = all.into_iter();
        let all: Vec<Language> = all.map(|(code, _, name)| Language { code, name }).collect();
        ((now as usize) < all.len()).then_some((all, now as usize))
    }

    fn on_x11(&self) -> Option<All> {
        let (connection, root) = self.x11.as_ref()?;
        let now = connection.xkb_get_state(ID::USE_CORE_KBD.into()).ok()?;
        let now = now.reply().ok()?.group;
        let rules = connection.intern_atom(false, b"_XKB_RULES_NAMES").ok()?;
        let rules = rules.reply().ok()?.atom;
        let found = connection
            .get_property(false, *root, rules, AtomEnum::STRING, 0, 1024)
            .ok()?;
        let all = layouts_in(&found.reply().ok()?.value).into_iter();
        let all = all.map(|(code, variant)| Language {
            name: name_in(&self.names, &code, &variant).unwrap_or_else(|| code.to_uppercase()),
            code,
        });
        let (all, now): (Vec<_>, _) = (all.collect(), usize::from(u8::from(now)));
        (now < all.len()).then_some((all, now))
    }

    /// Changes to the layout in this place.
    fn switch(&self, place: u8) -> Option<()> {
        if self.on_plasma().is_some() {
            return self.ask_plasma("setLayout", &u32::from(place)).map(drop);
        }
        let (connection, _) = self.x11.as_ref()?;
        let (keyboard, none) = (ID::USE_CORE_KBD.into(), ModMask::default());
        let asked = connection.xkb_latch_lock_state(
            keyboard,
            none,
            none,
            true,
            Group::from(place),
            none,
            false,
            0,
        );
        asked.ok()?.check().ok()
    }
}

/// The layouts the user has set up, by the names the desktop shows.
pub fn layouts() -> Result<Layouts> {
    let (all, now) = Languages::new().all().context(match on_wayland() {
        true => "this desktop does not let programs change the keyboard layout",
        false => "this computer does not tell its keyboard layouts",
    })?;
    let all = all.into_iter().zip(0..);
    Ok(Layouts {
        all: all
            .map(|(Language { name, .. }, id)| Layout { id, name })
            .collect(),
        now: Some(now),
    })
}

/// Changes to a layout and sees whether that worked. It goes for every app, unless Plasma is
/// set up to keep one for each.
pub fn use_layout(wanted: &Layout) -> Result<()> {
    let languages = Languages::new();
    let place = u8::try_from(wanted.id)?;
    let asked = languages.switch(place).is_some();
    ensure!(
        asked && comes(wanted, || languages.place()),
        "the desktop did not change to \"{}\"",
        wanted.name
    );
    Ok(())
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

/// What the keys write with the layout in use.
pub fn legends() -> Option<Legends> {
    let x11 = connect()?;
    let state = x11.0.xkb_get_state(ID::USE_CORE_KBD.into()).ok()?;
    let now = usize::from(u8::from(state.reply().ok()?.group));
    writing_in(&x11.0, now).map(legends_of)
}

/// What the keys write in a layout. Wayland tells that only the window that has the keys, so
/// there it is not known.
pub fn writing(layout: &Layout) -> Option<Writing> {
    writing_in(&connect()?.0, layout.id as usize)
}

/// Whether an input method puts characters together from what the keys write. The programs
/// for them are asked, which also have one for each plain layout.
pub fn composes(_: &Layout) -> bool {
    let programs = [
        ("fcitx5-remote", "-n"),
        ("fcitx-remote", "-n"),
        ("ibus", "engine"),
    ];
    programs.into_iter().any(|(program, what)| {
        let answer = background_command("timeout")
            .args(["1", program, what])
            .output()
            .ok()
            .filter(|answer| answer.status.success());
        answer.is_some_and(|answer| is_input_method(&String::from_utf8_lossy(&answer.stdout)))
    })
}

fn is_input_method(name: &str) -> bool {
    let plain = ["xkb:", "keyboard-", "fcitx-keyboard-"];
    let name = name.trim();
    !name.is_empty() && !plain.iter().any(|plain| name.starts_with(plain))
}

fn writing_in(connection: &RustConnection, group: usize) -> Option<Writing> {
    let keyboard = ID::USE_CORE_KBD.into();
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
    Some(writing_by(|key, shift| {
        /// X11 counts keys from here.
        const FIRST: usize = 8;
        let at = (usize::from(key.evdev()) + FIRST).checked_sub(first)?;
        write(keys.get(at)?, group, shift)
    }))
}

/// What a key writes, given what it does for each layout and with each combination of Shift
/// and AltGr: first by itself, then with Shift.
fn write(key: &KeySymMap, group: usize, shift: bool) -> Option<Letter> {
    // A key that is the same in every layout has one.
    let groups = usize::from(key.group_info & 0x0F).max(1);
    let width = usize::from(key.width);
    let level = usize::from(shift).min(width.saturating_sub(1));
    let &symbol = key.syms.get(group % groups * width + level)?;
    let accent = symbol.checked_sub(0xFE50);
    let accent = accent.and_then(|at| ACCENTS.get(at as usize));
    let text = match accent {
        Some(accent) => accent.to_string(),
        None => Keysym::new(symbol).key_char()?.into(),
    };
    let is_accent = accent.is_some();
    Some(Letter { text, is_accent })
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

/// The layouts and the variant of each, from texts that each end with a zero: rules, model,
/// layouts such as `us,de`, variants such as `,neo`, and options.
fn layouts_in(rules: &[u8]) -> Vec<(String, String)> {
    let mut texts = rules.split(|&byte| byte == 0).map(String::from_utf8_lossy);
    let layouts = texts.nth(2).unwrap_or_default();
    let variants = texts.next().unwrap_or_default();
    let variants = variants.split(',').chain(iter::repeat(""));
    let all = layouts.split(',').zip(variants);
    all.filter(|(layout, _)| !layout.is_empty())
        .map(|(layout, variant)| (layout.to_owned(), variant.to_owned()))
        .collect()
}

/// What a layout is called, from a list with lines such as `  de  German` below `! layout`
/// and `  neo  de: German (Neo 2)` below `! variant`.
fn name_in(list: &str, layout: &str, variant: &str) -> Option<String> {
    let (part, code) = match variant {
        "" => ("! layout", layout),
        _ => ("! variant", variant),
    };
    let mut lines = list.lines().skip_while(|line| *line != part).skip(1);
    let of = format!("{layout}: ");
    lines
        .by_ref()
        .take_while(|line| !line.starts_with('!'))
        .filter_map(|line| line.trim().split_once(char::is_whitespace))
        .filter(|(known, _)| *known == code)
        .find_map(|(_, name)| match variant {
            "" => Some(name.trim()),
            _ => name.trim().strip_prefix(&of),
        })
        .map(str::to_owned)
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
    fn finds_the_layouts() {
        let of = |rules: &[u8]| {
            let all = layouts_in(rules).into_iter();
            all.map(|(layout, variant)| format!("{layout} {variant}"))
                .collect::<Vec<_>>()
        };
        let rules = b"evdev\0pc105\0us,de\0,nodeadkeys\0grp:alt_shift_toggle\0";
        assert_eq!(of(rules), ["us ", "de nodeadkeys"]);
        assert_eq!(of(b"evdev\0pc105\0us,ru\0\0\0"), ["us ", "ru "]);
        assert!(of(b"evdev\0pc105\0\0\0\0").is_empty() && of(b"").is_empty());
    }

    #[test]
    fn names_layouts_as_desktops_do() {
        let list = "! model\n  us  Not this\n\n! layout\n  us              English (US)\n  \
                    ru              Russian\n\n! variant\n  intl            by: Belarusian (intl.)\n  \
                    intl            us: English (US, intl.)\n! option\n  ru  Nor this\n";
        let name = |layout, variant| name_in(list, layout, variant);
        assert_eq!(name("us", "").as_deref(), Some("English (US)"));
        assert_eq!(name("ru", "").as_deref(), Some("Russian"));
        assert_eq!(name("us", "intl").as_deref(), Some("English (US, intl.)"));
        assert_eq!((name("de", ""), name("ru", "intl")), (None, None));
    }

    #[test]
    fn tells_input_methods_from_layouts() {
        for name in ["Unikey", "pinyin\n", "libpinyin", "mozc-jp"] {
            assert!(is_input_method(name), "{name}");
        }
        for name in [
            "",
            "\n",
            "xkb:us::eng\n",
            "keyboard-us",
            "fcitx-keyboard-de",
        ] {
            assert!(!is_input_method(name), "{name:?}");
        }
    }

    #[test]
    #[ignore = "needs X11 with `setxkbmap us,ru,gr`; run it by hand with --ignored"]
    fn changes_the_layout_of_x11() {
        let all = layouts().unwrap();
        assert_eq!(all.names(), ["English (US)", "Russian", "Greek"]);
        for (layout, letter) in all.all.iter().zip(["g", "п", "γ"]).rev() {
            use_layout(layout).unwrap();
            let now = layouts().unwrap();
            assert_eq!(now.current(), Some(&*layout.name));
            let key = crate::keys::Key::parse("G").unwrap();
            assert_eq!(writing(layout).unwrap()[&key][0].text, letter);
            assert_eq!(legends().unwrap()[&key.0][0], letter);
        }
        // Accents have keys of their own in Greek.
        let accent = crate::keys::Key::parse("SCLN").unwrap();
        assert!(writing(&all.all[2]).unwrap()[&accent][0].is_accent);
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
        let both = |key: &KeySymMap, group| {
            [false, true].map(|shift| write(key, group, shift).map(|letter| letter.text))
        };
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
        let is_accent = |shift| write(&caret, 1, shift).unwrap().is_accent;
        assert!(is_accent(false) && !is_accent(true));
    }
}
