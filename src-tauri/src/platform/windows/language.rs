//! The language the app in front types in, and Caps Lock.

use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SENGLISHDISPLAYNAME,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::platform::Language;

/// Tells which language is in use. Windows keeps one for each window.
pub struct Languages {
    /// Some windows, such as consoles, do not tell.
    last: Option<(u32, Language)>,
}

impl Languages {
    pub fn new() -> Self {
        Self { last: None }
    }

    pub fn current(&mut self) -> Option<Language> {
        // SAFETY: plain queries; the process id is not asked for.
        let layout = unsafe {
            let window = GetForegroundWindow();
            GetKeyboardLayout(GetWindowThreadProcessId(window, std::ptr::null_mut()))
        };
        // The lower half is the language, the upper one the layout of the keys.
        let id = layout as usize as u32 & 0xFFFF;
        if id != 0 && self.last.as_ref().is_none_or(|(last, _)| *last != id) {
            self.last = describe(id).map(|language| (id, language));
        }
        self.last.as_ref().map(|(_, language)| language.clone())
    }
}

fn describe(id: u32) -> Option<Language> {
    const LONGEST: usize = 128;
    let text = |buffer: &[u16], len: i32| {
        // The length counts the zero at the end.
        let len = usize::try_from(len).ok()?.checked_sub(1)?;
        Some(String::from_utf16_lossy(&buffer[..len]))
    };
    let (mut code, mut name) = ([0u16; LONGEST], [0u16; LONGEST]);
    // SAFETY: both calls get buffers with their lengths, and `code` ends with a
    // zero when the first one worked.
    unsafe {
        let len = LCIDToLocaleName(id, code.as_mut_ptr(), LONGEST as i32, 0);
        let known = text(&code, len)?;
        let len = GetLocaleInfoEx(
            code.as_ptr(),
            LOCALE_SENGLISHDISPLAYNAME,
            name.as_mut_ptr(),
            LONGEST as i32,
        );
        Some(Language {
            name: text(&name, len).unwrap_or_else(|| known.clone()),
            code: known,
        })
    }
}

pub fn caps_lock() -> bool {
    // SAFETY: a plain query; the lowest bit says whether it is on.
    unsafe { GetKeyState(VK_CAPITAL.into()) & 1 != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_languages() {
        let german = describe(0x0407).unwrap();
        assert_eq!(
            (german.code.as_str(), german.name.as_str()),
            ("de-DE", "German (Germany)")
        );
    }
}
