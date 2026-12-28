//! What becomes of a text when it is typed again, with the engine that follows the keys.

use std::cell::{Cell, RefCell};

use super::*;
use crate::actions::{Act, Action};
use crate::engine::Step;
use crate::keys::{self, Mods};
use crate::profiles::{Binding, Config, When};
use crate::text::Change;

const US: &str = "`1234567890-=qwertyuiop[]\\asdfghjkl;'zxcvbnm,./ \
                  ~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?";
const RUSSIAN: &str = "ё1234567890-=йцукенгшщзхъ\\фывапролджэячсмитьбю. \
                       Ё!\"№;%:?*()_+ЙЦУКЕНГШЩЗХЪ/ФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,";
/// `;` and `:` are accents.
const GREEK: &str = "`1234567890-=;ςερτυθιοπ[]\\ασδφγηξκλ΄'ζχψωβνμ,./ \
                     ~!@#$%^&*()_+:΅ΕΡΤΥΘΙΟΠ{}|ΑΣΔΦΓΗΞΚΛ¨\"ΖΧΨΩΒΝΜ<>?";
/// So are the ones next to Backspace and the one left of 1.
const GERMAN: &str = "^1234567890ß´qwertzuiopü+#asdfghjklöäyxcvbnm,.- \
                      °!\"§$%&/()=?`QWERTZUIOPÜ*'ASDFGHJKLÖÄYXCVBNM;:_";

/// A layout by what it writes where a US keyboard writes `US`.
fn writing(texts: &str, accents: &str) -> Writing {
    let [plain, shifted] = halves(texts);
    let [keys, _] = halves(US);
    let letter = |c: char| Letter {
        text: c.into(),
        is_accent: accents.contains(c),
    };
    let both = plain
        .iter()
        .zip(shifted)
        .map(|(a, b)| [letter(*a), letter(b)]);
    let keys = keys.into_iter().map(|c| keys::ascii(c).unwrap().0);
    keys.zip(both).collect()
}

fn halves(texts: &str) -> [Vec<char>; 2] {
    let mut halves = texts.split(' ').map(|half| half.chars().collect());
    let halves = [(); 2].map(|()| halves.next().unwrap());
    assert!(
        halves.iter().all(|half: &Vec<char>| half.len() == 47),
        "{texts}"
    );
    halves
}

/// A computer with an app in front, which writes what the keys say in the layout in use.
struct World {
    layouts: Vec<(Layout, Option<Writing>)>,
    now: Cell<usize>,
    text: RefCell<String>,
    accent: RefCell<Option<String>>,
    shift: Cell<bool>,
    caps: Cell<bool>,
    /// The app stays with its layout.
    stubborn: bool,
    /// An input method is on.
    composes: bool,
    /// Happens while the app changes to another layout.
    meanwhile: Option<fn(&Desk)>,
}

struct Desk {
    world: World,
    engine: Mutex<Engine>,
}

impl System for Desk {
    fn layouts(&self) -> Result<Layouts> {
        let all = self.world.layouts.iter().map(|(layout, _)| layout.clone());
        Ok(Layouts {
            all: all.collect(),
            now: Some(self.world.now.get()),
        })
    }

    fn writing(&self, layout: &Layout) -> Option<Writing> {
        let mut all = self.world.layouts.iter();
        all.find(|(known, _)| known == layout)?.1.clone()
    }

    fn composes(&self, _: &Layout) -> bool {
        self.world.composes
    }

    fn switch(&self, to: &Layout) -> Result<()> {
        ensure!(!self.world.stubborn, "the app stays with its layout");
        self.use_layout(to.id as usize);
        if let Some(happens) = self.world.meanwhile {
            happens(self);
        }
        Ok(())
    }
}

impl Desk {
    fn new(layouts: &[&str]) -> Self {
        let known = |name: &str| match name {
            "US" => Some(writing(US, "")),
            "Russian" => Some(writing(RUSSIAN, "")),
            "Greek" => Some(writing(GREEK, "΄΅¨")),
            "German" => Some(writing(GERMAN, "^´`")),
            _ => None,
        };
        let layouts = layouts.iter().enumerate().map(|(at, name)| {
            let (id, name) = (at as u64, name.to_string());
            (Layout { id, name }, known(layouts[at]))
        });
        let mut config = Config::default();
        config.profiles[0].bindings = vec![Binding {
            trigger: "Ctrl+F1".into(),
            action: Action::Text,
            value: "retype".into(),
            when: When::Press,
            enabled: true,
        }];
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        engine.look_at_layout(Some(0), Instant::now());
        Self {
            world: World {
                layouts: layouts.collect(),
                now: Cell::default(),
                text: RefCell::default(),
                accent: RefCell::default(),
                shift: Cell::default(),
                caps: Cell::default(),
                stubborn: false,
                composes: false,
                meanwhile: None,
            },
            engine: Mutex::new(engine),
        }
    }

    fn use_layout(&self, at: usize) {
        self.world.now.set(at);
        lock(&self.engine).look_at_layout(Some(at as u64), Instant::now());
    }

    fn text(&self) -> String {
        self.world.text.borrow().clone()
    }

    /// A key arrives at the app.
    fn arrive(&self, key: Key, press: Press) {
        let world = &self.world;
        if key.modifier() == Some(Mods::SHIFT) {
            world.shift.set(press != Press::Up);
        }
        if press == Press::Up || key.modifier().is_some() {
            return;
        }
        let mut text = world.text.borrow_mut();
        let mut accent = world.accent.borrow_mut();
        match key {
            Key::CAPS => world.caps.set(!world.caps.get()),
            Key::BACKSPACE => _ = text.pop(),
            Key::SPACE => text.push(' '),
            _ => {
                let writing = world.layouts[world.now.get()].1.as_ref().unwrap();
                let shift = world.shift.get() != (world.caps.get() && has_capital(writing, key));
                let letter = letter_of(writing, (key, shift)).unwrap();
                match accent.take() {
                    None if letter.is_accent => *accent = Some(letter.text.clone()),
                    None => text.push_str(&letter.text),
                    Some(mark) => match put_on(&mark, letter.text.chars().next().unwrap()) {
                        Some(both) => text.push(both),
                        None => *text += &format!("{mark}{}", letter.text),
                    },
                }
            }
        }
    }

    fn key(&self, key: Key, press: Press) -> Vec<Step> {
        let steps = lock(&self.engine).on_key(key, press == Press::Down, Instant::now());
        if steps.is_none() {
            self.arrive(key, press);
        }
        steps.unwrap_or_default()
    }

    fn tap(&self, key: Key) {
        self.key(key, Press::Down);
        self.key(key, Press::Up);
    }

    /// The user presses the keys that write this on a US keyboard.
    fn type_keys(&self, keys: &str) -> &Self {
        for c in keys.chars() {
            let (key, shift) = keys::ascii(c).unwrap();
            if shift {
                self.key(Key::LSHIFT, Press::Down);
            }
            self.tap(key);
            if shift {
                self.key(Key::LSHIFT, Press::Up);
            }
        }
        // Somebody looks now and then.
        self.use_layout(self.world.now.get());
        self
    }

    /// Presses the hotkey, and does what it asks for.
    fn again(&self) -> Result<bool> {
        self.key(Key::LCTRL, Press::Down);
        let steps = self.key(Key::parse("F1").unwrap(), Press::Down);
        let lifted = Step::Key(Key::LCTRL, Press::Up);
        assert_eq!(steps[0], lifted, "Ctrl would make them shortcuts");
        let Some(Step::Later(later)) = steps.get(1) else {
            panic!("not left to the worker: {steps:?}");
        };
        assert_eq!(later[0], Step::Act(Act::Text(Change::Retype)));
        let done = last_word(self, &self.engine, |key, press| self.arrive(key, press));
        self.key(Key::parse("F1").unwrap(), Press::Up);
        self.key(Key::LCTRL, Press::Up);
        done
    }
}

#[test]
fn types_the_last_word_in_the_other_layout_and_back() {
    let desk = Desk::new(&["US", "Russian"]);
    desk.type_keys("Say Ghbdtn");
    assert!(desk.again().unwrap());
    assert_eq!(
        (desk.text(), desk.world.now.get()),
        ("Say Привет".into(), 1)
    );
    assert!(desk.again().unwrap());
    assert_eq!(
        (desk.text(), desk.world.now.get()),
        ("Say Ghbdtn".into(), 0)
    );
    // The user goes on where it was right, and it is still one word.
    desk.again().unwrap();
    desk.type_keys("bot~");
    assert_eq!(desk.text(), "Say ПриветищеЁ");
    desk.again().unwrap();
    assert_eq!(desk.text(), "Say Ghbdtnbot~");
    desk.type_keys(" ");
    assert!(!desk.again().unwrap(), "no word yet");
    assert_eq!(desk.text(), "Say Ghbdtnbot~ ");
}

#[test]
fn goes_through_all_layouts() {
    let desk = Desk::new(&["US", "Russian", "German"]);
    desk.type_keys("yes");
    let texts = [(); 4].map(|()| {
        desk.again().unwrap();
        desk.text()
    });
    assert_eq!(texts, ["нуы", "zes", "yes", "нуы"]);
}

#[test]
fn follows_a_user_who_has_switched_already() {
    let desk = Desk::new(&["US", "German", "Russian"]);
    desk.type_keys("ghbdtn");
    desk.use_layout(2);
    desk.again().unwrap();
    assert_eq!((desk.text(), desk.world.now.get()), ("привет".into(), 2));
}

#[test]
fn counts_letters_and_not_keys() {
    let desk = Desk::new(&["US", "Greek"]);
    // Two keys for one letter, also for a capital.
    desk.type_keys("a k;osme");
    desk.again().unwrap();
    assert_eq!(desk.text(), "a κόσμε");
    desk.again().unwrap();
    assert_eq!(desk.text(), "a k;osme");
    desk.type_keys(" ;Olo");
    desk.again().unwrap();
    assert_eq!(desk.text(), "a k;osme Όλο");
    desk.again().unwrap();
    assert_eq!(desk.text(), "a k;osme ;Olo");
}

#[test]
fn follows_corrections_of_letters_with_an_accent() {
    let desk = Desk::new(&["Greek", "US"]);
    let back = |times| (0..times).for_each(|_| desk.tap(Key::BACKSPACE));
    // The accent goes together with its letter.
    desk.type_keys("a k;o");
    back(1);
    desk.type_keys("a");
    assert_eq!(desk.text(), "α κα");
    desk.again().unwrap();
    assert_eq!(desk.text(), "α ka");
    desk.again().unwrap();
    assert_eq!(desk.text(), "α κα");

    desk.type_keys(" k;o");
    back(2);
    desk.type_keys("a");
    desk.again().unwrap();
    assert_eq!(desk.text(), "α κα a");
    // There, one was taken away for each key.
    desk.again().unwrap();
    assert_eq!(desk.text(), "α κα α");

    // Nothing is left of it.
    desk.type_keys(" k;o");
    back(2);
    assert!(!desk.again().unwrap());
    assert_eq!((desk.text(), desk.world.now.get()), ("α κα α ".into(), 0));
}

#[test]
fn passes_over_a_layout_that_is_listed_twice() {
    let mut desk = Desk::new(&["US", "Russian", "US"]);
    desk.type_keys("ghbdtn");
    let texts = [(); 3].map(|()| {
        desk.again().unwrap();
        desk.text()
    });
    assert_eq!(texts, ["привет", "ghbdtn", "привет"]);

    desk = Desk::new(&["US", "US"]);
    desk.type_keys("ghbdtn");
    let error = desk.again().unwrap_err().to_string();
    assert!(error.contains("only one keyboard layout"), "{error}");
}

#[test]
fn keeps_capitals_made_with_caps_lock() {
    let desk = Desk::new(&["US", "Russian"]);
    let caps = || desk.tap(Key::CAPS);
    caps();
    desk.type_keys("g");
    caps();
    desk.type_keys("hbdtn ");
    caps();
    // On all the time. It makes a capital of a letter that is no letter in the other layout.
    desk.type_keys(";e");
    desk.again().unwrap();
    assert_eq!(desk.text(), "Ghbdtn ЖУ");
    caps();
    desk.type_keys(" ");
    caps();
    desk.type_keys("g");
    caps();
    desk.type_keys("hbdtn");
    assert_eq!(desk.text(), "Ghbdtn ЖУ Привет");
    desk.again().unwrap();
    assert_eq!(desk.text(), "Ghbdtn ЖУ Ghbdtn");
}

#[test]
fn leaves_the_word_when_something_is_in_the_way() {
    let fails = |desk: &Desk, text: &str| {
        let error = desk.again().unwrap_err().to_string();
        assert_eq!((desk.text(), desk.world.now.get()), (text.into(), 0));
        assert!(text.is_empty() || !error.contains(text), "{error}");
        error
    };
    let desk = Desk::new(&["US"]);
    desk.type_keys("ghbdtn");
    assert!(fails(&desk, "ghbdtn").contains("only one keyboard layout"));

    let mut desk = Desk::new(&["US", "Russian"]);
    desk.world.stubborn = true;
    desk.type_keys("ghbdtn");
    assert_eq!(fails(&desk, "ghbdtn"), "the app stays with its layout");

    // An accent that goes on no letter is written in another way everywhere.
    let desk = Desk::new(&["German", "US"]);
    desk.type_keys("e=n");
    assert!(fails(&desk, "e´n").contains("uncertain how long"));

    let mut desk = Desk::new(&["US", "Russian"]);
    desk.world.composes = true;
    desk.type_keys("tieengs");
    assert!(fails(&desk, "tieengs").contains("an input method"));

    let desk = Desk::new(&["Japanese", "US"]);
    lock(&desk.engine).look_at_layout(Some(0), Instant::now());
    lock(&desk.engine).on_key(Key::C, true, Instant::now());
    assert!(fails(&desk, "").contains("write in \"Japanese\""));
}

#[test]
fn types_in_a_layout_that_puts_characters_together_itself() {
    let desk = Desk::new(&["US", "Japanese"]);
    desk.type_keys("Ka");
    let mut pressed = Vec::new();
    last_word(&desk, &desk.engine, |key, press| pressed.push((key, press))).unwrap();
    let typed: Vec<&str> = pressed.iter().map(|(key, _)| key.name()).collect();
    let back = ["BSPC"; 4];
    let ka = ["LSFT", "K", "K", "LSFT", "A", "A"];
    assert_eq!(typed, [&back[..], &ka].concat());
}

#[test]
fn erases_nothing_when_the_user_went_on() {
    let mut desk = Desk::new(&["US", "Russian"]);
    let types_on = |desk: &Desk| {
        desk.key(Key::LCTRL, Press::Up);
        desk.type_keys("a");
    };
    let goes_elsewhere = |desk: &Desk| lock(&desk.engine).set_app(Some("other".into()));
    for (happens, text) in [
        (types_on as fn(&Desk), "ghbdtnф"),
        (goes_elsewhere, "ghbdtn"),
    ] {
        desk.world.meanwhile = Some(happens);
        desk.use_layout(0);
        desk.type_keys(" ");
        desk.world.text.borrow_mut().clear();
        desk.type_keys("ghbdtn");
        assert!(desk.again().unwrap());
        assert_eq!(desk.text(), text);
    }
}

#[test]
fn writes_selected_text_as_in_the_other_layout() {
    let desk = Desk::new(&["US", "Russian"]);
    let changed = |text| {
        let text = selected(&desk, text).unwrap().unwrap();
        (text, desk.world.now.get())
    };
    assert_eq!(
        changed("Ghbdtn?\r\nrfr ltkf&"),
        ("Привет,\r\nкак дела?".into(), 1)
    );
    // Typed before the user switched.
    assert_eq!(changed("ghbdtn"), ("привет".into(), 1));
    assert_eq!(changed("Привет → 1"), ("Ghbdtn → 1".into(), 0));
    let error = selected(&desk, "漢字").unwrap_err().to_string();
    assert_eq!(
        error,
        "none of your keyboard layouts has keys for the selected text"
    );
    let line = selected(&desk, "ghbdtn\n").unwrap();
    assert_eq!(line, None, "nobody selected it");
    assert_eq!(desk.world.now.get(), 0, "no other layout either");

    let desk = Desk::new(&["US", "Greek"]);
    let changed = |text| selected(&desk, text).unwrap().unwrap();
    assert_eq!(changed("k;osme ;"), "κόσμε ΄");
    assert_eq!(changed("κόσμε Όλα"), "k;osme ;Ola");
    let one = Desk::new(&["US"]);
    assert!(selected(&one, "a").is_err());

    // Such as on Wayland.
    let silent = Desk::new(&["Unknown", "Other"]);
    let error = selected(&silent, "a").unwrap_err().to_string();
    assert_eq!(error, "nobody can tell what the keys write in \"Unknown\"");
}

#[test]
fn knows_which_letters_take_an_accent() {
    for (_, letters, both) in ACCENTS {
        assert_eq!(letters.chars().count(), both.chars().count(), "{both}");
        // One Backspace takes both away.
        assert!(both.chars().all(char::is_alphabetic));
    }
    assert_eq!(put_on("´", 'e'), Some('é'));
    assert_eq!(put_on("΄", 'Ω'), Some('Ώ'));
    assert_eq!(put_on("´", 'k'), None);
    assert_eq!(put_on("◌\u{323}", 'a'), None);
}
