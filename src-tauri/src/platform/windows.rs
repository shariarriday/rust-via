//! Windows: a low-level keyboard hook watches keys (see `hook`), SendInput presses
//! them, and GDI samples the screen.
//!
//! The hook sees every keyboard, so bindings also apply to a laptop's own keys.

use std::ops::Range;
use std::{mem, ptr};

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, HALFTONE,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO, MONITORINFOEXW, ReleaseDC, SRCCOPY, SelectObject,
    SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, SendInput,
};

use super::{Area, Display, note_typed};
use crate::color::Rgb;
use crate::engine::Press;
use crate::keys::{self, Key};

mod activity;
mod alerts;
mod answering;
mod apps;
mod audio;
mod brightness;
mod clipboard;
mod desktop;
mod hook;
mod language;
mod overlay;
mod plugs;
mod power;
mod presence;
mod sensors;
mod sound;
pub use activity::Watcher;
pub use alerts::Alerts;
pub use apps::{Start, launch, listed_apps};
pub use audio::Recording;
pub use brightness::{display_in_front, panel_of};
pub use clipboard::{Clipboard, Contents, clipboard_in_reach};
pub use desktop::{Foreground, app_in_front, can_raise, keep_on_top, place_window, raise, start};
pub use hook::{can_watch_keys, watch_keys, watches_keys};
pub use language::{Languages, caps_lock, composes, layouts, legends, use_layout, writing};
pub use overlay::{hide_overlay, show_overlay};
pub use plugs::watch_plugs;
pub use power::{Awake, power, sleep_is_screen_off};
pub use presence::{Presence, clock};
pub use sensors::{CPU_TEMPERATURE_HELP, Sensors};
pub use sound::{
    Stream, VolumeWatcher, is_muted, loudness, microphone, mute_microphone, set_volume,
    sound_outputs, streams, turn_microphone, use_sound_output, usual_microphones,
};

pub fn on_wayland() -> bool {
    false
}

/// `SendInput` types any character.
pub fn untypable(_: &str) -> Option<Range<usize>> {
    None
}

/// Presses keys for the user.
#[derive(Clone)]
pub struct Output;

impl Output {
    pub fn key(&mut self, key: Key, press: Press) {
        send(&[scan_input(key.scan_code(), press == Press::Up)]);
    }

    /// Whether keys pressed now would arrive anywhere.
    pub fn check(&self) -> Result<()> {
        Ok(())
    }

    /// Presses keys together, letters by what they type: a Dvorak keyboard has V elsewhere.
    pub fn chord(&mut self, keys: &[Key]) {
        let input = |key: Key, up| match keys::typed(key, false) {
            Some(letter) if letter.is_ascii_lowercase() => {
                let flags = if up { KEYEVENTF_KEYUP } else { 0 };
                vk_input(letter.to_ascii_uppercase() as u16, flags)
            }
            _ => scan_input(key.scan_code(), up),
        };
        let downs = keys.iter().map(|&key| input(key, false));
        let ups = keys.iter().rev().map(|&key| input(key, true));
        // All in one go, so that no other key comes in between.
        send(&downs.chain(ups).collect::<Vec<_>>());
    }

    pub fn text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' | '\t' => {
                    let code = (if c == '\n' { Key::ENTER } else { Key::TAB }).scan_code();
                    send(&[scan_input(code, false), scan_input(code, true)]);
                }
                '\r' => {}
                _ => {
                    for &unit in c.encode_utf16(&mut [0; 2]).iter() {
                        send(&[
                            input(unit, KEYEVENTF_UNICODE),
                            input(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                        ]);
                    }
                }
            }
        }
    }
}

impl Output {
    /// Taps virtual key 0xE8, which is unassigned: no app reacts to it, but
    /// Windows no longer sees Win or Alt pressed and released alone.
    pub fn mask(&mut self) {
        send(&[vk_input(0xE8, 0), vk_input(0xE8, KEYEVENTF_KEYUP)]);
    }
}

fn vk_input(vk: u16, flags: u32) -> INPUT {
    let mut input = input(0, flags);
    input.Anonymous.ki.wVk = vk;
    input
}

fn scan_input(code: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE;
    if code >> 8 == 0xE0 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    input(code & 0xFF, flags)
}

/// Marks what this app types, to tell it from what others do.
const OURS: usize = 0x7275_7374;

fn input(scan: u16, flags: u32) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: 0,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: OURS,
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: the pointer and count describe `inputs`.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            mem::size_of::<INPUT>() as i32,
        )
    };
    note_typed(Some(sent as usize == inputs.len()));
}

/// `MONITORINFOF_PRIMARY`: the display holding the taskbar and the start of the desktop.
const PRIMARY: u32 = 1;

struct Screen {
    display: Display,
    area: Area,
    /// Without the taskbar.
    usable: Area,
}

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
}

/// The displays, as Windows knows them.
pub fn monitors() -> Result<Vec<(Display, Area)>> {
    let screens = screens()?.into_iter();
    Ok(screens
        .map(|screen| (screen.display, screen.area))
        .collect())
}

fn screens() -> Result<Vec<Screen>> {
    unsafe extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector passed to EnumDisplayMonitors below, alive
        // for the whole call; `info` is sized for the extended structure.
        unsafe {
            let mut info: MONITORINFOEXW = mem::zeroed();
            info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) != 0 {
                let list = &mut *(list as *mut Vec<Screen>);
                let area = Area::from(info.monitorInfo.rcMonitor);
                let name = String::from_utf16_lossy(&info.szDevice);
                let display = Display {
                    name: name
                        .trim_end_matches('\0')
                        .trim_start_matches(r"\\.\")
                        .to_owned(),
                    width: area.width as u32,
                    height: area.height as u32,
                    primary: info.monitorInfo.dwFlags & PRIMARY != 0,
                };
                list.push(Screen {
                    display,
                    area,
                    usable: info.monitorInfo.rcWork.into(),
                });
            }
        }
        1
    }
    let mut list: Vec<Screen> = Vec::new();
    // SAFETY: the callback only runs during this call, while `list` is alive.
    let ok = unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(found),
            (&raw mut list) as LPARAM,
        )
    };
    if ok == 0 {
        bail!("Windows could not list the displays");
    }
    Ok(list)
}

/// Samples a display: GDI shrinks it into a tiny bitmap, averaging as it goes,
/// so each pixel is one sample.
pub struct Capture {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *const u8,
    area: Area,
    grid: (i32, i32),
}

// SAFETY: only the pointer and handles keep this from being `Send` by itself. They
// belong to this value alone, and each capture is opened, used and dropped by the
// one thread that samples the screen for everybody.
unsafe impl Send for Capture {}

impl Capture {
    /// Samples `grid` places across and down `area`.
    pub fn new(area: Area, grid: (i32, i32)) -> Result<Self> {
        let (width, height) = grid;
        // SAFETY: plain GDI calls; every handle is released by `drop`, also on failure.
        unsafe {
            let mut this = Self {
                screen: GetDC(ptr::null_mut()),
                memory: ptr::null_mut(),
                bitmap: ptr::null_mut(),
                previous: ptr::null_mut(),
                pixels: ptr::null(),
                area,
                grid,
            };
            this.memory = CreateCompatibleDC(this.screen);
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: rows run top to bottom.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..mem::zeroed()
            };
            let mut pixels = ptr::null_mut();
            this.bitmap = CreateDIBSection(
                this.memory,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                ptr::null_mut(),
                0,
            );
            if this.screen.is_null() || this.bitmap.is_null() {
                bail!("Windows did not allow reading the screen");
            }
            this.pixels = pixels.cast();
            this.previous = SelectObject(this.memory, this.bitmap);
            SetStretchBltMode(this.memory, HALFTONE);
            SetBrushOrgEx(this.memory, 0, 0, ptr::null_mut());
            Ok(this)
        }
    }

    /// One colour per grid cell, row by row.
    pub fn sample(&mut self) -> Result<Vec<Rgb>> {
        let ((width, height), a) = (self.grid, self.area);
        // SAFETY: the handles live as long as `self`, and the bitmap holds
        // width × height pixels of 4 bytes: blue, green, red, unused.
        unsafe {
            let copied = StretchBlt(
                self.memory,
                0,
                0,
                width,
                height,
                self.screen,
                a.x,
                a.y,
                a.width,
                a.height,
                SRCCOPY,
            );
            if copied == 0 {
                bail!("Windows did not allow reading the screen");
            }
            GdiFlush();
            let pixels = std::slice::from_raw_parts(self.pixels, (width * height * 4) as usize);
            Ok(pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&[b, g, r, _]| [r, g, b])
                .collect())
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: each handle is null or owned by `self`; GDI ignores null ones.
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.memory, self.previous);
            }
            DeleteObject(self.bitmap);
            DeleteDC(self.memory);
            ReleaseDC(ptr::null_mut(), self.screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };

    use super::*;

    /// The displays of this computer, and how large Windows draws on each.
    #[test]
    fn reads_the_displays() {
        // SAFETY: a plain call about this thread only. As the app does, it asks for real pixels.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let all = screens().unwrap();
        for Screen {
            display,
            area,
            usable,
        } in &all
        {
            let (mut dpi, mut same) = (0, 0);
            let corner = POINT {
                x: area.x,
                y: area.y,
            };
            // SAFETY: plain queries, which fill in two numbers.
            unsafe {
                let monitor = MonitorFromPoint(corner, MONITOR_DEFAULTTONULL);
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            }
            println!("a display at {area:?}, usable {usable:?}, {dpi} dpi");
            assert!(
                !display.name.contains(['\\', '\0']),
                "a path and not a name"
            );
            assert!((96..=480).contains(&dpi));
            assert!(usable.width > 0 && usable.width <= area.width);
            assert!(usable.height > 0 && usable.height <= area.height);
        }
        let primary: Vec<_> = all.iter().filter(|screen| screen.display.primary).collect();
        assert_eq!(primary.len(), 1);
        assert_eq!((primary[0].area.x, primary[0].area.y), (0, 0));
    }
}
