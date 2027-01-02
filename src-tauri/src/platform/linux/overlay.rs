//! Shows and hides the overlay's window. A window manager puts it on top as it appears.

use anyhow::Result;
use tauri::WebviewWindow;

pub fn show_overlay(window: &WebviewWindow) -> Result<()> {
    window.show()?;
    // Not sooner: there is no window to set this for before it shows.
    Ok(window.set_ignore_cursor_events(true)?)
}

pub fn hide_overlay(window: &WebviewWindow) -> Result<()> {
    Ok(window.hide()?)
}
