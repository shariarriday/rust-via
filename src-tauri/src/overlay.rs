//! The hotkeys of the app in front, or a layer of the keyboard, on a picture of the
//! keyboard while a key is held. A window of its own that never takes part: it lets
//! clicks through and does not become the window in front, which would change the
//! profile.

use std::sync::Mutex;

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow};
use tauri::{LogicalSize, WebviewWindowBuilder};

use crate::lock;

pub const LABEL: &str = "overlay";
const PAGE: &str = "overlay.html";
const SIZE: LogicalSize<f64> = LogicalSize::new(1080.0, 560.0);
/// How much of the display is left below it.
const BELOW: f64 = 0.08;

/// A layer to show, and those that show through where it has nothing, the topmost first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layer {
    pub layer: u8,
    pub below: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
enum View {
    Hotkeys,
    Layer(Layer),
}

impl View {
    fn layer(&self) -> Option<&Layer> {
        match self {
            Self::Hotkeys => None,
            Self::Layer(layer) => Some(layer),
        }
    }
}

/// What is on the screen, and what should be.
#[derive(Debug, Default)]
struct State {
    /// The key that shows the hotkeys is held.
    hotkeys: bool,
    /// The key of a layer is held.
    layer: Option<Layer>,
    shown: Option<View>,
}

impl State {
    /// The hotkeys go first: their key is pressed for nothing else, and it may well
    /// be on a layer itself.
    fn wanted(&self) -> Option<View> {
        match self.hotkeys {
            true => Some(View::Hotkeys),
            false => self.layer.clone().map(View::Layer),
        }
    }
}

#[derive(Default)]
pub struct Overlay(Mutex<State>);

/// Shows the hotkeys, or hides them again. Call it from a thread of its own:
/// the first time it waits for the window.
pub fn show_hotkeys(app: &AppHandle, shown: bool) -> Result<()> {
    update(app, |state| state.hotkeys = shown)
}

/// Shows a layer, or hides it again. Call it from a thread of its own, too.
pub fn show_layer(app: &AppHandle, layer: Option<Layer>) -> Result<()> {
    update(app, |state| state.layer = layer)
}

/// The layer on the screen, for the page, which may load only after the window was
/// told to show. This waits for the window, so never call it from the main thread.
pub fn shown_layer(app: &AppHandle) -> Option<Layer> {
    let overlay = app.state::<Overlay>();
    let state = lock(&overlay.0);
    state.shown.as_ref()?.layer().cloned()
}

fn update(app: &AppHandle, change: impl FnOnce(&mut State)) -> Result<()> {
    let overlay = app.state::<Overlay>();
    let mut state = lock(&overlay.0);
    change(&mut state);
    let wanted = state.wanted();
    if wanted == state.shown {
        return Ok(());
    }
    // Even if it fails halfway, so that it is hidden again later.
    state.shown = wanted.clone();
    show(app, wanted.as_ref())
}

fn show(app: &AppHandle, view: Option<&View>) -> Result<()> {
    let window = app.get_webview_window(LABEL);
    let Some(view) = view else {
        return Ok(window.map_or(Ok(()), |window| window.hide())?);
    };
    let window = window.map_or_else(|| build(app), Ok)?;
    place(app, &window)?;
    app.emit_to(LABEL, "overlay-shown", view.layer())?;
    window.show()?;
    // Not sooner: on Linux there is no window to set this for before it shows.
    window.set_ignore_cursor_events(true)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_hotkeys_over_a_layer() {
        let layer = Layer {
            layer: 1,
            below: vec![0],
        };
        let mut state = State::default();
        assert_eq!(state.wanted(), None);
        state.layer = Some(layer.clone());
        assert_eq!(state.wanted(), Some(View::Layer(layer.clone())));
        // Their key is on that layer.
        state.hotkeys = true;
        assert_eq!(state.wanted(), Some(View::Hotkeys));
        state.hotkeys = false;
        assert_eq!(state.wanted(), Some(View::Layer(layer)), "still held");
    }
}
