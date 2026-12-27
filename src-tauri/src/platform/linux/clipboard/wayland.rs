//! Wayland's clipboard, on the desktops that let programs in the background see it.

use std::collections::HashSet;
use std::io::Read;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use wl_clipboard_rs::copy::{self, MimeSource, Options, Source};
use wl_clipboard_rs::paste::{self, ClipboardType, Error, Seat};

use super::{Access, Contents};

pub struct Wayland;

pub fn works() -> bool {
    Wayland.forms(Instant::now()).is_ok()
}

/// Nothing there is no error.
fn found<T>(result: Result<T, Error>) -> Result<Option<T>> {
    match result {
        Ok(found) => Ok(Some(found)),
        Err(Error::NoSeats | Error::ClipboardEmpty | Error::NoMimeType) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

impl Access for Wayland {
    fn forms(&self, _: Instant) -> Result<Vec<String>> {
        let forms = paste::get_mime_types_ordered(ClipboardType::Regular, Seat::Unspecified);
        Ok(found(forms)?.unwrap_or_default())
    }

    fn read(&self, form: &str, until: Instant) -> Result<Option<Vec<u8>>> {
        let form = paste::MimeType::Specific(form);
        let asked = paste::get_contents(ClipboardType::Regular, Seat::Unspecified, form);
        let Some((mut pipe, _)) = found(asked)? else {
            return Ok(None);
        };
        // Its own thread, as a program that hangs would never end this.
        let (done, read) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = done.send(pipe.read_to_end(&mut bytes).map(|_| bytes));
        });
        let left = until.saturating_duration_since(Instant::now());
        let bytes = read
            .recv_timeout(left)
            .context("the program that has the clipboard does not answer")?;
        Ok(Some(bytes?))
    }

    fn write(&self, contents: Contents) -> Result<()> {
        if contents.is_empty() {
            return Ok(copy::clear(copy::ClipboardType::Regular, copy::Seat::All)?);
        }
        let names: HashSet<String> = contents.iter().map(|(name, _)| name.clone()).collect();
        let sources = contents.into_iter().map(|(name, bytes)| MimeSource {
            source: Source::Bytes(bytes.into()),
            mime_type: copy::MimeType::Specific(name),
        });
        let mut options = Options::new();
        options.omit_additional_text_mime_types(true);
        options.copy_multi(sources.collect())?;
        // Another thread hands it over. An app told to paste before that would get what was
        // there before.
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            if self.forms(until)?.into_iter().collect::<HashSet<_>>() == names {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(5));
        }
        bail!("the desktop did not take what was put in the clipboard")
    }
}
