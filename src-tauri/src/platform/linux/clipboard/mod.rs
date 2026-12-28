//! The clipboard, with everything in it. A program offers what it copied in several forms:
//! plain text, text with formatting, and some that only it can read. Whoever has the
//! clipboard hands them out on request, which this app does for what it puts there.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};

use super::on_wayland;

mod wayland;
mod x11;

/// The names of the forms and what they hold.
pub type Contents = Vec<(String, Vec<u8>)>;

/// How long a program may take to hand out all of it.
const PATIENCE: Duration = Duration::from_secs(2);
/// X11 needs another way for anything larger.
const LARGEST: usize = 15 << 20;

/// UTF-8 comes first.
const TEXTS: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    LATIN,
];
const LATIN: &str = "STRING";

/// What X11 programs offer besides the contents. Asking for some of it does things:
/// `DELETE` has the program delete what was selected.
const NO_CONTENTS: [&str; 9] = [
    "TARGETS",
    "MULTIPLE",
    "TIMESTAMP",
    "SAVE_TARGETS",
    "DELETE",
    "INSERT_SELECTION",
    "INSERT_PROPERTY",
    // The same text in encodings of the past.
    "TEXT",
    "COMPOUND_TEXT",
];

/// Has programs that keep a history of the clipboard leave this out.
const NOT_FOR_HISTORY: (&str, &[u8]) = ("x-kde-passwordManagerHint", b"secret");

/// How programs get at the clipboard.
trait Access: Send {
    /// The names of the forms it comes in; none when it is empty.
    fn forms(&self, until: Instant) -> Result<Vec<String>>;
    /// What one of them holds, if the program hands it out after all.
    fn read(&self, form: &str, until: Instant) -> Result<Option<Vec<u8>>>;
    /// Puts this in its place, or empties it.
    fn write(&self, contents: Contents) -> Result<()>;
}

fn connect() -> Result<Box<dyn Access>> {
    // GNOME shares the clipboard with X11 programs only.
    if on_wayland() && wayland::works() {
        return Ok(Box::new(wayland::Wayland));
    }
    let x11 = x11::X11::connect().context("cannot get at the clipboard")?;
    Ok(Box::new(x11))
}

/// Whether the clipboard can be used. What is in it is neither read nor changed.
pub fn clipboard_in_reach() -> Result<()> {
    match on_wayland() && wayland::works() {
        true => Ok(()),
        false => x11::in_reach().context("cannot get at the clipboard"),
    }
}

#[derive(Default)]
pub struct Clipboard(Option<Box<dyn Access>>);

impl Clipboard {
    fn access(&mut self) -> Result<&dyn Access> {
        if self.0.is_none() {
            self.0 = Some(connect()?);
        }
        Ok(self.0.as_deref().expect("connected above"))
    }

    /// Everything in it, to put it back later. Fails when that would not be possible.
    pub fn keep(&mut self) -> Result<Contents> {
        keep(self.access()?)
    }

    pub fn put_back(&mut self, contents: &Contents) -> Result<()> {
        self.access()?.write(contents.clone())
    }

    /// The text in it, if it holds any.
    pub fn text(&mut self) -> Result<Option<String>> {
        text(self.access()?)
    }

    /// Replaces it for a moment.
    pub fn put(&mut self, text: &str) -> Result<()> {
        let texts = TEXTS.into_iter().filter(|form| *form != LATIN);
        let mut contents: Contents = texts.map(|form| (form.into(), text.into())).collect();
        contents.push((NOT_FOR_HISTORY.0.into(), NOT_FOR_HISTORY.1.into()));
        self.access()?.write(contents)
    }
}

fn keep(access: &dyn Access) -> Result<Contents> {
    let until = Instant::now() + PATIENCE;
    let offered = access.forms(until)?;
    let mut kept = Contents::new();
    for form in to_keep(&offered) {
        if let Some(bytes) = access.read(form, until)? {
            ensure!(
                bytes.len() <= LARGEST,
                "what is in the clipboard now is too large to put it back afterwards"
            );
            kept.push((form.to_owned(), bytes));
        }
    }
    ensure!(
        !kept.is_empty() || offered.is_empty(),
        "what is in the clipboard now could not be put back afterwards"
    );
    Ok(kept)
}

/// The forms that matter. Programs offer a picture in a dozen, made when asked for, which
/// takes long: PNG has all of it, except for drawings.
fn to_keep(offered: &[String]) -> impl Iterator<Item = &str> {
    const PNG: &str = "image/png";
    let png = offered.iter().any(|form| form == PNG);
    let offered = offered.iter().map(String::as_str);
    offered.filter(move |form| {
        let other = form.starts_with("image/") && *form != PNG && !form.contains("svg");
        !(png && other) && !NO_CONTENTS.contains(form)
    })
}

fn text(access: &dyn Access) -> Result<Option<String>> {
    let until = Instant::now() + PATIENCE;
    let offered = access.forms(until)?;
    let Some(form) = TEXTS
        .into_iter()
        .find(|form| offered.iter().any(|o| o == form))
    else {
        return Ok(None);
    };
    let bytes = access.read(form, until)?;
    Ok(bytes.map(|bytes| match form {
        LATIN => bytes.into_iter().map(char::from).collect(),
        _ => String::from_utf8_lossy(&bytes).into_owned(),
    }))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A program that offers these forms, and what was asked of it. It hands out none
    /// that is empty.
    #[derive(Default)]
    struct Offer {
        forms: Vec<(&'static str, Vec<u8>)>,
        asked: RefCell<Vec<String>>,
    }

    fn offer(forms: &[(&'static str, &[u8])]) -> Offer {
        Offer {
            forms: forms.iter().map(|(n, b)| (*n, b.to_vec())).collect(),
            ..Offer::default()
        }
    }

    impl Access for Offer {
        fn forms(&self, _: Instant) -> Result<Vec<String>> {
            Ok(self.forms.iter().map(|(n, _)| n.to_string()).collect())
        }

        fn read(&self, form: &str, _: Instant) -> Result<Option<Vec<u8>>> {
            self.asked.borrow_mut().push(form.into());
            let bytes = self.forms.iter().find(|(name, _)| *name == form);
            Ok(bytes.map(|(_, b)| b.clone()).filter(|b| !b.is_empty()))
        }

        fn write(&self, _: Contents) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn keeps_all_that_was_copied() {
        let copied = offer(&[
            ("TARGETS", b"x"),
            ("text/html", b"<b>a</b>"),
            ("DELETE", b"x"),
            ("private/form", b"\0\x01"),
            ("broken", b""),
            ("UTF8_STRING", b"a"),
        ]);
        let kept = keep(&copied).unwrap();
        let names: Vec<&str> = kept.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["text/html", "private/form", "UTF8_STRING"]);
        assert_eq!(kept[1].1, b"\0\x01");
        // Asking for that would delete the selected text.
        assert!(!copied.asked.borrow().contains(&"DELETE".into()));
        assert!(keep(&offer(&[])).unwrap().is_empty(), "nothing to lose");
    }

    #[test]
    fn keeps_a_picture_once() {
        let picture = offer(&[("image/bmp", b"b"), ("image/png", b"p")]);
        assert_eq!(keep(&picture).unwrap().len(), 1);
        assert_eq!(*picture.asked.borrow(), ["image/png"]);
        let drawing = offer(&[("image/svg+xml", b"s"), ("image/png", b"p")]);
        assert_eq!(keep(&drawing).unwrap().len(), 2);
        let without = offer(&[("image/bmp", b"b"), ("image/x", b"x")]);
        assert_eq!(keep(&without).unwrap().len(), 2);
    }

    #[test]
    fn refuses_what_it_could_not_put_back() {
        let error = |forms: &[_]| keep(&offer(forms)).unwrap_err().to_string();
        assert!(error(&[("private/form", b"")]).contains("could not be put back"));
        let large = vec![0; LARGEST + 1];
        assert!(error(&[("image/png", &large)]).contains("too large"));
    }

    #[test]
    fn reads_the_best_text() {
        let read = |forms: &[_]| text(&offer(forms)).unwrap();
        let both = [("STRING", &b"\xe9"[..]), ("UTF8_STRING", "é→".as_bytes())];
        assert_eq!(read(&both).unwrap(), "é→");
        assert_eq!(read(&both[..1]).unwrap(), "é");
        assert_eq!(read(&[("image/png", b"p")]), None);
    }
}
