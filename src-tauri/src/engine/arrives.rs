//! What arrives at the computer when keys are pressed, let go and held together: whole
//! sequences, with a clock that only moves when told.

use std::collections::BTreeSet;

use super::*;
use crate::actions::Action;
use crate::last_word::Stroke;
use crate::profiles::{Binding, Config, Profile, When};
use crate::snippets::Snippet;
use crate::talk::Talk;
use crate::text::Change;

const MODIFIERS: [(Mods, &str); 4] = [
    (Mods::CTRL, "Ctrl+"),
    (Mods::SHIFT, "Shift+"),
    (Mods::ALT, "Alt+"),
    (Mods::WIN, "Win+"),
];

/// A keyboard, the engine and a computer.
struct Desk {
    engine: Engine,
    now: Instant,
    /// Keys the computer has down.
    down: BTreeSet<Key>,
    /// What it got, such as `Ctrl+C` for a key and `'hi'` for text.
    got: Vec<String>,
    /// Win or Alt until something else is pressed: letting go of it opens a menu.
    lone: Option<Key>,
    /// What the worker still has to do.
    todo: Vec<Step>,
}

fn config(bindings: &[(&str, When, Action, &str)]) -> Config {
    let bindings = bindings
        .iter()
        .map(|&(trigger, when, action, value)| Binding {
            trigger: trigger.into(),
            action,
            value: value.into(),
            when,
            enabled: true,
        });
    let mut config = Config::default();
    config.profiles[0].bindings = bindings.collect();
    config
}

impl Desk {
    fn new(bindings: &[(&str, When, Action, &str)]) -> Self {
        Self::with(&config(bindings))
    }

    fn with(config: &Config) -> Self {
        let mut engine = Engine::default();
        engine.set_profiles(config.compile().unwrap());
        Self {
            engine,
            now: Instant::now(),
            down: BTreeSet::new(),
            got: Vec::new(),
            lone: None,
            todo: Vec::new(),
        }
    }

    /// Plays such as `CAPS+ 50 T CAPS-`: a key that goes down, milliseconds, one that
    /// goes down and up, and one that comes up. Returns what arrived.
    fn play(&mut self, keys: &str) -> String {
        for word in keys.split_whitespace() {
            if let Ok(ms) = word.parse() {
                self.wait(ms);
            } else if let Some(name) = word.strip_suffix('+') {
                self.key(name, true);
            } else if let Some(name) = word.strip_suffix('-') {
                self.key(name, false);
            } else {
                self.key(word, true);
                self.key(word, false);
            }
        }
        mem::take(&mut self.got).join(" ")
    }

    fn wait(&mut self, ms: u64) {
        let end = self.now + Duration::from_millis(ms);
        while let Some(due) = self.engine.deadline().filter(|due| *due <= end) {
            self.now = self.now.max(due);
            let steps = self.engine.on_time(self.now);
            self.carry_out(steps);
        }
        self.now = end;
    }

    fn key(&mut self, name: &str, down: bool) {
        let key = Key::parse(name).unwrap();
        match self.engine.on_key(key, down, self.now) {
            Some(steps) => self.carry_out(steps),
            None if down => self.arrive(key, Press::Down),
            None => self.arrive(key, Press::Up),
        }
    }

    /// AltGr as Windows tells it: with a Ctrl ahead of it.
    fn alt_gr(&mut self, down: bool) {
        if !self.engine.keeps_ctrl_of_alt_gr(down) {
            let press = if down { Press::Down } else { Press::Up };
            self.arrive(Key::parse("LCTL").unwrap(), press);
        }
        self.key("RALT", down);
    }

    fn carry_out(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Key(key, press) => self.arrive(key, press),
                Step::Text(text) => self.note(&format!("'{text}'")),
                Step::Mask => self.lone = None,
                Step::Later(steps) => match &steps[..] {
                    [Step::Act(Act::Run(what))] => self.got.push(what.clone()),
                    [Step::Act(Act::Overlay(shown))] => self.got.push(format!("overlay {shown}")),
                    _ => self.todo.extend(steps),
                },
                Step::Playing(_) => {}
                step => panic!("{step:?} would keep the keys waiting"),
            }
        }
    }

    /// Has the worker go on until its next wait, or its end.
    fn work(&mut self) -> String {
        while !self.todo.is_empty() {
            match self.todo.remove(0) {
                Step::Wait(_) => break,
                step => self.carry_out(vec![step]),
            }
        }
        mem::take(&mut self.got).join(" ")
    }

    fn arrive(&mut self, key: Key, press: Press) {
        let modifier = key.modifier();
        if press == Press::Up {
            self.down.remove(&key);
            if self.lone.take() == Some(key) {
                self.got.push("menu".into());
            }
            return;
        }
        let opens = modifier.is_some_and(|m| m == Mods::WIN || m == Mods::ALT);
        self.lone = opens.then_some(key);
        if modifier.is_none() {
            self.note(key.name());
        }
        self.down.insert(key);
    }

    fn note(&mut self, what: &str) {
        let down = self.down.iter().filter_map(|key| key.modifier());
        let down = down.fold(Mods::default(), Mods::with);
        let names = MODIFIERS.iter().filter(|(m, _)| down.with(*m) == down);
        let names: String = names.map(|(_, name)| *name).collect();
        self.got.push(names + what);
    }

    /// Nothing is held any more, for anybody.
    fn is_clean(&self) -> bool {
        let engine = &self.engine;
        let done = engine.held.is_empty() && engine.leaders.is_empty() && engine.waiting.is_none();
        done && self.down.is_empty() && engine.microphone.held().is_none()
    }
}

const PRESS: When = When::Press;

#[test]
fn a_shortcut_acts_as_a_key_without_its_modifiers() {
    let mut desk = Desk::new(&[("Ctrl+Shift+F1", PRESS, Action::Remap, "ESC")]);
    assert_eq!(desk.play("LCTL+ LSFT+ F1+ 500 F1+ 30 F1+"), "ESC ESC ESC");
    // Held or not, they count again for whatever comes next.
    assert_eq!(
        desk.play("C F1- C F1 C"),
        "Ctrl+Shift+C Ctrl+Shift+C ESC Ctrl+Shift+C"
    );
    assert_eq!(desk.play("LSFT- C LCTL- C"), "Ctrl+C C");
    assert!(desk.is_clean());

    // Let go in the meantime, in either order.
    assert_eq!(
        desk.play("LCTL+ RSFT+ F1+ LCTL- F1- C RSFT- C"),
        "ESC Shift+C C"
    );
    assert_eq!(desk.play("LCTL+ RSFT+ F1+ LCTL- RSFT- F1- C"), "ESC C");
    assert!(desk.is_clean());
    // Pressed again, while the other key is still held.
    assert_eq!(
        desk.play("LCTL+ LSFT+ F1+ LCTL- LCTL+ C LCTL- LSFT- F1-"),
        "ESC Ctrl+Shift+C"
    );
    assert!(desk.is_clean());
}

#[test]
fn two_shortcuts_at_once_both_go_without_modifiers() {
    let mut desk = Desk::new(&[
        ("Ctrl+F1", PRESS, Action::Remap, "ESC"),
        ("Ctrl+F2", PRESS, Action::Remap, "TAB"),
        ("Alt+F1", PRESS, Action::Remap, "LSFT"),
    ]);
    assert_eq!(
        desk.play("LCTL+ F1+ F2+ F1- F2+ F2- C LCTL-"),
        "ESC TAB TAB Ctrl+C"
    );
    // One may act as a modifier itself.
    assert_eq!(desk.play("LALT+ F1+ C F1- C LALT-"), "Shift+Alt+C Alt+C");
    assert!(desk.is_clean());
}

#[test]
fn a_shortcut_works_again_while_its_modifier_is_held() {
    let mut desk = Desk::new(&[
        ("Ctrl+M", PRESS, Action::Macro, "hi"),
        ("CAPS", PRESS, Action::Remap, "LCTL"),
    ]);
    assert_eq!(desk.play("LCTL+ M M C LCTL- M"), "'hi' 'hi' Ctrl+C M");
    // The same for a key that acts as Ctrl.
    assert_eq!(desk.play("CAPS+ M CAPS+ M C CAPS- C"), "'hi' 'hi' Ctrl+C C");
    assert!(desk.is_clean());
}

#[test]
fn a_macro_that_takes_long_leaves_the_modifiers_to_other_keys() {
    let mut desk = Desk::new(&[
        ("Ctrl+M", PRESS, Action::Macro, "a{500}b{500}c"),
        ("Ctrl+F1", PRESS, Action::Remap, "ESC"),
    ]);
    assert_eq!(desk.play("LCTL+ M"), "");
    assert_eq!(desk.work(), "'a'");
    assert_eq!(
        desk.play("C C+ C+ C- F1 C"),
        "Ctrl+C Ctrl+C Ctrl+C ESC Ctrl+C"
    );
    assert_eq!(desk.work(), "'b'", "still without Ctrl");
    assert_eq!(desk.work(), "'c'");
    assert_eq!(desk.play("C"), "Ctrl+C");
    assert!(desk.down.contains(&Key::parse("LCTL").unwrap()));
    assert_eq!(desk.play("LCTL- C"), "C");
    assert!(desk.is_clean());

    // Let go while it plays: it stays up.
    desk.play("LCTL+ M LCTL-");
    assert_eq!(
        [desk.work(), desk.work(), desk.work()],
        ["'a'", "'b'", "'c'"]
    );
    assert_eq!(desk.play("C"), "C");
    assert!(desk.is_clean());
    // Or let go only after it.
    desk.play("LCTL+ M");
    assert_eq!(
        [desk.work(), desk.work(), desk.work()],
        ["'a'", "'b'", "'c'"]
    );
    assert_eq!(desk.play("LCTL- C"), "C");
    assert!(desk.is_clean());
}

#[test]
fn win_and_alt_never_open_a_menu() {
    let mut desk = Desk::new(&[
        ("Win+F1", PRESS, Action::Remap, "ESC"),
        ("Alt+F2", PRESS, Action::Macro, "hi"),
        ("Alt+F3", PRESS, Action::Macro, "a{500}b"),
        ("Win+F4", PRESS, Action::Run, "calc"),
        ("Win+CAPS+T", PRESS, Action::Run, "notes"),
    ]);
    assert_eq!(desk.play("LGUI+ F1 LGUI-"), "ESC");
    assert_eq!(desk.play("LGUI+ F1+ LGUI- F1-"), "ESC");
    assert_eq!(desk.play("LALT+ F2 LALT-"), "'hi'");
    assert_eq!(desk.play("LGUI+ F4 LGUI-"), "calc");
    assert_eq!(desk.play("LGUI+ CAPS+ T CAPS- LGUI-"), "notes");
    assert_eq!(desk.play("LALT+ F3"), "");
    assert_eq!([desk.work(), desk.work()], ["'a'", "'b'"]);
    assert_eq!(desk.play("LALT-"), "");
    assert_eq!(desk.play("LGUI+ LGUI-"), "menu", "by itself it does");
    assert!(desk.is_clean());
}

#[test]
fn a_key_that_does_nothing_is_gone_for_every_app() {
    let nothing = |trigger, when| (trigger, when, Action::Nothing, "");
    let mut desk = Desk::new(&[
        nothing("LGUI", PRESS),
        nothing("CAPS", PRESS),
        nothing("Alt+F4", PRESS),
        nothing("RALT", PRESS),
        ("Win+F1", PRESS, Action::Run, "calc"),
    ]);
    assert_eq!(desk.play("LGUI+ 500 LGUI+ LGUI- CAPS RALT"), "", "no menu");
    // Other keys come as if it were not held, and hotkeys with it do not work.
    assert_eq!(desk.play("LGUI+ E F1 LGUI- RGUI+ F1 RGUI-"), "E F1 calc");
    // The Alt that is held for one stays, and opens no menu either.
    assert_eq!(desk.play("LALT+ F4 TAB LALT-"), "Alt+TAB");
    assert_eq!(desk.play("LALT+ F4 LALT-"), "");
    assert!(desk.is_clean());

    // No Start menu, but the shortcuts of the Windows key: held, it is itself.
    let mut desk = Desk::new(&[
        nothing("LGUI", When::Tap),
        ("LGUI", When::Hold, Action::Remap, "LGUI"),
    ]);
    assert_eq!(
        desk.play("LGUI LGUI+ E LGUI- LGUI+ 300 D LGUI-"),
        "Win+E Win+D"
    );
    assert!(desk.is_clean());

    // Caps Lock that is only there to be held for others.
    let mut desk = Desk::new(&[nothing("CAPS", When::Tap), CAPS_T]);
    assert_eq!(desk.play("CAPS CAPS+ 300 T CAPS- CAPS+ 300 CAPS-"), "calc");
    assert!(desk.is_clean());
}

#[test]
fn alt_gr_leaves_no_ctrl_behind_when_it_does_nothing() {
    let mut desk = Desk::new(&[("RALT", PRESS, Action::Nothing, "")]);
    desk.alt_gr(true);
    desk.alt_gr(true);
    assert_eq!(desk.play("Q"), "Q");
    // It ends as it began, whatever changes meanwhile.
    desk.engine.set_resting(true);
    desk.alt_gr(true);
    desk.alt_gr(false);
    assert!(desk.is_clean());

    // Otherwise it is AltGr.
    for _ in 0..2 {
        desk.alt_gr(true);
        assert_eq!(desk.play("Q"), "Ctrl+Alt+Q");
        desk.engine.set_resting(false);
        desk.alt_gr(true);
        desk.alt_gr(false);
        assert!(desk.is_clean());
        desk = Desk::new(&[("LALT", PRESS, Action::Nothing, "")]);
    }
}

const CAPS_T: (&str, When, Action, &str) = ("CAPS+T", PRESS, Action::Run, "calc");
const SPACE_J: (&str, When, Action, &str) = ("SPACE+J", PRESS, Action::Run, "calc");

#[test]
fn caps_lock_can_be_held_for_another_key() {
    let mut desk = Desk::new(&[CAPS_T, ("CAPS+1", PRESS, Action::Remap, "F1")]);
    assert_eq!(desk.play("CAPS+ 50 T CAPS-"), "calc");
    assert_eq!(desk.play("CAPS+ 500 CAPS+ 30 T 50 T CAPS-"), "calc calc");
    assert_eq!(
        desk.play("CAPS+ T+ CAPS- 300 T- T"),
        "calc T",
        "let go first"
    );
    assert_eq!(desk.play("CAPS+ 1+ 500 1+ CAPS- 1-"), "F1 F1", "it repeats");
    // Without another key it is what it was, once, however long it is held.
    assert_eq!(desk.play("CAPS 300 CAPS+ 199 CAPS-"), "CAPS CAPS");
    assert_eq!(desk.play("CAPS+ 201 CAPS+ 900 CAPS-"), "CAPS");
    // Held for a key that does nothing with it, it does not switch.
    assert_eq!(desk.play("CAPS+ 300 X T CAPS-"), "X calc");
    // Typing goes on as ever.
    assert_eq!(desk.play("CAPS+ 50 X+ CAPS- X- T"), "CAPS X T");
    assert!(desk.is_clean());
}

#[test]
fn a_key_held_for_others_has_its_own_tap_hold_and_double_tap() {
    let mut desk = Desk::new(&[
        CAPS_T,
        ("CAPS", When::Tap, Action::Remap, "ESC"),
        ("CAPS", When::Hold, Action::Overlay, ""),
        ("CAPS", When::Double, Action::Run, "notes"),
    ]);
    assert_eq!(desk.play("CAPS 200"), "ESC");
    assert_eq!(desk.play("CAPS CAPS"), "notes");
    assert_eq!(
        desk.play("CAPS+ 300 T 500 T CAPS-"),
        "overlay true calc calc overlay false"
    );
    assert_eq!(
        desk.play("CAPS+ 50 T 300 T CAPS-"),
        "calc calc",
        "no need to show them"
    );
    assert_eq!(desk.play("CAPS+ 300 CAPS-"), "overlay true overlay false");
    assert!(desk.is_clean());

    // Held, it may be a modifier for all other keys.
    let mut desk = Desk::new(&[
        ("CAPS+T", PRESS, Action::Remap, "ESC"),
        ("CAPS", When::Hold, Action::Remap, "LCTL"),
        ("Ctrl+T", PRESS, Action::Run, "calc"),
    ]);
    assert_eq!(desk.play("CAPS+ 300 T C CAPS-"), "ESC Ctrl+C");
    assert_eq!(
        desk.play("CAPS+ 50 C T CAPS- LCTL+ T LCTL-"),
        "Ctrl+C ESC calc"
    );
    assert_eq!(desk.play("CAPS+ 50 T C CAPS-"), "ESC Ctrl+C");
    assert!(desk.is_clean());
}

#[test]
fn a_combination_can_be_tapped_and_held_too() {
    let mut desk = Desk::new(&[
        ("CAPS+T", When::Tap, Action::Run, "calc"),
        ("CAPS+T", When::Hold, Action::Run, "notes"),
        ("CAPS+U", When::Hold, Action::Run, "notes"),
    ]);
    assert_eq!(desk.play("CAPS+ T T+ 300 T- CAPS-"), "calc notes");
    assert_eq!(
        desk.play("CAPS+ U CAPS-"),
        "U",
        "nothing to do, so it is itself"
    );
    assert_eq!(desk.play("CAPS+ T+ CAPS- T-"), "calc");
    assert!(desk.is_clean());
}

#[test]
fn typing_fast_sets_nothing_off() {
    let mut desk = Desk::new(&[SPACE_J, ("A+S", PRESS, Action::Run, "notes")]);
    // The next key goes down before the last one is up, and everything keeps its order.
    assert_eq!(desk.play("SPC+ 60 J+ 60 SPC- 40 J-"), "SPC J");
    assert_eq!(
        desk.play("X+ 60 SPC+ 30 X- 40 J+ 30 SPC- 20 K+ J- K-"),
        "X SPC J K"
    );
    assert_eq!(desk.play("SPC+ 60 K+ 60 SPC- K-"), "SPC K");
    assert_eq!(
        desk.play("SPC+ 190 J+ 60 SPC- J-"),
        "SPC J",
        "late, but only for a moment"
    );
    assert_eq!(desk.play("M+ 80 A+ 50 M- 40 S+ 60 A- 30 S-"), "M A S");
    assert_eq!(desk.play("SPC+ 60 J+ 40 K+ 30 SPC- J- K-"), "SPC J K");
    assert_eq!(desk.play("SPC+ 50 LSFT+ 50 SPC- 30 J LSFT-"), "SPC Shift+J");
    assert_eq!(desk.play("SPC SPC 100 SPC"), "SPC SPC SPC");
    assert!(desk.is_clean());
}

#[test]
fn space_is_held_for_another_key_on_purpose() {
    let mut desk = Desk::new(&[SPACE_J, ("SPC+K", PRESS, Action::Remap, "DOWN")]);
    assert_eq!(desk.play("SPC+ 300 J SPC-"), "calc", "held long enough");
    assert_eq!(
        desk.play("SPC+ 60 J+ 50 J- 40 SPC-"),
        "calc",
        "pressed in the meantime"
    );
    assert_eq!(desk.play("SPC+ 60 J+ 200"), "calc", "both held");
    assert_eq!(desk.play("J- K+ 500 K+ K- SPC-"), "DOWN DOWN");
    assert_eq!(desk.play("SPC+ 60 K+ 40 J+ 20 K- J- SPC-"), "DOWN calc");
    // The timer may be late.
    desk.play("SPC+ 60 J+");
    desk.now += Duration::from_millis(201);
    assert_eq!(desk.play("SPC- J-"), "calc");
    // What it is not held for comes after it.
    assert_eq!(desk.play("SPC+ 300 X SPC- X"), "SPC X X");
    assert_eq!(desk.play("SPC+ 300 J X SPC-"), "calc X", "it was used");
    assert_eq!(desk.play("SPC+ 300 SPC-"), "SPC");
    assert!(desk.is_clean());
}

#[test]
fn space_that_shows_the_hotkeys_still_types() {
    let mut desk = Desk::new(&[SPACE_J, ("SPC", When::Hold, Action::Overlay, "")]);
    assert_eq!(desk.play("SPC+ 60 K+ 40 SPC- K-"), "SPC K");
    assert_eq!(desk.play("SPC+ 60 J+ 40 SPC- J-"), "SPC J");
    assert_eq!(
        desk.play("SPC+ 200 J SPC-"),
        "overlay true calc overlay false"
    );
    assert!(desk.is_clean());
}

#[test]
fn an_ordinary_key_joins_the_other_modifiers() {
    let mut desk = Desk::new(&[
        ("Ctrl+SPC+J", PRESS, Action::Remap, "DOWN"),
        ("Shift+CAPS+T", PRESS, Action::Run, "calc"),
    ]);
    assert_eq!(
        desk.play("LCTL+ SPC+ 300 J+ J- C SPC- LCTL-"),
        "DOWN Ctrl+C"
    );
    assert_eq!(desk.play("SPC+ 50 LCTL+ 50 J SPC- LCTL-"), "DOWN");
    assert_eq!(desk.play("SPC+ 300 LCTL+ J LCTL- SPC-"), "DOWN");
    assert_eq!(
        desk.play("LSFT+ CAPS+ T CAPS- LSFT- CAPS+ LSFT+ T"),
        "calc calc"
    );
    assert_eq!(desk.play("LSFT- CAPS-"), "");
    // They are exact, as always.
    assert_eq!(desk.play("SPC+ 300 J SPC-"), "SPC J");
    // Ctrl+Space, and Ctrl let go first.
    assert_eq!(desk.play("LCTL+ SPC+ 40 LCTL- 40 SPC-"), "Ctrl+SPC");
    assert_eq!(
        desk.play("LCTL+ SPC LCTL- LSFT+ SPC LSFT-"),
        "Ctrl+SPC Shift+SPC"
    );
    assert!(desk.is_clean());
}

#[test]
fn a_key_held_for_others_keeps_the_modifiers_it_was_pressed_with() {
    let mut desk = Desk::new(&[
        ("Ctrl+TAB+1", PRESS, Action::Run, "calc"),
        ("Win+CAPS+T", PRESS, Action::Run, "notes"),
        SPACE_J,
    ]);
    assert_eq!(desk.play("LCTL+ TAB+ 250 1+ 1- TAB- LCTL-"), "calc");
    // Those that are let go first still count.
    assert_eq!(desk.play("LCTL+ TAB+ 250 LCTL- TAB-"), "Ctrl+TAB");
    assert_eq!(desk.play("LCTL+ TAB+ 250 LCTL- 1+ 1- TAB-"), "Ctrl+TAB 1");
    assert_eq!(desk.play("LGUI+ CAPS+ 250 LGUI- CAPS-"), "", "no switching");
    assert!(desk.is_clean());

    // Those that come later do not, and open no menu either.
    assert_eq!(desk.play("SPC+ 210 LALT+ TAB SPC- LALT-"), "SPC Alt+TAB");
    assert_eq!(desk.play("SPC+ 210 LSFT+ A SPC- LSFT-"), "SPC Shift+A");
    assert_eq!(desk.play("SPC+ 210 LGUI+ SPC- LGUI-"), "SPC");
    assert_eq!(desk.play("SPC+ 210 LSFT+ SPC- A LSFT-"), "SPC Shift+A");
    // They can still be held for the hotkey.
    assert_eq!(desk.play("SPC+ 210 LSFT+ LSFT- J SPC-"), "calc");
    assert!(desk.is_clean());
}

#[test]
fn a_modifier_let_go_in_another_app_does_not_come_back() {
    let mut desk = Desk::new(&[("Ctrl+M", PRESS, Action::Macro, "a{500}b")]);
    desk.engine.set_app(Some("code.exe".into()));
    assert_eq!(desk.play("LCTL+ M+"), "");
    assert_eq!(desk.work(), "'a'");
    assert!(desk.engine.has_lifted());
    // An administrator's window comes to the front, and nobody sees Ctrl go up there.
    desk.engine.set_app(Some("regedit.exe".into()));
    assert!(!desk.engine.has_lifted());
    assert_eq!(desk.work(), "'b'");
    desk.engine.set_app(Some("code.exe".into()));
    assert_eq!(desk.play("M- X 5000 Y"), "X Y");
    // It works again as soon as it is pressed again, and its release does no harm.
    assert_eq!(desk.play("LCTL- LCTL+ X LCTL- X"), "Ctrl+X X");
    assert!(desk.is_clean());
}

#[test]
fn follows_the_app_and_pausing_in_the_middle() {
    let mut config = config(&[SPACE_J, ("CAPS+T", PRESS, Action::Remap, "ESC")]);
    let binding = |trigger: &str, value: &str| Binding {
        trigger: trigger.into(),
        action: Action::Remap,
        value: value.into(),
        when: PRESS,
        enabled: true,
    };
    let profile = |name: &str, bindings| Profile {
        name: name.into(),
        apps: vec![name.into()],
        bindings,
        ..Profile::default()
    };
    config
        .profiles
        .push(profile("game", vec![binding("CAPS", "LCTL")]));
    config
        .profiles
        .push(profile("code", vec![binding("CAPS+U", "UP")]));
    let mut desk = Desk::with(&config);
    // In the game it acts at once, so there it is not held for others.
    desk.engine.set_app(Some("game".into()));
    assert_eq!(desk.play("CAPS+ T CAPS-"), "Ctrl+T");
    desk.engine.set_app(None);
    assert_eq!(desk.play("CAPS+ T+"), "ESC");
    desk.engine.set_app(Some("game".into()));
    assert_eq!(desk.play("T+ T- CAPS- CAPS+ T CAPS-"), "ESC Ctrl+T");

    // The other way round, what the default profile has it do at once waits.
    config.profiles[0].bindings = vec![binding("CAPS", "ESC")];
    let mut desk = Desk::with(&config);
    desk.engine.set_app(Some("code".into()));
    assert_eq!(desk.play("CAPS+ 300 U CAPS- CAPS"), "UP ESC");

    let mut desk = Desk::new(&[SPACE_J, CAPS_T]);
    let paused = Config {
        paused: true,
        ..config
    };
    desk.play("SPC+ 60 J+");
    desk.engine.set_profiles(paused.compile().unwrap());
    assert_eq!(desk.play("J- SPC- CAPS"), "SPC J CAPS");
    assert!(desk.is_clean());
    let mut desk = Desk::new(&[SPACE_J, CAPS_T]);
    desk.play("CAPS+ 300 SPC+ 60");
    desk.engine.set_resting(true);
    assert_eq!(desk.play("J T SPC- CAPS-"), "SPC J T");
    assert!(desk.is_clean());
}

#[test]
fn text_shortcuts_and_statistics_see_what_is_typed() {
    let mut config = config(&[SPACE_J, ("A+S", PRESS, Action::Run, "calc")]);
    config.snippets = [("so ja", "yes"), ("btw ", "by the way ")]
        .map(|(typed, text)| Snippet {
            typed: typed.into(),
            text: text.into(),
            enabled: true,
        })
        .to_vec();
    let mut desk = Desk::with(&config);
    let back = "BSPC ".repeat(4);
    // `A` waits to see if it is held for others, and completes one all the same.
    let typed = desk.play("S O SPC+ 50 J+ 50 SPC- J- 20 A+ 50 A-");
    assert_eq!(typed, format!("S O SPC J {back}'yes'"));
    assert_eq!(desk.play("B T W SPC"), "B T W BSPC BSPC BSPC 'by the way '");
    // A hotkey in the middle is not typed.
    assert_eq!(desk.play("B T SPC+ 300 J SPC- W SPC"), "B T calc W SPC");
    assert!(desk.is_clean());

    desk.engine.typing.start_counting();
    desk.play("SPC+ 60 J+ 60 SPC- J- 30 SPC+ 300 J+ 500 J+ J- SPC- SPC");
    let pressed = |name| desk.engine.typing.pressed(Key::parse(name).unwrap());
    assert_eq!((pressed("SPC"), pressed("J")), (3, 2));
}

const RETYPE: (&str, When, Action, &str) = ("F9", PRESS, Action::Text, "retype");

impl Desk {
    /// The keys that would be typed again now.
    fn last_word(&self) -> String {
        let word = self.engine.last_word(self.now);
        let keys = word.map_or(Vec::new(), |word| word.keys);
        let name = |stroke: &Stroke| match stroke.shift {
            true => format!("Shift+{}", stroke.key.name()),
            false => stroke.key.name().to_owned(),
        };
        keys.iter().map(name).collect::<Vec<_>>().join(" ")
    }
}

#[test]
fn the_last_word_is_what_the_app_got() {
    let remap = |trigger, value| (trigger, PRESS, Action::Remap, value);
    let mut desk = Desk::new(&[
        RETYPE,
        SPACE_J,
        remap("Q", "W"),
        remap("Ctrl+Q", "X"),
        remap("CAPS", "LCTL"),
        ("Ctrl+R", PRESS, Action::Text, "retype"),
        ("F1", PRESS, Action::Run, "calc"),
        ("F2", PRESS, Action::Macro, "hi"),
        ("F3", PRESS, Action::Language, "Russian"),
        ("F4", PRESS, Action::Macro, "{do text retype}{KC_ENT}"),
        ("F5", PRESS, Action::Macro, "hi{do text retype}"),
        ("F6", When::Hold, Action::Run, "calc"),
    ]);
    for (keys, word) in [
        ("A B LSFT+ C LSFT-", "A B Shift+C"),
        ("A+ 30 B+ 30 A- B-", "A B"),
        // As another key, and without the modifiers of a shortcut.
        ("A Q", "A W"),
        ("A LCTL+ Q LCTL-", "A X"),
        // Whether Space was held for J is clear only later.
        ("A SPC+ 20 B+ 20 SPC- B-", "B"),
        ("A SPC+ 300 J SPC-", ""),
        // Nobody counts how often a key repeats.
        ("A B+ 500 B+ B-", ""),
        ("A Q+ 500 Q+ Q-", ""),
        ("A LSFT+ 500 LSFT+ LSFT- B", "A B"),
        // The hotkey itself, its modifiers, also a remapped one, and holding it.
        ("A B F9", "A B"),
        ("A B LCTL+ R LCTL-", "A B"),
        ("A B CAPS+ R CAPS-", "A B"),
        ("A B F9+ 500 F9+ F9-", "A B"),
        // Changing the layout alone does not move the cursor.
        ("A B F3", "A B"),
        ("A B F4", "A B"),
        ("A B F5", ""),
        ("A B F1 C", "C"),
        ("A B F2 C", "C"),
        ("A B F6+ 300 F6- C", "C"),
    ] {
        desk.play("ENT");
        desk.play(keys);
        assert_eq!(desk.last_word(), word, "{keys}");
        desk.todo.clear();
    }
}

#[test]
fn the_last_word_ends_when_anything_else_happens() {
    let mut desk = Desk::new(&[RETYPE]);
    let happens: [fn(&mut Desk); 10] = [
        |desk| desk.wait(3100),
        |desk| desk.engine.set_app(Some("other".into())),
        |desk| desk.engine.set_resting(true),
        |desk| desk.engine.forget_last_word(),
        |desk| desk.engine.meet_others(),
        |desk| desk.engine.forget_held(),
        |desk| _ = desk.engine.let_go_of_all(desk.now),
        |desk| desk.engine.hear_of(&Step::Text("hi".into())),
        |desk| desk.engine.hear_of(&Step::Act(Act::Text(Change::Upper))),
        |desk| {
            let mut paused = config(&[RETYPE]);
            paused.paused = true;
            desk.engine.set_profiles(paused.compile().unwrap());
            desk.engine
                .set_profiles(config(&[RETYPE]).compile().unwrap());
        },
    ];
    for (at, happens) in happens.into_iter().enumerate() {
        desk.play("ENT A B");
        assert_eq!(desk.last_word(), "A B");
        happens(&mut desk);
        assert_eq!(desk.last_word(), "", "{at}");
        desk.engine.set_resting(false);
    }
    // What does not type leaves it, and so does typing it again.
    desk.play("A B");
    for step in [
        Step::Act(Act::Text(Change::Retype)),
        Step::Act(Act::Language("next".into())),
        Step::Wait(Duration::from_millis(1)),
    ] {
        desk.engine.hear_of(&step);
    }
    assert_eq!(desk.last_word(), "A B");
    desk.engine.set_resting(true);
    desk.play("C D");
    assert_eq!(desk.last_word(), "", "not in the app itself either");
}

#[test]
fn no_word_is_kept_without_a_hotkey_for_it() {
    let mut desk = Desk::new(&[("F9", PRESS, Action::Text, "upper")]);
    desk.play("A B");
    assert!(!desk.engine.follows_last_word() && desk.last_word().is_empty());

    // Also when it is in a macro, or for a key that is held.
    let macros = "{500}{do text retype}";
    for hotkey in [
        ("F9", PRESS, Action::Macro, macros),
        ("F9", When::Double, Action::Text, "retype"),
    ] {
        let mut config = config(&[hotkey]);
        let desk = Desk::with(&config);
        assert!(desk.engine.follows_last_word());
        config.profiles[0].bindings[0].enabled = false;
        assert!(!Desk::with(&config).engine.follows_last_word());
    }
    // A text shortcut takes away what was typed.
    let mut config = config(&[RETYPE]);
    config.snippets = vec![Snippet {
        typed: ";mail".into(),
        text: "me@example.com".into(),
        enabled: true,
    }];
    let mut desk = Desk::with(&config);
    desk.play("SCLN M A I");
    assert_eq!(desk.last_word(), "SCLN M A I");
    desk.play("L");
    assert_eq!(desk.last_word(), "");
}

#[test]
fn the_default_hotkeys_rest_where_a_profile_wants_to_be_alone() {
    let mut config = config(&[CAPS_T, SPACE_J, ("CAPS", When::Tap, Action::Remap, "ESC")]);
    config.snippets = vec![Snippet {
        typed: ";hi".into(),
        text: "Hello".into(),
        enabled: true,
    }];
    config.profiles.push(Profile {
        name: "Game".into(),
        apps: vec!["game".into()],
        only_own_hotkeys: true,
        bindings: vec![Binding {
            trigger: "F1".into(),
            action: Action::Run,
            value: "map".into(),
            when: PRESS,
            enabled: true,
        }],
        ..Profile::default()
    });
    let mut desk = Desk::with(&config);
    let typed = "CAPS CAPS+ 300 T CAPS- SCLN H I F1";
    let shortcut = "SCLN H BSPC BSPC 'Hello' F1";
    assert_eq!(desk.play(typed), format!("ESC calc {shortcut}"));
    desk.engine.set_app(Some("Game.exe".into()));
    // At once, too: Caps Lock and Space wait for nothing there.
    assert_eq!(desk.play("SPC+"), "SPC");
    assert_eq!(desk.play("SPC-"), "");
    assert_eq!(desk.play(typed), "CAPS CAPS T SCLN H I map");
    // What was typed there does not begin a text shortcut elsewhere.
    desk.play("SCLN H");
    desk.engine.pin(Some("Default".into()));
    assert_eq!(desk.play("I"), "I");
    assert_eq!(desk.play("CAPS"), "ESC", "the user stays with the default");

    // A key held meanwhile ends what it began.
    desk.engine.pin(None);
    desk.engine.set_app(None);
    desk.play("CAPS+ 300 T+");
    desk.engine.set_app(Some("game".into()));
    assert_eq!(desk.play("T- CAPS- T"), "T");
    assert!(desk.is_clean());
}

#[test]
fn recovers_from_releases_nobody_saw() {
    let remap = |trigger, value| (trigger, PRESS, Action::Remap, value);
    let mut desk = Desk::new(&[CAPS_T, SPACE_J, ("F1", PRESS, Action::Run, "help")]);
    // F1 came up on the lock screen: the next press is not a repeat.
    assert_eq!(desk.play("F1+ 500 F1+ 5000 F1+"), "help help");
    desk.play("F1- CAPS+ T+");
    let now = desk.now;
    let steps = desk.engine.let_go_of_all(now);
    desk.carry_out(steps);
    assert_eq!(desk.play("T"), "T", "Caps Lock is not held any more");
    assert!(desk.is_clean());
    desk.play("SPC+ 60 J+");
    let steps = desk.engine.let_go_of_all(desk.now);
    desk.carry_out(steps);
    assert_eq!(desk.play(""), "SPC J", "typed, and no hotkey");
    assert!(desk.is_clean());

    let mut desk = Desk::new(&[remap("Ctrl+F1", "ESC"), remap("CAPS", "LCTL")]);
    for held in ["LCTL+ F1+", "CAPS+ F1+", "CAPS+ A+"] {
        desk.play(held);
        assert!(!desk.is_clean());
        let steps = desk.engine.let_go_of_all(desk.now);
        desk.carry_out(steps);
        desk.play("");
        desk.down.remove(&Key::parse("LCTL").unwrap());
        assert!(desk.is_clean(), "{held}: {:?}", desk.down);
    }
    let caps = Key::parse("CAPS").unwrap();
    desk.play("CAPS+");
    assert!(desk.engine.holds(Key::parse("LCTL").unwrap()) && !desk.engine.holds(caps));
}

const PUSH: (&str, When, Action, &str) = ("F13", PRESS, Action::Talk, "push");
const COUGH: (&str, When, Action, &str) = ("F14", PRESS, Action::Talk, "mute");

#[test]
fn the_microphone_is_on_only_while_its_key_is_held() {
    let mut desk = Desk::new(&[PUSH, COUGH]);
    let mut after = |keys: &str| {
        assert_eq!(desk.play(keys), "", "the app in front gets nothing of it");
        desk.engine.microphone.held()
    };
    let (on, off) = (Some(Talk::On), Some(Talk::Off));
    assert_eq!(after("F13+ 500 F13+ 30 F13+"), on);
    assert_eq!(after("F13-"), None);
    // A cough in the middle of a sentence.
    assert_eq!(after("F13+ F14+"), off);
    assert_eq!(after("F14-"), on);
    assert_eq!(after("F13-"), None);
    assert_eq!(after("F14+ F13+ F14-"), on);
    assert_eq!(after("F13-"), None);
    assert!(desk.is_clean());

    // Other keys go on as ever, and repeat instead of it.
    assert_eq!(desk.play("F13+ 500 F13+ 30 A+ A- 60000 B"), "A B");
    assert_eq!(desk.engine.microphone.held(), on, "however long it takes");
    assert_eq!(desk.play("F13-"), "");
    assert_eq!(desk.engine.microphone.held(), None);
    assert!(desk.is_clean());
}

#[test]
fn the_microphone_key_waits_only_when_it_has_to() {
    let mut desk = Desk::new(&[
        ("CAPS", When::Hold, Action::Talk, "push"),
        ("CAPS", When::Tap, Action::Remap, "ESC"),
        ("Win+F1", PRESS, Action::Talk, "push"),
    ]);
    assert_eq!(desk.play("CAPS"), "ESC");
    assert_eq!(desk.engine.microphone.held(), None);
    desk.play("CAPS+ 200");
    assert_eq!(desk.engine.microphone.held(), Some(Talk::On));
    desk.play("CAPS-");
    assert_eq!(desk.engine.microphone.held(), None);
    // Its modifiers may be let go first, and open no menu.
    assert_eq!(desk.play("LGUI+ F1+ LGUI-"), "");
    assert_eq!(desk.engine.microphone.held(), Some(Talk::On));
    desk.play("F1-");
    assert_eq!(desk.engine.microphone.held(), None);
    assert!(desk.is_clean());
}

/// The microphone key is held while something happens. Is the microphone still on, and after
/// the key is let go?
fn talk_through(happens: impl FnOnce(&mut Desk)) -> [bool; 2] {
    let mut config = config(&[]);
    config.profiles.push(Profile {
        name: "Game".into(),
        apps: vec!["game".into()],
        bindings: self::config(&[PUSH]).profiles[0].bindings.clone(),
        ..Profile::default()
    });
    let mut desk = Desk::with(&config);
    desk.engine.set_app(Some("game".into()));
    desk.play("F13+ 500 F13+");
    assert!(desk.engine.talks());
    happens(&mut desk);
    let during = desk.engine.microphone.held().is_some();
    desk.play("F13-");
    let after = desk.engine.microphone.held().is_some();
    assert!(desk.is_clean());
    [during, after]
}

#[test]
fn the_microphone_never_stays_on() {
    let goes_on = [true, false];
    // The key belongs to another profile by now, to none, or this window is in front.
    let apps = |app: Option<&str>| {
        let app = app.map(str::to_owned);
        talk_through(|desk| desk.engine.set_app(app))
    };
    assert_eq!([apps(Some("code")), apps(None)], [goes_on; 2]);
    assert_eq!(talk_through(|desk| desk.engine.set_resting(true)), goes_on);
    let pin = |desk: &mut Desk| desk.engine.pin(Some("Default".into()));
    assert_eq!(talk_through(pin), goes_on);
    let save = |desk: &mut Desk| {
        let edited = Config::default().compile().unwrap();
        desk.engine.set_profiles(edited);
    };
    assert_eq!(talk_through(save), goes_on, "its hotkey was deleted");

    let ends = [false, false];
    let pause = |desk: &mut Desk| {
        let paused = Config {
            paused: true,
            ..Config::default()
        };
        desk.engine.set_profiles(paused.compile().unwrap());
    };
    assert_eq!(talk_through(pause), ends);
    // The lock screen has gone, or Windows had dropped the hook.
    let unseen = |desk: &mut Desk| _ = desk.engine.let_go_of_all(desk.now);
    assert_eq!(talk_through(unseen), ends);
    // Linux lets go of the keyboard, or it is unplugged.
    assert_eq!(talk_through(|desk| desk.engine.forget_held()), ends);
    // Elsewhere: unplugged, locked, or an administrator's window in front. The key may still
    // be held and repeat, but it has to be pressed again.
    let hidden = |desk: &mut Desk| {
        desk.engine.stop_talking();
        desk.play("F13+ 30 F13+");
    };
    assert_eq!(talk_through(hidden), ends);
    // It stops to repeat although no other key was pressed.
    assert_eq!(talk_through(|desk| desk.wait(2900)), goes_on);
    assert_eq!(talk_through(|desk| desk.wait(3000)), ends);
    // Another key that comes up ends the repeating on Linux, and says nothing about this one.
    let mut desk = Desk::new(&[PUSH]);
    desk.play("W+ 100 F13+ 500 F13+ 30 W-");
    desk.wait(60_000);
    assert!(desk.engine.talks());
    desk.play("F13-");
    assert_eq!(desk.engine.microphone.held(), None);
}

#[test]
fn a_key_that_is_still_undecided_does_not_turn_the_microphone_on_later() {
    let mut desk = Desk::new(&[
        ("CAPS", When::Hold, Action::Talk, "push"),
        ("CAPS", When::Tap, Action::Remap, "ESC"),
    ]);
    desk.play("CAPS+ 100");
    // Unplugged, or paused.
    desk.engine.stop_talking();
    assert_eq!(desk.play("500"), "");
    assert_eq!(desk.engine.microphone.held(), None);
    assert_eq!(desk.play("CAPS- CAPS"), "ESC");
    desk.play("CAPS+ 300");
    assert_eq!(
        desk.engine.microphone.held(),
        Some(Talk::On),
        "the next time"
    );
}

#[test]
fn a_microphone_key_works_where_it_is_held_for_others_too() {
    let mut config = config(&[("CAPS", PRESS, Action::Talk, "push")]);
    config.profiles.push(Profile {
        name: "Code".into(),
        apps: vec!["code".into()],
        bindings: self::config(&[CAPS_T]).profiles[0].bindings.clone(),
        ..Profile::default()
    });
    let mut desk = Desk::with(&config);
    desk.engine.set_app(Some("code".into()));
    assert_eq!(desk.play("CAPS+ 50 T CAPS-"), "calc");
    assert_eq!(desk.play("CAPS+ 200"), "");
    assert!(desk.engine.talks());
    assert_eq!(desk.play("CAPS-"), "");
    assert!(desk.is_clean());
}

#[test]
fn a_microphone_key_works_again_after_a_release_nobody_saw() {
    let mut desk = Desk::new(&[PUSH, ("F1", PRESS, Action::Macro, "a{60000}b")]);
    desk.play("F13+ 500 F13+ 5000");
    assert_eq!(desk.engine.microphone.held(), None);
    desk.play("F13+");
    assert_eq!(desk.engine.microphone.held(), Some(Talk::On));
    // The worker is busy for a minute, which does not hold up the microphone.
    desk.play("F1 F13-");
    assert_eq!(desk.engine.microphone.held(), None);
    assert!(!desk.todo.is_empty() && desk.is_clean());
}

impl Desk {
    /// How often the worker, which keeps up, is asked for something while these are played.
    fn asks(&mut self, keys: &str) -> usize {
        let mut asked = 0;
        for word in keys.split_whitespace() {
            self.play(word);
            asked += self.asked();
        }
        asked
    }

    /// The same for what it has not done yet. Then that is done.
    fn asked(&mut self) -> usize {
        let todo = mem::take(&mut self.todo);
        let is_act = |step: &&Step| matches!(step, Step::Act(_));
        todo.iter().filter(is_act).count()
    }
}

#[test]
fn louder_goes_on_while_its_key_is_held() {
    let louder = |trigger, when| (trigger, when, Action::Volume, "+5");
    let mut desk = Desk::new(&[
        louder("F5", PRESS),
        ("F6", PRESS, Action::Volume, "app -5"),
        ("F7", PRESS, Action::Volume, "mute"),
        ("F8", PRESS, Action::Volume, "app 40"),
        ("F9", PRESS, Action::Window, "next-display"),
        louder("Ctrl+F5", PRESS),
        louder("CAPS", When::Hold),
        louder("F10", When::Tap),
        louder("F11", When::Double),
        louder("SPC+J", PRESS),
    ]);
    for (keys, times) in [
        ("F5 100 F5", 2),
        ("F5+ 500 F5+ 30 F5+ 30 F5+ F5-", 4),
        ("F6+ 500 F6+ F6-", 2),
        // Nothing else does.
        ("F7+ 500 F7+ F7-", 1),
        ("F8+ 500 F8+ F8-", 1),
        ("F9+ 500 F9+ F9-", 1),
        // Another key ends it, also when it is let go again.
        ("F5+ 500 F5+ X+ 30 F5+ X- F5+ F5-", 2),
        ("F5+ 500 F5+ LSFT+ F5+ LSFT- F5-", 2),
        ("F5+ 500 F5+ F6+ 500 F6+ F6- F5-", 4),
        // Without Ctrl it is still the key that is held.
        ("LCTL+ F5+ 500 F5+ LCTL- F5+ F5-", 3),
        ("CAPS+ 100 CAPS-", 0),
        ("CAPS+ 100 CAPS+ 100 CAPS+ 30 CAPS+ CAPS-", 3),
        ("F10+ 100 F10- 300", 1),
        ("F11 100 F11+ 500 F11+ 30 F11+ F11-", 3),
        ("F11+ 500 F11+ F11-", 0),
        ("SPC+ 250 J+ 500 J+ SPC- J+ J-", 3),
    ] {
        assert_eq!(desk.asks(keys), times, "{keys}");
        assert!(desk.is_clean(), "{keys}");
    }
}

#[test]
fn louder_ends_with_what_it_was_meant_for() {
    type Happens<'a> = &'a dyn Fn(&mut Desk);
    let louder_through = |happens: Happens| {
        let mut config = config(&[("F5", PRESS, Action::Volume, "app +5")]);
        config.profiles.push(Profile {
            name: "Game".into(),
            apps: vec!["game".into()],
            ..Profile::default()
        });
        let mut desk = Desk::with(&config);
        desk.engine.set_app(Some("firefox".into()));
        assert_eq!(desk.asks("F5+ 500 F5+"), 2);
        happens(&mut desk);
        let more = desk.asks("F5+ 30 F5+ F5-");
        assert!(desk.is_clean());
        more
    };
    let nothing_new = |desk: &mut Desk| {
        desk.engine.set_app(Some("firefox".into()));
        desk.engine.set_words(None);
        desk.engine.set_resting(false);
        desk.engine.pin(None);
    };
    assert_eq!(louder_through(&nothing_new), 2);

    let ends: [(&str, Happens); 7] = [
        ("a call", &|desk| desk.engine.set_app(Some("zoom".into()))),
        ("no app", &|desk| desk.engine.set_app(None)),
        ("this window", &|desk| desk.engine.set_resting(true)),
        ("a title", &|desk| {
            desk.engine.set_words(Some("mail".into()))
        }),
        ("a profile", &|desk| desk.engine.pin(Some("Game".into()))),
        ("saving", &|desk| {
            let edited = Config::default().compile().unwrap();
            desk.engine.set_profiles(edited);
        }),
        // Unplugged, locked, or an administrator's window in front.
        ("out of sight", &|desk| desk.engine.stop_talking()),
    ];
    for (what, happens) in ends {
        assert_eq!(louder_through(happens), 0, "{what}");
    }
}

#[test]
fn saving_another_hotkey_disturbs_nothing() {
    let bindings = [
        ("F5", PRESS, Action::Volume, "+5"),
        ("CAPS", When::Tap, Action::Remap, "ESC"),
        ("CAPS", When::Hold, Action::Remap, "LCTL"),
        ("X+T", PRESS, Action::Remap, "UP"),
    ];
    let snippet = |typed: &str| Snippet {
        typed: typed.into(),
        text: "me@example.com".into(),
        enabled: true,
    };
    let mut before = config(&bindings);
    before.snippets = vec![snippet(";m")];
    let mut edited = config(&[&bindings[..], &[("F6", PRESS, Action::Volume, "-5")]].concat());
    edited.snippets = vec![snippet(";m"), snippet(";other")];
    // What is played before saving, and after it.
    let plays = |first: &str, then: &str, saves: bool| {
        let mut desk = Desk::with(&before);
        let (mut all, mut asked) = (Vec::new(), 0);
        for keys in [first, then] {
            for word in keys.split_whitespace() {
                all.extend(Some(desk.play(word)).filter(|got| !got.is_empty()));
                asked += desk.asked();
            }
            if saves {
                desk.engine.set_profiles(edited.compile().unwrap());
            }
        }
        assert!(desk.is_clean());
        (all, asked)
    };
    for (first, then) in [
        ("F5+ 500 F5+", "30 F5+ 30 F5+ F5-"),
        ("CAPS+ 50", "CAPS- 300"),
        ("CAPS+ 50 A+", "A- CAPS-"),
        ("X+ 50", "T+ T- X-"),
        ("SCLN+ SCLN-", "M+ M-"),
    ] {
        let whole = plays(first, then, false);
        assert!(whole.0.len() + whole.1 > 0, "{first}");
        assert_eq!(plays(first, then, true), whole, "{first}");
    }
}

#[test]
fn louder_never_piles_up() {
    let bindings = [
        ("F5", PRESS, Action::Volume, "+5"),
        ("Ctrl+F5", PRESS, Action::Volume, "+5"),
        ("Ctrl+M", PRESS, Action::Macro, "a{100}b"),
    ];
    let mut desk = Desk::new(&bindings);
    desk.play("F5+ 500 F5+ 30 F5+ 30 F5+");
    assert_eq!(desk.asked(), 1, "the sound system is slow");
    desk.play("F5+ 30 F5+");
    assert_eq!(desk.asked(), 1, "it has answered");
    desk.play("30 F5+ F5-");
    assert_eq!(desk.asked(), 1);

    // Behind a macro that still plays, for which Ctrl was let go.
    let lctrl = Key::parse("LCTL").unwrap();
    desk.play("LCTL+ M F5+ 500 F5+ 30 F5+");
    assert!(!desk.down.contains(&lctrl));
    assert_eq!(desk.asked(), 1);
    assert_eq!(desk.asks("F5+"), 1);
    assert!(desk.down.contains(&lctrl), "it is back");
    assert_eq!(desk.asks("F5- LCTL-"), 0);
    assert!(desk.is_clean());

    let mut paused = config(&bindings);
    paused.paused = true;
    assert_eq!(desk.asks("F5+ 500 F5+"), 2);
    desk.engine.set_profiles(paused.compile().unwrap());
    assert_eq!(desk.asks("F5+ F5-"), 0);
}

/// Numbers that look random, the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }
}

#[test]
fn no_key_gets_lost_or_stuck_whatever_happens() {
    const KEYS: [&str; 11] = [
        "X", "Y", "X", "Y", "J", "T", "SPC", "CAPS", "LCTL", "LSFT", "LGUI",
    ];
    let config = config(&[
        SPACE_J,
        ("SPC", When::Hold, Action::Remap, "LALT"),
        ("CAPS+T", PRESS, Action::Remap, "ESC"),
        ("Ctrl+CAPS+J", PRESS, Action::Macro, "hi"),
        ("Shift+T", PRESS, Action::Remap, "UP"),
        ("Ctrl+T", PRESS, Action::Macro, "a{100}b"),
        ("Win+J", When::Hold, Action::Remap, "LCTL"),
        ("T", When::Double, Action::Run, "calc"),
        ("J+T", PRESS, Action::Remap, "DOWN"),
        ("Shift+J", PRESS, Action::Talk, "push"),
        ("Win+T", When::Hold, Action::Talk, "mute"),
    ]);
    let paused = Config {
        paused: true,
        ..config.clone()
    };
    for seed in 0..3000 {
        let (mut dice, mut desk) = (Dice(seed), Desk::with(&config));
        let (mut held, mut typed, mut story) = (Vec::new(), String::new(), Vec::new());
        for _ in 0..60 {
            let name = KEYS[dice.roll(KEYS.len())];
            let word = match dice.roll(40) {
                0 => {
                    let next = if dice.roll(2) == 0 { &paused } else { &config };
                    desk.engine.set_profiles(next.compile().unwrap());
                    continue;
                }
                1 => {
                    let resting = dice.roll(2) == 0;
                    desk.engine.set_resting(resting);
                    continue;
                }
                2..6 => {
                    let done = desk.work();
                    desk.got.push(done);
                    continue;
                }
                6..18 => (dice.roll(300)).to_string(),
                _ if held.contains(&name) => {
                    held.retain(|other| *other != name);
                    format!("{name}-")
                }
                _ => {
                    held.push(name);
                    if name == "X" || name == "Y" {
                        typed += name;
                    }
                    format!("{name}+")
                }
            };
            let got = desk.play(&word);
            story.push(word);
            desk.got.push(got);
            let talks = desk.engine.microphone.held() == Some(Talk::On);
            assert!(!talks || held.contains(&"J"), "{seed}: {}", story.join(" "));
        }
        for name in held {
            story.push(format!("{name}-"));
            let got = desk.play(&format!("{name}-"));
            desk.got.push(got);
        }
        desk.wait(1000);
        while !desk.todo.is_empty() {
            let done = desk.work();
            desk.got.push(done);
        }
        let got = desk.play("");
        let arrived = got.split(' ').filter_map(|key| key.rsplit('+').next());
        let arrived: String = arrived.filter(|key| *key == "X" || *key == "Y").collect();
        let story = || format!("{seed}: {} -> {got}", story.join(" "));
        assert_eq!(arrived, typed, "{}", story());
        assert!(desk.is_clean(), "{:?} {}", desk.down, story());
    }
}
