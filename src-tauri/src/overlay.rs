//! The hotkeys of the app in front, on a picture of the keyboard, while a key
//! is held. A window of its own that never takes part: it lets clicks through
//! and does not become the window in front, which would change the profile.

use anyhow::Result;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow};
use tauri::{LogicalSize, WebviewWindowBuilder};

pub const LABEL: &str = "overlay";
const PAGE: &str = "overlay.html";
const SIZE: LogicalSize<f64> = LogicalSize::new(1080.0, 560.0);
/// How much of the display is left below it.
const BELOW: f64 = 0.08;

/// Shows the hotkeys, or hides them again. Call it from a thread of its own:
/// the first time it waits for the window.
pub fn show(app: &AppHandle, shown: bool) -> Result<()> {
    match (app.get_webview_window(LABEL), shown) {
        (None, false) => {}
        (Some(window), false) => window.hide()?,
        (window, true) => {
            let window = window.map_or_else(|| build(app), Ok)?;
            place(app, &window)?;
            app.emit_to(LABEL, "overlay-shown", ())?;
            window.show()?;
            // Not sooner: on Linux there is no window to set this for before it shows.
            window.set_ignore_cursor_events(true)?;
        }
    }
    Ok(())
}

fn build(app: &AppHandle) -> Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.into()))
        .title("rust-via hotkeys")
        .inner_size(SIZE.width, SIZE.height)
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .build()?;
    Ok(window)
}

/// Near the bottom of the display the mouse is on.
fn place(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let mouse = app.cursor_position()?;
    let Some(display) = app.monitor_from_point(mouse.x, mouse.y)? else {
        return Ok(());
    };
    let size = SIZE.to_physical::<f64>(display.scale_factor());
    let (corner, whole) = (display.position(), display.size());
    let (width, height) = (f64::from(whole.width), f64::from(whole.height));
    window.set_position(PhysicalPosition::new(
        f64::from(corner.x) + (width - size.width) / 2.0,
        f64::from(corner.y) + height * (1.0 - BELOW) - size.height,
    ))?;
    Ok(())
}
