//! The clipboard, with everything in it. Windows keeps what was copied in several formats:
//! plain text, text with formatting, pictures, files, and some that only one program reads.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};
use std::{io, ptr, slice, thread};

use anyhow::{Result, bail, ensure};
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows_sys::Win32::Graphics::Gdi::{GetEnhMetaFileBits, SetEnhMetaFileBits};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};
use windows_sys::core::w;

use super::answering::answers;

/// The formats, by their numbers, and what they hold.
pub type Contents = Vec<(u32, Vec<u8>)>;

const TEXT: u32 = 13;
const FILES: u32 = 15;
/// Drawings, which Windows hands out in a way of their own.
const DRAWING: u32 = 14;

/// Handles of pictures and the like, which are no bytes. Windows makes them from other
/// formats when somebody asks: bitmaps, palettes and older drawings.
const MADE_BY_WINDOWS: [u32; 3] = [2, 9, 3];
/// Formats from here to there belong to the program that has the clipboard.
const PRIVATE: RangeInclusive<u32> = 0x80..=0x3FF;

/// How long a program may take to hand out all of it.
const PATIENCE: Duration = Duration::from_secs(2);

/// Whether the clipboard can be used. What is in it is neither read nor changed.
pub fn clipboard_in_reach() -> Result<()> {
    check_owner()?;
    Open::new().map(drop)
}

#[derive(Default)]
pub struct Clipboard {
    /// That there was no text in it, or an empty one, and the number it had then, which
    /// grows with each change. While it is open here no app can copy, so it is only opened
    /// when there is something new.
    seen: Option<(u32, Option<String>)>,
}

impl Clipboard {
    /// Everything in it, to put it back later. Fails when that would not be possible.
    pub fn keep(&mut self) -> Result<Contents> {
        check_owner()?;
        Open::new()?.keep()
    }

    pub fn put_back(&mut self, contents: &Contents) -> Result<()> {
        Open::new()?.write(contents)
    }

    /// The text in it, if it holds any.
    pub fn text(&mut self) -> Result<Option<String>> {
        // SAFETY: a plain query.
        let now = unsafe { GetClipboardSequenceNumber() };
        if let Some((at, text)) = &self.seen
            && *at == now
        {
            return Ok(text.clone());
        }
        check_owner()?;
        let text = Open::new()?.read(TEXT).map(|bytes| decode(&bytes));
        // Nothing the user copied stays in memory here.
        let empty = text.as_ref().is_none_or(String::is_empty);
        self.seen = empty.then(|| (now, text.clone()));
        Ok(text)
    }

    /// Replaces it for a moment.
    pub fn put(&mut self, text: &str) -> Result<()> {
        let units = text.encode_utf16().chain([0]);
        let bytes = units.flat_map(u16::to_le_bytes).collect();
        Open::new()?.write(&[(TEXT, bytes)])
    }
}

/// Text ends with a zero, whatever comes after it.
fn decode(bytes: &[u8]) -> String {
    let units = bytes.as_chunks::<2>().0.iter().copied();
    let units = units.map(u16::from_le_bytes).take_while(|unit| *unit != 0);
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Programs may hand out what they copied only when asked. Windows would wait for one that
/// hangs, with the clipboard closed to everyone.
fn check_owner() -> Result<()> {
    // SAFETY: a plain query.
    let owner = unsafe { GetClipboardOwner() };
    ensure!(
        owner.is_null() || answers(owner),
        "the program that has the clipboard does not answer"
    );
    Ok(())
}

/// A window that is never shown. Windows promises to take something for the clipboard only from
/// whoever has opened it for a window.
struct Hidden(HWND);

impl Hidden {
    fn new() -> Result<Self> {
        let (kind, none, about) = (w!("STATIC"), ptr::null_mut(), ptr::null());
        // SAFETY: a plain call with a class that Windows has. Nobody sends such a window
        // anything by themselves, so it needs no message loop. `drop` takes it away.
        let window = unsafe {
            CreateWindowExW(
                0,
                kind,
                kind,
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                none,
                none,
                about,
            )
        };
        ensure!(
            !window.is_null(),
            "Windows refused: {}",
            io::Error::last_os_error()
        );
        Ok(Self(window))
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: made by this thread, which alone has it.
        unsafe { DestroyWindow(self.0) };
    }
}

/// The clipboard, open for this thread and closed to everyone else.
struct Open {
    _window: Hidden,
}

impl Open {
    fn new() -> Result<Self> {
        let window = Hidden::new()?;
        let until = Instant::now() + Duration::from_millis(500);
        loop {
            // SAFETY: a plain call with a window of this thread; `drop` closes it again.
            if unsafe { OpenClipboard(window.0) } != 0 {
                return Ok(Self { _window: window });
            }
            ensure!(
                Instant::now() < until,
                "another program does not let go of the clipboard"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn keep(&self) -> Result<Contents> {
        let until = Instant::now() + PATIENCE;
        let not_kept = not_kept();
        let mut kept = Contents::new();
        let (mut format, mut empty) = (0, true);
        loop {
            // SAFETY: the clipboard is open. 0 begins the list, and ends it.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            empty = false;
            let made = MADE_BY_WINDOWS.contains(&format);
            if made || PRIVATE.contains(&format) || not_kept.contains(&format) {
                continue;
            }
            kept.extend(self.read(format).map(|bytes| (format, bytes)));
            ensure!(
                Instant::now() < until,
                "what is in the clipboard now is too large to put it back afterwards"
            );
        }
        // Files in an archive or a mail are fetched from the program one by one.
        let fetched = self.has(register(w!("FileContents"))) && !self.has(FILES);
        ensure!(
            empty || !kept.is_empty() && !fetched,
            "what is in the clipboard now could not be put back afterwards"
        );
        Ok(kept)
    }

    fn has(&self, format: u32) -> bool {
        // SAFETY: a plain query.
        unsafe { IsClipboardFormatAvailable(format) != 0 }
    }

    fn read(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, and stays so while its data is read. The handle
        // belongs to it. For these formats it is one of global memory, except for drawings,
        // and the memory is as long as `GlobalSize` tells.
        unsafe {
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            if format == DRAWING {
                let size = GetEnhMetaFileBits(handle, 0, ptr::null_mut());
                let mut bytes = vec![0; size as usize];
                let read = GetEnhMetaFileBits(handle, size, bytes.as_mut_ptr());
                return (read != 0).then_some(bytes);
            }
            let start = GlobalLock(handle).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = slice::from_raw_parts(start, GlobalSize(handle)).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }

    /// Puts this in its place, for programs that paste but not for the clipboard's history:
    /// that has all of it already, or never needs it.
    fn write(&self, contents: &[(u32, Vec<u8>)]) -> Result<()> {
        // SAFETY: the clipboard is open.
        if unsafe { EmptyClipboard() } == 0 {
            bail!("Windows did not empty the clipboard");
        }
        if contents.is_empty() {
            return Ok(());
        }
        // The rest has to go back also when one of them fails.
        let mut done = Ok(());
        for (format, bytes) in contents {
            done = self.add(*format, bytes).and(done);
        }
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            self.add(register(name), &0u32.to_le_bytes())?;
        }
        done
    }

    fn add(&self, format: u32, bytes: &[u8]) -> Result<()> {
        // SAFETY: the clipboard is open and emptied. It takes the handle over, unless it
        // refuses it.
        unsafe {
            let handle = match format {
                DRAWING => SetEnhMetaFileBits(bytes.len() as u32, bytes.as_ptr()),
                _ => global(bytes),
            };
            if handle.is_null() || SetClipboardData(format, handle).is_null() {
                if format != DRAWING {
                    GlobalFree(handle);
                }
                bail!("Windows did not take what was put in the clipboard");
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: this thread has opened it. Its window goes only after this.
        unsafe { CloseClipboard() };
    }
}

/// Copies bytes to memory that the clipboard can take over; null when there is none.
fn global(bytes: &[u8]) -> HANDLE {
    // SAFETY: the memory is new and as long as the bytes. Windows refuses none at all.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        let start = GlobalLock(handle);
        if !start.is_null() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), start.cast(), bytes.len());
            GlobalUnlock(handle);
        }
        handle
    }
}

/// The number of a format that programs have agreed on.
fn register(name: *const u16) -> u32 {
    // SAFETY: `name` ends with a zero, as all that `w!` makes.
    unsafe { RegisterClipboardFormatW(name) }
}

/// Formats that point to the program they came from, and mean nothing without it.
fn not_kept() -> [u32; 6] {
    [
        w!("DataObject"),
        w!("Ole Private Data"),
        w!("Link Source"),
        w!("Link Source Descriptor"),
        w!("ObjectLink"),
        w!("OwnerLink"),
    ]
    .map(register)
}
