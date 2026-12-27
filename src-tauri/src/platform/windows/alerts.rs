//! Programs that want attention: their button on the taskbar flashes, and Windows
//! tells whoever asks to know, as it does taskbars.

use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, Sender};
use std::{io, mem, ptr, thread};

use anyhow::{Result, anyhow, ensure};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostThreadMessageW, RegisterClassW, RegisterShellHookWindow, RegisterWindowMessageW, WM_QUIT,
    WNDCLASSW, WS_POPUP,
};
use windows_sys::w;

use super::desktop::program;

/// `HSHELL_FLASH`: news about a button that flashes, as opposed to one that changed.
const FLASH: u32 = 0x8006;

/// Hears about flashing buttons, on a thread of its own.
pub struct Alerts {
    heard: Receiver<String>,
    thread: u32,
}

thread_local! {
    /// The message that tells news about windows, and who wants to know.
    static LISTENER: RefCell<Option<(u32, Sender<String>)>> = const { RefCell::new(None) };
}

impl Alerts {
    pub fn open() -> Result<Self> {
        let (tell, heard) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        thread::spawn(move || listen(tell, &ready));
        let thread = started
            .recv()
            .map_err(|_| anyhow!("Windows does not tell about the taskbar"))??;
        Ok(Self { heard, thread })
    }

    /// The programs that asked for attention since the last call.
    pub fn take(&mut self) -> Vec<String> {
        self.heard.try_iter().collect()
    }
}

impl Drop for Alerts {
    fn drop(&mut self) {
        // SAFETY: only posts a message; a thread that is gone does not mind.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
    }
}

fn listen(tell: Sender<String>, ready: &Sender<Result<u32>>) {
    match open_window(tell) {
        Ok(window) => {
            // SAFETY: a plain query.
            let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
            // SAFETY: the usual message loop of the thread that made the window.
            unsafe {
                let mut msg: MSG = mem::zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
                DestroyWindow(window);
            }
        }
        Err(error) => _ = ready.send(Err(error)),
    }
}

/// A window that is never shown: Windows tells its news to windows only.
fn open_window(tell: Sender<String>) -> Result<HWND> {
    let name = w!("rust-via alerts");
    // SAFETY: the class lives as long as the app, with a procedure of the right
    // kind; all strings are constant. Registering it twice only fails.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: name,
            ..mem::zeroed()
        };
        RegisterClassW(&class);
        LISTENER.set(Some((RegisterWindowMessageW(w!("SHELLHOOK")), tell)));
        let window = CreateWindowExW(
            0,
            name,
            name,
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            class.hInstance,
            ptr::null(),
        );
        ensure!(
            !window.is_null() && RegisterShellHookWindow(window) != 0,
            "Windows does not tell about the taskbar: {}",
            io::Error::last_os_error()
        );
        Ok(window)
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    news: WPARAM,
    about: LPARAM,
) -> LRESULT {
    LISTENER.with_borrow(|listener| {
        if let Some((shell_hook, tell)) = listener
            && message == *shell_hook
            && news as u32 == FLASH
            && let Some(app) = program(about as HWND)
        {
            let _ = tell.send(app);
        }
    });
    // SAFETY: what every window does with messages it does not need.
    unsafe { DefWindowProcW(window, message, news, about) }
}
