//! Windows: a low-level keyboard hook watches keys and SendInput presses them.
//!
//! The hook sees every keyboard, so bindings also apply to a laptop's own keys.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::{mem, ptr, thread};

use windows_sys::Win32::Foundation::{CloseHandle, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HC_ACTION,
    KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, SetWindowsHookExW, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::device::Connection;
use crate::engine::{Engine, Press, Step};
use crate::keys::Key;
use crate::lock;

pub struct Foreground;

impl Foreground {
    pub fn new() -> Self {
        Self
    }

    /// The program file name of the app in front, such as `Code.exe`.
    pub fn app(&self) -> Option<String> {
        // SAFETY: plain Win32 calls; the buffer and its length match, and the handle is closed.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            let path = String::from_utf16_lossy(&path[..len as usize]);
            found.then(|| path.rsplit('\\').next().unwrap_or_default().to_owned())
        }
    }
}

/// Presses keys for the user.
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
    steps: Sender<Vec<Step>>,
}

static HOOK: OnceLock<Hook> = OnceLock::new();

/// Watches every key press and sends the steps of bound keys to `steps`.
pub fn watch_keys(
    engine: Arc<Mutex<Engine>>,
    _keyboard: Arc<Connection>,
    steps: Sender<Vec<Step>>,
) -> Output {
    if HOOK.set(Hook { engine, steps }).is_ok() {
        thread::spawn(|| {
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
                    eprintln!("key bindings are off: could not watch the keyboard");
                    return;
                }
                let mut msg: MSG = mem::zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {}
            }
        });
    }
    Output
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
            if let (Some(hook), Some(key)) = (HOOK.get(), key)
                && let Some(todo) = lock(&hook.engine).on_key(key, down)
            {
                if !todo.is_empty() {
                    let _ = hook.steps.send(todo);
                }
                return 1;
            }
        }
    }
    // SAFETY: passes the event on unchanged, as the hook chain requires.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}
