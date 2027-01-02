//! Whether the program of a window still answers. Windows waits for one that hangs, and with it
//! would everything the user asks for next.

use anyhow::{Result, ensure};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_WINDOW_HANDLE, GetLastError, HWND, SetLastError,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_NULL,
};

/// How long it may take, in milliseconds.
const PATIENCE: u32 = 500;

/// Also when it is gone, or has more rights than this one: then nothing waits for it.
pub fn answers(window: HWND) -> bool {
    let (wait, mut answer) = (SMTO_ABORTIFHUNG | SMTO_BLOCK, 0);
    // SAFETY: a message that does nothing, to a window that may be gone. `answer` outlives the
    // call.
    let (answered, error) = unsafe {
        // It does not always say why nobody answered, and then leaves what was there.
        SetLastError(0);
        let sent = SendMessageTimeoutW(window, WM_NULL, 0, 0, wait, PATIENCE, &mut answer);
        (sent != 0, GetLastError())
    };
    answered || [ERROR_ACCESS_DENIED, ERROR_INVALID_WINDOW_HANDLE].contains(&error)
}

/// Before a window is moved, shown or hidden.
pub fn ensure_answers(window: HWND) -> Result<()> {
    ensure!(answers(window), "the app does not answer");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::{ptr, thread};

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetShellWindow, HWND_MESSAGE,
    };
    use windows_sys::w;

    use super::*;

    #[test]
    fn nobody_waits_for_a_window_that_is_gone() {
        // No window has such a number.
        assert!(answers(0xFFF0 as HWND));
    }

    #[test]
    fn one_that_hangs_is_found_out() {
        let ((tell, told), (end, ended)) = (channel(), channel::<()>());
        let busy = thread::spawn(move || {
            let (kind, none) = (w!("STATIC"), ptr::null_mut());
            let (parent, about) = (HWND_MESSAGE, ptr::null());
            // SAFETY: plain calls with a class that Windows has. Such a window is never on the
            // screen, and this thread, which alone has it, looks at no message.
            unsafe {
                let window =
                    CreateWindowExW(0, kind, kind, 0, 0, 0, 0, 0, parent, none, none, about);
                tell.send(window as usize).unwrap();
                _ = ended.recv();
                DestroyWindow(window);
            }
        });
        let window = told.recv().unwrap() as HWND;
        assert!(!window.is_null());
        // SAFETY: a plain call. Left behind by something else.
        unsafe { SetLastError(ERROR_ACCESS_DENIED) };
        assert!(!answers(window));
        drop(end);
        busy.join().unwrap();
    }

    /// Only asks the desktop whether it is still there.
    #[test]
    fn the_desktop_answers() {
        // SAFETY: a plain query.
        let desktop = unsafe { GetShellWindow() };
        assert!(desktop.is_null() || answers(desktop));
    }
}
