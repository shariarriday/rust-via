//! The language the app in front types in, what its keys write, and Caps Lock.

use std::{mem, ptr};

use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SENGLISHDISPLAYNAME,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, HKL, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, ToUnicodeEx,
    VK_CAPITAL, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
};

use crate::keys::Key;
use crate::platform::{Language, Legends, legends_by};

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

/// What the keys write in the window that has the keys now.
pub fn legends() -> Option<Legends> {
    let layout = layout_in_use();
    Some(legends_by(|key, shift| write(key, shift, layout)))
}

/// Windows keeps a layout for each window. The page in this app's window is one of another
/// program, and the layout changes there only.
fn layout_in_use() -> HKL {
    // SAFETY: plain queries; `info` has the size it says, and zeros are valid in it.
    unsafe {
        let front = GetForegroundWindow();
        let mut info: GUITHREADINFO = mem::zeroed();
        info.cbSize = mem::size_of::<GUITHREADINFO>() as u32;
        let thread = GetWindowThreadProcessId(front, ptr::null_mut());
        let told = GetGUIThreadInfo(thread, &mut info) != 0 && !info.hwndFocus.is_null();
        let window = if told { info.hwndFocus } else { front };
        GetKeyboardLayout(GetWindowThreadProcessId(window, ptr::null_mut()))
    }
}

fn write(key: Key, shift: bool, layout: HKL) -> Option<String> {
    /// An accent the user has typed still waits for its letter.
    const LEAVE_ACCENTS: u32 = 1 << 2;
    let mut held = [0u8; 256];
    if shift {
        held[usize::from(VK_SHIFT)] = 0x80;
    }
    let mut text = [0u16; 8];
    let scan = u32::from(key.scan_code());
    // SAFETY: plain calls; the state has 256 bytes, and `text` the length that is told.
    let len = unsafe {
        let key = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, layout);
        let (state, room) = (held.as_ptr(), text.len() as i32);
        ToUnicodeEx(
            key,
            scan,
            state,
            text.as_mut_ptr(),
            room,
            LEAVE_ACCENTS,
            layout,
        )
    };
    // Less than none is an accent, by itself in the first place.
    let len = if len < 0 { 1 } else { len as usize };
    text.get(..len).map(String::from_utf16_lossy)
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
