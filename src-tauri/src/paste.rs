//! Puts text into the app in front: typed where there are keys for it, and otherwise
//! pasted. Pasting borrows the clipboard, which afterwards holds what it held before.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Error, Result, bail, ensure};

use crate::engine::Engine;
use crate::keys::Key;
use crate::lock;
use crate::macros::Fill;
use crate::platform::{self, Clipboard, Contents, Output};
use crate::profiles::app_id;
use crate::retype;
use crate::text::Change;
use crate::trial::Trial;

/// How long an app may take to copy, and how often to look whether it has.
const COPIES: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_millis(40);
/// How long an app may take to read the clipboard after it was told to paste. Nothing
/// says when it has: programs that keep a history of the clipboard read it, too. One that
/// takes longer pastes what was in the clipboard before.
const PASTES: Duration = Duration::from_millis(500);
/// Nothing else is typed or pasted this long after that, as some apps go on with the next
/// key before they have the text. Longer, and what the user types would come first.
const SETTLES: Duration = Duration::from_millis(200);
/// How long to go on trying to put back what was in the clipboard, and how often. Other
/// programs can keep it to themselves.
const TRIES: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_millis(100);
/// How long quitting may take because of that.
const LAST_TRIES: Duration = Duration::from_secs(2);
/// Longer texts are pasted, not typed.
const LONGEST: usize = 10_000;

trait Board {
    type Kept;
    /// Everything in the clipboard, to put it back later. Fails when that is not possible.
    fn keep(&mut self) -> Result<Self::Kept>;
    fn put_back(&mut self, kept: &Self::Kept) -> Result<()>;
    /// The text in the clipboard, if it holds any.
    fn text(&mut self) -> Result<Option<String>>;
    fn put(&mut self, text: &str) -> Result<()>;
    /// Whether an editor copied the line the cursor is in, as nothing is selected.
    fn holds_unselected_line(&mut self) -> bool;
}

/// The clipboard, the keys and the time, as far as pasting needs them.
trait Desk {
    type Board: Board;
    fn board(&mut self) -> &mut Self::Board;
    fn press_copy(&mut self);
    fn press_paste(&mut self);
    fn wait(&mut self, time: Duration);
}

/// What was in the clipboard before it was borrowed.
struct Loan<K> {
    kept: K,
    /// What was put there to be pasted. `None` when an app was only told to copy, which
    /// may have put anything there.
    pasted: Option<String>,
}

impl<K> Loan<K> {
    /// Whoever copied something meanwhile wants to have that.
    fn is_over(&self, board: &mut impl Board) -> Result<bool> {
        Ok(self.pasted.is_some() && board.text()? != self.pasted)
    }
}

/// Pastes the text that `find` comes up with, and tells whether there was any. What was in
/// the clipboard before is in `loan` then, also when something failed.
fn paste<D: Desk>(
    desk: &mut D,
    loan: &mut Option<Loan<<D::Board as Board>::Kept>>,
    find: impl FnOnce(&mut D) -> Result<Option<String>>,
) -> Result<bool> {
    if let Some(earlier) = loan
        && earlier.is_over(desk.board())?
    {
        *loan = None;
    }
    // Soon after another one, that has kept it already.
    let loan = match loan {
        Some(earlier) => earlier,
        None => loan.insert(Loan {
            kept: desk.board().keep()?,
            pasted: None,
        }),
    };
    loan.pasted = None;
    let Some(text) = find(desk)? else {
        return Ok(false);
    };
    desk.board().put(&text)?;
    loan.pasted = Some(text);
    desk.press_paste();
    desk.wait(SETTLES);
    Ok(true)
}

/// Puts back what was in the clipboard before, unless there is something new.
fn give_back<B: Board>(board: &mut B, loan: &mut Option<Loan<B::Kept>>) -> Result<()> {
    if let Some(borrowed) = loan
        && !borrowed.is_over(board)?
    {
        board.put_back(&borrowed.kept)?;
    }
    *loan = None;
    Ok(())
}

/// Has the app in front copy what is selected there.
fn selected(desk: &mut impl Desk) -> Result<Option<String>> {
    // Without this, nobody could tell whether it copied the same once more, or nothing.
    desk.board().put("")?;
    desk.press_copy();
    for _ in 0..COPIES.as_millis() / LOOK.as_millis() {
        desk.wait(LOOK);
        // The app may have the clipboard to itself right now.
        if let Ok(Some(text)) = desk.board().text()
            && !text.is_empty()
        {
            let unselected = text.ends_with('\n') && desk.board().holds_unselected_line();
            return Ok((!unselected).then_some(text));
        }
    }
    Ok(None)
}

/// Looks for what VS Code and its relatives add to such a line.
fn tells_of_unselected_line(bytes: &[u8]) -> bool {
    let mark = r#""isFromEmptySelection":true"#.encode_utf16();
    let mark: Vec<u8> = mark.flat_map(u16::to_le_bytes).collect();
    bytes.windows(mark.len()).any(|part| part == mark)
}

/// The shortcuts that copy and paste in an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shortcuts {
    /// Ctrl+C and Ctrl+V.
    Ctrl,
    /// Ctrl+Shift+C and Ctrl+Shift+V.
    CtrlShift,
    /// Ctrl+Insert and Shift+Insert.
    Insert,
    /// Ctrl+Insert and Ctrl+V, which stop nothing where they do not work.
    Careful,
    /// These paste what was selected last, and not what is in the clipboard.
    None,
}

/// Terminals by their program, as `app_id` has it. Ctrl+C would stop what runs there. On
/// Wayland some go by the last part of names such as `org.gnome.Terminal`.
#[rustfmt::skip]
const TERMINALS: [(Shortcuts, &[&str]); 3] = [
    (Shortcuts::CtrlShift, &[
        "alacritty", "blackbox", "console", "contour", "cosmic-term", "cosmicterm",
        "deepin-terminal", "foot", "footclient", "ghostty", "gnome-terminal",
        "gnome-terminal-server", "guake", "hyper", "kgx", "kitty", "konsole", "lxterminal",
        "mate-terminal", "ptyxis", "qterminal", "rio", "tabby", "terminal", "terminator",
        "terminology", "tilix", "warp", "warp-terminal", "wezterm", "wezterm-gui",
        "windowsterminal", "xfce4-terminal", "yakuake",
    ]),
    (Shortcuts::Insert, &["cmd", "conhost", "mintty", "powershell", "putty", "pwsh"]),
    (Shortcuts::None, &["rxvt", "st", "urxvt", "xterm"]),
];

/// Programs that run others, which may well be a terminal: Terminator is a Python script,
/// and anything can be in the old Windows console.
const HOSTS: [&str; 7] = ["bash", "java", "node", "perl", "ruby", "sh", "wsl"];

impl Shortcuts {
    fn of(app: Option<&str>) -> Self {
        let Some(app) = app.map(app_id) else {
            return Self::Careful;
        };
        let known = TERMINALS.iter().find(|(_, all)| all.contains(&&*app));
        match known {
            Some((shortcuts, _)) => *shortcuts,
            None if app.starts_with("python") || HOSTS.contains(&&*app) => Self::Careful,
            None => Self::Ctrl,
        }
    }

    fn copy(self) -> &'static [Key] {
        match self {
            Self::Ctrl => &[Key::LCTRL, Key::C],
            Self::CtrlShift => &[Key::LCTRL, Key::LSHIFT, Key::C],
            Self::Insert | Self::Careful => &[Key::LCTRL, Key::INSERT],
            Self::None => &[],
        }
    }

    fn paste(self) -> &'static [Key] {
        match self {
            Self::Ctrl | Self::Careful => &[Key::LCTRL, Key::V],
            Self::CtrlShift => &[Key::LCTRL, Key::LSHIFT, Key::V],
            Self::Insert => &[Key::LSHIFT, Key::INSERT],
            Self::None => &[],
        }
    }
}

impl Board for Clipboard {
    type Kept = Contents;

    fn keep(&mut self) -> Result<Contents> {
        self.keep()
    }

    fn put_back(&mut self, kept: &Contents) -> Result<()> {
        self.put_back(kept)
    }

    fn text(&mut self) -> Result<Option<String>> {
        self.text()
    }

    fn put(&mut self, text: &str) -> Result<()> {
        self.put(text)
    }

    fn holds_unselected_line(&mut self) -> bool {
        let all = self.keep().unwrap_or_default();
        all.iter().any(|(_, bytes)| tells_of_unselected_line(bytes))
    }
}

/// This computer.
struct Here<'a> {
    clipboard: &'a mut Clipboard,
    output: &'a mut Output,
    shortcuts: Shortcuts,
}

impl Desk for Here<'_> {
    type Board = Clipboard;

    fn board(&mut self) -> &mut Clipboard {
        self.clipboard
    }

    fn press_copy(&mut self) {
        self.output.chord(self.shortcuts.copy());
    }

    fn press_paste(&mut self) {
        self.output.chord(self.shortcuts.paste());
    }

    fn wait(&mut self, time: Duration) {
        thread::sleep(time);
    }
}

#[derive(Default)]
struct Lent {
    clipboard: Clipboard,
    loan: Option<Loan<Contents>>,
    /// Until then, apps may still read what was pasted last.
    until: Option<Instant>,
}

impl Lent {
    /// How long it has to stay lent.
    fn left(&self) -> Duration {
        let until = self.until.filter(|_| self.loan.is_some());
        until.map_or(Duration::ZERO, |until| {
            until.saturating_duration_since(Instant::now())
        })
    }

    fn give_back(&mut self) -> Result<()> {
        give_back(&mut self.clipboard, &mut self.loan)
    }
}

/// The clipboard, borrowed by one at a time.
#[derive(Clone, Default)]
pub struct Lender(Arc<Mutex<Lent>>);

impl Lender {
    /// The text in it, which is not what was only put there to be pasted.
    fn text(&self) -> Result<String> {
        let mut lent = self.once_over();
        lent.give_back()?;
        let text = lent.clipboard.text()?;
        text.filter(|text| !text.is_empty())
            .context("there is no text in the clipboard")
    }

    /// Waits until apps have read what was pasted.
    fn once_over(&self) -> MutexGuard<'_, Lent> {
        loop {
            let lent = lock(&self.0);
            let left = lent.left();
            if left.is_zero() {
                return lent;
            }
            drop(lent);
            thread::sleep(left);
        }
    }

    /// Puts back what was there, once apps have read what was pasted.
    fn give_back(&self, failed: impl FnOnce(&Error)) {
        let until = Instant::now() + TRIES;
        while let Err(error) = self.once_over().give_back() {
            if Instant::now() > until {
                return failed(&error.context("could not put back what was in the clipboard"));
            }
            thread::sleep(AGAIN);
        }
    }

    /// The same before the app quits, but not for long.
    pub fn close(&self) {
        let until = Instant::now() + LAST_TRIES;
        while Instant::now() < until {
            // Somebody may be at it right now.
            if let Ok(mut lent) = self.0.try_lock()
                && lent.left().is_zero()
                && lent.give_back().is_ok()
            {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Writes for hotkeys, scripts and automations. What fails only later goes to `failed`.
#[derive(Clone)]
pub struct Writer {
    pub output: Output,
    /// Knows the app in front.
    engine: Arc<Mutex<Engine>>,
    pub clipboard: Lender,
    /// The last time some text was to be changed, none was selected.
    pub found_none: Arc<AtomicBool>,
    /// Whether hotkeys are tried out in this app's own window.
    pub trial: Arc<Mutex<Trial>>,
}

/// The app in front as far as the engine knows. While hotkeys are tried out it is told of
/// another one, which does not get the keys.
pub fn last_app(engine: &Mutex<Engine>, trial: &Mutex<Trial>) -> Option<String> {
    let engine = lock(engine);
    let app = engine.app_in_front().filter(|_| !lock(trial).is_on());
    app.map(str::to_owned)
}

impl Writer {
    pub fn new(output: Output, engine: Arc<Mutex<Engine>>) -> Self {
        Self {
            output,
            engine,
            clipboard: Lender::default(),
            found_none: Arc::default(),
            trial: Arc::default(),
        }
    }

    pub fn write(
        &mut self,
        text: &str,
        failed: impl FnOnce(&Error) + Send + 'static,
    ) -> Result<()> {
        let Some(part) = platform::untypable(text) else {
            self.output.text(text);
            return Ok(());
        };
        self.output.text(&text[..part.start]);
        let pasted = self.paste(failed, |_| Ok(Some(text[part.clone()].to_owned())));
        self.output.text(&text[part.end..]);
        // Without the words themselves, as problem reports have these messages in them.
        pasted.context("words with characters that no key types were left out")?;
        Ok(())
    }

    /// Types what is only known now.
    pub fn fill(&mut self, fill: Fill, failed: impl FnOnce(&Error) + Send + 'static) -> Result<()> {
        if let Some(text) = platform::clock().fill(fill) {
            return self.write(&text, failed);
        }
        let text = self.clipboard.text()?;
        ensure!(
            text.len() <= LONGEST,
            "the text in the clipboard is too long to type"
        );
        // Enter once for each line.
        self.write(&text.replace("\r\n", "\n"), failed)
    }

    /// Changes the text that is selected in the app in front, pastes without formatting, or
    /// types the last word again.
    pub fn change(
        &mut self,
        change: Change,
        failed: impl FnOnce(&Error) + Send + 'static,
    ) -> Result<()> {
        let found = match change {
            Change::Plain => {
                let text = self.clipboard.text()?;
                self.paste(failed, |_| Ok(Some(text)))?
            }
            Change::Retype => {
                self.output.check()?;
                let (engine, output) = (self.engine.clone(), &mut self.output);
                let press = |key, press| output.key(key, press);
                retype::last_word(&retype::Computer, &engine, press)?
                    || self.paste(failed, |here| {
                        let text = selected(here)?;
                        text.map_or(Ok(None), |text| retype::selected(&retype::Computer, &text))
                    })?
            }
            _ => self.paste(failed, |here| {
                let text = selected(here)?;
                Ok(text.map(|text| change.apply(&text)))
            })?,
        };
        self.found_none.store(!found, Ordering::Relaxed);
        Ok(())
    }

    fn paste(
        &mut self,
        failed: impl FnOnce(&Error) + Send + 'static,
        find: impl FnOnce(&mut Here) -> Result<Option<String>>,
    ) -> Result<bool> {
        self.output.check()?;
        // The engine learns of another app a moment late, when the keys would go to it.
        let app = platform::app_in_front().or_else(|| last_app(&self.engine, &self.trial));
        let shortcuts = Shortcuts::of(app.as_deref());
        if shortcuts == Shortcuts::None {
            bail!(
                "{} does not paste what is in the clipboard",
                app.unwrap_or_default()
            );
        }
        let mut lent = lock(&self.clipboard.0);
        let Lent {
            clipboard, loan, ..
        } = &mut *lent;
        let mut here = Here {
            clipboard,
            output: &mut self.output,
            shortcuts,
        };
        let pasted = paste(&mut here, loan, find);
        let pastes = matches!(pasted, Ok(true));
        lent.until = pastes.then(|| Instant::now() + PASTES - SETTLES);
        // Others can type and paste meanwhile.
        if pastes || lent.give_back().is_err() {
            let clipboard = self.clipboard.clone();
            thread::spawn(move || clipboard.give_back(failed));
        }
        pasted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_no_other_app_for_its_own_window() {
        let (engine, trial) = (Mutex::<Engine>::default(), Mutex::<Trial>::default());
        lock(&engine).set_app(Some("konsole".into()));
        assert_eq!(last_app(&engine, &trial).as_deref(), Some("konsole"));
        lock(&trial).ask("Terminal", Instant::now());
        assert_eq!(last_app(&engine, &trial), None);
        lock(&trial).end();
        assert_eq!(last_app(&engine, &trial).as_deref(), Some("konsole"));
    }

    /// What a clipboard holds: text, perhaps with formatting, or something else.
    #[derive(Debug, Clone, PartialEq)]
    enum Held {
        Nothing,
        Text(&'static str, String),
        /// Such as a picture, which is kept, too.
        Picture,
        /// Such as files inside an archive, which nobody can put back.
        Fleeting,
    }

    fn plain(text: &str) -> Held {
        Held::Text("plain", text.into())
    }

    fn rich(text: &str) -> Held {
        Held::Text("bold", text.into())
    }

    /// A line that an editor copied by itself.
    fn line(text: &str) -> Held {
        Held::Text("line", text.into())
    }

    /// An app that takes its time, its clipboard, and a clock that only moves when told.
    struct Fake {
        holds: Held,
        /// What it copies when told to.
        selected: Option<Held>,
        /// Milliseconds it takes to copy, and to read the clipboard when it pastes.
        slow: u64,
        now: u64,
        /// When it copies something, and what, and when it pastes.
        copies: Option<(u64, Held)>,
        pastes: Option<u64>,
        pasted: Vec<Held>,
        touched: bool,
        loan: Option<Loan<Held>>,
        /// Another program has the clipboard to itself.
        closed: bool,
    }

    impl Fake {
        fn new(holds: Held, selected: Option<Held>) -> Self {
            Self {
                holds,
                selected,
                slow: 300,
                now: 0,
                copies: None,
                pastes: None,
                pasted: Vec::new(),
                touched: false,
                loan: None,
                closed: false,
            }
        }

        fn paste(
            &mut self,
            find: impl FnOnce(&mut Self) -> Result<Option<String>>,
        ) -> Result<bool> {
            let mut loan = self.loan.take();
            let pasted = paste(self, &mut loan, find);
            self.loan = loan;
            pasted
        }

        fn give_back(&mut self) -> Result<()> {
            let mut loan = self.loan.take();
            let given = give_back(self, &mut loan);
            self.loan = loan;
            given
        }

        fn change(&mut self, change: Change) -> Result<bool> {
            let changed = self.paste(|fake| Ok(selected(fake)?.map(|text| change.apply(&text))));
            if matches!(changed, Ok(true)) {
                self.wait(PASTES - SETTLES);
            }
            self.give_back().unwrap();
            changed
        }
    }

    impl Board for Fake {
        type Kept = Held;

        fn keep(&mut self) -> Result<Held> {
            ensure!(self.holds != Held::Fleeting, "cannot be put back");
            Ok(self.holds.clone())
        }

        fn put_back(&mut self, kept: &Held) -> Result<()> {
            ensure!(!self.closed, "closed");
            self.holds = kept.clone();
            Ok(())
        }

        fn text(&mut self) -> Result<Option<String>> {
            Ok(match &self.holds {
                Held::Text(_, text) => Some(text.clone()),
                _ => None,
            })
        }

        fn put(&mut self, text: &str) -> Result<()> {
            (self.holds, self.touched) = (plain(text), true);
            Ok(())
        }

        fn holds_unselected_line(&mut self) -> bool {
            matches!(self.holds, Held::Text("line", _))
        }
    }

    impl Desk for Fake {
        type Board = Self;

        fn board(&mut self) -> &mut Self {
            self
        }

        fn press_copy(&mut self) {
            let copied = self.selected.clone();
            self.copies = copied.map(|copied| (self.now + self.slow, copied));
        }

        fn press_paste(&mut self) {
            self.pastes = Some(self.now + self.slow);
        }

        fn wait(&mut self, time: Duration) {
            for _ in 0..time.as_millis() {
                self.now += 1;
                if let Some((_, copied)) = self.copies.take_if(|(at, _)| *at == self.now) {
                    self.holds = copied;
                }
                if self.pastes.take_if(|at| *at == self.now).is_some() {
                    self.pasted.push(self.holds.clone());
                }
            }
        }
    }

    #[test]
    fn changes_the_selection_and_nothing_in_the_clipboard() {
        for before in [rich("before"), Held::Picture, Held::Nothing, rich("straße")] {
            let mut fake = Fake::new(before.clone(), Some(rich("straße")));
            assert!(fake.change(Change::Upper).unwrap());
            assert_eq!(fake.pasted, [plain("STRASSE")], "over {before:?}");
            assert_eq!(fake.holds, before);
        }
    }

    #[test]
    fn waits_for_apps_that_are_slow() {
        let mut fake = Fake::new(rich("before"), Some(rich("a")));
        fake.slow = 500;
        assert!(fake.change(Change::Upper).unwrap());
        assert_eq!(fake.pasted, [plain("A")], "not what was there before");
        assert_eq!(fake.holds, rich("before"));
    }

    #[test]
    fn does_nothing_when_nothing_is_selected() {
        let mut fake = Fake::new(rich("before"), None);
        assert!(!fake.change(Change::Upper).unwrap());
        assert!(fake.pastes.is_none() && fake.pasted.is_empty());
        assert_eq!(fake.holds, rich("before"));
    }

    #[test]
    fn does_not_take_a_line_for_a_selection() {
        let mut fake = Fake::new(rich("before"), Some(line("all of it\n")));
        assert!(!fake.change(Change::Upper).unwrap());
        assert_eq!((fake.pastes, fake.holds), (None, rich("before")));
        // The same, but selected.
        let mut fake = Fake::new(rich("before"), Some(rich("all of it\n")));
        assert!(fake.change(Change::Upper).unwrap());

        let data = |selected: bool| {
            let json = format!(r#"{{"version":1,"isFromEmptySelection":{}}}"#, !selected);
            let units = json.encode_utf16().flat_map(u16::to_le_bytes);
            [0, 7, 9].into_iter().chain(units).collect::<Vec<u8>>()
        };
        assert!(tells_of_unselected_line(&data(false)));
        assert!(!tells_of_unselected_line(&data(true)) && !tells_of_unselected_line(b""));
    }

    #[test]
    fn leaves_alone_what_it_could_not_put_back() {
        let mut fake = Fake::new(Held::Fleeting, Some(rich("a")));
        let error = fake.change(Change::Upper).unwrap_err();
        assert_eq!(error.to_string(), "cannot be put back");
        assert!(!fake.touched && fake.copies.is_none());
        assert_eq!(fake.holds, Held::Fleeting);
    }

    #[test]
    fn puts_it_back_when_something_fails() {
        let mut fake = Fake::new(rich("before"), None);
        let failed = fake.paste(|fake| {
            fake.put("something")?;
            bail!("no")
        });
        assert_eq!(failed.unwrap_err().to_string(), "no");
        fake.closed = true;
        assert!(fake.give_back().is_err());
        fake.closed = false;
        fake.give_back().unwrap();
        assert_eq!(fake.holds, rich("before"), "at the second try");
        assert!(fake.pastes.is_none());
    }

    #[test]
    fn keeps_what_somebody_copies_meanwhile() {
        for later in [plain("later"), Held::Picture] {
            let mut fake = Fake::new(rich("before"), None);
            fake.copies = Some((400, later.clone()));
            assert!(fake.paste(|_| Ok(Some("é".into()))).unwrap());
            fake.wait(PASTES - SETTLES);
            fake.give_back().unwrap();
            assert_eq!(fake.pasted, [plain("é")]);
            assert_eq!(fake.holds, later);
        }
    }

    #[test]
    fn keeps_the_clipboard_through_two_pastes() {
        let mut fake = Fake::new(rich("before"), None);
        fake.slow = 150;
        for text in ["ö", "ß"] {
            assert!(fake.paste(|_| Ok(Some(text.into()))).unwrap());
        }
        assert_eq!(fake.pasted, [plain("ö"), plain("ß")]);
        assert_eq!(fake.now, 400, "the second one did not wait for all apps");
        fake.give_back().unwrap();
        assert_eq!(fake.holds, rich("before"));

        // What is copied between the two is kept instead.
        fake.paste(|_| Ok(Some("ö".into()))).unwrap();
        fake.holds = Held::Picture;
        fake.paste(|_| Ok(Some("ß".into()))).unwrap();
        fake.give_back().unwrap();
        assert_eq!(fake.holds, Held::Picture);
    }

    #[test]
    fn knows_the_shortcuts_of_terminals() {
        for (app, shortcuts) in [
            ("firefox", Shortcuts::Ctrl),
            ("Code.exe", Shortcuts::Ctrl),
            ("WindowsTerminal.exe", Shortcuts::CtrlShift),
            ("gnome-terminal-server", Shortcuts::CtrlShift),
            ("pwsh.exe", Shortcuts::Insert),
            ("xterm", Shortcuts::None),
            ("python3.13", Shortcuts::Careful),
            ("node.exe", Shortcuts::Careful),
        ] {
            assert_eq!(Shortcuts::of(Some(app)), shortcuts, "{app}");
        }
        assert_eq!(Shortcuts::of(None), Shortcuts::Careful);
        for (_, names) in TERMINALS {
            assert!(names.iter().all(|name| app_id(name) == **name));
        }
        // Ctrl+C alone would stop what runs in a terminal.
        assert_eq!(Shortcuts::CtrlShift.copy()[1], Key::LSHIFT);
        for shortcuts in [Shortcuts::Insert, Shortcuts::Careful] {
            assert_eq!(shortcuts.copy()[1], Key::INSERT);
        }
    }
}
