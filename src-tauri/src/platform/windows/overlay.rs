//! Shows and hides the overlay's window so that the window in front stays in front. Otherwise
//! what the user types next would go nowhere, and the profile would change.
//!
//! tao shows a window so that it gets the keys, whatever was asked for when it was made. So
//! Windows does it here, and tao goes on thinking that the window is hidden.

use std::ptr;

use anyhow::Result;
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongW, HWND_TOPMOST, LWA_ALPHA, SWP_HIDEWINDOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetWindowLongW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// Shows it above all others, also above those that stay on top. When it is there already it
/// only comes up, and is not drawn anew, so nothing flickers.
pub fn show_overlay(window: &WebviewWindow) -> Result<()> {
    // Before it shows: tao hides a window it takes for hidden each time its style changes.
    window.set_ignore_cursor_events(true)?;
    on_its_thread(window, show)
}

pub fn hide_overlay(window: &WebviewWindow) -> Result<()> {
    on_its_thread(window, hide)
}

/// In turn with what tao was asked before.
fn on_its_thread(window: &WebviewWindow, work: fn(HWND)) -> Result<()> {
    let handle = window.hwnd()?.0 as usize;
    Ok(window.run_on_main_thread(move || work(handle as HWND))?)
}

fn show(window: HWND) {
    let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    // SAFETY: plain calls; they fail for a window that is gone.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if style != aside(style) {
            SetWindowLongW(window, GWL_EXSTYLE, aside(style) as i32);
        }
        // tao makes it a layered window, for clicks to go through. Windows shows no such window
        // before it was told how much can be seen through it: nothing that the page does not say.
        SetLayeredWindowAttributes(window, 0, u8::MAX, LWA_ALPHA);
        SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, flags);
    }
}

fn hide(window: HWND) {
    let flags = SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
    // SAFETY: a plain call; it fails for a window that is gone.
    unsafe { SetWindowPos(window, ptr::null_mut(), 0, 0, 0, 0, flags) };
}

/// The style of a window that gets neither the keys nor a button on the taskbar, which it
/// would have each time it shows.
fn aside(style: u32) -> u32 {
    (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetForegroundWindow, GetLayeredWindowAttributes,
        IsWindowVisible, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_sys::w;

    use super::*;

    #[test]
    fn stands_aside() {
        let before = WS_EX_TOPMOST | WS_EX_APPWINDOW;
        let after = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        assert_eq!(aside(before), after);
        assert_eq!(aside(after), after);
    }

    #[test]
    #[ignore = "shows a tiny window for a moment; run it by hand with --ignored"]
    fn shows_without_becoming_the_window_in_front() {
        let (name, none) = (w!("STATIC"), ptr::null_mut());
        // SAFETY: plain calls with a class that Windows has, and a window of this thread.
        unsafe {
            let style = WS_EX_APPWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT;
            let window = CreateWindowExW(
                style,
                name,
                name,
                WS_POPUP,
                0,
                0,
                9,
                9,
                none,
                none,
                none,
                ptr::null(),
            );
            assert!(!window.is_null());
            let front = GetForegroundWindow();
            let painted = || {
                let (mut alpha, mut flags) = (0, 0);
                let told = GetLayeredWindowAttributes(window, none.cast(), &mut alpha, &mut flags);
                told != 0 && (alpha, flags) == (u8::MAX, LWA_ALPHA)
            };
            assert!(!painted());
            for _ in 0..2 {
                show(window);
                assert!(IsWindowVisible(window) != 0 && painted());
                assert!(GetForegroundWindow() == front, "it came to the front");
                hide(window);
                assert!(IsWindowVisible(window) == 0);
                assert!(GetForegroundWindow() == front, "it took the front with it");
            }
            DestroyWindow(window);
        }
    }
}
