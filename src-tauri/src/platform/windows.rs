//! Windows: a low-level keyboard hook watches keys, SendInput presses them, and
//! GDI samples the screen.
//!
//! The hook sees every keyboard, so bindings also apply to a laptop's own keys.

use std::cell::Cell;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use std::{mem, ptr, thread};

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, HALFTONE,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO, MONITORINFOEXW, ReleaseDC, SRCCOPY, SelectObject,
    SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, KillTimer, LLKHF_EXTENDED,
    LLKHF_INJECTED, MSG, SetTimer, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    WM_TIMER,
};

use super::{Area, Display, Problem};
use crate::color::Rgb;
use crate::device::Connection;
use crate::engine::{Engine, Press};
use crate::keys::Key;
use crate::lock;
use crate::worker::Task;

mod activity;
mod alerts;
mod audio;
mod desktop;
mod language;
mod power;
mod presence;
mod sensors;
mod sound;
pub use activity::Watcher;
pub use alerts::Alerts;
pub use audio::Recording;
pub use desktop::{Foreground, place_window, raise, start};
pub use language::{Languages, caps_lock};
pub use power::{Awake, power};
pub use presence::{Presence, clock};
pub use sensors::{CPU_TEMPERATURE_HELP, Sensors};
pub use sound::{
    VolumeWatcher, microphone, set_volume, sound_outputs, turn_microphone, use_sound_output,
};

/// Presses keys for the user.
#[derive(Clone)]
pub struct Output;

impl Output {
    pub fn key(&mut self, key: Key, press: Press) {
        send(&[scan_input(key.scan_code(), press == Press::Up)]);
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

fn input(scan: u16, flags: u32) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: 0,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: the pointer and count describe `inputs`.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            mem::size_of::<INPUT>() as i32,
        )
    };
}

struct Hook {
    engine: Arc<Mutex<Engine>>,
    later: Sender<Task>,
}

static HOOK: OnceLock<Hook> = OnceLock::new();

/// Watches every key press, carrying out what bound keys do.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    _keyboard: Arc<Connection>,
    later: Sender<Task>,
    problem: Problem,
) -> Output {
    if HOOK.set(Hook { engine, later }).is_ok() {
        thread::spawn(move || {
            // SAFETY: the hook procedure has the required signature; the hook
            // only runs while this thread pumps messages, so it pumps forever.
            unsafe {
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(on_key),
                    GetModuleHandleW(ptr::null()),
                    0,
                );
                if hook.is_null() {
                    *lock(&problem) =
                        Some("Key bindings are off: Windows refused to report key presses.".into());
                    return;
                }
                let mut msg: MSG = mem::zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_TIMER {
                        on_time();
                    }
                }
            }
        });
    }
    Output
}

/// Whether Windows thinks a modifier key is down.
fn is_down(key: Key) -> bool {
    // Virtual keys of LCtrl, LShift, LAlt, LWin, RCtrl, RShift, RAlt and RWin.
    const VK: [i32; 8] = [0xA2, 0xA0, 0xA4, 0x5B, 0xA3, 0xA1, 0xA5, 0x5C];
    let vk = key.0.checked_sub(0xE0).and_then(|i| VK.get(usize::from(i)));
    // SAFETY: a plain query; the high bit is set while the key is down.
    vk.is_some_and(|&vk| unsafe { GetAsyncKeyState(vk) } < 0)
}

thread_local! {
    /// The hook thread's only timer, once it has one.
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

/// Calls `on_time` when a key that is held has to be decided about. It runs on
/// the hook's own thread, so it cannot get in the way of the next key.
fn set_timer(deadline: Instant) {
    let ms = deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u32;
    // SAFETY: a timer without a window or a procedure: it only posts WM_TIMER to
    // this thread. Passing its id again moves it.
    TIMER.set(unsafe { SetTimer(ptr::null_mut(), TIMER.get(), ms + 1, None) });
}

fn on_time() {
    let Some(hook) = HOOK.get() else { return };
    let steps = lock(&hook.engine).on_time(Instant::now());
    super::dispatch(steps, &mut Output, &hook.later);
    match lock(&hook.engine).deadline() {
        Some(deadline) => set_timer(deadline),
        // SAFETY: stops this thread's own timer.
        None => _ = unsafe { KillTimer(ptr::null_mut(), TIMER.take()) },
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // Typed by software, including this app: let it through untouched.
        if info.flags & LLKHF_INJECTED == 0 {
            let extended = if info.flags & LLKHF_EXTENDED != 0 {
                0xE000
            } else {
                0
            };
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let key = Key::from_scan_code(info.scanCode as u16 | extended);
            if let (Some(hook), Some(key)) = (HOOK.get(), key) {
                let (steps, deadline) = {
                    let mut engine = lock(&hook.engine);
                    if down {
                        engine.forget_released(is_down);
                    }
                    (engine.on_key(key, down, Instant::now()), engine.deadline())
                };
                if let Some(deadline) = deadline {
                    set_timer(deadline);
                }
                if let Some(steps) = steps {
                    super::dispatch(steps, &mut Output, &hook.later);
                    return 1;
                }
            }
        }
    }
    // SAFETY: passes the event on unchanged, as the hook chain requires.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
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
// one thread that samples the screen for a profile or a plugin.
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
