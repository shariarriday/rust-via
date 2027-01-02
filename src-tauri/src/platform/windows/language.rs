//! The layouts the app in front can type in, what their keys write, and Caps Lock.

use std::{mem, ptr};

use anyhow::{Result, ensure};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SENGLISHDISPLAYNAME,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows_sys::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, GetKeyboardLayoutList, HKL, MAPVK_VSC_TO_VK_EX,
    MapVirtualKeyExW, ToUnicodeEx, VK_CAPITAL, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    MSG, PM_REMOVE, PeekMessageW, PostMessageW, WM_INPUTLANGCHANGEREQUEST, WM_KEYFIRST, WM_KEYLAST,
};
use windows_sys::w;

use super::desktop::{front_is_out_of_reach, is_console};
use crate::keys::Key;
use crate::platform::layouts::{comes, has_input_method, legends_of, writing_by};
use crate::platform::{Language, Layout, Layouts, Legends, Letter, Writing};

/// Tells which language is in use. Windows keeps one for each window.
pub struct Languages {
    /// Some windows do not tell.
    last: Option<(u32, Language)>,
}

impl Languages {
    pub fn new() -> Self {
        Self { last: None }
    }

    pub fn current(&mut self) -> Option<Language> {
        let id = language_of(layout_in_use());
        if id != 0 && self.last.as_ref().is_none_or(|(last, _)| *last != id) {
            self.last = describe(id).map(|language| (id, language));
        }
        self.last.as_ref().map(|(_, language)| language.clone())
    }

    /// The layout in use, as its `Layout::id`.
    pub fn layout(&mut self) -> Option<u64> {
        id_in_use()
    }
}

/// The lower half of a layout is the language, the upper one says how the keys are laid out.
fn language_of(layout: HKL) -> u32 {
    layout as usize as u32 & 0xFFFF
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

/// The layouts the user has set up, by the names Windows shows in English.
pub fn layouts() -> Result<Layouts> {
    let mut all = [ptr::null_mut(); 64];
    // SAFETY: the buffer and its length match.
    let count = unsafe { GetKeyboardLayoutList(all.len() as i32, all.as_mut_ptr()) };
    let all = &all[..count.max(0) as usize];
    ensure!(
        !all.is_empty(),
        "Windows does not tell its keyboard layouts"
    );
    let languages: Vec<String> = all
        .iter()
        .map(|layout| describe(language_of(*layout)).map_or("Unknown".into(), |l| l.name))
        .collect();
    let named = all.iter().zip(&languages).map(|(layout, language)| {
        // Of each language there is usually one.
        let twins = languages.iter().filter(|other| *other == language).count();
        let keys = (twins > 1).then(|| keys_name(*layout)).flatten();
        Layout {
            id: id_of(*layout),
            name: keys.map_or(language.clone(), |keys| format!("{language}, {keys}")),
        }
    });
    let all: Vec<Layout> = named.collect();
    let now = id_in_use();
    Ok(Layouts {
        now: all.iter().position(|layout| Some(layout.id) == now),
        all,
    })
}

fn id_of(layout: HKL) -> u64 {
    layout as usize as u64
}

fn id_in_use() -> Option<u64> {
    let layout = layout_in_use();
    (!layout.is_null()).then(|| id_of(layout))
}

/// What Windows calls the way the keys are laid out, such as `United States-International`.
fn keys_name(layout: HKL) -> Option<String> {
    let keys = layout as usize as u32 >> 16;
    let known = LayoutKeys::open()?;
    let folder = match keys >> 12 {
        // Those that are no language's first one have a number of their own, which only the
        // list tells.
        0xF => {
            let number = format!("{:04x}", keys & 0xFFF);
            let has_number = |folder: &String| {
                let id = known.text(folder, "Layout Id");
                id.is_some_and(|id| id.eq_ignore_ascii_case(&number))
            };
            known.folders().find(has_number)?
        }
        0xE => format!("{:08x}", layout as usize as u32),
        _ => format!("{keys:08x}"),
    };
    known.text(&folder, "Layout Text")
}

/// The list of all layouts in the registry.
struct LayoutKeys(HKEY);

impl LayoutKeys {
    fn open() -> Option<Self> {
        let path = w!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts");
        let mut key = ptr::null_mut();
        // SAFETY: the path ends with a zero, and `key` is closed by `drop`.
        let opened = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &mut key) };
        (opened == ERROR_SUCCESS).then_some(Self(key))
    }

    fn folders(&self) -> impl Iterator<Item = String> {
        (0..).map_while(|at| {
            let mut name = [0u16; 64];
            let mut len = name.len() as u32;
            let (to, none) = (name.as_mut_ptr(), ptr::null_mut());
            // SAFETY: the buffer and its length match, and the others may be null.
            let found = unsafe {
                RegEnumKeyExW(
                    self.0,
                    at,
                    to,
                    &mut len,
                    ptr::null(),
                    none,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..len as usize]))
        })
    }

    fn text(&self, folder: &str, value: &str) -> Option<String> {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (folder, value) = (wide(folder), wide(value));
        let mut text = [0u16; 256];
        let mut size = size_of_val(&text) as u32;
        let to = text.as_mut_ptr().cast();
        // SAFETY: both names end with a zero, and `size` is that of the buffer.
        let found = unsafe {
            RegGetValueW(
                self.0,
                folder.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                to,
                &mut size,
            )
        };
        let text = text.split(|unit| *unit == 0).next()?;
        (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(text))
    }
}

impl Drop for LayoutKeys {
    fn drop(&mut self) {
        // SAFETY: opened above, and used no more.
        unsafe { RegCloseKey(self.0) };
    }
}

/// Asks the window that has the keys to change its layout, as the taskbar does, and sees
/// whether it did.
pub fn use_layout(wanted: &Layout) -> Result<()> {
    if id_in_use() == Some(wanted.id) {
        return Ok(());
    }
    ensure!(
        !front_is_out_of_reach(),
        "Windows does not let others change the keyboard layout of an app that runs as administrator"
    );
    // SAFETY: a plain query.
    let front = unsafe { GetForegroundWindow() };
    ensure!(!front.is_null(), "no window is in front");
    // Some leave it to the window around them.
    let mut windows = vec![window_with_keys(), front];
    windows.dedup();
    let switched = windows.into_iter().any(|window| {
        let request = WM_INPUTLANGCHANGEREQUEST;
        // SAFETY: only posts a message, and the layout is one of the user's.
        unsafe { PostMessageW(window, request, 0, wanted.id as isize) };
        comes(wanted, id_in_use)
    });
    // Whoever does not tell may have switched all the same.
    ensure!(
        switched || id_in_use().is_none(),
        "the app in front did not change to \"{}\"",
        wanted.name
    );
    Ok(())
}

/// What the keys write in the window that has the keys now.
pub fn legends() -> Option<Legends> {
    let layout = layout_in_use();
    (!layout.is_null()).then(|| legends_of(writing_in(layout)))
}

/// What the keys write in a layout.
pub fn writing(layout: &Layout) -> Option<Writing> {
    (!composes(layout)).then(|| writing_in(layout.id as usize as HKL))
}

/// Whether an input method puts characters together from what the keys write. Windows does
/// not tell, so it goes by the language.
pub fn composes(layout: &Layout) -> bool {
    has_input_method(language_of(layout.id as usize as HKL))
}

fn writing_in(layout: HKL) -> Writing {
    writing_by(|key, shift| write(key, shift, layout))
}

/// The window the keys go to. The page in this app's window is one of another program, and
/// a Store app's is inside one of Windows.
fn window_with_keys() -> HWND {
    // SAFETY: plain queries; `info` has the size it says, and zeros are valid in it.
    unsafe {
        let front = GetForegroundWindow();
        let mut info: GUITHREADINFO = mem::zeroed();
        info.cbSize = mem::size_of::<GUITHREADINFO>() as u32;
        let thread = GetWindowThreadProcessId(front, ptr::null_mut());
        if GetGUIThreadInfo(thread, &mut info) != 0 && !info.hwndFocus.is_null() {
            return info.hwndFocus;
        }
        let class = w!("Windows.UI.Core.CoreWindow");
        let inside = FindWindowExW(front, ptr::null_mut(), class, ptr::null());
        if inside.is_null() { front } else { inside }
    }
}

/// Windows keeps a layout for each thread that has windows; null when it does not tell.
fn layout_in_use() -> HKL {
    let window = window_with_keys();
    // SAFETY: plain queries.
    unsafe {
        // The old console says it belongs to the program that runs in it. The window for its
        // input methods does not.
        let asked = match is_console(window) {
            true => ImmGetDefaultIMEWnd(window),
            false => window,
        };
        match GetWindowThreadProcessId(asked, ptr::null_mut()) {
            // That would be this thread's.
            0 => ptr::null_mut(),
            thread => GetKeyboardLayout(thread),
        }
    }
}

fn write(key: Key, shift: bool, layout: HKL) -> Option<Letter> {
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
    let is_accent = len < 0;
    let len = if is_accent { 1 } else { len as usize };
    let text = text.get(..len).map(String::from_utf16_lossy)?;
    Some(Letter { text, is_accent })
}

/// For a thread without windows.
pub fn caps_lock() -> bool {
    let mut message = MSG::default();
    // SAFETY: plain queries, and room for a message. Only messages about keys are taken, which
    // this thread gets none of, as it has no window.
    unsafe {
        // What a thread knows about the keys changes only while it looks for such messages.
        while PeekMessageW(
            &mut message,
            ptr::null_mut(),
            WM_KEYFIRST,
            WM_KEYLAST,
            PM_REMOVE,
        ) != 0
        {}
        // The lowest bit says whether it is on.
        GetKeyState(VK_CAPITAL.into()) & 1 != 0
    }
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

    /// Those this computer has. Nothing is switched.
    #[test]
    fn reads_the_layouts_of_this_computer() {
        let all = layouts().unwrap().all;
        for (n, layout) in all.iter().enumerate() {
            let written = writing(layout).map(|writing| writing.len());
            println!("layout {n}: {written:?} keys write");
            assert!(!layout.name.is_empty());
            assert!(written.is_none_or(|keys| keys > 30));
        }
        assert!(!all.is_empty());
    }

    #[test]
    fn names_layouts() {
        let name = |layout: usize| keys_name(layout as HKL);
        assert_eq!(name(0x0409_0409).as_deref(), Some("US"));
        let international = name(0xF001_0409);
        assert_eq!(
            international.as_deref(),
            Some("United States-International")
        );
        assert_eq!(name(0xFFFF_0409), None);
    }
}
